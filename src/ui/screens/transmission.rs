//! Transmission: transfer speeds, torrents still downloading and completed ones. Read-only.
use super::common::{not_set_up, not_set_up_key};
use crate::core::config::ServiceKind;
use crate::domain::transmission::{self, Overview, Torrent};
use crate::graphics::renderer::{Color, Rect, Renderer, Weight};
use crate::ui::{Action, Ctx, Hit, Key, Screen, format, jobs::Loader, theme::*, widgets, zone};

const KIND: ServiceKind = ServiceKind::Transmission;
const ROW: f32 = 76.;

pub fn load(ctx: &mut Ctx, loader: &mut Loader<Overview>, every: f64) {
    loader.poll(ctx.jobs);
    if ctx.configured(KIND) && loader.due(ctx.jobs, ctx.time, every) {
        let c = ctx.config(KIND).clone();
        loader.request(ctx.jobs, ctx.time, move |t| transmission::overview(t, &c));
    }
}

/// "Downloading · 12.3 MB/s", "Seeding · 1.2 MB/s" or "Idle", with its colour.
pub fn status_label(o: &Overview) -> (String, Color) {
    let s = &o.stats;
    if s.dl_speed > 0 {
        (
            format!("Downloading · {}", format::speed(s.dl_speed as f64)),
            ACCENT,
        )
    } else if s.up_speed > 0 {
        (
            format!("Seeding · {}", format::speed(s.up_speed as f64)),
            ACCENT,
        )
    } else {
        ("Idle".into(), MUTED)
    }
}

fn eta(seconds: u64) -> String {
    match seconds {
        0..=59 => "under a minute".into(),
        60..=3599 => format!("{} min", seconds / 60),
        3600..=86_399 => format!("{} h {} min", seconds / 3600, seconds % 3600 / 60),
        _ => format!("{} d {} h", seconds / 86_400, seconds % 86_400 / 3600),
    }
}

fn limit(bytes: u64) -> String {
    if bytes == 0 {
        "none".into()
    } else {
        format::speed(bytes as f64)
    }
}

#[derive(Default)]
pub struct Transmission {
    data: Loader<Overview>,
    /// 0 = downloading, 1 = completed.
    list: usize,
    offset: [usize; 2],
}

fn split(o: &Overview) -> (Vec<&Torrent>, Vec<&Torrent>) {
    o.torrents.iter().partition(|t| !t.done())
}

impl Transmission {
    fn len(&self, list: usize) -> usize {
        self.data.data.as_ref().map_or(0, |o| {
            let (active, done) = split(o);
            if list == 0 { active.len() } else { done.len() }
        })
    }
}

