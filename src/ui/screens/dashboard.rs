//! The dashboard: stacked cards with what matters across all four services.
use super::common::{arr_poster, public_poster};
use super::dash_cards::Services;
use super::online::{Online, Row, open_title};
use super::popular;
use super::radarr::MovieDetail;
use super::recent;
use super::sabnzbd::{chart, options_menu};
use super::seerr::request_menu;
use super::sonarr::SeriesDetail;
use crate::core::config::ServiceKind;
use crate::domain::arr::{self, Arr};
use crate::domain::discover::{AniList, Title, TmdbList};
use crate::domain::radarr;
use crate::domain::sabnzbd::{self, Queue, ServerStats};
use crate::domain::seerr::MediaType;
use crate::domain::seerr::{self, Request};
use crate::domain::sonarr::{self, Episode};
use crate::graphics::renderer::{Rect, Renderer, Weight};
use crate::ui::{
    Action, Ctx, Key, Screen,
    app::Section,
    format,
    jobs::Loader,
    theme::*,
    widgets::{self, Scroll},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Card {
    /// Search bar and shortcut buttons.
    Quick,
    /// Trending and popular titles in one strip.
    Popular,
    Airing,
    Recent,
    Coming,
    Missing,
    Requests,
    Online(Row),
    /// A monitoring service with a card of its own (AdGuard, MySpeed, dashdot, qBittorrent).
    Service(ServiceKind),
    Setup(ServiceKind),
}

impl Card {
    /// The default order; the user can move and hide cards (Setup cards always come last).
    const DEFAULT: [Card; 23] = [
        Card::Popular,
        Card::Quick,
        Card::Service(ServiceKind::Sabnzbd),
        Card::Service(ServiceKind::Pihole),
        Card::Service(ServiceKind::Adguard),
        Card::Service(ServiceKind::Myspeed),
        Card::Service(ServiceKind::Dashdot),
        Card::Service(ServiceKind::Qbittorrent),
        Card::Airing,
        Card::Recent,
        Card::Requests,
        Card::Coming,
        Card::Online(Row::Tmdb(TmdbList::TrendingMovies)),
        Card::Online(Row::Tmdb(TmdbList::TrendingSeries)),
        Card::Online(Row::Tmdb(TmdbList::PopularMovies)),
        Card::Online(Row::Tmdb(TmdbList::UpcomingMovies)),
        Card::Online(Row::Tmdb(TmdbList::PopularSeries)),
        Card::Online(Row::Anticipated(MediaType::Movie)),
        Card::Online(Row::Anticipated(MediaType::Tv)),
        Card::Online(Row::Tonight),
        Card::Online(Row::Anime(AniList::Trending)),
        Card::Online(Row::Anime(AniList::ThisSeason)),
        Card::Missing,
    ];

    fn key(self) -> &'static str {
        match self {
            Card::Quick => "quick",
            Card::Popular => "highlights",
            Card::Airing => "airing",
            Card::Recent => "recent",
            Card::Coming => "coming",
            Card::Missing => "missing",
            Card::Requests => "requests",
            Card::Online(row) => row.key(),
            Card::Service(kind) => match kind {
                ServiceKind::Sabnzbd => "sabnzbd",
                ServiceKind::Pihole => "pihole",
                ServiceKind::Adguard => "adguard",
                ServiceKind::Myspeed => "myspeed",
                ServiceKind::Dashdot => "dashdot",
                _ => "qbittorrent",
            },
            Card::Setup(_) => "setup",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Card::Quick => "Search and shortcuts",
            Card::Popular => "Popular",
            Card::Airing => "Airing next",
            Card::Recent => "Recently downloaded",
            Card::Coming => "Coming soon",
            Card::Missing => "Missing movies",
            Card::Requests => "Recent requests",
            Card::Online(row) => row.title(),
            Card::Service(kind) => match kind {
                ServiceKind::Sabnzbd => "SABnzbd",
                ServiceKind::Pihole => "Pi-hole",
                ServiceKind::Adguard => "AdGuard Home",
                ServiceKind::Myspeed => "MySpeed",
                ServiceKind::Dashdot => "dashdot",
                _ => "qBittorrent",
            },
            Card::Setup(_) => "Set up",
        }
    }

    fn is_row(self) -> bool {
        matches!(
            self,
            Card::Popular
                | Card::Airing
                | Card::Recent
                | Card::Requests
                | Card::Coming
                | Card::Missing
                | Card::Online(_)
        )
    }
}

/// Most cards the dashboard keeps a column and scroll position for.
const SLOTS: usize = 32;

/// How far ahead the "Airing next" card looks.
const AIRING_DAYS: i64 = 14;

/// The quick action buttons, in order.
const QUICK: [(&str, &str); 5] = [
    ("pause", "Pause or resume downloads"),
    ("search-outline", "Search missing movies"),
    ("search-outline", "Search missing episodes"),
    ("qr-code-outline", "Phone setup"),
    ("globe-outline", "My sites"),
];

#[derive(Clone, Debug)]
pub struct Recent {
    app: Arr,
    id: i64,
    title: String,
    detail: String,
    date: String,
}

#[derive(Default)]
pub struct Dashboard {
    focus: usize,
    columns: [usize; SLOTS],
    row_scroll: [Scroll; SLOTS],
    /// The Popular strip's own state: buttons, loaders, auto-scroll, background.
    pop: popular::State,
    scroll: Scroll,
    queue: Loader<Queue>,
    stats: Loader<ServerStats>,
    airing: Loader<Vec<Episode>>,
    recent_movies: Loader<Vec<Recent>>,
    recent_episodes: Loader<Vec<Recent>>,
    requests: Loader<Vec<Request>>,
    /// The Recent requests strip's card growth.
    recent: recent::State,
    pihole: Loader<(
        crate::domain::pihole::Version,
        crate::domain::pihole::Overview,
    )>,
    coming: Loader<Vec<radarr::Movie>>,
    online: Online,
    services: Services,
    /// The animated focus border: where it is now (in scrolled content) and its corner radius.
    ring: Option<(Rect, f32)>,
    /// How far each card has grown (0 to 1); the focused one eases up, the others ease back.
    grows: [f32; SLOTS],
    /// The same for the four dashdot widgets, which are focused one at a time.
    dd_grows: [f32; 4],
    grow_time: f64,
    ring_time: f64,
}

fn recent(app: Arr, records: Vec<arr::HistoryRecord>) -> Vec<Recent> {
    let mut seen = std::collections::HashSet::new();
    records
        .into_iter()
        .filter(|r| r.event == "downloadFolderImported" && seen.insert(r.media_id))
        .map(|r| Recent {
            app,
            id: r.media_id,
            title: r.media,
            detail: r.episode,
            date: r.date,
        })
        .collect()
}

