//! App shell: opens a fullscreen GLES2 surface, loads settings and assets, and runs the
//! event loop.
#[cfg(target_os = "emscripten")]
use brewdash::adapters::demo::DemoTransport;
#[cfg(not(target_os = "emscripten"))]
use brewdash::core::http::LiveTransport;
use brewdash::{
    adapters::storage::{APP_ID, Storage},
    graphics::{renderer::Renderer, text::Fonts},
    ui::{
        Key,
        app::App,
        format, theme,
        widgets::{self, Icons},
    },
};
use sdl2::{event::Event, keyboard::Keycode, mouse::MouseButton, video::GLProfile};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

mod sdl_events;
#[cfg(all(feature = "webos", target_os = "linux"))]
mod webos_compat;

struct Options {
    /// Exit after this many frames (desktop smoke runs).
    frames: Option<u64>,
    assets: Option<PathBuf>,
    /// Keys to press before the first frame (desktop smoke runs).
    script: Vec<Key>,
    screenshot: Option<PathBuf>,
}

fn parse_key(name: &str) -> Option<Key> {
    Some(match name {
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        "ok" => Key::Ok,
        "back" => Key::Back,
        "menu" => Key::Menu,
        "play" => Key::Play,
        _ => return None,
    })
}

/// Parses the command line. When webOS starts an app it passes launch data as a JSON object
/// in the first argument (for example `{"@system_native_app":true,"nid":"app.brewdash.soda"}`);
/// that is not an option and must never stop the app from starting.
fn parse_options(argv: impl IntoIterator<Item = String>) -> Result<Options, String> {
    let mut options = Options {
        frames: None,
        assets: None,
        script: Vec::new(),
        screenshot: None,
    };
    let mut args = argv.into_iter().peekable();
    if args.peek().is_some_and(|first| {
        serde_json::from_str::<serde_json::Value>(first).is_ok_and(|v| v.is_object())
    }) {
        let launch = args.next().unwrap_or_default();
        eprintln!("BrewDash: launch parameters {launch}");
    }
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "--frames" => {
                options.frames = Some(
                    value("--frames")?
                        .parse()
                        .map_err(|_| "--frames needs a number")?,
                )
            }
            "--assets" => options.assets = Some(value("--assets")?.into()),
            "--screenshot" => options.screenshot = Some(value("--screenshot")?.into()),
            "--keys" => {
                options.script = value("--keys")?
                    .split(',')
                    .filter(|k| !k.trim().is_empty())
                    .map(|k| parse_key(k.trim()).ok_or(format!("Unknown key {k}")))
                    .collect::<Result<_, _>>()?;
            }
            "--help" | "-h" => {
                println!(
                    "BrewDash\n\n  --assets PATH      Asset directory\n  --frames N         Exit after N frames\n  --keys a,b,c       Press keys first (up,down,left,right,ok,back,menu,play)\n  --screenshot PATH  Save the last frame as PNG\n\nBREWDASH_SETTINGS overrides the settings file path."
                );
                std::process::exit(0);
            }
            // Unknown arguments are reported, not fatal: the TV may add its own.
            other => eprintln!("BrewDash: ignoring argument {other}"),
        }
    }
    Ok(options)
}

fn assets_dir(explicit: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = explicit {
        return dir;
    }
    let beside_exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("assets")));
    [
        beside_exe,
        Some(PathBuf::from("assets")),
        Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets")),
    ]
    .into_iter()
    .flatten()
    .find(|d| d.join("fonts").is_dir())
    .unwrap_or_else(|| PathBuf::from("assets"))
}

