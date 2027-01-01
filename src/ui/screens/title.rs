//! A movie or series from Seerr, laid out like Seerr's own page: backdrop and poster, buttons,
//! overview, key crew, a details card, keywords, seasons, then cast, recommendations and similar
//! titles as frosted poster shelves.
use super::common::public_poster;
use super::popular::glass_button;
use super::seerr::{SearchResults, SeasonPicker, status_color};
use super::shelf::{self, Poster};
use crate::core::config::ServiceKind;
use crate::domain::seerr::{
    self, Details, Episode, Media, MediaType, Ratings, RequestOptions, availability_label,
};
use crate::graphics::renderer::{Color, Rect, Renderer, Weight};
use crate::ui::{
    Action, Ctx, Key, Screen, format,
    jobs::Loader,
    menu::{Item as MenuItem, Menu},
    theme::*,
    widgets::{self, Scroll},
};

const KIND: ServiceKind = ServiceKind::Seerr;
/// Height of the backdrop, poster and buttons at the top.
const HERO: f32 = 640.;
/// Height of the crew and details block under it.
const INFO: f32 = 480.;
/// Height of the scores row at the top of the details card.
const SCORES_H: f32 = 76.;
const BETWEEN: f32 = 24.;
const SEASON_H: f32 = 84.;
const SEASON_OPEN: f32 = 76.;
const EPISODE_H: f32 = 92.;
const SEASON_GAP: f32 = 12.;
const SEASONS_HEAD: f32 = 70.;
const DETAILS_W: f32 = 600.;
const ZONE_SEASON: u16 = crate::ui::zone::CONTENT;
/// Height of the collection banner above the details card, with its gap.
const COLLECTION_H: f32 = 100.;
const ZONE_COLLECTION: u16 = crate::ui::zone::ROWS + 3;

/// A value in the details card.
enum Fact {
    Text(String),
    /// Production countries: (ISO code, name), each drawn with its flag.
    Countries(Vec<(String, String)>),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Item {
    Buttons,
    Collection,
    Season(usize),
    Cast,
    Recs,
    Similar,
}

pub struct MediaDetail {
    media: Media,
    details: Loader<Details>,
    recs: Loader<Vec<Media>>,
    similar: Loader<Vec<Media>>,
    watch: Loader<Vec<(MediaType, i64)>>,
    options: Loader<RequestOptions>,
    ratings: Loader<Ratings>,
    started: bool,
    focus: usize,
    button: usize,
    open: Vec<bool>,
    /// Each season's episodes, read when the season is first opened.
    episodes: Vec<Loader<Vec<Episode>>>,
    /// What the user just chose for the watchlist, until Seerr's own answer catches up.
    watch_now: Option<bool>,
    columns: [usize; 3],
    shelves: [shelf::State; 3],
    scrolls: [Scroll; 3],
    scroll: Scroll,
}

impl MediaDetail {
    pub fn new(media: Media) -> Self {
        Self {
            media,
            details: Loader::default(),
            recs: Loader::default(),
            similar: Loader::default(),
            watch: Loader::default(),
            options: Loader::default(),
            ratings: Loader::default(),
            started: false,
            focus: 0,
            button: 0,
            open: Vec::new(),
            episodes: Vec::new(),
            watch_now: None,
            columns: [0; 3],
            shelves: Default::default(),
            scrolls: Default::default(),
            scroll: Scroll::default(),
        }
    }

    fn shown(&self) -> Media {
        self.details
            .data
            .as_ref()
            .map_or_else(|| self.media.clone(), |d| d.media.clone())
    }

    fn on_watchlist(&self) -> bool {
        if let Some(now) = self.watch_now {
            return now;
        }
        // Seerr says so on the title itself; the watchlist page is only the fallback.
        if let Some(on) = self.details.data.as_ref().and_then(|d| d.on_watchlist) {
            return on;
        }
        self.watch
            .data
            .iter()
            .flatten()
            .any(|(k, id)| *k == self.media.kind && *id == self.media.tmdb_id)
    }

    fn collection(&self) -> Option<&(i64, String)> {
        self.details
            .data
            .as_ref()
            .and_then(|d| d.collection.as_ref())
    }

    /// The scores to show at the top of the details card: (logo, logo width, value). A score
    /// under 60% gets Rotten Tomatoes' "rotten" or "spilled" logo.
    fn scores(&self, media: &Media) -> Vec<(&'static str, f32, String)> {
        let mut out = Vec::new();
        if let Some(r) = self.ratings.data.as_ref() {
            if let Some(v) = r.critics {
                let logo = if v >= 60 {
                    "rotten-tomatoes"
                } else {
                    "rt-rotten"
                };
                out.push((logo, 34., format!("{v}%")));
            }
            if let Some(v) = r.audience {
                let (logo, w) = if v >= 60 {
                    ("rt-popcorn", 26.)
                } else {
                    ("rt-spilled", 45.)
                };
                out.push((logo, w, format!("{v}%")));
            }
        }
        if let Some(v) = self.ratings.data.as_ref().and_then(|r| r.imdb) {
            out.push(("imdb-score", 67., format!("{v:.1}")));
        }
        if media.rating > 0. {
            out.push(("tmdb-score", 80., format!("{:.0}%", media.rating * 10.)));
        }
        out
    }

