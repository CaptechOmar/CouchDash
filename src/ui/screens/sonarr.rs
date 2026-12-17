//! Sonarr: series grid, series → seasons → episodes, per-episode search, queue, calendar,
//! history, missing episodes, adding series and server tasks.
use super::common::{
    ArrHistory, ArrQueue, JUMP_W, LetterJump, Releases, TabEvent, Tabs, Tile, arr_poster,
    jump_slot, list, list_move, not_set_up, not_set_up_key, poster_grid, public_poster, synopsis,
    visible_range,
};
use super::radarr::{action_row, add_chain, detail_layout};
use crate::core::config::{ServiceConfig, ServiceKind};
use crate::domain::arr::{self, Arr, Choice};
use crate::domain::sonarr::{self, Episode, Series};
use crate::graphics::renderer::{Color, Rect, Renderer, Weight};
use crate::ui::{
    Action, Ctx, Inbox, Key, Screen, format, inbox,
    jobs::Loader,
    keyboard::Keyboard,
    menu::{Item, Menu},
    theme::*,
    widgets::{self, Scroll, grid_move},
};
use serde_json::json;

const KIND: ServiceKind = ServiceKind::Sonarr;
const APP: Arr = Arr::Sonarr;
const VIEWS: usize = 7;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Missing,
    Continuing,
    Ended,
}

impl Filter {
    const ALL: [Self; 4] = [Self::All, Self::Missing, Self::Continuing, Self::Ended];

    fn label(self) -> &'static str {
        match self {
            Self::All => "All series",
            Self::Missing => "Missing episodes",
            Self::Continuing => "Continuing",
            Self::Ended => "Ended",
        }
    }

    fn keep(self, s: &Series) -> bool {
        match self {
            Self::All => true,
            Self::Missing => s.episode_files < s.episodes,
            Self::Continuing => s.status == "continuing",
            Self::Ended => s.status == "ended",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Title,
    Year,
    Size,
}

impl Sort {
    const ALL: [Self; 3] = [Self::Title, Self::Year, Self::Size];

    fn label(self) -> &'static str {
        match self {
            Self::Title => "Title",
            Self::Year => "Year",
            Self::Size => "Size on disk",
        }
    }
}

fn badge(s: &Series) -> Option<(String, Color)> {
    if s.episodes > s.episode_files {
        Some((format!("{} missing", s.episodes - s.episode_files), RED))
    } else if !s.monitored {
        Some(("Unmonitored".into(), FAINT))
    } else {
        None
    }
}

pub struct Sonarr {
    tabs: Tabs,
    view: usize,
    series: Loader<Vec<Series>>,
    shown: Vec<Series>,
    /// Quick-jump letter of each shown series (only used when sorted by title).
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
    calendar: Loader<Vec<Episode>>,
    missing: Loader<Vec<Episode>>,
    list_focus: [usize; 2],
    list_scroll: [Scroll; 2],
    settings: super::common::SettingsTab,
}