fn map_key(key: Keycode, webos: bool) -> Option<Key> {
    let code = i32::from(key);
    if webos && code == sdl_events::WEBOS_COLOR_KEYCODE {
        return Some(Key::Menu);
    }
    Some(match key {
        Keycode::Up => Key::Up,
        Keycode::Down => Key::Down,
        Keycode::Left => Key::Left,
        Keycode::Right => Key::Right,
        Keycode::Return | Keycode::KpEnter | Keycode::Select => Key::Ok,
        Keycode::Escape | Keycode::AcBack => Key::Back,
        Keycode::PageUp => Key::PageUp,
        Keycode::PageDown => Key::PageDown,
        Keycode::AudioPlay | Keycode::AudioStop | Keycode::Pause => Key::Play,
        Keycode::Menu | Keycode::Application | Keycode::F1 | Keycode::Tab => Key::Menu,
        Keycode::Backspace => Key::Backspace,
        Keycode::Space => Key::Char(' '),
        other => {
            let name = other.name();
            let mut chars = name.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if c.is_ascii_graphic() => Key::Char(c.to_ascii_lowercase()),
                _ => return None,
            }
        }
    })
}

/// On the TV nobody sees stderr: keep it in `brewdash.log` next to the settings, so a failed
/// start can be read over SSH.
#[cfg(all(feature = "webos", target_os = "linux"))]
fn log_to_file(settings: &std::path::Path) {
    use std::os::fd::IntoRawFd;
    let Some(dir) = settings.parent() else { return };
    let path = dir.join("brewdash.log");
    let Ok(file) = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&path)
    else {
        return;
    };
    let fd = file.into_raw_fd();
    // SAFETY: duplicating a valid descriptor onto stderr, before any other thread starts.
    unsafe {
        libc::dup2(fd, 2);
        libc::close(fd);
    }
    eprintln!(
        "BrewDash {} starting; log {}",
        env!("CARGO_PKG_VERSION"),
        path.display()
    );
}

/// Holding OK this long opens the options menu.
const HOLD: Duration = Duration::from_millis(550);

/// Window coordinates to the app's logical 1920×1080 space.
fn logical(window: &sdl2::video::Window, x: i32, y: i32) -> (f32, f32) {
    let (ww, _) = window.size();
    let (dw, dh) = window.drawable_size();
    let density = dw as f32 / ww.max(1) as f32;
    let scale = (dw as f32 / 1920.).min(dh as f32 / 1080.).max(0.01);
    (x as f32 * density / scale, y as f32 * density / scale)
}

fn save_png(path: &std::path::Path, width: u32, height: u32) -> Result<(), String> {
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    // SAFETY: the buffer holds width × height RGBA pixels.
    unsafe {
        gl::ReadPixels(
            0,
            0,
            width as i32,
            height as i32,
            gl::RGBA,
            gl::UNSIGNED_BYTE,
            pixels.as_mut_ptr().cast(),
        );
    }
    let row = (width * 4) as usize;
    let flipped: Vec<u8> = pixels.chunks(row).rev().flatten().copied().collect();
    image::save_buffer(path, &flipped, width, height, image::ColorType::Rgba8)
        .map_err(|e| e.to_string())
}

/// Browser demo: settings that point every service at the invented data (written by the page
/// into the in-memory file system), and the online lists routed there too.
#[cfg(target_os = "emscripten")]
fn demo_environment() {
    // SAFETY: single-threaded, before anything reads the environment.
    unsafe {
        std::env::set_var("BREWDASH_SETTINGS", "/demo/settings.json");
        std::env::set_var("BREWDASH_TMDB_URL", "http://demo.invalid/tmdb/3");
        std::env::set_var("BREWDASH_TRAKT_URL", "http://demo.invalid/trakt");
        std::env::set_var("BREWDASH_TVMAZE_URL", "http://demo.invalid/tvmaze");
        std::env::set_var("BREWDASH_ANILIST_URL", "http://demo.invalid/anilist");
    }
}