impl Dashboard {
    /// Cards that can be shown with the current setup, in the user's order, hidden ones left out.
    fn available(ctx: &Ctx) -> Vec<Card> {
        let has = |k| ctx.configured(k);
        let arr = has(ServiceKind::Radarr) || has(ServiceKind::Sonarr);
        let mut cards: Vec<Card> = Card::DEFAULT
            .into_iter()
            .filter(|card| match card {
                Card::Quick => true,
                Card::Popular => Online::available(popular::SOURCES[0], ctx),
                Card::Airing => has(ServiceKind::Sonarr),
                Card::Recent => arr,
                Card::Coming | Card::Missing => has(ServiceKind::Radarr),
                Card::Requests => has(ServiceKind::Seerr),
                Card::Online(row) => Online::available(*row, ctx),
                Card::Service(kind) => has(*kind),
                Card::Setup(_) => false,
            })
            .collect();
        let order = &ctx.settings.dashboard_order;
        cards.sort_by_key(|card| {
            let default = Card::DEFAULT.iter().position(|c| c == card).unwrap_or(0);
            match order.iter().position(|k| k == card.key()) {
                Some(n) => n as i64,
                // The Popular strip belongs at the top until the user moves it.
                None if *card == Card::Popular => -1,
                None => (order.len() + default) as i64,
            }
        });
        cards
    }

    fn cards(&self, ctx: &Ctx) -> Vec<Card> {
        let has = |k| ctx.configured(k);
        let hidden = &ctx.settings.dashboard_hidden;
        let mut cards: Vec<Card> = Self::available(ctx)
            .into_iter()
            .filter(|card| !is_hidden(hidden, *card))
            .collect();
        // Services that are not set up get no card. Only when nothing is set up at all does one
        // card point the way to Settings.
        if !ServiceKind::ALL.into_iter().any(has) {
            cards.push(Card::Setup(ServiceKind::Sabnzbd));
        }
        cards
    }

    fn recent_items(&self) -> Vec<Recent> {
        let mut all: Vec<Recent> = self
            .recent_movies
            .data
            .iter()
            .chain(self.recent_episodes.data.iter())
            .flatten()
            .cloned()
            .collect();
        all.sort_by(|a, b| b.date.cmp(&a.date));
        all.truncate(20);
        all
    }

    /// The quick buttons to show (indexes into `QUICK`): actions for services that are not
    /// set up are left out.
    fn quick_buttons(ctx: &Ctx) -> Vec<usize> {
        let needs = [
            Some(ServiceKind::Sabnzbd),
            Some(ServiceKind::Radarr),
            Some(ServiceKind::Sonarr),
            None,
            None,
        ];
        (0..QUICK.len())
            // "My sites" (the last one) is in the side menu, and the row needs the room.
            .filter(|&n| n + 1 < QUICK.len())
            .filter(|&n| needs[n].is_none_or(|k| ctx.configured(k)))
            .collect()
    }

    fn row_len(&self, ctx: &Ctx, card: Card) -> usize {
        match card {
            Card::Airing => self.airing.data.as_ref().map_or(0, Vec::len),
            Card::Recent => self.recent_items().len(),
            Card::Requests => self.requests.data.as_ref().map_or(0, Vec::len),
            Card::Coming => self.coming.data.as_ref().map_or(0, Vec::len),
            Card::Missing => self.missing().len(),
            Card::Online(row) => self.online.titles(row).len(),
            Card::Popular => self.popular().len(),
            // The search bar, then the buttons.
            // The search bar, the buttons, then Customise.
            Card::Quick => Self::quick_buttons(ctx).len() + 2,
            Card::Service(ServiceKind::Dashdot) => 4,
            Card::Service(_) => 1,
            _ => 0,
        }
    }

    /// The Popular strip: trending and popular titles, each once.
    fn popular(&self) -> Vec<(&Title, &'static str)> {
        let lists: Vec<Vec<&Title>> = popular::SOURCES
            .iter()
            .map(|row| self.online.all_titles(*row))
            .collect();
        popular::merge(&lists)
    }

    fn missing(&self) -> Vec<&radarr::Movie> {
        let mut movies: Vec<&radarr::Movie> = self
            .online
            .library
            .data
            .iter()
            .flatten()
            .filter(|m| m.monitored && !m.has_file && m.status != "announced")
            .collect();
        movies.sort_by(|a, b| b.added.cmp(&a.added));
        movies.truncate(20);
        movies
    }

    /// Hold OK on a card: its own options (if any), then moving or hiding it.
    fn arrange_menu(&self, ctx: &Ctx, card: Card) -> crate::ui::menu::Menu {
        use crate::ui::menu::{Item, Menu};
        let mut items = Vec::new();
        if card == Card::Service(ServiceKind::Sabnzbd) {
            let (paused, limit) = self
                .queue
                .data
                .as_ref()
                .map_or((false, 100.), |q| (q.paused, q.speed_limit_percent));
            items.push(Item::new(
                "SABnzbd options",
                "speedometer-outline",
                move |ctx| Action::Push(Box::new(options_menu(ctx, paused, limit))),
            ));
        }
        if card == Card::Service(ServiceKind::Pihole) {
            items.push(Item::new(
                "Pi-hole blocking",
                "shield-checkmark-outline",
                |_| Action::Push(Box::new(pihole_menu())),
            ));
        }
        if matches!(card, Card::Setup(_)) {
            return Menu::new("Dashboard", items);
        }
        let order: Vec<&'static str> = Self::available(ctx).iter().map(|c| c.key()).collect();
        let key = card.key();
        let position = order.iter().position(|k| *k == key).unwrap_or(0);
        let save_order = |order: Vec<&'static str>| {
            move |ctx: &mut Ctx| {
                let mut settings = ctx.settings.clone();
                settings.dashboard_order = order.iter().map(|k| (*k).to_owned()).collect();
                Action::SaveSettings(Box::new(settings))
            }
        };
        if position > 0 {
            let mut up = order.clone();
            up.swap(position, position - 1);
            items.push(Item::new("Move up", "arrow-up-outline", save_order(up)));
        }
        if position + 1 < order.len() {
            let mut down = order.clone();
            down.swap(position, position + 1);
            items.push(Item::new(
                "Move down",
                "arrow-down-outline",
                save_order(down),
            ));
        }
        items.push(Item::new("Customise the dashboard", "settings-outline", {
            let cards: Vec<_> = Self::available(ctx)
                .iter()
                .map(|c| (c.key(), c.label()))
                .collect();
            let hidden = ctx.settings.dashboard_hidden.clone();
            move |_| Action::Push(Box::new(customise_menu(cards, hidden, 0)))
        }));
        items.push(Item::new("Hide this card", "eye-off-outline", move |ctx| {
            let mut settings = ctx.settings.clone();
            if !settings.dashboard_hidden.iter().any(|h| h == key) {
                settings.dashboard_hidden.push(key.to_owned());
            }
            Action::Many(vec![
                Action::SaveSettings(Box::new(settings)),
                Action::Toast(format!(
                    "{} hidden. Hold OK on any card to show it again.",
                    card.label()
                )),
            ])
        }));
        let hidden: Vec<Card> = Self::available(ctx)
            .into_iter()
            .filter(|c| ctx.settings.dashboard_hidden.iter().any(|h| h == c.key()))
            .collect();
        if !hidden.is_empty() {
            items.push(Item::new("Show hidden cards", "eye-outline", move |_| {
                let choices = hidden
                    .iter()
                    .map(|c| {
                        let key = c.key();
                        Item::new(c.label(), "eye-outline", move |ctx| {
                            let mut settings = ctx.settings.clone();
                            settings.dashboard_hidden.retain(|h| h != key);
                            Action::SaveSettings(Box::new(settings))
                        })
                    })
                    .collect();
                Action::Push(Box::new(Menu::new("Show again", choices)))
            }));
        }
        items.push(Item::new(
            "Reset the dashboard layout",
            "refresh-outline",
            |ctx| {
                let mut settings = ctx.settings.clone();
                settings.dashboard_order.clear();
                settings.dashboard_hidden.clear();
                Action::SaveSettings(Box::new(settings))
            },
        ));
        Menu::new(card.label(), items)
    }
}

