//! Colours, sizes and layout constants (logical 1920×1080 pixels).
use crate::graphics::renderer::{Color, Rect};

pub const BG: Color = Color::rgb(0x0f1115);
pub const RAIL: Color = Color::rgb(0x15181d);
pub const CARD_TOP: Color = Color::rgb(0x1c3240);
pub const CARD_BOTTOM: Color = Color::rgb(0x191d24);
pub const PANEL: Color = Color::rgb(0x1b1f26);
pub const PANEL_HI: Color = Color::rgb(0x262c35);
pub const TEXT: Color = Color::rgb(0xffffff);
pub const MUTED: Color = Color::rgb(0x9aa4ae);
pub const FAINT: Color = Color::rgb(0x5d6670);
pub const ACCENT: Color = Color::rgb(0x5fd38d);
pub const ORANGE: Color = Color::rgb(0xf0a53a);
pub const RED: Color = Color::rgb(0xe5534b);
pub const BLUE: Color = Color::rgb(0x58a6ff);
/// dashdot's own colours, used by its dashboard card and its full screen.
pub const DASH_CPU: Color = Color::rgb(0x52d7ff);
pub const DASH_MEMORY: Color = Color::rgb(0xff5260);
pub const DASH_YELLOW: Color = Color::rgb(0xffd745);
pub const DASH_GREEN: Color = Color::rgb(0x49e37a);
pub const TRACK: Color = Color::rgb(0x3a424c);
pub const FOCUS: Color = Color::rgb(0xffffff);

pub const RAIL_W: f32 = 120.;
pub const RAIL_OPEN_W: f32 = 330.;
pub const MARGIN: f32 = 56.;
/// The area screens draw into, right of the rail.
const CONTENT_X: f32 = RAIL_W + 40.;

thread_local! {
    /// Whether graphs draw as continuous lines instead of bars.
    static GRAPH_SMOOTH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// How much wider the side menu is than its icon strip right now.
    static RAIL_EXTRA: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
}

/// Set once per frame by the app: the extra width the side menu has taken while it is open.
pub fn set_rail_extra(extra: f32) {
    RAIL_EXTRA.with(|e| e.set(extra));
}

/// The area screens draw into, right of the side menu. It gets narrower while the menu is wide,
/// so cards and posters shrink or drop out rather than the page being scaled.
pub fn content() -> Rect {
    let extra = RAIL_EXTRA.with(std::cell::Cell::get);
    Rect::new(
        CONTENT_X + extra,
        0.,
        1920. - CONTENT_X - extra - MARGIN,
        1080.,
    )
}
pub const TOP: f32 = 48.;

pub const TITLE: f32 = 46.;
pub const H2: f32 = 32.;
pub const BODY: f32 = 26.;
pub const SMALL: f32 = 22.;
/// Card header titles (one line with the source).
pub const CARD_TITLE: f32 = 28.;
pub const RADIUS: f32 = 18.;
/// Corners of buttons and small floating panels.
pub const BUTTON_RADIUS: f32 = 20.;

pub const POSTER_W: f32 = 200.;
pub const POSTER_H: f32 = 300.;

/// Set once per frame by the app from the Appearance setting.
pub fn set_graph_smooth(smooth: bool) {
    GRAPH_SMOOTH.with(|g| g.set(smooth));
}

/// True when graphs should be continuous lines instead of bars.
pub fn graph_smooth() -> bool {
    GRAPH_SMOOTH.with(std::cell::Cell::get)
}
