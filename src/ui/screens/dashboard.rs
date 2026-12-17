//! The dashboard: cards with what matters across the services, each full or half width.
use super::common::{arr_poster, public_poster};
use super::online::{Online, Row, open_title};
use super::radarr::MovieDetail;
use super::sabnzbd::{chart, options_menu};
use super::seerr::request_menu;
use super::sonarr::SeriesDetail;
use crate::core::config::ServiceKind;
use crate::domain::arr::{self, Arr};
use crate::domain::discover::{AniList, TmdbList};
use crate::domain::radarr;
use crate::domain::sabnzbd::{self, Queue, ServerStats};
use crate::domain::seerr::MediaType;
use crate::domain::seerr::{self, Filter, Request};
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
    /// SABnzbd's two-week download chart.
    Sabnzbd,
    /// NZBGet's speed and queue.
    Nzbget,
    /// Pi-hole's numbers and query chart.
    Pihole,
    Airing,
    Recent,
    Coming,
    Missing,
    Requests,
    Online(Row),
    Setup(ServiceKind),
}

impl Card {
    /// The default order; the user can move and hide cards (Setup cards always come last).
    const DEFAULT: [Card; 19] = [
        Card::Quick,
        Card::Sabnzbd,
        Card::Nzbget,
        Card::Pihole,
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
            Card::Sabnzbd => "sabnzbd",
            Card::Nzbget => "nzbget",
            Card::Pihole => "pihole",
            Card::Airing => "airing",
            Card::Recent => "recent",
            Card::Coming => "coming",
            Card::Missing => "missing",
            Card::Requests => "requests",
            Card::Online(row) => row.key(),
            Card::Setup(_) => "setup",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Card::Quick => "Search and shortcuts",
            Card::Sabnzbd => "SABnzbd downloads",
            Card::Nzbget => "NZBGet downloads",
            Card::Pihole => "Pi-hole",
            Card::Airing => "Airing next",
            Card::Recent => "Recently downloaded",
            Card::Coming => "Coming soon",
            Card::Missing => "Missing movies",
            Card::Requests => "Pending requests",
            Card::Online(row) => row.title(),
            Card::Setup(_) => "Set up",
        }
    }

    /// The three cards that used to be one "downloads" card; settings saved before the split
    /// still name that card.
    fn was_downloads(self) -> bool {
        matches!(self, Card::Sabnzbd | Card::Nzbget | Card::Pihole)
    }

    /// Half width unless the user chose otherwise. The search card and Set up cards are always
    /// full width.
    fn half(self, settings: &crate::core::config::Settings) -> bool {
        match self {
            Card::Quick | Card::Setup(_) => false,
            card => settings
                .dashboard_half
                .get(card.key())
                .copied()
                .unwrap_or(card.was_downloads()),
        }
    }

    fn hidden(self, settings: &crate::core::config::Settings) -> bool {
        let hidden = &settings.dashboard_hidden;
        hidden.iter().any(|h| h == self.key())
            || (self.was_downloads() && hidden.iter().any(|h| h == LEGACY_DOWNLOADS))
    }

    fn is_row(self) -> bool {
        matches!(
            self,
            Card::Airing
                | Card::Recent
                | Card::Requests
                | Card::Coming
                | Card::Missing
                | Card::Online(_)
        )
    }
}

/// The old combined downloads card, as saved in settings before it was split.
const LEGACY_DOWNLOADS: &str = "downloads";

/// Groups cards into lines: two half-width cards next to each other share a line; every other
/// card, including a half-width card with no half-width partner, gets a line to itself.
fn lines(half: &[bool]) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < half.len() {
        if half[i] && half.get(i + 1).copied().unwrap_or(false) {
            out.push(vec![i, i + 1]);
            i += 2;
        } else {
            out.push(vec![i]);
            i += 1;
        }
    }
    out
}

