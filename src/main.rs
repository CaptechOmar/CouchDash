#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! App shell: opens a fullscreen GLES2 surface, loads settings and assets, and runs the
//! event loop.
use brewdash::{
    adapters::storage::{APP_ID, Storage},
    core::http::LiveTransport,
    graphics::{renderer::Renderer, text::Fonts},
    ui::{Key, app::App, format, theme, widgets::Icons},
};
use sdl2::{
    controller::{Axis, Button, GameController},
    event::Event,
    keyboard::{Keycode, Mod},
    mouse::MouseButton,
    video::{FullscreenType, GLProfile},
};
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
/// in the first argument (for example `{"@system_native_app":true,"nid":"tv.captechomar.couchdash"}`);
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
        eprintln!("CouchDash: launch parameters {launch}");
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
                    "CouchDash\n\n  --assets PATH      Asset directory\n  --frames N         Exit after N frames\n  --keys a,b,c       Press keys first (up,down,left,right,ok,back,menu,play)\n  --screenshot PATH  Save the last frame as PNG\n\nF11 switches between fullscreen and a window; Ctrl+V pastes.\n\nGame controllers work too: D-pad or left stick moves, A is OK (hold for options), B is back, X is play/pause, Y or Start opens options, shoulder buttons page.\n\nBREWDASH_SETTINGS overrides the settings file path."
                );
                std::process::exit(0);
            }
            // Unknown arguments are reported, not fatal: the TV may add its own.
            other => eprintln!("CouchDash: ignoring argument {other}"),
        }
    }
    Ok(options)
}

/// An AppImage installs no desktop entry, so the task bar has no icon to show for it on Wayland
/// (a window cannot carry its own icon there). Running as an AppImage, write the entry and the
/// icon into the user's own folders, pointing at this file. It is rewritten only when it changes.
#[cfg(all(target_os = "linux", not(feature = "webos")))]
fn integrate_appimage() {
    let Some(appimage) = std::env::var_os("APPIMAGE").map(PathBuf::from) else {
        return;
    };
    let Some(data) = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    else {
        return;
    };
    let write = |path: PathBuf, bytes: &[u8]| {
        if std::fs::read(&path).is_ok_and(|old| old == bytes) {
            return;
        }
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, bytes);
    };
    let exec = appimage
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=CouchDash\nComment=A dashboard for SABnzbd, Radarr, Sonarr, Seerr and more\nExec=\"{exec}\"\nIcon={APP_ID}\nCategories=AudioVideo;Video;Network;\nTerminal=false\nStartupWMClass={APP_ID}\n"
    );
    write(
        data.join("applications").join(format!("{APP_ID}.desktop")),
        entry.as_bytes(),
    );
    write(
        data.join("icons/hicolor/512x512/apps")
            .join(format!("{APP_ID}.png")),
        include_bytes!("../packaging/linux/tv.captechomar.couchdash.png"),
    );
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

/// Game controller buttons that act once when pressed (A is OK and handled with the hold logic;
/// the D-pad and left stick repeat, see [`Pad`]).
fn pad_key(button: Button) -> Option<Key> {
    Some(match button {
        Button::B => Key::Back,
        Button::Y | Button::Start => Key::Menu,
        Button::X => Key::Play,
        Button::LeftShoulder => Key::PageUp,
        Button::RightShoulder => Key::PageDown,
        _ => return None,
    })
}

/// Direction state of a controller: the D-pad and the left stick both move focus, and holding
/// either repeats like a held arrow key.
#[derive(Default)]
struct Pad {
    dpad: [bool; 4],
    stick: (i16, i16),
    held: Option<Key>,
    next: Option<Instant>,
}

impl Pad {
    const DEADZONE: i16 = 16000;
    const FIRST: Duration = Duration::from_millis(380);
    const REPEAT: Duration = Duration::from_millis(120);