impl Screen for Transmission {
    fn update(&mut self, ctx: &mut Ctx) {
        load(ctx, &mut self.data, 5.);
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
        match key {
            Key::Left if self.list == 0 => return Action::FocusRail,
            Key::Left => self.list = 0,
            Key::Right => self.list = 1,
            Key::Back => return Action::FocusRail,
            Key::Up => self.offset[self.list] = self.offset[self.list].saturating_sub(1),
            Key::Down => {
                let last = self.len(self.list).saturating_sub(1);
                self.offset[self.list] = (self.offset[self.list] + 1).min(last);
            }
            Key::PageUp => self.offset[self.list] = self.offset[self.list].saturating_sub(5),
            Key::PageDown => {
                let last = self.len(self.list).saturating_sub(1);
                self.offset[self.list] = (self.offset[self.list] + 5).min(last);
            }
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        widgets::heading(r, CONTENT.x, TOP, "Transmission");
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
        let (label, color) = status_label(&o);
        let pill_w = r.measure(&label, BODY, Weight::Semibold) + 56.;
        let pill = Rect::new(CONTENT.right() - pill_w, TOP + 20., pill_w, 56.);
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

        let t = &o.stats;
        let (active, done) = split(&o);
        let problems = o.torrents.iter().filter(|x| x.problem()).count();
        let tiles = [
            (format::speed(t.dl_speed as f64), "Download speed", TEXT),
            (format::speed(t.up_speed as f64), "Upload speed", TEXT),
            (active.len().to_string(), "Downloading", TEXT),
            (done.len().to_string(), "Completed", TEXT),
            (
                problems.to_string(),
                "With errors",
                if problems > 0 { RED } else { MUTED },
            ),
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
        let mut notes = vec![
            format!("Download limit: {}", limit(o.dl_limit)),
            format!("Upload limit: {}", limit(o.up_limit)),
        ];
        if o.alt_speed {
            notes.push("Alternative speed limits are on".into());
        }
        if t.paused > 0 {
            notes.push(format!("{} stopped", t.paused));
        }
        widgets::fitted(
            r,
            CONTENT.x,
            y + 130.,
            &notes.join(" · "),
            SMALL,
            Weight::Regular,
            MUTED,
            CONTENT.w,
        );

        let left = Rect::new(CONTENT.x, 330., CONTENT.w * 0.56, 710.);
        let right = Rect::new(
            left.right() + 24.,
            330.,
            CONTENT.right() - left.right() - 24.,
            710.,
        );
        self.draw_list(r, ctx, left, 0, &active);
        self.draw_list(r, ctx, right, 1, &done);
    }
}

impl Transmission {
    fn draw_list(
        &mut self,
        r: &mut Renderer,
        ctx: &Ctx,
        card: Rect,
        list: usize,
        items: &[&Torrent],
    ) {
        let (icon, title, empty) = if list == 0 {
            ("download-outline", "Downloading", "Nothing downloading")
        } else {
            ("checkmark-circle-outline", "Completed", "Nothing yet")
        };
        let body = widgets::card(r, ctx.icons, card, icon, "From Transmission", title);
        if self.list == list {
            r.rounded(Rect::new(card.x, card.y, 5., 40.), 2.5, ACCENT);
        }
        if items.is_empty() {
            widgets::text(
                r,
                card.x + 30.,
                body + 10.,
                empty,
                BODY,
                Weight::Regular,
                MUTED,
            );
            return;
        }
        let fit = ((card.bottom() - body - 16.) / ROW).floor().max(1.) as usize;
        let start = self.offset[list].min(items.len().saturating_sub(1));
        for (n, t) in items.iter().skip(start).take(fit).enumerate() {
            let y = body - 6. + n as f32 * ROW;
            let side = if list == 0 { 200. } else { 60. };
            widgets::fitted(
                r,
                card.x + 30.,
                y,
                &t.name,
                SMALL,
                Weight::Semibold,
                TEXT,
                card.w - side,
            );
            let mut sub = transmission::state_label(t.status).to_owned();
            if list == 0 {
                if t.dl_speed > 0 {
                    sub = format!("{sub} · {}", format::speed(t.dl_speed as f64));
                }
                if let Some(seconds) = t.eta.filter(|_| t.dl_speed > 0) {
                    sub = format!("{sub} · {}", eta(seconds));
                }
            } else {
                if t.up_speed > 0 {
                    sub = format!("{sub} · up {}", format::speed(t.up_speed as f64));
                }
                sub = format!("{sub} · ratio {:.2}", t.ratio);
            }
            if !t.label.is_empty() {
                sub = format!("{sub} · {}", t.label);
            }
            if t.problem() {
                sub = format!("{sub} · {}", t.error);
            }
            let color = if t.problem() { RED } else { MUTED };
            widgets::fitted(
                r,
                card.x + 30.,
                y + 30.,
                &sub,
                19.,
                Weight::Regular,
                color,
                card.w - side,
            );
            if list == 0 {
                widgets::text_right(
                    r,
                    card.right() - 30.,
                    y,
                    &format!("{:.0}%", t.progress * 100.),
                    SMALL,
                    Weight::Semibold,
                    TEXT,
                );
                widgets::text_right(
                    r,
                    card.right() - 30.,
                    y + 30.,
                    &format::bytes(t.size as f64),
                    19.,
                    Weight::Regular,
                    MUTED,
                );
                widgets::progress(
                    r,
                    Rect::new(card.x + 30., y + 58., card.w - 60., 6.),
                    t.progress as f64,
                    ACCENT,
                );
            } else {
                widgets::text_right(
                    r,
                    card.right() - 30.,
                    y,
                    &format::bytes(t.size as f64),
                    SMALL,
                    Weight::Regular,
                    MUTED,
                );
            }
        }
        if items.len() > start + fit {
            widgets::text_right(
                r,
                card.right() - 30.,
                card.y + 40.,
                &format!("+{} more", items.len() - start - fit),
                SMALL,
                Weight::Regular,
                FAINT,
            );
        }
    }
}