/// Runs one frame per browser animation frame. The closure is leaked on purpose: the browser
/// owns the loop and `run` never returns.
#[cfg(target_os = "emscripten")]
fn run_loop(frame: impl FnMut() -> Result<bool, String> + 'static) -> Result<(), String> {
    unsafe extern "C" {
        fn emscripten_set_main_loop_arg(
            func: extern "C" fn(*mut std::ffi::c_void),
            arg: *mut std::ffi::c_void,
            fps: i32,
            simulate_infinite_loop: i32,
        );
        fn emscripten_cancel_main_loop();
    }
    type Frame = Box<dyn FnMut() -> Result<bool, String>>;
    extern "C" fn tick(arg: *mut std::ffi::c_void) {
        // SAFETY: `arg` is the leaked `Frame` below, used only from the browser's main thread.
        let frame = unsafe { &mut *(arg as *mut Frame) };
        match frame() {
            Ok(true) => {}
            Ok(false) => unsafe { emscripten_cancel_main_loop() },
            Err(error) => {
                eprintln!("BrewDash: {error}");
                unsafe { emscripten_cancel_main_loop() }
            }
        }
    }
    let boxed: Frame = Box::new(frame);
    let arg = Box::into_raw(Box::new(boxed)) as *mut std::ffi::c_void;
    // SAFETY: fps 0 = requestAnimationFrame; simulate_infinite_loop keeps locals alive.
    unsafe { emscripten_set_main_loop_arg(tick, arg, 0, 1) };
    Ok(())
}

#[cfg(not(target_os = "emscripten"))]
fn run_loop(mut frame: impl FnMut() -> Result<bool, String>) -> Result<(), String> {
    while frame()? {}
    Ok(())
}

