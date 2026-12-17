//! Prowlarr: the indexers with their state and usage, and the app's health warnings. Read-only.
use super::common::{not_set_up, not_set_up_key};
use crate::core::config::ServiceKind;
use crate::domain::prowlarr::{self, Health, Indexer, IndexerState, Overview};
use crate::graphics::renderer::{Color, Rect, Renderer, Weight};
use crate::ui::{Action, Ctx, Hit, Key, Screen, format, jobs::Loader, theme::*, widgets, zone};

const KIND: ServiceKind = ServiceKind::Prowlarr;
const ROW: f32 = 76.;

pub fn load(ctx: &mut Ctx, loader: &mut Loader<Overview>, every: f64) {
    loader.poll(ctx.jobs);
    if ctx.configured(KIND) && loader.due(ctx.jobs, ctx.time, every) {
        let c = ctx.config(KIND).clone();
        loader.request(ctx.jobs, ctx.time, move |t| {
            prowlarr::overview(t, &c, format::now())
        });
    }
}

/// "3 indexers blocked", "Health warnings" or "All indexers healthy", with its colour.
pub fn status_label(o: &Overview) -> (String, Color) {
    let blocked = o.count(IndexerState::Blocked);
    if blocked > 0 {
        (
            format!(
                "{blocked} indexer{} blocked",
                if blocked == 1 { "" } else { "s" }
            ),
            ORANGE,
        )
    } else if o.health.iter().any(|h| h.level == "error") {
        ("Health errors".into(), RED)
    } else if !o.health.is_empty() {
        ("Health warnings".into(), ORANGE)
    } else if o.indexers.is_empty() {
        ("No indexers".into(), MUTED)
    } else {
        ("All indexers healthy".into(), ACCENT)
    }
}

/// 1234 -> "1.2k", 2_500_000 -> "2.5M".
fn compact(n: i64) -> String {
    match n {
        n if n >= 1_000_000 => format!("{:.1}M", n as f64 / 1e6),
        n if n >= 10_000 => format!("{}k", n / 1000),
        n if n >= 1000 => format!("{:.1}k", n as f64 / 1e3),
        n => n.to_string(),
    }
}

fn state_color(state: IndexerState) -> Color {
    match state {
        IndexerState::Ok => ACCENT,
        IndexerState::Blocked => ORANGE,
        IndexerState::Disabled => MUTED,
    }
}

fn state_label(state: IndexerState) -> &'static str {
    match state {
        IndexerState::Ok => "Working",
        IndexerState::Blocked => "Blocked",
        IndexerState::Disabled => "Off",
    }
}

fn indexer_sub(x: &Indexer) -> String {
    let mut parts: Vec<String> = vec![x.protocol.label().into()];
    if !x.privacy.is_empty() {
        parts.push(x.privacy.clone());
    }
    if x.state == IndexerState::Blocked {
        let when = format::when(&x.blocked_until, format::now());
        if !when.is_empty() {
            parts.push(format!("blocked until {}", when.to_lowercase()));
        }
    } else if let Some(u) = &x.usage {
        parts.push(format!("{} queries", compact(u.queries)));
        parts.push(format!("{} grabs", compact(u.grabs)));
        if u.failed_queries + u.failed_grabs > 0 {
            parts.push(format!(
                "{} failed",
                compact(u.failed_queries + u.failed_grabs)
            ));
        }
        if u.average_ms > 0 {
            parts.push(format!("{} ms", u.average_ms));
        }
    }
    parts.join(" · ")
}

fn health_color(h: &Health) -> Color {
    if h.level == "error" { RED } else { ORANGE }
}

#[derive(Default)]
pub struct Prowlarr {
    data: Loader<Overview>,
    /// 0 = indexers, 1 = health.
    list: usize,
    offset: [usize; 2],
}

impl Prowlarr {
    fn len(&self, list: usize) -> usize {
        self.data.data.as_ref().map_or(0, |o| {
            if list == 0 {
                o.indexers.len()
            } else {
                o.health.len()
            }
        })
    }
}

