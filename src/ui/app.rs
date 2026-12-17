//! The app: navigation rail, sections, the screen stack, toasts, connection tests and the
//! phone companion.
use super::{
    Action, Ctx, Key, Screen,
    images::Images,
    jobs::{Jobs, Ticket},
    screens,
    theme::*,
    widgets::{self, Icons},
};
use crate::adapters::{
    companion::{Companion, Event},
    storage::Storage,
};
use crate::core::{
    config::{ServiceKind, Settings},
    http::Transport,
};
use crate::domain::connection::{self, ConnState};
use crate::graphics::renderer::{Rect, Renderer, Weight};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Dashboard,
    Calendar,
    Sabnzbd,
    Radarr,
    Sonarr,
    Seerr,
    Pihole,
    Nzbget,
    Qbittorrent,
    Prowlarr,
    Tautulli,
    Bazarr,
    Transmission,
    Deluge,
    UptimeKuma,
    Dashdot,
    Myspeed,
    Adguard,
    Sites,
    Settings,
}

impl Section {
    pub const ALL: [Self; 20] = [
        Self::Dashboard,
        Self::Calendar,
        Self::Sabnzbd,
        Self::Radarr,
        Self::Sonarr,
        Self::Seerr,
        Self::Pihole,
        Self::Nzbget,
        Self::Qbittorrent,
        Self::Prowlarr,
        Self::Tautulli,
        Self::Bazarr,
        Self::Transmission,
        Self::Deluge,
        Self::UptimeKuma,
        Self::Dashdot,
        Self::Myspeed,
        Self::Adguard,
        Self::Sites,
        Self::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Dashboard => "Dashboard",
            Self::Calendar => "Calendar",
            Self::Pihole => "Pi-hole",
            Self::Nzbget => "NZBGet",
            Self::Qbittorrent => "qBittorrent",
            Self::Prowlarr => "Prowlarr",
            Self::Tautulli => "Tautulli",
            Self::Bazarr => "Bazarr",
            Self::Transmission => "Transmission",
            Self::Deluge => "Deluge",
            Self::UptimeKuma => "Uptime Kuma",
            Self::Dashdot => "dashdot",
            Self::Myspeed => "MySpeed",
            Self::Adguard => "AdGuard Home",
            Self::Sites => "My sites",
            Self::Sabnzbd => "SABnzbd",
            Self::Radarr => "Radarr",
            Self::Sonarr => "Sonarr",
            Self::Seerr => "Seerr",
            Self::Settings => "Settings",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Dashboard => "home-outline",
            Self::Calendar => "calendar-outline",
            Self::Pihole => "shield-checkmark-outline",
            Self::Nzbget => "download-outline",
            Self::Qbittorrent => "swap-vertical-outline",
            Self::Prowlarr => "search-outline",
            Self::Tautulli => "eye-outline",
            Self::Bazarr => "chatbubble-ellipses-outline",
            Self::Transmission => "arrow-down-outline",
            Self::Deluge => "flash-outline",
            Self::UptimeKuma => "pulse-outline",
            Self::Dashdot => "server-outline",
            Self::Myspeed => "speedometer-outline",
            Self::Adguard => "shield-outline",
            Self::Sites => "globe-outline",
            Self::Sabnzbd => "cloud-download-outline",
            Self::Radarr => "film-outline",
            Self::Sonarr => "tv-outline",
            Self::Seerr => "sparkles-outline",
            Self::Settings => "settings-outline",
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    /// The service a screen belongs to, `None` for the built-in sections.
    pub fn service(self) -> Option<ServiceKind> {
        match self {
            Self::Sabnzbd => Some(ServiceKind::Sabnzbd),
            Self::Radarr => Some(ServiceKind::Radarr),
            Self::Sonarr => Some(ServiceKind::Sonarr),
            Self::Seerr => Some(ServiceKind::Seerr),
            Self::Pihole => Some(ServiceKind::Pihole),
            Self::Nzbget => Some(ServiceKind::Nzbget),
            Self::Qbittorrent => Some(ServiceKind::Qbittorrent),
            Self::Prowlarr => Some(ServiceKind::Prowlarr),
            Self::Tautulli => Some(ServiceKind::Tautulli),
            Self::Bazarr => Some(ServiceKind::Bazarr),
            Self::Transmission => Some(ServiceKind::Transmission),
            Self::Deluge => Some(ServiceKind::Deluge),
            Self::UptimeKuma => Some(ServiceKind::UptimeKuma),
            Self::Dashdot => Some(ServiceKind::Dashdot),
            Self::Myspeed => Some(ServiceKind::Myspeed),
            Self::Adguard => Some(ServiceKind::Adguard),
            _ => None,
        }
    }

    /// The menu entries: only services in use (see `Settings::in_use`), and My sites only
    /// once switched on.
    pub fn rail(settings: &Settings) -> Vec<Self> {
        Self::ALL
            .into_iter()
            .filter(|s| s.service().is_none_or(|k| settings.in_use(k)))
            .filter(|s| *s != Self::Sites || settings.sites_enabled)
            .collect()
    }
}

/// Spacing and tile size of the menu entries: they shrink when more apps are enabled.
fn rail_metrics(count: usize) -> (f32, f32) {
    let step = RAIL_STEP.min((1080. - RAIL_START - 20.) / count.max(1) as f32);
    (step, 72f32.min(step - 18.))
}

pub struct App {
    pub settings: Settings,
    storage: Option<Storage>,
    jobs: Jobs,
    images: Images,
    icons: Icons,
    sections: Vec<Option<Box<dyn Screen>>>,
    section: Section,
    rail: Option<usize>,
    stack: Vec<Box<dyn Screen>>,
    toasts: Vec<(String, f64)>,
    companion: Option<Companion>,
    /// The keyboard's typing-only phone page, separate from the setup page.
    typing: Option<Companion>,
    conn: [ConnState; ServiceKind::ALL.len()],
    tests: [Option<Ticket<ConnState>>; ServiceKind::ALL.len()],
    time: f64,
    exit_armed: f64,
    pub quit: bool,
}

impl App {
    pub fn new(
        settings: Settings,
        storage: Option<Storage>,
        transport: Arc<dyn Transport>,
        icons: Icons,
    ) -> Self {
        let mut app = Self {
            settings,
            storage,
            jobs: Jobs::new(transport),
            images: Images::default(),
            icons,
            sections: Section::ALL.iter().map(|_| None).collect(),
            section: Section::Dashboard,
            rail: None,
            stack: Vec::new(),
            toasts: Vec::new(),
            companion: None,
            typing: None,
            conn: std::array::from_fn(|_| ConnState::NotConfigured),
            tests: Default::default(),
            time: 0.,
            exit_armed: f64::NEG_INFINITY,
            quit: false,
        };
        for kind in ServiceKind::ALL {
            app.test(kind);
        }
        // Always open on the dashboard; with nothing set up it shows set-up cards that lead to
        // Settings.
        app
    }

