//! NZBGet: speed and free space, the download queue and the history. Read-only.
use super::common::{not_set_up, not_set_up_key};
use crate::core::config::ServiceKind;
use crate::domain::nzbget::{self, Group, HistoryItem, Overview};
use crate::graphics::renderer::{Color, Rect, Renderer, Weight};
use crate::ui::{Action, Ctx, Hit, Key, Screen, format, jobs::Loader, theme::*, widgets, zone};

const KIND: ServiceKind = ServiceKind::Nzbget;
const ROW: f32 = 76.;

pub fn load(ctx: &mut Ctx, loader: &mut Loader<Overview>, every: f64) {
    loader.poll(ctx.jobs);
    if ctx.configured(KIND) && loader.due(ctx.jobs, ctx.time, every) {
        let c = ctx.config(KIND).clone();
        loader.request(ctx.jobs, ctx.time, move |t| nzbget::overview(t, &c));
    }
}

/// "Downloading · 12.3 MB/s", "Paused" or "Idle", with its colour.
pub fn status_label(o: &Overview) -> (String, Color) {
    let s = &o.status;
    if s.download_paused {
        ("Paused".into(), ORANGE)
    } else if s.quota_reached {
        ("Quota reached".into(), RED)
    } else if s.rate > 0 {
        (
            format!("Downloading · {}", format::speed(s.rate as f64)),
            ACCENT,
        )
    } else {
        ("Idle".into(), MUTED)
    }
}

fn uptime(seconds: u64) -> String {
    let (d, h, m) = (
        seconds / 86_400,
        seconds % 86_400 / 3600,
        seconds % 3600 / 60,
    );
    match (d, h) {
        (0, 0) => format!("{m} min"),
        (0, _) => format!("{h} h {m} min"),
        _ => format!("{d} d {h} h"),
    }
}

fn history_color(group: &str) -> Color {
    match group {
        "SUCCESS" => ACCENT,
        "WARNING" => ORANGE,
        "FAILURE" => RED,
        _ => MUTED,
    }
}

fn history_label(item: &HistoryItem) -> String {
    let word = match item.group.as_str() {
        "SUCCESS" => "Completed",
        "WARNING" => "Warning",
        "FAILURE" => "Failed",
        "DELETED" => "Deleted",
        _ => "Other",
    };
    let detail = match item.detail.as_str() {
        "" | "ALL" | "GOOD" => String::new(),
        "HEALTH" => "bad health".into(),
        "PAR" => "par repair".into(),
        "UNPACK" => "unpack".into(),
        "MANUAL" => "by hand".into(),
        other => other.to_ascii_lowercase(),
    };
    if detail.is_empty() {
        word.into()
    } else {
        format!("{word} · {detail}")
    }
}

#[derive(Default)]
pub struct Nzbget {
    data: Loader<Overview>,
    /// 0 = queue, 1 = history.
    list: usize,
    offset: [usize; 2],
}

impl Nzbget {
    fn len(&self, list: usize) -> usize {
        self.data.data.as_ref().map_or(0, |o| {
            if list == 0 {
                o.queue.len()
            } else {
                o.history.len()
            }
        })
    }
}

impl Screen for Nzbget {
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
        widgets::heading(r, CONTENT.x, TOP, "NZBGet");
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
                &format!("v{}", o.version),
                SMALL,
                Weight::Regular,
                FAINT,
            );
        }
        if let Some(error) = &self.data.error {
            widgets::fitted(
                r,
                CONTENT.x + 300.,
                TOP + 33.,
                error,
                SMALL,
                Weight::Regular,
                RED,
                900.,
            );
        }

        let s = &o.status;
        let limit = if s.limit == 0 {
            "No limit".to_owned()
        } else {
            format::speed(s.limit as f64)
        };
        let tiles = [
            (format::speed(s.rate as f64), "Speed", TEXT),
            (
                format::bytes(s.remaining_mb as f64 * 1_048_576.),
                "Left to download",
                TEXT,
            ),
            (
                format::bytes(s.free_disk_mb as f64 * 1_048_576.),
                "Free disk space",
                TEXT,
            ),
            (o.queue.len().to_string(), "In the queue", TEXT),
            (limit, "Speed limit", MUTED),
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
        let mut notes: Vec<String> = Vec::new();
        if s.post_paused {
            notes.push("Post-processing paused".into());
        }
        if s.scan_paused {
            notes.push("Folder scan paused".into());
        }
        if s.post_jobs > 0 {
            notes.push(format!("{} in post-processing", s.post_jobs));
        }
        if s.servers_total > 0 {
            notes.push(format!(
                "{} of {} news servers active",
                s.servers_active, s.servers_total
            ));
        }
        notes.push(format!("Up {}", uptime(s.uptime_sec)));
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

        let queue_card = Rect::new(CONTENT.x, 330., CONTENT.w * 0.56, 710.);
        let history_card = Rect::new(
            queue_card.right() + 24.,
            330.,
            CONTENT.right() - queue_card.right() - 24.,
            710.,
        );
        self.draw_queue(r, ctx, queue_card, &o.queue);
        self.draw_history(r, ctx, history_card, &o);
    }
}

