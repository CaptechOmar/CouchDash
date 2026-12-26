//! Pi-hole: today's numbers, the last 24 hours, top blocked domains and clients, and pausing
//! or resuming blocking.
use super::common::{not_set_up, not_set_up_key};
use super::radarr::action_row;
use super::stats;
use crate::core::config::{ServiceConfig, ServiceKind};
use crate::domain::pihole::{self, Overview, Version};
use crate::graphics::renderer::{Rect, Renderer, Weight};
use crate::ui::{Action, Ctx, Hit, Key, Screen, format, jobs::Loader, theme::*, widgets, zone};

const KIND: ServiceKind = ServiceKind::Pihole;

/// Blocking choices: (label, enable, seconds).
const CHOICES: [(&str, bool, Option<u32>); 4] = [
    ("Pause 5 minutes", false, Some(300)),
    ("Pause 30 minutes", false, Some(1800)),
    ("Pause 1 hour", false, Some(3600)),
    ("Turn off", false, None),
];

pub fn load(ctx: &mut Ctx, loader: &mut Loader<(Version, Overview)>, every: f64) {
    loader.poll(ctx.jobs);
    if ctx.configured(KIND) && loader.due(ctx.jobs, ctx.time, every) {
        let c = ctx.config(KIND).clone();
        loader.request(ctx.jobs, ctx.time, move |t| {
            let version = pihole::version(t, &c)?;
            Ok((version, pihole::overview(t, &c, version)?))
        });
    }
}

pub fn set_blocking(ctx: &mut Ctx, enable: bool, seconds: Option<u32>) {
    let c: ServiceConfig = ctx.config(KIND).clone();
    let message = if enable {
        "Blocking is on"
    } else {
        "Blocking paused"
    };
    ctx.jobs.action(message, move |t| {
        let version = pihole::version(t, &c)?;
        pihole::set_blocking(t, &c, version, enable, seconds)
    });
}

/// "On", "Paused · 4 min left" or "Off".
pub fn status_label(o: &Overview) -> (String, crate::graphics::renderer::Color) {
    match (o.summary.enabled, o.summary.timer) {
        (true, _) => ("Blocking on".into(), ACCENT),
        (false, Some(t)) if t > 0. => (
            format!("Paused · {} min left", (t / 60.).ceil() as i64),
            ORANGE,
        ),
        (false, _) => ("Blocking off".into(), RED),
    }
}

/// Bars of all queries with the blocked share in front, over the last 24 hours.
pub fn chart(r: &mut Renderer, o: &Overview, area: Rect) {
    if o.history.is_empty() {
        return;
    }
    // Group 10-minute buckets into hours so bars stay readable on a TV.
    let mut hours: Vec<(i64, i64, i64)> = Vec::new();
    for (ts, total, blocked) in &o.history {
        let hour = ts / 3600;
        match hours.last_mut() {
            Some(h) if h.0 == hour => {
                h.1 += total;
                h.2 += blocked;
            }
            _ => hours.push((hour, *total, *blocked)),
        }
    }
    let hours = &hours[hours.len().saturating_sub(24)..];
    let max = hours.iter().map(|h| h.1).max().unwrap_or(1).max(1) as f32;
    let plot = Rect::new(area.x, area.y, area.w, area.h - 34.);
    let slot = plot.w / hours.len() as f32;
    r.fill(Rect::new(plot.x, plot.bottom(), plot.w, 1.), TRACK);
    let offset = format::local_offset().whole_seconds() as i64;
    let smooth = graph_smooth() && hours.len() > 1;
    if smooth {
        let frac = |pick: fn(&(i64, i64, i64)) -> i64| -> Vec<f64> {
            hours.iter().map(|h| pick(h) as f64 / max as f64).collect()
        };
        stats::smooth_line(r, plot, &frac(|h| h.1), slot / 2., BLUE, 1., true, false);
        stats::smooth_line(r, plot, &frac(|h| h.2), slot / 2., RED, 1., true, false);
    }
    for (i, (hour, total, blocked)) in hours.iter().enumerate() {
        let x = plot.x + i as f32 * slot + slot * 0.18;
        let w = slot * 0.64;
        let h = if smooth {
            0.
        } else {
            plot.h * *total as f32 / max
        };
        let hb = if smooth {
            0.
        } else {
            plot.h * *blocked as f32 / max
        };
        if h > 0. {
            r.rounded(Rect::new(x, plot.bottom() - h, w, h), 3., BLUE.alpha(0.55));
        }
        if hb > 0. {
            r.rounded(Rect::new(x, plot.bottom() - hb, w, hb), 3., RED);
        }
        if i % 4 == 0 {
            let local = (hour * 3600 + offset).rem_euclid(86_400) / 3600;
            widgets::text(
                r,
                x,
                plot.bottom() + 8.,
                &format!("{local:02}:00"),
                18.,
                Weight::Regular,
                MUTED,
            );
        }
    }
}

#[derive(Default)]
pub struct Pihole {
    data: Loader<(Version, Overview)>,
    button: usize,
}

