//! AdGuard Home: today's numbers, the query history, top lists and pausing protection.
use super::common::{not_set_up, not_set_up_key};
use super::radarr::action_row;
use super::stats;
use crate::core::config::ServiceKind;
use crate::domain::adguard::{self, Overview};
use crate::graphics::renderer::{Color, Rect, Renderer};
use crate::ui::{Action, Ctx, Hit, Key, Screen, format, jobs::Loader, theme::*, widgets, zone};

const KIND: ServiceKind = ServiceKind::Adguard;

/// Protection choices: (label, seconds off). `None` turns it off until switched back on.
const CHOICES: [(&str, Option<u32>); 4] = [
    ("Pause 5 minutes", Some(300)),
    ("Pause 30 minutes", Some(1800)),
    ("Pause 1 hour", Some(3600)),
    ("Turn off", None),
];

pub fn set_protection(ctx: &mut Ctx, enable: bool, seconds: Option<u32>) {
    let c = ctx.config(KIND).clone();
    let message = if enable {
        "Protection is on"
    } else {
        "Protection paused"
    };
    ctx.jobs.action(message, move |t| {
        adguard::set_protection(t, &c, enable, seconds)
    });
}

/// "Protection on", "Paused · 4 min left" or "Protection off".
pub fn status_label(o: &Overview) -> (String, Color) {
    match (o.summary.enabled, o.summary.resume_in) {
        (true, _) => ("Protection on".into(), ACCENT),
        (false, Some(ms)) => (
            format!("Paused · {} min left", (ms as f64 / 60_000.).ceil() as i64),
            ORANGE,
        ),
        (false, None) => ("Protection off".into(), RED),
    }
}

#[derive(Default)]
pub struct Adguard {
    data: Loader<Overview>,
    button: usize,
    shown_at: Option<f64>,
}

impl Adguard {
    fn buttons(&self) -> Vec<(&'static str, String)> {
        let enabled = self.data.data.as_ref().is_none_or(|o| o.summary.enabled);
        let mut out: Vec<(&'static str, String)> = Vec::new();
        if !enabled {
            out.push(("play", "Turn protection on".into()));
        }
        for (label, seconds) in CHOICES {
            out.push((
                if seconds.is_none() {
                    "close-circle-outline"
                } else {
                    "pause"
                },
                label.into(),
            ));
        }
        out
    }
}

impl Screen for Adguard {
    fn update(&mut self, ctx: &mut Ctx) {
        if self.data.poll(ctx.jobs) {
            self.shown_at.get_or_insert(ctx.time);
        }
        if ctx.configured(KIND) && self.data.due(ctx.jobs, ctx.time, 10.) {
            let c = ctx.config(KIND).clone();
            self.data
                .request(ctx.jobs, ctx.time, move |t| adguard::overview(t, &c));
        }
    }

    fn point(&mut self, hit: Hit, ctx: &mut Ctx) -> bool {
        if !ctx.configured(KIND) {
            return hit.zone == zone::BUTTONS;
        }
        if hit.zone == zone::BUTTONS {
            self.button = hit.index;
            return true;
        }
        false
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        if !ctx.configured(KIND) {
            return not_set_up_key(key);
        }
        let buttons = self.buttons();
        match key {
            Key::Left if self.button == 0 => return Action::FocusRail,
            Key::Left => self.button -= 1,
            Key::Right => self.button = (self.button + 1).min(buttons.len() - 1),
            Key::Back => return Action::FocusRail,
            Key::Ok => {
                let paused = buttons.len() > CHOICES.len();
                if paused && self.button == 0 {
                    set_protection(ctx, true, None);
                } else if let Some((_, seconds)) = CHOICES.get(self.button - usize::from(paused)) {
                    set_protection(ctx, false, *seconds);
                }
            }
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        widgets::heading(r, content().x, TOP, "AdGuard Home");
        if !ctx.configured(KIND) {
            not_set_up(r, ctx, KIND, 220.);
            return;
        }
        let Some(o) = self.data.data.clone() else {
            widgets::status(
                r,
                ctx.icons,
                content().x,
                200.,
                true,
                self.data.error.as_deref(),
                false,
            );
            return;
        };
        let (label, color) = status_label(&o);
        let left = stats::pill(r, &label, color);
        if !o.summary.version.is_empty() {
            stats::caption(r, left, &format!("v{}", o.summary.version));
        }
        if let Some(error) = &self.data.error {
            widgets::fitted(
                r,
                content().x + 340.,
                TOP + 33.,
                error,
                SMALL,
                crate::graphics::renderer::Weight::Regular,
                RED,
                800.,
            );
        }

        let s = &o.summary;
        stats::tiles(
            r,
            160.,
            &[
                (s.queries.to_string(), "DNS queries", TEXT),
                (s.blocked.to_string(), "Blocked by filters", RED),
                (format!("{:.1}%", s.percent), "Blocked share", ORANGE),
                (format!("{:.0} ms", s.avg_ms), "Average response time", TEXT),
            ],
        );
        let buttons = self.buttons();
        self.button = self.button.min(buttons.len() - 1);
        action_row(r, ctx, 300., &buttons, self.button);

        let card = Rect::new(content().x, 410., content().w * 0.58, 630.);
        let body = widgets::card(
            r,
            ctx.icons,
            card,
            "pulse-outline",
            "From AdGuard Home",
            if o.hourly {
                "Last 24 hours"
            } else {
                "Recent days"
            },
        );
        let weight = crate::graphics::renderer::Weight::Regular;
        widgets::text_right(
            r,
            card.right() - 30.,
            card.y + 40.,
            "all queries",
            SMALL,
            weight,
            BLUE,
        );
        widgets::text_right(
            r,
            card.right() - 180.,
            card.y + 40.,
            "blocked",
            SMALL,
            weight,
            RED,
        );
        let n = o.history.len();
        let hour_now = format::now().hour() as i64;
        let data: Vec<(f64, f64)> = o.history.iter().map(|h| (h.0 as f64, h.1 as f64)).collect();
        let grow = stats::grow(self.shown_at.unwrap_or(ctx.time), ctx.time);
        let hourly = o.hourly;
        stats::overlay_bars(
            r,
            Rect::new(
                card.x + 30.,
                body + 10.,
                card.w - 60.,
                card.bottom() - body - 40.,
            ),
            &data,
            (BLUE.alpha(0.55), RED),
            grow,
            |i| {
                if hourly && i % 4 == 0 {
                    let back = (n - 1 - i) as i64;
                    Some(format!("{:02}:00", (hour_now - back).rem_euclid(24)))
                } else if !hourly && i % (n / 6).max(1) == 0 {
                    Some(format!("-{}d", n - 1 - i))
                } else {
                    None
                }
            },
        );

        let x = card.right() + 24.;
        let w = content().right() - x;
        for (n, (title, icon, items)) in [
            ("Top queried", "globe-outline", &o.top_queried),
            ("Top blocked", "shield-outline", &o.top_blocked),
            ("Top clients", "desktop-outline", &o.top_clients),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = Rect::new(x, 410. + n as f32 * 215., w, 200.);
            stats::top_list(r, ctx, rect, icon, "AdGuard", title, items, 3);
        }
    }
}