impl Default for Sonarr {
    fn default() -> Self {
        Self {
            tabs: Tabs::new(&[
                "Library", "Queue", "Calendar", "History", "Missing", "System", "Settings",
            ])
            // System is read-only: nothing to focus.
            .with_inert(&[5]),
            view: 0,
            series: Loader::default(),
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

impl Sonarr {
    fn refresh_shown(&mut self) {
        let mut shown: Vec<Series> = self
            .series
            .data
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .filter(|s| self.filter.keep(s))
            .cloned()
            .collect();
        match self.sort {
            Sort::Title => shown.sort_by(|a, b| a.sort_title.cmp(&b.sort_title)),
            Sort::Year => shown.sort_by(|a, b| b.year.cmp(&a.year)),
            Sort::Size => shown.sort_by(|a, b| b.size_on_disk.total_cmp(&a.size_on_disk)),
        }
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
        let (fi, si) = (self.choice.clone(), self.choice.clone());
        let (filter, sort) = (self.filter, self.sort);
        Menu::new(
            "Sonarr options",
            vec![
                Item::new("Add a series", "add-circle-outline", |_| {
                    Action::Push(Box::new(Keyboard::new(
                        "Add a series: search by title",
                        "",
                        |term, _| {
                            if term.trim().is_empty() {
                                Action::None
                            } else {
                                Action::Push(Box::new(AddSeries::new(term)))
                            }
                        },
                    )))
                }),
                Item::new(
                    format!("Filter: {}", filter.label()),
                    "list-outline",
                    move |_| {
                        let items = Filter::ALL
                            .iter()
                            .map(|f| {
                                let (inbox, f) = (fi.clone(), *f);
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
                                let (inbox, s) = (si.clone(), *s);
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
                Item::new("Update all series", "refresh-outline", move |ctx| {
                    ctx.jobs.action("Series update started", move |t| {
                        arr::command(t, &c1, APP, json!({ "name": "RefreshSeries" }))
                    });
                    Action::None
                }),
                Item::new(
                    "Search all missing episodes",
                    "search-outline",
                    move |ctx| {
                        ctx.jobs.action("Searching for missing episodes", move |t| {
                            arr::command(t, &c2, APP, json!({ "name": "MissingEpisodeSearch" }))
                        });
                        Action::None
                    },
                ),
            ],
        )
    }
}

pub fn episode_row(
    r: &mut Renderer,
    rect: Rect,
    e: &Episode,
    focused: bool,
    show_series: bool,
    now: time::OffsetDateTime,
) {
    widgets::row(r, rect, focused);
    let (state, color) = if e.has_file {
        ("Downloaded", ACCENT)
    } else if format::parse(&e.air_date_utc).is_some_and(|d| d > now) {
        ("Not aired", BLUE)
    } else if e.monitored {
        ("Missing", RED)
    } else {
        ("Unmonitored", FAINT)
    };
    r.rounded(
        Rect::new(rect.x + 24., rect.y + 22., 8., rect.h - 44.),
        4.,
        color,
    );
    let title = if show_series {
        format!("{} · {}", e.series, e.code())
    } else {
        format!("{}  {}", e.number, e.title)
    };
    widgets::fitted(
        r,
        rect.x + 52.,
        rect.y + 14.,
        &title,
        BODY,
        Weight::Semibold,
        TEXT,
        rect.w - 440.,
    );
    let sub = if show_series {
        e.title.clone()
    } else {
        e.quality.clone()
    };
    widgets::fitted(
        r,
        rect.x + 52.,
        rect.y + 50.,
        &sub,
        SMALL,
        Weight::Regular,
        MUTED,
        rect.w - 440.,
    );
    widgets::text_right(
        r,
        rect.right() - 28.,
        rect.y + 14.,
        state,
        SMALL,
        Weight::Semibold,
        color,
    );
    widgets::text_right(
        r,
        rect.right() - 28.,
        rect.y + 50.,
        &format::when(&e.air_date_utc, now),
        19.,
        Weight::Regular,
        MUTED,
    );
}

fn episode_menu(ctx: &Ctx, e: &Episode) -> Menu {
    let config = ctx.config(KIND).clone();
    let (c1, c2) = (config.clone(), config);
    let (id, monitored) = (e.id, e.monitored);
    let title = format!("{} · {}", e.code(), e.title);
    let release_title = title.clone();
    Menu::new(
        title,
        vec![
            Item::new("Search now", "search-outline", move |ctx| {
                ctx.jobs.action("Episode search started", move |t| {
                    sonarr::search_episodes(t, &c1, &[id])
                });
                Action::None
            }),
            Item::new("Interactive search", "list-outline", move |_| {
                Action::Push(Box::new(Releases::new(
                    APP,
                    release_title,
                    format!("episodeId={id}"),
                )))
            }),
            Item::new(
                if monitored {
                    "Stop monitoring"
                } else {
                    "Monitor"
                },
                if monitored {
                    "bookmark"
                } else {
                    "bookmark-outline"
                },
                move |ctx| {
                    let message = if monitored {
                        "Not monitored"
                    } else {
                        "Monitored"
                    };
                    ctx.jobs.action(message, move |t| {
                        sonarr::monitor_episodes(t, &c2, &[id], !monitored)
                    });
                    Action::None
                },
            ),
        ],
    )
    .subtitle(e.overview.clone())
}

impl Screen for Sonarr {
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
        if self.series.poll(ctx.jobs) {
            self.refresh_shown();
        }
        if self.series.due(ctx.jobs, ctx.time, 120.) {
            let c = ctx.config(KIND).clone();
            self.series
                .request(ctx.jobs, ctx.time, move |t| sonarr::series(t, &c));
        }
        match self.view {
            1 => self.queue.update(ctx, APP),
            2 => {
                self.calendar.poll(ctx.jobs);
                if self.calendar.due(ctx.jobs, ctx.time, 300.) {
                    let c = ctx.config(KIND).clone();
                    let now = format::now();
                    let (start, end) = (
                        format::rfc3339(now - time::Duration::days(1)),
                        format::rfc3339(now + time::Duration::days(30)),
                    );
                    self.calendar.request(ctx.jobs, ctx.time, move |t| {
                        let mut e = sonarr::calendar(t, &c, &start, &end)?;
                        e.sort_by(|a, b| a.air_date_utc.cmp(&b.air_date_utc));
                        Ok(e)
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
                        .request(ctx.jobs, ctx.time, move |t| sonarr::missing(t, &c));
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
                    self.tabs.focused = true;
                } else if key == Key::Left {
                    return Action::FocusRail;
                } else if key == Key::Ok
                    && let Some(s) = self.shown.get(self.focus)
                {
                    return Action::Push(Box::new(SeriesDetail::new(s.clone())));
                }
            }
            1 => {
                if let Some(action) = self.queue.key(key, ctx, APP) {
                    return action;
                }
                if key == Key::Up {
                    self.tabs.focused = true;
                }
            }
            6 => {
                if key == Key::Up && self.settings.focus == 0 {
                    self.tabs.focused = true;
                    return Action::None;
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
                    self.tabs.focused = true;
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
                    self.tabs.focused = true;
                } else if key == Key::Ok
                    && let Some(e) = items.get(self.list_focus[i])
                {
                    return Action::Push(Box::new(episode_menu(ctx, e)));
                }
            }
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        if !ctx.configured(KIND) {
            widgets::heading(r, CONTENT.x, TOP, "Sonarr");
            not_set_up(r, ctx, KIND, 220.);
            return;
        }
        let top = self.tabs.draw(r, "Sonarr");
        if let Some(all) = self.series.data.as_deref() {
            let episodes: i64 = all.iter().map(|s| s.episodes).sum();
            let files: i64 = all.iter().map(|s| s.episode_files).sum();
            let size: f64 = all.iter().map(|s| s.size_on_disk).sum();
            let summary = format!(
                "{} series · {files} of {episodes} episodes · {}",
                all.len(),
                format::bytes(size)
            );
            widgets::text_right(
                r,
                CONTENT.right(),
                TOP + 30.,
                &summary,
                BODY,
                Weight::Regular,
                MUTED,
            );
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
                    self.series.loading(),
                    self.series.error.as_deref(),
                    self.series.data.is_some(),
                ) {
                    return;
                }
                if self.shown.is_empty() {
                    widgets::empty(
                        r,
                        ctx.icons,
                        area.x,
                        area.y,
                        "tv-outline",
                        "No series match this filter",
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
                    .map(|(i, s)| Tile {
                        title: s.title.clone(),
                        subtitle: format::year_rated(
                            format!(
                                "{} · {} seasons",
                                s.network,
                                s.seasons.iter().filter(|x| x.number > 0).count()
                            ),
                            &s.certification,
                        ),
                        texture: if visible.contains(&i) {
                            arr_poster(ctx, APP, s.id)
                        } else {
                            None
                        },
                        badge: badge(s),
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
                        "Nothing airing in the next 30 days"
                    } else {
                        "No missing episodes"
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
                list(
                    r,
                    area,
                    items.len(),
                    focused.then_some(self.list_focus[i]),
                    &mut self.list_scroll[i],
                    112.,
                    |r, rect, n, f| {
                        episode_row(r, rect, &items[n], f, true, now);
                    },
                );
            }
        }
    }
}

/// One series: header, actions and its seasons.
pub struct SeriesDetail {
    id: i64,
    title: String,
    series: Loader<Series>,
    focus: usize,
    button: usize,
    scroll: Scroll,
}

impl SeriesDetail {
    pub fn new(series: Series) -> Self {
        let mut loader = Loader::default();
        let (id, title) = (series.id, series.title.clone());
        loader.data = Some(series);
        Self {
            id,
            title,
            series: loader,
            focus: 0,
            button: 0,
            scroll: Scroll::default(),
        }
    }

    pub fn by_id(id: i64, title: String) -> Self {
        Self {
            id,
            title,
            series: Loader::default(),
            focus: 0,
            button: 0,
            scroll: Scroll::default(),
        }
    }
}

const SERIES_BUTTONS: [&str; 4] = ["Search all", "Monitor", "History", "Delete"];

impl Screen for SeriesDetail {
    fn point(&mut self, hit: crate::ui::Hit, _ctx: &mut Ctx) -> bool {
        match hit.zone {
            crate::ui::zone::BUTTONS => {
                self.focus = 0;
                self.button = hit.index.min(SERIES_BUTTONS.len() - 1);
                true
            }
            crate::ui::zone::CONTENT => {
                self.focus = hit.index + 1;
                true
            }
            _ => false,
        }
    }

    fn update(&mut self, ctx: &mut Ctx) {
        self.series.poll(ctx.jobs);
        if self.series.due(ctx.jobs, ctx.time, 300.) && self.id > 0 {
            let (c, id) = (ctx.config(KIND).clone(), self.id);
            self.series
                .request(ctx.jobs, ctx.time, move |t| sonarr::one(t, &c, id));
        }
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        let Some(s) = self.series.data.clone() else {
            return if key == Key::Back {
                Action::Pop
            } else {
                Action::None
            };
        };
        let config: ServiceConfig = ctx.config(KIND).clone();
        let seasons = s.seasons.len();
        match key {
            Key::Back => return Action::Pop,
            Key::Up => self.focus = self.focus.saturating_sub(1),
            Key::Down => self.focus = (self.focus + 1).min(seasons),
            Key::Left if self.focus == 0 => self.button = self.button.saturating_sub(1),
            Key::Right if self.focus == 0 => {
                self.button = (self.button + 1).min(SERIES_BUTTONS.len() - 1)
            }
            Key::Ok if self.focus == 0 => {
                let id = s.id;
                match self.button {
                    0 => ctx.jobs.action("Series search started", move |t| {
                        sonarr::search_series(t, &config, id)
                    }),
                    1 => {
                        let monitored = !s.monitored;
                        if let Some(data) = self.series.data.as_mut() {
                            data.monitored = monitored;
                        }
                        ctx.jobs.action(
                            if monitored {
                                "Monitored"
                            } else {
                                "Not monitored"
                            },
                            move |t| arr::set_monitored(t, &config, APP, "series", id, monitored),
                        );
                    }
                    2 => {
                        return Action::Push(Box::new(super::common::TitleHistory::new(
                            APP,
                            id,
                            s.title.clone(),
                        )));
                    }
                    _ => {
                        let c2 = config.clone();
                        return Action::Push(Box::new(Menu::new(
                            format!("Delete {}?", s.title),
                            vec![
                                Item::new("Cancel", "close-outline", |_| Action::None),
                                Item::new(
                                    "Remove from Sonarr, keep files",
                                    "trash-outline",
                                    move |ctx| {
                                        ctx.jobs.action("Series removed", move |t| {
                                            sonarr::delete(t, &config, id, false)
                                        });
                                        Action::Pop
                                    },
                                ),
                                Item::new("Remove and delete files", "trash-outline", move |ctx| {
                                    ctx.jobs.action("Series and files deleted", move |t| {
                                        sonarr::delete(t, &c2, id, true)
                                    });
                                    Action::Pop
                                }),
                            ],
                        )));
                    }
                }
            }
            Key::Ok | Key::Menu => {
                let Some(season) = s.seasons.get(self.focus - 1).cloned() else {
                    return Action::None;
                };
                let (sid, n, title) = (s.id, season.number, s.title.clone());
                let (c1, c2) = (config.clone(), config);
                let name = if n == 0 {
                    "Specials".to_owned()
                } else {
                    format!("Season {n}")
                };
                let release_title = format!("{title} · {name}");
                return Action::Push(Box::new(Menu::new(
                    format!("{title} · {name}"),
                    vec![
                        Item::new("Show episodes", "list-outline", move |_| {
                            Action::Push(Box::new(SeasonScreen::new(sid, title, n)))
                        }),
                        Item::new("Search this season", "search-outline", move |ctx| {
                            ctx.jobs.action("Season search started", move |t| {
                                sonarr::search_season(t, &c1, sid, n)
                            });
                            Action::None
                        }),
                        Item::new("Interactive search", "list-outline", move |_| {
                            Action::Push(Box::new(Releases::new(
                                APP,
                                release_title,
                                format!("seriesId={sid}&seasonNumber={n}"),
                            )))
                        }),
                        Item::new(
                            if season.monitored {
                                "Stop monitoring"
                            } else {
                                "Monitor season"
                            },
                            if season.monitored {
                                "bookmark"
                            } else {
                                "bookmark-outline"
                            },
                            move |ctx| {
                                let monitored = !season.monitored;
                                ctx.jobs.action(
                                    if monitored {
                                        "Season monitored"
                                    } else {
                                        "Season not monitored"
                                    },
                                    move |t| sonarr::monitor_season(t, &c2, sid, n, monitored),
                                );
                                Action::None
                            },
                        ),
                    ],
                )));
            }
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        let Some(s) = self.series.data.clone() else {
            widgets::heading(r, CONTENT.x, TOP, &self.title);
            widgets::status(
                r,
                ctx.icons,
                CONTENT.x,
                220.,
                true,
                self.series.error.as_deref(),
                false,
            );
            return;
        };
        let poster = arr_poster(ctx, APP, s.id);
        let mut meta = vec![s.year.to_string()];
        if !s.certification.is_empty() {
            meta.push(s.certification.clone());
        }
        if !s.network.is_empty() {
            meta.push(s.network.clone());
        }
        if s.rating > 0. {
            meta.push(format!("Rating {:.1}", s.rating));
        }
        meta.push(if s.status == "ended" {
            "Ended".into()
        } else {
            "Continuing".into()
        });
        let mut chips = vec![(
            format!("{} of {} episodes", s.episode_files, s.episodes),
            if s.complete() { ACCENT } else { ORANGE },
        )];
        if s.size_on_disk > 0. {
            chips.push((format::bytes(s.size_on_disk), MUTED));
        }
        if !s.genres.is_empty() {
            chips.push((
                s.genres
                    .iter()
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" · "),
                MUTED,
            ));
        }
        // The page scrolls as a whole so long season lists stay reachable.
        let row_h = 96.;
        let header_h = 700.;
        let target = if self.focus == 0 {
            0.
        } else {
            header_h + (self.focus - 1) as f32 * row_h
        };
        self.scroll.follow(target, target + row_h, 1080. - 160.);
        self.scroll.step();
        let offset = self.scroll.offset;
        r.push_clip(Rect::new(CONTENT.x - 20., 0., CONTENT.w + 40., 1080.));
        if offset < header_h {
            let y = detail_layout(
                r,
                ctx,
                poster,
                &s.title,
                &meta.join("  ·  "),
                &chips,
                &s.overview,
            );
            let _ = y;
            let buttons: Vec<(&str, String)> = SERIES_BUTTONS
                .iter()
                .map(|label| match *label {
                    "Monitor" => {
                        if s.monitored {
                            ("bookmark", "Monitored".to_owned())
                        } else {
                            ("bookmark-outline", "Not monitored".to_owned())
                        }
                    }
                    "Delete" => ("trash-outline", "Delete".to_owned()),
                    "History" => ("time-outline", "History".to_owned()),
                    _ => ("search-outline", "Search all".to_owned()),
                })
                .collect();
            action_row(
                r,
                ctx,
                590. - offset,
                &buttons,
                if self.focus == 0 {
                    self.button
                } else {
                    usize::MAX
                },
            );
        }
        for (i, season) in s.seasons.iter().enumerate() {
            let y = header_h + i as f32 * row_h - offset;
            if y < -row_h || y > 1080. {
                continue;
            }
            let rect = Rect::new(CONTENT.x, y, CONTENT.w.min(1400.), row_h - 14.);
            crate::ui::hit(rect, crate::ui::zone::CONTENT, i);
            let focused = self.focus == i + 1;
            widgets::row(r, rect, focused);
            let name = if season.number == 0 {
                "Specials".to_owned()
            } else {
                format!("Season {}", season.number)
            };
            widgets::text(
                r,
                rect.x + 28.,
                rect.y + 12.,
                &name,
                BODY,
                Weight::Semibold,
                TEXT,
            );
            let done = season.episodes > 0 && season.files >= season.episodes;
            let color = if done {
                ACCENT
            } else if season.monitored {
                ORANGE
            } else {
                FAINT
            };
            widgets::text(
                r,
                rect.x + 28.,
                rect.y + 46.,
                &format!(
                    "{} of {} episodes · {}",
                    season.files,
                    season.episodes,
                    format::bytes(season.size)
                ),
                SMALL,
                Weight::Regular,
                MUTED,
            );
            let fraction = if season.episodes > 0 {
                season.files as f64 / season.episodes as f64
            } else {
                0.
            };
            widgets::progress(
                r,
                Rect::new(rect.x + 560., rect.y + 38., rect.w - 900., 8.),
                fraction,
                color,
            );
            ctx.icons.draw(
                r,
                if season.monitored {
                    "bookmark"
                } else {
                    "bookmark-outline"
                },
                Rect::new(rect.right() - 70., rect.y + 24., 34., 34.),
                if season.monitored { TEXT } else { FAINT },
            );
        }
        r.pop_clip();
    }
}

/// Episodes of one season.
pub struct SeasonScreen {
    series_id: i64,
    title: String,
    season: i64,
    episodes: Loader<Vec<Episode>>,
    focus: usize,
    scroll: Scroll,
}

impl SeasonScreen {
    pub fn new(series_id: i64, title: String, season: i64) -> Self {
        Self {
            series_id,
            title,
            season,
            episodes: Loader::default(),
            focus: 0,
            scroll: Scroll::default(),
        }
    }

    fn items(&self) -> Vec<Episode> {
        self.episodes
            .data
            .iter()
            .flatten()
            .filter(|e| e.season == self.season)
            .cloned()
            .collect()
    }
}

impl Screen for SeasonScreen {
    fn point(&mut self, hit: crate::ui::Hit, _ctx: &mut Ctx) -> bool {
        if hit.zone == crate::ui::zone::CONTENT {
            self.focus = hit.index;
            return true;
        }
        false
    }

    fn update(&mut self, ctx: &mut Ctx) {
        self.episodes.poll(ctx.jobs);
        if self.episodes.due(ctx.jobs, ctx.time, 120.) {
            let (c, id) = (ctx.config(KIND).clone(), self.series_id);
            self.episodes
                .request(ctx.jobs, ctx.time, move |t| sonarr::episodes(t, &c, id));
        }
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        let items = self.items();
        if key == Key::Back {
            return Action::Pop;
        }
        if let Some(next) = list_move(self.focus, items.len(), key) {
            self.focus = next;
        } else if (key == Key::Ok || key == Key::Menu)
            && let Some(e) = items.get(self.focus)
        {
            return Action::Push(Box::new(episode_menu(ctx, e)));
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        let name = if self.season == 0 {
            "Specials".to_owned()
        } else {
            format!("Season {}", self.season)
        };
        widgets::heading(r, CONTENT.x, TOP, &name);
        widgets::text(
            r,
            CONTENT.x,
            TOP + 86.,
            &self.title,
            BODY,
            Weight::Regular,
            MUTED,
        );
        let area = Rect::new(CONTENT.x, 220., CONTENT.w, 1080. - 250.);
        if widgets::status(
            r,
            ctx.icons,
            area.x,
            area.y,
            self.episodes.loading(),
            self.episodes.error.as_deref(),
            self.episodes.data.is_some(),
        ) {
            return;
        }
        let items = self.items();
        if items.is_empty() {
            widgets::empty(r, ctx.icons, area.x, area.y, "tv-outline", "No episodes");
            return;
        }
        self.focus = self.focus.min(items.len() - 1);
        let now = format::now();
        list(
            r,
            area,
            items.len(),
            Some(self.focus),
            &mut self.scroll,
            112.,
            |r, rect, n, f| {
                episode_row(r, rect, &items[n], f, false, now);
            },
        );
    }
}

/// Series lookup results, then profile and root folder.
pub struct AddSeries {
    term: String,
    results: Loader<Vec<Series>>,
    options: Loader<(Vec<Choice>, Vec<String>)>,
    focus: usize,
    scroll: Scroll,
    started: bool,
}

impl AddSeries {
    /// When opened for one known title ("tvdb:123"), the result with that id.
    fn exact(&self) -> Option<usize> {
        // A TMDB id was turned into the one matching series by the loader.
        if self.term.starts_with("tmdb:") {
            return (self.results.data.as_ref()?.len() == 1).then_some(0);
        }
        let id: i64 = self.term.strip_prefix("tvdb:")?.parse().ok()?;
        self.results
            .data
            .as_deref()?
            .iter()
            .position(|x| x.tvdb_id == id)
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

impl Screen for AddSeries {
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
            let (c, term) = (ctx.config(KIND).clone(), self.term.clone());
            let key = ctx.settings.tmdb();
            let seerr_config = ctx
                .configured(ServiceKind::Seerr)
                .then(|| ctx.config(ServiceKind::Seerr).clone());
            self.results.request(ctx.jobs, ctx.time, move |t| {
                // Online lists only know a series' TMDB id: find its TVDB id first.
                let Some(tmdb) = term.strip_prefix("tmdb:").and_then(|x| x.parse().ok()) else {
                    return sonarr::lookup(t, &c, &term);
                };
                let tvdb = Some(crate::domain::discover::tmdb_tvdb_id(t, &key, tmdb))
                    .filter(|id| *id > 0)
                    .or_else(|| {
                        let s = seerr_config.as_ref()?;
                        crate::domain::seerr::details(
                            t,
                            s,
                            crate::domain::seerr::MediaType::Tv,
                            tmdb,
                        )
                        .ok()
                        .map(|d| d.tvdb_id)
                        .filter(|id| *id > 0)
                    })
                    .ok_or("This series has no TVDB id yet, so Sonarr cannot add it")?;
                Ok(sonarr::lookup(t, &c, &format!("tvdb:{tvdb}"))?
                    .into_iter()
                    .filter(|s| s.tvdb_id == tvdb)
                    .collect())
            });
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
            && let Some(series) = items.get(self.focus).cloned()
        {
            if series.id > 0 {
                return Action::Push(Box::new(SeriesDetail::new(series)));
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
            return add_chain(
                series.title.clone(),
                profiles,
                roots,
                move |ctx, profile, root, search| {
                    let (c, s) = (config.clone(), series.clone());
                    let message = format!("{} added", s.title);
                    ctx.jobs.action(message, move |t| {
                        sonarr::add(t, &c, &s, &profile, &root, search).map(|_| ())
                    });
                },
            );
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        // Opened for one known title (from a dashboard row): a detail page, not a grid.
        if let Some(index) = self.exact() {
            let s = self.results.data.as_deref().unwrap_or(&[])[index].clone();
            let poster = if s.id > 0 {
                arr_poster(ctx, APP, s.id)
            } else {
                public_poster(ctx, s.remote_poster.as_deref())
            };
            let mut meta = vec!["Series".to_owned()];
            if s.year > 0 {
                meta.push(s.year.to_string());
            }
            if !s.certification.is_empty() {
                meta.push(s.certification.clone());
            }
            if !s.network.is_empty() {
                meta.push(s.network.clone());
            }
            let seasons = s.seasons.iter().filter(|x| x.number > 0).count();
            if seasons > 0 {
                meta.push(format!("{seasons} seasons"));
            }
            if s.runtime > 0 {
                meta.push(format!("{} min episodes", s.runtime));
            }
            let mut chips = Vec::new();
            if s.id > 0 {
                chips.push(("In library".to_owned(), ACCENT));
            }
            if !s.genres.is_empty() {
                chips.push((
                    s.genres
                        .iter()
                        .take(3)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" · "),
                    MUTED,
                ));
            }
            let y = super::radarr::detail_layout(
                r,
                ctx,
                poster,
                &s.title,
                &meta.join("  ·  "),
                &chips,
                &s.overview,
            );
            let button = if s.id > 0 {
                ("tv-outline", "Open in library".to_owned())
            } else {
                ("add-circle-outline", "Add to Sonarr…".to_owned())
            };
            super::radarr::action_row(r, ctx, y.min(900.), &[button], 0);
            return;
        }
        widgets::heading(r, CONTENT.x, TOP, "Add a series");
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
            .map(|s| Tile {
                title: s.title.clone(),
                subtitle: format::year_rated(s.year, &s.certification),
                texture: if s.id > 0 {
                    arr_poster(ctx, APP, s.id)
                } else {
                    public_poster(ctx, s.remote_poster.as_deref())
                },
                badge: (s.id > 0).then(|| ("In library".to_owned(), ACCENT)),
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
