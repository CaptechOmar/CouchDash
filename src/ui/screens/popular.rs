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
use std::collections::{HashMap, HashSet};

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
/// Height of a card that is not open; the open one is `ART_H` tall, so it stands taller.
const CLOSED_H: f32 = 340.;
/// Width of a card that is not open.
const CARD_W: f32 = 560.;
const GAP: f32 = 24.;
const RADIUS: f32 = 28.;
const BUTTON_RADIUS: f32 = 20.;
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
    /// Which button is focused on the open card: 0 request, 1 watchlist.
    pub button: usize,
    /// The pointer is over a card (not one of its buttons): OK opens the title's page.
    pub body: bool,
    /// How far each card is open (0 closed, 1 open), easing towards the card in view.
    opens: Vec<f32>,
    last_frame: Option<std::time::Instant>,
    shown: usize,
    /// Details already fetched, by title, and the last one asked for.
    infos: HashMap<(&'static str, i64), HeroInfo>,
    asked: Option<((&'static str, i64), f64)>,
    epoch: u64,
    active: f64,
    stepped: f64,
    info: Loader<HeroInfo>,
    watch: Loader<Vec<(MediaType, i64)>>,
    /// Where requests can go (quality profiles, folders): films, then series.
    options: [Loader<seerr::RequestOptions>; 2],
    backdrop: super::common::Backdrop,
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
        self.infos.get(&(t.kind.key(), t.tmdb))
    }

    /// Loads what the featured card needs and, once the strip has been left alone for a while,
    /// moves `column` along (back to the start after the last title).
    pub fn update(&mut self, ctx: &mut Ctx, hero: Option<&Title>, len: usize, column: &mut usize) {
        let now = ctx.time;
        if self.active == 0. {
            self.active = now;
            self.stepped = now;
        }
        if self.info.poll(ctx.jobs)
            && let Some(d) = self.info.data.clone()
        {
            self.infos.insert((d.kind.key(), d.tmdb), d);
        }
        self.watch.poll(ctx.jobs);
        // Anything changed on the server may have changed a request: ask again.
        if ctx.jobs.epoch != self.epoch {
            self.epoch = ctx.jobs.epoch;
            self.infos.clear();
            self.asked = None;
        }
        if len > 1 && now - self.active > IDLE && now - self.stepped > STEP {
            *column = (*column + 1) % len;
            self.stepped = now;
        }
        if !ctx.configured(ServiceKind::Seerr) {
            return;
        }
        let c = ctx.config(ServiceKind::Seerr).clone();
        if let Some(t) = hero.filter(|t| t.tmdb > 0) {
            let key = (t.kind.key(), t.tmdb);
            let stale = self.asked.is_none_or(|(k, at)| {
                k != key || (!self.infos.contains_key(&key) && now - at > 15.)
            });
            if !self.infos.contains_key(&key) && stale && !self.info.loading() {
                self.asked = Some((key, now));
                let (kind, id) = (t.kind, t.tmdb);
                let c = c.clone();
                self.info
                    .request(ctx.jobs, now, move |tr| seerr::hero_info(tr, &c, kind, id));
            }
        }
        for (n, kind) in [MediaType::Movie, MediaType::Tv].into_iter().enumerate() {
            self.options[n].poll(ctx.jobs);
            if self.options[n].due(ctx.jobs, now, 1800.) {
                let c = c.clone();
                self.options[n].request(ctx.jobs, now, move |tr| {
                    seerr::request_options(tr, &c, kind)
                });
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
                    seerr::watchlist_remove(tr, &c, kind, id)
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
                let options = self.options[usize::from(kind == MediaType::Tv)]
                    .data
                    .clone();
                super::title::request_flow(ctx, kind, id, &name, Vec::new(), options)
            }
        })
    }

    /// Paints the page background: the blurred art of `url`, easing from the one before it.
    pub fn background(&mut self, r: &mut Renderer, ctx: &mut Ctx, url: Option<&str>) {
        if let Some(url) = url {
            super::common::set_ambient(url);
        }
        self.backdrop.paint(r, ctx, url);
    }
}