    /// The open season's episodes, newest first like Seerr, each with when it airs.
    fn draw_episodes(&self, r: &mut Renderer, n: usize, row: Rect) {
        let top = row.y + SEASON_H + SEASON_OPEN - 28.;
        let Some(loader) = self.episodes.get(n) else {
            return;
        };
        let Some(list) = loader.data.as_ref() else {
            let text = match &loader.error {
                Some(e) => e.as_str(),
                None => "Loading episodes…",
            };
            widgets::text(
                r,
                row.x + 30.,
                top + 24.,
                text,
                SMALL,
                Weight::Regular,
                MUTED,
            );
            return;
        };
        if list.is_empty() {
            widgets::text(
                r,
                row.x + 30.,
                top + 24.,
                "No episodes listed yet",
                SMALL,
                Weight::Regular,
                MUTED,
            );
            return;
        }
        let today = time::OffsetDateTime::now_utc().date();
        for (k, e) in list.iter().rev().enumerate() {
            let y = top + k as f32 * EPISODE_H;
            r.rounded(
                Rect::new(row.x + 30., y, row.w - 60., 1.),
                0.,
                TEXT.alpha(0.1),
            );
            let when = airs(&e.aired, today);
            let mut right = row.right() - 30.;
            if !when.is_empty() {
                let pw = r.measure(&when, SMALL, Weight::Semibold) + 28.;
                right -= pw;
                r.rounded(Rect::new(right, y + 14., pw, 38.), 19., TEXT.alpha(0.14));
                widgets::text(
                    r,
                    right + 14.,
                    y + 21.,
                    &when,
                    SMALL,
                    Weight::Semibold,
                    TEXT,
                );
            }
            let title = if e.name.is_empty() {
                format!("Episode {}", e.number)
            } else {
                format!("{} - {}", e.number, e.name)
            };
            widgets::fitted(
                r,
                row.x + 30.,
                y + 18.,
                &title,
                BODY,
                Weight::Semibold,
                TEXT,
                (right - row.x - 60.).max(100.),
            );
            let mut line = String::new();
            if !e.aired.is_empty() {
                line = long_date(&e.aired);
            }
            if !e.overview.is_empty() {
                if !line.is_empty() {
                    line.push_str("  ·  ");
                }
                line.push_str(&e.overview.replace('\n', " "));
            }
            widgets::fitted(
                r,
                row.x + 30.,
                y + 56.,
                &line,
                SMALL,
                Weight::Regular,
                MUTED,
                row.w - 60.,
            );
        }
    }

    /// The rows of the details card.
    fn facts(&self, media: &Media) -> Vec<(&'static str, Fact)> {
        let Some(d) = self.details.data.as_ref() else {
            return Vec::new();
        };
        let list =
            |v: &[String]| Fact::Text(v.iter().take(3).cloned().collect::<Vec<_>>().join(", "));
        let mut rows = Vec::new();
        if !d.status_text.is_empty() {
            rows.push(("Status", Fact::Text(d.status_text.clone())));
        }
        if !d.date.is_empty() {
            let label = if media.kind == MediaType::Tv {
                "First Air Date"
            } else {
                "Release Date"
            };
            rows.push((label, Fact::Text(long_date(&d.date))));
        }
        if d.revenue > 0 {
            rows.push(("Revenue", Fact::Text(money(d.revenue))));
        }
        if d.budget > 0 {
            rows.push(("Budget", Fact::Text(money(d.budget))));
        }
        if !d.language.is_empty() {
            rows.push(("Original Language", Fact::Text(d.language.clone())));
        }
        if !d.countries.is_empty() {
            let pairs = d
                .countries
                .iter()
                .enumerate()
                .map(|(n, name)| {
                    (
                        d.country_codes.get(n).cloned().unwrap_or_default(),
                        name.clone(),
                    )
                })
                .take(3)
                .collect();
            rows.push(("Production Countries", Fact::Countries(pairs)));
        }
        if !d.studios.is_empty() {
            rows.push(("Studios", list(&d.studios)));
        }
        if !d.networks.is_empty() {
            rows.push(("Network", list(&d.networks)));
        }
        rows
    }

    fn card_height(&self, media: &Media) -> f32 {
        let scores = if self.scores(media).is_empty() {
            0.
        } else {
            SCORES_H
        };
        let rows: f32 = self
            .facts(media)
            .iter()
            .map(|(_, f)| match f {
                Fact::Countries(c) => 54. * c.len().max(1) as f32,
                Fact::Text(_) => 54.,
            })
            .sum();
        scores + rows + 48.
    }

    /// Height of the crew and details block: as tall as the details card, and taller when a
    /// collection banner tops it.
    fn info_h(&self) -> f32 {
        let card = self.card_height(&self.shown()) + 40.;
        card.max(INFO)
            + if self.collection().is_some() {
                COLLECTION_H
            } else {
                0.
            }
    }

    fn seasons(&self) -> usize {
        self.details.data.as_ref().map_or(0, |d| d.seasons.len())
    }

    fn items(&self) -> Vec<Item> {
        let mut out = vec![Item::Buttons];
        if self.collection().is_some() {
            out.push(Item::Collection);
        }
        out.extend((0..self.seasons()).map(Item::Season));
        let has = |l: &Loader<Vec<Media>>| l.data.as_ref().is_some_and(|d| !d.is_empty());
        if self
            .details
            .data
            .as_ref()
            .is_some_and(|d| !d.cast.is_empty())
        {
            out.push(Item::Cast);
        }
        if has(&self.recs) {
            out.push(Item::Recs);
        }
        if has(&self.similar) {
            out.push(Item::Similar);
        }
        out
    }

