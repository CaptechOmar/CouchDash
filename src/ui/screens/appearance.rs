//! Appearance: how graphs are drawn, as thin bars or as continuous lines.
use super::stats;
use crate::core::config::{GraphStyle, Settings};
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

pub struct Appearance {
    focus: usize,
    style: GraphStyle,
}

impl Appearance {
    pub fn new(settings: &Settings) -> Self {
        let style = settings.graph_style;
        Self {
            focus: STYLES.iter().position(|s| s.0 == style).unwrap_or(0),
            style,
        }
    }

    fn apply(&mut self, ctx: &Ctx) -> Action {
        self.style = STYLES[self.focus].0;
        let mut settings = ctx.settings.clone();
        settings.graph_style = self.style;
        Action::SaveSettings(Box::new(settings))
    }
}

fn card(x: f32, i: usize, w: f32) -> Rect {
    Rect::new(x + i as f32 * (w + 24.), 250., w, 520.)
}

impl Screen for Appearance {
    fn point(&mut self, hit: Hit, _ctx: &mut Ctx) -> bool {
        if hit.zone == zone::CONTENT {
            self.focus = hit.index.min(STYLES.len() - 1);
            return true;
        }
        false
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        match key {
            Key::Left if self.focus > 0 => self.focus -= 1,
            Key::Right => self.focus = (self.focus + 1).min(STYLES.len() - 1),
            Key::Back | Key::Left => return Action::Pop,
            Key::Ok => return self.apply(ctx),
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        let x = content().x;
        widgets::heading(r, x, TOP, "Appearance");
        widgets::text(
            r,
            x,
            TOP + 86.,
            "Graph style for AdGuard, MySpeed, dashdot, SABnzbd and Pi-hole.",
            BODY,
            Weight::Regular,
            MUTED,
        );
        let w = ((content().w.min(1200.) - 24.) / 2.).floor();
        for (i, (style, name, note)) in STYLES.iter().enumerate() {
            let rect = card(x, i, w);
            crate::ui::hit(rect, zone::CONTENT, i);
            if self.focus == i {
                r.rounded(
                    Rect::new(rect.x - 5., rect.y - 5., rect.w + 10., rect.h + 10.),
                    RADIUS + 5.,
                    TEXT,
                );
            }
            r.gradient(rect, RADIUS, CARD_TOP, CARD_BOTTOM);
            widgets::text(
                r,
                rect.x + 30.,
                rect.y + 24.,
                name,
                H2,
                Weight::Semibold,
                TEXT,
            );
            widgets::fitted(
                r,
                rect.x + 30.,
                rect.y + 72.,
                note,
                SMALL,
                Weight::Regular,
                MUTED,
                w - 60.,
            );
            if *style == self.style {
                let label = "In use";
                let tw = r.measure(label, SMALL, Weight::Semibold) + 40.;
                let pill = Rect::new(rect.right() - 30. - tw, rect.y + 28., tw, 44.);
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
            // The preview draws with the style of this card, whatever is set right now.
            let area = Rect::new(rect.x + 30., rect.y + 150., rect.w - 60., 300.);
            let before = graph_smooth();
            set_graph_smooth(*style == GraphStyle::Smooth);
            stats::area_chart(r, area, &SAMPLE, Some(1.), DASH_CPU);
            let other: Vec<f64> = SAMPLE.iter().rev().map(|v| v * 0.6).collect();
            stats::area_chart(r, area, &other, Some(1.), DASH_MEMORY);
            set_graph_smooth(before);
        }
        let _ = ctx;
        widgets::text(
            r,
            x,
            810.,
            "Left and Right to choose, OK to apply, Back to return.",
            SMALL,
            Weight::Regular,
            FAINT,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_on_the_style_in_use() {
        let mut settings = Settings::default();
        assert_eq!(Appearance::new(&settings).focus, 0);
        settings.graph_style = GraphStyle::Smooth;
        assert_eq!(Appearance::new(&settings).focus, 1);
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
    }
}
