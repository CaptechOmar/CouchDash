//! The "Popular" strip at the top of the dashboard: a large featured title with its story and
//! two buttons (request it in Seerr, add it to the watchlist), then wide cards. It mixes
//! Seerr's trending and popular lists, shows each title once, keeps requested titles in, drifts
//! along by itself when left alone and lends its art, blurred, to the page behind it.
use super::common::{public_poster, soft_art};
use super::online::Row;
use crate::core::config::ServiceKind;
use crate::domain::discover::{Title, TmdbList};
use crate::domain::seerr::{self, HeroInfo, MediaType};
use crate::graphics::renderer::{Color, Rect, Renderer, Texture, Weight};
use crate::ui::{Action, Ctx, jobs::Loader, theme::*, widgets};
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
pub const ART_H: f32 = 410.;
/// Wide cards beside the featured title.
const CARD_W: f32 = 520.;
const GAP: f32 = 24.;
const HERO_RADIUS: f32 = 26.;
const CARD_RADIUS: f32 = 22.;
/// How far the focused card grows on every side.
const GROW: f32 = 16.;
/// The featured card's own dark base, which the backdrop fades into.
const HERO_BASE: Color = Color::rgb(0x12161c);
/// Seconds of stillness before the strip moves by itself, and between its steps.
const IDLE: f64 = 10.;
const STEP: f64 = 5.;
/// Hit index of the featured card's buttons (plus the button number).
pub const BUTTON_HIT: usize = 1000;

/// What the strip remembers between frames.
#[derive(Default)]
pub struct State {
    /// Which button is focused on the featured card: 0 request, 1 watchlist.
    pub button: usize,
    grow: f32,
    shown: usize,
    active: f64,
    stepped: f64,
    info: Loader<HeroInfo>,
    watch: Loader<Vec<(MediaType, i64)>>,
    background: Option<String>,
    previous: Option<String>,
    fade: f32,
}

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

impl State {
    /// The user did something with the strip.
    pub fn touch(&mut self, now: f64) {
        self.active = now;
        self.stepped = now;
    }

    fn on_watchlist(&self, t: &Title) -> bool {
        self.watch
            .data
            .iter()
            .flatten()
            .any(|(k, id)| *k == t.kind && *id == t.tmdb)
    }

    fn info_for(&self, t: &Title) -> Option<&HeroInfo> {
        self.info
            .data
            .as_ref()
            .filter(|i| i.kind == t.kind && i.tmdb == t.tmdb)
    }

    /// Loads what the featured card needs and, once the strip has been left alone for a while,
    /// moves `column` along (back to the start after the last title).
    pub fn update(&mut self, ctx: &mut Ctx, hero: Option<&Title>, len: usize, column: &mut usize) {
        let now = ctx.time;
        if self.active == 0. {
            self.active = now;
            self.stepped = now;
        }
        self.info.poll(ctx.jobs);
        self.watch.poll(ctx.jobs);
        if len > 1 && now - self.active > IDLE && now - self.stepped > STEP {
            *column = (*column + 1) % len;
            self.stepped = now;
        }
        if !ctx.configured(ServiceKind::Seerr) {
            return;
        }
        let c = ctx.config(ServiceKind::Seerr).clone();
        if let Some(t) = hero.filter(|t| t.tmdb > 0) {
            let current = self.info_for(t).is_some();
            if self.info.due(ctx.jobs, now, if current { 60. } else { 0. }) {
                let (kind, id) = (t.kind, t.tmdb);
                let c = c.clone();
                self.info
                    .request(ctx.jobs, now, move |tr| seerr::hero_info(tr, &c, kind, id));
            }
        }
        if self.watch.due(ctx.jobs, now, 60.) {
            self.watch
                .request(ctx.jobs, now, move |tr| seerr::watchlist(tr, &c));
        }
    }

