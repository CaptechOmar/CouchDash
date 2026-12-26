//! Horizontal shelves for the Seerr page: poster rows and tile rows (genres, studios, networks).
//! Cards use the frosted style; the focused one grows a little, easing in and out.
use super::common::public_poster;
use crate::graphics::renderer::{Color, Rect, Renderer, Weight};
use crate::ui::{Ctx, theme::*, widgets};
use std::time::Instant;

pub const POSTER_W: f32 = 190.;
pub const POSTER_H: f32 = 285.;
pub const TILE_W: f32 = 380.;
pub const TILE_H: f32 = 150.;
const GAP: f32 = 28.;
const GROW: f32 = 12.;
/// Height of a poster shelf, title included.
pub const POSTERS_HEIGHT: f32 = 64. + POSTER_H + 2. * GROW + 96.;
/// Height of a tile shelf, title included.
pub const TILES_HEIGHT: f32 = 64. + TILE_H + 2. * GROW + 40.;

#[derive(Default)]
pub struct State {
    grows: Vec<f32>,
    last: Option<Instant>,
}

impl State {
    fn ease(&mut self, len: usize, column: usize, focused: bool) {
        let now = Instant::now();
        let dt = self
            .last
            .map_or(1. / 60., |t| now.duration_since(t).as_secs_f32());
        self.last = Some(now);
        let k = 1. - (-crate::ui::step_dt(dt) * 14.).exp();
        self.grows.resize(len, 0.);
        for (n, g) in self.grows.iter_mut().enumerate() {
            let goal = if focused && n == column { 1. } else { 0. };
            *g += (goal - *g) * k;
            if (goal - *g).abs() < 0.003 {
                *g = goal;
            } else {
                crate::ui::busy();
            }
        }
    }
}

/// What a poster card shows.
pub struct Poster<'a> {
    pub poster: Option<&'a str>,
    pub title: &'a str,
    pub sub: String,
    pub series: bool,
    /// Whether to show the MOVIE / SERIES badge (people have none).
    pub badge: bool,
    /// Seerr's availability status (0 when nothing is known).
    pub status: i64,
}

#[allow(clippy::too_many_arguments)]
pub fn posters(
    r: &mut Renderer,
    ctx: &mut Ctx,
    rect: Rect,
    title: &str,
    items: &[Poster],
    column: usize,
    focused: bool,
    scroll: &mut widgets::Scroll,
    state: &mut State,
    zone: u16,
) {
    posters_row(
        r, ctx, rect, title, items, false, column, focused, scroll, state, zone,
    );
}

/// A row of posters that ends with a "See More" card (the last column).
#[allow(clippy::too_many_arguments)]
pub fn posters_more(
    r: &mut Renderer,
    ctx: &mut Ctx,
    rect: Rect,
    title: &str,
    items: &[Poster],
    column: usize,
    focused: bool,
    scroll: &mut widgets::Scroll,
    state: &mut State,
    zone: u16,
) {
    posters_row(
        r, ctx, rect, title, items, true, column, focused, scroll, state, zone,
    );
}

#[allow(clippy::too_many_arguments)]
fn posters_row(
    r: &mut Renderer,
    ctx: &mut Ctx,
    rect: Rect,
    title: &str,
    items: &[Poster],
    more: bool,
    column: usize,
    focused: bool,
    scroll: &mut widgets::Scroll,
    state: &mut State,
    zone: u16,
) {
    widgets::text(r, rect.x, rect.y, title, H2, Weight::Semibold, TEXT);
    let row = Rect::new(rect.x, rect.y + 64. + GROW, rect.w, POSTER_H);
    let total = items.len() + usize::from(more);
    let column = column.min(total.saturating_sub(1));
    state.ease(total, column, focused);
    let step = POSTER_W + GAP;
    scroll.follow(
        column as f32 * step - GROW,
        column as f32 * step + POSTER_W + GROW,
        row.w,
    );
    scroll.step();
    r.push_clip(Rect::new(
        row.x - 20.,
        row.y - 20.,
        row.w + 40.,
        POSTERS_HEIGHT,
    ));
    for (n, item) in items.iter().enumerate() {
        let plain = Rect::new(
            row.x + n as f32 * step - scroll.offset,
            row.y,
            POSTER_W,
            POSTER_H,
        );
        if plain.right() < row.x - 40. || plain.x > row.right() + 40. {
            continue;
        }
        crate::ui::hit(plain, zone, n);
        poster_card(r, ctx, plain, item, state.grows[n], None);
    }
    if more {
        let n = items.len();
        let plain = Rect::new(
            row.x + n as f32 * step - scroll.offset,
            row.y,
            POSTER_W,
            POSTER_H,
        );
        if plain.right() >= row.x - 40. && plain.x <= row.right() + 40. {
            crate::ui::hit(plain, zone, n);
            see_more(r, ctx, plain, items, state.grows[n]);
        }
    }
    r.pop_clip();
}