impl Screen for Prowlarr {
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
        let last = self.len(self.list).saturating_sub(1);
        match key {
            Key::Left if self.list == 0 => return Action::FocusRail,
            Key::Left => self.list = 0,
            Key::Right => self.list = 1,
            Key::Back => return Action::FocusRail,
            Key::Up => self.offset[self.list] = self.offset[self.list].saturating_sub(1),
            Key::Down => self.offset[self.list] = (self.offset[self.list] + 1).min(last),
            Key::PageUp => self.offset[self.list] = self.offset[self.list].saturating_sub(5),
            Key::PageDown => self.offset[self.list] = (self.offset[self.list] + 5).min(last),
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        widgets::heading(r, CONTENT.x, TOP, "Prowlarr");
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

        let total = o.totals();
        let on = o.indexers.len() - o.count(IndexerState::Disabled);
        let average = o.average_ms();
        let blocked = o.count(IndexerState::Blocked);
        let tiles = [
            (format!("{on} of {}", o.indexers.len()), "Indexers on", TEXT),
            (
                blocked.to_string(),
                "Blocked",
                if blocked > 0 { ORANGE } else { TEXT },
            ),
            (compact(total.queries), "Searches", TEXT),
            (compact(total.grabs), "Grabs", TEXT),
            (
                if average > 0 {
                    format!("{average} ms")
                } else {
                    "–".into()
                },
                "Average response",
                MUTED,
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
        let note = o
            .note
            .clone()
            .unwrap_or_else(|| "Searches and grabs are Prowlarr's own totals".into());
        widgets::fitted(
            r,
            CONTENT.x,
            y + 130.,
            &note,
            SMALL,
            Weight::Regular,
            if o.note.is_some() { ORANGE } else { MUTED },
            CONTENT.w,
        );

        let left = Rect::new(CONTENT.x, 330., CONTENT.w * 0.62, 710.);
        let right = Rect::new(
            left.right() + 24.,
            330.,
            CONTENT.right() - left.right() - 24.,
            710.,
        );
        self.draw_indexers(r, ctx, left, &o.indexers);
        self.draw_health(r, ctx, right, &o.health);
    }
}

impl Prowlarr {
    fn draw_indexers(&mut self, r: &mut Renderer, ctx: &Ctx, card: Rect, list: &[Indexer]) {
        let body = widgets::card(
            r,
            ctx.icons,
            card,
            "search-outline",
            "From Prowlarr",
            "Indexers",
        );
        if self.list == 0 {
            r.rounded(Rect::new(card.x, card.y, 5., 40.), 2.5, ACCENT);
        }
        if list.is_empty() {
            widgets::text(
                r,
                card.x + 30.,
                body + 10.,
                "No indexers added yet",
                BODY,
                Weight::Regular,
                MUTED,
            );
            return;
        }
        let fit = ((card.bottom() - body - 16.) / ROW).floor().max(1.) as usize;
        let start = self.offset[0].min(list.len().saturating_sub(1));
        for (n, x) in list.iter().skip(start).take(fit).enumerate() {
            let y = body - 6. + n as f32 * ROW;
            widgets::fitted(
                r,
                card.x + 30.,
                y,
                &x.name,
                SMALL,
                Weight::Semibold,
                TEXT,
                card.w - 200.,
            );
            widgets::text_right(
                r,
                card.right() - 30.,
                y,
                state_label(x.state),
                SMALL,
                Weight::Semibold,
                state_color(x.state),
            );
            widgets::fitted(
                r,
                card.x + 30.,
                y + 30.,
                &indexer_sub(x),
                19.,
                Weight::Regular,
                MUTED,
                card.w - 60.,
            );
        }
        if list.len() > start + fit {
            widgets::text_right(
                r,
                card.right() - 30.,
                card.y + 40.,
                &format!("+{} more", list.len() - start - fit),
                SMALL,
                Weight::Regular,
                FAINT,
            );
        }
    }

    fn draw_health(&mut self, r: &mut Renderer, ctx: &Ctx, card: Rect, health: &[Health]) {
        let body = widgets::card(
            r,
            ctx.icons,
            card,
            "pulse-outline",
            "From Prowlarr",
            "Health",
        );
        if self.list == 1 {
            r.rounded(Rect::new(card.x, card.y, 5., 40.), 2.5, ACCENT);
        }
        if health.is_empty() {
            widgets::text(
                r,
                card.x + 30.,
                body + 10.,
                "No warnings",
                BODY,
                Weight::Regular,
                MUTED,
            );
            return;
        }
        let fit = ((card.bottom() - body - 16.) / ROW).floor().max(1.) as usize;
        let start = self.offset[1].min(health.len().saturating_sub(1));
        for (n, h) in health.iter().skip(start).take(fit).enumerate() {
            let y = body - 6. + n as f32 * ROW;
            let title = if h.source.is_empty() {
                "Prowlarr"
            } else {
                &h.source
            };
            widgets::fitted(
                r,
                card.x + 30.,
                y,
                title,
                SMALL,
                Weight::Semibold,
                TEXT,
                card.w - 60.,
            );
            widgets::fitted(
                r,
                card.x + 30.,
                y + 30.,
                &h.message,
                19.,
                Weight::Regular,
                health_color(h),
                card.w - 60.,
            );
        }
    }
}
