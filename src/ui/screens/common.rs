//! Pieces shared by the section screens: tab headers, "not set up" cards, poster grids,
//! *arr queue/history lists and interactive release search.
use crate::core::config::ServiceKind;
use crate::domain::arr::{self, Arr, HistoryRecord, QueueRecord, Release};
use crate::graphics::renderer::{Color, Rect, Renderer, Texture, Weight};
use crate::ui::{
    Action, Ctx, Key, Screen,
    app::Section,
    format,
    images::Source,
    jobs::Loader,
    menu::{Item, Menu},
    theme::*,
    widgets::{self, Scroll},
};

pub fn arr_kind(app: Arr) -> ServiceKind {
    match app {
        Arr::Radarr => ServiceKind::Radarr,
        Arr::Sonarr => ServiceKind::Sonarr,
    }
}

/// Poster for a library item on Radarr or Sonarr.
pub fn arr_poster(ctx: &mut Ctx, app: Arr, id: i64) -> Option<Texture> {
    if id <= 0 {
        return None;
    }
    let kind = arr_kind(app);
    let config = ctx.config(kind).clone();
    let key = format!("{}:{id}", kind.key());
    ctx.images.get(ctx.jobs, &key, || {
        Some(Source::Service(config, arr::poster_path(id)))
    })
}

/// A tiny blurred copy of a TMDB image, for page backgrounds.
pub fn soft_art(ctx: &mut Ctx, url: Option<&str>) -> Option<Texture> {
    let url = url?.to_owned();
    let proxy = ctx
        .configured(ServiceKind::Seerr)
        .then(|| ctx.config(ServiceKind::Seerr).clone());
    let key = format!(
        "soft:{}",
        crate::ui::images::tmdb_path(&url).unwrap_or_else(|| url.clone())
    );
    ctx.images.get_soft(ctx.jobs, &key, || {
        Some(if url.starts_with("https://image.tmdb.org/") {
            Source::Tmdb(url, proxy)
        } else {
            Source::Public(url)
        })
    })
}

/// The page background art: the blurred picture of `url`, easing in from the one before it, mixed
/// with the dark page colour so text stays readable. The art is drawn once, see-through, straight
/// onto the cleared page colour, which is the same as drawing it opaque and then a veil over it,
/// without the extra full-screen pass.
#[derive(Default)]
pub struct Backdrop {
    current: Option<String>,
    previous: Option<String>,
    fade: f32,
}

impl Backdrop {
    pub fn paint(&mut self, r: &mut Renderer, ctx: &mut Ctx, url: Option<&str>) {
        use crate::core::config::BackdropStyle;
        let style = ctx.settings.backdrop;
        if style == BackdropStyle::Off {
            return;
        }
        let url = url.map(str::to_owned);
        if url != self.current {
            self.previous = self.current.take();
            self.current = url;
            self.fade = if style == BackdropStyle::Still {
                1.
            } else {
                0.
            };
        }
        let screen = Rect::new(0., 0., 1920., 1080.);
        const SHOWN: f32 = 0.4;
        let now = soft_art(ctx, self.current.as_deref());
        // Without fading, the old picture stays only until the new one has loaded.
        if style == BackdropStyle::Still && now.is_some() {
            self.previous = None;
        }
        if let Some(t) = soft_art(ctx, self.previous.as_deref()) {
            r.image(t, screen, 0., TEXT.alpha(SHOWN));
        }
        if let Some(t) = now {
            self.fade = (self.fade + 0.05).min(1.);
            r.image(t, screen, 0., TEXT.alpha(SHOWN * self.fade));
            if self.fade >= 1. {
                self.previous = None;
            }
            if self.fade < 1. {
                crate::ui::busy();
            }
        }
    }
}

/// A glass panel for pop-ups: the page's blurred glow seen through a dark tint, with a soft edge.
/// `alpha` fades the whole panel.
pub fn glass_panel(r: &mut Renderer, ctx: &mut Ctx, rect: Rect, radius: f32, alpha: f32) {
    let screen = Rect::new(0., 0., 1920., 1080.);
    r.rounded(rect, radius, BG.alpha(0.92 * alpha));
    if let Some(t) = soft_art(ctx, ambient().as_deref()) {
        r.image_part(t, screen, rect, radius, TEXT.alpha(0.55 * alpha));
    }
    r.rounded(rect, radius, BG.alpha(0.35 * alpha));
    r.gradient(
        rect,
        radius,
        TEXT.alpha(0.12 * alpha),
        TEXT.alpha(0.04 * alpha),
    );
    r.border(rect, radius, 2., TEXT.alpha(0.2 * alpha));
}

static AMBIENT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Remembers the art the dashboard last used, so the other pages can wear the same glow.
pub fn set_ambient(url: &str) {
    if let Ok(mut a) = AMBIENT.lock()
        && a.as_deref() != Some(url)
    {
        *a = Some(url.to_owned());
    }
}

pub fn ambient() -> Option<String> {
    AMBIENT.lock().ok().and_then(|a| a.clone())
}