/// A movie's next release (cinema, digital or physical) on or after the day of `from`
/// (RFC 3339). Compared by date, so a release today still counts.
fn next_release(m: &radarr::Movie, from: &str) -> Option<String> {
    let day = from.get(..10).unwrap_or(from);
    [&m.digital_release, &m.physical_release, &m.in_cinemas]
        .into_iter()
        .filter(|d| d.get(..10).is_some_and(|d| d >= day))
        .min()
        .cloned()
}

/// Whether the user hid this card. An older "downloads" entry hid SABnzbd and Pi-hole together.
/// How far a focused card grows on every side.
pub(super) const GROW: f32 = 14.;

fn is_hidden(hidden: &[String], card: Card) -> bool {
    let key = card.key();
    hidden
        .iter()
        .any(|h| h == key || (h == "downloads" && matches!(key, "sabnzbd" | "pihole")))
}

/// Cards that sit side by side, half and half, when both are shown next to each other.
fn partner(a: Card, b: Card) -> bool {
    use ServiceKind::*;
    matches!(
        (a, b),
        (Card::Service(Sabnzbd), Card::Service(Pihole))
            | (Card::Service(Pihole), Card::Service(Sabnzbd))
            | (Card::Service(Adguard), Card::Service(Myspeed))
            | (Card::Service(Myspeed), Card::Service(Adguard))
    )
}

/// The cards on each row of the dashboard, as indexes into `cards`.
fn rows(cards: &[Card]) -> Vec<Vec<usize>> {
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut i = 0;
    while i < cards.len() {
        if i + 1 < cards.len() && partner(cards[i], cards[i + 1]) {
            rows.push(vec![i, i + 1]);
            i += 2;
        } else {
            rows.push(vec![i]);
            i += 1;
        }
    }
    rows
}

/// The card beside `focus` in a half-and-half row, if there is one on that side.
fn pair_move(cards: &[Card], focus: usize, right: bool) -> Option<usize> {
    let other = if right {
        focus + 1
    } else {
        focus.checked_sub(1)?
    };
    (other < cards.len() && partner(cards[focus], cards[other])).then_some(other)
}

fn card_height(card: Card) -> f32 {
    match card {
        Card::Service(ServiceKind::Sabnzbd | ServiceKind::Pihole) => 380.,
        Card::Service(ServiceKind::Dashdot) => 350.,
        Card::Service(_) => 330.,
        Card::Quick => 236.,
        Card::Popular => 534.,
        Card::Requests => recent::HEIGHT,
        Card::Airing | Card::Recent | Card::Coming | Card::Missing | Card::Online(_) => 448.,
        Card::Setup(_) => 150.,
    }
}

/// Every card with a switch to show or hide it. Choosing one saves and reopens the list on the
/// same row, so several can be switched in a row.
fn customise_menu(
    cards: Vec<(&'static str, &'static str)>,
    hidden: Vec<String>,
    focus: usize,
) -> crate::ui::menu::Menu {
    use crate::ui::menu::{Item, Menu};
    let items = cards
        .iter()
        .enumerate()
        .map(|(n, (key, label))| {
            let shown = !hidden.iter().any(|h| h == key);
            let (cards, hidden, key) = (cards.clone(), hidden.clone(), *key);
            Item::new(
                if shown {
                    label.to_string()
                } else {
                    format!("{label} (hidden)")
                },
                if shown {
                    "eye-outline"
                } else {
                    "eye-off-outline"
                },
                move |ctx| {
                    let mut settings = ctx.settings.clone();
                    if shown {
                        settings.dashboard_hidden.push(key.to_owned());
                    } else {
                        settings.dashboard_hidden.retain(|h| h != key);
                    }
                    let next = settings.dashboard_hidden.clone();
                    let _ = hidden;
                    Action::Many(vec![
                        Action::SaveSettings(Box::new(settings)),
                        Action::Push(Box::new(customise_menu(cards, next, n))),
                    ])
                },
            )
            .checked(shown)
        })
        .collect();
    Menu::new("Customise the dashboard", items)
        .subtitle("Choose a card to show or hide it. Hold OK on a card to move it.")
        .focused(focus)
}

fn pihole_menu() -> crate::ui::menu::Menu {
    use crate::ui::menu::{Item, Menu};
    let items = [
        ("Pause 5 minutes", Some(300)),
        ("Pause 30 minutes", Some(1800)),
        ("Pause 1 hour", Some(3600)),
        ("Turn off", None),
    ]
    .into_iter()
    .map(|(label, seconds)| {
        Item::new(label, "pause", move |ctx| {
            super::pihole::set_blocking(ctx, false, seconds);
            Action::None
        })
    })
    .chain(std::iter::once(Item::new(
        "Turn blocking on",
        "play",
        |ctx| {
            super::pihole::set_blocking(ctx, true, None);
            Action::None
        },
    )))
    .collect();
    Menu::new("Pi-hole blocking", items)
}

impl Dashboard {
    /// SABnzbd half: how much was downloaded each day over the last two weeks.
    fn draw_sabnzbd(&self, r: &mut Renderer, ctx: &mut Ctx, rect: Rect) {
        let stats = self.stats.data.as_ref();
        let title = match stats {
            Some(stats) => {
                let total: f64 = sabnzbd::last_days(stats, format::now().date(), 14)
                    .iter()
                    .map(|d| d.1)
                    .sum();
                format!("{} in the last 2 weeks", format::bytes(total))
            }
            None => "Loading…".to_owned(),
        };
        let body = widgets::card(
            r,
            ctx.icons,
            rect,
            "cloud-download-outline",
            "From SABnzbd",
            &title,
        );
        match stats {
            Some(stats) => chart(
                r,
                stats,
                Rect::new(
                    rect.x + 20.,
                    body + 10.,
                    rect.w - 50.,
                    rect.bottom() - body - 40.,
                ),
            ),
            None => {
                widgets::status(
                    r,
                    ctx.icons,
                    rect.x + 30.,
                    body,
                    self.stats.loading(),
                    self.stats.error.as_deref(),
                    false,
                );
            }
        }
    }

