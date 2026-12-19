//! The "Popular" strip at the top of the dashboard: one featured title with its story, then
//! posters. It mixes Seerr's trending and popular lists and shows each title once.
use super::common::public_poster;
use super::online::Row;
use crate::core::config::ServiceKind;
use crate::domain::discover::{Title, TmdbList};
use crate::domain::seerr::MediaType;
use crate::graphics::renderer::{Color, Rect, Renderer, Texture, Weight};
use crate::ui::{Ctx, theme::*, widgets};
use std::collections::HashSet;

/// The lists the strip draws from, in the order they take turns. The first two are trending.
pub const SOURCES: [Row; 4] = [
    Row::Tmdb(TmdbList::TrendingMovies),
    Row::Tmdb(TmdbList::TrendingSeries),
    Row::Tmdb(TmdbList::PopularMovies),
    Row::Tmdb(TmdbList::PopularSeries),
];

/// Most titles in the strip.
const LIMIT: usize = 16;
/// Height of the strip's row of art.
pub const ART_H: f32 = 300.;
/// Wide cards beside the featured title.
const CARD_W: f32 = 470.;
const GAP: f32 = 24.;
const HERO_RADIUS: f32 = 26.;
const CARD_RADIUS: f32 = 22.;
/// The featured card's own dark base, which the backdrop fades into.
const HERO_BASE: Color = Color::rgb(0x12161c);

