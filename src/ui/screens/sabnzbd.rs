//! SABnzbd: queue with per-item actions, history, statistics and queue-wide options.
use super::common::{LIST_ROW, TabEvent, Tabs, list, list_move, not_set_up, not_set_up_key};
use crate::core::config::{ServiceConfig, ServiceKind};
use crate::domain::sabnzbd::{
    self, Action as Sab, HistoryItem, Priority, Queue, QueueItem, ServerStats,
};
use crate::graphics::renderer::{Rect, Renderer, Weight};
use crate::ui::{
    Action, Ctx, Key, Screen, format,
    jobs::Loader,
    keyboard::Keyboard,
    menu::{Item, Menu},
    theme::*,
    widgets::{self, Scroll},
};

const KIND: ServiceKind = ServiceKind::Sabnzbd;
const VIEWS: [&str; 4] = ["Queue", "History", "Statistics", "Settings"];

pub struct Sabnzbd {
    tabs: Tabs,
    view: usize,
    queue: Loader<Queue>,
    history: Loader<Vec<HistoryItem>>,
    stats: Loader<ServerStats>,
    servers: Loader<Vec<sabnzbd::NewsServer>>,
    focus: [usize; 3],
    scroll: [Scroll; 3],
    settings: super::common::SettingsTab,
}

impl Default for Sabnzbd {
    fn default() -> Self {
        Self {
            tabs: Tabs::new(&VIEWS),
            view: 0,
            queue: Loader::default(),
            history: Loader::default(),
            stats: Loader::default(),
            servers: Loader::default(),
            focus: [0; 3],
            scroll: [Scroll::default(); 3],
            settings: Default::default(),
        }
    }
}

fn run(ctx: &mut Ctx, action: Sab) -> Action {
    let config = ctx.config(KIND).clone();
    let message = action.done_message();
    ctx.jobs
        .action(message, move |t| sabnzbd::run(t, &config, &action));
    Action::None
}

pub fn options_menu(ctx: &Ctx, paused: bool, limit: f64) -> Menu {
    let mut items = vec![if paused {
        Item::new("Resume downloads", "play", |ctx| run(ctx, Sab::ResumeAll))
    } else {
        Item::new("Pause downloads", "pause", |ctx| run(ctx, Sab::PauseAll))
    }];
    for minutes in [30, 60, 180] {
        let label = if minutes < 60 {
            format!("Pause for {minutes} minutes")
        } else {
            format!("Pause for {} hours", minutes / 60).replace("1 hours", "1 hour")
        };
        items.push(Item::new(label, "time-outline", move |ctx| {
            run(ctx, Sab::PauseFor(minutes))
        }));
    }
    for percent in [100u32, 75, 50, 25] {
        let label = if percent == 100 {
            "No speed limit".to_owned()
        } else {
            format!("Limit speed to {percent}%")
        };
        items.push(
            Item::new(label, "speedometer-outline", move |ctx| {
                run(ctx, Sab::SpeedLimit(percent))
            })
            .checked((limit - percent as f64).abs() < 0.5),
        );
    }
    items.push(Item::new("Add NZB by URL", "add-circle-outline", |_| {
        Action::Push(Box::new(Keyboard::new(
            "NZB address (http or https)",
            "https://",
            |url, ctx| {
                if !(url.starts_with("http://") || url.starts_with("https://")) || url.len() < 12 {
                    return Action::Toast("That is not a web address".into());
                }
                run(ctx, Sab::AddUrl(url))
            },
        )))
    }));
    let _ = ctx;
    Menu::new("SABnzbd options", items)
}

