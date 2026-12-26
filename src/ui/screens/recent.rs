//! "Recent requests": a strip of small cards, one per Seerr request, newest first. Each card has
//! the title's backdrop behind it, the release year, the title, who asked (picture and name),
//! the request's state and the poster. The focused card grows a little, easing in and out.
use super::common::public_poster;
use crate::core::config::ServiceKind;
use crate::domain::seerr::{Outcome, Request};
use crate::graphics::renderer::{Color, Rect, Renderer, Texture, Weight};
use crate::ui::images::Source;
use crate::ui::{Ctx, theme::*, widgets};
use std::time::Instant;

/// How many requests the strip loads.
pub const TAKE: usize = 12;
const CARD_W: f32 = 580.;
const CARD_H: f32 = 270.;
const GAP: f32 = 24.;
const RADIUS: f32 = 26.;
const POSTER_W: f32 = 156.;
const POSTER_H: f32 = 234.;
/// Height of the whole strip, with room for a focused card to grow into.
pub const HEIGHT: f32 = 64. + CARD_H + 36.;
/// Pixels a focused card grows on every side.
const GROW: f32 = 10.;

#[derive(Default)]
pub struct State {
    grows: Vec<f32>,
    last: Option<Instant>,
}

/// The requester's picture: a path on Seerr itself (through its API key) or a public URL.
fn avatar(ctx: &mut Ctx, url: &str) -> Option<Texture> {
    let key = format!("avatar:{url}");
    let seerr = ctx.config(ServiceKind::Seerr).clone();
    let url = url.to_owned();
    ctx.images.get(ctx.jobs, &key, || {
        Some(if url.starts_with('/') {
            Source::Service(seerr, url)
        } else {
            Source::Public(url)
        })
    })
}