    /// OK on the featured card: the focused button. `None` when Seerr is not set up (the caller
    /// then opens the title instead).
    pub fn press(&mut self, ctx: &mut Ctx, t: &Title) -> Option<Action> {
        if !ctx.configured(ServiceKind::Seerr) || t.tmdb <= 0 {
            return None;
        }
        let c = ctx.config(ServiceKind::Seerr).clone();
        let (kind, id, name) = (t.kind, t.tmdb, t.title.clone());
        if self.button == 1 {
            if self.on_watchlist(t) {
                if let Some(list) = self.watch.data.as_mut() {
                    list.retain(|(k, i)| !(*k == kind && *i == id));
                }
                ctx.jobs.action("Removed from your watchlist", move |tr| {
                    seerr::watchlist_remove(tr, &c, id)
                });
            } else {
                if let Some(list) = self.watch.data.as_mut() {
                    list.push((kind, id));
                }
                ctx.jobs.action("Added to your watchlist", move |tr| {
                    seerr::watchlist_add(tr, &c, kind, id, &name)
                });
            }
            return Some(Action::None);
        }
        let status = self.info_for(t).map_or(t.status, |i| i.status);
        Some(match status {
            2 | 3 => Action::Toast("Already requested".into()),
            4 | 5 => Action::Toast("Already available".into()),
            _ => {
                ctx.jobs.action(format!("Requested {name}"), move |tr| {
                    seerr::request(tr, &c, kind, id, &[])
                });
                Action::None
            }
        })
    }

    /// Paints the page background: the blurred art of `url`, easing from the one before it.
    pub fn background(&mut self, r: &mut Renderer, ctx: &mut Ctx, url: Option<&str>) {
        let url = url.map(str::to_owned);
        if url != self.background {
            self.previous = self.background.take();
            self.background = url;
            self.fade = 0.;
        }
        let screen = Rect::new(0., 0., 1920., 1080.);
        if let Some(t) = soft_art(ctx, self.previous.as_deref()) {
            r.image(t, screen, 0., TEXT);
        }
        if let Some(t) = soft_art(ctx, self.background.as_deref()) {
            self.fade = (self.fade + 0.05).min(1.);
            r.image(t, screen, 0., TEXT.alpha(self.fade));
            if self.fade >= 1. {
                self.previous = None;
            }
        }
        // Dark enough for the text on top to stay readable.
        r.rounded(screen, 0., BG.alpha(0.6));
    }
}

/// Width of the featured title: wide, but never so wide that no card shows beside it.
fn hero_width(strip: f32) -> f32 {
    (strip - CARD_W * 0.5 - GAP).clamp(560., 980.)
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

fn grown(at: Rect, by: f32) -> Rect {
    Rect::new(at.x - by, at.y - by, at.w + 2. * by, at.h + 2. * by)
}

/// The wide art of a title, or its poster when TMDB has no backdrop (or it is still loading).
fn art(ctx: &mut Ctx, title: &Title) -> Option<Texture> {
    public_poster(ctx, title.backdrop.as_deref())
        .or_else(|| public_poster(ctx, title.poster.as_deref()))
}

/// The art URL the page background borrows for a title.
pub fn backdrop_of(title: &Title) -> Option<&str> {
    title.backdrop.as_deref().or(title.poster.as_deref())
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
    state: &mut State,
    zone: u16,
) -> Option<(Rect, f32)> {
    widgets::text(r, rect.x, rect.y, "Popular", H2, Weight::Semibold, TEXT);
    let row = Rect::new(rect.x, rect.y + 76., rect.w, ART_H);
    let column = column.min(items.len().saturating_sub(1));
    if column != state.shown {
        state.shown = column;
        state.grow = 0.;
    }
    state.grow += (if focused { 1. } else { 0. } - state.grow) * 0.28;
    let (start, end) = {
        let a = item_rect(row, column, 0.);
        (a.x - row.x, a.right() - row.x)
    };
    scroll.follow(start, end, row.w);
    scroll.step();
    let offset = scroll.offset;
    let mut ring = None;
    r.push_clip(Rect::new(
        row.x - GROW - 8.,
        row.y - GROW - 8.,
        row.w + 2. * GROW + 16.,
        row.h + 2. * GROW + 16.,
    ));
    for (n, (title, tag)) in items.iter().enumerate() {
        let mut at = item_rect(row, n, offset);
        if at.right() < row.x - 40. || at.x > row.right() + 40. {
            continue;
        }
        let on = focused && n == column;
        let radius = if n == 0 { HERO_RADIUS } else { CARD_RADIUS };
        crate::ui::hit(at, zone, n);
        if on {
            at = grown(at, GROW * state.grow);
            ring = Some((at, radius));
        }
        let texture = art(ctx, title);
        if n == 0 {
            hero(r, ctx, at, title, tag, texture, on, state, zone);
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
                Rect::new(at.x + at.w / 2. - 32., at.y + 130., 64., 64.),
                FAINT,
            );
        }
    }
    let fade = Rect::new(at.x, at.bottom() - 140., at.w, 140.);
    r.gradient(fade, CARD_RADIUS, BG.alpha(0.), BG.alpha(0.85));
    let lines = widgets::wrap(r, &title.title, BODY, Weight::Semibold, at.w - 44., 2);
    let mut y = at.bottom() - 24. - lines.len() as f32 * 32.;
    for line in &lines {
        widgets::text(r, at.x + 22., y, line, BODY, Weight::Semibold, TEXT);
        y += 32.;
    }
    r.border(at, CARD_RADIUS, 2., TEXT.alpha(0.16));
}