/// A TMDB poster (Seerr, lookup results), through Seerr's image proxy when it has one.
pub fn public_poster(ctx: &mut Ctx, url: Option<&str>) -> Option<Texture> {
    let url = url?.to_owned();
    if !url.starts_with("https://image.tmdb.org/") {
        return ctx
            .images
            .get(ctx.jobs, &url.clone(), || Some(Source::Public(url)));
    }
    let proxy = ctx
        .configured(ServiceKind::Seerr)
        .then(|| ctx.config(ServiceKind::Seerr).clone());
    let key = crate::ui::images::tmdb_path(&url).unwrap_or_else(|| url.clone());
    ctx.images
        .get(ctx.jobs, &key, || Some(Source::Tmdb(url, proxy)))
}

/// A company or network logo, white, from TMDB.
pub fn public_logo(ctx: &mut Ctx, url: Option<&str>) -> Option<Texture> {
    let url = url?.to_owned();
    let proxy = ctx
        .configured(ServiceKind::Seerr)
        .then(|| ctx.config(ServiceKind::Seerr).clone());
    let key = format!("logo:{url}");
    ctx.images
        .get(ctx.jobs, &key, || Some(Source::TmdbLogo(url, proxy)))
}

/// The line under an Add page's heading. Lookups by ID (`tmdb:…`, `tvdb:…`, used when a title
/// is opened from a dashboard row) show the title found instead of the raw ID.
pub fn lookup_caption(term: &str, first: Option<&str>) -> String {
    let by_id = ["tmdb:", "tvdb:", "imdb:"]
        .iter()
        .any(|p| term.starts_with(p));
    match (by_id, first) {
        (true, Some(title)) => title.to_owned(),
        (true, None) => "Looking it up\u{2026}".to_owned(),
        (false, _) => format!("Results for \u{201c}{term}\u{201d}"),
    }
}

/// The card shown in place of a section whose service is not configured.
pub fn not_set_up(r: &mut Renderer, ctx: &Ctx, kind: ServiceKind, y: f32) {
    let rect = Rect::new(content().x, y, 900., 260.);
    let body = widgets::card(
        r,
        ctx.icons,
        rect,
        "settings-outline",
        kind.name(),
        &format!("Enable {}", kind.name()),
    );
    widgets::text(
        r,
        rect.x + 90.,
        body - 6.,
        &format!("Add your {} address and API key to use this.", kind.name()),
        BODY,
        Weight::Regular,
        MUTED,
    );
    widgets::button(
        r,
        ctx.icons,
        Rect::new(rect.x + 90., body + 50., 340., 70.),
        "settings-outline",
        "Go to settings",
        true,
    );
    crate::ui::hit(rect, crate::ui::zone::BUTTONS, 0);
}

pub fn not_set_up_key(key: Key) -> Action {
    match key {
        Key::Ok => Action::Go(Section::Settings),
        Key::Back | Key::Left => Action::FocusRail,
        _ => Action::None,
    }
}

/// Header with a title and a tab row. Focus is either on the tabs or in the content.
pub struct Tabs {
    pub labels: Vec<&'static str>,
    pub selected: usize,
    pub focused: bool,
    /// Tabs with nothing to focus below them (info pages, menu tabs): Down and OK keep focus
    /// on the tab row instead of moving it into content that cannot show it.
    pub inert: Vec<usize>,
}

pub enum TabEvent {
    /// The key was used by the tab row.
    Handled(Action),
    /// Selection changed.
    Changed,
    /// Pass the key to the content.
    Content,
}