/// Where a card being moved goes for a key: Left and Right swap it with its neighbour, Up puts
/// it before the line above, Down after the line below. `None` when it cannot go further.
fn move_target(i: usize, lines: &[Vec<usize>], key: Key) -> Option<usize> {
    let line = lines.iter().position(|l| l.contains(&i))?;
    let last = lines.last()?.last().copied()?;
    match key {
        Key::Left => i.checked_sub(1),
        Key::Right => (i < last).then_some(i + 1),
        Key::Up => line.checked_sub(1).map(|l| lines[l][0]),
        Key::Down => lines.get(line + 1).and_then(|l| l.last().copied()),
        _ => None,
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
    scroll: Scroll,
    queue: Loader<Queue>,
    stats: Loader<ServerStats>,
    airing: Loader<Vec<Episode>>,
    recent_movies: Loader<Vec<Recent>>,
    recent_episodes: Loader<Vec<Recent>>,
    requests: Loader<Vec<Request>>,
    pihole: Loader<(
        crate::domain::pihole::Version,
        crate::domain::pihole::Overview,
    )>,
    nzbget: Loader<crate::domain::nzbget::Overview>,
    coming: Loader<Vec<radarr::Movie>>,
    online: Online,
    /// While a card is being moved: every card in its current order (hidden ones included),
    /// and the card itself. OK keeps the order, Back puts it back.
    moving: Option<Vec<Card>>,
    moving_card: Option<Card>,
    /// Set by the card menu's Move item.
    move_request: crate::ui::Inbox<Card>,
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
                Card::Sabnzbd => has(ServiceKind::Sabnzbd),
                Card::Nzbget => has(ServiceKind::Nzbget),
                Card::Pihole => has(ServiceKind::Pihole),
                Card::Airing => has(ServiceKind::Sonarr),
                Card::Recent => arr,
                Card::Coming | Card::Missing => has(ServiceKind::Radarr),
                Card::Requests => has(ServiceKind::Seerr),
                Card::Online(row) => Online::available(*row, ctx),
                Card::Setup(_) => false,
            })
            .collect();
        let order = &ctx.settings.dashboard_order;
        // A saved order from before the split puts the three cards where "downloads" was; the
        // sort is stable, so they keep their default order among themselves.
        let legacy = order.iter().position(|k| k == LEGACY_DOWNLOADS);
        cards.sort_by_key(|card| {
            order
                .iter()
                .position(|k| k == card.key())
                .or(legacy.filter(|_| card.was_downloads()))
                .unwrap_or(order.len() + Card::DEFAULT.iter().position(|c| c == card).unwrap_or(0))
        });
        cards
    }

    fn cards(&self, ctx: &Ctx) -> Vec<Card> {
        let has = |k| ctx.configured(k);
        let mut cards: Vec<Card> = Self::available(ctx)
            .into_iter()
            .filter(|card| !card.hidden(ctx.settings))
            .collect();
        // While a card is being moved, the order follows it.
        if let Some(order) = &self.moving {
            cards.sort_by_key(|c| order.iter().position(|o| o == c).unwrap_or(usize::MAX));
        }
        for kind in ServiceKind::CORE {
            if !has(kind) && ctx.settings.in_use(kind) {
                cards.push(Card::Setup(kind));
            }
        }
        cards
    }

    /// Keys while a card is being moved: the arrows move it and the dashboard re-flows around
    /// it, OK keeps the new order, Back puts everything back.
    fn move_key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        let (Some(card), Some(_)) = (self.moving_card, self.moving.as_ref()) else {
            self.moving = None;
            return Action::None;
        };
        let cards = self.cards(ctx);
        let Some(i) = cards.iter().position(|c| *c == card) else {
            self.moving = None;
            return Action::None;
        };
        match key {
            Key::Ok => {
                let mut settings = ctx.settings.clone();
                settings.dashboard_order = cards
                    .iter()
                    .filter(|c| !matches!(c, Card::Setup(_)))
                    .map(|c| c.key().to_owned())
                    .collect();
                self.moving = None;
                self.moving_card = None;
                return Action::SaveSettings(Box::new(settings));
            }
            Key::Back => {
                self.moving = None;
                self.moving_card = None;
                let cards = self.cards(ctx);
                self.focus = cards.iter().position(|c| *c == card).unwrap_or(0);
                return Action::None;
            }
            _ => {}
        }
        let lines = Self::lines(ctx, &cards);
        if let Some(t) = move_target(i, &lines, key)
            && !matches!(cards[t], Card::Setup(_))
        {
            let mut order = cards;
            let moved = order.remove(i);
            order.insert(t, moved);
            self.focus = t;
            self.moving = Some(order);
        }
        Action::None
    }

    /// The shown cards grouped into lines (see [`lines`]).
    fn lines(ctx: &Ctx, cards: &[Card]) -> Vec<Vec<usize>> {
        let half: Vec<bool> = cards.iter().map(|c| c.half(ctx.settings)).collect();
        lines(&half)
    }

    /// Whether a shown card has a line to itself.
    fn alone(&self, ctx: &Ctx, card: Card) -> bool {
        let cards = self.cards(ctx);
        let Some(i) = cards.iter().position(|c| *c == card) else {
            return true;
        };
        Self::lines(ctx, &cards)
            .iter()
            .any(|line| line.len() == 1 && line[0] == i)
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
            .filter(|&n| needs[n].is_none_or(|k| ctx.configured(k)))
            // The last button is My sites, shown only while it is switched on.
            .filter(|&n| n + 1 < QUICK.len() || ctx.settings.sites_enabled)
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
            // The search bar, then the buttons.
            Card::Quick => Self::quick_buttons(ctx).len() + 1,
            _ => 0,
        }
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
        if card == Card::Sabnzbd {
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
        if card == Card::Pihole {
            items.push(Item::new(
                "Pi-hole blocking",
                "shield-checkmark-outline",
                |_| Action::Push(Box::new(pihole_menu())),
            ));
        }
        if matches!(card, Card::Setup(_)) {
            return Menu::new("Dashboard", items);
        }
        let key = card.key();
        if Self::available(ctx).len() > 1 {
            let inbox = self.move_request.clone();
            items.push(Item::new("Move", "swap-vertical-outline", move |_| {
                *inbox.borrow_mut() = Some(card);
                Action::None
            }));
        }
        if !matches!(card, Card::Quick) {
            let half = card.half(ctx.settings);
            let (label, icon) = if half {
                ("Use the full width", "list-outline")
            } else {
                ("Use half the width", "grid-outline")
            };
            items.push(Item::new(label, icon, move |ctx| {
                let mut settings = ctx.settings.clone();
                settings.dashboard_half.insert(key.to_owned(), !half);
                Action::SaveSettings(Box::new(settings))
            }));
        }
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
            .filter(|c| c.hidden(ctx.settings))
            .collect();
        if !hidden.is_empty() {
            items.push(Item::new("Show hidden cards", "eye-outline", move |_| {
                let choices = hidden
                    .iter()
                    .map(|c| {
                        let card = *c;
                        Item::new(c.label(), "eye-outline", move |ctx| {
                            let mut settings = ctx.settings.clone();
                            let hidden = &mut settings.dashboard_hidden;
                            hidden.retain(|h| h != card.key());
                            // The old combined card stood for all three: keep the other two
                            // hidden on their own.
                            if card.was_downloads() && hidden.iter().any(|h| h == LEGACY_DOWNLOADS)
                            {
                                hidden.retain(|h| h != LEGACY_DOWNLOADS);
                                for other in [Card::Sabnzbd, Card::Nzbget, Card::Pihole] {
                                    if other != card {
                                        hidden.push(other.key().to_owned());
                                    }
                                }
                            }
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
                settings.dashboard_half.clear();
                Action::SaveSettings(Box::new(settings))
            },
        ));
        let title = if card.half(ctx.settings) && self.alone(ctx, card) {
            format!("{} · half width (full while alone)", card.label())
        } else {
            card.label().to_owned()
        };
        Menu::new(title, items)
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

fn card_height(card: Card) -> f32 {
    match card {
        Card::Sabnzbd | Card::Nzbget | Card::Pihole => 380.,
        Card::Quick => 236.,
        Card::Airing
        | Card::Recent
        | Card::Requests
        | Card::Coming
        | Card::Missing
        | Card::Online(_) => 448.,
        Card::Setup(_) => 150.,
    }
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

    /// NZBGet part: speed, what is left and the first items in the queue.
    fn draw_nzbget(&self, r: &mut Renderer, ctx: &mut Ctx, rect: Rect) {
        let o = self.nzbget.data.as_ref();
        // The speed when downloading, otherwise "Paused" or "Idle": this part is narrow.
        let title = o.map_or("Loading…".to_owned(), |o| {
            let label = super::nzbget::status_label(o).0;
            label.rsplit(" · ").next().unwrap_or(&label).to_owned()
        });
        let body = widgets::card(
            r,
            ctx.icons,
            rect,
            "download-outline",
            "From NZBGet",
            &title,
        );
        if let Some(o) = o {
            let s = &o.status;
            let stats = [
                (
                    format::bytes(s.remaining_mb as f64 * 1_048_576.),
                    "Left to download",
                ),
                (o.queue.len().to_string(), "In queue"),
            ];
            let col = (rect.w - 60.) / 2.;
            for (n, (value, label)) in stats.iter().enumerate() {
                let x = rect.x + 30. + n as f32 * col;
                widgets::fitted(r, x, body, value, H2, Weight::Semibold, TEXT, col - 10.);
                widgets::text(r, x, body + 44., label, SMALL, Weight::Regular, MUTED);
            }
            let room = ((rect.bottom() - body - 110.) / 50.).floor().max(0.) as usize;
            for (n, g) in o.queue.iter().take(room).enumerate() {
                let y = body + 96. + n as f32 * 50.;
                widgets::fitted(
                    r,
                    rect.x + 30.,
                    y,
                    &g.name,
                    SMALL,
                    Weight::Regular,
                    TEXT,
                    rect.w - 150.,
                );
                widgets::text_right(
                    r,
                    rect.right() - 30.,
                    y,
                    &format!("{:.0}%", g.progress * 100.),
                    SMALL,
                    Weight::Semibold,
                    MUTED,
                );
            }
        }
        widgets::status(
            r,
            ctx.icons,
            rect.x + 30.,
            body,
            false,
            self.nzbget.error.as_deref(),
            true,
        );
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
        self.columns[self.focus.min(SLOTS - 1)] = hit.index;
        true
    }

    fn update(&mut self, ctx: &mut Ctx) {
        let request = self.move_request.borrow_mut().take();
        if let Some(card) = request {
            self.moving = Some(self.cards(ctx));
            self.moving_card = Some(card);
        }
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
        super::nzbget::load(ctx, &mut self.nzbget, 10.);
        self.coming.poll(ctx.jobs);
        // Only rows shown on the dashboard are fetched.
        let wanted: Vec<Row> = self
            .cards(ctx)
            .into_iter()
            .filter_map(|c| match c {
                Card::Online(row) => Some(row),
                _ => None,
            })
            .collect();
        self.online.update(ctx, &wanted);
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
            self.requests
                .request(jobs, t, move |tr| seerr::requests(tr, &c, Filter::Pending));
        }
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        if self.moving.is_some() {
            return self.move_key(key, ctx);
        }
        let cards = self.cards(ctx);
        if cards.is_empty() {
            return Action::FocusRail;
        }
        self.focus = self.focus.min(cards.len() - 1);
        let card = cards[self.focus];
        let len = self.row_len(ctx, card);
        let lines = Self::lines(ctx, &cards);
        let line = lines
            .iter()
            .position(|l| l.contains(&self.focus))
            .unwrap_or(0);
        // Which side of a shared line the focus is on, kept when moving up or down.
        let side = lines[line]
            .iter()
            .position(|i| *i == self.focus)
            .unwrap_or(0);
        let column = &mut self.columns[self.focus.min(SLOTS - 1)];
        *column = (*column).min(len.saturating_sub(1));
        let at_start = len == 0 || *column == 0;
        let at_end = len == 0 || *column + 1 >= len;
        match key {
            // The search bar sits above the shortcut buttons.
            Key::Down if card == Card::Quick && *column == 0 => *column = 1,
            Key::Up if card == Card::Quick && *column > 0 => *column = 0,
            Key::Up if line > 0 => {
                let above = &lines[line - 1];
                self.focus = above[side.min(above.len() - 1)];
            }
            Key::Down if line + 1 < lines.len() => {
                let below = &lines[line + 1];
                self.focus = below[side.min(below.len() - 1)];
            }
            Key::Left if !at_start => *column -= 1,
            Key::Right if !at_end => *column += 1,
            // At the edge of a half-width card, step to the card beside it.
            Key::Left if side > 0 => self.focus = lines[line][side - 1],
            Key::Right if side + 1 < lines[line].len() => self.focus = lines[line][side + 1],
            Key::Left | Key::Back => return Action::FocusRail,
            Key::Play if card == Card::Sabnzbd => {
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
            Key::Menu => return Action::Push(Box::new(self.arrange_menu(ctx, card))),
            Key::Ok => {
                let index = *column;
                return match card {
                    Card::Sabnzbd => Action::Go(Section::Sabnzbd),
                    Card::Nzbget => Action::Go(Section::Nzbget),
                    Card::Pihole => Action::Go(Section::Pihole),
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
                        let action = match index {
                            0 => Some(0),
                            n => Self::quick_buttons(ctx).get(n - 1).map(|b| b + 1),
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
                    Card::Setup(_) => Action::Go(Section::Settings),
                };
            }
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        let cards = self.cards(ctx);
        if let Some(i) = self
            .moving_card
            .filter(|_| self.moving.is_some())
            .and_then(|m| cards.iter().position(|c| *c == m))
        {
            self.focus = i;
        }
        self.focus = self.focus.min(cards.len().saturating_sub(1));
        let gap = 36.;
        // Each card's place within the scrolling page: lines of one full-width card or two
        // half-width cards, as tall as the taller card on the line.
        let mut places = vec![Rect::new(0., 0., 0., 0.); cards.len()];
        let mut y = 0.;
        for line in Self::lines(ctx, &cards) {
            let h = line
                .iter()
                .map(|i| card_height(cards[*i]))
                .fold(0., f32::max);
            let w = (CONTENT.w - gap * (line.len() - 1) as f32) / line.len() as f32;
            for (n, i) in line.iter().enumerate() {
                places[*i] = Rect::new(CONTENT.x + n as f32 * (w + gap), y, w, h);
            }
            y += h + gap;
        }
        let top = 150.;
        let view = 1080. + LIFT - top;
        if let Some(place) = places.get(self.focus) {
            self.scroll.follow(place.y, place.bottom(), view);
        }
        self.scroll.step();

        widgets::heading(r, CONTENT.x, TOP - self.scroll.offset, "Dashboard");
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
            CONTENT.right(),
            TOP + 30. - self.scroll.offset,
            &clock,
            H2,
            Weight::Regular,
            MUTED,
        );

        r.push_clip(Rect::new(
            CONTENT.x - 20.,
            0.,
            CONTENT.w + 40.,
            1080. + LIFT,
        ));
        let recent_items = self.recent_items();
        for (i, card) in cards.iter().enumerate() {
            let place = places[i];
            let rect = Rect::new(
                place.x,
                top + place.y - self.scroll.offset,
                place.w,
                place.h,
            );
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
                Card::Sabnzbd => self.draw_sabnzbd(r, ctx, rect),
                Card::Nzbget => self.draw_nzbget(r, ctx, rect),
                Card::Pihole => self.draw_pihole(r, ctx, rect),
                Card::Quick => {
                    r.gradient(rect, RADIUS, CARD_TOP, CARD_BOTTOM);
                    let bar = Rect::new(rect.x + 30., rect.y + 30., rect.w - 60., 80.);
                    let on_bar = focused && column == 0;
                    r.rounded(bar, bar.h / 2., if on_bar { PANEL_HI } else { PANEL });
                    if on_bar {
                        widgets::focus_ring(r, bar, bar.h / 2.);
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
                        let b = Rect::new(x, bar.bottom() + 22., w, 64.);
                        widgets::button(r, ctx.icons, b, icon, label, focused && n + 1 == column);
                        crate::ui::hit(b, crate::ui::zone::ROWS + i as u16, n + 1);
                        x += w + 16.;
                    }
                    continue;
                }
                Card::Airing
                | Card::Recent
                | Card::Requests
                | Card::Coming
                | Card::Missing
                | Card::Online(_) => {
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
                        _ => ("sparkles-outline", "From Seerr", "Pending requests"),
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
                            widgets::focus_ring(r, rect, RADIUS);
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
                        widgets::poster(
                            r,
                            ctx.icons,
                            Rect::new(x, row.y, poster_w, row.h),
                            texture,
                            &title,
                            &subtitle,
                            focused && n == column,
                            None,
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
                    let body = widgets::card(
                        r,
                        ctx.icons,
                        rect,
                        "settings-outline",
                        &format!("Enable {}", kind.name()),
                        &format!("{} is not set up", kind.name()),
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
                widgets::focus_ring(r, rect, RADIUS);
            }
        }
        r.pop_clip();

        // While moving: the card being moved is outlined in the accent colour and a bar says
        // which keys do what.
        if let (Some(_), Some(card)) = (&self.moving, self.moving_card)
            && let Some(place) = places.get(self.focus)
        {
            let rect = Rect::new(
                place.x,
                top + place.y - self.scroll.offset,
                place.w,
                place.h,
            );
            r.border(rect.inset(-8.), RADIUS + 8., 4., ACCENT);
            let label = format!(
                "Moving {}: the arrows move it, OK places it, Back cancels",
                card.label()
            );
            let w = r.measure(&label, BODY, Weight::Semibold) + 80.;
            let bar = Rect::new(CONTENT.x + (CONTENT.w - w) / 2., 1080. - 30., w, 64.);
            r.rounded(bar, 32., ACCENT);
            widgets::text(
                r,
                bar.x + 40.,
                bar.y + 16.,
                &label,
                BODY,
                Weight::Semibold,
                BG,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moving_card_steps_sideways_and_jumps_lines() {
        // Lines: [0] [1 2] [3]
        let lines = vec![vec![0], vec![1, 2], vec![3]];
        assert_eq!(move_target(2, &lines, Key::Left), Some(1));
        assert_eq!(move_target(1, &lines, Key::Right), Some(2));
        assert_eq!(
            move_target(2, &lines, Key::Up),
            Some(0),
            "before the line above"
        );
        assert_eq!(
            move_target(1, &lines, Key::Down),
            Some(3),
            "after the line below"
        );
        assert_eq!(move_target(0, &lines, Key::Up), None);
        assert_eq!(move_target(3, &lines, Key::Down), None);
        assert_eq!(move_target(3, &lines, Key::Right), None);
        assert_eq!(move_target(0, &lines, Key::Left), None);
    }

    #[test]
    fn half_width_cards_pair_up_and_a_lone_one_gets_its_own_line() {
        assert_eq!(
            lines(&[false, true, true, false]),
            vec![vec![0], vec![1, 2], vec![3]]
        );
        // Three halves in a row: two share a line, the third is alone (and drawn full width).
        assert_eq!(lines(&[true, true, true]), vec![vec![0, 1], vec![2]]);
        // A half followed by a full card does not pair.
        assert_eq!(lines(&[true, false, true]), vec![vec![0], vec![1], vec![2]]);
        assert!(lines(&[]).is_empty());
    }

    #[test]
    fn download_cards_default_to_half_and_the_choice_is_kept() {
        let mut settings = crate::core::config::Settings::default();
        assert!(Card::Pihole.half(&settings));
        assert!(!Card::Airing.half(&settings));
        assert!(!Card::Quick.half(&settings));
        settings.dashboard_half.insert("pihole".into(), false);
        settings.dashboard_half.insert("airing".into(), true);
        settings.dashboard_half.insert("quick".into(), true);
        assert!(!Card::Pihole.half(&settings));
        assert!(Card::Airing.half(&settings));
        assert!(
            !Card::Quick.half(&settings),
            "the search card stays full width"
        );
    }

    #[test]
    fn the_old_combined_card_hides_all_three_but_nothing_else() {
        let mut settings = crate::core::config::Settings {
            dashboard_hidden: vec!["downloads".into()],
            ..Default::default()
        };
        for card in [Card::Sabnzbd, Card::Nzbget, Card::Pihole] {
            assert!(card.hidden(&settings), "{card:?}");
        }
        assert!(!Card::Airing.hidden(&settings));
        settings.dashboard_hidden = vec!["pihole".into()];
        assert!(Card::Pihole.hidden(&settings));
        assert!(
            !Card::Sabnzbd.hidden(&settings),
            "hiding Pi-hole leaves SABnzbd"
        );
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