fn run() -> Result<(), String> {
    #[cfg(target_os = "emscripten")]
    demo_environment();
    let options = parse_options(std::env::args().skip(1))?;
    format::init_local_offset();
    let webos = cfg!(feature = "webos");
    if !webos && std::path::Path::new("/etc/starfish-release").exists() {
        return Err("This desktop build cannot run on a TV. Build with --features webos.".into());
    }
    if webos {
        // SDL-webOS reads APPID for its shell surface. Set it before video init, while the
        // process is still single-threaded.
        // SAFETY: no other threads exist yet.
        unsafe {
            std::env::set_var("APPID", APP_ID);
            std::env::set_var("SDL_VIDEO_WAYLAND_WMCLASS", APP_ID);
        }
        sdl2::hint::set("SDL_WEBOS_ACCESS_POLICY_KEYS_BACK", "true");
        sdl2::hint::set("SDL_VIDEO_ALLOW_SCREENSAVER", "1");
    }

    let storage = Storage::new(webos);
    #[cfg(all(feature = "webos", target_os = "linux"))]
    log_to_file(storage.path());
    let settings = storage.load();
    eprintln!("BrewDash: settings {}", storage.path().display());
    let assets = assets_dir(options.assets.clone());

    let sdl = sdl2::init()?;
    let video = sdl.video()?;
    let gl_attr = video.gl_attr();
    gl_attr.set_context_profile(GLProfile::GLES);
    gl_attr.set_context_version(2, 0);
    gl_attr.set_double_buffer(true);
    gl_attr.set_depth_size(0);
    gl_attr.set_stencil_size(0);

    let mut builder = video.window("BrewDash", 1920, 1080);
    builder.opengl().allow_highdpi().position_centered();
    if webos {
        builder.fullscreen_desktop();
    } else {
        builder.resizable();
    }
    let window = builder.build().map_err(|e| e.to_string())?;
    let _context = window.gl_create_context()?;
    gl::load_with(|name| video.gl_get_proc_address(name) as *const _);
    let _ = video.gl_set_swap_interval(1);
    // Remote keys can arrive as invalid TEXTINPUT on some TVs; text comes from key events.
    video.text_input().stop();

    let read = |name: &str| {
        std::fs::read(assets.join("fonts").join(name)).map_err(|e| format!("{name}: {e}"))
    };
    let fonts = Fonts::new(&read("inter-400.ttf")?, &read("inter-600.ttf")?)?;
    let mut renderer = Renderer::new(fonts)?;
    let mut icons = Icons::load(&assets.join("ui-icons"), &mut renderer);
    let app_icon = Icons::load(&assets.join("icons"), &mut renderer);
    // The rail shows the transparent mark; the purple icon is only for the TV launcher.
    icons.alias("app", &app_icon, "app-mark");
    // The official TMDB logo for the About page (colours must not be changed: drawn untinted).
    icons.alias("tmdb", &app_icon, "tmdb");

    let mut app = App::new(
        settings,
        Some(storage),
        #[cfg(not(target_os = "emscripten"))]
        Arc::new(LiveTransport::new()),
        #[cfg(target_os = "emscripten")]
        Arc::new(DemoTransport),
        icons,
    );
    // Scripted keys are pressed one every 20 frames after a short warm-up, so data can load.
    let mut script = options.script.clone().into_iter();

    let _events = sdl.event_pump()?;
    let mut frame = 0u64;
    let mut last = Instant::now();
    let mut last_input = Instant::now();
    // When OK went down, and whether the hold already opened options.
    let mut ok_down: Option<(Instant, bool)> = None;
    run_loop(move || {
        // Keep SDL, the GL context and the event pump alive for as long as the loop runs.
        let _ = (&sdl, &video, &_context, &_events);
        if app.quit {
            return Ok(false);
        }
        // Draw at full rate while someone is using the remote, then idle gently (never block
        // in a browser: the page would freeze).
        let idle = !cfg!(target_os = "emscripten")
            && last_input.elapsed() > Duration::from_secs(10)
            && ok_down.is_none();
        let mut next = if idle {
            sdl_events::wait(100, webos)
        } else {
            sdl_events::poll(webos)
        };
        while let Some(event) = next.take() {
            match event {
                Event::Quit { .. } => app.quit = true,
                Event::KeyDown {
                    keycode: Some(keycode),
                    repeat,
                    ..
                } => {
                    last_input = Instant::now();
                    match map_key(keycode, webos) {
                        // OK acts on release, so holding it can open options instead.
                        Some(Key::Ok) if !repeat && ok_down.is_none() => {
                            ok_down = Some((Instant::now(), false))
                        }
                        Some(Key::Ok) => {}
                        Some(key) => app.key(key),
                        None => {}
                    }
                }
                Event::KeyUp {
                    keycode: Some(keycode),
                    ..
                } if map_key(keycode, webos) == Some(Key::Ok) => {
                    if let Some((_, false)) = ok_down {
                        app.key(Key::Ok);
                    }
                    ok_down = None;
                }
                Event::MouseMotion { x, y, .. } => {
                    last_input = Instant::now();
                    let (lx, ly) = logical(&window, x, y);
                    app.pointer(lx, ly);
                }
                Event::MouseButtonDown {
                    mouse_btn: MouseButton::Left,
                    x,
                    y,
                    ..
                } => {
                    last_input = Instant::now();
                    let (lx, ly) = logical(&window, x, y);
                    app.click(lx, ly);
                }
                Event::MouseWheel { y, .. } => {
                    last_input = Instant::now();
                    app.key(if y > 0 { Key::Up } else { Key::Down });
                }
                Event::Window { .. } => last_input = Instant::now(),
                _ => {}
            }
            next = sdl_events::poll(webos);
        }
        if let Some((since, fired)) = &mut ok_down
            && !*fired
            && since.elapsed() >= HOLD
        {
            *fired = true;
            app.key(Key::Menu);
        }
        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f64().min(0.25);
        last = now;
        if frame >= 40
            && frame.is_multiple_of(20)
            && let Some(key) = script.next()
        {
            app.key(key);
        }
        // Scripted runs (screenshots) keep a fixed frame time so they come out the same each time.
        widgets::set_frame_dt(if options.frames.is_some() {
            1. / 60.
        } else {
            dt as f32
        });
        app.update(dt);
        let (width, height) = window.drawable_size();
        renderer.begin(width, height, theme::BG);
        app.draw(&mut renderer);
        renderer.end();
        frame += 1;
        let finished = options.frames.is_some_and(|limit| frame >= limit);
        if finished && let Some(path) = &options.screenshot {
            save_png(path, width, height)?;
        }
        window.gl_swap_window();
        Ok(!finished)
    })
}

fn main() {
    if let Err(error) = run() {
        eprintln!("BrewDash: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webos_launch_data_does_not_stop_the_app() {
        let argv = [r#"{"@system_native_app":true,"nid":"app.brewdash.soda"}"#.to_owned()];
        let options = parse_options(argv).expect("webOS launch data must be accepted");
        assert_eq!(options.frames, None);
        let argv = [
            "--unknown".to_owned(),
            "--frames".to_owned(),
            "3".to_owned(),
        ];
        assert_eq!(parse_options(argv).unwrap().frames, Some(3));
    }
}
