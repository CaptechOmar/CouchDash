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
    config::{SERVICE_COUNT, ServiceKind, Settings},
    http::Transport,
};
use crate::domain::connection::{self, ConnState};
use crate::graphics::renderer::{Color, Rect, Renderer, Weight};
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
    Adguard,
    Myspeed,
    Dashdot,
    Qbittorrent,
    Sites,
    Settings,
}

impl Section {
    pub const ALL: [Self; 13] = [
        Self::Dashboard,
        Self::Calendar,
        Self::Sabnzbd,
        Self::Dashdot,
        Self::Adguard,
        Self::Myspeed,
        Self::Seerr,
        Self::Radarr,
        Self::Sonarr,
        Self::Qbittorrent,
        Self::Pihole,
        Self::Sites,
        Self::Settings,
    ];

    /// The service of a section that only appears in the side menu once that service is
    /// enabled.
    pub fn optional_service(self) -> Option<ServiceKind> {
        match self {
            Self::Sabnzbd => Some(ServiceKind::Sabnzbd),
            Self::Radarr => Some(ServiceKind::Radarr),
            Self::Sonarr => Some(ServiceKind::Sonarr),
            Self::Seerr => Some(ServiceKind::Seerr),
            Self::Pihole => Some(ServiceKind::Pihole),
            Self::Adguard => Some(ServiceKind::Adguard),
            Self::Myspeed => Some(ServiceKind::Myspeed),
            Self::Dashdot => Some(ServiceKind::Dashdot),
            Self::Qbittorrent => Some(ServiceKind::Qbittorrent),
            _ => None,
        }
    }