fn tone(outcome: Outcome) -> Color {
    match outcome {
        Outcome::Available => Color::rgb(0x22a559),
        Outcome::Processing => Color::rgb(0x6f7cf0),
        Outcome::Pending => ORANGE,
        Outcome::Declined => RED,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    r: &mut Renderer,
    ctx: &mut Ctx,
    rect: Rect,
    items: &[Request],
    column: usize,
    focused: bool,
    scroll: &mut widgets::Scroll,
    state: &mut State,
    zone: u16,
) {
    ctx.icons
        .draw(r, "seerr", Rect::new(rect.x, rect.y, 40., 40.), TEXT);
    widgets::text(
        r,
        rect.x + 54.,
        rect.y,
        "Recent requests",
        H2,
        Weight::Semibold,
        TEXT,
    );
    let row = Rect::new(rect.x, rect.y + 64. + GROW, rect.w, CARD_H);
    let column = column.min(items.len().saturating_sub(1));
    let now = Instant::now();
    let dt = state
        .last
        .map_or(1. / 60., |t| now.duration_since(t).as_secs_f32());
    state.last = Some(now);
    let k = 1. - (-crate::ui::step_dt(dt) * 14.).exp();
    state.grows.resize(items.len(), 0.);
    for (n, g) in state.grows.iter_mut().enumerate() {
        let goal = if focused && n == column { 1. } else { 0. };
        *g += (goal - *g) * k;
        if (goal - *g).abs() < 0.003 {
            *g = goal;
        } else {
            crate::ui::busy();
        }
    }
    let step = CARD_W + GAP;
    scroll.follow(
        column as f32 * step - GROW,
        column as f32 * step + CARD_W + GROW,
        row.w,
    );
    scroll.step();
    r.push_clip(Rect::new(
        row.x - 16.,
        row.y - 16.,
        row.w + 32.,
        row.h + 32.,
    ));
    for (n, request) in items.iter().enumerate() {
        let plain = Rect::new(
            row.x + n as f32 * step - scroll.offset,
            row.y,
            CARD_W,
            CARD_H,
        );
        if plain.right() < row.x - 40. || plain.x > row.right() + 40. {
            continue;
        }
        crate::ui::hit(plain, zone, n);
        let grow = state.grows[n];
        let by = GROW * grow;
        let at = Rect::new(
            plain.x - by,
            plain.y - by,
            plain.w + 2. * by,
            plain.h + 2. * by,
        );
        paint(r, ctx, at, request, grow);
    }
    r.pop_clip();
}

fn paint(r: &mut Renderer, ctx: &mut Ctx, at: Rect, request: &Request, grow: f32) {
    r.rounded(at, RADIUS, PANEL);
    let art = public_poster(ctx, request.backdrop.as_deref())
        .or_else(|| public_poster(ctx, request.poster.as_deref()));
    if let Some(art) = art {
        r.image(art, at, RADIUS, Color::rgb(0xffffff));
    }
    // The art stays visible on the right, and fades to a dark base behind the writing.
    r.gradient_h(at, RADIUS, BG.alpha(0.9), BG.alpha(0.5));
    r.border(at, RADIUS, 2., TEXT.alpha(0.14 + 0.24 * grow));

    let poster = Rect::new(
        at.right() - 24. - POSTER_W,
        at.y + (at.h - POSTER_H) / 2.,
        POSTER_W,
        POSTER_H,
    );
    if let Some(p) = public_poster(ctx, request.poster.as_deref()) {
        r.image(p, poster, 14., Color::rgb(0xffffff));
    } else {
        r.rounded(poster, 14., PANEL_HI);
    }

    let x = at.x + 28.;
    let width = poster.x - x - 20.;
    widgets::text(
        r,
        x,
        at.y + 26.,
        &request.year,
        SMALL,
        Weight::Regular,
        TEXT.alpha(0.85),
    );
    widgets::fitted(
        r,
        x,
        at.y + 56.,
        &request.title,
        H2,
        Weight::Semibold,
        TEXT,
        width,
    );

    // Who asked: picture (or their initial) and name.
    let face = Rect::new(x, at.y + 118., 44., 44.);
    let picture = request.avatar.as_deref().and_then(|url| avatar(ctx, url));
    match picture {
        Some(t) => r.image(t, face, 22., Color::rgb(0xffffff)),
        None => {
            r.rounded(face, 22., ACCENT.alpha(0.35));
            let initial: String = request
                .requested_by
                .chars()
                .next()
                .map(|c| c.to_uppercase().collect())
                .unwrap_or_default();
            let w = r.measure(&initial, BODY, Weight::Semibold);
            widgets::text(
                r,
                face.x + (face.w - w) / 2.,
                face.y + 7.,
                &initial,
                BODY,
                Weight::Semibold,
                TEXT,
            );
        }
    }
    widgets::fitted(
        r,
        face.right() + 14.,
        face.y + 8.,
        &request.requested_by,
        BODY,
        Weight::Semibold,
        TEXT.alpha(0.7),
        width - 58.,
    );

    // The state, as a pill.
    let (outcome, label) = request.outcome();
    let color = tone(outcome);
    let y = at.y + 186.;
    widgets::text(
        r,
        x,
        y + 6.,
        "Status",
        BODY,
        Weight::Semibold,
        TEXT.alpha(0.55),
    );
    let sw = r.measure("Status", BODY, Weight::Semibold);
    let lw = r.measure(label, SMALL, Weight::Semibold);
    // A processing request carries a small ring after the label: how much has downloaded, or a
    // turning arc while that is not known.
    let ring = if outcome == Outcome::Processing {
        36.
    } else {
        0.
    };
    let pill = Rect::new(
        x + sw + 14.,
        y,
        (lw + 32. + ring).min(width - sw - 14.),
        40.,
    );
    if outcome == Outcome::Processing {
        r.rounded(pill, 20., color.alpha(0.22));
        r.border(pill, 20., 2., color);
    } else {
        r.rounded(pill, 20., color);
    }
    widgets::fitted(
        r,
        pill.x + 16.,
        pill.y + 7.,
        label,
        SMALL,
        Weight::Semibold,
        TEXT,
        pill.w - 24. - ring,
    );
    if ring > 0. {
        progress_ring(
            r,
            (pill.right() - 26., pill.y + 20.),
            request.progress,
            ctx.time,
        );
    }
}

/// A small ring at `center`: filled clockwise from the top to `progress`, or a quarter arc
/// turning round while the progress is unknown.
pub(super) fn progress_ring(
    r: &mut Renderer,
    center: (f32, f32),
    progress: Option<f32>,
    time: f64,
) {
    const RADIUS: f32 = 10.;
    let arc = |from: f32, sweep: f32| -> Vec<(f32, f32)> {
        let steps = ((sweep / std::f32::consts::TAU) * 40.).ceil().max(2.) as usize;
        (0..=steps)
            .map(|n| {
                let angle = from + sweep * n as f32 / steps as f32;
                (
                    center.0 + RADIUS * angle.cos(),
                    center.1 + RADIUS * angle.sin(),
                )
            })
            .collect()
    };
    let top = -std::f32::consts::FRAC_PI_2;
    r.polyline(&arc(top, std::f32::consts::TAU), 3.5, TEXT.alpha(0.25));
    match progress {
        Some(p) => {
            if p > 0.01 {
                r.polyline(&arc(top, std::f32::consts::TAU * p.min(1.)), 3.5, TEXT);
            }
        }
        None => {
            let turn = (time * 3.) as f32;
            r.polyline(&arc(turn, std::f32::consts::FRAC_PI_2), 3.5, TEXT);
            crate::ui::busy();
        }
    }
}