/// The closing card of a row: four of its posters, dimmed, under a round arrow and "See More".
fn see_more(r: &mut Renderer, ctx: &mut Ctx, plain: Rect, items: &[Poster], grow: f32) {
    let by = GROW * grow;
    let at = Rect::new(
        plain.x - by,
        plain.y - by,
        plain.w + 2. * by,
        plain.h + 2. * by,
    );
    widgets::frost(r, at);
    let cell = (at.w - 36. - 10.) / 2.;
    for (n, item) in items.iter().take(4).enumerate() {
        let spot = Rect::new(
            at.x + 18. + (n % 2) as f32 * (cell + 10.),
            at.y + 18. + (n / 2) as f32 * ((at.h - 36. - 10.) / 2. + 10.),
            cell,
            (at.h - 36. - 10.) / 2.,
        );
        match public_poster(ctx, item.poster) {
            Some(t) => r.image(t, spot, 10., Color::rgb(0xffffff).alpha(0.4)),
            None => r.rounded(spot, 10., TEXT.alpha(0.08)),
        }
    }
    r.border(at, 18., 2., TEXT.alpha(0.16 + 0.3 * grow));
    let centre = (at.x + at.w / 2., at.y + at.h / 2.);
    let disc = Rect::new(centre.0 - 36., centre.1 - 56., 72., 72.);
    r.rounded(disc, 36., TEXT);
    ctx.icons.draw_centred(
        r,
        "chevron-forward-outline",
        Rect::new(disc.x + 16., disc.y + 16., 40., 40.),
        BG,
    );
    let label = "See More";
    let w = r.measure(label, SMALL, Weight::Semibold);
    widgets::text(
        r,
        centre.0 - w / 2.,
        centre.1 + 30.,
        label,
        SMALL,
        Weight::Semibold,
        TEXT,
    );
}

/// One poster card at `plain` (its resting rectangle), grown by `grow` (0 to 1). `label` fades the
/// name and year under it in (0 to 1); `None` shows them as the shelves do.
pub fn poster_card(
    r: &mut Renderer,
    ctx: &mut Ctx,
    plain: Rect,
    item: &Poster,
    grow: f32,
    label: Option<f32>,
) {
    let by = GROW * grow;
    let at = Rect::new(
        plain.x - by,
        plain.y - by,
        plain.w + 2. * by,
        plain.h + 2. * by,
    );
    match public_poster(ctx, item.poster) {
        Some(t) => r.image(t, at, 18., Color::rgb(0xffffff)),
        None => {
            widgets::frost(r, at);
            widgets::fitted(
                r,
                at.x + 16.,
                at.y + at.h / 2. - 16.,
                item.title,
                BODY,
                Weight::Semibold,
                TEXT,
                at.w - 32.,
            );
        }
    }
    r.border(at, 18., 2., TEXT.alpha(0.16 + 0.3 * grow));
    // Kind badge and availability mark.
    if item.badge {
        let (label, tint) = if item.series {
            ("SERIES", Color::rgb(0x8b5cf6))
        } else {
            ("MOVIE", Color::rgb(0x3b6cf0))
        };
        let bw = r.measure(label, 18., Weight::Semibold) + 24.;
        let badge = Rect::new(at.x + 12., at.y + 12., bw, 30.);
        r.rounded(badge, 10., tint.alpha(0.9));
        widgets::text(
            r,
            badge.x + 12.,
            badge.y + 3.,
            label,
            18.,
            Weight::Semibold,
            TEXT,
        );
    }
    let mark = match item.status {
        5 => Some(("checkmark-outline", Color::rgb(0x22a559))),
        4 => Some(("checkmark-outline", BLUE)),
        2 | 3 => Some(("time-outline", Color::rgb(0x6f7cf0))),
        _ => None,
    };
    if let Some((icon, color)) = mark {
        let m = Rect::new(at.right() - 46., at.y + 12., 34., 34.);
        r.rounded(m, 17., color);
        ctx.icons
            .draw(r, icon, Rect::new(m.x + 6., m.y + 6., 22., 22.), TEXT);
    }
    // Name and year under the poster; `label` is how visible they are (None: always).
    let shown = label.unwrap_or(1.);
    if shown > 0.01 {
        let ty = plain.bottom() + GROW + 12.;
        let fade = label.unwrap_or(0.5 + 0.5 * grow);
        widgets::fitted(
            r,
            plain.x,
            ty,
            item.title,
            SMALL,
            Weight::Semibold,
            TEXT.alpha(fade),
            POSTER_W,
        );
        widgets::fitted(
            r,
            plain.x,
            ty + 28.,
            &item.sub,
            20.,
            Weight::Regular,
            MUTED.alpha(label.unwrap_or(1.)),
            POSTER_W,
        );
    }
}