    /// Pi-hole half: today's numbers and the query chart.
    fn draw_pihole(&self, r: &mut Renderer, ctx: &mut Ctx, rect: Rect) {
        let o = self.pihole.data.as_ref().map(|d| &d.1);
        let title = o.map_or("Loading…".to_owned(), |o| {
            super::pihole::status_label(o).0
        });
        let body = widgets::card(
            r,
            ctx.icons,
            rect,
            "shield-checkmark-outline",
            "From Pi-hole",
            &title,
        );
        if let Some(o) = o {
            let s = &o.summary;
            let stats = [
                (s.queries.to_string(), "Queries today"),
                (s.blocked.to_string(), "Blocked"),
                (format!("{:.1}%", s.percent), "Blocked share"),
            ];
            let col = (rect.w - 60.) / 3.;
            for (n, (value, label)) in stats.iter().enumerate() {
                let x = rect.x + 30. + n as f32 * col;
                widgets::text(
                    r,
                    x,
                    body,
                    value,
                    H2,
                    Weight::Semibold,
                    if n == 1 { RED } else { TEXT },
                );
                widgets::text(r, x, body + 44., label, SMALL, Weight::Regular, MUTED);
            }
            super::pihole::chart(
                r,
                o,
                Rect::new(
                    rect.x + 30.,
                    body + 96.,
                    rect.w - 60.,
                    rect.bottom() - body - 120.,
                ),
            );
        }
        widgets::status(
            r,
            ctx.icons,
            rect.x + 30.,
            body,
            false,
            self.pihole.error.as_deref(),
            true,
        );
    }

    fn quick(&self, ctx: &mut Ctx, index: usize) -> Action {
        use serde_json::json;
        match index {
            0 => Action::Push(Box::new(crate::ui::keyboard::Keyboard::new(
                "Search your library and discover",
                "",
                |query, _| {
                    if query.trim().is_empty() {
                        Action::None
                    } else {
                        Action::Push(Box::new(super::search::Search::new(query)))
                    }
                },
            ))),
            1 if ctx.configured(ServiceKind::Sabnzbd) => {
                let paused = self.queue.data.as_ref().is_some_and(|q| q.paused);
                let c = ctx.config(ServiceKind::Sabnzbd).clone();
                let action = if paused {
                    sabnzbd::Action::ResumeAll
                } else {
                    sabnzbd::Action::PauseAll
                };
                let message = action.done_message();
                ctx.jobs
                    .action(message, move |t| sabnzbd::run(t, &c, &action));
                Action::None
            }
            2 if ctx.configured(ServiceKind::Radarr) => {
                let c = ctx.config(ServiceKind::Radarr).clone();
                ctx.jobs.action("Searching for missing movies", move |t| {
                    arr::command(t, &c, Arr::Radarr, json!({ "name": "MissingMoviesSearch" }))
                });
                Action::None
            }
            3 if ctx.configured(ServiceKind::Sonarr) => {
                let c = ctx.config(ServiceKind::Sonarr).clone();
                ctx.jobs.action("Searching for missing episodes", move |t| {
                    arr::command(
                        t,
                        &c,
                        Arr::Sonarr,
                        json!({ "name": "MissingEpisodeSearch" }),
                    )
                });
                Action::None
            }
            4 => Action::Many(vec![Action::Go(Section::Settings), Action::StartPhone]),
            5 => Action::Go(Section::Sites),
            6 => Action::Push(Box::new(customise_menu(
                Self::available(ctx)
                    .into_iter()
                    .map(|c| (c.key(), c.label()))
                    .collect(),
                ctx.settings.dashboard_hidden.clone(),
                0,
            ))),
            _ => Action::Toast("Set that service up first".into()),
        }
    }
}

impl Screen for Dashboard {
    fn point(&mut self, hit: crate::ui::Hit, _ctx: &mut Ctx) -> bool {
        let rows = crate::ui::zone::ROWS;
        if hit.zone < rows {
            return false;
        }
        self.focus = (hit.zone - rows) as usize;
        self.pop.body = hit.index < popular::BUTTON_HIT;
        if hit.index >= popular::BUTTON_HIT {
            self.pop.button = hit.index - popular::BUTTON_HIT;
        } else {
            self.columns[self.focus.min(SLOTS - 1)] = hit.index;
        }
        true
    }