fn item_menu(item: &QueueItem, index: usize, total: usize) -> Menu {
    let id = item.id.clone();
    let paused = item.status == "Paused";
    let (a, b, c, d, e) = (id.clone(), id.clone(), id.clone(), id.clone(), id.clone());
    let mut items = vec![if paused {
        Item::new("Resume", "play", move |ctx| run(ctx, Sab::Resume(a)))
    } else {
        Item::new("Pause", "pause", move |ctx| run(ctx, Sab::Pause(a)))
    }];
    if index > 0 {
        let up = id.clone();
        items.push(Item::new("Move up", "arrow-up-outline", move |ctx| {
            run(ctx, Sab::MoveTo(up, index - 1))
        }));
    }
    if index + 1 < total {
        let down = id.clone();
        items.push(Item::new("Move down", "arrow-down-outline", move |ctx| {
            run(ctx, Sab::MoveTo(down, index + 1))
        }));
    }
    items.push(Item::new("Move to top", "arrow-up-outline", move |ctx| {
        run(ctx, Sab::MoveTop(b))
    }));
    items.push(Item::new(
        "Move to bottom",
        "arrow-down-outline",
        move |ctx| run(ctx, Sab::MoveBottom(c)),
    ));
    let current = item.priority.clone();
    items.push(Item::new(
        format!("Priority: {current}"),
        "flash-outline",
        move |_| {
            let choices = Priority::ALL
                .iter()
                .map(|p| {
                    let id = d.clone();
                    let p = *p;
                    Item::new(p.label(), "", move |ctx| run(ctx, Sab::SetPriority(id, p)))
                        .checked(p.label() == current)
                })
                .collect();
            Action::Push(Box::new(Menu::new("Priority", choices)))
        },
    ));
    let name = item.name.clone();
    items.push(Item::new("Delete", "trash-outline", move |_| {
        Action::Push(Box::new(Menu::confirm(
            format!("Delete {name}?"),
            "Delete with its files",
            move |ctx| run(ctx, Sab::Delete(e)),
        )))
    }));
    Menu::new(item.name.clone(), items).subtitle(format!(
        "{} · {:.0}% · {}",
        item.status, item.percentage, item.time_left
    ))
}

fn history_menu(item: &HistoryItem) -> Menu {
    let mut items = Vec::new();
    if item.status == "Failed" {
        let id = item.id.clone();
        items.push(Item::new("Retry", "refresh-outline", move |ctx| {
            run(ctx, Sab::Retry(id))
        }));
    }
    let id = item.id.clone();
    items.push(Item::new(
        "Delete from history",
        "trash-outline",
        move |ctx| run(ctx, Sab::DeleteHistory(id)),
    ));
    let subtitle = if item.fail_message.is_empty() {
        item.status.clone()
    } else {
        item.fail_message.clone()
    };
    Menu::new(item.name.clone(), items).subtitle(subtitle)
}

pub fn queue_row(r: &mut Renderer, rect: Rect, item: &QueueItem, focused: bool) {
    widgets::row(r, rect, focused);
    widgets::fitted(
        r,
        rect.x + 28.,
        rect.y + 14.,
        &item.name,
        BODY,
        Weight::Semibold,
        TEXT,
        rect.w - 400.,
    );
    let sub = format!(
        "{} · {} · {}",
        item.category,
        item.priority,
        format::bytes(item.size_mb * 1024. * 1024.)
    );
    widgets::fitted(
        r,
        rect.x + 28.,
        rect.y + 50.,
        sub.trim_start_matches(" · "),
        SMALL,
        Weight::Regular,
        MUTED,
        rect.w - 400.,
    );
    let color = if item.status == "Paused" {
        ORANGE
    } else {
        ACCENT
    };
    widgets::progress(
        r,
        Rect::new(rect.x + 28., rect.bottom() - 18., rect.w - 56., 6.),
        item.percentage / 100.,
        color,
    );
    widgets::text_right(
        r,
        rect.right() - 28.,
        rect.y + 14.,
        &format!("{:.0}% · {}", item.percentage, item.status),
        SMALL,
        Weight::Semibold,
        color,
    );
    widgets::text_right(
        r,
        rect.right() - 28.,
        rect.y + 50.,
        &item.time_left,
        19.,
        Weight::Regular,
        MUTED,
    );
}

