//! Tautulli: who is watching now, the recent watch history and the library sizes. Read-only.
use super::common::{not_set_up, not_set_up_key};
use crate::core::config::ServiceKind;
use crate::domain::tautulli::{self, Activity, Library, Overview, Play, Session};
use crate::graphics::renderer::{Color, Rect, Renderer, Weight};
use crate::ui::{Action, Ctx, Hit, Key, Screen, format, jobs::Loader, theme::*, widgets, zone};

const KIND: ServiceKind = ServiceKind::Tautulli;
const ROW: f32 = 76.;
/// Now playing, recently watched, libraries.
const LISTS: usize = 3;

pub fn load(ctx: &mut Ctx, loader: &mut Loader<Overview>, every: f64) {
    loader.poll(ctx.jobs);
    if ctx.configured(KIND) && loader.due(ctx.jobs, ctx.time, every) {
        let c = ctx.config(KIND).clone();
        loader.request(ctx.jobs, ctx.time, move |t| tautulli::overview(t, &c));
    }
}

/// "2 watching", "Nobody watching", with its colour.
pub fn status_label(a: &Activity) -> (String, Color) {
    match a.sessions.len() {
        0 => ("Nobody watching".into(), MUTED),
        n => (format!("{n} watching"), ACCENT),
    }
}

fn state_label(state: &str) -> (&'static str, Color) {
    match state {
        "playing" => ("Playing", ACCENT),
        "paused" => ("Paused", ORANGE),
        "buffering" => ("Buffering", ORANGE),
        _ => ("Active", MUTED),
    }
}

fn session_sub(x: &Session) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !x.user.is_empty() {
        parts.push(x.user.clone());
    }
    parts.push(format!("{}%", x.percent));
    if !x.decision.is_empty() {
        parts.push(x.decision.clone());
    }
    if !x.player.is_empty() {
        parts.push(x.player.clone());
    }
    if x.bandwidth_kbps > 0 {
        parts.push(tautulli::bandwidth(x.bandwidth_kbps));
    }
    parts.join(" · ")
}

fn play_sub(x: &Play) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !x.user.is_empty() {
        parts.push(x.user.clone());
    }
    parts.push(if x.watched {
        "Watched".into()
    } else {
        format!("{}%", x.percent)
    });
    parts.join(" · ")
}

#[derive(Default)]
pub struct Tautulli {
    data: Loader<Overview>,
    list: usize,
    offset: [usize; LISTS],
}

impl Tautulli {
    fn len(&self, list: usize) -> usize {
        self.data.data.as_ref().map_or(0, |o| match list {
            0 => o.activity.sessions.len(),
            1 => o.history.len(),
            _ => o.libraries.len(),
        })
    }
}