    fn update(&mut self, ctx: &mut Ctx) {
        let t = ctx.time;
        let sab = ctx.config(ServiceKind::Sabnzbd).clone();
        let radarr_c = ctx.config(ServiceKind::Radarr).clone();
        let sonarr_c = ctx.config(ServiceKind::Sonarr).clone();
        let seerr_c = ctx.config(ServiceKind::Seerr).clone();
        let jobs = &mut *ctx.jobs;
        for loader_done in [
            self.queue.poll(jobs),
            self.stats.poll(jobs),
            self.airing.poll(jobs),
            self.recent_movies.poll(jobs),
            self.recent_episodes.poll(jobs),
            self.requests.poll(jobs),
        ] {
            let _ = loader_done;
        }
        super::pihole::load(ctx, &mut self.pihole, 30.);
        self.coming.poll(ctx.jobs);
        // Only rows shown on the dashboard are fetched.
        let mut wanted: Vec<Row> = Vec::new();
        for card in self.cards(ctx) {
            match card {
                Card::Online(row) => wanted.push(row),
                Card::Popular => wanted.extend(popular::SOURCES),
                _ => {}
            }
        }
        wanted.dedup();
        self.online.update(ctx, &wanted);
        if let Some(slot) = self.cards(ctx).iter().position(|c| *c == Card::Popular) {
            let slot = slot.min(SLOTS - 1);
            let strip = self.popular();
            let at = self.columns[slot].min(strip.len().saturating_sub(1));
            let (hero, len) = (strip.get(at).map(|(t, _)| (*t).clone()), strip.len());
            let mut column = self.columns[slot];
            self.pop.update(ctx, hero.as_ref(), len, &mut column);
            self.columns[slot] = column;
        }
        let services: Vec<ServiceKind> = self
            .cards(ctx)
            .into_iter()
            .filter_map(|c| match c {
                Card::Service(kind) => Some(kind),
                _ => None,
            })
            .collect();
        self.services.update(ctx, &services);
        if ctx.configured(ServiceKind::Radarr) {
            let c = ctx.config(ServiceKind::Radarr).clone();
            if self.coming.due(ctx.jobs, ctx.time, 900.) {
                let now = format::now();
                let (start, end) = (
                    format::rfc3339(now),
                    format::rfc3339(now + time::Duration::days(90)),
                );
                self.coming.request(ctx.jobs, ctx.time, move |t| {
                    let mut movies = radarr::calendar(t, &c, &start, &end)?;
                    movies.sort_by_key(|m| next_release(m, &start).unwrap_or_default());
                    Ok(movies)
                });
            }
        }
        let jobs = &mut *ctx.jobs;
        if sab.configured() {
            if self.queue.due(jobs, t, 3.) {
                let c = sab.clone();
                self.queue
                    .request(jobs, t, move |tr| sabnzbd::queue(tr, &c));
            }
            if self.stats.due(jobs, t, 300.) {
                let c = sab.clone();
                self.stats
                    .request(jobs, t, move |tr| sabnzbd::server_stats(tr, &c));
            }
        }
        if sonarr_c.configured() && self.airing.due(jobs, t, 600.) {
            let c = sonarr_c.clone();
            let now = format::now();
            let (start, end) = (
                format::rfc3339(now - time::Duration::hours(6)),
                format::rfc3339(now + time::Duration::days(AIRING_DAYS)),
            );
            self.airing.request(jobs, t, move |tr| {
                let mut e = sonarr::calendar(tr, &c, &start, &end)?;
                e.sort_by(|a, b| a.air_date_utc.cmp(&b.air_date_utc));
                Ok(e)
            });
        }
        if radarr_c.configured() && self.recent_movies.due(jobs, t, 300.) {
            let c = radarr_c.clone();
            self.recent_movies.request(jobs, t, move |tr| {
                Ok(recent(Arr::Radarr, arr::history(tr, &c, Arr::Radarr, 80)?))
            });
        }
        if sonarr_c.configured() && self.recent_episodes.due(jobs, t, 300.) {
            let c = sonarr_c.clone();
            self.recent_episodes.request(jobs, t, move |tr| {
                Ok(recent(Arr::Sonarr, arr::history(tr, &c, Arr::Sonarr, 80)?))
            });
        }
        if seerr_c.configured() && self.requests.due(jobs, t, 120.) {
            let c = seerr_c.clone();
            self.requests.request(jobs, t, move |tr| {
                seerr::recent_requests(tr, &c, recent::TAKE)
            });
        }
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        if key != Key::Ok {
            self.pop.body = false;
        }
        let cards = self.cards(ctx);
        if cards.is_empty() {
            return Action::FocusRail;
        }
        self.focus = self.focus.min(cards.len() - 1);
        let card = cards[self.focus];
        let len = self.row_len(ctx, card);
        if card == Card::Popular {
            self.pop.touch(ctx.time);
        }
        let seerr_on = ctx.configured(ServiceKind::Seerr);
        let column = &mut self.columns[self.focus.min(SLOTS - 1)];
        *column = (*column).min(len.saturating_sub(1));
        match key {
            // The search bar sits above the shortcut buttons.
            Key::Down if card == Card::Quick && *column == 0 => *column = 1,
            Key::Up if card == Card::Quick && *column > 0 => *column = 0,
            Key::Up | Key::Down => {
                let layout = rows(&cards);
                let at = layout
                    .iter()
                    .position(|r| r.contains(&self.focus))
                    .unwrap_or(0);
                let side = layout[at]
                    .iter()
                    .position(|c| *c == self.focus)
                    .unwrap_or(0);
                let to = if key == Key::Up {
                    at.checked_sub(1)
                } else {
                    (at + 1 < layout.len()).then_some(at + 1)
                };
                if let Some(to) = to {
                    self.focus = layout[to][side.min(layout[to].len() - 1)];
                }
            }
            Key::Left | Key::Right
                if pair_move(&cards, self.focus, key == Key::Right).is_some() =>
            {
                self.focus = pair_move(&cards, self.focus, key == Key::Right).unwrap_or(self.focus);
            }
            // On the featured title, left and right first move between its two buttons.
            Key::Right if card == Card::Popular && seerr_on && self.pop.button == 0 => {
                self.pop.button = 1;
            }
            Key::Left if card == Card::Popular && self.pop.button == 1 => {
                self.pop.button = 0;
            }
            Key::Left if len > 0 && *column > 0 => *column -= 1,
            Key::Right if len > 0 && *column + 1 < len => *column += 1,
            Key::Left | Key::Back => return Action::FocusRail,
            Key::Play if card == Card::Service(ServiceKind::Sabnzbd) => {
                let paused = self.queue.data.as_ref().is_some_and(|q| q.paused);
                let c = ctx.config(ServiceKind::Sabnzbd).clone();
                let action = if paused {
                    sabnzbd::Action::ResumeAll
                } else {
                    sabnzbd::Action::PauseAll
                };
                let message = action.done_message();
                ctx.jobs
                    .action(message, move |t| sabnzbd::run(t, &c, &action));
            }
            Key::Menu if matches!(card, Card::Setup(_)) => {}
            Key::Menu => return Action::Push(Box::new(self.arrange_menu(ctx, card))),
            Key::Ok => {
                let index = *column;
                return match card {
                    Card::Airing => match self.airing.data.as_ref().and_then(|e| e.get(index)) {
                        Some(e) => Action::Push(Box::new(SeriesDetail::by_id(
                            e.series_id,
                            e.series.clone(),
                        ))),
                        None => Action::None,
                    },
                    Card::Recent => match self.recent_items().get(index) {
                        Some(item) if item.app == Arr::Radarr => {
                            let movie = radarr::Movie {
                                id: item.id,
                                title: item.title.clone(),
                                ..Default::default()
                            };
                            Action::Push(Box::new(MovieDetail::new(movie)))
                        }
                        Some(item) => {
                            Action::Push(Box::new(SeriesDetail::by_id(item.id, item.title.clone())))
                        }
                        None => Action::None,
                    },
                    Card::Requests => {
                        match self.requests.data.as_ref().and_then(|r| r.get(index)) {
                            Some(request) => Action::Push(Box::new(request_menu(ctx, request))),
                            None => Action::None,
                        }
                    }
                    Card::Quick => {
                        // Column 0 is the search bar; the rest are the visible buttons.
                        let buttons = Self::quick_buttons(ctx);
                        let action = match index {
                            0 => Some(0),
                            n if n == buttons.len() + 1 => Some(QUICK.len() + 1),
                            n => buttons.get(n - 1).map(|b| b + 1),
                        };
                        match action {
                            Some(a) => self.quick(ctx, a),
                            None => Action::None,
                        }
                    }
                    Card::Coming => match self.coming.data.as_ref().and_then(|m| m.get(index)) {
                        Some(m) => Action::Push(Box::new(MovieDetail::new(m.clone()))),
                        None => Action::None,
                    },
                    Card::Missing => match self.missing().get(index) {
                        Some(m) => Action::Push(Box::new(MovieDetail::new((*m).clone()))),
                        None => Action::None,
                    },
                    Card::Online(row) => match self.online.titles(row).get(index) {
                        Some(t) => open_title(ctx, t),
                        None => Action::None,
                    },
                    Card::Popular => match self.popular().get(index).map(|(t, _)| (*t).clone()) {
                        // A click on the card itself opens its page; the buttons act.
                        Some(t) if self.pop.body => open_title(ctx, &t),
                        Some(t) => self
                            .pop
                            .press(ctx, &t)
                            .unwrap_or_else(|| open_title(ctx, &t)),
                        None => Action::None,
                    },
                    Card::Service(kind) => Action::Go(match kind {
                        ServiceKind::Sabnzbd => Section::Sabnzbd,
                        ServiceKind::Pihole => Section::Pihole,
                        ServiceKind::Adguard => Section::Adguard,
                        ServiceKind::Myspeed => Section::Myspeed,
                        ServiceKind::Dashdot => Section::Dashdot,
                        _ => Section::Qbittorrent,
                    }),
                    Card::Setup(_) => Action::Go(Section::Settings),
                };
            }
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        let cards = self.cards(ctx);
        self.focus = self.focus.min(cards.len().saturating_sub(1));
        let gap = 36.;
        // Where each card goes: (offset from the top, x, width, height). Cards that are
        // partners (SABnzbd and Pi-hole, AdGuard and MySpeed) share a row, half and half.
        let mut slots = vec![(0f32, 0f32, 0f32, 0f32); cards.len()];
        let mut y = 0.;
        for row in rows(&cards) {
            let h = row
                .iter()
                .map(|c| card_height(cards[*c]))
                .fold(0., f32::max);
            let w = if row.len() > 1 {
                (content().w - gap) / 2.
            } else {
                content().w
            };
            for (k, c) in row.iter().enumerate() {
                slots[*c] = (y, content().x + k as f32 * (w + gap), w, h);
            }
            y += h + gap;
        }
        let top = 150.;
        let view = 1080. - top;
        if let Some((start, _, _, h)) = slots.get(self.focus) {
            self.scroll.follow(*start, start + h, view);
        }
        self.scroll.step();
        let mut ring_target: Option<(Rect, f32)> = None;
        let dt = crate::ui::step_dt((ctx.time - self.grow_time) as f32) as f64;
        self.grow_time = ctx.time;
        let k = 1. - (-dt * 14.).exp() as f32;
        let on_dashdot = cards.get(self.focus) == Some(&Card::Service(ServiceKind::Dashdot));
        let at = self.columns[self.focus.min(SLOTS - 1)];
        for (n, g) in self.dd_grows.iter_mut().enumerate() {
            let goal = if on_dashdot && n == at { 1. } else { 0. };
            *g += (goal - *g) * k;
            if (goal - *g).abs() < 0.003 {
                *g = goal;
            } else {
                crate::ui::busy();
            }
        }
        for (n, g) in self.grows.iter_mut().enumerate() {
            let goal = if n == self.focus { 1. } else { 0. };
            *g += (goal - *g) * k;
            if (goal - *g).abs() < 0.003 {
                *g = goal;
            } else {
                crate::ui::busy();
            }
        }

        // The page takes the blurred art of the title the Popular strip is on.
        if let Some(slot) = cards.iter().position(|c| *c == Card::Popular) {
            let url = self
                .popular()
                .get(self.columns[slot.min(SLOTS - 1)])
                .and_then(|(t, _)| popular::backdrop_of(t).map(str::to_owned));
            self.pop.background(r, ctx, url.as_deref());
        }
        widgets::brand_heading(
            r,
            ctx.icons,
            content().x,
            TOP - self.scroll.offset,
            "app",
            "CouchDash",
        );
        let now = format::now();
        let clock = format!(
            "{} {}  {:02}:{:02}",
            format::weekday(now.date()),
            format::short_date(now.date()),
            now.hour(),
            now.minute()
        );
        widgets::text_right(
            r,
            content().right(),
            TOP + 30. - self.scroll.offset,
            &clock,
            H2,
            Weight::Regular,
            MUTED,
        );

        r.push_clip(Rect::new(content().x - 20., 0., content().w + 40., 1080.));
        let recent_items = self.recent_items();
        for (i, card) in cards.iter().enumerate() {
            let (offset, x, w, h) = slots[i];
            let rect = Rect::new(x, top + offset - self.scroll.offset, w, h);
            if rect.bottom() < 0. || rect.y > 1080. {
                continue;
            }
            let focused = i == self.focus;
            // The whole card is a target; posters inside register on top of it.
            crate::ui::hit(
                rect,
                crate::ui::zone::ROWS + i as u16,
                self.columns[i.min(SLOTS - 1)],
            );
            let column = self.columns[i.min(SLOTS - 1)];
            match card {
                Card::Service(kind) => {
                    // A focused card grows a little, with its own faint edge, instead of
                    // getting a border that travels from card to card.
                    let by = GROW * self.grows[i.min(SLOTS - 1)];
                    let shown =
                        Rect::new(rect.x - by, rect.y - by, rect.w + 2. * by, rect.h + 2. * by);
                    if *kind == ServiceKind::Dashdot
                        && self.services.draw_dashdot(
                            r,
                            ctx,
                            rect,
                            self.dd_grows,
                            crate::ui::zone::ROWS + i as u16,
                        )
                    {
                        continue;
                    }
                    match kind {
                        ServiceKind::Sabnzbd => self.draw_sabnzbd(r, ctx, shown),
                        ServiceKind::Pihole => self.draw_pihole(r, ctx, shown),
                        _ => self
                            .services
                            .draw(r, ctx, *kind, shown, rect.w < content().w),
                    }
                    {
                        // The edge fades in and out with the growth.
                        r.border(shown, RADIUS, 2., TEXT.alpha(0.34 * by / GROW));
                    }
                    continue;
                }
                Card::Quick => {
                    crate::ui::widgets::frost(r, rect);
                    let bar = Rect::new(rect.x + 30., rect.y + 30., rect.w - 60., 80.);
                    let on_bar = focused && column == 0;
                    r.rounded(bar, bar.h / 2., if on_bar { PANEL_HI } else { PANEL });
                    if on_bar {
                        ring_target = Some((bar, bar.h / 2.));
                    }
                    crate::ui::hit(bar, crate::ui::zone::ROWS + i as u16, 0);
                    ctx.icons.draw(
                        r,
                        "search-outline",
                        Rect::new(bar.x + 32., bar.y + 20., 40., 40.),
                        MUTED,
                    );
                    widgets::text(
                        r,
                        bar.x + 96.,
                        bar.y + 24.,
                        "Search your movies, series and what is new",
                        BODY,
                        Weight::Regular,
                        MUTED,
                    );
                    let paused = self.queue.data.as_ref().is_some_and(|q| q.paused);
                    let mut x = rect.x + 30.;
                    for (n, b) in Self::quick_buttons(ctx).into_iter().enumerate() {
                        let (icon, label) = QUICK[b];
                        let (icon, label) = if b == 0 {
                            if paused {
                                ("play", "Resume downloads")
                            } else {
                                ("pause", "Pause downloads")
                            }
                        } else {
                            (icon, label)
                        };
                        let w = widgets::button_width(r, icon, label);
                        // While the side menu is wide there is less room: leave out what does not
                        // fit beside the Customise button.
                        if x + w > rect.right() - 30. - 64. - 24. {
                            break;
                        }
                        let b = Rect::new(x, bar.bottom() + 22., w, 64.);
                        widgets::button(r, ctx.icons, b, icon, label, focused && n + 1 == column);
                        crate::ui::hit(b, crate::ui::zone::ROWS + i as u16, n + 1);
                        x += w + 16.;
                    }
                    let side = 64.;
                    let b = Rect::new(rect.right() - 30. - side, bar.bottom() + 22., side, side);
                    let n = Self::quick_buttons(ctx).len() + 1;
                    let on = focused && n == column;
                    r.rounded(b, side / 2., if on { TEXT } else { PANEL_HI });
                    ctx.icons.draw(
                        r,
                        "settings-outline",
                        Rect::new(b.x + 14., b.y + 14., 36., 36.),
                        if on { BG } else { TEXT },
                    );
                    crate::ui::hit(b, crate::ui::zone::ROWS + i as u16, n);
                    continue;
                }
                Card::Popular => {
                    let slot = i.min(SLOTS - 1);
                    let mut scroll = std::mem::take(&mut self.row_scroll[slot]);
                    let mut pop = std::mem::take(&mut self.pop);
                    let (ring, empty) = {
                        let items = self.popular();
                        if items.is_empty() {
                            (None, true)
                        } else {
                            popular::draw(
                                r,
                                ctx,
                                rect,
                                &items,
                                column,
                                focused,
                                &mut scroll,
                                &mut pop,
                                crate::ui::zone::ROWS + i as u16,
                            );
                            (None::<(Rect, f32)>, false)
                        }
                    };
                    self.row_scroll[slot] = scroll;
                    self.pop = pop;
                    if empty {
                        widgets::text(r, rect.x, rect.y, "Popular", H2, Weight::Semibold, TEXT);
                        let at = Rect::new(rect.x, rect.y + 62., rect.w, 200.);
                        let loading = popular::SOURCES.iter().any(|row| self.online.loading(*row));
                        let error = popular::SOURCES
                            .iter()
                            .find_map(|row| self.online.error(*row));
                        if !widgets::status(
                            r,
                            ctx.icons,
                            at.x,
                            at.y,
                            loading,
                            error.as_deref(),
                            false,
                        ) {
                            widgets::empty(
                                r,
                                ctx.icons,
                                at.x,
                                at.y,
                                "checkmark-circle-outline",
                                "Nothing new here: you have them all",
                            );
                        }
                        if focused {
                            ring_target = Some((rect, RADIUS));
                        }
                    } else if ring.is_some() {
                        ring_target = ring;
                    }
                    continue;
                }
                Card::Requests => {
                    let slot = i.min(SLOTS - 1);
                    let mut scroll = std::mem::take(&mut self.row_scroll[slot]);
                    let mut state = std::mem::take(&mut self.recent);
                    match self.requests.data.as_deref() {
                        Some(items) if !items.is_empty() => recent::draw(
                            r,
                            ctx,
                            rect,
                            items,
                            column,
                            focused,
                            &mut scroll,
                            &mut state,
                            crate::ui::zone::ROWS + i as u16,
                        ),
                        _ => {
                            ctx.icons
                                .draw(r, "seerr", Rect::new(rect.x, rect.y, 40., 40.), TEXT);
                            widgets::text(
                                r,
                                rect.x + 54.,
                                rect.y,
                                "Recent requests",
                                H2,
                                Weight::Semibold,
                                TEXT,
                            );
                            let at = Rect::new(rect.x, rect.y + 70., rect.w, 200.);
                            if !widgets::status(
                                r,
                                ctx.icons,
                                at.x,
                                at.y,
                                self.requests.loading(),
                                self.requests.error.as_deref(),
                                false,
                            ) {
                                widgets::empty(
                                    r,
                                    ctx.icons,
                                    at.x,
                                    at.y,
                                    "checkmark-circle-outline",
                                    "No requests yet",
                                );
                            }
                        }
                    }
                    self.row_scroll[slot] = scroll;
                    self.recent = state;
                    continue;
                }
                Card::Airing | Card::Recent | Card::Coming | Card::Missing | Card::Online(_) => {
                    let (icon, from, title) = match card {
                        Card::Online(row) => (row.icon(), row.source(ctx), row.title()),
                        Card::Airing => ("calendar-outline", "From Sonarr", "Airing next"),
                        Card::Recent => (
                            "checkmark-circle-outline",
                            "From Radarr and Sonarr",
                            "Recently downloaded",
                        ),
                        Card::Coming => ("calendar-outline", "From Radarr", "Coming soon"),
                        Card::Missing => ("alert-circle-outline", "From Radarr", "Missing movies"),
                        _ => ("seerr", "From Seerr", "Recent requests"),
                    };
                    let body = widgets::card(r, ctx.icons, rect, icon, from, title);
                    let row =
                        Rect::new(rect.x + 30., body, rect.w - 60., rect.bottom() - body - 10.);
                    let len = self.row_len(ctx, *card);
                    let (loading, error) = match card {
                        Card::Airing => (self.airing.loading(), self.airing.error.clone()),
                        Card::Coming => (self.coming.loading(), self.coming.error.clone()),
                        Card::Missing => (
                            self.online.library.loading(),
                            self.online.library.error.clone(),
                        ),
                        Card::Online(row) => (self.online.loading(*row), self.online.error(*row)),
                        Card::Recent => (
                            self.recent_movies.loading() || self.recent_episodes.loading(),
                            self.recent_movies
                                .error
                                .clone()
                                .or(self.recent_episodes.error.clone()),
                        ),
                        _ => (self.requests.loading(), self.requests.error.clone()),
                    };
                    if len == 0 {
                        if !widgets::status(
                            r,
                            ctx.icons,
                            row.x,
                            row.y,
                            loading,
                            error.as_deref(),
                            false,
                        ) {
                            let message = match card {
                                Card::Airing => "Nothing airing in the next two weeks",
                                Card::Recent => "Nothing downloaded recently",
                                Card::Coming => "No releases in the next 90 days",
                                Card::Missing => "No missing movies",
                                Card::Online(_) => "Nothing new here: you have them all",
                                _ => "No requests waiting for approval",
                            };
                            widgets::empty(
                                r,
                                ctx.icons,
                                row.x,
                                row.y,
                                "checkmark-circle-outline",
                                message,
                            );
                        }
                        if focused {
                            ring_target = Some((rect, RADIUS));
                        }
                        continue;
                    }
                    let poster_w = 180.;
                    let step = poster_w + 30.;
                    let scroll = &mut self.row_scroll[i.min(SLOTS - 1)];
                    scroll.follow(column as f32 * step, column as f32 * step + poster_w, row.w);
                    scroll.step();
                    let offset = scroll.offset;
                    r.push_clip(Rect::new(
                        row.x - 12.,
                        row.y - 12.,
                        row.w + 24.,
                        row.h + 12.,
                    ));
                    #[allow(clippy::needless_range_loop)]
                    for n in 0..len {
                        let x = row.x + n as f32 * step - offset;
                        if x + step < row.x - 20. || x > row.right() + 20. {
                            continue;
                        }
                        let (texture, title, subtitle) = match card {
                            Card::Airing => {
                                let e = &self.airing.data.as_ref().unwrap()[n];
                                (
                                    arr_poster(ctx, Arr::Sonarr, e.series_id),
                                    e.series.clone(),
                                    format!(
                                        "{} · {}",
                                        e.code(),
                                        format::when(&e.air_date_utc, now)
                                    ),
                                )
                            }
                            Card::Recent => {
                                let item = &recent_items[n];
                                let sub = if item.detail.is_empty() {
                                    format::ago(&item.date, now)
                                } else {
                                    format!("{} · {}", item.detail, format::ago(&item.date, now))
                                };
                                (arr_poster(ctx, item.app, item.id), item.title.clone(), sub)
                            }
                            Card::Coming => {
                                let m = &self.coming.data.as_ref().unwrap()[n];
                                // The same date the row is sorted by; nothing if all have passed.
                                let date = next_release(m, &format::rfc3339(now))
                                    .map(|d| format::when(&d, now))
                                    .unwrap_or_default();
                                let sub = format::year_rated(date, &m.certification);
                                (arr_poster(ctx, Arr::Radarr, m.id), m.title.clone(), sub)
                            }
                            Card::Missing => {
                                let (id, title, sub) = {
                                    let m = self.missing()[n];
                                    (
                                        m.id,
                                        m.title.clone(),
                                        format::year_rated(m.year, &m.certification),
                                    )
                                };
                                (arr_poster(ctx, Arr::Radarr, id), title, sub)
                            }
                            Card::Online(row) => {
                                let (poster, title, sub) = {
                                    let t = self.online.titles(*row)[n];
                                    (
                                        t.poster.clone(),
                                        t.title.clone(),
                                        format::year_rated(&t.year, &t.certification),
                                    )
                                };
                                (public_poster(ctx, poster.as_deref()), title, sub)
                            }
                            _ => {
                                let request = &self.requests.data.as_ref().unwrap()[n];
                                (
                                    public_poster(ctx, request.poster.as_deref()),
                                    request.title.clone(),
                                    format!("by {}", request.requested_by),
                                )
                            }
                        };
                        let on = focused && n == column;
                        if on {
                            ring_target =
                                Some((Rect::new(x, row.y, poster_w, poster_w * 1.5), 12.));
                        }
                        widgets::poster_with(
                            r,
                            ctx.icons,
                            Rect::new(x, row.y, poster_w, row.h),
                            texture,
                            &title,
                            &subtitle,
                            on,
                            None,
                            false,
                        );
                        crate::ui::hit(
                            Rect::new(x, row.y, poster_w, poster_w * 1.5),
                            crate::ui::zone::ROWS + i as u16,
                            n,
                        );
                    }
                    r.pop_clip();
                }
                Card::Setup(kind) => {
                    let _ = kind;
                    let body = widgets::card(
                        r,
                        ctx.icons,
                        rect,
                        "settings-outline",
                        "Welcome",
                        "No services are set up yet",
                    );
                    widgets::text(
                        r,
                        rect.x + 84.,
                        body,
                        "Press OK to go to settings.",
                        BODY,
                        Weight::Regular,
                        MUTED,
                    );
                }
            }
            if focused && !card.is_row() {
                ring_target = Some((rect, RADIUS));
            }
        }
        // The focus border glides from one element to the next. It is tracked relative to the
        // scrolled content, so it does not lag behind while the page scrolls.
        let dt = crate::ui::step_dt((ctx.time - self.ring_time) as f32) as f64;
        self.ring_time = ctx.time;
        self.ring = ring_target.map(|(t, radius)| {
            let goal = Rect::new(t.x, t.y + self.scroll.offset, t.w, t.h);
            match self.ring {
                Some((now, was)) => {
                    let k = 1. - (-dt * 22.).exp() as f32;
                    let mix = |a: f32, b: f32| a + (b - a) * k;
                    (
                        Rect::new(
                            mix(now.x, goal.x),
                            mix(now.y, goal.y),
                            mix(now.w, goal.w),
                            mix(now.h, goal.h),
                        ),
                        mix(was, radius),
                    )
                }
                None => (goal, radius),
            }
        });
        if let Some((at, radius)) = self.ring {
            let shown = Rect::new(at.x, at.y - self.scroll.offset, at.w, at.h);
            widgets::focus_ring(r, shown, radius);
        }
        r.pop_clip();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partner_cards_share_a_row_only_when_next_to_each_other() {
        use ServiceKind::*;
        let cards = [
            Card::Quick,
            Card::Service(Sabnzbd),
            Card::Service(Pihole),
            Card::Service(Adguard),
            Card::Service(Dashdot),
            Card::Service(Myspeed),
        ];
        assert_eq!(
            rows(&cards),
            vec![vec![0], vec![1, 2], vec![3], vec![4], vec![5]]
        );
        assert_eq!(pair_move(&cards, 1, true), Some(2));
        assert_eq!(pair_move(&cards, 2, false), Some(1));
        assert_eq!(pair_move(&cards, 2, true), None);
        assert_eq!(pair_move(&cards, 3, true), None);
    }

    #[test]
    fn an_old_downloads_entry_hides_both_halves() {
        let hidden = vec!["downloads".to_owned()];
        assert!(is_hidden(&hidden, Card::Service(ServiceKind::Sabnzbd)));
        assert!(is_hidden(&hidden, Card::Service(ServiceKind::Pihole)));
        assert!(!is_hidden(&hidden, Card::Service(ServiceKind::Adguard)));
        let only = vec!["pihole".to_owned()];
        assert!(!is_hidden(&only, Card::Service(ServiceKind::Sabnzbd)));
        assert!(is_hidden(&only, Card::Service(ServiceKind::Pihole)));
    }

    #[test]
    fn next_release_skips_past_dates_but_keeps_today() {
        let m = radarr::Movie {
            in_cinemas: "2026-10-01T00:00:00Z".into(),
            digital_release: "2026-12-10T00:00:00Z".into(),
            physical_release: "2026-11-29T00:00:00Z".into(),
            ..Default::default()
        };
        let next = |from: &str| next_release(&m, from);
        assert_eq!(
            next("2026-11-29T13:00:00Z").as_deref(),
            Some("2026-11-29T00:00:00Z")
        );
        assert_eq!(
            next("2026-11-30T09:00:00Z").as_deref(),
            Some("2026-12-10T00:00:00Z")
        );
        assert_eq!(next("2027-01-01T00:00:00Z"), None);
    }
}