/// Speed, remaining and disk tiles across the top of the queue.
fn summary(r: &mut Renderer, ctx: &Ctx, q: &Queue, y: f32) {
    let tiles = [
        (
            "speedometer-outline",
            if q.paused {
                "Paused".to_owned()
            } else {
                format::speed(q.speed)
            },
            "Speed",
        ),
        (
            "download-outline",
            if q.size_left.is_empty() {
                "0 B".into()
            } else {
                q.size_left.clone()
            },
            "Left",
        ),
        ("time-outline", q.time_left.clone(), "Time left"),
        (
            "server-outline",
            format!("{:.0} GB", q.disk_free_gb),
            "Free space",
        ),
    ];
    let w = (CONTENT.w - 3. * 24.) / 4.;
    for (i, (icon, value, label)) in tiles.iter().enumerate() {
        let rect = Rect::new(CONTENT.x + i as f32 * (w + 24.), y, w, 110.);
        r.gradient(rect, RADIUS, CARD_TOP, CARD_BOTTOM);
        let color = if i == 0 && q.paused { ORANGE } else { TEXT };
        ctx.icons.draw(
            r,
            icon,
            Rect::new(rect.x + 26., rect.y + 35., 40., 40.),
            ACCENT,
        );
        widgets::fitted(
            r,
            rect.x + 86.,
            rect.y + 18.,
            value,
            H2,
            Weight::Semibold,
            color,
            w - 110.,
        );
        widgets::text(
            r,
            rect.x + 86.,
            rect.y + 66.,
            label,
            SMALL,
            Weight::Regular,
            MUTED,
        );
    }
    if q.speed_limit_percent < 99.5 {
        widgets::text_right(
            r,
            CONTENT.right(),
            TOP + 30.,
            &format!("Speed limited to {:.0}%", q.speed_limit_percent),
            SMALL,
            Weight::Semibold,
            ORANGE,
        );
    }
}

/// Two-week download bars, shared with the dashboard.
pub fn chart(r: &mut Renderer, stats: &ServerStats, area: Rect) {
    let days = sabnzbd::last_days(stats, format::now().date(), 14);
    let max = days.iter().map(|d| d.1).fold(1., f64::max);
    let label_w = 110.;
    let plot = Rect::new(area.x + label_w, area.y, area.w - label_w, area.h - 40.);
    for i in 0..=3 {
        let frac = i as f32 / 3.;
        let y = plot.bottom() - plot.h * frac;
        r.fill(Rect::new(plot.x, y, plot.w, 1.), TRACK.alpha(0.6));
        widgets::text(
            r,
            area.x,
            y - 14.,
            &format::bytes(max * frac as f64),
            18.,
            Weight::Regular,
            MUTED,
        );
    }
    let slot = plot.w / days.len() as f32;
    for (i, (date, bytes)) in days.iter().enumerate() {
        let h = (plot.h * (*bytes / max) as f32).max(if *bytes > 0. { 6. } else { 0. });
        let x = plot.x + i as f32 * slot + slot * 0.25;
        if h > 0. {
            r.gradient(
                Rect::new(x, plot.bottom() - h, slot * 0.5, h),
                slot * 0.25,
                ORANGE,
                ORANGE.mix(CARD_BOTTOM, 0.5),
            );
        }
        if i % 2 == 0 {
            widgets::text(
                r,
                x - 6.,
                plot.bottom() + 10.,
                format::weekday(*date),
                18.,
                Weight::Regular,
                MUTED,
            );
        }
    }
}

impl Sabnzbd {
    fn config(&self, ctx: &Ctx) -> ServiceConfig {
        ctx.config(KIND).clone()
    }
}

impl Screen for Sabnzbd {
    fn point(&mut self, hit: crate::ui::Hit, ctx: &mut Ctx) -> bool {
        if !ctx.configured(KIND) {
            return hit.zone == crate::ui::zone::BUTTONS;
        }
        if let Some(selected) = self.tabs.point(hit) {
            if selected < VIEWS.len() {
                self.view = selected;
            }
            return true;
        }
        if hit.zone == crate::ui::zone::CONTENT {
            self.tabs.focused = false;
            if self.view == 3 {
                self.settings.focus = hit.index;
                return true;
            }
            self.focus[self.view.min(2)] = hit.index;
            return true;
        }
        false
    }