/// The titles of `lists`, taking one from each in turn, every title once however many lists it is
/// in. Each comes with where it was first found: "Trending" or "Popular".
pub fn merge<'a>(lists: &[Vec<&'a Title>]) -> Vec<(&'a Title, &'static str)> {
    let mut seen: HashSet<(&'static str, i64, String)> = HashSet::new();
    let mut out = Vec::new();
    let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
    for n in 0..longest {
        for (l, list) in lists.iter().enumerate() {
            let Some(t) = list.get(n) else { continue };
            // Without a TMDB id the name and year have to do.
            let key = if t.tmdb > 0 {
                (t.kind.key(), t.tmdb, String::new())
            } else {
                (
                    t.kind.key(),
                    0,
                    format!("{}|{}", t.title.to_lowercase(), t.year),
                )
            };
            if seen.insert(key) {
                out.push((*t, if l < 2 { "Trending" } else { "Popular" }));
            }
        }
    }
    out.truncate(LIMIT);
    out
}

/// Width of the featured title: wide, but never so wide that no card shows beside it.
fn hero_width(strip: f32) -> f32 {
    (strip - CARD_W * 0.6 - GAP).clamp(520., 840.)
}

/// Where item `n` sits, with the strip scrolled by `offset`.
fn item_rect(row: Rect, n: usize, offset: f32) -> Rect {
    let hero = hero_width(row.w);
    if n == 0 {
        Rect::new(row.x - offset, row.y, hero, ART_H)
    } else {
        let x = row.x + hero + GAP + (n - 1) as f32 * (CARD_W + GAP) - offset;
        Rect::new(x, row.y, CARD_W, ART_H)
    }
}

/// The wide art of a title, or its poster when TMDB has no backdrop (or it is still loading).
fn art(ctx: &mut Ctx, title: &Title) -> Option<Texture> {
    public_poster(ctx, title.backdrop.as_deref())
        .or_else(|| public_poster(ctx, title.poster.as_deref()))
}

/// Draws the strip and returns the focus ring's target.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    r: &mut Renderer,
    ctx: &mut Ctx,
    rect: Rect,
    items: &[(&Title, &'static str)],
    column: usize,
    focused: bool,
    scroll: &mut widgets::Scroll,
    zone: u16,
) -> Option<(Rect, f32)> {
    widgets::text(r, rect.x, rect.y, "Popular", H2, Weight::Semibold, TEXT);
    let row = Rect::new(rect.x, rect.y + 62., rect.w, ART_H);
    let column = column.min(items.len().saturating_sub(1));
    let (start, end) = {
        let a = item_rect(row, column, 0.);
        (a.x - row.x, a.right() - row.x)
    };
    scroll.follow(start, end, row.w);
    scroll.step();
    let offset = scroll.offset;
    let mut ring = None;
    r.push_clip(Rect::new(
        row.x - 12.,
        row.y - 12.,
        row.w + 24.,
        row.h + 24.,
    ));
    for (n, (title, tag)) in items.iter().enumerate() {
        let at = item_rect(row, n, offset);
        if at.right() < row.x - 20. || at.x > row.right() + 20. {
            continue;
        }
        let on = focused && n == column;
        let radius = if n == 0 { HERO_RADIUS } else { CARD_RADIUS };
        if on {
            ring = Some((at, radius));
        }
        crate::ui::hit(at, zone, n);
        let texture = art(ctx, title);
        if n == 0 {
            hero(r, ctx, at, title, tag, texture, on);
        } else {
            card(r, ctx, at, title, texture);
        }
    }
    r.pop_clip();
    ring
}

/// A wide card: the art with the name on a fade at the bottom and a faint glass edge.
fn card(r: &mut Renderer, ctx: &Ctx, at: Rect, title: &Title, texture: Option<Texture>) {
    match texture {
        Some(t) => r.image(t, at, CARD_RADIUS, TEXT),
        None => {
            r.rounded(at, CARD_RADIUS, PANEL_HI);
            ctx.icons.draw(
                r,
                "film-outline",
                Rect::new(at.x + at.w / 2. - 32., at.y + 90., 64., 64.),
                FAINT,
            );
        }
    }
    let fade = Rect::new(at.x, at.bottom() - 130., at.w, 130.);
    r.gradient(fade, CARD_RADIUS, BG.alpha(0.), BG.alpha(0.85));
    let lines = widgets::wrap(r, &title.title, BODY, Weight::Semibold, at.w - 44., 2);
    let mut y = at.bottom() - 24. - lines.len() as f32 * 32.;
    for line in &lines {
        widgets::text(r, at.x + 22., y, line, BODY, Weight::Semibold, TEXT);
        y += 32.;
    }
    r.border(at, CARD_RADIUS, 2., TEXT.alpha(0.16));
}

/// The featured title. Its art fills the card and fades into the dark base on the left, where
/// the story sits, so the card takes on the colours of the film.
fn hero(
    r: &mut Renderer,
    ctx: &Ctx,
    at: Rect,
    title: &Title,
    tag: &str,
    texture: Option<Texture>,
    on: bool,
) {
    r.rounded(at, HERO_RADIUS, HERO_BASE);
    let art = Rect::new(at.x + at.w * 0.28, at.y, at.w * 0.72, at.h);
    match texture {
        Some(t) => r.image(t, art, HERO_RADIUS, TEXT),
        None => r.rounded(art, HERO_RADIUS, PANEL_HI),
    }
    // Left to right the base melts into the art; a little darkness along the bottom keeps the
    // buttons readable.
    let melt = Rect::new(art.x - 2., at.y, art.w * 0.62, at.h);
    r.gradient_h(melt, HERO_RADIUS, HERO_BASE, HERO_BASE.alpha(0.));
    r.gradient(
        Rect::new(at.x, at.y + at.h * 0.45, at.w, at.h * 0.55),
        HERO_RADIUS,
        HERO_BASE.alpha(0.),
        HERO_BASE.alpha(0.6),
    );
    r.border(at, HERO_RADIUS, 2., TEXT.alpha(0.18));

    let x = at.x + 34.;
    let w = at.w * 0.54;
    let kind = match title.kind {
        MediaType::Movie => "Movies",
        MediaType::Tv => "Series",
    };
    widgets::text(
        r,
        x,
        at.y + 26.,
        &format!("{tag} {kind}"),
        SMALL,
        Weight::Regular,
        MUTED,
    );
    widgets::fitted(
        r,
        x,
        at.y + 56.,
        &title.title,
        TITLE,
        Weight::Semibold,
        TEXT,
        w,
    );
    // Year, age rating, and the audience score with a dot in its colour.
    let mut meta = vec![title.year.clone()];
    if !title.certification.trim().is_empty() {
        meta.push(title.certification.trim().to_owned());
    }
    meta.retain(|m| !m.is_empty() && m != "0");
    let mut mx = x;
    let line = meta.join(" · ");
    if !line.is_empty() {
        widgets::fitted(r, mx, at.y + 118., &line, SMALL, Weight::Regular, MUTED, w);
        mx += r.measure(&line, SMALL, Weight::Regular) + 18.;
    }
    if title.rating > 0. {
        let dot = if title.rating >= 7. {
            ACCENT
        } else if title.rating >= 5. {
            DASH_YELLOW
        } else {
            RED
        };
        r.rounded(Rect::new(mx, at.y + 127., 12., 12.), 6., dot);
        widgets::text(
            r,
            mx + 22.,
            at.y + 118.,
            &format!("{:.0}% Rating", title.rating * 10.),
            SMALL,
            Weight::Regular,
            MUTED,
        );
    }
    let story = widgets::wrap(r, &title.overview, SMALL, Weight::Regular, w, 3);
    for (i, line) in story.iter().enumerate() {
        widgets::text(
            r,
            x,
            at.y + 158. + i as f32 * 28.,
            line,
            SMALL,
            Weight::Regular,
            TEXT.alpha(0.78),
        );
    }
    let label = match title.kind {
        MediaType::Movie if ctx.configured(ServiceKind::Radarr) => "Add movie",
        MediaType::Tv if ctx.configured(ServiceKind::Sonarr) => "Add series",
        _ => "Request title",
    };
    let bw = widgets::button_width(r, "star-outline", label);
    widgets::button(
        r,
        ctx.icons,
        Rect::new(x, at.bottom() - 28. - 64., bw, 64.),
        "star-outline",
        label,
        on,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(kind: MediaType, tmdb: i64, name: &str) -> Title {
        Title {
            kind,
            tmdb,
            tvdb: 0,
            title: name.into(),
            year: "2024".into(),
            overview: String::new(),
            poster: None,
            rating: 0.,
            certification: String::new(),
            backdrop: None,
        }
    }

    #[test]
    fn titles_in_several_lists_show_once() {
        let dune = title(MediaType::Movie, 1, "Dune");
        let furiosa = title(MediaType::Movie, 2, "Furiosa");
        let show = title(MediaType::Tv, 1, "Same id, a series");
        let lists = [
            vec![&dune, &furiosa],
            vec![&show],
            vec![&furiosa, &dune],
            vec![],
        ];
        let merged = merge(&lists);
        let names: Vec<&str> = merged.iter().map(|(t, _)| t.title.as_str()).collect();
        assert_eq!(names, ["Dune", "Same id, a series", "Furiosa"]);
        // Each title keeps the tag of the list that reached it first.
        let tags: Vec<&str> = merged.iter().map(|(_, tag)| *tag).collect();
        assert_eq!(tags, ["Trending", "Trending", "Popular"]);
    }

    #[test]
    fn titles_without_an_id_are_matched_by_name_and_year() {
        let a = title(MediaType::Movie, 0, "Some Film");
        let b = title(MediaType::Movie, 0, "some film");
        let merged = merge(&[vec![&a], vec![], vec![&b], vec![]]);
        assert_eq!(merged.len(), 1);
    }

    #[test]
    fn the_strip_is_capped() {
        let many: Vec<Title> = (1..40)
            .map(|n| title(MediaType::Movie, n, "Film"))
            .collect();
        let refs: Vec<&Title> = many.iter().collect();
        assert_eq!(merge(&[refs, vec![], vec![], vec![]]).len(), LIMIT);
    }
}