fn runtime(minutes: i64) -> String {
    if minutes >= 60 {
        format!("{}h {:02}m", minutes / 60, minutes % 60)
    } else {
        format!("{minutes}m")
    }
}

/// The request line under the meta: who asked, whether it was approved, where it went.
fn request_line(t: &Title, info: Option<&HeroInfo>) -> Vec<(String, Color)> {
    let status = info.map_or(t.status, |i| i.status);
    let mut out = Vec::new();
    if let Some(i) = info.filter(|i| !i.requests.is_empty()) {
        let n = i.requests.len();
        out.push((
            format!("Requested by {n} User{}", if n == 1 { "" } else { "s" }),
            MUTED,
        ));
        let states = |s: i64| i.requests.iter().any(|(r, _)| *r == s);
        out.push(if states(2) || states(5) {
            ("Approved".to_owned(), ACCENT)
        } else if states(1) {
            ("Pending approval".to_owned(), DASH_YELLOW)
        } else {
            ("Declined".to_owned(), RED)
        });
    } else if status == 2 {
        out.push(("Requested".to_owned(), MUTED));
    }
    match status {
        3 => out.push((
            format!(
                "Sent to {}",
                if t.kind == MediaType::Movie {
                    "Radarr"
                } else {
                    "Sonarr"
                }
            ),
            MUTED,
        )),
        4 => out.push(("Partly available".to_owned(), DASH_YELLOW)),
        5 => out.push(("Available".to_owned(), ACCENT)),
        _ => {}
    }
    out
}