impl Tabs {
    pub fn new(labels: &[&'static str]) -> Self {
        Self {
            labels: labels.to_vec(),
            selected: 0,
            focused: true,
            inert: Vec::new(),
        }
    }

    /// Marks tabs whose content has nothing to focus.
    pub fn with_inert(mut self, tabs: &[usize]) -> Self {
        self.inert = tabs.to_vec();
        self
    }

    pub fn key(&mut self, key: Key) -> TabEvent {
        if !self.focused {
            return match key {
                Key::Back => TabEvent::Handled(Action::FocusRail),
                _ => TabEvent::Content,
            };
        }
        match key {
            Key::Left if self.selected == 0 => TabEvent::Handled(Action::FocusRail),
            Key::Left => {
                self.selected -= 1;
                TabEvent::Changed
            }
            Key::Right if self.selected + 1 < self.labels.len() => {
                self.selected += 1;
                TabEvent::Changed
            }
            Key::Down | Key::Ok if self.inert.contains(&self.selected) => {
                TabEvent::Handled(Action::None)
            }
            Key::Down | Key::Ok => {
                self.focused = false;
                TabEvent::Handled(Action::None)
            }
            Key::Back => TabEvent::Handled(Action::FocusRail),
            Key::Up | Key::Right => TabEvent::Handled(Action::None),
            _ => TabEvent::Content,
        }
    }

    /// Title, optional right-hand summary and the tab row. Returns the content top.
    pub fn draw(&self, r: &mut Renderer, icons: &widgets::Icons, icon: &str, title: &str) -> f32 {
        widgets::app_heading(r, icons, content().x, TOP, icon, title);
        let labels: Vec<&str> = self.labels.to_vec();
        widgets::tabs(
            r,
            content().x,
            TOP + 96.,
            &labels,
            self.selected,
            self.focused,
        );
        TOP + 180.
    }
}

/// One entry of a poster grid.
pub struct Tile {
    pub title: String,
    pub subtitle: String,
    pub texture: Option<Texture>,
    pub badge: Option<(String, Color)>,
}

/// A scrolling grid of posters inside `area`. Returns how many columns fit.
pub fn poster_grid(
    r: &mut Renderer,
    ctx: &Ctx,
    area: Rect,
    tiles: &[Tile],
    focus: Option<usize>,
    scroll: &mut Scroll,
) -> usize {
    let gap = 36.;
    let columns = (((area.w + gap) / (POSTER_W + gap)).floor() as usize).max(1);
    let row_h = POSTER_H + 120.;
    if let Some(f) = focus {
        let row = (f / columns) as f32;
        scroll.follow(row * row_h, row * row_h + row_h, area.h);
    }
    scroll.step();
    r.push_clip(Rect::new(
        area.x - 12.,
        area.y - 12.,
        area.w + 24.,
        area.h + 12.,
    ));
    for (i, tile) in tiles.iter().enumerate() {
        let x = area.x + (i % columns) as f32 * (POSTER_W + gap);
        let y = area.y + (i / columns) as f32 * row_h - scroll.offset;
        if y + row_h < area.y - 20. || y > area.bottom() + 20. {
            continue;
        }
        widgets::poster(
            r,
            ctx.icons,
            Rect::new(x, y, POSTER_W, row_h),
            tile.texture,
            &tile.title,
            &tile.subtitle,
            focus == Some(i),
            tile.badge.as_ref().map(|(l, c)| (l.as_str(), *c)),
        );
        crate::ui::hit(
            Rect::new(x, y, POSTER_W, POSTER_W * 1.5),
            crate::ui::zone::CONTENT,
            i,
        );
    }
    r.pop_clip();
    columns
}

/// Which grid indices are on screen, so posters are only requested when visible.
pub fn visible_range(area: Rect, len: usize, scroll: &Scroll) -> std::ops::Range<usize> {
    let gap = 36.;
    let columns = (((area.w + gap) / (POSTER_W + gap)).floor() as usize).max(1);
    let row_h = POSTER_H + 120.;
    let first = ((scroll.offset / row_h).floor().max(0.) as usize) * columns;
    let rows = (area.h / row_h).ceil() as usize + 2;
    first.min(len)..(first + rows * columns).min(len)
}

pub const LIST_ROW: f32 = 112.;

/// Scrolling list helper: draws rows with `draw_row(r, rect, index, focused)`.
pub fn list(
    r: &mut Renderer,
    area: Rect,
    len: usize,
    focus: Option<usize>,
    scroll: &mut Scroll,
    row_h: f32,
    mut draw_row: impl FnMut(&mut Renderer, Rect, usize, bool),
) {
    if let Some(f) = focus {
        scroll.follow(f as f32 * row_h, (f + 1) as f32 * row_h, area.h);
    }
    scroll.step();
    r.push_clip(Rect::new(
        area.x - 12.,
        area.y - 12.,
        area.w + 24.,
        area.h + 12.,
    ));
    // The focused row goes last, so one that grows is drawn over its neighbours.
    for i in (0..len)
        .filter(|i| focus != Some(*i))
        .chain(focus.filter(|f| *f < len))
    {
        let y = area.y + i as f32 * row_h - scroll.offset;
        if y + row_h < area.y - 20. || y > area.bottom() + 20. {
            continue;
        }
        let rect = Rect::new(area.x, y, area.w, row_h - 14.);
        let focused = focus == Some(i);
        draw_row(r, rect, i, focused);
        crate::ui::hit(rect, crate::ui::zone::CONTENT, i);
    }
    r.pop_clip();
}

pub fn list_move(focus: usize, len: usize, key: Key) -> Option<usize> {
    if len == 0 {
        return None;
    }
    match key {
        Key::Up if focus > 0 => Some(focus - 1),
        Key::Down if focus + 1 < len => Some(focus + 1),
        Key::PageDown => Some((focus + 6).min(len - 1)),
        Key::PageUp => Some(focus.saturating_sub(6)),
        _ => None,
    }
}

pub fn draw_queue_row(r: &mut Renderer, ctx: &Ctx, rect: Rect, q: &QueueRecord, focused: bool) {
    widgets::row(r, rect, focused);
    let title = if q.media.is_empty() {
        &q.title
    } else {
        &q.media
    };
    widgets::fitted(
        r,
        rect.x + 28.,
        rect.y + 14.,
        title,
        BODY,
        Weight::Semibold,
        TEXT,
        rect.w - 420.,
    );
    let sub = if q.episode.is_empty() {
        q.title.clone()
    } else {
        q.episode.clone()
    };
    widgets::fitted(
        r,
        rect.x + 28.,
        rect.y + 50.,
        &sub,
        SMALL,
        Weight::Regular,
        MUTED,
        rect.w - 420.,
    );
    let color = if q.state == "importPending" || q.state == "importing" {
        BLUE
    } else if !q.messages.is_empty() || q.status == "warning" {
        ORANGE
    } else {
        ACCENT
    };
    widgets::progress(
        r,
        Rect::new(rect.x + 28., rect.bottom() - 18., rect.w - 56., 6.),
        q.progress(),
        color,
    );
    let right = rect.right() - 28.;
    let state = if q.status.is_empty() {
        "queued".to_owned()
    } else {
        q.status.clone()
    };
    widgets::text_right(
        r,
        right,
        rect.y + 14.,
        &format!("{:.0}% · {}", q.progress() * 100., state),
        SMALL,
        Weight::Semibold,
        color,
    );
    let detail = [
        q.quality.as_str(),
        &format::bytes(q.size),
        q.time_left.as_str(),
    ]
    .iter()
    .filter(|s| !s.is_empty())
    .copied()
    .collect::<Vec<_>>()
    .join(" · ");
    widgets::text_right(r, right, rect.y + 50., &detail, 19., Weight::Regular, MUTED);
    let _ = ctx;
}

pub fn draw_history_row(r: &mut Renderer, rect: Rect, h: &HistoryRecord, focused: bool) {
    widgets::row(r, rect, focused);
    let color = match h.event.as_str() {
        "downloadFolderImported" => ACCENT,
        "grabbed" => BLUE,
        "downloadFailed" => RED,
        _ => MUTED,
    };
    r.rounded(
        Rect::new(rect.x + 24., rect.y + 22., 8., rect.h - 44.),
        4.,
        color,
    );
    let title = if h.episode.is_empty() {
        h.media.clone()
    } else {
        format!("{} · {}", h.media, h.episode)
    };
    widgets::fitted(
        r,
        rect.x + 52.,
        rect.y + 14.,
        &title,
        BODY,
        Weight::Semibold,
        TEXT,
        rect.w - 420.,
    );
    widgets::fitted(
        r,
        rect.x + 52.,
        rect.y + 50.,
        &h.source,
        SMALL,
        Weight::Regular,
        MUTED,
        rect.w - 420.,
    );
    widgets::text_right(
        r,
        rect.right() - 28.,
        rect.y + 14.,
        h.event_label(),
        SMALL,
        Weight::Semibold,
        color,
    );
    let detail = format!("{} · {}", h.quality, format::ago(&h.date, format::now()));
    widgets::text_right(
        r,
        rect.right() - 28.,
        rect.y + 50.,
        detail.trim_start_matches(" · "),
        19.,
        Weight::Regular,
        MUTED,
    );
}

/// The *arr queue as a list with remove/blocklist actions.
#[derive(Default)]
pub struct ArrQueue {
    pub loader: Loader<Vec<QueueRecord>>,
    pub focus: usize,
    pub scroll: Scroll,
}

impl ArrQueue {
    pub fn update(&mut self, ctx: &mut Ctx, app: Arr) {
        self.loader.poll(ctx.jobs);
        if self.loader.due(ctx.jobs, ctx.time, 5.) {
            let config = ctx.config(arr_kind(app)).clone();
            self.loader
                .request(ctx.jobs, ctx.time, move |t| arr::queue(t, &config, app));
        }
    }

