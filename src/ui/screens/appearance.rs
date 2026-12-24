//! Appearance: how graphs are drawn, as thin bars or as continuous lines.
use super::stats;
use crate::core::config::{BackdropStyle, GraphStyle, Settings, SidebarStyle};
use crate::graphics::renderer::{Rect, Renderer, Weight};
use crate::ui::{Action, Ctx, Hit, Key, Screen, theme::*, widgets, zone};

const STYLES: [(GraphStyle, &str, &str); 2] = [
    (GraphStyle::Bars, "Bars", "Thin bars, one for each reading"),
    (
        GraphStyle::Smooth,
        "Continuous",
        "A smooth line with a soft fill",
    ),
];

/// Sample readings for the previews.
const SAMPLE: [f64; 24] = [
    0.30, 0.38, 0.35, 0.5, 0.62, 0.55, 0.48, 0.6, 0.72, 0.66, 0.58, 0.64, 0.8, 0.74, 0.62, 0.5,
    0.44, 0.52, 0.6, 0.7, 0.78, 0.7, 0.6, 0.66,
];

const SIDEBARS: [(SidebarStyle, &str, &str); 2] = [
    (
        SidebarStyle::Docked,
        "Docked",
        "A strip that reaches the screen edges",
    ),
    (
        SidebarStyle::Floating,
        "Floating",
        "A rounded panel that floats",
    ),
];

const BACKDROPS: [(BackdropStyle, &str, &str); 3] = [
    (BackdropStyle::Fade, "Blurred art", "Fades between titles"),
    (
        BackdropStyle::Still,
        "Quick art",
        "Changes at once, lighter",
    ),
    (BackdropStyle::Off, "Plain", "No picture, fastest"),
];

const FPS: [(bool, &str, &str); 2] = [
    (false, "Hidden", "Nothing on screen"),
    (true, "Shown", "A counter in the top corner"),
];

pub struct Appearance {
    /// 0: graph style, 1: sidebar, 2: page background, 3: frame rate.
    row: usize,
    graph: usize,
    sidebar: usize,
    backdrop: usize,
    fps: usize,
    /// How far each card has grown for focus, 0 to 1, by row and column.
    grows: [[f32; 3]; 4],
    last_time: f64,
    settings: Settings,
}

impl Appearance {
    pub fn new(settings: &Settings) -> Self {
        Self {
            row: 0,
            graph: STYLES
                .iter()
                .position(|s| s.0 == settings.graph_style)
                .unwrap_or(0),
            sidebar: SIDEBARS
                .iter()
                .position(|s| s.0 == settings.sidebar_style)
                .unwrap_or(0),
            backdrop: BACKDROPS
                .iter()
                .position(|s| s.0 == settings.backdrop)
                .unwrap_or(0),
            fps: usize::from(settings.show_fps),
            grows: [[0.; 3]; 4],
            last_time: 0.,
            settings: settings.clone(),
        }
    }

    fn column(&mut self) -> &mut usize {
        match self.row {
            0 => &mut self.graph,
            1 => &mut self.sidebar,
            2 => &mut self.backdrop,
            _ => &mut self.fps,
        }
    }

    /// Applies the focused card and returns the action that saves it.
    fn apply(&mut self) -> Action {
        if self.row == 0 {
            self.settings.graph_style = STYLES[self.graph].0;
        } else if self.row == 1 {
            self.settings.sidebar_style = SIDEBARS[self.sidebar].0;
        } else if self.row == 2 {
            self.settings.backdrop = BACKDROPS[self.backdrop].0;
        } else {
            self.settings.show_fps = FPS[self.fps].0;
        }
        Action::SaveSettings(Box::new(self.settings.clone()))
    }
}

fn card(x: f32, row: usize, i: usize, w: f32) -> Rect {
    // The page background row has three narrower cards; the frame rate row is short.
    let w = if row == 2 {
        ((w * 2. + 24.) - 48.) / 3.
    } else {
        w
    };
    let h = if row == 3 { 100. } else { 200. };
    Rect::new(x + i as f32 * (w + 24.), 226. + row as f32 * 240., w, h)
}

