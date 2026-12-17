//! Seerr: discovery rows, search, requesting (with a season picker), approving and declining
//! requests, and open issues.
use super::common::{
    TabEvent, Tabs, Tile, list, list_move, not_set_up, not_set_up_key, poster_grid, public_poster,
    synopsis,
};
use super::radarr::{action_row, detail_layout};
use crate::core::config::ServiceKind;
use crate::domain::seerr::{
    self, Details, Filter, Issue, Media, MediaType, Request, Row, availability_label,
};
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

fn status_color(status: i64) -> crate::graphics::renderer::Color {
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
    rows: Vec<Loader<Vec<Media>>>,
    row: usize,
    columns: Vec<usize>,
    row_scroll: Vec<Scroll>,
    scroll: Scroll,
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
            rows: Row::ALL.iter().map(|_| Loader::default()).collect(),
            row: 0,
            columns: vec![0; Row::ALL.len()],
            row_scroll: vec![Scroll::default(); Row::ALL.len()],
            scroll: Scroll::default(),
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
        let rows = crate::ui::zone::ROWS;
        if self.view == 0 && hit.zone >= rows && ((hit.zone - rows) as usize) < self.rows.len() {
            self.tabs.focused = false;
            self.row = (hit.zone - rows) as usize;
            self.columns[self.row] = hit.index;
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
            0 => {
                for (loader, row) in self.rows.iter_mut().zip(Row::ALL) {
                    loader.poll(ctx.jobs);
                    if loader.due(ctx.jobs, ctx.time, 1800.) {
                        let c = config.clone();
                        let (key, country) = (ctx.settings.tmdb(), ctx.settings.rating_country());
                        loader.request(ctx.jobs, ctx.time, move |t| {
                            let mut items = seerr::discover(t, &c, row)?;
                            // Age ratings from TMDB when there is a key (one call per title).
                            if !key.is_empty() {
                                for m in &mut items {
                                    m.certification = crate::domain::discover::tmdb_certification(
                                        t, &key, m.kind, m.tmdb_id, country,
                                    );
                                }
                            }
                            Ok(items)
                        });
                    }
                }
            }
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
            0 => {
                let len = self.rows[self.row].data.as_ref().map_or(0, Vec::len);
                let column = &mut self.columns[self.row];
                match key {
                    Key::Up if self.row == 0 => self.tabs.focused = true,
                    Key::Up => self.row -= 1,
                    Key::Down if self.row + 1 < self.rows.len() => self.row += 1,
                    Key::Left if *column == 0 => return Action::FocusRail,
                    Key::Left => *column -= 1,
                    Key::Right if *column + 1 < len => *column += 1,
                    Key::Ok => {
                        if let Some(media) = self.rows[self.row]
                            .data
                            .as_ref()
                            .and_then(|r| r.get(*column))
                        {
                            return Action::Push(Box::new(MediaDetail::new(media.clone())));
                        }
                    }
                    _ => {}
                }
            }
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
            widgets::heading(r, content().x, TOP, "Seerr");
            not_set_up(r, ctx, KIND, 220.);
            return;
        }
        let top = self.tabs.draw(r, "Seerr");
        let focused = !self.tabs.focused;
        let area = Rect::new(content().x, top, content().w, 1080. - top - 20.);
        match self.view {
            0 => {
                let row_h = 470.;
                self.scroll.follow(
                    self.row as f32 * row_h,
                    (self.row + 1) as f32 * row_h,
                    area.h,
                );
                self.scroll.step();
                r.push_clip(Rect::new(
                    area.x - 20.,
                    area.y - 10.,
                    area.w + 40.,
                    area.h + 10.,
                ));
                let poster_w = 190.;
                let step = poster_w + 30.;
                for (i, row) in Row::ALL.iter().enumerate() {
                    let y = area.y + i as f32 * row_h - self.scroll.offset;
                    if y + row_h < area.y || y > 1080. {
                        continue;
                    }
                    widgets::text(r, area.x, y, row.title(), H2, Weight::Semibold, TEXT);
                    let loader = &self.rows[i];
                    let line = Rect::new(area.x, y + 60., area.w, row_h - 80.);
                    if widgets::status(
                        r,
                        ctx.icons,
                        line.x,
                        line.y,
                        loader.loading(),
                        loader.error.as_deref(),
                        loader.data.is_some(),
                    ) {
                        continue;
                    }
                    let items = loader.data.as_deref().unwrap_or(&[]);
                    let column = self.columns[i].min(items.len().saturating_sub(1));
                    let scroll = &mut self.row_scroll[i];
                    if i == self.row {
                        scroll.follow(
                            column as f32 * step,
                            column as f32 * step + poster_w,
                            line.w,
                        );
                    }
                    scroll.step();
                    let offset = scroll.offset;
                    for (n, media) in items.iter().enumerate() {
                        let x = line.x + n as f32 * step - offset;
                        if x + step < line.x - 20. || x > line.right() + 20. {
                            continue;
                        }
                        let texture = public_poster(ctx, media.poster.as_deref());
                        let label = availability_label(media.status);
                        let badge =
                            (!label.is_empty()).then(|| (label, status_color(media.status)));
                        widgets::poster(
                            r,
                            ctx.icons,
                            Rect::new(x, line.y, poster_w, line.h),
                            texture,
                            &media.title,
                            &format::year_rated(&media.year, &media.certification),
                            focused && i == self.row && n == column,
                            badge,
                        );
                        crate::ui::hit(
                            Rect::new(x, line.y, poster_w, poster_w * 1.5),
                            crate::ui::zone::ROWS + i as u16,
                            n,
                        );
                    }
                }
                r.pop_clip();
            }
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
    results: Loader<Vec<Media>>,
    focus: usize,
    scroll: Scroll,
    started: bool,
}

impl SearchResults {
    pub fn new(query: String) -> Self {
        Self {
            query,
            results: Loader::default(),
            focus: 0,
            scroll: Scroll::default(),
            started: false,
        }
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
        if !self.started {
            self.started = true;
            let (c, q) = (ctx.config(KIND).clone(), self.query.clone());
            self.results
                .request(ctx.jobs, ctx.time, move |t| seerr::search(t, &c, &q));
        }
    }

    fn key(&mut self, key: Key, _ctx: &mut Ctx) -> Action {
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

/// A movie or series from Seerr with request actions.
pub struct MediaDetail {
    media: Media,
    details: Loader<Details>,
    started: bool,
}

impl MediaDetail {
    pub fn new(media: Media) -> Self {
        Self {
            media,
            details: Loader::default(),
            started: false,
        }
    }
}

impl Screen for MediaDetail {
    fn point(&mut self, hit: crate::ui::Hit, _ctx: &mut Ctx) -> bool {
        hit.zone == crate::ui::zone::BUTTONS
    }

    fn update(&mut self, ctx: &mut Ctx) {
        self.details.poll(ctx.jobs);
        if !self.started || self.details.due(ctx.jobs, ctx.time, 600.) {
            self.started = true;
            let (c, kind, id) = (
                ctx.config(KIND).clone(),
                self.media.kind,
                self.media.tmdb_id,
            );
            self.details
                .request(ctx.jobs, ctx.time, move |t| seerr::details(t, &c, kind, id));
        }
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        match key {
            Key::Back => Action::Pop,
            Key::Ok => {
                let media = self.details.data.as_ref().map_or(&self.media, |d| &d.media);
                if media.status == 5 {
                    return Action::Toast("Already available".into());
                }
                let config = ctx.config(KIND).clone();
                let (kind, id, title) = (media.kind, media.tmdb_id, media.title.clone());
                if kind == MediaType::Movie {
                    return Action::Push(Box::new(Menu::confirm(
                        format!("Request {title}?"),
                        "Request",
                        move |ctx| {
                            ctx.jobs.action("Requested", move |t| {
                                seerr::request(t, &config, kind, id, &[])
                            });
                            Action::None
                        },
                    )));
                }
                let seasons = self
                    .details
                    .data
                    .as_ref()
                    .map(|d| d.seasons.clone())
                    .unwrap_or_default();
                Action::Push(Box::new(SeasonPicker::new(title, id, seasons)))
            }
            _ => Action::None,
        }
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        let media = self
            .details
            .data
            .as_ref()
            .map_or(self.media.clone(), |d| d.media.clone());
        let poster = public_poster(ctx, media.poster.as_deref());
        let mut meta = vec![if media.kind == MediaType::Movie {
            "Movie".to_owned()
        } else {
            "Series".to_owned()
        }];
        if !media.year.is_empty() {
            meta.push(media.year.clone());
        }
        let rated = self
            .details
            .data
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
        if let Some(d) = &self.details.data {
            if d.runtime > 0 {
                meta.push(format::runtime(d.runtime));
            }
            if !d.seasons.is_empty() {
                meta.push(format!("{} seasons", d.seasons.len()));
            }
        }
        if media.rating > 0. {
            meta.push(format!("Rating {:.1}", media.rating));
        }
        let mut chips = Vec::new();
        let label = availability_label(media.status);
        if !label.is_empty() {
            chips.push((label.to_owned(), status_color(media.status)));
        }
        if let Some(d) = &self.details.data
            && !d.genres.is_empty()
        {
            chips.push((
                d.genres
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
            &media.title,
            &meta.join("  ·  "),
            &chips,
            &media.overview,
        );
        let button = if media.status == 5 {
            ("checkmark-circle-outline", "Available".to_owned())
        } else if media.kind == MediaType::Movie {
            ("add-circle-outline", "Request".to_owned())
        } else {
            ("add-circle-outline", "Request seasons…".to_owned())
        };
        action_row(r, ctx, y.min(900.), &[button], 0);
    }
}

/// Choose seasons to request.
pub struct SeasonPicker {
    title: String,
    tmdb_id: i64,
    seasons: Vec<seerr::SeasonInfo>,
    chosen: Vec<bool>,
    focus: usize,
    scroll: Scroll,
}

impl SeasonPicker {
    pub fn new(title: String, tmdb_id: i64, seasons: Vec<seerr::SeasonInfo>) -> Self {
        let chosen = seasons.iter().map(|s| s.status == 0).collect();
        Self {
            title,
            tmdb_id,
            seasons,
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
                let (config, id) = (ctx.config(KIND).clone(), self.tmdb_id);
                ctx.jobs
                    .action(format!("Requested {} season(s)", picked.len()), move |t| {
                        seerr::request(t, &config, MediaType::Tv, id, &picked)
                    });
                return Action::Pop;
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