impl Pihole {
    fn buttons(&self) -> Vec<(&'static str, String)> {
        let enabled = self.data.data.as_ref().is_none_or(|d| d.1.summary.enabled);
        let mut out: Vec<(&'static str, String)> = Vec::new();
        if !enabled {
            out.push(("play", "Turn blocking on".into()));
        }
        for (label, _, _) in CHOICES {
            out.push((
                if label == "Turn off" {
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

impl Screen for Pihole {
    fn update(&mut self, ctx: &mut Ctx) {
        load(ctx, &mut self.data, 10.);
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
                let enabled = buttons.len() == CHOICES.len();
                let index = if enabled {
                    self.button
                } else {
                    self.button.wrapping_sub(1)
                };
                match CHOICES.get(index) {
                    Some((_, enable, seconds)) => set_blocking(ctx, *enable, *seconds),
                    None => set_blocking(ctx, true, None),
                }
            }
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        widgets::app_heading(r, ctx.icons, content().x, TOP, "shield-outline", "Pi-hole");
        if !ctx.configured(KIND) {
            not_set_up(r, ctx, KIND, 220.);
            return;
        }
        let Some((version, o)) = self.data.data.clone() else {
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
        let pill_w = r.measure(&label, BODY, Weight::Semibold) + 56.;
        let pill = Rect::new(content().right() - pill_w, TOP + 20., pill_w, 56.);
        r.rounded(pill, 28., color.alpha(0.18));
        r.rounded(Rect::new(pill.x + 20., pill.y + 22., 12., 12.), 6., color);
        widgets::text(
            r,
            pill.x + 42.,
            pill.y + 13.,
            &label,
            BODY,
            Weight::Semibold,
            color,
        );
        let api = if version == Version::V6 {
            "API v6"
        } else {
            "API v5"
        };
        widgets::text_right(
            r,
            pill.x - 24.,
            TOP + 33.,
            api,
            SMALL,
            Weight::Regular,
            FAINT,
        );
        if let Some(error) = &self.data.error {
            widgets::fitted(
                r,
                content().x + 300.,
                TOP + 33.,
                error,
                SMALL,
                Weight::Regular,
                RED,
                900.,
            );
        }

        let s = &o.summary;
        let tiles = [
            (s.queries.to_string(), "Queries today", TEXT),
            (s.blocked.to_string(), "Blocked today", RED),
            (format!("{:.1}%", s.percent), "Blocked share", ORANGE),
            (s.blocklist.to_string(), "Domains on blocklists", TEXT),
            (s.clients.to_string(), "Active clients", TEXT),
        ];
        let y = 160.;
        let w = (content().w - 4. * 20.) / 5.;
        for (i, (value, label, color)) in tiles.iter().enumerate() {
            let rect = Rect::new(content().x + i as f32 * (w + 20.), y, w, 110.);
            crate::ui::widgets::frost(r, rect);
            widgets::fitted(
                r,
                rect.x + 26.,
                rect.y + 18.,
                value,
                H2,
                Weight::Semibold,
                *color,
                w - 40.,
            );
            widgets::fitted(
                r,
                rect.x + 26.,
                rect.y + 66.,
                label,
                SMALL,
                Weight::Regular,
                MUTED,
                w - 40.,
            );
        }
        let buttons = self.buttons();
        self.button = self.button.min(buttons.len() - 1);
        action_row(r, ctx, 300., &buttons, self.button);

        let card = Rect::new(content().x, 410., content().w * 0.58, 630.);
        let body = widgets::card(
            r,
            ctx.icons,
            card,
            "pulse-outline",
            "From Pi-hole",
            "Last 24 hours",
        );
        widgets::text_right(
            r,
            card.right() - 30.,
            card.y + 40.,
            "all queries",
            SMALL,
            Weight::Regular,
            BLUE,
        );
        widgets::text_right(
            r,
            card.right() - 180.,
            card.y + 40.,
            "blocked",
            SMALL,
            Weight::Regular,
            RED,
        );
        chart(
            r,
            &o,
            Rect::new(
                card.x + 30.,
                body + 10.,
                card.w - 60.,
                card.bottom() - body - 40.,
            ),
        );

        let x = card.right() + 24.;
        let w = content().right() - x;
        for (n, (title, icon, items)) in [
            ("Top blocked", "shield-outline", &o.top_blocked),
            ("Top clients", "desktop-outline", &o.top_clients),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = Rect::new(x, 410. + n as f32 * 325., w, 305.);
            let body = widgets::card(r, ctx.icons, rect, icon, "From Pi-hole", title);
            for (i, (name, count)) in items.iter().take(4).enumerate() {
                let y = body - 6. + i as f32 * 44.;
                widgets::fitted(
                    r,
                    rect.x + 30.,
                    y,
                    name,
                    SMALL,
                    Weight::Regular,
                    TEXT,
                    rect.w - 190.,
                );
                widgets::text_right(
                    r,
                    rect.right() - 30.,
                    y,
                    &count.to_string(),
                    SMALL,
                    Weight::Semibold,
                    MUTED,
                );
            }
        }
    }
}