    fn direction(&self) -> Option<Key> {
        const KEYS: [Key; 4] = [Key::Up, Key::Down, Key::Left, Key::Right];
        if let Some(n) = self.dpad.iter().position(|d| *d) {
            return Some(KEYS[n]);
        }
        let (x, y) = self.stick;
        if x.abs().max(y.abs()) < Self::DEADZONE {
            return None;
        }
        Some(match (x.abs() > y.abs(), x > 0, y > 0) {
            (true, true, _) => Key::Right,
            (true, false, _) => Key::Left,
            (false, _, true) => Key::Down,
            (false, _, false) => Key::Up,
        })
    }

    /// The key to press now, if any: at once when a direction starts, then repeating.
    fn tick(&mut self, now: Instant) -> Option<Key> {
        let dir = self.direction();
        if dir != self.held {
            self.held = dir;
            self.next = dir.map(|_| now + Self::FIRST);
            return dir;
        }
        match (dir, self.next) {
            (Some(key), Some(at)) if now >= at => {
                self.next = Some(now + Self::REPEAT);
                Some(key)
            }
            _ => None,
        }
    }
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
        "CouchDash {} starting; log {}",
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

fn run() -> Result<(), String> {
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

    if !webos {
        // A computer's task bar finds the icon by this name (the window class on X11, the app id
        // on Wayland), matching it with the desktop entry.
        // SAFETY: no other threads exist yet.
        unsafe {
            std::env::set_var("SDL_VIDEO_X11_WMCLASS", APP_ID);
            std::env::set_var("SDL_VIDEO_WAYLAND_WMCLASS", APP_ID);
        }
        sdl2::hint::set("SDL_APP_ID", APP_ID);
        #[cfg(all(target_os = "linux", not(feature = "webos")))]
        integrate_appimage();
    }

    let storage = Storage::new(webos);
    #[cfg(all(feature = "webos", target_os = "linux"))]
    log_to_file(storage.path());
    let settings = storage.load();
    eprintln!("CouchDash: settings {}", storage.path().display());
    let assets = assets_dir(options.assets.clone());

    // Windows has no GLES driver of its own: use the ANGLE libraries shipped beside the exe.
    #[cfg(windows)]
    sdl2::hint::set("SDL_OPENGL_ES_DRIVER", "1");
    let sdl = sdl2::init()?;
    let video = sdl.video()?;
    let gl_attr = video.gl_attr();
    gl_attr.set_context_profile(GLProfile::GLES);
    gl_attr.set_context_version(2, 0);
    gl_attr.set_double_buffer(true);
    gl_attr.set_depth_size(0);
    gl_attr.set_stencil_size(0);

    // On the TV the window is true fullscreen at the display's own size, exactly as the native
    // Couchtunes app opens it; the desktop-style fullscreen goes through the compositor and
    // was held to 30 frames a second. On a computer it is borderless fullscreen and F11
    // switches to a normal window.
    let (width, height) = if webos {
        video
            .desktop_display_mode(0)
            .map(|mode| (mode.w.max(1) as u32, mode.h.max(1) as u32))
            .unwrap_or((1920, 1080))
    } else {
        (1920, 1080)
    };
    let mut builder = video.window("CouchDash", width, height);
    builder.opengl().allow_highdpi();
    if webos {
        builder.fullscreen();
    } else {
        builder.position_centered().fullscreen_desktop().resizable();
    }
    let mut window = builder.build().map_err(|e| e.to_string())?;
    // The window and task bar icon on a computer (the TV uses the package's icon).
    if !webos && let Ok(image) = image::open(assets.join("icons").join("app-icon-256.png")) {
        let mut rgba = image.to_rgba8();
        let (w, h) = rgba.dimensions();
        if let Ok(icon) = sdl2::surface::Surface::from_data(
            &mut rgba,
            w,
            h,
            w * 4,
            sdl2::pixels::PixelFormatEnum::ABGR8888,
        ) {
            window.set_icon(icon);
        }
    }
    let _context = window.gl_create_context()?;
    gl::load_with(|name| video.gl_get_proc_address(name) as *const _);
    let _ = video.gl_set_swap_interval(1);
    // Remote keys can arrive as invalid TEXTINPUT on some TVs; text comes from key events.
    if webos {
        video.text_input().stop();
    } else {
        // On a computer typed text arrives as text input, so capitals, symbols and other
        // layouts work. Pasting is handled on Ctrl+V.
        video.text_input().start();
    }

    let read = |name: &str| {
        std::fs::read(assets.join("fonts").join(name)).map_err(|e| format!("{name}: {e}"))
    };
    let fonts = Fonts::new(&read("inter-400.ttf")?, &read("inter-600.ttf")?)?;
    let mut renderer = Renderer::new(fonts)?;
    let mut icons = Icons::load(&assets.join("ui-icons"), &mut renderer);
    icons.load_flags(&assets.join("flags"), &mut renderer);
    let app_icon = Icons::load(&assets.join("icons"), &mut renderer);
    // The rail shows the transparent mark; the purple icon is only for the TV launcher.
    icons.alias("app", &app_icon, "app-mark");
    // The official TMDB logo for the About page (colours must not be changed: drawn untinted).
    icons.alias("tmdb", &app_icon, "tmdb");

    let mut app = App::new(
        settings,
        Some(storage),
        Arc::new(LiveTransport::new()),
        icons,
    );
    // Scripted keys are pressed one every 20 frames after a short warm-up, so data can load.
    let mut script = options.script.clone().into_iter();

    let mut _events = sdl.event_pump()?;
    // Game controllers are optional: a TV without the subsystem simply has none.
    let pads = sdl.game_controller().ok();
    let mut open_pads: Vec<GameController> = Vec::new();
    if let Some(pads) = &pads {
        for id in 0..pads.num_joysticks().unwrap_or(0) {
            if pads.is_game_controller(id)
                && let Ok(pad) = pads.open(id)
            {
                open_pads.push(pad);
            }
        }
    }
    let mut pad = Pad::default();
    let mut frame = 0u64;
    let mut last = Instant::now();
    let mut last_input = Instant::now();
    // When OK went down, and whether the hold already opened options.
    let mut ok_down: Option<(Instant, bool)> = None;
    while !app.quit {
        // Draw at full rate while someone is using the remote, then idle gently.
        let animating = brewdash::ui::take_busy();
        let idle =
            last_input.elapsed() > Duration::from_secs(10) && ok_down.is_none() && !animating;
        let mut next = if idle {
            sdl_events::wait(100, webos)
        } else {
            sdl_events::poll(webos)
        };
        while let Some(event) = next.take() {
            match event {
                Event::Quit { .. } => app.quit = true,
                Event::TextInput { text, .. } if !webos => {
                    last_input = Instant::now();
                    for c in text.chars().filter(|c| !c.is_control()) {
                        app.key(Key::Char(c));
                    }
                }
                Event::KeyDown {
                    keycode: Some(keycode),
                    keymod,
                    repeat,
                    ..
                } => {
                    last_input = Instant::now();
                    let ctrl = keymod
                        .intersects(Mod::LCTRLMOD | Mod::RCTRLMOD | Mod::LGUIMOD | Mod::RGUIMOD);
                    if !webos && keycode == Keycode::F11
                        || !webos && keycode == Keycode::Return && keymod.intersects(Mod::LALTMOD)
                    {
                        let next = match window.fullscreen_state() {
                            FullscreenType::Off => FullscreenType::Desktop,
                            _ => FullscreenType::Off,
                        };
                        let _ = window.set_fullscreen(next);
                        continue;
                    }
                    if !webos
                        && (ctrl && keycode == Keycode::V
                            || keymod.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD)
                                && keycode == Keycode::Insert)
                    {
                        if let Ok(text) = video.clipboard().clipboard_text() {
                            for c in text.chars().filter(|c| !c.is_control()) {
                                app.key(Key::Char(c));
                            }
                        }
                        continue;
                    }
                    match map_key(keycode, webos) {
                        // Typed characters come from text input on a computer.
                        Some(Key::Char(_)) if !webos => {}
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
                Event::ControllerDeviceAdded { which, .. } => {
                    if let Some(pads) = &pads
                        && let Ok(opened) = pads.open(which)
                    {
                        open_pads.push(opened);
                    }
                }
                Event::ControllerDeviceRemoved { which, .. } => {
                    open_pads.retain(|p| p.instance_id() != which);
                    pad = Pad::default();
                }
                Event::ControllerButtonDown { button, .. } => {
                    last_input = Instant::now();
                    match button {
                        Button::A if ok_down.is_none() => ok_down = Some((Instant::now(), false)),
                        Button::DPadUp => pad.dpad[0] = true,
                        Button::DPadDown => pad.dpad[1] = true,
                        Button::DPadLeft => pad.dpad[2] = true,
                        Button::DPadRight => pad.dpad[3] = true,
                        other => {
                            if let Some(key) = pad_key(other) {
                                app.key(key);
                            }
                        }
                    }
                }
                Event::ControllerButtonUp { button, .. } => match button {
                    Button::A => {
                        if let Some((_, false)) = ok_down {
                            app.key(Key::Ok);
                        }
                        ok_down = None;
                    }
                    Button::DPadUp => pad.dpad[0] = false,
                    Button::DPadDown => pad.dpad[1] = false,
                    Button::DPadLeft => pad.dpad[2] = false,
                    Button::DPadRight => pad.dpad[3] = false,
                    _ => {}
                },
                Event::ControllerAxisMotion { axis, value, .. } => match axis {
                    Axis::LeftX => pad.stick.0 = value,
                    Axis::LeftY => pad.stick.1 = value,
                    _ => {}
                },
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
        if let Some(key) = pad.tick(Instant::now()) {
            last_input = Instant::now();
            app.key(key);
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
        let prep = Instant::now();
        app.update(dt);
        let (width, height) = window.drawable_size();
        renderer.begin(width, height, theme::BG);
        app.draw(&mut renderer);
        renderer.end();
        brewdash::ui::FRAME_PREP_US.store(
            prep.elapsed().as_micros() as u32,
            std::sync::atomic::Ordering::Relaxed,
        );
        frame += 1;
        let finished = options.frames.is_some_and(|limit| frame >= limit);
        if finished && let Some(path) = &options.screenshot {
            save_png(path, width, height)?;
        }
        let swap = Instant::now();
        window.gl_swap_window();
        brewdash::ui::FRAME_SWAP_US.store(
            swap.elapsed().as_micros() as u32,
            std::sync::atomic::Ordering::Relaxed,
        );
        if finished {
            break;
        }
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("CouchDash: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controller_directions_fire_once_then_repeat() {
        let mut pad = Pad::default();
        let start = Instant::now();
        assert_eq!(pad.tick(start), None);
        pad.dpad[1] = true;
        assert_eq!(pad.tick(start), Some(Key::Down));
        assert_eq!(pad.tick(start + Duration::from_millis(100)), None);
        assert_eq!(
            pad.tick(start + Duration::from_millis(400)),
            Some(Key::Down)
        );
        assert_eq!(pad.tick(start + Duration::from_millis(450)), None);
        pad.dpad[1] = false;
        assert_eq!(pad.tick(start + Duration::from_millis(600)), None);
    }

    #[test]
    fn the_stick_has_a_dead_zone_and_picks_the_stronger_axis() {
        let mut pad = Pad {
            stick: (9000, -5000),
            ..Pad::default()
        };
        assert_eq!(pad.direction(), None);
        pad.stick = (20000, -30000);
        assert_eq!(pad.direction(), Some(Key::Up));
        pad.stick = (-30000, 2000);
        assert_eq!(pad.direction(), Some(Key::Left));
    }

    #[test]
    fn webos_launch_data_does_not_stop_the_app() {
        let argv = [r#"{"@system_native_app":true,"nid":"tv.captechomar.couchdash"}"#.to_owned()];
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