    pub fn key(&mut self, key: Key, ctx: &mut Ctx, app: Arr) -> Option<Action> {
        let items = self.loader.data.as_deref().unwrap_or(&[]);
        if let Some(next) = list_move(self.focus, items.len(), key) {
            self.focus = next;
            return Some(Action::None);
        }
        if key == Key::Ok
            && let Some(q) = items.get(self.focus)
        {
            let config = ctx.config(arr_kind(app)).clone();
            let id = q.id;
            let c2 = config.clone();
            let title = if q.media.is_empty() {
                q.title.clone()
            } else {
                q.media.clone()
            };
            return Some(Action::Push(Box::new(
                Menu::new(
                    title,
                    vec![
                        Item::new("Remove from queue", "trash-outline", move |ctx| {
                            ctx.jobs.action("Removed", move |t| {
                                arr::remove_queue(t, &config, app, id, false)
                            });
                            Action::None
                        }),
                        Item::new("Remove and blocklist", "close-circle-outline", move |ctx| {
                            ctx.jobs.action("Removed and blocklisted", move |t| {
                                arr::remove_queue(t, &c2, app, id, true)
                            });
                            Action::None
                        }),
                    ],
                )
                .subtitle(q.messages.join(" · ")),
            )));
        }
        None
    }

    pub fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx, area: Rect, focused: bool) {
        let items = self.loader.data.as_deref().unwrap_or(&[]);
        if widgets::status(
            r,
            ctx.icons,
            area.x,
            area.y,
            self.loader.loading(),
            self.loader.error.as_deref(),
            self.loader.data.is_some(),
        ) {
            return;
        }
        if items.is_empty() {
            widgets::empty(
                r,
                ctx.icons,
                area.x,
                area.y,
                "checkmark-circle-outline",
                "Nothing downloading",
            );
            return;
        }
        self.focus = self.focus.min(items.len() - 1);
        let focus = focused.then_some(self.focus);
        list(
            r,
            area,
            items.len(),
            focus,
            &mut self.scroll,
            LIST_ROW,
            |r, rect, i, f| {
                draw_queue_row(r, ctx, rect, &items[i], f);
            },
        );
    }
}

/// The *arr history list.
#[derive(Default)]
pub struct ArrHistory {
    pub loader: Loader<Vec<HistoryRecord>>,
    pub focus: usize,
    pub scroll: Scroll,
}

impl ArrHistory {
    pub fn update(&mut self, ctx: &mut Ctx, app: Arr) {
        self.loader.poll(ctx.jobs);
        if self.loader.due(ctx.jobs, ctx.time, 60.) {
            let config = ctx.config(arr_kind(app)).clone();
            self.loader.request(ctx.jobs, ctx.time, move |t| {
                arr::history(t, &config, app, 60)
            });
        }
    }