    fn test(&mut self, kind: ServiceKind) {
        let config = self.settings.get(kind).clone();
        if !config.enabled {
            self.conn[kind.index()] = ConnState::NotConfigured;
            self.tests[kind.index()] = None;
            return;
        }
        self.conn[kind.index()] = ConnState::Testing;
        self.tests[kind.index()] =
            Some(self.jobs.spawn(move |t| connection::test(t, kind, &config)));
    }

    pub fn toast(&mut self, message: impl Into<String>) {
        self.toasts.push((message.into(), self.time));
    }

    fn save(&mut self, settings: Settings) {
        let changed: Vec<ServiceKind> = ServiceKind::ALL
            .into_iter()
            .filter(|k| settings.get(*k) != self.settings.get(*k))
            .collect();
        self.settings = settings;
        if let Some(storage) = &self.storage
            && let Err(error) = storage.save(&self.settings)
        {
            self.toast(format!("Could not save settings: {error}"));
        }
        if let Some(companion) = &self.companion {
            companion.update_snapshot(&self.settings);
        }
        self.images.retry_failed();
        self.jobs.epoch += 1;
        for kind in changed {
            self.test(kind);
        }
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::None => {}
            Action::Push(screen) => self.stack.push(screen),
            Action::Pop => {
                self.stack.pop();
            }
            Action::Toast(message) => self.toast(message),
            Action::SaveSettings(settings) => self.save(*settings),
            Action::FocusRail => {
                self.rail = Some(
                    Section::rail(&self.settings)
                        .iter()
                        .position(|s| *s == self.section)
                        .unwrap_or(0),
                )
            }
            Action::Go(section) => {
                self.stack.clear();
                self.section = section;
                self.rail = None;
            }
            Action::StartPhone => self.start_phone(),
            Action::StartTyping => self.start_typing(),
            Action::StopTyping => {
                if let Some(typing) = self.typing.take() {
                    typing.stop();
                }
            }
            Action::Test(kind) => self.test(kind),
            Action::Many(actions) => {
                for action in actions {
                    self.apply(action);
                }
            }
        }
    }

