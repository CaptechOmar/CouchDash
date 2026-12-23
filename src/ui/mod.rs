//! Screens and D-pad focus navigation.
//!
//! Every screen implements [`Screen`]. Screens never touch the network directly: they queue
//! work on [`jobs::Jobs`], which runs it against a [`crate::core::http::Transport`] (a fake in
//! tests).
pub mod app;
pub mod format;
pub mod images;
pub mod jobs;
pub mod keyboard;
pub mod menu;
pub mod screens;
pub mod theme;
pub mod widgets;

use crate::core::config::{ServiceKind, Settings};
use crate::domain::connection::ConnState;
use crate::graphics::renderer::Renderer;
use images::Images;
use jobs::Jobs;
use widgets::Icons;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Ok,
    Back,
    PageUp,
    PageDown,
    /// Play/Pause on the remote.
    Play,
    /// The colour keys and similar: open the screen's options menu.
    Menu,
    Char(char),
    Backspace,
}

pub enum Action {
    None,
    Push(Box<dyn Screen>),
    Pop,
    Toast(String),
    SaveSettings(Box<Settings>),
    /// Move focus to the navigation rail.
    FocusRail,
    /// Switch the rail to a section (see [`app::Section`]).
    Go(app::Section),
    /// Start the phone companion page (settings and typing).
    StartPhone,
    /// Re-run the connection test for a service.
    Test(ServiceKind),
    Many(Vec<Action>),
}

/// What screens can reach while handling a key, updating or drawing.
pub struct Ctx<'a> {
    pub settings: &'a Settings,
    pub jobs: &'a mut Jobs,
    pub images: &'a mut Images,
    pub icons: &'a Icons,
    /// Seconds since start.
    pub time: f64,
    /// The phone page address while the companion server is running.
    pub phone: Option<&'a str>,
    pub conn: &'a [ConnState; crate::core::config::SERVICE_COUNT],
}

impl Ctx<'_> {
    pub fn config(&self, kind: ServiceKind) -> &crate::core::config::ServiceConfig {
        self.settings.get(kind)
    }

    pub fn configured(&self, kind: ServiceKind) -> bool {
        self.settings.get(kind).ready(kind)
    }
}

pub trait Screen {
    /// Called every frame before drawing: poll jobs, refresh data.
    fn update(&mut self, _ctx: &mut Ctx) {}
    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action;
    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx);
    /// Overlays (menus, keyboards) draw on top of the screen below.
    fn overlay(&self) -> bool {
        false
    }
    /// Text typed on the phone page while this screen is on top.
    fn typed(&mut self, _text: &str, _ctx: &mut Ctx) -> Action {
        Action::None
    }
    /// The pointer is over `hit`: move focus there. Returns false if the screen ignores it.
    fn point(&mut self, _hit: Hit, _ctx: &mut Ctx) -> bool {
        false
    }
}

/// A one-shot mailbox screens use to receive a choice made in a menu or keyboard.
pub type Inbox<T> = std::rc::Rc<std::cell::RefCell<Option<T>>>;

pub fn inbox<T>() -> Inbox<T> {
    std::rc::Rc::new(std::cell::RefCell::new(None))
}

/// Where the Magic Remote pointer can land. Screens register these while drawing; the app
/// keeps only those of the top screen (and the rail).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub zone: u16,
    pub index: usize,
}

/// Set by anything still animating, so the main loop keeps drawing at full rate instead of
/// idling at a few frames a second (which made automatic scrolling choppy).
static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// How long the last frame spent preparing and submitting its drawing, and then waiting in the
/// buffer swap, in microseconds. Shown by the frame rate counter to tell the processor from the
/// graphics chip.
pub static FRAME_PREP_US: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub static FRAME_SWAP_US: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn busy() {
    BUSY.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Whether something animated since the last call.
pub fn take_busy() -> bool {
    BUSY.swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// The time step for an animation. After the idle wait a frame can be 100 ms late; treating
/// that as one normal frame stops the first step of a new animation from jumping.
pub fn step_dt(dt: f32) -> f32 {
    if dt >= 0.09 { 1. / 60. } else { dt.max(0.) }
}

pub mod zone {
    pub const RAIL: u16 = 1;
    pub const TABS: u16 = 2;
    /// The main list or grid of a screen.
    pub const CONTENT: u16 = 3;
    pub const BUTTONS: u16 = 4;
    pub const MENU: u16 = 5;
    pub const KEYS: u16 = 6;
    /// The A-Z quick-jump column beside a library grid; index = letter.
    pub const JUMP: u16 = 7;
    /// Dashboard cards and Seerr discover rows: `ROWS + row`, index = column.
    pub const ROWS: u16 = 100;
}

thread_local! {
    static HITS: std::cell::RefCell<Vec<(crate::graphics::renderer::Rect, Hit)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Registers a pointer target for this frame.
pub fn hit(rect: crate::graphics::renderer::Rect, zone: u16, index: usize) {
    HITS.with(|h| h.borrow_mut().push((rect, Hit { zone, index })));
}

pub fn clear_hits() {
    HITS.with(|h| h.borrow_mut().clear());
}

/// The topmost target under a point, in logical coordinates.
pub fn hit_at(x: f32, y: f32) -> Option<Hit> {
    HITS.with(|h| {
        h.borrow()
            .iter()
            .rev()
            .find(|(r, _)| x >= r.x && x < r.right() && y >= r.y && y < r.bottom())
            .map(|(_, hit)| *hit)
    })
}