    pub fn key(&mut self, key: Key) -> Option<Action> {
        let len = self.loader.data.as_ref().map_or(0, Vec::len);
        list_move(self.focus, len, key).map(|next| {
            self.focus = next;
            Action::None
        })
    }

    pub fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx, area: Rect, focused: bool) {
        if widgets::status(
            r,
            ctx.icons,
            area.x,
            area.y,
            self.loader.loading(),
            self.loader.error.as_deref(),
            self.loader.data.is_some(),
        ) {
            return;
        }
        let items = self.loader.data.as_deref().unwrap_or(&[]);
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
        self.focus = self.focus.min(items.len() - 1);
        list(
            r,
            area,
            items.len(),
            focused.then_some(self.focus),
            &mut self.scroll,
            LIST_ROW,
            |r, rect, i, f| {
                draw_history_row(r, rect, &items[i], f);
            },
        );
    }
}

/// Interactive search: lists releases from the indexers and grabs the chosen one.
pub struct Releases {
    app: Arr,
    title: String,
    query: String,
    loader: Loader<Vec<Release>>,
    focus: usize,
    scroll: Scroll,
    started: bool,
}

impl Releases {
    pub fn new(app: Arr, title: impl Into<String>, query: impl Into<String>) -> Self {
        Self {
            app,
            title: title.into(),
            query: query.into(),
            loader: Loader::default(),
            focus: 0,
            scroll: Scroll::default(),
            started: false,
        }
    }
}

impl Screen for Releases {
    fn point(&mut self, hit: crate::ui::Hit, _ctx: &mut Ctx) -> bool {
        if hit.zone == crate::ui::zone::CONTENT {
            self.focus = hit.index;
            return true;
        }
        false
    }

    fn update(&mut self, ctx: &mut Ctx) {
        self.loader.poll(ctx.jobs);
        if !self.started {
            self.started = true;
            let config = ctx.config(arr_kind(self.app)).clone();
            let (app, query) = (self.app, self.query.clone());
            self.loader.request(ctx.jobs, ctx.time, move |t| {
                arr::releases(t, &config, app, &query)
            });
        }
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        let items = self.loader.data.as_deref().unwrap_or(&[]);
        if key == Key::Back {
            return Action::Pop;
        }
        if let Some(next) = list_move(self.focus, items.len(), key) {
            self.focus = next;
        } else if key == Key::Ok
            && let Some(release) = items.get(self.focus).cloned()
        {
            let config = ctx.config(arr_kind(self.app)).clone();
            let app = self.app;
            let warning = if release.rejected {
                format!("Rejected: {}", release.rejections.join(", "))
            } else {
                format!(
                    "{} · {} · {}",
                    release.quality,
                    format::bytes(release.size),
                    release.indexer
                )
            };
            return Action::Push(Box::new(
                Menu::confirm(release.title.clone(), "Download this release", move |ctx| {
                    ctx.jobs.action("Sent to the download client", move |t| {
                        arr::grab(t, &config, app, &release)
                    });
                    Action::None
                })
                .subtitle(warning),
            ));
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        widgets::heading(r, content().x, TOP, "Interactive search");
        widgets::fitted(
            r,
            content().x,
            TOP + 86.,
            &self.title,
            BODY,
            Weight::Regular,
            MUTED,
            1500.,
        );
        let area = Rect::new(content().x, 220., content().w, 1080. - 260.);
        if self.loader.loading() && self.loader.data.is_none() {
            widgets::text(
                r,
                area.x,
                area.y,
                "Searching your indexers… this can take a minute.",
                BODY,
                Weight::Regular,
                MUTED,
            );
            return;
        }
        if widgets::status(
            r,
            ctx.icons,
            area.x,
            area.y,
            false,
            self.loader.error.as_deref(),
            true,
        ) {
            return;
        }
        let items = self.loader.data.as_deref().unwrap_or(&[]);
        if items.is_empty() {
            widgets::empty(
                r,
                ctx.icons,
                area.x,
                area.y,
                "search-outline",
                "No releases found",
            );
            return;
        }
        let focus = self.focus.min(items.len() - 1);
        list(
            r,
            area,
            items.len(),
            Some(focus),
            &mut self.scroll,
            LIST_ROW,
            |r, rect, i, focused| {
                let release = &items[i];
                widgets::row(r, rect, focused);
                let color = if release.rejected { FAINT } else { TEXT };
                widgets::fitted(
                    r,
                    rect.x + 28.,
                    rect.y + 14.,
                    &release.title,
                    BODY,
                    Weight::Semibold,
                    color,
                    rect.w - 480.,
                );
                let detail = if release.rejected {
                    release.rejections.join(" · ")
                } else {
                    format!("{} · {}", release.indexer, release.protocol)
                };
                widgets::fitted(
                    r,
                    rect.x + 28.,
                    rect.y + 52.,
                    &detail,
                    SMALL,
                    Weight::Regular,
                    if release.rejected { ORANGE } else { MUTED },
                    rect.w - 480.,
                );
                widgets::text_right(
                    r,
                    rect.right() - 28.,
                    rect.y + 14.,
                    &format!("{} · {}", release.quality, format::bytes(release.size)),
                    SMALL,
                    Weight::Semibold,
                    if release.rejected { MUTED } else { ACCENT },
                );
                let age = match release.seeders {
                    Some(s) => format!("{s} seeders · {} d", release.age_days),
                    None => format!("{} days old", release.age_days),
                };
                widgets::text_right(
                    r,
                    rect.right() - 28.,
                    rect.y + 52.,
                    &age,
                    19.,
                    Weight::Regular,
                    MUTED,
                );
            },
        );
    }
}

impl Tabs {
    /// The pointer is over a tab: select it (and keep focus on the tab row).
    pub fn point(&mut self, hit: crate::ui::Hit) -> Option<usize> {
        if hit.zone != crate::ui::zone::TABS || self.labels.is_empty() {
            return None;
        }
        self.selected = hit.index.min(self.labels.len() - 1);
        self.focused = true;
        Some(self.selected)
    }
}

/// The history of one movie or series.
pub struct TitleHistory {
    app: Arr,
    id: i64,
    title: String,
    loader: Loader<Vec<HistoryRecord>>,
    focus: usize,
    scroll: Scroll,
}

impl TitleHistory {
    pub fn new(app: Arr, id: i64, title: String) -> Self {
        Self {
            app,
            id,
            title,
            loader: Loader::default(),
            focus: 0,
            scroll: Scroll::default(),
        }
    }
}

impl Screen for TitleHistory {
    fn update(&mut self, ctx: &mut Ctx) {
        self.loader.poll(ctx.jobs);
        if self.loader.due(ctx.jobs, ctx.time, 120.) {
            let (c, app, id, title) = (
                ctx.config(arr_kind(self.app)).clone(),
                self.app,
                self.id,
                self.title.clone(),
            );
            self.loader.request(ctx.jobs, ctx.time, move |t| {
                let mut records = arr::history_for(t, &c, app, id)?;
                for r in &mut records {
                    if r.media.is_empty() {
                        r.media = title.clone();
                    }
                }
                Ok(records)
            });
        }
    }

