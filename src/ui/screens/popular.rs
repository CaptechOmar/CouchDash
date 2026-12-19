//! The "Popular" strip at the top of the dashboard: one featured title with its story, then
//! posters. It mixes Seerr's trending and popular lists and shows each title once.
use super::common::public_poster;
use super::online::Row;
use crate::core::config::ServiceKind;
use crate::domain::discover::{Title, TmdbList};
use crate::domain::seerr::MediaType;
use crate::graphics::renderer::{Rect, Renderer, Weight};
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
const POSTER_W: f32 = ART_H / 1.5;
const GAP: f32 = 24.;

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

/// Width of the featured title: wide, but never so wide that no poster fits beside it.
fn hero_width(strip: f32) -> f32 {
    (strip - POSTER_W - 2. * GAP).clamp(520., 780.)
}

/// Where item `n` sits, with the strip scrolled by `offset`.
fn item_rect(row: Rect, n: usize, offset: f32) -> Rect {
    let hero = hero_width(row.w);
    if n == 0 {
        Rect::new(row.x - offset, row.y, hero, ART_H)
    } else {
        let x = row.x + hero + GAP + (n - 1) as f32 * (POSTER_W + GAP) - offset;
        Rect::new(x, row.y, POSTER_W, ART_H)
    }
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
        if on {
            ring = Some((at, 18.));
        }
        crate::ui::hit(at, zone, n);
        let texture = public_poster(ctx, title.poster.as_deref());
        if n == 0 {
            hero(r, ctx, at, title, tag, texture, on);
        } else {
            match texture {
                Some(t) => r.image(t, at, 18., TEXT),
                None => {
                    r.rounded(at, 18., PANEL_HI);
                    ctx.icons.draw(
                        r,
                        "film-outline",
                        Rect::new(at.x + at.w / 2. - 32., at.y + 60., 64., 64.),
                        FAINT,
                    );
                }
            }
            // The name sits on a dark fade at the bottom of the poster.
            let fade = Rect::new(at.x, at.bottom() - 110., at.w, 110.);
            r.gradient(fade, 18., BG.alpha(0.), BG.alpha(0.88));
            let lines = widgets::wrap(r, &title.title, SMALL, Weight::Semibold, at.w - 28., 2);
            let mut y = at.bottom() - 18. - lines.len() as f32 * 27.;
            for line in &lines {
                widgets::text(r, at.x + 14., y, line, SMALL, Weight::Semibold, TEXT);
                y += 27.;
            }
        }
    }
    r.pop_clip();
    ring
}

/// The featured title: its story on the left and its poster on the right.
fn hero(
    r: &mut Renderer,
    ctx: &Ctx,
    at: Rect,
    title: &Title,
    tag: &str,
    texture: Option<crate::graphics::renderer::Texture>,
    on: bool,
) {
    r.gradient(at, 18., CARD_TOP, CARD_BOTTOM);
    let art = Rect::new(at.right() - POSTER_W, at.y, POSTER_W, at.h);
    match texture {
        Some(t) => r.image(t, art, 18., TEXT),
        None => r.rounded(art, 18., PANEL_HI),
    }
    let x = at.x + 30.;
    let w = at.w - POSTER_W - 60.;
    let kind = match title.kind {
        MediaType::Movie => "Movie",
        MediaType::Tv => "Series",
    };
    widgets::text(
        r,
        x,
        at.y + 20.,
        &format!("{tag} · {kind}"),
        SMALL,
        Weight::Regular,
        MUTED,
    );
    widgets::fitted(
        r,
        x,
        at.y + 52.,
        &title.title,
        TITLE,
        Weight::Semibold,
        TEXT,
        w,
    );
    let mut meta = vec![title.year.clone()];
    if !title.certification.trim().is_empty() {
        meta.push(title.certification.trim().to_owned());
    }
    if title.rating > 0. {
        meta.push(format!("{:.1} rating", title.rating));
    }
    meta.retain(|m| !m.is_empty() && m != "0");
    widgets::fitted(
        r,
        x,
        at.y + 112.,
        &meta.join(" · "),
        SMALL,
        Weight::Regular,
        MUTED,
        w,
    );
    let story = widgets::wrap(r, &title.overview, SMALL, Weight::Regular, w, 3);
    for (i, line) in story.iter().enumerate() {
        widgets::text(
            r,
            x,
            at.y + 150. + i as f32 * 28.,
            line,
            SMALL,
            Weight::Regular,
            MUTED,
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
        Rect::new(x, at.bottom() - 30. - 64., bw, 64.),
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