/// The featured title. Its art fills the card and fades into the dark base on the left, where
/// the story sits, so the card takes on the colours of the film.
#[allow(clippy::too_many_arguments)]
fn hero(
    r: &mut Renderer,
    ctx: &Ctx,
    at: Rect,
    title: &Title,
    tag: &str,
    texture: Option<Texture>,
    on: bool,
    state: &State,
    zone: u16,
) {
    let info = state.info_for(title);
    r.rounded(at, HERO_RADIUS, HERO_BASE);
    let art = Rect::new(at.x + at.w * 0.30, at.y, at.w * 0.70, at.h);
    match texture {
        Some(t) => r.image(t, art, HERO_RADIUS, TEXT),
        None => r.rounded(art, HERO_RADIUS, PANEL_HI),
    }
    // Left to right the base melts into the art; a little darkness along the bottom keeps the
    // buttons readable.
    let melt = Rect::new(art.x - 2., at.y, art.w * 0.7, at.h);
    r.gradient_h(melt, HERO_RADIUS, HERO_BASE, HERO_BASE.alpha(0.));
    r.gradient_h(
        Rect::new(at.x, at.y, at.w * 0.62, at.h),
        HERO_RADIUS,
        HERO_BASE.alpha(0.55),
        HERO_BASE.alpha(0.),
    );
    r.gradient(
        Rect::new(at.x, at.y + at.h * 0.5, at.w, at.h * 0.5),
        HERO_RADIUS,
        HERO_BASE.alpha(0.),
        HERO_BASE.alpha(0.6),
    );
    r.border(at, HERO_RADIUS, 2., TEXT.alpha(0.18));

    let x = at.x + 36.;
    let w = at.w * 0.58;
    let kind = match title.kind {
        MediaType::Movie => "Movies",
        MediaType::Tv => "Series",
    };
    widgets::text(
        r,
        x,
        at.y + 28.,
        &format!("{tag} {kind}"),
        SMALL,
        Weight::Regular,
        MUTED,
    );
    widgets::fitted(
        r,
        x,
        at.y + 58.,
        &title.title,
        TITLE,
        Weight::Semibold,
        TEXT,
        w,
    );

    // Year, category, duration and age rating, then the critics' score with a dot in its colour.
    let mut meta = vec![title.year.clone()];
    if let Some(i) = info {
        let genres: Vec<&str> = i.genres.iter().take(2).map(String::as_str).collect();
        if !genres.is_empty() {
            meta.push(genres.join("/"));
        }
        if i.runtime > 0 {
            meta.push(runtime(i.runtime));
        }
    }
    if !title.certification.trim().is_empty() {
        meta.push(title.certification.trim().to_owned());
    }
    meta.retain(|m| !m.is_empty() && m != "0");
    let line = meta.join(" \u{b7} ");
    let mut mx = x;
    if !line.is_empty() {
        let room = w - 230.;
        widgets::fitted(
            r,
            mx,
            at.y + 124.,
            &line,
            SMALL,
            Weight::Regular,
            MUTED,
            room,
        );
        mx += r.measure(&line, SMALL, Weight::Regular).min(room) + 20.;
    }
    let score = match info.and_then(|i| i.rotten) {
        Some(rt) => Some((rt as f32, format!("{rt}% Rotten Tomatoes"), 60.)),
        None if title.rating > 0. => Some((
            title.rating as f32 * 10.,
            format!("{:.0}% Rating", title.rating * 10.),
            70.,
        )),
        None => None,
    };
    if let Some((value, label, good)) = score {
        let dot = if value >= good {
            RED
        } else if value >= 40. {
            DASH_YELLOW
        } else {
            FAINT
        };
        r.rounded(Rect::new(mx, at.y + 134., 14., 14.), 7., dot);
        widgets::text(
            r,
            mx + 24.,
            at.y + 124.,
            &label,
            SMALL,
            Weight::Regular,
            MUTED,
        );
    }

    // Whether it has been requested, approved, sent on.
    let mut y = at.y + 164.;
    let parts = request_line(title, info);
    if !parts.is_empty() {
        let mut px = x;
        for (k, (text, color)) in parts.iter().enumerate() {
            if k > 0 {
                widgets::text(r, px, y, "\u{b7}", SMALL, Weight::Regular, FAINT);
                px += 24.;
            }
            widgets::text(r, px, y, text, SMALL, Weight::Regular, *color);
            px += r.measure(text, SMALL, Weight::Regular) + 14.;
        }
        y += 40.;
    }
    // As many lines of the story as fit above the buttons.
    let top = at.bottom() - 28. - 64.;
    let lines = (((top - 14. - (y + 4.)) / 28.) as usize).clamp(1, 4);
    let story = widgets::wrap(r, &title.overview, SMALL, Weight::Regular, w, lines);
    for (i, line) in story.iter().enumerate() {
        widgets::text(
            r,
            x,
            y + 4. + i as f32 * 28.,
            line,
            SMALL,
            Weight::Regular,
            TEXT.alpha(0.8),
        );
    }

    // The buttons.
    let status = info.map_or(title.status, |i| i.status);
    let (icon, label) = match status {
        2 | 3 => ("time-outline", "Requested"),
        4 | 5 => ("checkmark-circle-outline", "Available"),
        _ => ("add-circle-outline", "Request title"),
    };
    let watching = state.on_watchlist(title);
    let (wicon, wlabel) = if watching {
        ("bookmark", "On watchlist")
    } else {
        ("bookmark-outline", "Add to watchlist")
    };
    let b1 = Rect::new(x, top, widgets::button_width(r, icon, label), 64.);
    let b2 = Rect::new(
        b1.right() + 16.,
        top,
        widgets::button_width(r, wicon, wlabel),
        64.,
    );
    widgets::button(r, ctx.icons, b1, icon, label, on && state.button == 0);
    widgets::button(r, ctx.icons, b2, wicon, wlabel, on && state.button == 1);
    crate::ui::hit(b1, zone, BUTTON_HIT);
    crate::ui::hit(b2, zone, BUTTON_HIT + 1);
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
            status: 0,
        }
    }

    #[test]
    fn runtimes_read_naturally() {
        assert_eq!(runtime(166), "2h 46m");
        assert_eq!(runtime(125), "2h 05m");
        assert_eq!(runtime(48), "48m");
    }

    #[test]
    fn the_request_line_says_who_asked_and_where_it_stands() {
        let mut t = title(MediaType::Movie, 1, "Dune");
        let info = HeroInfo {
            kind: MediaType::Movie,
            tmdb: 1,
            genres: vec![],
            runtime: 0,
            rotten: None,
            status: 3,
            requests: vec![(2, "Sam".into()), (2, "Alex".into())],
        };
        let line: Vec<String> = request_line(&t, Some(&info))
            .into_iter()
            .map(|(s, _)| s)
            .collect();
        assert_eq!(line, ["Requested by 2 Users", "Approved", "Sent to Radarr"]);
        t.status = 5;
        let line: Vec<String> = request_line(&t, None).into_iter().map(|(s, _)| s).collect();
        assert_eq!(line, ["Available"]);
        t.status = 0;
        assert!(request_line(&t, None).is_empty());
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