/// Width of a card that is fully open: wide, but never so wide that no card shows beside it.
fn open_width(strip: f32) -> f32 {
    (strip - CARD_W * 0.5 - GAP).clamp(560., 980.)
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

/// Draws the strip. There is no focus ring: the card in view opens up, with its own faint edge,
/// and the others close, all easing smoothly; the strip scrolls along with them.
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
) {
    widgets::text(r, rect.x, rect.y, "Popular", H2, Weight::Semibold, TEXT);
    let row = Rect::new(rect.x, rect.y + 64., rect.w, ART_H);
    let column = column.min(items.len().saturating_sub(1));
    if column != state.shown {
        state.shown = column;
        state.button = 0;
    }
    // Every card eases towards open (the one in view) or closed, whatever the frame rate.
    let now = std::time::Instant::now();
    let dt = state
        .last_frame
        .map_or(1. / 60., |t| now.duration_since(t).as_secs_f32());
    let dt = crate::ui::step_dt(dt);
    state.last_frame = Some(now);
    let k = 1. - (-dt * 11.).exp();
    state.opens.resize(items.len(), 0.);
    for (n, open) in state.opens.iter_mut().enumerate() {
        let goal = if n == column { 1. } else { 0. };
        *open += (goal - *open) * k;
        if (goal - *open).abs() < 0.002 {
            *open = goal;
        } else {
            crate::ui::busy();
        }
    }
    let wide = open_width(row.w);
    let width = |open: f32| CARD_W + (wide - CARD_W) * open;
    // Keep the open card in view; it is placed as if the others were closed.
    let start = column as f32 * (CARD_W + GAP);
    scroll.follow(start, start + wide, row.w);
    scroll.step();
    r.push_clip(Rect::new(row.x - 8., row.y - 8., row.w + 16., row.h + 16.));
    let mut x = row.x - scroll.offset;
    for (n, (title, tag)) in items.iter().enumerate() {
        let open = state.opens[n];
        let h = CLOSED_H + (ART_H - CLOSED_H) * open;
        let at = Rect::new(x, row.y + (ART_H - h) / 2., width(open), h);
        x += at.w + GAP;
        if at.right() < row.x - 40. {
            continue;
        }
        if at.x > row.right() + 40. {
            break;
        }
        crate::ui::hit(at, zone, n);
        let texture = art(ctx, title);
        let on = focused && n == column;
        paint(r, ctx, at, open, title, tag, texture, on, state, zone);
    }
    r.pop_clip();
}

