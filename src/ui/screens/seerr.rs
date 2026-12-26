//! Seerr: discovery rows, search, requesting (with a season picker), approving and declining
//! requests, and open issues.
use super::common::{
    TabEvent, Tabs, Tile, list, list_move, not_set_up, not_set_up_key, poster_grid, public_poster,
    synopsis,
};
use super::shelf::Poster;
use crate::core::config::ServiceKind;
use crate::domain::seerr::{self, Filter, Issue, Media, MediaType, Request, availability_label};
use crate::graphics::renderer::{Rect, Renderer, Weight};
use crate::ui::{
    Action, Ctx, Key, Screen, format,
    jobs::Loader,
    keyboard::Keyboard,
    menu::{Item, Menu},
    theme::*,
    widgets::{self, Scroll, grid_move},
};

const KIND: ServiceKind = ServiceKind::Seerr;

pub(super) fn status_color(status: i64) -> crate::graphics::renderer::Color {
    match status {
        5 => ACCENT,
        4 => BLUE,
        2 | 3 => ORANGE,
        _ => MUTED,
    }
}

pub fn request_menu(ctx: &Ctx, request: &Request) -> Menu {
    let config = ctx.config(KIND).clone();
    let (c1, c2, c3) = (config.clone(), config.clone(), config);
    let id = request.id;
    let mut items = Vec::new();
    if request.status == 1 {
        items.push(Item::new("Approve", "thumbs-up-outline", move |ctx| {
            ctx.jobs
                .action("Request approved", move |t| seerr::approve(t, &c1, id));
            Action::None
        }));
        items.push(Item::new("Decline", "thumbs-down-outline", move |ctx| {
            ctx.jobs
                .action("Request declined", move |t| seerr::decline(t, &c2, id));
            Action::None
        }));
    }
    let title = request.title.clone();
    items.push(Item::new("Delete request", "trash-outline", move |_| {
        Action::Push(Box::new(Menu::confirm(
            format!("Delete the request for {title}?"),
            "Delete request",
            move |ctx| {
                ctx.jobs.action("Request deleted", move |t| {
                    seerr::delete_request(t, &c3, id)
                });
                Action::None
            },
        )))
    }));
    let seasons = if request.seasons.is_empty() {
        String::new()
    } else {
        format!(
            " · seasons {}",
            request
                .seasons
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    Menu::new(request.title.clone(), items).subtitle(format!(
        "{} · requested by {}{seasons}",
        request.status_label(),
        request.requested_by
    ))
}

pub struct Seerr {
    tabs: Tabs,
    view: usize,
    discover: super::discover::Discover,
    requests: Loader<Vec<Request>>,
    filter: Filter,
    issues: Loader<Vec<Issue>>,
    list_focus: [usize; 2],
    list_scroll: [Scroll; 2],
}

impl Default for Seerr {
    fn default() -> Self {
        Self {
            tabs: Tabs::new(&["Discover", "Requests", "Issues", "Search"]),
            view: 0,
            discover: Default::default(),
            requests: Loader::default(),
            filter: Filter::All,
            issues: Loader::default(),
            list_focus: [0; 2],
            list_scroll: [Scroll::default(); 2],
        }
    }
}

fn search_keyboard() -> Keyboard {
    Keyboard::new("Search movies and series", "", |query, _| {
        if query.trim().is_empty() {
            Action::None
        } else {
            Action::Push(Box::new(SearchResults::new(query)))
        }
    })
}

impl Screen for Seerr {
    fn point(&mut self, hit: crate::ui::Hit, ctx: &mut Ctx) -> bool {
        if !ctx.configured(KIND) {
            return hit.zone == crate::ui::zone::BUTTONS;
        }
        if let Some(selected) = self.tabs.point(hit) {
            if selected < 3 {
                self.view = selected;
            }
            return true;
        }
        if self.view == 0 && self.discover.point(hit) {
            self.tabs.focused = false;
            return true;
        }
        if hit.zone == crate::ui::zone::CONTENT && self.view > 0 {
            self.tabs.focused = false;
            self.list_focus[self.view - 1] = hit.index;
            return true;
        }
        false
    }

    fn update(&mut self, ctx: &mut Ctx) {
        if !ctx.configured(KIND) {
            return;
        }
        let config = ctx.config(KIND).clone();
        match self.view {
            0 => self.discover.update(ctx),
            1 => {
                self.requests.poll(ctx.jobs);
                if self.requests.due(ctx.jobs, ctx.time, 60.) {
                    let filter = self.filter;
                    self.requests.request(ctx.jobs, ctx.time, move |t| {
                        seerr::requests(t, &config, filter)
                    });
                }
            }
            2 => {
                self.issues.poll(ctx.jobs);
                if self.issues.due(ctx.jobs, ctx.time, 120.) {
                    self.issues
                        .request(ctx.jobs, ctx.time, move |t| seerr::issues(t, &config));
                }
            }
            _ => {}
        }
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        if !ctx.configured(KIND) {
            return not_set_up_key(key);
        }
        if self.tabs.focused && key == Key::Ok && self.tabs.selected == 3 {
            return Action::Push(Box::new(search_keyboard()));
        }
        match self.tabs.key(key) {
            TabEvent::Handled(action) => return action,
            TabEvent::Changed => {
                if self.tabs.selected < 3 {
                    self.view = self.tabs.selected;
                }
                return Action::None;
            }
            TabEvent::Content => {}
        }
        match self.view {
            0 => match self.discover.key(key, ctx) {
                Some(super::discover::Outcome::TabsUp) => self.tabs.focused = true,
                Some(super::discover::Outcome::Action(action)) => return action,
                None => {}
            },
            1 => {
                let items = self.requests.data.as_deref().unwrap_or(&[]);
                if let Some(next) = list_move(self.list_focus[0], items.len(), key) {
                    self.list_focus[0] = next;
                } else if key == Key::Up {
                    self.tabs.focused = true;
                } else if key == Key::Menu {
                    self.filter = if self.filter == Filter::All {
                        Filter::Pending
                    } else {
                        Filter::All
                    };
                    self.requests.reset();
                    self.list_focus[0] = 0;
                    let label = if self.filter == Filter::Pending {
                        "Showing pending requests"
                    } else {
                        "Showing all requests"
                    };
                    return Action::Toast(label.into());
                } else if key == Key::Ok
                    && let Some(request) = items.get(self.list_focus[0])
                {
                    return Action::Push(Box::new(request_menu(ctx, request)));
                }
            }
            _ => {
                let items = self.issues.data.as_deref().unwrap_or(&[]);
                if let Some(next) = list_move(self.list_focus[1], items.len(), key) {
                    self.list_focus[1] = next;
                } else if key == Key::Up {
                    self.tabs.focused = true;
                } else if key == Key::Ok
                    && let Some(issue) = items.get(self.list_focus[1])
                {
                    let (config, id) = (ctx.config(KIND).clone(), issue.id);
                    let reply_config = config.clone();
                    return Action::Push(Box::new(
                        Menu::new(
                            format!("{} issue · {}", issue.kind, issue.title),
                            vec![
                                Item::new("Reply", "chatbubble-outline", move |_| {
                                    Action::Push(Box::new(Keyboard::new(
                                        "Reply to the issue",
                                        "",
                                        move |message, ctx| {
                                            if message.trim().is_empty() {
                                                return Action::None;
                                            }
                                            ctx.jobs.action("Reply sent", move |t| {
                                                seerr::comment_issue(t, &reply_config, id, &message)
                                            });
                                            Action::None
                                        },
                                    )))
                                }),
                                Item::new(
                                    "Mark as resolved",
                                    "checkmark-circle-outline",
                                    move |ctx| {
                                        ctx.jobs.action("Issue resolved", move |t| {
                                            seerr::resolve_issue(t, &config, id)
                                        });
                                        Action::None
                                    },
                                ),
                            ],
                        )
                        .subtitle(issue.message.clone()),
                    ));
                }
            }
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        if !ctx.configured(KIND) {
            widgets::app_heading(r, ctx.icons, content().x, TOP, "seerr", "Seerr");
            not_set_up(r, ctx, KIND, 220.);
            return;
        }
        let top = self.tabs.draw(r, ctx.icons, "seerr", "Seerr");
        let focused = !self.tabs.focused;
        let area = Rect::new(content().x, top, content().w, 1080. - top - 20.);
        match self.view {
            0 => self.discover.draw(r, ctx, area, focused),
            1 => {
                let label = if self.filter == Filter::Pending {
                    "Pending only · hold OK to show all"
                } else {
                    "All requests · hold OK to show pending only"
                };
                widgets::text_right(
                    r,
                    content().right(),
                    TOP + 30.,
                    label,
                    SMALL,
                    Weight::Regular,
                    MUTED,
                );
                if widgets::status(
                    r,
                    ctx.icons,
                    area.x,
                    area.y,
                    self.requests.loading(),
                    self.requests.error.as_deref(),
                    self.requests.data.is_some(),
                ) {
                    return;
                }
                let items = self.requests.data.as_deref().unwrap_or(&[]);
                if items.is_empty() {
                    widgets::empty(
                        r,
                        ctx.icons,
                        area.x,
                        area.y,
                        "checkmark-circle-outline",
                        "No requests",
                    );
                    return;
                }
                self.list_focus[0] = self.list_focus[0].min(items.len() - 1);
                let posters: Vec<_> = items
                    .iter()
                    .map(|q| public_poster(ctx, q.poster.as_deref()))
                    .collect();
                let now = format::now();
                list(
                    r,
                    area,
                    items.len(),
                    focused.then_some(self.list_focus[0]),
                    &mut self.list_scroll[0],
                    150.,
                    |r, rect, n, f| {
                        let q = &items[n];
                        widgets::row(r, rect, f);
                        let art = Rect::new(rect.x + 16., rect.y + 12., 76., rect.h - 24.);
                        match posters[n] {
                            Some(t) => r.image(t, art, 8., TEXT),
                            None => r.rounded(art, 8., PANEL_HI),
                        }
                        let kind = if q.kind == MediaType::Movie {
                            "Movie"
                        } else {
                            "Series"
                        };
                        widgets::fitted(
                            r,
                            rect.x + 120.,
                            rect.y + 22.,
                            &q.title,
                            BODY,
                            Weight::Semibold,
                            TEXT,
                            rect.w - 600.,
                        );
                        widgets::fitted(
                            r,
                            rect.x + 120.,
                            rect.y + 62.,
                            &format!(
                                "{kind} · requested by {} · {}",
                                q.requested_by,
                                format::ago(&q.created, now)
                            ),
                            SMALL,
                            Weight::Regular,
                            MUTED,
                            rect.w - 600.,
                        );
                        let color = match q.status {
                            1 => ORANGE,
                            2 | 5 => ACCENT,
                            3 | 4 => RED,
                            _ => MUTED,
                        };
                        widgets::text_right(
                            r,
                            rect.right() - 28.,
                            rect.y + 22.,
                            q.status_label(),
                            SMALL,
                            Weight::Semibold,
                            color,
                        );
                        let availability = availability_label(q.media_status);
                        widgets::text_right(
                            r,
                            rect.right() - 28.,
                            rect.y + 62.,
                            availability,
                            19.,
                            Weight::Regular,
                            MUTED,
                        );
                    },
                );
            }
            _ => {
                if widgets::status(
                    r,
                    ctx.icons,
                    area.x,
                    area.y,
                    self.issues.loading(),
                    self.issues.error.as_deref(),
                    self.issues.data.is_some(),
                ) {
                    return;
                }
                let items = self.issues.data.as_deref().unwrap_or(&[]);
                if items.is_empty() {
                    widgets::empty(
                        r,
                        ctx.icons,
                        area.x,
                        area.y,
                        "checkmark-circle-outline",
                        "No open issues",
                    );
                    return;
                }
                self.list_focus[1] = self.list_focus[1].min(items.len() - 1);
                let now = format::now();
                list(
                    r,
                    area,
                    items.len(),
                    focused.then_some(self.list_focus[1]),
                    &mut self.list_scroll[1],
                    130.,
                    |r, rect, n, f| {
                        let issue = &items[n];
                        widgets::row(r, rect, f);
                        r.rounded(
                            Rect::new(rect.x + 24., rect.y + 22., 8., rect.h - 44.),
                            4.,
                            ORANGE,
                        );
                        widgets::fitted(
                            r,
                            rect.x + 52.,
                            rect.y + 16.,
                            &format!("{} · {} issue", issue.title, issue.kind),
                            BODY,
                            Weight::Semibold,
                            TEXT,
                            rect.w - 400.,
                        );
                        widgets::fitted(
                            r,
                            rect.x + 52.,
                            rect.y + 56.,
                            &issue.message,
                            SMALL,
                            Weight::Regular,
                            MUTED,
                            rect.w - 400.,
                        );
                        widgets::text_right(
                            r,
                            rect.right() - 28.,
                            rect.y + 16.,
                            &issue.reporter,
                            SMALL,
                            Weight::Semibold,
                            MUTED,
                        );
                        widgets::text_right(
                            r,
                            rect.right() - 28.,
                            rect.y + 56.,
                            &format::ago(&issue.created, now),
                            19.,
                            Weight::Regular,
                            FAINT,
                        );
                    },
                );
            }
        }
    }
}

/// Search results grid.
pub struct SearchResults {
    query: String,
    /// A Seerr discover path to list instead of searching (genre, studio, network), with the
    /// title to show.
    browse: Option<(String, String)>,
    results: Loader<Vec<Media>>,
    focus: usize,
    scroll: Scroll,
    started: bool,
    /// A browsed list grows page by page as focus nears its end.
    grid: super::grid::Grid,
    items: Vec<Media>,
    page: u32,
    finished: bool,
    next: Loader<Vec<Media>>,
}

impl SearchResults {
    /// Lists what Seerr's discover `path` returns, headed `title`.
    pub fn browse(title: String, path: String) -> Self {
        let mut s = Self::new(String::new());
        s.browse = Some((title, path));
        s
    }

    pub fn new(query: String) -> Self {
        Self {
            query,
            browse: None,
            results: Loader::default(),
            focus: 0,
            scroll: Scroll::default(),
            started: false,
            grid: super::grid::Grid::default(),
            items: Vec::new(),
            page: 1,
            finished: false,
            next: Loader::default(),
        }
    }
}

impl SearchResults {
    /// A browsed list: the grid with names under the focused row, scrolling down the page.
    fn draw_browse(&mut self, r: &mut Renderer, ctx: &mut Ctx, title: &str) {
        let x = content().x;
        const FIRST: f32 = 236.;
        self.grid.fit(content().w);
        let focus = self.focus.min(self.items.len().saturating_sub(1));
        let (top, bottom) = super::grid::Grid::span(FIRST, focus / self.grid.cols);
        self.scroll.follow(top - 40., bottom + 20., 1080.);
        self.scroll.step();
        let off = self.scroll.offset;
        widgets::heading(r, x, TOP - off, title);
        if self.items.is_empty() {
            if widgets::status(
                r,
                ctx.icons,
                x,
                220.,
                self.results.loading(),
                self.results.error.as_deref(),
                self.results.data.is_some(),
            ) {
                return;
            }
            widgets::empty(r, ctx.icons, x, 220., "search-outline", "Nothing found");
            return;
        }
        let cards: Vec<Poster> = self
            .items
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
        self.grid.draw(
            r,
            ctx,
            x,
            content().w,
            FIRST - off,
            &cards,
            Some(focus),
            crate::ui::zone::CONTENT,
        );
    }
}

impl Screen for SearchResults {
    fn point(&mut self, hit: crate::ui::Hit, _ctx: &mut Ctx) -> bool {
        if hit.zone == crate::ui::zone::CONTENT {
            self.focus = hit.index;
            return true;
        }
        false
    }

    fn update(&mut self, ctx: &mut Ctx) {
        self.results.poll(ctx.jobs);
        if let Some((_, path)) = &self.browse {
            if self.items.is_empty()
                && let Some(first) = &self.results.data
            {
                self.items = first.clone();
                self.finished = first.is_empty();
            }
            if self.next.poll(ctx.jobs) {
                let more = self.next.data.take().unwrap_or_default();
                let before = self.items.len();
                for m in more {
                    if !self
                        .items
                        .iter()
                        .any(|i| i.kind == m.kind && i.tmdb_id == m.tmdb_id)
                    {
                        self.items.push(m);
                    }
                }
                self.finished = self.items.len() == before;
                self.page += 1;
            }
            // Read the next page once focus is within a couple of rows of the end.
            let cols = self.grid.cols.max(1);
            let near_end = self.focus / cols + 3 >= self.items.len().div_ceil(cols);
            if self.started
                && !self.items.is_empty()
                && near_end
                && !self.finished
                && !self.next.loading()
            {
                let (c, path, page) = (ctx.config(KIND).clone(), path.clone(), self.page + 1);
                self.next.request(ctx.jobs, ctx.time, move |t| {
                    seerr::browse_page(t, &c, &path, page)
                });
            }
        }
        if !self.started {
            self.started = true;
            let (c, q) = (ctx.config(KIND).clone(), self.query.clone());
            let path = self.browse.as_ref().map(|b| b.1.clone());
            self.results
                .request(ctx.jobs, ctx.time, move |t| match path {
                    Some(path) => seerr::browse(t, &c, &path),
                    None => seerr::search(t, &c, &q),
                });
        }
    }

    fn key(&mut self, key: Key, _ctx: &mut Ctx) -> Action {
        if self.browse.is_some() {
            if key == Key::Back {
                return Action::Pop;
            }
            if let Some(next) = self.grid.step(self.focus, self.items.len(), key) {
                self.focus = next;
            } else if key == Key::Left {
                return Action::FocusRail;
            } else if key == Key::Ok
                && let Some(media) = self.items.get(self.focus)
            {
                return Action::Push(Box::new(MediaDetail::new(media.clone())));
            }
            return Action::None;
        }
        let items = self.results.data.as_deref().unwrap_or(&[]);
        let columns = ((content().w + 36.) / (POSTER_W + 36.)).floor() as usize;
        if key == Key::Back {
            return Action::Pop;
        }
        if let Some(next) = grid_move(self.focus, items.len(), columns, key) {
            self.focus = next;
        } else if key == Key::Ok
            && let Some(media) = items.get(self.focus)
        {
            return Action::Push(Box::new(MediaDetail::new(media.clone())));
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        if let Some((title, _)) = &self.browse {
            return self.draw_browse(r, ctx, &title.clone());
        }
        match &self.browse {
            Some((title, _)) => widgets::heading(r, content().x, TOP, title),
            None => {
                widgets::heading(r, content().x, TOP, "Search");
                widgets::text(
                    r,
                    content().x,
                    TOP + 86.,
                    &format!("Results for \u{201c}{}\u{201d}", self.query),
                    BODY,
                    Weight::Regular,
                    MUTED,
                );
            }
        }
        let area = Rect::new(content().x, 220., content().w, 730.);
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
            .map(|m| {
                let label = availability_label(m.status);
                Tile {
                    title: m.title.clone(),
                    subtitle: format!(
                        "{} · {}",
                        if m.kind == MediaType::Movie {
                            "Movie"
                        } else {
                            "Series"
                        },
                        m.year
                    ),
                    texture: public_poster(ctx, m.poster.as_deref()),
                    badge: (!label.is_empty()).then(|| (label.to_owned(), status_color(m.status))),
                }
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

pub use super::title::MediaDetail;

/// Choose seasons to request.
pub struct SeasonPicker {
    title: String,
    tmdb_id: i64,
    seasons: Vec<seerr::SeasonInfo>,
    options: Option<seerr::RequestOptions>,
    chosen: Vec<bool>,
    focus: usize,
    scroll: Scroll,
}

impl SeasonPicker {
    pub fn new(
        title: String,
        tmdb_id: i64,
        seasons: Vec<seerr::SeasonInfo>,
        options: Option<seerr::RequestOptions>,
    ) -> Self {
        let chosen = seasons.iter().map(|s| s.status == 0).collect();
        Self {
            title,
            tmdb_id,
            seasons,
            options,
            chosen,
            focus: 0,
            scroll: Scroll::default(),
        }
    }
}

impl Screen for SeasonPicker {
    fn point(&mut self, hit: crate::ui::Hit, _ctx: &mut Ctx) -> bool {
        match hit.zone {
            crate::ui::zone::CONTENT => {
                self.focus = hit.index.min(self.seasons.len());
                true
            }
            crate::ui::zone::BUTTONS => {
                self.focus = self.seasons.len();
                true
            }
            _ => false,
        }
    }

    fn overlay(&self) -> bool {
        true
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        let rows = self.seasons.len() + 1;
        match key {
            Key::Back => return Action::Pop,
            Key::Up => self.focus = self.focus.saturating_sub(1),
            Key::Down => self.focus = (self.focus + 1).min(rows - 1),
            Key::Ok if self.focus < self.seasons.len() => {
                if self.seasons[self.focus].status == 0 {
                    self.chosen[self.focus] = !self.chosen[self.focus];
                }
            }
            Key::Ok => {
                let picked: Vec<i64> = self
                    .seasons
                    .iter()
                    .zip(&self.chosen)
                    .filter(|(s, c)| **c && s.status == 0)
                    .map(|(s, _)| s.number)
                    .collect();
                if picked.is_empty() {
                    return Action::Toast("Choose at least one season".into());
                }
                return Action::Many(vec![
                    Action::Pop,
                    super::title::request_flow(
                        ctx,
                        MediaType::Tv,
                        self.tmdb_id,
                        &self.title,
                        picked,
                        self.options.clone(),
                    ),
                ]);
            }
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        r.fill(Rect::new(0., 0., 1920., 1080.), BG.alpha(0.75));
        let panel = Rect::new(560., 120., 800., 840.);
        r.rounded(panel, 24., PANEL);
        widgets::fitted(
            r,
            panel.x + 40.,
            panel.y + 36.,
            &format!("Request {}", self.title),
            H2,
            Weight::Semibold,
            TEXT,
            panel.w - 80.,
        );
        let area = Rect::new(panel.x + 30., panel.y + 110., panel.w - 60., panel.h - 250.);
        let seasons = &self.seasons;
        let chosen = &self.chosen;
        let focus = self.focus;
        list(
            r,
            area,
            seasons.len(),
            (focus < seasons.len()).then_some(focus),
            &mut self.scroll,
            84.,
            |r, rect, n, f| {
                let s = &seasons[n];
                if f {
                    r.rounded(rect, 14., PANEL_HI);
                }
                let available = s.status != 0;
                let icon = if available {
                    "checkmark-circle-outline"
                } else if chosen[n] {
                    "checkmark-outline"
                } else {
                    "add-circle-outline"
                };
                ctx.icons.draw(
                    r,
                    icon,
                    Rect::new(rect.x + 20., rect.y + 18., 34., 34.),
                    if available {
                        FAINT
                    } else if chosen[n] {
                        ACCENT
                    } else {
                        MUTED
                    },
                );
                let name = if s.name.is_empty() {
                    format!("Season {}", s.number)
                } else {
                    s.name.clone()
                };
                widgets::text(
                    r,
                    rect.x + 76.,
                    rect.y + 20.,
                    &name,
                    BODY,
                    Weight::Semibold,
                    if available { FAINT } else { TEXT },
                );
                let right = if available {
                    availability_label(s.status).to_owned()
                } else {
                    format!("{} episodes", s.episodes)
                };
                widgets::text_right(
                    r,
                    rect.right() - 20.,
                    rect.y + 22.,
                    &right,
                    SMALL,
                    Weight::Regular,
                    MUTED,
                );
            },
        );
        let count = self
            .chosen
            .iter()
            .zip(&self.seasons)
            .filter(|(c, s)| **c && s.status == 0)
            .count();
        widgets::button(
            r,
            ctx.icons,
            Rect::new(panel.x + 40., panel.bottom() - 120., panel.w - 80., 76.),
            "add-circle-outline",
            &format!("Request {count} season(s)"),
            focus == seasons.len(),
        );
        crate::ui::hit(
            Rect::new(panel.x + 40., panel.bottom() - 120., panel.w - 80., 76.),
            crate::ui::zone::BUTTONS,
            0,
        );
    }
}