impl Screen for Tautulli {
    fn update(&mut self, ctx: &mut Ctx) {
        // Short interval: "now playing" should follow what happens in the living room.
        load(ctx, &mut self.data, 10.);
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
        let list = self.list;
        match key {
            Key::Left if list == 0 => return Action::FocusRail,
            Key::Left => self.list -= 1,
            Key::Right => self.list = (list + 1).min(LISTS - 1),
            Key::Back => return Action::FocusRail,
            Key::Up => self.offset[list] = self.offset[list].saturating_sub(1),
            Key::Down => self.offset[list] = (self.offset[list] + 1).min(last),
            Key::PageUp => self.offset[list] = self.offset[list].saturating_sub(5),
            Key::PageDown => self.offset[list] = (self.offset[list] + 5).min(last),
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        widgets::heading(r, CONTENT.x, TOP, "Tautulli");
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
        let (label, color) = status_label(&o.activity);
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

        let a = &o.activity;
        let tiles = [
            (a.sessions.len().to_string(), "Watching now", TEXT),
            (
                (a.direct_play + a.direct_stream).to_string(),
                "Direct",
                TEXT,
            ),
            (
                a.transcode.to_string(),
                "Transcoding",
                if a.transcode > 0 { ORANGE } else { TEXT },
            ),
            (
                if a.total_kbps > 0 {
                    tautulli::bandwidth(a.total_kbps)
                } else {
                    "–".into()
                },
                "Bandwidth",
                MUTED,
            ),
        ];
        let y = 160.;
        let w = (CONTENT.w - 3. * 20.) / 4.;
        for (n, (value, label, color)) in tiles.iter().enumerate() {
            let rect = Rect::new(CONTENT.x + n as f32 * (w + 20.), y, w, 110.);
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
        let note = o.note.clone().unwrap_or_else(|| {
            "Bandwidth is what Tautulli reports for the streams in progress".into()
        });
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

        let left_w = CONTENT.w * 0.62;
        let playing = Rect::new(CONTENT.x, 330., left_w, 310.);
        let history = Rect::new(CONTENT.x, 660., left_w, 380.);
        let libraries = Rect::new(
            CONTENT.x + left_w + 24.,
            330.,
            CONTENT.w - left_w - 24.,
            710.,
        );
        self.draw_sessions(r, ctx, playing, &o.activity.sessions);
        self.draw_history(r, ctx, history, &o.history);
        self.draw_libraries(r, ctx, libraries, &o.libraries);
    }
}

impl Tautulli {
    /// Draws the card and returns how many rows fit and where the first row starts.
    fn frame(
        &self,
        r: &mut Renderer,
        ctx: &Ctx,
        card: Rect,
        (icon, title, empty): (&str, &str, &str),
        list: usize,
        len: usize,
    ) -> Option<(usize, usize, f32)> {
        let body = widgets::card(r, ctx.icons, card, icon, "From Tautulli", title);
        if self.list == list {
            r.rounded(Rect::new(card.x, card.y, 5., 40.), 2.5, ACCENT);
        }
        if len == 0 {
            widgets::text(
                r,
                card.x + 30.,
                body + 10.,
                empty,
                BODY,
                Weight::Regular,
                MUTED,
            );
            return None;
        }
        let fit = ((card.bottom() - body - 16.) / ROW).floor().max(1.) as usize;
        let start = self.offset[list].min(len - 1);
        if len > start + fit {
            widgets::text_right(
                r,
                card.right() - 30.,
                card.y + 40.,
                &format!("+{} more", len - start - fit),
                SMALL,
                Weight::Regular,
                FAINT,
            );
        }
        Some((start, fit, body - 6.))
    }

    fn draw_sessions(&mut self, r: &mut Renderer, ctx: &Ctx, card: Rect, list: &[Session]) {
        let Some((start, fit, top)) = self.frame(
            r,
            ctx,
            card,
            ("play", "Now playing", "Nobody is watching"),
            0,
            list.len(),
        ) else {
            return;
        };
        for (n, x) in list.iter().skip(start).take(fit).enumerate() {
            let y = top + n as f32 * ROW;
            let (state, color) = state_label(&x.state);
            widgets::fitted(
                r,
                card.x + 30.,
                y,
                &x.title,
                SMALL,
                Weight::Semibold,
                TEXT,
                card.w - 220.,
            );
            widgets::text_right(
                r,
                card.right() - 30.,
                y,
                state,
                SMALL,
                Weight::Semibold,
                color,
            );
            widgets::fitted(
                r,
                card.x + 30.,
                y + 30.,
                &session_sub(x),
                19.,
                Weight::Regular,
                MUTED,
                card.w - 60.,
            );
        }
    }

    fn draw_history(&mut self, r: &mut Renderer, ctx: &Ctx, card: Rect, list: &[Play]) {
        let Some((start, fit, top)) = self.frame(
            r,
            ctx,
            card,
            ("time-outline", "Recently watched", "Nothing watched yet"),
            1,
            list.len(),
        ) else {
            return;
        };
        let now = format::now().unix_timestamp();
        for (n, x) in list.iter().skip(start).take(fit).enumerate() {
            let y = top + n as f32 * ROW;
            widgets::fitted(
                r,
                card.x + 30.,
                y,
                &x.title,
                SMALL,
                Weight::Semibold,
                TEXT,
                card.w - 260.,
            );
            if x.started > 0 {
                widgets::text_right(
                    r,
                    card.right() - 30.,
                    y,
                    &format::ago_seconds(now - x.started),
                    SMALL,
                    Weight::Regular,
                    FAINT,
                );
            }
            widgets::fitted(
                r,
                card.x + 30.,
                y + 30.,
                &play_sub(x),
                19.,
                Weight::Regular,
                MUTED,
                card.w - 60.,
            );
        }
    }

    fn draw_libraries(&mut self, r: &mut Renderer, ctx: &Ctx, card: Rect, list: &[Library]) {
        let Some((start, fit, top)) = self.frame(
            r,
            ctx,
            card,
            ("albums-outline", "Libraries", "No libraries"),
            2,
            list.len(),
        ) else {
            return;
        };
        for (n, x) in list.iter().skip(start).take(fit).enumerate() {
            let y = top + n as f32 * ROW;
            widgets::fitted(
                r,
                card.x + 30.,
                y,
                &x.name,
                SMALL,
                Weight::Semibold,
                TEXT,
                card.w - 60.,
            );
            widgets::fitted(
                r,
                card.x + 30.,
                y + 30.,
                &x.summary(),
                19.,
                Weight::Regular,
                MUTED,
                card.w - 60.,
            );
        }
    }
}
