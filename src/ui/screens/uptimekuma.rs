//! Uptime Kuma: the state of every monitor, worst first. Read-only.
use super::common::{not_set_up, not_set_up_key};
use crate::core::config::ServiceKind;
use crate::domain::uptimekuma::{self, Monitor, Overview, Status};
use crate::graphics::renderer::{Color, Rect, Renderer, Weight};
use crate::ui::{Action, Ctx, Hit, Key, Screen, jobs::Loader, theme::*, widgets, zone};

const KIND: ServiceKind = ServiceKind::UptimeKuma;
const ROW: f32 = 76.;

pub fn load(ctx: &mut Ctx, loader: &mut Loader<Overview>, every: f64) {
    loader.poll(ctx.jobs);
    if ctx.configured(KIND) && loader.due(ctx.jobs, ctx.time, every) {
        let c = ctx.config(KIND).clone();
        loader.request(ctx.jobs, ctx.time, move |t| uptimekuma::overview(t, &c));
    }
}

fn color(status: Status) -> Color {
    match status {
        Status::Up => ACCENT,
        Status::Down => RED,
        Status::Pending | Status::Maintenance => ORANGE,
        Status::Unknown => MUTED,
    }
}

/// "All 7 up", "2 down" or "1 pending", with its colour.
pub fn status_label(o: &Overview) -> (String, Color) {
    let down = o.count(Status::Down);
    let pending = o.count(Status::Pending);
    if down > 0 {
        (format!("{down} down"), RED)
    } else if pending > 0 {
        (format!("{pending} pending"), ORANGE)
    } else if o.monitors.is_empty() {
        ("No monitors".into(), MUTED)
    } else {
        (format!("All {} up", o.count(Status::Up)), ACCENT)
    }
}

fn sub(m: &Monitor) -> (String, Color) {
    let mut parts: Vec<String> = Vec::new();
    if !m.kind.is_empty() {
        parts.push(m.kind.clone());
    }
    if !m.target.is_empty() {
        parts.push(m.target.clone());
    }
    let mut tone = MUTED;
    match (m.cert_valid, m.cert_days) {
        (Some(false), _) => {
            parts.push("certificate invalid".into());
            tone = RED;
        }
        (_, Some(days)) if days < 0 => {
            parts.push("certificate expired".into());
            tone = RED;
        }
        (_, Some(days)) if days < 14 => {
            parts.push(format!("certificate {days} d left"));
            tone = ORANGE;
        }
        (_, Some(days)) => parts.push(format!("certificate {days} d")),
        _ => {}
    }
    (parts.join(" · "), tone)
}

#[derive(Default)]
pub struct UptimeKuma {
    data: Loader<Overview>,
    offset: usize,
}

impl UptimeKuma {
    fn len(&self) -> usize {
        self.data.data.as_ref().map_or(0, |o| o.monitors.len())
    }
}

impl Screen for UptimeKuma {
    fn update(&mut self, ctx: &mut Ctx) {
        load(ctx, &mut self.data, 15.);
    }

