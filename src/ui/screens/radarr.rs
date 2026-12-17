//! Radarr: library grid with filter and sort, movie details, queue, calendar, history,
//! missing movies, adding movies and server tasks.
use super::common::{
    ArrHistory, ArrQueue, JUMP_W, LetterJump, Releases, TabEvent, Tabs, Tile, arr_poster,
    jump_slot, list, list_move, not_set_up, not_set_up_key, poster_grid, public_poster, synopsis,
    visible_range,
};
use crate::core::config::{ServiceConfig, ServiceKind};
use crate::domain::arr::{self, Arr, Choice};
use crate::domain::radarr::{self, Movie};
use crate::graphics::renderer::{Rect, Renderer, Weight};
use crate::ui::{
    Action, Ctx, Inbox, Key, Screen, format, inbox,
    jobs::Loader,
    keyboard::Keyboard,
    menu::{Item, Menu},
    theme::*,
    widgets::{self, Scroll, grid_move},
};
use serde_json::json;

const KIND: ServiceKind = ServiceKind::Radarr;
const APP: Arr = Arr::Radarr;
const VIEWS: usize = 7;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filter {
    All,
    Downloaded,
    Missing,
    Monitored,
    Unmonitored,
}

impl Filter {
    const ALL: [Self; 5] = [
        Self::All,
        Self::Downloaded,
        Self::Missing,
        Self::Monitored,
        Self::Unmonitored,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::All => "All movies",
            Self::Downloaded => "Downloaded",
            Self::Missing => "Missing",
            Self::Monitored => "Monitored",
            Self::Unmonitored => "Unmonitored",
        }
    }

    fn keep(self, m: &Movie) -> bool {
        match self {
            Self::All => true,
            Self::Downloaded => m.has_file,
            Self::Missing => m.monitored && !m.has_file,
            Self::Monitored => m.monitored,
            Self::Unmonitored => !m.monitored,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort {
    Title,
    Added,
    Year,
    Size,
    Rating,
}

impl Sort {
    const ALL: [Self; 5] = [
        Self::Title,
        Self::Added,
        Self::Year,
        Self::Size,
        Self::Rating,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Title => "Title",
            Self::Added => "Recently added",
            Self::Year => "Year",
            Self::Size => "Size on disk",
            Self::Rating => "Rating",
        }
    }
}

pub fn sort_movies(movies: &mut [Movie], sort: Sort) {
    match sort {
        Sort::Title => {
            movies.sort_by(|a, b| a.sort_title.cmp(&b.sort_title).then(a.title.cmp(&b.title)))
        }
        Sort::Added => movies.sort_by(|a, b| b.added.cmp(&a.added)),
        Sort::Year => movies.sort_by(|a, b| b.year.cmp(&a.year)),
        Sort::Size => movies.sort_by(|a, b| b.size_on_disk.total_cmp(&a.size_on_disk)),
        Sort::Rating => movies.sort_by(|a, b| b.rating.total_cmp(&a.rating)),
    }
}

fn badge(m: &Movie) -> Option<(String, crate::graphics::renderer::Color)> {
    match m.state() {
        "Downloaded" => None,
        "Missing" => Some(("Missing".into(), RED)),
        "Unmonitored" => Some(("Unmonitored".into(), FAINT)),
        other => Some((other.into(), BLUE)),
    }
}

pub struct Radarr {
    tabs: Tabs,
    view: usize,
    movies: Loader<Vec<Movie>>,
    shown: Vec<Movie>,
    /// Quick-jump letter of each shown movie (only used when sorted by title).
    slots: Vec<usize>,
    jump: LetterJump,
    filter: Filter,
    sort: Sort,
    choice: Inbox<(Option<Filter>, Option<Sort>)>,
    focus: usize,
    scroll: Scroll,
    queue: ArrQueue,
    history: ArrHistory,
    system: super::common::ArrSystem,
    calendar: Loader<Vec<Movie>>,
    missing: Loader<Vec<Movie>>,
    list_focus: [usize; 2],
    list_scroll: [Scroll; 2],
    settings: super::common::SettingsTab,
}

impl Default for Radarr {
    fn default() -> Self {
        Self {
            tabs: Tabs::new(&[
                "Library", "Queue", "Calendar", "History", "Missing", "System", "Settings",
            ])
            // System is read-only: nothing to focus.
            .with_inert(&[5]),
            view: 0,
            movies: Loader::default(),
            shown: Vec::new(),
            slots: Vec::new(),
            jump: LetterJump::default(),
            filter: Filter::All,
            sort: Sort::Title,
            choice: inbox(),
            focus: 0,
            scroll: Scroll::default(),
            queue: ArrQueue::default(),
            history: ArrHistory::default(),
            system: super::common::ArrSystem::default(),
            calendar: Loader::default(),
            missing: Loader::default(),
            list_focus: [0; 2],
            list_scroll: [Scroll::default(); 2],
            settings: Default::default(),
        }
    }
}

impl Radarr {
    fn refresh_shown(&mut self) {
        let mut shown: Vec<Movie> = self
            .movies
            .data
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .filter(|m| self.filter.keep(m))
            .cloned()
            .collect();
        sort_movies(&mut shown, self.sort);
        self.slots = shown
            .iter()
            .map(|m| {
                jump_slot(if m.sort_title.is_empty() {
                    &m.title
                } else {
                    &m.sort_title
                })
            })
            .collect();
        self.shown = shown;
        self.focus = self.focus.min(self.shown.len().saturating_sub(1));
    }

    fn options(&self, ctx: &Ctx) -> Menu {
        let config = ctx.config(KIND).clone();
        let (c1, c2) = (config.clone(), config);
        let filter_inbox = self.choice.clone();
        let sort_inbox = self.choice.clone();
        let (filter, sort) = (self.filter, self.sort);
        Menu::new(
            "Radarr options",
            vec![
                Item::new("Add a movie", "add-circle-outline", |_| {
                    Action::Push(Box::new(add_keyboard()))
                }),
                Item::new(
                    format!("Filter: {}", filter.label()),
                    "list-outline",
                    move |_| {
                        let items = Filter::ALL
                            .iter()
                            .map(|f| {
                                let inbox = filter_inbox.clone();
                                let f = *f;
                                Item::new(f.label(), "", move |_| {
                                    *inbox.borrow_mut() = Some((Some(f), None));
                                    Action::None
                                })
                                .checked(f == filter)
                            })
                            .collect();
                        Action::Push(Box::new(Menu::new("Show", items)))
                    },
                ),
                Item::new(
                    format!("Sort: {}", sort.label()),
                    "grid-outline",
                    move |_| {
                        let items = Sort::ALL
                            .iter()
                            .map(|s| {
                                let inbox = sort_inbox.clone();
                                let s = *s;
                                Item::new(s.label(), "", move |_| {
                                    *inbox.borrow_mut() = Some((None, Some(s)));
                                    Action::None
                                })
                                .checked(s == sort)
                            })
                            .collect();
                        Action::Push(Box::new(Menu::new("Sort by", items)))
                    },
                ),
                Item::new("Update library", "refresh-outline", move |ctx| {
                    ctx.jobs.action("Library update started", move |t| {
                        arr::command(t, &c1, APP, json!({ "name": "RefreshMovie" }))
                    });
                    Action::None
                }),
                Item::new("Search all missing movies", "search-outline", move |ctx| {
                    ctx.jobs.action("Searching for missing movies", move |t| {
                        arr::command(t, &c2, APP, json!({ "name": "MissingMoviesSearch" }))
                    });
                    Action::None
                }),
            ],
        )
    }
}

fn stats_strip(r: &mut Renderer, movies: &[Movie], y: f32) {
    let s = radarr::stats(movies);
    let tiles = [
        (s.movies.to_string(), "Movies", TEXT),
        (s.downloaded.to_string(), "Downloaded", ACCENT),
        (
            s.missing.to_string(),
            "Missing",
            if s.missing > 0 { RED } else { TEXT },
        ),
        (format::bytes(s.on_disk), "On disk", TEXT),
    ];
    let mut x = CONTENT.right();
    for (value, label, color) in tiles.iter().rev() {
        let w =
            r.measure(value, H2, Weight::Semibold)
                .max(r.measure(label, SMALL, Weight::Regular))
                + 20.;
        x -= w;
        widgets::text(r, x, y, value, H2, Weight::Semibold, *color);
        widgets::text(r, x, y + 44., label, SMALL, Weight::Regular, MUTED);
        x -= 40.;
    }
}

impl Screen for Radarr {
    fn point(&mut self, hit: crate::ui::Hit, ctx: &mut Ctx) -> bool {
        if !ctx.configured(KIND) {
            return hit.zone == crate::ui::zone::BUTTONS;
        }
        if let Some(selected) = self.tabs.point(hit) {
            if selected < VIEWS {
                self.view = selected;
            }
            return true;
        }
        if hit.zone == crate::ui::zone::JUMP {
            if self.view == 0 && self.sort == Sort::Title {
                self.tabs.focused = false;
                if let Some(f) = self.jump.point(hit.index, &self.slots) {
                    self.focus = f;
                }
                return true;
            }
            return false;
        }
        if hit.zone != crate::ui::zone::CONTENT {
            return false;
        }
        self.tabs.focused = false;
        match self.view {
            0 => {
                self.jump.active = false;
                self.focus = hit.index;
            }
            1 => self.queue.focus = hit.index,
            2 => self.list_focus[0] = hit.index,
            3 => self.history.focus = hit.index,
            4 => self.list_focus[1] = hit.index,
            6 => self.settings.focus = hit.index,
            _ => {}
        }
        true
    }

    fn update(&mut self, ctx: &mut Ctx) {
        if !ctx.configured(KIND) {
            return;
        }
        let choice = self.choice.borrow_mut().take();
        if let Some((filter, sort)) = choice {
            if let Some(f) = filter {
                self.filter = f;
            }
            if let Some(s) = sort {
                self.sort = s;
            }
            self.focus = 0;
            self.scroll.reset();
            self.refresh_shown();
        }
        if self.movies.poll(ctx.jobs) {
            self.refresh_shown();
        }
        if self.movies.due(ctx.jobs, ctx.time, 120.) {
            let c = ctx.config(KIND).clone();
            self.movies
                .request(ctx.jobs, ctx.time, move |t| radarr::movies(t, &c));
        }
        match self.view {
            1 => self.queue.update(ctx, APP),
            2 => {
                self.calendar.poll(ctx.jobs);
                if self.calendar.due(ctx.jobs, ctx.time, 300.) {
                    let c = ctx.config(KIND).clone();
                    let now = format::now();
                    let (start, end) = (
                        format::rfc3339(now - time::Duration::days(7)),
                        format::rfc3339(now + time::Duration::days(90)),
                    );
                    self.calendar.request(ctx.jobs, ctx.time, move |t| {
                        let mut movies = radarr::calendar(t, &c, &start, &end)?;
                        movies.sort_by_key(|m| next_release(m).0);
                        Ok(movies)
                    });
                }
            }
            3 => self.history.update(ctx, APP),
            5 => self.system.update(ctx, APP),
            4 => {
                self.missing.poll(ctx.jobs);
                if self.missing.due(ctx.jobs, ctx.time, 120.) {
                    let c = ctx.config(KIND).clone();
                    self.missing
                        .request(ctx.jobs, ctx.time, move |t| radarr::missing(t, &c));
                }
            }
            _ => {}
        }
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        if !ctx.configured(KIND) {
            return not_set_up_key(key);
        }
        if key == Key::Menu {
            self.view = VIEWS - 1;
            self.tabs.selected = VIEWS - 1;
            self.tabs.focused = false;
            return Action::None;
        }
        match self.tabs.key(key) {
            TabEvent::Handled(action) => return action,
            TabEvent::Changed => {
                if self.tabs.selected < VIEWS {
                    self.view = self.tabs.selected;
                }
                return Action::None;
            }
            TabEvent::Content => {}
        }
        let to_tabs = |tabs: &mut Tabs| {
            tabs.focused = true;
            Action::None
        };
        match self.view {
            0 => {
                let jump = self.sort == Sort::Title;
                if jump && self.jump.active {
                    if let Some(f) = self.jump.key(key, &self.slots) {
                        self.focus = f;
                    }
                    return Action::None;
                }
                let w = CONTENT.w - if jump { JUMP_W + 16. } else { 0. };
                let columns = ((w + 36.) / (POSTER_W + 36.)).floor() as usize;
                if let Some(next) = grid_move(self.focus, self.shown.len(), columns, key) {
                    self.focus = next;
                } else if jump && key == Key::Right {
                    self.jump
                        .enter(self.slots.get(self.focus).copied().unwrap_or(0));
                } else if key == Key::Up {
                    return to_tabs(&mut self.tabs);
                } else if key == Key::Left {
                    return Action::FocusRail;
                } else if key == Key::Ok
                    && let Some(m) = self.shown.get(self.focus)
                {
                    return Action::Push(Box::new(MovieDetail::new(m.clone())));
                }
            }
            1 => {
                if let Some(action) = self.queue.key(key, ctx, APP) {
                    return action;
                }
                if key == Key::Up {
                    return to_tabs(&mut self.tabs);
                }
            }
            6 => {
                if key == Key::Up && self.settings.focus == 0 {
                    return to_tabs(&mut self.tabs);
                }
                if key == Key::Left {
                    return Action::FocusRail;
                }
                let menu = self.options(ctx);
                if let Some(action) = self.settings.key(key, menu, ctx) {
                    return action;
                }
            }
            5 => {
                if key == Key::Up {
                    self.tabs.focused = true;
                } else if key == Key::Left {
                    return Action::FocusRail;
                }
            }
            3 => {
                if let Some(action) = self.history.key(key) {
                    return action;
                }
                if key == Key::Up {
                    return to_tabs(&mut self.tabs);
                }
            }
            view => {
                let i = if view == 2 { 0 } else { 1 };
                let loader = if view == 2 {
                    &self.calendar
                } else {
                    &self.missing
                };
                let items = loader.data.as_deref().unwrap_or(&[]);
                if let Some(next) = list_move(self.list_focus[i], items.len(), key) {
                    self.list_focus[i] = next;
                } else if key == Key::Up {
                    return to_tabs(&mut self.tabs);
                } else if key == Key::Ok
                    && let Some(m) = items.get(self.list_focus[i])
                {
                    return Action::Push(Box::new(MovieDetail::new(m.clone())));
                }
            }
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        if !ctx.configured(KIND) {
            widgets::heading(r, CONTENT.x, TOP, "Radarr");
            not_set_up(r, ctx, KIND, 220.);
            return;
        }
        let top = self.tabs.draw(r, "Radarr");
        if let Some(movies) = self.movies.data.as_deref() {
            stats_strip(r, movies, TOP + 10.);
        }
        let focused = !self.tabs.focused;
        let area = Rect::new(CONTENT.x, top, CONTENT.w, 1080. - top - 20.);
        match self.view {
            0 => {
                if widgets::status(
                    r,
                    ctx.icons,
                    area.x,
                    area.y,
                    self.movies.loading(),
                    self.movies.error.as_deref(),
                    self.movies.data.is_some(),
                ) {
                    return;
                }
                if self.shown.is_empty() {
                    widgets::empty(
                        r,
                        ctx.icons,
                        area.x,
                        area.y,
                        "film-outline",
                        &format!("No movies match \u{201c}{}\u{201d}", self.filter.label()),
                    );
                    return;
                }
                let jump = self.sort == Sort::Title;
                if !jump {
                    self.jump.active = false;
                }
                let area = if jump {
                    let current = self.slots.get(self.focus).copied().unwrap_or(0);
                    self.jump.draw(r, area, &self.slots, current);
                    Rect::new(area.x, area.y, area.w - JUMP_W - 16., area.h)
                } else {
                    area
                };
                let visible = visible_range(area, self.shown.len(), &self.scroll);
                let tiles: Vec<Tile> = self
                    .shown
                    .iter()
                    .enumerate()
                    .map(|(i, m)| Tile {
                        title: m.title.clone(),
                        subtitle: format::year_rated(m.year, &m.certification),
                        texture: if visible.contains(&i) {
                            arr_poster(ctx, APP, m.id)
                        } else {
                            None
                        },
                        badge: badge(m),
                    })
                    .collect();
                poster_grid(
                    r,
                    ctx,
                    area,
                    &tiles,
                    focused.then_some(self.focus),
                    &mut self.scroll,
                );
            }
            1 => self.queue.draw(r, ctx, area, focused),
            3 => self.history.draw(r, ctx, area, focused),
            5 => self.system.draw(r, ctx, area, APP),
            6 => {
                let menu = self.options(ctx);
                self.settings.draw(r, ctx, area, &menu, focused);
            }
            view => {
                let i = if view == 2 { 0 } else { 1 };
                let loader = if view == 2 {
                    &self.calendar
                } else {
                    &self.missing
                };
                if widgets::status(
                    r,
                    ctx.icons,
                    area.x,
                    area.y,
                    loader.loading(),
                    loader.error.as_deref(),
                    loader.data.is_some(),
                ) {
                    return;
                }
                let items = loader.data.as_deref().unwrap_or(&[]);
                if items.is_empty() {
                    let message = if view == 2 {
                        "Nothing coming up in the next 90 days"
                    } else {
                        "No missing movies"
                    };
                    widgets::empty(
                        r,
                        ctx.icons,
                        area.x,
                        area.y,
                        "checkmark-circle-outline",
                        message,
                    );
                    return;
                }
                self.list_focus[i] = self.list_focus[i].min(items.len() - 1);
                let now = format::now();
                let posters: Vec<_> = items.iter().map(|m| arr_poster(ctx, APP, m.id)).collect();
                list(
                    r,
                    area,
                    items.len(),
                    focused.then_some(self.list_focus[i]),
                    &mut self.list_scroll[i],
                    150.,
                    |r, rect, n, f| {
                        let m = &items[n];
                        widgets::row(r, rect, f);
                        let art = Rect::new(rect.x + 16., rect.y + 12., 76., rect.h - 24.);
                        match posters[n] {
                            Some(t) => r.image(t, art, 8., TEXT),
                            None => r.rounded(art, 8., PANEL_HI),
                        }
                        widgets::fitted(
                            r,
                            rect.x + 120.,
                            rect.y + 22.,
                            &format!("{} ({})", m.title, m.year),
                            BODY,
                            Weight::Semibold,
                            TEXT,
                            rect.w - 560.,
                        );
                        widgets::fitted(
                            r,
                            rect.x + 120.,
                            rect.y + 62.,
                            &m.genres.join(", "),
                            SMALL,
                            Weight::Regular,
                            MUTED,
                            rect.w - 560.,
                        );
                        let (when, kind) = next_release(m);
                        let label = if view == 2 {
                            format!("{kind} · {}", format::when(&when, now))
                        } else {
                            m.state().to_owned()
                        };
                        widgets::text_right(
                            r,
                            rect.right() - 28.,
                            rect.y + 22.,
                            &label,
                            SMALL,
                            Weight::Semibold,
                            if view == 2 { ACCENT } else { RED },
                        );
                    },
                );
            }
        }
    }
}

/// The soonest upcoming release date of a movie and its kind.
fn next_release(m: &Movie) -> (String, &'static str) {
    let now = format::rfc3339(format::now());
    let dates = [
        (&m.in_cinemas, "In cinemas"),
        (&m.digital_release, "Digital"),
        (&m.physical_release, "Physical"),
    ];
    dates
        .iter()
        .filter(|(d, _)| !d.is_empty())
        .filter(|(d, _)| d.as_str() >= now.as_str())
        .min_by(|a, b| a.0.cmp(b.0))
        .or_else(|| {
            dates
                .iter()
                .filter(|(d, _)| !d.is_empty())
                .max_by(|a, b| a.0.cmp(b.0))
        })
        .map(|(d, k)| ((*d).clone(), *k))
        .unwrap_or_default()
}

fn add_keyboard() -> Keyboard {
    Keyboard::new("Add a movie: search by title", "", |term, _| {
        if term.trim().is_empty() {
            return Action::None;
        }
        Action::Push(Box::new(AddMovie::new(term)))
    })
}

/// Details for one movie with search, monitoring and delete actions.
pub struct MovieDetail {
    movie: Movie,
    reload: Loader<Movie>,
    focus: usize,
    started: bool,
}

const BUTTONS: [(&str, &str); 5] = [
    ("search-outline", "Search"),
    ("list-outline", "Interactive search"),
    ("bookmark-outline", "Monitor"),
    ("time-outline", "History"),
    ("trash-outline", "Delete"),
];

impl MovieDetail {
    pub fn new(movie: Movie) -> Self {
        Self {
            movie,
            reload: Loader::default(),
            focus: 0,
            started: false,
        }
    }
}

pub fn detail_layout(
    r: &mut Renderer,
    ctx: &mut Ctx,
    poster: Option<crate::graphics::renderer::Texture>,
    title: &str,
    meta: &str,
    chips: &[(String, crate::graphics::renderer::Color)],
    overview: &str,
) -> f32 {
    let art = Rect::new(CONTENT.x, TOP + 10., 340., 510.);
    match poster {
        Some(t) => r.image(t, art, 16., TEXT),
        None => {
            r.rounded(art, 16., PANEL_HI);
            ctx.icons.draw(
                r,
                "film-outline",
                Rect::new(art.x + 130., art.y + 215., 80., 80.),
                FAINT,
            );
        }
    }
    let x = art.right() + 60.;
    let w = CONTENT.right() - x;
    let lines = widgets::wrap(r, title, 54., Weight::Semibold, w, 2);
    let mut y = TOP + 10.;
    for line in &lines {
        widgets::text(r, x, y, line, 54., Weight::Semibold, TEXT);
        y += 66.;
    }
    widgets::fitted(r, x, y + 6., meta, BODY, Weight::Regular, MUTED, w);
    y += 56.;
    let mut cx = x;
    for (label, color) in chips {
        let cw = r.measure(label, SMALL, Weight::Semibold) + 32.;
        r.rounded(Rect::new(cx, y, cw, 40.), 20., color.alpha(0.18));
        widgets::text(r, cx + 16., y + 8., label, SMALL, Weight::Semibold, *color);
        cx += cw + 12.;
    }
    y += 70.;
    let used = widgets::paragraph(
        r,
        x,
        y,
        overview,
        BODY,
        MUTED.mix(TEXT, 0.4),
        w.min(1100.),
        6,
    );
    (y + used + 30.).max(art.bottom() + 40.)
}

pub fn action_row(r: &mut Renderer, ctx: &Ctx, y: f32, buttons: &[(&str, String)], focus: usize) {
    let mut x = CONTENT.x;
    for (i, (icon, label)) in buttons.iter().enumerate() {
        let w = widgets::button_width(r, icon, label);
        widgets::button(
            r,
            ctx.icons,
            Rect::new(x, y, w, 72.),
            icon,
            label,
            i == focus,
        );
        crate::ui::hit(Rect::new(x, y, w, 72.), crate::ui::zone::BUTTONS, i);
        x += w + 20.;
    }
}

impl Screen for MovieDetail {
    fn point(&mut self, hit: crate::ui::Hit, _ctx: &mut Ctx) -> bool {
        if hit.zone == crate::ui::zone::BUTTONS {
            self.focus = hit.index.min(BUTTONS.len() - 1);
            return true;
        }
        false
    }

    fn update(&mut self, ctx: &mut Ctx) {
        if self.reload.poll(ctx.jobs)
            && let Some(m) = self.reload.data.take()
        {
            self.movie = m;
        }
        if (!self.started || self.reload.due(ctx.jobs, ctx.time, 600.)) && self.movie.id > 0 {
            self.started = true;
            let (c, id) = (ctx.config(KIND).clone(), self.movie.id);
            self.reload
                .request(ctx.jobs, ctx.time, move |t| radarr::movie(t, &c, id));
        }
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        match key {
            Key::Back => return Action::Pop,
            Key::Left => self.focus = self.focus.saturating_sub(1),
            Key::Right => self.focus = (self.focus + 1).min(BUTTONS.len() - 1),
            Key::Ok => {
                let config: ServiceConfig = ctx.config(KIND).clone();
                let id = self.movie.id;
                match self.focus {
                    0 => {
                        ctx.jobs
                            .action("Search started", move |t| radarr::search(t, &config, &[id]));
                    }
                    1 => {
                        return Action::Push(Box::new(Releases::new(
                            APP,
                            self.movie.title.clone(),
                            format!("movieId={id}"),
                        )));
                    }
                    2 => {
                        let monitored = !self.movie.monitored;
                        self.movie.monitored = monitored;
                        let message = if monitored {
                            "Monitored"
                        } else {
                            "Not monitored"
                        };
                        ctx.jobs.action(message, move |t| {
                            arr::set_monitored(t, &config, APP, "movie", id, monitored)
                        });
                    }
                    3 => {
                        return Action::Push(Box::new(super::common::TitleHistory::new(
                            APP,
                            id,
                            self.movie.title.clone(),
                        )));
                    }
                    _ => {
                        let c2 = config.clone();
                        return Action::Push(Box::new(Menu::new(
                            format!("Delete {}?", self.movie.title),
                            vec![
                                Item::new("Cancel", "close-outline", |_| Action::None),
                                Item::new(
                                    "Remove from Radarr, keep files",
                                    "trash-outline",
                                    move |ctx| {
                                        ctx.jobs.action("Movie removed", move |t| {
                                            radarr::delete(t, &config, id, false)
                                        });
                                        Action::Pop
                                    },
                                ),
                                Item::new("Remove and delete files", "trash-outline", move |ctx| {
                                    ctx.jobs.action("Movie and files deleted", move |t| {
                                        radarr::delete(t, &c2, id, true)
                                    });
                                    Action::Pop
                                }),
                            ],
                        )));
                    }
                }
            }
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        let m = self.movie.clone();
        let poster = arr_poster(ctx, APP, m.id);
        let mut meta = vec![m.year.to_string()];
        if m.runtime > 0 {
            meta.push(format::runtime(m.runtime));
        }
        if !m.certification.is_empty() {
            meta.push(m.certification.clone());
        }
        if m.rating > 0. {
            meta.push(format!("Rating {:.1}", m.rating));
        }
        if !m.studio.is_empty() {
            meta.push(m.studio.clone());
        }
        let state_color = match m.state() {
            "Downloaded" => ACCENT,
            "Missing" => RED,
            "Unmonitored" => FAINT,
            _ => BLUE,
        };
        let mut chips = vec![(m.state().to_owned(), state_color)];
        if !m.file_quality.is_empty() {
            chips.push((m.file_quality.clone(), BLUE));
        }
        if m.size_on_disk > 0. {
            chips.push((format::bytes(m.size_on_disk), MUTED));
        }
        if !m.genres.is_empty() {
            chips.push((
                m.genres
                    .iter()
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" · "),
                MUTED,
            ));
        }
        let y = detail_layout(
            r,
            ctx,
            poster,
            &m.title,
            &meta.join("  ·  "),
            &chips,
            &m.overview,
        );
        let buttons: Vec<(&str, String)> = BUTTONS
            .iter()
            .map(|(icon, label)| {
                if *label == "Monitor" {
                    if m.monitored {
                        ("bookmark", "Monitored".to_owned())
                    } else {
                        ("bookmark-outline", "Not monitored".to_owned())
                    }
                } else {
                    (*icon, (*label).to_owned())
                }
            })
            .collect();
        action_row(r, ctx, y.min(900.), &buttons, self.focus);
        if !m.file_name.is_empty() {
            widgets::fitted(
                r,
                CONTENT.x,
                y.min(900.) + 100.,
                &m.file_name,
                SMALL,
                Weight::Regular,
                FAINT,
                CONTENT.w,
            );
        }
    }
}

/// Search results from Radarr's lookup, then quality profile and root folder choice.
pub struct AddMovie {
    term: String,
    results: Loader<Vec<Movie>>,
    options: Loader<(Vec<Choice>, Vec<String>)>,
    focus: usize,
    scroll: Scroll,
    started: bool,
}

impl AddMovie {
    /// When opened for one known title ("tmdb:123"), the result with that id.
    fn exact(&self) -> Option<usize> {
        let id: i64 = self.term.strip_prefix("tmdb:")?.parse().ok()?;
        self.results
            .data
            .as_deref()?
            .iter()
            .position(|x| x.tmdb_id == id)
    }

    pub fn new(term: String) -> Self {
        Self {
            term,
            results: Loader::default(),
            options: Loader::default(),
            focus: 0,
            scroll: Scroll::default(),
            started: false,
        }
    }
}

/// 0 for 4K/UHD profiles, 1 for HD, 2 for SD, 3 for anything else.
pub fn profile_rank(name: &str) -> u8 {
    let n = name.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    if has(&["2160", "4k", "uhd", "ultra"]) {
        0
    } else if has(&["1080", "720", "hd"]) {
        1
    } else if has(&["sd", "480", "576", "dvd"]) {
        2
    } else {
        3
    }
}

/// Builds the profile → root folder → confirm chain shared by Radarr and Sonarr adds.
pub fn add_chain(
    title: String,
    mut profiles: Vec<Choice>,
    roots: Vec<String>,
    add: impl Fn(&mut Ctx, Choice, String, bool) + Clone + 'static,
) -> Action {
    if profiles.is_empty() || roots.is_empty() {
        return Action::Toast(
            "Set up a quality profile and root folder on the server first".into(),
        );
    }
    // The server's own profiles, best quality first (4K, then HD, then SD), so OK on the
    // first entry picks the best one.
    profiles.sort_by_key(|p| profile_rank(&p.name));
    let items = profiles
        .into_iter()
        .map(|profile| {
            let roots = roots.clone();
            let add = add.clone();
            let title = title.clone();
            Item::new(profile.name.clone(), "layers-outline", move |_| {
                let items = roots
                    .iter()
                    .map(|root| {
                        let (profile, root, add, title) =
                            (profile.clone(), root.clone(), add.clone(), title.clone());
                        Item::new(root.clone(), "server-outline", move |_| {
                            let (p2, r2, add2) = (profile.clone(), root.clone(), add.clone());
                            Action::Push(Box::new(Menu::new(
                                format!("Add {title}"),
                                vec![
                                    Item::new("Add and search now", "search-outline", move |ctx| {
                                        add(ctx, profile, root, true);
                                        Action::None
                                    }),
                                    Item::new(
                                        "Add without searching",
                                        "add-circle-outline",
                                        move |ctx| {
                                            add2(ctx, p2, r2, false);
                                            Action::None
                                        },
                                    ),
                                ],
                            )))
                        })
                    })
                    .collect();
                Action::Push(Box::new(Menu::new("Root folder", items)))
            })
        })
        .collect();
    Action::Push(Box::new(Menu::new("Quality profile", items)))
}

impl Screen for AddMovie {
    fn point(&mut self, hit: crate::ui::Hit, _ctx: &mut Ctx) -> bool {
        if hit.zone == crate::ui::zone::CONTENT {
            self.focus = hit.index;
            return true;
        }
        // The detail page's single button.
        hit.zone == crate::ui::zone::BUTTONS
    }

    fn update(&mut self, ctx: &mut Ctx) {
        self.results.poll(ctx.jobs);
        self.options.poll(ctx.jobs);
        if !self.started {
            self.started = true;
            let c = ctx.config(KIND).clone();
            let term = self.term.clone();
            self.results
                .request(ctx.jobs, ctx.time, move |t| radarr::lookup(t, &c, &term));
            let c = ctx.config(KIND).clone();
            self.options.request(ctx.jobs, ctx.time, move |t| {
                Ok((
                    arr::quality_profiles(t, &c, APP)?,
                    arr::root_folders(t, &c, APP)?,
                ))
            });
        }
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        let items = self.results.data.as_deref().unwrap_or(&[]);
        let columns = ((CONTENT.w + 36.) / (POSTER_W + 36.)).floor() as usize;
        if key == Key::Back {
            return Action::Pop;
        }
        let exact = self.exact();
        if let Some(index) = exact {
            self.focus = index;
        }
        if exact.is_some() && key != Key::Ok {
            // The detail page has one button; nothing to move between.
        } else if let Some(next) = grid_move(self.focus, items.len(), columns, key) {
            self.focus = next;
        } else if key == Key::Ok
            && let Some(movie) = items.get(self.focus).cloned()
        {
            if movie.id > 0 {
                return Action::Push(Box::new(MovieDetail::new(movie)));
            }
            let Some((profiles, roots)) = self.options.data.clone() else {
                return Action::Toast(
                    self.options
                        .error
                        .clone()
                        .unwrap_or_else(|| "Still loading profiles…".into()),
                );
            };
            let config = ctx.config(KIND).clone();
            let title = movie.title.clone();
            return add_chain(title, profiles, roots, move |ctx, profile, root, search| {
                let (c, m) = (config.clone(), movie.clone());
                let message = format!("{} added", m.title);
                ctx.jobs.action(message, move |t| {
                    radarr::add(t, &c, &m, &profile, &root, search).map(|_| ())
                });
            });
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        // Opened for one known title (from a dashboard row): a detail page, not a grid.
        if let Some(index) = self.exact() {
            let m = self.results.data.as_deref().unwrap_or(&[])[index].clone();
            let poster = if m.id > 0 {
                arr_poster(ctx, APP, m.id)
            } else {
                public_poster(ctx, m.remote_poster.as_deref())
            };
            let mut meta = vec!["Movie".to_owned()];
            if m.year > 0 {
                meta.push(m.year.to_string());
            }
            if !m.certification.is_empty() {
                meta.push(m.certification.clone());
            }
            if m.runtime > 0 {
                meta.push(format::runtime(m.runtime));
            }
            if m.rating > 0. {
                meta.push(format!("Rating {:.1}", m.rating));
            }
            let mut chips = Vec::new();
            if m.id > 0 {
                chips.push(("In library".to_owned(), ACCENT));
            }
            if !m.genres.is_empty() {
                chips.push((
                    m.genres
                        .iter()
                        .take(3)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" · "),
                    MUTED,
                ));
            }
            let y = detail_layout(
                r,
                ctx,
                poster,
                &m.title,
                &meta.join("  ·  "),
                &chips,
                &m.overview,
            );
            let button = if m.id > 0 {
                ("film-outline", "Open in library".to_owned())
            } else {
                ("add-circle-outline", "Add to Radarr…".to_owned())
            };
            action_row(r, ctx, y.min(900.), &[button], 0);
            return;
        }
        widgets::heading(r, CONTENT.x, TOP, "Add a movie");
        widgets::text(
            r,
            CONTENT.x,
            TOP + 86.,
            &super::common::lookup_caption(
                &self.term,
                self.results
                    .data
                    .as_deref()
                    .and_then(|r| r.first())
                    .map(|m| m.title.as_str()),
            ),
            BODY,
            Weight::Regular,
            MUTED,
        );
        let area = Rect::new(CONTENT.x, 220., CONTENT.w, 730.);
        if widgets::status(
            r,
            ctx.icons,
            area.x,
            area.y,
            self.results.loading(),
            self.results.error.as_deref(),
            self.results.data.is_some(),
        ) {
            return;
        }
        let items = self.results.data.as_deref().unwrap_or(&[]);
        if items.is_empty() {
            widgets::empty(
                r,
                ctx.icons,
                area.x,
                area.y,
                "search-outline",
                "Nothing found",
            );
            return;
        }
        let tiles: Vec<Tile> = items
            .iter()
            .map(|m| Tile {
                title: m.title.clone(),
                subtitle: format::year_rated(m.year, &m.certification),
                texture: if m.id > 0 {
                    arr_poster(ctx, APP, m.id)
                } else {
                    public_poster(ctx, m.remote_poster.as_deref())
                },
                badge: (m.id > 0).then(|| ("In library".to_owned(), ACCENT)),
            })
            .collect();
        poster_grid(
            r,
            ctx,
            area,
            &tiles,
            Some(self.focus.min(items.len() - 1)),
            &mut self.scroll,
        );
        let focused = &items[self.focus.min(items.len() - 1)];
        synopsis(
            r,
            Rect::new(area.x, area.bottom() + 20., area.w, 90.),
            &focused.overview,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_rank_4k_then_hd_then_sd() {
        let mut names = vec!["Any", "SD", "HD-1080p", "Ultra-HD", "HD - 720p/1080p"];
        names.sort_by_key(|n| profile_rank(n));
        assert_eq!(
            names,
            ["Ultra-HD", "HD-1080p", "HD - 720p/1080p", "SD", "Any"]
        );
    }
}