    fn start_typing(&mut self) {
        if self.typing.as_ref().is_some_and(Companion::running) {
            return;
        }
        match Companion::start_typing() {
            Ok(companion) => self.typing = Some(companion),
            Err(error) => self.toast(error),
        }
    }

    pub fn typing_url(&self) -> Option<&str> {
        self.typing
            .as_ref()
            .filter(|c| c.running())
            .map(|c| c.url.as_str())
    }

    fn start_phone(&mut self) {
        if self.companion.as_ref().is_some_and(Companion::running) {
            return;
        }
        match Companion::start(&self.settings) {
            Ok(companion) => self.companion = Some(companion),
            Err(error) => self.toast(error),
        }
    }

    pub fn phone_url(&self) -> Option<&str> {
        self.companion
            .as_ref()
            .filter(|c| c.running())
            .map(|c| c.url.as_str())
    }

    fn section_screen(&mut self) -> &mut Box<dyn Screen> {
        let index = self.section.index();
        let section = self.section;
        self.sections[index].get_or_insert_with(|| screens::make(section))
    }

    /// Runs `f` with the context and a screen: the top of the stack, or the current section.
    fn with_top<R>(&mut self, f: impl FnOnce(&mut dyn Screen, &mut Ctx) -> R) -> R {
        self.section_screen();
        let phone = self
            .companion
            .as_ref()
            .filter(|c| c.running())
            .map(|c| c.url.clone());
        let typing = self.typing_url().map(str::to_owned);
        let Self {
            settings,
            jobs,
            images,
            icons,
            conn,
            stack,
            sections,
            section,
            time,
            ..
        } = self;
        let mut ctx = Ctx {
            settings,
            jobs,
            images,
            icons,
            time: *time,
            phone: phone.as_deref(),
            typing: typing.as_deref(),
            conn,
        };
        let screen: &mut dyn Screen = match stack.last_mut() {
            Some(top) => top.as_mut(),
            None => sections[section.index()]
                .as_mut()
                .expect("section created")
                .as_mut(),
        };
        f(screen, &mut ctx)
    }

    /// The Magic Remote pointer moved to (x, y) in logical pixels: focus what is under it.
    pub fn pointer(&mut self, x: f32, y: f32) -> bool {
        let Some(hit) = super::hit_at(x, y) else {
            return false;
        };
        if hit.zone == super::zone::RAIL {
            if self.stack.is_empty() {
                self.rail = Some(hit.index);
            }
            return self.stack.is_empty();
        }
        if self.stack.is_empty() {
            self.rail = None;
        }
        self.with_top(|screen, ctx| screen.point(hit, ctx))
    }

    /// A pointer click: focus the target, then choose it.
    pub fn click(&mut self, x: f32, y: f32) {
        if self.pointer(x, y) {
            self.key(Key::Ok);
        }
    }