    fn point(&mut self, hit: Hit, ctx: &mut Ctx) -> bool {
        if !ctx.configured(KIND) {
            return hit.zone == zone::BUTTONS;
        }
        false
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        if !ctx.configured(KIND) {
            return not_set_up_key(key);
        }
        let last = self.len().saturating_sub(1);
        match key {
            Key::Left | Key::Back => return Action::FocusRail,
            Key::Up => self.offset = self.offset.saturating_sub(1),
            Key::Down => self.offset = (self.offset + 1).min(last),
            Key::PageUp => self.offset = self.offset.saturating_sub(5),
            Key::PageDown => self.offset = (self.offset + 5).min(last),
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        widgets::heading(r, CONTENT.x, TOP, "Uptime Kuma");
        if !ctx.configured(KIND) {
            not_set_up(r, ctx, KIND, 220.);
            return;
        }
        let Some(o) = self.data.data.clone() else {
            widgets::status(
                r,
                ctx.icons,
                CONTENT.x,
                200.,
                true,
                self.data.error.as_deref(),
                false,
            );
            return;
        };
        let (label, tone) = status_label(&o);
        let pill_w = r.measure(&label, BODY, Weight::Semibold) + 56.;
        let pill = Rect::new(CONTENT.right() - pill_w, TOP + 20., pill_w, 56.);
        r.rounded(pill, 28., tone.alpha(0.18));
        r.rounded(Rect::new(pill.x + 20., pill.y + 22., 12., 12.), 6., tone);
        widgets::text(
            r,
            pill.x + 42.,
            pill.y + 13.,
            &label,
            BODY,
            Weight::Semibold,
            tone,
        );
        if !o.version.is_empty() {
            widgets::text_right(
                r,
                pill.x - 24.,
                TOP + 33.,
                &format!("v{}", o.version.trim_start_matches('v')),
                SMALL,
                Weight::Regular,
                FAINT,
            );
        }
        if let Some(error) = &self.data.error {
            widgets::fitted(
                r,
                CONTENT.x + 360.,
                TOP + 33.,
                error,
                SMALL,
                Weight::Regular,
                RED,
                840.,
            );
        }

        let timed: Vec<u64> = o.monitors.iter().filter_map(|m| m.response_ms).collect();
        let average = if timed.is_empty() {
            "-".to_owned()
        } else {
            format!("{} ms", timed.iter().sum::<u64>() / timed.len() as u64)
        };
        let down = o.count(Status::Down);
        let tiles = [
            (o.count(Status::Up).to_string(), "Up", TEXT),
            (down.to_string(), "Down", if down > 0 { RED } else { MUTED }),
            (o.count(Status::Pending).to_string(), "Pending", TEXT),
            (
                o.count(Status::Maintenance).to_string(),
                "Maintenance",
                TEXT,
            ),
            (average, "Average response", TEXT),
        ];
        let y = 160.;
        let w = (CONTENT.w - 4. * 20.) / 5.;
        for (i, (value, label, color)) in tiles.iter().enumerate() {
            let rect = Rect::new(CONTENT.x + i as f32 * (w + 20.), y, w, 110.);
            r.gradient(rect, RADIUS, CARD_TOP, CARD_BOTTOM);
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

        let card = Rect::new(CONTENT.x, 300., CONTENT.w, 740.);
        let body = widgets::card(
            r,
            ctx.icons,
            card,
            "pulse-outline",
            "From Uptime Kuma",
            "Monitors",
        );
        if o.monitors.is_empty() {
            widgets::text(
                r,
                card.x + 30.,
                body + 10.,
                "No monitors yet",
                BODY,
                Weight::Regular,
                MUTED,
            );
            return;
        }
        let fit = ((card.bottom() - body - 16.) / ROW).floor().max(1.) as usize;
        let start = self.offset.min(o.monitors.len().saturating_sub(1));
        for (n, m) in o.monitors.iter().skip(start).take(fit).enumerate() {
            let y = body - 6. + n as f32 * ROW;
            r.rounded(
                Rect::new(card.x + 30., y + 8., 12., 12.),
                6.,
                color(m.status),
            );
            widgets::fitted(
                r,
                card.x + 58.,
                y,
                &m.name,
                SMALL,
                Weight::Semibold,
                TEXT,
                card.w - 360.,
            );
            let (line, tone) = sub(m);
            widgets::fitted(
                r,
                card.x + 58.,
                y + 30.,
                &line,
                19.,
                Weight::Regular,
                tone,
                card.w - 360.,
            );
            widgets::text_right(
                r,
                card.right() - 30.,
                y,
                m.status.label(),
                SMALL,
                Weight::Semibold,
                color(m.status),
            );
            if let Some(ms) = m.response_ms {
                widgets::text_right(
                    r,
                    card.right() - 30.,
                    y + 30.,
                    &format!("{ms} ms"),
                    19.,
                    Weight::Regular,
                    MUTED,
                );
            }
        }
        if o.monitors.len() > start + fit {
            widgets::text_right(
                r,
                card.right() - 30.,
                card.y + 40.,
                &format!("+{} more", o.monitors.len() - start - fit),
                SMALL,
                Weight::Regular,
                FAINT,
            );
        }
    }
}