const TINTS: [Color; 6] = [
    Color::rgb(0xe5534b),
    Color::rgb(0x8b5cf6),
    Color::rgb(0x3b9cf0),
    Color::rgb(0x22a559),
    Color::rgb(0xf0a53a),
    Color::rgb(0xd1559b),
];

/// One tile of a genre, studio or network row.
pub struct Tile<'a> {
    pub label: &'a str,
    /// A backdrop for a genre card, or the logo of a studio or network.
    pub image: Option<&'a str>,
    pub logo: bool,
}

/// A row of named tiles (genres, studios, networks).
#[allow(clippy::too_many_arguments)]
pub fn tiles(
    r: &mut Renderer,
    ctx: &mut Ctx,
    rect: Rect,
    title: &str,
    items: &[Tile],
    column: usize,
    focused: bool,
    scroll: &mut widgets::Scroll,
    state: &mut State,
    zone: u16,
) {
    widgets::text(r, rect.x, rect.y, title, H2, Weight::Semibold, TEXT);
    let row = Rect::new(rect.x, rect.y + 64. + GROW, rect.w, TILE_H);
    let column = column.min(items.len().saturating_sub(1));
    state.ease(items.len(), column, focused);
    let step = TILE_W + GAP;
    scroll.follow(
        column as f32 * step - GROW,
        column as f32 * step + TILE_W + GROW,
        row.w,
    );
    scroll.step();
    r.push_clip(Rect::new(
        row.x - 20.,
        row.y - 20.,
        row.w + 40.,
        TILES_HEIGHT,
    ));
    for (n, tile) in items.iter().enumerate() {
        let label = tile.label;
        let plain = Rect::new(
            row.x + n as f32 * step - scroll.offset,
            row.y,
            TILE_W,
            TILE_H,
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
        let tint = TINTS[n % TINTS.len()];
        let art = if tile.logo {
            super::common::public_logo(ctx, tile.image)
        } else {
            public_poster(ctx, tile.image)
        };
        match art {
            // A studio or network: its logo, white, on the frosted tile.
            Some(logo) if tile.logo => {
                widgets::frost(r, at);
                let room = (at.w - 120., at.h - 56.);
                let k = (room.0 / logo.width as f32).min(room.1 / logo.height as f32);
                let (lw, lh) = (logo.width as f32 * k, logo.height as f32 * k);
                let spot = Rect::new(at.x + (at.w - lw) / 2., at.y + (at.h - lh) / 2., lw, lh);
                r.image(logo, spot, 0., TEXT.alpha(0.92));
            }
            // A genre: a backdrop under the genre's colour, with the name over it.
            Some(picture) => {
                r.image(picture, at, RADIUS, Color::rgb(0xffffff));
                r.rounded(at, RADIUS, tint.alpha(0.62));
            }
            None => {
                widgets::frost(r, at);
                r.rounded(at, RADIUS, tint.alpha(0.28));
            }
        }
        r.border(at, RADIUS, 2., TEXT.alpha(0.16 + 0.3 * grow));
        if !tile.logo || art.is_none() {
            let w = r.measure(label, H2, Weight::Semibold).min(at.w - 40.);
            widgets::fitted(
                r,
                at.x + (at.w - w) / 2.,
                at.y + at.h / 2. - 20.,
                label,
                H2,
                Weight::Semibold,
                TEXT,
                at.w - 40.,
            );
        }
    }
    r.pop_clip();
}