    /// The sections shown in the side menu for these settings.
    pub fn visible(settings: &Settings) -> Vec<Self> {
        Self::ALL
            .into_iter()
            .filter(|s| s.optional_service().is_none_or(|k| settings.get(k).enabled))
            // My sites has no page of its own to set up: it appears once a site is added
            // (Settings > My sites).
            .filter(|s| *s != Self::Sites || !settings.sites.is_empty())
            .collect()
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dashboard => "Dashboard",
            Self::Calendar => "Calendar",
            Self::Pihole => "Pi-hole",
            Self::Adguard => "AdGuard Home",
            Self::Myspeed => "MySpeed",
            Self::Dashdot => "dashdot",
            Self::Qbittorrent => "qBittorrent",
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
            Self::Dashboard => "app",
            Self::Calendar => "nav-calendar",
            Self::Pihole => "shield-outline",
            Self::Adguard => "shield-checkmark-outline",
            Self::Myspeed => "nav-myspeed",
            Self::Dashdot => "nav-dashdot",
            Self::Qbittorrent => "nav-qbittorrent",
            Self::Sites => "globe-outline",
            Self::Sabnzbd => "cloud-download-outline",
            Self::Radarr => "film-outline",
            Self::Sonarr => "tv-outline",
            Self::Seerr => "seerr",
            Self::Settings => "settings-outline",
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
}

/// Where each side menu entry goes: the spacing shrinks when many services are enabled so the
/// list always fits the screen. Returns (step between entries, tile size).
/// Where the first entry sits. The floating menu is only as tall as its entries and is centred on
/// the screen; the docked one starts near the top.
fn rail_start(count: usize, floating: bool) -> f32 {
    if !floating {
        return RAIL_START;
    }
    let (step, size) = rail_metrics(count);
    let height = 2. * (RAIL_START - FLOAT_PAD) + (count.max(1) - 1) as f32 * step + size;
    ((1080. - height) / 2.).max(FLOAT_PAD) + RAIL_START - FLOAT_PAD
}

fn rail_metrics(count: usize) -> (f32, f32) {
    let step = RAIL_STEP.min((1080. - RAIL_START - 30.) / count.max(1) as f32);
    (step, (step - 21.).clamp(48., 72.))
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
    conn: [ConnState; SERVICE_COUNT],
    tests: [Option<Ticket<ConnState>>; SERVICE_COUNT],
    time: f64,
    /// Seconds the last frame took, for animations.
    frame: f64,
    /// Where the side menu's highlight is, as a (fractional) entry number, while it glides.
    rail_pos: Option<f32>,
    /// How far the side menu has widened, 0 (icons only) to 1 (with labels).
    rail_open: Option<f32>,
    exit_armed: f64,
    /// The dashboard's blurred art, kept as the glow behind the other pages.
    ambient: super::screens::common::Backdrop,
    /// Frame timing for the optional counter.
    meter: FrameMeter,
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
            conn: std::array::from_fn(|_| ConnState::NotConfigured),
            tests: Default::default(),
            time: 0.,
            frame: 0.,
            rail_pos: None,
            rail_open: None,
            exit_armed: f64::NEG_INFINITY,
            ambient: Default::default(),
            meter: FrameMeter::default(),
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
                let items = Section::visible(&self.settings);
                self.rail = Some(items.iter().position(|s| *s == self.section).unwrap_or(0));
            }
            Action::Go(section) => {
                self.stack.clear();
                self.section = section;
                self.rail = None;
            }
            Action::StartPhone => self.start_phone(),
            Action::Test(kind) => self.test(kind),
            Action::Many(actions) => {
                for action in actions {
                    self.apply(action);
                }
            }
        }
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
        if let Some(focus) = self.rail {
            let items = Section::visible(&self.settings);
            // Opened from a page on top of a section (a movie, an artist): choosing another
            // section leaves that page, while Right or Back just return to it.
            let covered = !self.stack.is_empty();
            match key {
                Key::Up => self.rail = Some(focus.saturating_sub(1)),
                Key::Down => self.rail = Some((focus + 1).min(items.len() - 1)),
                Key::Ok | Key::Right => {
                    let chosen = items[focus.min(items.len() - 1)];
                    if covered && (key == Key::Right || chosen == self.section) {
                        self.rail = None;
                        return;
                    }
                    self.stack.clear();
                    self.section = chosen;
                    self.rail = None;
                }
                Key::Back if covered => self.rail = None,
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
        self.frame = dt;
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
        // Keep the visible section fresh even under an overlay, plus the top screen.
        let section = self.section;
        self.section_screen();
        {
            let phone = self.phone_url().map(str::to_owned);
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
            frame,
            rail_pos,
            rail_open,
            ambient,
            meter,
            ..
        } = self;
        let mut ctx = Ctx {
            settings,
            jobs,
            images,
            icons,
            time: *time,
            phone: phone.as_deref(),
            conn,
        };
        let first = stack.iter().rposition(|s| !s.overlay());
        // Every page but the dashboard (which paints its own) gets the dashboard's glow.
        if first.is_some() || section != Section::Dashboard {
            let url = super::screens::common::ambient();
            ambient.paint(r, &mut ctx, url.as_deref());
        }
        let items = Section::visible(ctx.settings);
        // The highlight glides to the focused entry (or rests on the current section).
        let goal = rail
            .or_else(|| items.iter().position(|s| *s == section))
            .unwrap_or(0) as f32;
        let at = match *rail_pos {
            Some(at) => at + (goal - at) * (1. - (-frame.clamp(0., 0.1) * 24.).exp() as f32),
            None => goal,
        };
        *rail_pos = Some(if (goal - at).abs() < 0.002 { goal } else { at });
        // The side menu widens while it has focus, and the page shrinks to make room.
        let wide = if rail.is_some() { 1. } else { 0. };
        let open = match *rail_open {
            Some(open) => open + (wide - open) * (1. - (-frame.clamp(0., 0.1) * 16.).exp() as f32),
            None => wide,
        };
        let open = if (wide - open).abs() < 0.003 {
            wide
        } else {
            open
        };
        *rail_open = Some(open);
        let width = RAIL_W + (RAIL_OPEN_W - RAIL_W) * open;
        super::theme::set_rail_extra(width - RAIL_W);
        super::theme::set_graph_smooth(
            ctx.settings.graph_style == crate::core::config::GraphStyle::Smooth,
        );
        let floating = ctx.settings.sidebar_style == crate::core::config::SidebarStyle::Floating;
        if !stack.is_empty() && rail.is_none() {
            draw_rail(r, &ctx, &items, section, at, open, floating);
        }
        // Only the top screen keeps pointer targets, so each draw starts a fresh list.
        if first.is_none()
            && let Some(screen) = sections[section.index()].as_mut()
        {
            super::clear_hits();
            screen.draw(r, &mut ctx);
        }
        if stack.is_empty() {
            draw_rail(r, &ctx, &items, section, at, open, floating);
        }
        for screen in &mut stack[first.unwrap_or(0)..] {
            super::clear_hits();
            screen.draw(r, &mut ctx);
        }
        if !stack.is_empty() && rail.is_some() {
            draw_rail(r, &ctx, &items, section, at, open, floating);
        }
        if stack.is_empty() {
            let (step, _) = rail_metrics(items.len());
            for i in 0..items.len() {
                super::hit(
                    Rect::new(
                        0.,
                        rail_start(items.len(), floating) - 8. + i as f32 * step,
                        width,
                        step,
                    ),
                    super::zone::RAIL,
                    i,
                );
            }
        }
        if let Some((message, at)) = toasts.last() {
            let fade = ((4. - (*time - at)) as f32).clamp(0., 0.4) / 0.4;
            let w = r.measure(message, BODY, Weight::Semibold) + 64.;
            let rect = Rect::new((1920. - w) / 2., 960., w, 64.);
            super::screens::common::glass_panel(r, &mut ctx, rect, BUTTON_RADIUS, fade);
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
        meter.tick();
        if settings.show_fps {
            meter.draw(r);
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

const RAIL_START: f32 = 30.;
const RAIL_STEP: f32 = 93.;

/// The side menu. `open` is 0 for the narrow icon strip and 1 for the wide one with labels; in
/// between, the strip is growing or shrinking and the labels fade in.
/// Gap between the floating menu and the screen edge.
const FLOAT_PAD: f32 = 14.;

fn draw_rail(
    r: &mut Renderer,
    ctx: &Ctx,
    items: &[Section],
    section: Section,
    at: f32,
    open: f32,
    floating: bool,
) {
    let lerp = |closed: f32, wide: f32| closed + (wide - closed) * open;
    let width = lerp(RAIL_W, RAIL_OPEN_W);
    // The floating menu is a rounded panel inside the screen edges, with a thin outline.
    let edge = if floating { FLOAT_PAD } else { 0. };
    // Frosted glass: the page behind (blurred art on the dashboard) shows through a darkened,
    // lightly tinted panel with a faint edge.
    let (step, size) = rail_metrics(items.len());
    let start = rail_start(items.len(), floating);
    if floating {
        // Only as tall as its entries.
        let pad = RAIL_START - FLOAT_PAD;
        let height =
            (2. * pad + (items.len().max(1) - 1) as f32 * step + size).min(1080. - 2. * edge);
        let panel = Rect::new(edge, start - pad, width - 2. * edge, height);
        widgets::glass(r, panel, 28., 0.5, 0.1, 0.03);
        r.border(panel, 28., 2., TEXT.alpha(0.16));
    } else {
        let panel = Rect::new(0., 0., width, 1080.);
        r.fill(panel, BG.alpha(0.55));
        r.gradient(panel, 0., TEXT.alpha(0.08), TEXT.alpha(0.03));
        r.fill(Rect::new(width - 1.5, 0., 1.5, 1080.), TEXT.alpha(0.12));
    }
    let fade = ((open - 0.4) / 0.6).clamp(0., 1.);
    // A little more room at the sides of the entries when the floating menu is open.
    let side = if floating { 26. } else { 20. };
    let (row_x, row_w) = (
        lerp((RAIL_W - size) / 2., side),
        lerp(size, RAIL_OPEN_W - 2. * side),
    );
    let icon = lerp(size / 2., (size * 0.55).round());
    if let Some(i) = items.iter().position(|s| *s == section) {
        let y = start + i as f32 * step;
        r.rounded(
            Rect::new(row_x, y, row_w, size),
            size * 0.28,
            TEXT.alpha(0.13),
        );
        r.rounded(
            Rect::new(edge + 2., y + size * 0.22, 5., size * 0.56),
            2.5,
            ACCENT,
        );
    }
    // The white highlight glides between entries while the menu has focus.
    if open > 0.001 {
        let y = start + at * step;
        r.rounded(
            Rect::new(row_x, y, row_w, size),
            size * 0.28,
            TEXT.alpha(open),
        );
    }
    let nearest = at.round() as usize;
    for (i, s) in items.iter().enumerate() {
        let y = start + i as f32 * step;
        let focused = open > 0.5 && i == nearest;
        let color = if focused {
            BG
        } else if *s == section {
            TEXT
        } else {
            MUTED.mix(TEXT, open)
        };
        // The app logo is drawn larger than the other icons, within the same entry height.
        let big = if *s == Section::Dashboard { 1.4 } else { 1. };
        let logo = icon * big;
        let cx = lerp((RAIL_W - size / 2.) / 2., side + 20.) + icon / 2.;
        ctx.icons.draw_centred(
            r,
            s.icon(),
            Rect::new(cx - logo / 2., y + (size - logo) / 2. - 2., logo, logo),
            color,
        );
        if fade > 0. {
            widgets::text(
                r,
                side + 80.,
                y + (size - BODY) / 2. - 4.,
                s.label(),
                BODY,
                Weight::Semibold,
                color.alpha(fade),
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::fake::Fake;

    fn app() -> App {
        let mut settings = Settings::default();
        for kind in ServiceKind::ALL {
            settings.get_mut(kind).enabled = true;
        }
        settings.sites.push(crate::core::config::Site {
            name: "Router".into(),
            url: "http://192.168.1.1".into(),
        });
        App::new(settings, None, Arc::new(Fake::new()), Icons::empty())
    }

    #[test]
    fn opens_on_the_dashboard_and_navigates_the_rail() {
        let mut app = app();
        assert_eq!(app.current(), (Section::Dashboard, None));
        app.apply(Action::Go(Section::Settings));
        app.key(Key::Back);
        assert_eq!(
            app.current().1,
            Some(12),
            "Back from a section focuses the rail"
        );
        for _ in 0..6 {
            app.key(Key::Up);
        }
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
        for _ in 0..6 {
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
    fn the_rail_opens_over_a_page_and_leaves_it_only_when_a_section_is_chosen() {
        let mut app = app();
        app.apply(Action::Go(Section::Settings));
        for _ in 0..6 {
            app.key(Key::Down);
        }
        app.key(Key::Right);
        app.key(Key::Ok);
        assert_eq!(app.depth(), 1);
        app.apply(Action::FocusRail);
        assert_eq!(app.current().1, Some(12));
        app.key(Key::Back);
        assert_eq!(
            (app.depth(), app.current().1),
            (1, None),
            "Back returns to the page"
        );
        app.apply(Action::FocusRail);
        app.key(Key::Right);
        assert_eq!(
            (app.depth(), app.current().1),
            (1, None),
            "Right returns too"
        );
        app.apply(Action::FocusRail);
        app.key(Key::Up);
        app.key(Key::Ok);
        assert_eq!(app.depth(), 0, "choosing a section leaves the page");
        assert_eq!(app.current(), (Section::Sites, None));
    }

    #[test]
    fn the_pointer_focuses_and_clicks_rail_items() {
        let mut app = app();
        crate::ui::clear_hits();
        crate::ui::hit(Rect::new(0., 300., 120., 110.), crate::ui::zone::RAIL, 4);
        assert!(app.pointer(50., 350.));
        assert_eq!(app.current().1, Some(4));
        app.click(50., 350.);
        assert_eq!(app.current(), (Section::Adguard, None));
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

/// Counts how fast frames are drawn while the screen is moving, for the "Frame rate" option.
#[derive(Default)]
struct FrameMeter {
    last: Option<std::time::Instant>,
    since: Option<std::time::Instant>,
    frames: u32,
    worst: f32,
    prep: f32,
    swap: f32,
    text: String,
}

impl FrameMeter {
    fn tick(&mut self) {
        let now = std::time::Instant::now();
        let gap = self
            .last
            .map_or(f32::MAX, |t| now.duration_since(t).as_secs_f32());
        self.last = Some(now);
        // The app sleeps when nothing moves, so a long gap is rest, not a slow frame.
        if gap > 0.25 {
            self.since = Some(now);
            self.frames = 0;
            self.worst = 0.;
            return;
        }
        let since = *self.since.get_or_insert(now);
        self.frames += 1;
        self.worst = self.worst.max(gap);
        let ms = |counter: &std::sync::atomic::AtomicU32| {
            counter.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1000.
        };
        self.prep = self.prep.max(ms(&super::FRAME_PREP_US));
        self.swap = self.swap.max(ms(&super::FRAME_SWAP_US));
        let elapsed = now.duration_since(since).as_secs_f32();
        if elapsed >= 0.5 {
            self.text = format!(
                "{:.0} fps   worst {:.0} ms   prepare {:.0}   swap {:.0}",
                self.frames as f32 / elapsed,
                self.worst * 1000.,
                self.prep,
                self.swap
            );
            self.prep = 0.;
            self.swap = 0.;
            self.since = Some(now);
            self.frames = 0;
            self.worst = 0.;
        }
    }

    fn draw(&self, r: &mut Renderer) {
        let text = if self.text.is_empty() {
            "Frame rate shows while the screen moves"
        } else {
            &self.text
        };
        let w = r.measure(text, SMALL, Weight::Semibold) + 36.;
        let pill = Rect::new(1920. - w - 24., 20., w, 48.);
        r.rounded(pill, 24., Color::rgb(0x000000).alpha(0.7));
        widgets::text(
            r,
            pill.x + 18.,
            pill.y + 10.,
            text,
            SMALL,
            Weight::Semibold,
            TEXT,
        );
    }
}
