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
pub const TRACK: Color = Color::rgb(0x3a424c);
pub const FOCUS: Color = Color::rgb(0xffffff);

pub const RAIL_W: f32 = 120.;
pub const RAIL_OPEN_W: f32 = 330.;
pub const MARGIN: f32 = 56.;
/// The area screens draw into, right of the rail.
pub const CONTENT: Rect = Rect::new(RAIL_W + 40., 0., 1920. - RAIL_W - 40. - MARGIN, 1080.);
pub const TOP: f32 = 48.;
/// Screens (not the rail or pop-ups) are drawn this much higher than their layout, so titles
/// sit nearer the top edge; lists that reach the bottom grow by the same amount.
pub const LIFT: f32 = 28.;

pub const TITLE: f32 = 46.;
pub const H2: f32 = 32.;
pub const BODY: f32 = 26.;
pub const SMALL: f32 = 22.;
/// Card header titles (one line with the source).
pub const CARD_TITLE: f32 = 28.;
pub const RADIUS: f32 = 18.;

pub const POSTER_W: f32 = 200.;
pub const POSTER_H: f32 = 300.;