    fn point(&mut self, hit: crate::ui::Hit, _ctx: &mut Ctx) -> bool {
        if hit.zone == crate::ui::zone::CONTENT {
            self.focus = hit.index;
            return true;
        }
        false
    }

    fn key(&mut self, key: Key, _ctx: &mut Ctx) -> Action {
        if key == Key::Back {
            return Action::Pop;
        }
        let len = self.loader.data.as_ref().map_or(0, Vec::len);
        if let Some(next) = list_move(self.focus, len, key) {
            self.focus = next;
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        widgets::heading(r, content().x, TOP, "History");
        widgets::fitted(
            r,
            content().x,
            TOP + 86.,
            &self.title,
            BODY,
            Weight::Regular,
            MUTED,
            1500.,
        );
        let area = Rect::new(content().x, 220., content().w, 1080. - 250.);
        if widgets::status(
            r,
            ctx.icons,
            area.x,
            area.y,
            self.loader.loading(),
            self.loader.error.as_deref(),
            self.loader.data.is_some(),
        ) {
            return;
        }
        let items = self.loader.data.as_deref().unwrap_or(&[]);
        if items.is_empty() {
            widgets::empty(
                r,
                ctx.icons,
                area.x,
                area.y,
                "time-outline",
                "No history for this title",
            );
            return;
        }
        self.focus = self.focus.min(items.len() - 1);
        list(
            r,
            area,
            items.len(),
            Some(self.focus),
            &mut self.scroll,
            LIST_ROW,
            |r, rect, i, f| {
                draw_history_row(r, rect, &items[i], f);
            },
        );
    }
}

/// Server details for Radarr or Sonarr: version and host, disks, root folders and health.
#[derive(Default)]
pub struct ArrSystem {
    status: Loader<serde_json::Value>,
    disks: Loader<Vec<arr::Disk>>,
    roots: Loader<Vec<(String, f64)>>,
    health: Loader<Vec<arr::Health>>,
}

impl ArrSystem {
    pub fn update(&mut self, ctx: &mut Ctx, app: Arr) {
        let c = ctx.config(arr_kind(app)).clone();
        let jobs = &mut *ctx.jobs;
        self.status.poll(jobs);
        self.disks.poll(jobs);
        self.roots.poll(jobs);
        self.health.poll(jobs);
        let t = ctx.time;
        if self.status.due(jobs, t, 60.) {
            let c = c.clone();
            self.status.request(jobs, t, move |tr| {
                arr::get(tr, &c, app, "/api/v3/system/status")
            });
        }
        if self.disks.due(jobs, t, 120.) {
            let c = c.clone();
            self.disks
                .request(jobs, t, move |tr| arr::disk_space(tr, &c, app));
        }
        if self.roots.due(jobs, t, 120.) {
            let c = c.clone();
            self.roots.request(jobs, t, move |tr| {
                let json = arr::get(tr, &c, app, "/api/v3/rootfolder")?;
                Ok(json
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .map(|r| {
                                (
                                    crate::domain::api::s(r, "path"),
                                    crate::domain::api::f(r, "freeSpace"),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default())
            });
        }
        if self.health.due(jobs, t, 120.) {
            self.health
                .request(jobs, t, move |tr| arr::health(tr, &c, app));
        }
    }

    pub fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx, area: Rect, app: Arr) {
        use crate::domain::api::s;
        let col = (area.w - 24.) / 2.;
        let info = Rect::new(area.x, area.y, col, 380.);
        let status = self.status.data.clone().unwrap_or_default();
        let version = s(&status, "version");
        let title = if version.is_empty() {
            app.name().to_owned()
        } else {
            format!("{} {version}", app.name())
        };
        let body = widgets::card(r, ctx.icons, info, "server-outline", "Server", &title);
        let uptime = format::parse(&s(&status, "startTime")).map(|at| {
            let secs = (format::now() - at).whole_seconds().max(0);
            let (d, h, m) = (secs / 86_400, secs % 86_400 / 3600, secs % 3600 / 60);
            if d > 0 {
                format!("{d} d {h} h")
            } else {
                format!("{h} h {m} min")
            }
        });
        let os = format!("{} {}", s(&status, "osName"), s(&status, "osVersion"))
            .trim()
            .to_owned();
        let docker = status.get("isDocker").and_then(serde_json::Value::as_bool) == Some(true);
        let rows = [
            ("Branch", s(&status, "branch")),
            ("Running for", uptime.unwrap_or_default()),
            ("System", if docker { format!("{os} (Docker)") } else { os }),
            (
                "Runtime",
                format!(
                    "{} {}",
                    s(&status, "runtimeName"),
                    s(&status, "runtimeVersion")
                )
                .trim()
                .to_owned(),
            ),
            (
                "Database",
                format!(
                    "{} {}",
                    s(&status, "databaseType"),
                    s(&status, "databaseVersion")
                )
                .trim()
                .to_owned(),
            ),
        ];
        if self.status.data.is_some() {
            for (i, (label, value)) in rows.iter().enumerate() {
                let y = body - 6. + i as f32 * 46.;
                widgets::text(r, info.x + 30., y, label, SMALL, Weight::Regular, MUTED);
                let shown = if value.is_empty() {
                    "-"
                } else {
                    value.as_str()
                };
                widgets::fitted(
                    r,
                    info.x + 230.,
                    y,
                    shown,
                    SMALL,
                    Weight::Semibold,
                    TEXT,
                    info.w - 260.,
                );
            }
        }
        widgets::status(
            r,
            ctx.icons,
            info.x + 30.,
            body,
            self.status.loading(),
            self.status.error.as_deref(),
            self.status.data.is_some(),
        );

        let health = Rect::new(
            area.x,
            info.bottom() + 24.,
            col,
            area.bottom() - info.bottom() - 24.,
        );
        let issues = self.health.data.clone().unwrap_or_default();
        let title = if issues.is_empty() {
            "No problems found".to_owned()
        } else {
            format!("{} to look at", issues.len())
        };
        let body = widgets::card(r, ctx.icons, health, "warning-outline", "Health", &title);
        for (i, h) in issues.iter().take(5).enumerate() {
            let y = body - 6. + i as f32 * 50.;
            let color = if h.level == "error" { RED } else { ORANGE };
            r.rounded(Rect::new(health.x + 30., y + 9., 12., 12.), 6., color);
            widgets::fitted(
                r,
                health.x + 56.,
                y,
                &h.message,
                SMALL,
                Weight::Regular,
                TEXT,
                health.w - 86.,
            );
        }

        let disks = Rect::new(area.x + col + 24., area.y, col, area.h);
        let body = widgets::card(
            r,
            ctx.icons,
            disks,
            "server-outline",
            "Server",
            "Disk space",
        );
        let mut y = body - 6.;
        for d in self.disks.data.clone().unwrap_or_default().iter().take(7) {
            let used = 1. - d.free / d.total.max(1.);
            let color = if used > 0.9 {
                RED
            } else if used > 0.75 {
                ORANGE
            } else {
                ACCENT
            };
            widgets::fitted(
                r,
                disks.x + 30.,
                y,
                &d.path,
                SMALL,
                Weight::Regular,
                TEXT,
                disks.w - 320.,
            );
            let free = format!(
                "{} free of {}",
                format::bytes(d.free),
                format::bytes(d.total)
            );
            widgets::text_right(
                r,
                disks.right() - 30.,
                y,
                &free,
                19.,
                Weight::Semibold,
                MUTED,
            );
            widgets::progress(
                r,
                Rect::new(disks.x + 30., y + 34., disks.w - 60., 6.),
                used,
                color,
            );
            y += 62.;
        }
        let roots = self.roots.data.clone().unwrap_or_default();
        if !roots.is_empty() && y + 60. < disks.bottom() {
            widgets::text(
                r,
                disks.x + 30.,
                y + 10.,
                "Root folders",
                BODY,
                Weight::Semibold,
                TEXT,
            );
            y += 54.;
            let room = ((disks.bottom() - y - 20.) / 40.).max(0.) as usize;
            for (path, free) in roots.iter().take(room) {
                widgets::fitted(
                    r,
                    disks.x + 30.,
                    y,
                    path,
                    SMALL,
                    Weight::Regular,
                    MUTED,
                    disks.w - 260.,
                );
                let label = format!("{} free", format::bytes(*free));
                widgets::text_right(
                    r,
                    disks.right() - 30.,
                    y,
                    &label,
                    19.,
                    Weight::Regular,
                    MUTED,
                );
                y += 40.;
            }
        }
        widgets::status(
            r,
            ctx.icons,
            disks.x + 30.,
            body,
            self.disks.loading(),
            self.disks.error.as_deref(),
            self.disks.data.is_some(),
        );
    }
}

/// Width taken by the A-Z quick-jump column on the right of a library grid.
pub const JUMP_W: f32 = 56.;
const LETTERS: &[u8; 27] = b"#ABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// The quick-jump slot (0 = `#`, 1..=26 = A-Z) for a title.
pub fn jump_slot(title: &str) -> usize {
    match title.trim_start().chars().next() {
        Some(c) if c.is_ascii_alphabetic() => (c.to_ascii_uppercase() as u8 - b'A') as usize + 1,
        _ => 0,
    }
}

/// An A-Z column on the right of a library grid sorted by title. Right from the last column
/// enters it; Up/Down move the grid to the first title with that letter as you go; OK or
/// Left goes back to the grid.
#[derive(Default)]
pub struct LetterJump {
    pub active: bool,
    pub slot: usize,
}

impl LetterJump {
    /// The first index whose slot is at or after `slot` (titles are sorted).
    fn first(slot: usize, slots: &[usize]) -> Option<usize> {
        slots.iter().position(|s| *s >= slot)
    }

    /// Enters the column at the letter of the focused title.
    pub fn enter(&mut self, focus_slot: usize) {
        self.active = true;
        self.slot = focus_slot;
    }

    /// Handles a key while active. Returns the new grid focus when it moves.
    pub fn key(&mut self, key: Key, slots: &[usize]) -> Option<usize> {
        let present = |s: usize| slots.contains(&s);
        match key {
            Key::Up | Key::Down => {
                let mut s = self.slot as isize;
                let step = if key == Key::Up { -1 } else { 1 };
                loop {
                    s += step;
                    if !(0..27).contains(&s) {
                        return None;
                    }
                    if present(s as usize) {
                        break;
                    }
                }
                self.slot = s as usize;
                Self::first(self.slot, slots)
            }
            Key::Ok | Key::Left | Key::Back => {
                self.active = false;
                None
            }
            _ => None,
        }
    }

    /// The pointer moved onto letter `slot`.
    pub fn point(&mut self, slot: usize, slots: &[usize]) -> Option<usize> {
        self.active = true;
        self.slot = slot.min(26);
        Self::first(self.slot, slots)
    }

    pub fn draw(&self, r: &mut Renderer, area: Rect, slots: &[usize], current: usize) {
        let x = area.right() - JUMP_W;
        let step = (area.h / 27.).min(34.);
        let top = area.y + (area.h - step * 27.) / 2.;
        if self.active {
            r.rounded(Rect::new(x, top - 6., JUMP_W, step * 27. + 12.), 14., PANEL);
        }
        for (i, letter) in LETTERS.iter().enumerate() {
            let label = (*letter as char).to_string();
            let y = top + i as f32 * step;
            let here = i == if self.active { self.slot } else { current };
            let color = if here && self.active {
                BG
            } else if here {
                ACCENT
            } else if slots.contains(&i) {
                MUTED
            } else {
                FAINT
            };
            if here && self.active {
                r.rounded(Rect::new(x + 8., y, JUMP_W - 16., step), 8., FOCUS);
            }
            let w = r.measure(&label, SMALL, Weight::Semibold);
            widgets::text(
                r,
                x + (JUMP_W - w) / 2.,
                y + (step - SMALL) / 2. - 2.,
                &label,
                SMALL,
                Weight::Semibold,
                color,
            );
            crate::ui::hit(Rect::new(x, y, JUMP_W, step), crate::ui::zone::JUMP, i);
        }
    }
}

/// Two lines of the focused title's synopsis under a result grid.
pub fn synopsis(r: &mut Renderer, area: Rect, overview: &str) {
    let text = overview.trim();
    if text.is_empty() {
        return;
    }
    widgets::paragraph(
        r,
        area.x,
        area.y,
        text,
        BODY,
        MUTED.mix(TEXT, 0.4),
        area.w.min(1500.),
        2,
    );
}

#[cfg(test)]
mod jump_tests {
    use super::*;

    #[test]
    fn titles_map_to_letters() {
        assert_eq!(jump_slot("archivist"), 1);
        assert_eq!(jump_slot("Zoo"), 26);
        assert_eq!(jump_slot("12 Monkeys"), 0);
        assert_eq!(jump_slot(""), 0);
    }

    #[test]
    fn up_and_down_skip_missing_letters_and_move_the_grid() {
        // # A A C F
        let slots = [0, 1, 1, 3, 6];
        let mut jump = LetterJump::default();
        jump.enter(1);
        assert_eq!(jump.key(Key::Down, &slots), Some(3));
        assert_eq!(jump.slot, 3);
        assert_eq!(jump.key(Key::Down, &slots), Some(4));
        assert_eq!(jump.key(Key::Down, &slots), None, "nothing after F");
        assert_eq!(jump.slot, 6);
        assert_eq!(jump.key(Key::Up, &slots), Some(3));
        jump.key(Key::Left, &slots);
        assert!(!jump.active);
    }
}