impl Screen for Appearance {
    fn point(&mut self, hit: Hit, _ctx: &mut Ctx) -> bool {
        if hit.zone == zone::CONTENT {
            self.row = (hit.index / 10).min(3);
            let last = if self.row == 2 { 2 } else { 1 };
            *self.column() = (hit.index % 10).min(last);
            return true;
        }
        false
    }

    fn key(&mut self, key: Key, _ctx: &mut Ctx) -> Action {
        match key {
            Key::Up => self.row = self.row.saturating_sub(1),
            Key::Down => self.row = (self.row + 1).min(3),
            Key::Left if *self.column() > 0 => *self.column() -= 1,
            Key::Right => {
                let last = if self.row == 2 { 2 } else { 1 };
                *self.column() = (*self.column() + 1).min(last);
            }
            Key::Back | Key::Left => return Action::Pop,
            Key::Ok => return self.apply(),
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        let dt = crate::ui::step_dt((ctx.time - self.last_time) as f32);
        self.last_time = ctx.time;
        let k = 1. - (-dt * 14.).exp();
        let focus = (self.row, *self.column());
        for (row, grows) in self.grows.iter_mut().enumerate() {
            for (col, grow) in grows.iter_mut().enumerate() {
                let goal = if (row, col) == focus { 1. } else { 0. };
                *grow += (goal - *grow) * k;
                if (goal - *grow).abs() < 0.01 {
                    *grow = goal;
                } else {
                    crate::ui::busy();
                }
            }
        }
        let x = content().x;
        widgets::heading(r, x, TOP, "Appearance");
        widgets::text(
            r,
            x,
            TOP + 86.,
            "Choose with the arrows, OK to apply, Back to return.",
            BODY,
            Weight::Regular,
            MUTED,
        );
        let w = ((content().w.min(1200.) - 24.) / 2.).floor();
        for (row, heading) in ["Graph style", "Sidebar", "Page background", "Frame rate"]
            .iter()
            .enumerate()
        {
            widgets::text(
                r,
                x,
                card(x, row, 0, w).y - 38.,
                heading,
                SMALL,
                Weight::Semibold,
                MUTED,
            );
        }
        for (i, (style, name, note)) in STYLES.iter().enumerate() {
            let rect = card(x, 0, i, w);
            let in_use = *style == self.settings.graph_style;
            frame(r, rect, name, note, in_use, self.grows[0][i], 0, i);
            // The preview draws with the style of this card, whatever is set right now.
            let area = Rect::new(rect.x + 30., rect.y + 104., rect.w - 60., 80.);
            let before = graph_smooth();
            set_graph_smooth(*style == GraphStyle::Smooth);
            stats::area_chart(r, area, &SAMPLE, Some(1.), DASH_CPU);
            let other: Vec<f64> = SAMPLE.iter().rev().map(|v| v * 0.6).collect();
            stats::area_chart(r, area, &other, Some(1.), DASH_MEMORY);
            set_graph_smooth(before);
        }
        for (i, (style, name, note)) in SIDEBARS.iter().enumerate() {
            let rect = card(x, 1, i, w);
            let in_use = *style == self.settings.sidebar_style;
            frame(r, rect, name, note, in_use, self.grows[1][i], 1, i);
            // A tiny screen with the menu on its left.
            let screen = Rect::new(rect.x + 30., rect.y + 104., rect.w - 60., 80.);
            r.rounded(screen, 12., BG);
            let panel = if *style == SidebarStyle::Floating {
                Rect::new(screen.x + 8., screen.y + 8., 34., screen.h - 16.)
            } else {
                Rect::new(screen.x, screen.y, 42., screen.h)
            };
            let radius = if *style == SidebarStyle::Floating {
                12.
            } else {
                0.
            };
            r.rounded(panel, radius, RAIL.mix(TEXT, 0.12));
            for n in 0..3 {
                r.rounded(
                    Rect::new(panel.x + 9., panel.y + 12. + n as f32 * 24., 16., 16.),
                    5.,
                    if n == 1 { ACCENT } else { MUTED },
                );
            }
            let body = Rect::new(
                screen.x + 62.,
                screen.y + 14.,
                screen.w - 76.,
                screen.h - 28.,
            );
            r.rounded(Rect::new(body.x, body.y, body.w, 28.), 8., PANEL_HI);
            let half = (body.w - 10.) / 2.;
            for k in 0..2 {
                r.rounded(
                    Rect::new(
                        body.x + k as f32 * (half + 10.),
                        body.y + 38.,
                        half,
                        body.h - 38.,
                    ),
                    8.,
                    PANEL_HI,
                );
            }
        }
        for (i, (style, name, note)) in BACKDROPS.iter().enumerate() {
            let rect = card(x, 2, i, w);
            frame(
                r,
                rect,
                name,
                note,
                *style == self.settings.backdrop,
                self.grows[2][i],
                2,
                i,
            );
        }
        for (i, (on, name, note)) in FPS.iter().enumerate() {
            let rect = card(x, 3, i, w);
            frame(
                r,
                rect,
                name,
                note,
                *on == self.settings.show_fps,
                self.grows[3][i],
                3,
                i,
            );
        }
    }
}

/// The card around one option: focus ring, name, note and the "In use" tag.
#[allow(clippy::too_many_arguments)]
fn frame(
    r: &mut Renderer,
    rect: Rect,
    name: &str,
    note: &str,
    in_use: bool,
    grow: f32,
    row: usize,
    i: usize,
) {
    crate::ui::hit(rect, zone::CONTENT, row * 10 + i);
    // The focused card grows a little and gets a brighter edge; its text stays readable.
    let by = 12. * grow;
    let rect = Rect::new(rect.x - by, rect.y - by, rect.w + 2. * by, rect.h + 2. * by);
    crate::ui::widgets::frost(r, rect);
    if grow > 0. {
        r.border(rect, RADIUS, 3., TEXT.alpha(0.85 * grow));
    }
    widgets::text(
        r,
        rect.x + 30.,
        rect.y + 22.,
        name,
        H2,
        Weight::Semibold,
        TEXT,
    );
    widgets::fitted(
        r,
        rect.x + 30.,
        rect.y + 68.,
        note,
        SMALL,
        Weight::Regular,
        MUTED,
        rect.w - 60.,
    );
    if in_use {
        let label = "In use";
        let tw = r.measure(label, SMALL, Weight::Semibold) + 40.;
        let pill = Rect::new(rect.right() - 30. - tw, rect.y + 24., tw, 44.);
        r.rounded(pill, 22., ACCENT.alpha(0.18));
        widgets::text(
            r,
            pill.x + 20.,
            pill.y + 8.,
            label,
            SMALL,
            Weight::Semibold,
            ACCENT,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_on_the_style_in_use() {
        let mut settings = Settings::default();
        assert_eq!(Appearance::new(&settings).graph, 0);
        settings.graph_style = GraphStyle::Smooth;
        settings.sidebar_style = SidebarStyle::Floating;
        let screen = Appearance::new(&settings);
        assert_eq!((screen.graph, screen.sidebar), (1, 1));
        assert_eq!((screen.backdrop, screen.fps), (0, 0));
        settings.backdrop = BackdropStyle::Off;
        assert_eq!(Appearance::new(&settings).backdrop, 2);
    }

    #[test]
    fn style_round_trips_through_settings_files() {
        let s = Settings {
            graph_style: GraphStyle::Smooth,
            ..Settings::default()
        };
        let text = serde_json::to_string(&s).unwrap();
        assert!(text.contains("\"smooth\""));
        let back: Settings = serde_json::from_str(&text).unwrap();
        assert_eq!(back.graph_style, GraphStyle::Smooth);
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.graph_style, GraphStyle::Bars, "old files keep bars");
        assert_eq!(old.sidebar_style, SidebarStyle::Docked);
    }
}