    fn update(&mut self, ctx: &mut Ctx) {
        if !ctx.configured(KIND) {
            return;
        }
        self.queue.poll(ctx.jobs);
        self.history.poll(ctx.jobs);
        self.stats.poll(ctx.jobs);
        if self.queue.due(ctx.jobs, ctx.time, 2.5) {
            let c = self.config(ctx);
            self.queue
                .request(ctx.jobs, ctx.time, move |t| sabnzbd::queue(t, &c));
        }
        if self.view == 1 && self.history.due(ctx.jobs, ctx.time, 20.) {
            let c = self.config(ctx);
            self.history
                .request(ctx.jobs, ctx.time, move |t| sabnzbd::history(t, &c));
        }
        if self.view == 2 && self.stats.due(ctx.jobs, ctx.time, 60.) {
            let c = self.config(ctx);
            self.stats
                .request(ctx.jobs, ctx.time, move |t| sabnzbd::server_stats(t, &c));
        }
        self.servers.poll(ctx.jobs);
        if self.view == 2 && self.servers.due(ctx.jobs, ctx.time, 60.) {
            let c = self.config(ctx);
            self.servers
                .request(ctx.jobs, ctx.time, move |t| sabnzbd::servers(t, &c));
        }
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        if !ctx.configured(KIND) {
            return not_set_up_key(key);
        }
        let (paused, limit) = self
            .queue
            .data
            .as_ref()
            .map_or((false, 100.), |q| (q.paused, q.speed_limit_percent));
        if key == Key::Play {
            return run(
                ctx,
                if paused {
                    Sab::ResumeAll
                } else {
                    Sab::PauseAll
                },
            );
        }
        if key == Key::Menu {
            self.view = 3;
            self.tabs.selected = 3;
            self.tabs.focused = false;
            return Action::None;
        }
        match self.tabs.key(key) {
            TabEvent::Handled(action) => return action,
            TabEvent::Changed => {
                if self.tabs.selected < VIEWS.len() {
                    self.view = self.tabs.selected;
                }
                return Action::None;
            }
            TabEvent::Content => {}
        }
        if self.view == 3 {
            if key == Key::Up && self.settings.focus == 0 {
                self.tabs.focused = true;
            } else if key == Key::Left {
                return Action::FocusRail;
            } else if let Some(action) =
                self.settings
                    .key(key, options_menu(ctx, paused, limit), ctx)
            {
                return action;
            }
            return Action::None;
        }
        if self.view == 2 {
            let servers = self.servers.data.as_deref().unwrap_or(&[]);
            if let Some(next) = list_move(self.focus[2], servers.len(), key) {
                self.focus[2] = next;
            } else if key == Key::Up {
                self.tabs.focused = true;
            } else if key == Key::Ok
                && let Some(server) = servers.get(self.focus[2])
            {
                let (name, on) = (server.name.clone(), !server.enabled);
                let verb = if on { "Turn on" } else { "Turn off" };
                return Action::Push(Box::new(Menu::confirm(
                    format!("{verb} {}?", server.display),
                    verb,
                    move |ctx| run(ctx, Sab::ServerEnabled(name, on)),
                )));
            }
            return Action::None;
        }
        let len = match self.view {
            0 => self.queue.data.as_ref().map_or(0, |q| q.items.len()),
            _ => self.history.data.as_ref().map_or(0, Vec::len),
        };
        let focus = &mut self.focus[self.view];
        if let Some(next) = list_move(*focus, len, key) {
            *focus = next;
        } else if key == Key::Up {
            self.tabs.focused = true;
        } else if key == Key::Ok {
            let menu = match self.view {
                0 => self.queue.data.as_ref().and_then(|q| {
                    q.items
                        .get(*focus)
                        .map(|item| item_menu(item, *focus, q.items.len()))
                }),
                _ => self
                    .history
                    .data
                    .as_ref()
                    .and_then(|h| h.get(*focus))
                    .map(history_menu),
            };
            if let Some(menu) = menu {
                return Action::Push(Box::new(menu));
            }
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        if !ctx.configured(KIND) {
            widgets::heading(r, CONTENT.x, TOP, "SABnzbd");
            not_set_up(r, ctx, KIND, 220.);
            return;
        }
        let top = self.tabs.draw(r, "SABnzbd");
        let focused = !self.tabs.focused;
        match self.view {
            0 => {
                let Some(q) = self.queue.data.as_ref() else {
                    widgets::status(
                        r,
                        ctx.icons,
                        CONTENT.x,
                        top,
                        true,
                        self.queue.error.as_deref(),
                        false,
                    );
                    return;
                };
                summary(r, ctx, q, top);
                let area = Rect::new(CONTENT.x, top + 140., CONTENT.w, 1080. - top - 170.);
                if let Some(error) = &self.queue.error {
                    widgets::status(r, ctx.icons, area.x, area.y, false, Some(error), true);
                } else if q.items.is_empty() {
                    widgets::empty(
                        r,
                        ctx.icons,
                        area.x,
                        area.y,
                        "checkmark-circle-outline",
                        "The queue is empty",
                    );
                } else {
                    let focus = self.focus[0].min(q.items.len() - 1);
                    self.focus[0] = focus;
                    list(
                        r,
                        area,
                        q.items.len(),
                        focused.then_some(focus),
                        &mut self.scroll[0],
                        LIST_ROW,
                        |r, rect, i, f| {
                            queue_row(r, rect, &q.items[i], f);
                        },
                    );
                }
            }
            1 => {
                let area = Rect::new(CONTENT.x, top, CONTENT.w, 1080. - top - 30.);
                if widgets::status(
                    r,
                    ctx.icons,
                    area.x,
                    area.y,
                    self.history.loading(),
                    self.history.error.as_deref(),
                    self.history.data.is_some(),
                ) {
                    return;
                }
                let items = self.history.data.as_deref().unwrap_or(&[]);
                if items.is_empty() {
                    widgets::empty(
                        r,
                        ctx.icons,
                        area.x,
                        area.y,
                        "time-outline",
                        "No history yet",
                    );
                    return;
                }
                let focus = self.focus[1].min(items.len() - 1);
                self.focus[1] = focus;
                let now = format::now().unix_timestamp();
                list(
                    r,
                    area,
                    items.len(),
                    focused.then_some(focus),
                    &mut self.scroll[1],
                    LIST_ROW,
                    |r, rect, i, f| {
                        let h = &items[i];
                        widgets::row(r, rect, f);
                        let color = match h.status.as_str() {
                            "Completed" => ACCENT,
                            "Failed" => RED,
                            _ => ORANGE,
                        };
                        r.rounded(
                            Rect::new(rect.x + 24., rect.y + 22., 8., rect.h - 44.),
                            4.,
                            color,
                        );
                        widgets::fitted(
                            r,
                            rect.x + 52.,
                            rect.y + 14.,
                            &h.name,
                            BODY,
                            Weight::Semibold,
                            TEXT,
                            rect.w - 420.,
                        );
                        let sub = if h.fail_message.is_empty() {
                            h.category.clone()
                        } else {
                            h.fail_message.clone()
                        };
                        widgets::fitted(
                            r,
                            rect.x + 52.,
                            rect.y + 50.,
                            &sub,
                            SMALL,
                            Weight::Regular,
                            MUTED,
                            rect.w - 420.,
                        );
                        widgets::text_right(
                            r,
                            rect.right() - 28.,
                            rect.y + 14.,
                            &h.status,
                            SMALL,
                            Weight::Semibold,
                            color,
                        );
                        let when = if h.completed > 0 {
                            format::ago_seconds(now - h.completed)
                        } else {
                            String::new()
                        };
                        widgets::text_right(
                            r,
                            rect.right() - 28.,
                            rect.y + 50.,
                            &format!("{} · {when}", format::bytes(h.bytes)),
                            19.,
                            Weight::Regular,
                            MUTED,
                        );
                    },
                );
            }
            3 => {
                let (paused, limit) = self
                    .queue
                    .data
                    .as_ref()
                    .map_or((false, 100.), |q| (q.paused, q.speed_limit_percent));
                let area = Rect::new(CONTENT.x, top, CONTENT.w, 1080. - top - 30.);
                let menu = options_menu(ctx, paused, limit);
                self.settings.draw(r, ctx, area, &menu, focused);
            }
            _ => {
                if widgets::status(
                    r,
                    ctx.icons,
                    CONTENT.x,
                    top,
                    self.stats.loading(),
                    self.stats.error.as_deref(),
                    self.stats.data.is_some(),
                ) {
                    return;
                }
                let Some(stats) = self.stats.data.as_ref() else {
                    return;
                };
                let tiles = [
                    ("Today", stats.day),
                    ("This week", stats.week),
                    ("This month", stats.month),
                    ("All time", stats.total),
                ];
                let w = (CONTENT.w - 3. * 24.) / 4.;
                for (i, (label, value)) in tiles.iter().enumerate() {
                    let rect = Rect::new(CONTENT.x + i as f32 * (w + 24.), top, w, 110.);
                    r.gradient(rect, RADIUS, CARD_TOP, CARD_BOTTOM);
                    widgets::text(
                        r,
                        rect.x + 30.,
                        rect.y + 18.,
                        &format::bytes(*value),
                        H2,
                        Weight::Semibold,
                        TEXT,
                    );
                    widgets::text(
                        r,
                        rect.x + 30.,
                        rect.y + 66.,
                        label,
                        SMALL,
                        Weight::Regular,
                        MUTED,
                    );
                }
                let card = Rect::new(CONTENT.x, top + 140., CONTENT.w * 0.62, 520.);
                let body = widgets::card(
                    r,
                    ctx.icons,
                    card,
                    "download-outline",
                    "Download history",
                    &format!(
                        "{} in the last 2 weeks",
                        format::bytes(
                            sabnzbd::last_days(stats, format::now().date(), 14)
                                .iter()
                                .map(|d| d.1)
                                .sum()
                        )
                    ),
                );
                chart(
                    r,
                    stats,
                    Rect::new(
                        card.x + 30.,
                        body + 10.,
                        card.w - 60.,
                        card.bottom() - body - 40.,
                    ),
                );
                let servers = Rect::new(
                    card.right() + 24.,
                    top + 140.,
                    CONTENT.right() - card.right() - 24.,
                    520.,
                );
                let body = widgets::card(
                    r,
                    ctx.icons,
                    servers,
                    "server-outline",
                    "News servers",
                    "OK turns a server on or off",
                );
                let list_area = Rect::new(
                    servers.x + 20.,
                    body - 10.,
                    servers.w - 40.,
                    servers.bottom() - body - 10.,
                );
                let configured = self.servers.data.as_deref().unwrap_or(&[]);
                if configured.is_empty() {
                    widgets::status(
                        r,
                        ctx.icons,
                        list_area.x + 10.,
                        list_area.y,
                        self.servers.loading(),
                        self.servers.error.as_deref(),
                        false,
                    );
                } else {
                    let focus = self.focus[2].min(configured.len() - 1);
                    self.focus[2] = focus;
                    let totals = &stats.servers;
                    list(
                        r,
                        list_area,
                        configured.len(),
                        focused.then_some(focus),
                        &mut self.scroll[2],
                        76.,
                        |r, rect, i, f| {
                            let server = &configured[i];
                            widgets::row(r, rect, f);
                            let color = if server.enabled { ACCENT } else { FAINT };
                            r.rounded(Rect::new(rect.x + 18., rect.y + 25., 12., 12.), 6., color);
                            widgets::fitted(
                                r,
                                rect.x + 44.,
                                rect.y + 14.,
                                &server.display,
                                SMALL,
                                Weight::Semibold,
                                if server.enabled { TEXT } else { MUTED },
                                rect.w - 220.,
                            );
                            let total = totals
                                .iter()
                                .find(|(n, _)| *n == server.name || *n == server.host)
                                .map_or(0., |(_, t)| *t);
                            widgets::text_right(
                                r,
                                rect.right() - 18.,
                                rect.y + 14.,
                                &format::bytes(total),
                                SMALL,
                                Weight::Regular,
                                MUTED,
                            );
                        },
                    );
                }
            }
        }
    }
}