impl Nzbget {
    fn draw_queue(&mut self, r: &mut Renderer, ctx: &Ctx, card: Rect, queue: &[Group]) {
        let body = widgets::card(
            r,
            ctx.icons,
            card,
            "download-outline",
            "From NZBGet",
            "Queue",
        );
        if self.list == 0 {
            r.rounded(Rect::new(card.x, card.y, 5., 40.), 2.5, ACCENT);
        }
        if queue.is_empty() {
            widgets::text(
                r,
                card.x + 30.,
                body + 10.,
                "Nothing queued",
                BODY,
                Weight::Regular,
                MUTED,
            );
            return;
        }
        let fit = ((card.bottom() - body - 16.) / ROW).floor().max(1.) as usize;
        let start = self.offset[0].min(queue.len().saturating_sub(1));
        for (n, g) in queue.iter().skip(start).take(fit).enumerate() {
            let y = body - 6. + n as f32 * ROW;
            widgets::fitted(
                r,
                card.x + 30.,
                y,
                &g.name,
                SMALL,
                Weight::Semibold,
                TEXT,
                card.w - 200.,
            );
            let mut sub = nzbget::status_label(&g.status).to_owned();
            if !g.post_text.is_empty() && g.status != "DOWNLOADING" {
                sub = format!("{sub} · {}", g.post_text);
            }
            if !g.category.is_empty() {
                sub = format!("{sub} · {}", g.category);
            }
            if g.health > 0 && g.health < 1000 {
                sub = format!("{sub} · health {}%", g.health / 10);
            }
            widgets::fitted(
                r,
                card.x + 30.,
                y + 30.,
                &sub,
                19.,
                Weight::Regular,
                MUTED,
                card.w - 200.,
            );
            widgets::text_right(
                r,
                card.right() - 30.,
                y,
                &format!("{:.0}%", g.progress * 100.),
                SMALL,
                Weight::Semibold,
                TEXT,
            );
            widgets::text_right(
                r,
                card.right() - 30.,
                y + 30.,
                &format::bytes(g.size_mb as f64 * 1_048_576.),
                19.,
                Weight::Regular,
                MUTED,
            );
            widgets::progress(
                r,
                Rect::new(card.x + 30., y + 58., card.w - 60., 6.),
                g.progress as f64,
                ACCENT,
            );
        }
        if queue.len() > start + fit {
            widgets::text_right(
                r,
                card.right() - 30.,
                card.y + 40.,
                &format!("+{} more", queue.len() - start - fit),
                SMALL,
                Weight::Regular,
                FAINT,
            );
        }
    }

    fn draw_history(&mut self, r: &mut Renderer, ctx: &Ctx, card: Rect, o: &Overview) {
        let body = widgets::card(r, ctx.icons, card, "time-outline", "From NZBGet", "History");
        if self.list == 1 {
            r.rounded(Rect::new(card.x, card.y, 5., 40.), 2.5, ACCENT);
        }
        if let Some(error) = &o.history_error {
            widgets::fitted(
                r,
                card.x + 30.,
                body + 10.,
                error,
                SMALL,
                Weight::Regular,
                RED,
                card.w - 60.,
            );
            return;
        }
        if o.history.is_empty() {
            widgets::text(
                r,
                card.x + 30.,
                body + 10.,
                "Nothing yet",
                BODY,
                Weight::Regular,
                MUTED,
            );
            return;
        }
        let fit = ((card.bottom() - body - 16.) / ROW).floor().max(1.) as usize;
        let start = self.offset[1].min(o.history.len().saturating_sub(1));
        for (n, h) in o.history.iter().skip(start).take(fit).enumerate() {
            let y = body - 6. + n as f32 * ROW;
            widgets::fitted(
                r,
                card.x + 30.,
                y,
                &h.name,
                SMALL,
                Weight::Semibold,
                TEXT,
                card.w - 60.,
            );
            let mut sub = history_label(h);
            if !h.category.is_empty() {
                sub = format!("{sub} · {}", h.category);
            }
            sub = format!("{sub} · {}", format::bytes(h.size_mb as f64 * 1_048_576.));
            widgets::fitted(
                r,
                card.x + 30.,
                y + 30.,
                &sub,
                19.,
                Weight::Regular,
                history_color(&h.group),
                card.w - 60.,
            );
        }
    }
}