/// A frosted-glass button: a blurred window onto the card's art with a light tint when idle,
/// solid light when it has focus. `frost` is the blurred art and the frame it was fitted to.
#[allow(clippy::too_many_arguments)]
pub(super) fn glass_button(
    r: &mut Renderer,
    ctx: &Ctx,
    rect: Rect,
    icon: &str,
    label: &str,
    focused: bool,
    alpha: f32,
    frost: Option<(Texture, Rect)>,
) {
    let (fill, ink) = if focused {
        (TEXT.alpha(0.92 * alpha), BG.alpha(alpha))
    } else {
        (TEXT.alpha(0.12 * alpha), TEXT.alpha(alpha))
    };
    if !focused {
        r.rounded(rect, BUTTON_RADIUS, BG.alpha(0.35 * alpha));
        if let Some((t, frame)) = frost {
            r.image_part(t, frame, rect, BUTTON_RADIUS, TEXT.alpha(0.75 * alpha));
        }
    }
    r.rounded(rect, BUTTON_RADIUS, fill);
    if !focused {
        r.border(rect, BUTTON_RADIUS, 1.5, TEXT.alpha(0.16 * alpha));
    }
    let tw = r.measure(label, BODY, Weight::Semibold);
    let x = rect.x + (rect.w - tw - 40.) / 2.;
    ctx.icons.draw(
        r,
        icon,
        Rect::new(x, rect.y + rect.h / 2. - 15., 30., 30.),
        ink,
    );
    widgets::text(
        r,
        x + 40.,
        rect.y + rect.h / 2. - 16.,
        label,
        BODY,
        Weight::Semibold,
        ink,
    );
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

/// One card, `open` of the way from a closed card (art and name) to an open one (the story,
/// its details and the buttons). The art fills a closed card and, as it opens, gives way on the
/// left to a dark base that it fades into, so the card takes on the colours of the film.
#[allow(clippy::too_many_arguments)]
fn paint(
    r: &mut Renderer,
    ctx: &mut Ctx,
    at: Rect,
    open: f32,
    title: &Title,
    tag: &str,
    texture: Option<Texture>,
    on: bool,
    state: &State,
    zone: u16,
) {
    let info = state.info_for(title);
    // The solid part of an open card takes a dark shade of its art's left edge, so the two
    // blend into one.
    let base = texture.map_or(HERO_BASE, |t| {
        let c = |v: u8, floor: f32| (f32::from(v) / 255. * 0.42 + floor).min(1.);
        Color(
            c(t.edge[0], 0.03),
            c(t.edge[1], 0.035),
            c(t.edge[2], 0.045),
            1.,
        )
    });
    r.rounded(at, RADIUS, base);
    let art = Rect::new(
        at.x + at.w * 0.30 * open,
        at.y,
        at.w * (1. - 0.30 * open),
        at.h,
    );
    match texture {
        Some(t) => r.image(t, art, RADIUS, TEXT),
        None => {
            r.rounded(art, RADIUS, PANEL_HI);
            ctx.icons.draw(
                r,
                "film-outline",
                Rect::new(art.x + art.w / 2. - 32., at.y + 140., 64., 64.),
                FAINT,
            );
        }
    }
    // Closed: the name on a fade at the bottom.
    let closed = 1. - open;
    if closed > 0.01 {
        r.gradient(
            Rect::new(at.x, at.bottom() - 150., at.w, 150.),
            RADIUS,
            BG.alpha(0.),
            BG.alpha(0.85 * closed),
        );
        widgets::text(
            r,
            at.x + 26.,
            at.bottom() - 112.,
            tag,
            SMALL,
            Weight::Regular,
            TEXT.alpha(0.7 * closed),
        );
        let lines = widgets::wrap(r, &title.title, BODY, Weight::Semibold, at.w - 52., 2);
        let mut y = at.bottom() - 26. - lines.len() as f32 * 32.;
        for line in &lines {
            widgets::text(
                r,
                at.x + 26.,
                y,
                line,
                BODY,
                Weight::Semibold,
                TEXT.alpha(closed),
            );
            y += 32.;
        }
    }
    // Open: the base melts into the art, and a little darkness along the bottom keeps the
    // buttons readable.
    if open > 0.01 {
        let melt = Rect::new(art.x - 2., at.y, art.w * 0.7, at.h);
        r.gradient_h(melt, RADIUS, base.alpha(open), base.alpha(0.));
        r.gradient_h(
            Rect::new(at.x, at.y, at.w * 0.62, at.h),
            RADIUS,
            base.alpha(0.55 * open),
            base.alpha(0.),
        );
        r.gradient(
            Rect::new(at.x, at.y + at.h * 0.5, at.w, at.h * 0.5),
            RADIUS,
            base.alpha(0.),
            base.alpha(0.6 * open),
        );
    }
    let edge = if on && open > 0.5 {
        0.38
    } else {
        0.12 + 0.12 * open
    };
    r.border(at, RADIUS, 2., TEXT.alpha(edge));

    // The story shows once the card is mostly open.
    let a = ((open - 0.55) / 0.45).clamp(0., 1.);
    if a < 0.02 {
        return;
    }
    r.push_clip(at);
    let x = at.x + 36.;
    let w = open_width(at.w * 2.).min(at.w) * 0.58;
    let kind = match title.kind {
        MediaType::Movie => "Movies",
        MediaType::Tv => "Series",
    };
    let ink = |c: Color| c.alpha(c.3 * a);
    widgets::text(
        r,
        x,
        at.y + 28.,
        &format!("{tag} {kind}"),
        SMALL,
        Weight::Regular,
        ink(MUTED),
    );
    widgets::fitted(
        r,
        x,
        at.y + 58.,
        &title.title,
        TITLE,
        Weight::Semibold,
        ink(TEXT),
        w,
    );

    // Year, category, duration and age rating, then the critics' score.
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
            ink(MUTED),
            room,
        );
        mx += r.measure(&line, SMALL, Weight::Regular).min(room) + 20.;
    }
    // The critics' score from Rotten Tomatoes (with its tomato), else TMDB's audience score.
    match (info.and_then(|i| i.rotten), title.rating) {
        (Some(rt), _) => {
            ctx.icons.draw(
                r,
                "rotten-tomatoes",
                Rect::new(mx, at.y + 121., 30., 30.),
                Color(1., 1., 1., a),
            );
            widgets::text(
                r,
                mx + 40.,
                at.y + 124.,
                &format!("{rt}%"),
                SMALL,
                Weight::Semibold,
                ink(TEXT),
            );
        }
        (None, rating) if rating > 0. => {
            let label = format!("{:.0}% Rating", rating * 10.);
            widgets::text(
                r,
                mx,
                at.y + 124.,
                &label,
                SMALL,
                Weight::Regular,
                ink(MUTED),
            );
        }
        _ => {}
    }

    // Whether it has been requested, approved, sent on.
    let mut y = at.y + 164.;
    let parts = request_line(title, info);
    if !parts.is_empty() {
        let mut px = x;
        for (k, (text, color)) in parts.iter().enumerate() {
            if k > 0 {
                widgets::text(r, px, y, "\u{b7}", SMALL, Weight::Regular, ink(FAINT));
                px += 24.;
            }
            widgets::text(r, px, y, text, SMALL, Weight::Regular, ink(*color));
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
            TEXT.alpha(0.8 * a),
        );
    }

    let status = info.map_or(title.status, |i| i.status);
    let (icon, label) = match status {
        2 | 3 => ("time-outline", "Requested"),
        4 | 5 => ("checkmark-circle-outline", "Available"),
        _ => ("request", "Request title"),
    };
    let (wicon, wlabel) = if state.on_watchlist(title) {
        ("watchlist", "On watchlist")
    } else {
        ("watchlist", "Add to watchlist")
    };
    let b1 = Rect::new(x, top, widgets::button_width(r, icon, label), 64.);
    let b2 = Rect::new(
        b1.right() + 16.,
        top,
        widgets::button_width(r, wicon, wlabel),
        64.,
    );
    let frost = soft_art(ctx, backdrop_of(title)).map(|t| (t, art));
    glass_button(r, ctx, b1, icon, label, on && state.button == 0, a, frost);
    glass_button(r, ctx, b2, wicon, wlabel, on && state.button == 1, a, frost);
    if open > 0.9 {
        crate::ui::hit(b1, zone, BUTTON_HIT);
        crate::ui::hit(b2, zone, BUTTON_HIT + 1);
    }
    r.pop_clip();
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