    fn season_height(&self, n: usize) -> f32 {
        if !self.open.get(n).copied().unwrap_or(false) {
            return SEASON_H;
        }
        let rows = self
            .episodes
            .get(n)
            .and_then(|l| l.data.as_ref())
            .map_or(1, |e| e.len().max(1));
        SEASON_H + SEASON_OPEN + rows as f32 * EPISODE_H
    }

    /// Where each focusable thing sits on the page (top, bottom), before scrolling.
    fn layout(&self) -> Vec<(Item, f32, f32)> {
        let mut out = vec![(Item::Buttons, 0., HERO)];
        if self.collection().is_some() {
            out.push((Item::Collection, HERO, HERO + COLLECTION_H));
        }
        let mut y = HERO + self.info_h();
        let seasons = self.seasons();
        if seasons > 0 {
            y += SEASONS_HEAD;
            for n in 0..seasons {
                let h = self.season_height(n);
                out.push((Item::Season(n), y, y + h));
                y += h + SEASON_GAP;
            }
            y += BETWEEN;
        }
        for item in self.items() {
            if matches!(item, Item::Cast | Item::Recs | Item::Similar) {
                out.push((item, y, y + shelf::POSTERS_HEIGHT));
                y += shelf::POSTERS_HEIGHT + BETWEEN;
            }
        }
        out
    }

    fn slot(item: Item) -> usize {
        match item {
            Item::Cast => 0,
            Item::Recs => 1,
            _ => 2,
        }
    }

    fn request(&self, ctx: &mut Ctx) -> Action {
        let media = self.shown();
        match media.status {
            5 => return Action::Toast("Already available".into()),
            2 | 3 => return Action::Toast("Already requested".into()),
            _ => {}
        }
        let (kind, id, title) = (media.kind, media.tmdb_id, media.title.clone());
        let options = self.options.data.clone();
        if kind == MediaType::Movie {
            return request_flow(ctx, kind, id, &title, Vec::new(), options);
        }
        let seasons = self
            .details
            .data
            .as_ref()
            .map(|d| d.seasons.clone())
            .unwrap_or_default();
        Action::Push(Box::new(SeasonPicker::new(title, id, seasons, options)))
    }

    /// What the Play button would open: the app and its launch parameters. None when the client is
    /// off, or the title is not in the Jellyfin library.
    fn play_target(&self, ctx: &Ctx) -> Option<(&'static str, serde_json::Value)> {
        let media = self.shown();
        if !matches!(media.status, 4 | 5) {
            return None;
        }
        let id = self.details.data.as_ref()?.jellyfin_id.as_deref()?;
        ctx.settings
            .jellyfin_client
            .launch(media.kind == MediaType::Tv, media.tmdb_id, id)
    }

    fn play(&self, ctx: &mut Ctx) -> Action {
        let Some((app, params)) = self.play_target(ctx) else {
            return Action::None;
        };
        let client = ctx.settings.jellyfin_client;
        let fresh = client.fresh_start();
        ctx.jobs
            .action(format!("Opening {}", client.name()), move |_| {
                crate::adapters::browser::open_app(app, &params, fresh)
            });
        Action::None
    }

    fn toggle_watchlist(&mut self, ctx: &mut Ctx) -> Action {
        let c = ctx.config(KIND).clone();
        let (kind, id, name) = (
            self.media.kind,
            self.media.tmdb_id,
            self.media.title.clone(),
        );
        let was_on = self.on_watchlist();
        self.watch_now = Some(!was_on);
        if was_on {
            if let Some(list) = self.watch.data.as_mut() {
                list.retain(|(k, i)| !(*k == kind && *i == id));
            }
            ctx.jobs.action("Removed from your watchlist", move |t| {
                seerr::watchlist_remove(t, &c, kind, id)
            });
        } else {
            if let Some(list) = self.watch.data.as_mut() {
                list.push((kind, id));
            }
            ctx.jobs.action("Added to your watchlist", move |t| {
                seerr::watchlist_add(t, &c, kind, id, &name)
            });
        }
        Action::None
    }
}

impl Screen for MediaDetail {
    fn point(&mut self, hit: crate::ui::Hit, _ctx: &mut Ctx) -> bool {
        let items = self.items();
        let rows = crate::ui::zone::ROWS;
        let find = |item: Item| items.iter().position(|i| *i == item);
        if hit.zone == crate::ui::zone::BUTTONS {
            self.focus = 0;
            self.button = hit.index.min(1);
            return true;
        }
        if hit.zone == ZONE_SEASON
            && let Some(at) = find(Item::Season(hit.index))
        {
            self.focus = at;
            return true;
        }
        if hit.zone == ZONE_COLLECTION
            && let Some(at) = find(Item::Collection)
        {
            self.focus = at;
            return true;
        }
        if hit.zone >= rows && hit.zone < rows + 3 {
            let item = [Item::Cast, Item::Recs, Item::Similar][(hit.zone - rows) as usize];
            if let Some(at) = find(item) {
                self.focus = at;
                self.columns[Self::slot(item)] = hit.index;
                return true;
            }
        }
        false
    }