    pub fn key(&mut self, key: Key) {
        if self.stack.is_empty()
            && let Some(focus) = self.rail
        {
            match key {
                Key::Up => self.rail = Some(focus.saturating_sub(1)),
                Key::Down => {
                    let last = Section::rail(&self.settings).len() - 1;
                    self.rail = Some((focus + 1).min(last));
                }
                Key::Ok | Key::Right => {
                    let list = Section::rail(&self.settings);
                    self.section = list[focus.min(list.len() - 1)];
                    self.rail = None;
                }
                Key::Back => {
                    if self.section != Section::Dashboard {
                        self.section = Section::Dashboard;
                        self.rail = Some(0);
                    } else if self.time - self.exit_armed < 2.5 {
                        self.quit = true;
                    } else {
                        self.exit_armed = self.time;
                        self.toast("Press Back again to exit");
                    }
                }
                _ => {}
            }
            return;
        }
        let action = self.with_top(|screen, ctx| screen.key(key, ctx));
        self.apply(action);
    }

    /// Per-frame work before drawing. `dt` is seconds since the last frame.
    pub fn update(&mut self, dt: f64) {
        self.time += dt;
        self.jobs.poll();
        for message in std::mem::take(&mut self.jobs.toasts) {
            self.toast(message);
        }
        for kind in ServiceKind::ALL {
            let i = kind.index();
            if let Some(ticket) = &self.tests[i]
                && let Some(state) = self.jobs.take(ticket)
            {
                self.tests[i] = None;
                if let Some(companion) = &self.companion {
                    companion.set_result(
                        kind,
                        &state.label(),
                        matches!(state, ConnState::Connected { .. }),
                    );
                }
                self.conn[i] = state;
            }
        }
        if let Some(companion) = &self.companion {
            let events = companion.events();
            let mut settings = self.settings.clone();
            let mut saved = false;
            let mut typed = Vec::new();
            let mut refused: Vec<(ServiceKind, String)> = Vec::new();
            for event in events {
                match event {
                    Event::Patch(kind, mut patch) => {
                        if let Some(owner) = patch
                            .api_key
                            .as_deref()
                            .and_then(|key| settings.key_owner(kind, key))
                        {
                            patch.api_key = None;
                            let message = format!(
                                "That is the {} API key, not the {} one. Copy the key from {}.",
                                owner.name(),
                                kind.name(),
                                kind.name()
                            );
                            companion.set_result(kind, &message, false);
                            refused.push((kind, message));
                        }
                        patch.apply(settings.get_mut(kind));
                        saved = true;
                    }
                    // A refused key is not tested: the phone keeps showing why it was refused.
                    Event::Test(kind) if refused.iter().any(|(k, _)| *k == kind) => {}
                    Event::Test(kind) => {
                        // Applied after the save below, so the test uses the new values.
                        typed.push(Err(kind));
                    }
                    Event::Typed(text) => typed.push(Ok(text)),
                    Event::AddSite(site) => {
                        if settings.sites.len() < crate::core::config::MAX_SITES {
                            settings.sites.push(site);
                            saved = true;
                        }
                    }
                    Event::Accounts(tmdb, trakt) => {
                        if let Some(key) = tmdb {
                            settings.tmdb_key = key;
                        }
                        if let Some(id) = trakt {
                            settings.trakt_client_id = id;
                        }
                        saved = true;
                    }
                    Event::RemoveSite(index) => {
                        if index < settings.sites.len() {
                            settings.sites.remove(index);
                            saved = true;
                        }
                    }
                }
            }
            for (_, message) in refused {
                self.toast(message);
            }
            if saved {
                self.save(settings);
                self.toast("Settings updated from your phone");
            }
            for item in typed {
                match item {
                    Err(kind) => self.test(kind),
                    Ok(text) => {
                        let action = self.with_top(|screen, ctx| screen.typed(&text, ctx));
                        self.apply(action);
                    }
                }
            }
        }
        // Text from the keyboard's search page goes to the top screen, like the setup page's.
        let typed: Vec<String> = self
            .typing
            .as_ref()
            .map(|t| {
                t.events()
                    .into_iter()
                    .filter_map(|e| match e {
                        Event::Typed(text) => Some(text),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        for text in typed {
            let action = self.with_top(|screen, ctx| screen.typed(&text, ctx));
            self.apply(action);
        }
        // Keep the visible section fresh even under an overlay, plus the top screen.
        let section = self.section;
        self.section_screen();
        {
            let phone = self.phone_url().map(str::to_owned);
            let typing = self.typing_url().map(str::to_owned);
            let Self {
                settings,
                jobs,
                images,
                icons,
                conn,
                sections,
                time,
                stack,
                ..
            } = self;
            let mut ctx = Ctx {
                settings,
                jobs,
                images,
                icons,
                time: *time,
                phone: phone.as_deref(),
                typing: typing.as_deref(),
                conn,
            };
            if let Some(screen) = sections[section.index()].as_mut() {
                screen.update(&mut ctx);
            }
            if let Some(top) = stack.last_mut() {
                top.update(&mut ctx);
            }
        }
        self.toasts.retain(|(_, at)| self.time - at < 4.);
    }

    pub fn draw(&mut self, r: &mut Renderer) {
        self.images.frame(&mut self.jobs, r);
        self.section_screen();
        let phone = self.phone_url().map(str::to_owned);
        let typing = self.typing_url().map(str::to_owned);
        let section = self.section;
        let rail = self.rail;
        let Self {
            settings,
            jobs,
            images,
            icons,
            conn,
            sections,
            time,
            stack,
            toasts,
            ..
        } = self;
        let mut ctx = Ctx {
            settings,
            jobs,
            images,
            icons,
            time: *time,
            phone: phone.as_deref(),
            typing: typing.as_deref(),
            conn,
        };
        let first = stack.iter().rposition(|s| !s.overlay());
        let list = Section::rail(ctx.settings);
        draw_rail(r, &ctx, &list, section, rail, stack.is_empty());
        // Only the top screen keeps pointer targets, so each draw starts a fresh list.
        // Screens are drawn lifted; pop-ups (menus, keyboards) are centred and are not.
        let lift = |r: &mut Renderer, on: bool| {
            let dy = if on { -LIFT } else { 0. };
            r.set_offset_y(dy);
            super::set_hit_offset(dy);
        };
        if first.is_none()
            && let Some(screen) = sections[section.index()].as_mut()
        {
            super::clear_hits();
            lift(r, true);
            screen.draw(r, &mut ctx);
        }
        for screen in &mut stack[first.unwrap_or(0)..] {
            super::clear_hits();
            lift(r, !screen.overlay());
            screen.draw(r, &mut ctx);
        }
        lift(r, false);
        if rail.is_some() && stack.is_empty() {
            draw_rail_open(r, &ctx, &list, section, rail.unwrap_or(0));
        }
        if stack.is_empty() {
            let width = if rail.is_some() { RAIL_OPEN_W } else { RAIL_W };
            let (step, _) = rail_metrics(list.len());
            for i in 0..list.len() {
                super::hit(
                    Rect::new(0., RAIL_START - 8. + i as f32 * step, width, step),
                    super::zone::RAIL,
                    i,
                );
            }
        }
        if let Some((message, at)) = toasts.last() {
            let fade = ((4. - (*time - at)) as f32).clamp(0., 0.4) / 0.4;
            let w = r.measure(message, BODY, Weight::Semibold) + 64.;
            let rect = Rect::new((1920. - w) / 2., 960., w, 64.);
            r.rounded(rect, 32., PANEL_HI.alpha(fade));
            widgets::text(
                r,
                rect.x + 32.,
                rect.y + 17.,
                message,
                BODY,
                Weight::Semibold,
                TEXT.alpha(fade),
            );
        }
    }

    #[cfg(test)]
    pub fn top_is_overlay(&self) -> bool {
        self.stack.last().is_some_and(|s| s.overlay())
    }

    #[cfg(test)]
    pub fn depth(&self) -> usize {
        self.stack.len()
    }

    #[cfg(test)]
    pub fn current(&self) -> (Section, Option<usize>) {
        (self.section, self.rail)
    }
}

const RAIL_START: f32 = 136.;
const RAIL_STEP: f32 = 93.;

fn draw_rail(
    r: &mut Renderer,
    ctx: &Ctx,
    list: &[Section],
    section: Section,
    rail: Option<usize>,
    active: bool,
) {
    let (step, size) = rail_metrics(list.len());
    r.fill(Rect::new(0., 0., RAIL_W, 1080.), RAIL);
    ctx.icons
        .draw(r, "app", Rect::new(30., 44., 60., 60.), TEXT);
    let start = RAIL_START;
    for (i, s) in list.iter().enumerate() {
        let y = start + i as f32 * step;
        let selected = *s == section;
        let focused = active && rail == Some(i);
        let tile = Rect::new(24., y, size, size);
        if selected {
            r.rounded(tile, 20., PANEL_HI);
        }
        if focused {
            widgets::focus_ring(r, tile, 20.);
        }
        let color = if selected || focused { TEXT } else { MUTED };
        ctx.icons.draw(r, s.icon(), tile.inset(size / 4.), color);
        if selected {
            r.rounded(Rect::new(0., y + size / 4.5, 5., size * 0.55), 2.5, ACCENT);
        }
    }
}

/// The expanded rail with labels, shown while it has focus.
fn draw_rail_open(r: &mut Renderer, ctx: &Ctx, list: &[Section], section: Section, focus: usize) {
    let (step, size) = rail_metrics(list.len());
    // A shade beside the open menu that fades out, so no hard-edged box is left over the screen.
    const FADE: f32 = 260.;
    const STRIPS: usize = 26;
    for i in 0..STRIPS {
        let t = i as f32 / STRIPS as f32;
        let a = 0.92 * (1. - t) * (1. - t);
        r.fill(
            Rect::new(
                RAIL_OPEN_W + t * FADE,
                0.,
                FADE / STRIPS as f32 + 0.5,
                1080.,
            ),
            BG.alpha(a),
        );
    }
    r.fill(Rect::new(0., 0., RAIL_OPEN_W, 1080.), RAIL);
    widgets::text(r, 40., 56., "BrewDash", H2, Weight::Semibold, TEXT);
    let start = RAIL_START;
    for (i, s) in list.iter().enumerate() {
        let y = start + i as f32 * step;
        let row = Rect::new(20., y, RAIL_OPEN_W - 40., size);
        let focused = i == focus;
        if focused {
            r.rounded(row, 20., TEXT);
        } else if *s == section {
            r.rounded(row, 20., PANEL_HI);
        }
        let color = if focused { BG } else { TEXT };
        ctx.icons.draw(
            r,
            s.icon(),
            Rect::new(row.x + 20., row.y + (size - 40.) / 2., 40., 40.),
            color,
        );
        widgets::text(
            r,
            row.x + 80.,
            row.y + (size - 32.) / 2.,
            s.label(),
            BODY,
            Weight::Semibold,
            color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::fake::Fake;

    fn app() -> App {
        App::new(
            Settings::default(),
            None,
            Arc::new(Fake::new()),
            Icons::empty(),
        )
    }

    #[test]
    fn opens_on_the_dashboard_and_navigates_the_rail() {
        let mut app = app();
        assert_eq!(app.current(), (Section::Dashboard, None));
        app.apply(Action::Go(Section::Settings));
        app.key(Key::Back);
        assert_eq!(
            app.current().1,
            Some(7),
            "Back from a section focuses the rail (My sites is off by default)"
        );
        app.key(Key::Up);
        app.key(Key::Up);
        app.key(Key::Ok);
        assert_eq!(app.current(), (Section::Seerr, None));
        app.key(Key::Back);
        app.key(Key::Back);
        assert_eq!(app.current(), (Section::Dashboard, Some(0)));
        app.key(Key::Back);
        assert!(!app.quit, "first Back at the root only warns");
        app.key(Key::Back);
        assert!(app.quit);
    }

    #[test]
    fn settings_opens_the_about_page_beside_phone_setup() {
        let mut app = app();
        app.apply(Action::Go(Section::Settings));
        for _ in 0..7 {
            app.key(Key::Down);
        }
        app.key(Key::Right);
        app.key(Key::Ok);
        assert_eq!(app.depth(), 1, "About opens over Settings");
        app.key(Key::Back);
        assert_eq!(app.depth(), 0);
        assert_eq!(app.current(), (Section::Settings, None));
    }

    #[test]
    fn enabled_extra_apps_join_the_settings_list() {
        let mut app = app();
        app.settings.nzbget.enabled = true;
        app.settings.deluge.enabled = true;
        app.apply(Action::Go(Section::Settings));
        // Five core services, NZBGet, Deluge, Online lists, More services, phone: ten rows.
        for _ in 0..9 {
            app.key(Key::Down);
        }
        app.key(Key::Right);
        app.key(Key::Ok);
        assert_eq!(app.depth(), 1, "About is still Right of the phone button");
        app.key(Key::Back);
        for _ in 0..4 {
            app.key(Key::Up);
        }
        app.key(Key::Ok);
        assert_eq!(app.depth(), 1, "the sixth row opens an app's settings");
        app.key(Key::Back);
        assert_eq!(app.depth(), 0);
    }

    #[test]
    fn about_opens_the_licence_list_and_a_licence_text() {
        let mut app = app();
        app.apply(Action::Go(Section::Settings));
        for _ in 0..7 {
            app.key(Key::Down);
        }
        app.key(Key::Right);
        app.key(Key::Ok);
        app.key(Key::Ok);
        assert_eq!(app.depth(), 2, "the licence list opens over About");
        app.key(Key::Down);
        app.key(Key::Ok);
        assert_eq!(app.depth(), 3, "a licence text opens over the list");
        app.key(Key::Down);
        app.key(Key::PageDown);
        app.key(Key::Back);
        app.key(Key::Back);
        assert_eq!(app.depth(), 1, "Back returns to About");
        app.key(Key::Left);
        assert_eq!(app.depth(), 0);
    }

    #[test]
    fn an_app_joins_the_rail_only_once_it_is_enabled() {
        let mut app = app();
        assert!(!Section::rail(&app.settings).contains(&Section::Nzbget));
        app.settings.nzbget.enabled = true;
        let list = Section::rail(&app.settings);
        assert!(list.contains(&Section::Nzbget));
        assert_eq!(list.last(), Some(&Section::Settings));
        app.apply(Action::Go(Section::Nzbget));
        app.apply(Action::FocusRail);
        assert_eq!(
            app.current().1,
            list.iter().position(|s| *s == Section::Nzbget)
        );
    }

    #[test]
    fn the_pointer_focuses_and_clicks_rail_items() {
        let mut app = app();
        crate::ui::clear_hits();
        crate::ui::hit(Rect::new(0., 300., 120., 110.), crate::ui::zone::RAIL, 3);
        assert!(app.pointer(50., 350.));
        assert_eq!(app.current().1, Some(3));
        app.click(50., 350.);
        assert_eq!(app.current(), (Section::Radarr, None));
        assert!(!app.pointer(1000., 10.), "nothing under the pointer");
    }

    #[test]
    fn every_section_handles_keys_without_services() {
        let mut app = app();
        for section in Section::ALL {
            app.apply(Action::Go(section));
            for key in [
                Key::Down,
                Key::Right,
                Key::Ok,
                Key::Menu,
                Key::Up,
                Key::Left,
                Key::Back,
            ] {
                app.key(key);
                app.update(0.016);
                while app.depth() > 0 {
                    app.key(Key::Back);
                }
                app.apply(Action::Go(section));
            }
        }
    }
}