    fn update(&mut self, ctx: &mut Ctx) {
        self.details.poll(ctx.jobs);
        self.recs.poll(ctx.jobs);
        self.similar.poll(ctx.jobs);
        self.watch.poll(ctx.jobs);
        self.options.poll(ctx.jobs);
        self.ratings.poll(ctx.jobs);
        let (c, kind, id) = (
            ctx.config(KIND).clone(),
            self.media.kind,
            self.media.tmdb_id,
        );
        if !self.started || self.details.due(ctx.jobs, ctx.time, 600.) {
            self.started = true;
            let c = c.clone();
            self.details
                .request(ctx.jobs, ctx.time, move |t| seerr::details(t, &c, kind, id));
        }
        if self.recs.due(ctx.jobs, ctx.time, 1800.) {
            let c = c.clone();
            self.recs.request(ctx.jobs, ctx.time, move |t| {
                seerr::related(t, &c, kind, id, false)
            });
        }
        if self.similar.due(ctx.jobs, ctx.time, 1800.) {
            let c = c.clone();
            self.similar.request(ctx.jobs, ctx.time, move |t| {
                seerr::related(t, &c, kind, id, true)
            });
        }
        if self.ratings.due(ctx.jobs, ctx.time, 3600.) {
            let c = c.clone();
            self.ratings
                .request(ctx.jobs, ctx.time, move |t| seerr::ratings(t, &c, kind, id));
        }
        if self.options.due(ctx.jobs, ctx.time, 1800.) {
            let c = c.clone();
            self.options.request(ctx.jobs, ctx.time, move |t| {
                seerr::request_options(t, &c, kind)
            });
        }
        if self.watch.due(ctx.jobs, ctx.time, 60.) {
            self.watch.request(ctx.jobs, ctx.time, {
                let c = c.clone();
                move |t| seerr::watchlist(t, &c)
            });
        }
        let n = self.seasons();
        if self.open.len() != n {
            self.open.resize(n, false);
        }
        if self.episodes.len() != n {
            self.episodes.resize_with(n, Loader::default);
        }
        let numbers: Vec<i64> = self
            .details
            .data
            .as_ref()
            .map(|d| d.seasons.iter().map(|s| s.number).collect())
            .unwrap_or_default();
        for (at, loader) in self.episodes.iter_mut().enumerate() {
            loader.poll(ctx.jobs);
            if self.open[at] && loader.due(ctx.jobs, ctx.time, 1800.) {
                let (c, number) = (c.clone(), numbers[at]);
                loader.request(ctx.jobs, ctx.time, move |t| {
                    seerr::season_episodes(t, &c, id, number)
                });
            }
        }
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        let items = self.items();
        self.focus = self.focus.min(items.len() - 1);
        let item = items[self.focus];
        match key {
            Key::Back => return Action::Pop,
            Key::Up => self.focus = self.focus.saturating_sub(1),
            Key::Down => self.focus = (self.focus + 1).min(items.len() - 1),
            Key::Left => match item {
                Item::Buttons if self.button == 0 => return Action::FocusRail,
                Item::Buttons => self.button -= 1,
                Item::Season(_) | Item::Collection => return Action::FocusRail,
                _ => {
                    let c = &mut self.columns[Self::slot(item)];
                    if *c == 0 {
                        return Action::FocusRail;
                    }
                    *c -= 1;
                }
            },
            Key::Right => match item {
                Item::Buttons => {
                    let last = if self.play_target(ctx).is_some() {
                        2
                    } else {
                        1
                    };
                    self.button = (self.button + 1).min(last);
                }
                Item::Season(_) | Item::Collection => {}
                _ => {
                    let len = self.shelf_len(item);
                    let c = &mut self.columns[Self::slot(item)];
                    if *c + 1 < len {
                        *c += 1;
                    }
                }
            },
            Key::Ok => match item {
                Item::Buttons if self.button == 0 => return self.toggle_watchlist(ctx),
                Item::Buttons if self.button == 1 => return self.request(ctx),
                Item::Buttons => return self.play(ctx),
                Item::Collection => {
                    if let Some((id, name)) = self.collection() {
                        return Action::Push(Box::new(SearchResults::browse(
                            name.clone(),
                            format!("/collection/{id}"),
                        )));
                    }
                }
                Item::Season(n) => {
                    if let Some(o) = self.open.get_mut(n) {
                        *o = !*o;
                    }
                }
                Item::Cast => {
                    let at = self.columns[0];
                    if let Some(p) = self.details.data.as_ref().and_then(|d| d.cast.get(at)) {
                        return Action::Push(Box::new(super::person::PersonScreen::new(
                            p.id,
                            p.name.clone(),
                            p.photo.clone(),
                        )));
                    }
                }
                Item::Recs | Item::Similar => {
                    let loader = if item == Item::Recs {
                        &self.recs
                    } else {
                        &self.similar
                    };
                    if let Some(m) = loader
                        .data
                        .as_ref()
                        .and_then(|d| d.get(self.columns[Self::slot(item)]))
                    {
                        return Action::Push(Box::new(MediaDetail::new(m.clone())));
                    }
                }
            },
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        let items = self.items();
        self.focus = self.focus.min(items.len() - 1);
        let focused = items[self.focus];
        let layout = self.layout();
        if let Some((_, top, bottom)) = layout.iter().find(|(i, _, _)| *i == focused) {
            self.scroll.follow(*top, *bottom + 20., 1080.);
        }
        self.scroll.step();
        let off = self.scroll.offset;
        let media = self.shown();
        let x = content().x;
        let w = content().w;

        // Backdrop, fading into the page.
        if let Some(t) = public_poster(ctx, media.backdrop.as_deref()) {
            let left = x - 40.;
            let art = Rect::new(left, -off, 1920. - left, 600.);
            r.image_fade(t, art, TEXT.alpha(0.5), TEXT.alpha(0.));
        }

        // Poster.
        let poster = Rect::new(x, 96. - off, 300., 450.);
        match public_poster(ctx, media.poster.as_deref()) {
            Some(t) => r.image(t, poster, 18., Color::rgb(0xffffff)),
            None => widgets::frost(r, poster),
        }
        r.border(poster, 18., 2., TEXT.alpha(0.2));

        let tx = poster.right() + 50.;
        let tw = x + w - tx;
        let data = self.details.data.clone();
        let heading = if media.year.is_empty() {
            media.title.clone()
        } else {
            format!("{} ({})", media.title, media.year)
        };
        widgets::fitted(r, tx, 90. - off, &heading, 54., Weight::Semibold, TEXT, tw);

        // Age rating, runtime, genres.
        let mut meta: Vec<String> = Vec::new();
        let rated = data
            .as_ref()
            .map(|d| {
                crate::domain::discover::pick_certification(
                    &d.certifications,
                    ctx.settings.rating_country(),
                )
            })
            .filter(|c| !c.is_empty())
            .unwrap_or_else(|| media.certification.clone());
        if !rated.is_empty() {
            meta.push(rated);
        }
        if let Some(d) = &data {
            if d.runtime > 0 {
                meta.push(format::runtime(d.runtime));
            }
            if !d.seasons.is_empty() {
                meta.push(format!("{} seasons", d.seasons.len()));
            }
            if !d.genres.is_empty() {
                meta.push(
                    d.genres
                        .iter()
                        .take(4)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", "),
                );
            }
        }
        widgets::fitted(
            r,
            tx,
            166. - off,
            &meta.join("  ·  "),
            BODY,
            Weight::Regular,
            MUTED,
            tw,
        );
        let label = availability_label(media.status);
        let mut cy = 212.;
        if !label.is_empty() {
            let color = status_color(media.status);
            let cw = r.measure(label, SMALL, Weight::Semibold) + 32.;
            r.rounded(Rect::new(tx, cy - off, cw, 40.), 20., color.alpha(0.2));
            widgets::text(
                r,
                tx + 16.,
                cy + 8. - off,
                label,
                SMALL,
                Weight::Semibold,
                color,
            );
            cy += 56.;
        }
        if let Some(d) = &data
            && !d.tagline.is_empty()
        {
            widgets::fitted(
                r,
                tx,
                cy - off,
                &d.tagline,
                BODY,
                Weight::Regular,
                MUTED,
                tw,
            );
            cy += 46.;
        }
        widgets::text(r, tx, cy - off, "Overview", H2, Weight::Semibold, TEXT);
        cy += 46.;
        let story = if media.overview.is_empty() {
            "No overview available."
        } else {
            &media.overview
        };
        widgets::paragraph(
            r,
            tx,
            cy - off,
            story,
            SMALL,
            TEXT.alpha(0.78),
            tw.min(1100.),
            ((470. - cy) / 30.).max(2.) as usize,
        );

        // Buttons.
        let on_list = self.on_watchlist();
        let (wicon, wlabel) = (
            "watchlist",
            if on_list { "On watchlist" } else { "Watchlist" },
        );
        let (ricon, rlabel) = match media.status {
            5 => ("checkmark-circle-outline", "Available".to_owned()),
            2 | 3 => ("time-outline", "Requested".to_owned()),
            _ if media.kind == MediaType::Tv => ("request", "Request series".to_owned()),
            _ => ("request", "Request".to_owned()),
        };
        let by = 520. - off;
        let b1 = Rect::new(tx, by, widgets::button_width(r, wicon, wlabel), 72.);
        let b2 = Rect::new(
            b1.right() + 20.,
            by,
            widgets::button_width(r, ricon, &rlabel),
            72.,
        );
        let here = focused == Item::Buttons;
        glass_button(
            r,
            ctx,
            b1,
            wicon,
            wlabel,
            here && self.button == 0,
            1.,
            None,
        );
        glass_button(
            r,
            ctx,
            b2,
            ricon,
            &rlabel,
            here && self.button == 1,
            1.,
            None,
        );
        crate::ui::hit(b1, crate::ui::zone::BUTTONS, 0);
        crate::ui::hit(b2, crate::ui::zone::BUTTONS, 1);
        if self.play_target(ctx).is_some() {
            let label = ctx.settings.jellyfin_client.button();
            let b3 = Rect::new(
                b2.right() + 20.,
                by,
                widgets::button_width(r, "play", label),
                72.,
            );
            glass_button(
                r,
                ctx,
                b3,
                "play",
                label,
                here && self.button == 2,
                1.,
                None,
            );
            crate::ui::hit(b3, crate::ui::zone::BUTTONS, 2);
        }

        // Crew, keywords and the details card.
        let iy = HERO - off;
        let left_w = w - DETAILS_W - 50.;
        if let Some(d) = &data {
            let cell = left_w / 3.;
            for (n, (name, job)) in d.crew.iter().enumerate() {
                let cx = x + (n % 3) as f32 * cell;
                let cyy = iy + (n / 3) as f32 * 96.;
                widgets::fitted(r, cx, cyy, name, BODY, Weight::Semibold, TEXT, cell - 20.);
                widgets::fitted(
                    r,
                    cx,
                    cyy + 34.,
                    job,
                    SMALL,
                    Weight::Regular,
                    MUTED,
                    cell - 20.,
                );
            }
            // Keyword chips, wrapping onto up to three lines.
            let (mut kx, mut ky) = (x, iy + 220.);
            for word in &d.keywords {
                let kw = r.measure(word, SMALL, Weight::Regular) + 32.;
                if kx + kw > x + left_w {
                    kx = x;
                    ky += 54.;
                    if ky > iy + 220. + 2. * 54. {
                        break;
                    }
                }
                let chip = Rect::new(kx, ky, kw, 42.);
                r.rounded(chip, 21., TEXT.alpha(0.1));
                r.border(chip, 21., 1.5, TEXT.alpha(0.16));
                widgets::text(
                    r,
                    kx + 16.,
                    ky + 8.,
                    word,
                    SMALL,
                    Weight::Regular,
                    TEXT.alpha(0.85),
                );
                kx += kw + 10.;
            }
            let mut card = Rect::new(x + w - DETAILS_W, iy, DETAILS_W, self.card_height(&media));
            if let Some((_, name)) = self.collection() {
                let banner = Rect::new(card.x, iy, DETAILS_W, COLLECTION_H - 20.);
                crate::ui::hit(banner, ZONE_COLLECTION, 0);
                widgets::frost(r, banner);
                r.rounded(banner, RADIUS, Color::rgb(0xf0a53a).alpha(0.2));
                if focused == Item::Collection {
                    r.rounded(banner, RADIUS, TEXT.alpha(0.1));
                    r.border(banner, RADIUS, 2., TEXT.alpha(0.5));
                }
                widgets::fitted(
                    r,
                    banner.x + 28.,
                    banner.y + 26.,
                    name,
                    BODY,
                    Weight::Semibold,
                    TEXT,
                    banner.w - 180.,
                );
                let pill = Rect::new(banner.right() - 120., banner.y + 20., 92., 40.);
                r.rounded(pill, 20., TEXT.alpha(0.16));
                widgets::text(
                    r,
                    pill.x + 24.,
                    pill.y + 8.,
                    "View",
                    SMALL,
                    Weight::Semibold,
                    TEXT,
                );
                card.y += COLLECTION_H;
            }
            widgets::frost(r, card);
            let scores = self.scores(&media);
            let facts = self.facts(&media);
            let mut ry = card.y + 24.;
            if !scores.is_empty() {
                // Each score: its logo and the value.
                let parts: Vec<f32> = scores
                    .iter()
                    .map(|(_, logo_w, value)| {
                        logo_w + 12. + r.measure(value, BODY, Weight::Semibold)
                    })
                    .collect();
                // The gap between scores shrinks so that four of them still fit the card.
                let sum: f32 = parts.iter().sum();
                let gaps = (parts.len() - 1).max(1) as f32;
                let gap = ((card.w - 48. - sum) / gaps).clamp(12., 40.);
                let total = sum + gap * (parts.len() - 1) as f32;
                let mut sx = card.x + (card.w - total) / 2.;
                for ((logo, logo_w, value), width) in scores.iter().zip(&parts) {
                    let art = Rect::new(sx, ry - 2., *logo_w, 34.);
                    ctx.icons.draw(r, logo, art, TEXT);
                    widgets::text(
                        r,
                        sx + logo_w + 12.,
                        ry,
                        value,
                        BODY,
                        Weight::Semibold,
                        TEXT,
                    );
                    sx += width + gap;
                }
                ry += SCORES_H;
                r.fill(
                    Rect::new(card.x + 20., ry - 22., card.w - 40., 1.5),
                    TEXT.alpha(0.12),
                );
            }
            for (label, value) in &facts {
                widgets::text(r, card.x + 28., ry, label, SMALL, Weight::Semibold, TEXT);
                let vw = (card.w - 56.) * 0.55;
                match value {
                    Fact::Text(text) => {
                        let lw = r.measure(text, SMALL, Weight::Regular).min(vw);
                        widgets::fitted(
                            r,
                            card.right() - 28. - lw,
                            ry,
                            text,
                            SMALL,
                            Weight::Regular,
                            MUTED,
                            vw,
                        );
                        ry += 54.;
                    }
                    Fact::Countries(list) => {
                        for (code, name) in list {
                            let lw = r.measure(name, SMALL, Weight::Regular).min(vw - 50.);
                            let nx = card.right() - 28. - lw;
                            widgets::fitted(
                                r,
                                nx,
                                ry,
                                name,
                                SMALL,
                                Weight::Regular,
                                MUTED,
                                vw - 50.,
                            );
                            if let Some(tex) =
                                ctx.icons.get(&format!("flag-{}", code.to_lowercase()))
                            {
                                let at = Rect::new(nx - 52., ry + 1., 40., 28.);
                                r.image(tex, at, 4., Color::rgb(0xffffff));
                                r.border(at, 4., 1., TEXT.alpha(0.25));
                            }
                            ry += 54.;
                        }
                    }
                }
            }
        } else {
            widgets::status(
                r,
                ctx.icons,
                x,
                iy,
                self.details.loading(),
                self.details.error.as_deref(),
                false,
            );
        }

        // Seasons.
        for (item, top, _) in &layout {
            let y = top - off;
            if y > 1100. || y + 700. < 0. {
                continue;
            }
            match *item {
                Item::Season(n) => {
                    let Some(d) = &data else { continue };
                    let Some(season) = d.seasons.get(n) else {
                        continue;
                    };
                    if n == 0 {
                        widgets::text(
                            r,
                            x,
                            y - SEASONS_HEAD,
                            "Seasons",
                            H2,
                            Weight::Semibold,
                            TEXT,
                        );
                    }
                    let open = self.open.get(n).copied().unwrap_or(false);
                    let row = Rect::new(x, y, w, self.season_height(n));
                    crate::ui::hit(Rect::new(row.x, row.y, row.w, SEASON_H), ZONE_SEASON, n);
                    widgets::frost(r, row);
                    let here = focused == *item;
                    if here {
                        r.rounded(row, RADIUS, TEXT.alpha(0.1));
                        r.border(row, RADIUS, 2., TEXT.alpha(0.5));
                    }
                    widgets::text(
                        r,
                        row.x + 30.,
                        row.y + 26.,
                        &format!("Season {}", season.number),
                        BODY,
                        Weight::Semibold,
                        TEXT,
                    );
                    let count = format!("{} Episodes", season.episodes);
                    let cw = r.measure(&count, SMALL, Weight::Semibold) + 32.;
                    let mut rx = row.right() - 80. - cw;
                    r.rounded(Rect::new(rx, row.y + 22., cw, 40.), 20., TEXT.alpha(0.14));
                    widgets::text(
                        r,
                        rx + 16.,
                        row.y + 30.,
                        &count,
                        SMALL,
                        Weight::Semibold,
                        TEXT,
                    );
                    let st = availability_label(season.status);
                    if !st.is_empty() {
                        let color = status_color(season.status);
                        let sw = r.measure(st, SMALL, Weight::Semibold) + 32.;
                        rx -= sw + 12.;
                        r.rounded(Rect::new(rx, row.y + 22., sw, 40.), 20., color.alpha(0.2));
                        widgets::text(r, rx + 16., row.y + 30., st, SMALL, Weight::Semibold, color);
                    }
                    // Chevron.
                    let (cx, cy) = (row.right() - 44., row.y + SEASON_H / 2.);
                    let dy = if open { 6. } else { -6. };
                    r.polyline(
                        &[(cx - 10., cy + dy), (cx, cy - dy), (cx + 10., cy + dy)],
                        3.,
                        TEXT.alpha(0.8),
                    );
                    if open {
                        let mut line = String::new();
                        if !season.name.is_empty()
                            && season.name != format!("Season {}", season.number)
                        {
                            line = season.name.clone();
                        }
                        if !season.aired.is_empty() {
                            if !line.is_empty() {
                                line.push_str("  ·  ");
                            }
                            line.push_str(&format!("Aired {}", long_date(&season.aired)));
                        }
                        if line.is_empty() {
                            line = format!("{} episodes", season.episodes);
                        }
                        widgets::fitted(
                            r,
                            row.x + 30.,
                            row.y + SEASON_H + 6.,
                            &line,
                            SMALL,
                            Weight::Regular,
                            MUTED,
                            row.w - 60.,
                        );
                        self.draw_episodes(r, n, row);
                    }
                }
                Item::Cast | Item::Recs | Item::Similar => {
                    let at = Self::slot(*item);
                    let rect = Rect::new(x, y, w, shelf::POSTERS_HEIGHT);
                    let zone = crate::ui::zone::ROWS + at as u16;
                    let here = focused == *item;
                    let column = self.columns[at];
                    match *item {
                        Item::Cast => {
                            let Some(d) = &data else { continue };
                            let cards: Vec<Poster> = d
                                .cast
                                .iter()
                                .map(|p| Poster {
                                    poster: p.photo.as_deref(),
                                    title: &p.name,
                                    sub: p.role.clone(),
                                    series: false,
                                    badge: false,
                                    status: 0,
                                })
                                .collect();
                            shelf::posters(
                                r,
                                ctx,
                                rect,
                                "Cast",
                                &cards,
                                column,
                                here,
                                &mut self.scrolls[at],
                                &mut self.shelves[at],
                                zone,
                            );
                        }
                        _ => {
                            let (loader, title) = if *item == Item::Recs {
                                (&self.recs, "Recommendations")
                            } else {
                                (&self.similar, "Similar Titles")
                            };
                            let Some(list) = loader.data.as_deref() else {
                                continue;
                            };
                            let cards: Vec<Poster> = list
                                .iter()
                                .map(|m| Poster {
                                    poster: m.poster.as_deref(),
                                    title: &m.title,
                                    sub: format::year_rated(&m.year, &m.certification),
                                    series: m.kind == MediaType::Tv,
                                    badge: true,
                                    status: m.status,
                                })
                                .collect();
                            shelf::posters(
                                r,
                                ctx,
                                rect,
                                title,
                                &cards,
                                column,
                                here,
                                &mut self.scrolls[at],
                                &mut self.shelves[at],
                                zone,
                            );
                        }
                    }
                }
                Item::Buttons | Item::Collection => {}
            }
        }
    }
}

/// Sends the request, into the chosen profile and folder.
fn send_request(
    ctx: &mut Ctx,
    kind: MediaType,
    id: i64,
    seasons: Vec<i64>,
    o: RequestOptions,
    profile: i64,
    folder: String,
) -> Action {
    let config = ctx.config(KIND).clone();
    ctx.jobs.action("Requested", move |t| {
        seerr::request_with(t, &config, kind, id, &seasons, Some((&o, profile, &folder)))
    });
    Action::None
}

/// Requests a title: with the quality profile (and, if there are several, the root folder)
/// chosen in pop-ups when Seerr offers the choice, otherwise straight away.
pub(super) fn request_flow(
    ctx: &mut Ctx,
    kind: MediaType,
    id: i64,
    title: &str,
    seasons: Vec<i64>,
    options: Option<RequestOptions>,
) -> Action {
    let Some(o) = options.filter(|o| !o.profiles.is_empty()) else {
        let config = ctx.config(KIND).clone();
        ctx.jobs.action("Requested", move |t| {
            seerr::request(t, &config, kind, id, &seasons)
        });
        return Action::None;
    };
    let items = o
        .profiles
        .iter()
        .map(|(profile, name)| {
            let (profile, o2, seasons2) = (*profile, o.clone(), seasons.clone());
            MenuItem::new(name.clone(), "layers-outline", move |ctx| {
                if o2.folders.len() <= 1 {
                    let folder = o2.folders.first().cloned().unwrap_or_default();
                    return send_request(ctx, kind, id, seasons2, o2, profile, folder);
                }
                let items = o2
                    .folders
                    .iter()
                    .map(|f| {
                        let (o3, s3, f3) = (o2.clone(), seasons2.clone(), f.clone());
                        MenuItem::new(f.clone(), "albums-outline", move |ctx| {
                            send_request(ctx, kind, id, s3, o3, profile, f3)
                        })
                        .checked(*f == o2.default_folder)
                    })
                    .collect();
                Action::Push(Box::new(Menu::new("Root folder", items)))
            })
            .checked(profile == o.default_profile)
        })
        .collect();
    Action::Push(Box::new(
        Menu::new("Quality profile", items).subtitle(title.to_owned()),
    ))
}

impl MediaDetail {
    fn shelf_len(&self, item: Item) -> usize {
        match item {
            Item::Cast => self.details.data.as_ref().map_or(0, |d| d.cast.len()),
            Item::Recs => self.recs.data.as_ref().map_or(0, Vec::len),
            _ => self.similar.data.as_ref().map_or(0, Vec::len),
        }
    }
}

/// 400000000 -> "$400,000,000".
fn money(n: i64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    format!("${out}")
}

/// "Airing in 3 days" or "Aired 6 days ago" for an episode date; empty when it has none.
fn airs(date: &str, today: time::Date) -> String {
    let mut parts = date.split('-').map(|p| p.parse::<i32>().ok());
    let (Some(Some(y)), Some(Some(m)), Some(Some(d))) = (parts.next(), parts.next(), parts.next())
    else {
        return String::new();
    };
    let Some(day) = u8::try_from(m)
        .ok()
        .and_then(|m| time::Month::try_from(m).ok())
        .zip(u8::try_from(d).ok())
        .and_then(|(m, d)| time::Date::from_calendar_date(y, m, d).ok())
    else {
        return String::new();
    };
    let days = (day - today).whole_days();
    let plural = |n: i64| if n == 1 { "day" } else { "days" };
    match days {
        0 => "Airs today".into(),
        d if d > 0 => format!("Airing in {d} {}", plural(d)),
        d => format!("Aired {} {} ago", -d, plural(-d)),
    }
}

/// "2021-09-15" -> "Sep 15, 2021"; anything else comes back as it was.
pub(super) fn long_date(date: &str) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut parts = date.split('-');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(y), Some(m), Some(d)) => match m.parse::<usize>() {
            Ok(m) if (1..=12).contains(&m) => {
                format!("{} {}, {y}", MONTHS[m - 1], d.trim_start_matches('0'))
            }
            _ => date.to_owned(),
        },
        _ => date.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn episodes_say_when_they_air() {
        let today = time::Date::from_calendar_date(2026, time::Month::December, 31).unwrap();
        assert_eq!(airs("2027-01-03", today), "Airing in 3 days");
        assert_eq!(airs("2026-12-25", today), "Aired 6 days ago");
        assert_eq!(airs("2026-12-31", today), "Airs today");
        assert_eq!(airs("", today), "");
    }

    #[test]
    fn money_has_thousands_separators() {
        assert_eq!(money(400_000_000), "$400,000,000");
        assert_eq!(money(950), "$950");
        assert_eq!(money(1_000), "$1,000");
    }

    #[test]
    fn dates_read_naturally() {
        assert_eq!(long_date("2021-09-15"), "Sep 15, 2021");
        assert_eq!(long_date("2021-09-05"), "Sep 5, 2021");
        assert_eq!(long_date("soon"), "soon");
    }
}
