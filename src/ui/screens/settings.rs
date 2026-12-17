//! Settings: the services, their connection state, phone setup and per-field editing.
use crate::core::config::{ServiceConfig, ServiceKind, ServicePatch, mask};
use crate::domain::arr::{self, Arr, Disk};
use crate::domain::connection::ConnState;
use crate::graphics::renderer::{Rect, Renderer, Weight};
use crate::ui::{
    Action, Ctx, Inbox, Key, Screen, format, inbox, jobs::Loader, keyboard::Keyboard, theme::*,
    widgets,
};

pub fn state_color(state: &ConnState) -> crate::graphics::renderer::Color {
    match state {
        ConnState::Connected { .. } => ACCENT,
        ConnState::Failed(_) => RED,
        ConnState::Testing => ORANGE,
        ConnState::NotConfigured => FAINT,
    }
}

#[derive(Default)]
pub struct SettingsScreen {
    focus: usize,
    /// The service list scrolls once more apps are enabled than fit.
    scroll: widgets::Scroll,
    /// The first service row in view; the list scrolls by whole rows.
    top_row: usize,
    /// Disk space from Radarr (0) and Sonarr (1).
    disks: [Loader<Vec<Disk>>; 2],
    /// The root folder panel has focus (Right from the list) so Up and Down scroll it.
    disks_focus: bool,
    disks_top: usize,
    /// How far the root folder list can scroll; 0 when every folder fits.
    disks_max: usize,
}

/// Service rows shown before the list scrolls.
const VISIBLE_SERVICES: usize = 6;
const ROWS_TOP: f32 = 150.;
const ROW_STEP: f32 = 92.;
const LIST_W: f32 = 1000.;
const DISK_STEP: f32 = 58.;

/// The services in the Settings list: those in use (see `Settings::in_use`), main five first.
fn listed(ctx: &Ctx) -> Vec<ServiceKind> {
    ServiceKind::CORE
        .iter()
        .chain(ServiceKind::MORE.iter())
        .filter(|k| ctx.settings.in_use(**k))
        .copied()
        .collect()
}

/// The services waiting under More services: every one not in use.
fn waiting(ctx: &Ctx) -> Vec<ServiceKind> {
    ServiceKind::CORE
        .iter()
        .chain(ServiceKind::MORE.iter())
        .filter(|k| !ctx.settings.in_use(**k))
        .copied()
        .collect()
}

/// One service row: icon, name, purpose and address, connection state.
fn draw_service_row(r: &mut Renderer, ctx: &Ctx, rect: Rect, kind: ServiceKind, focused: bool) {
    widgets::row(r, rect, focused);
    ctx.icons.draw(
        r,
        kind_icon(kind),
        Rect::new(rect.x + 30., rect.y + 17., 44., 44.),
        TEXT,
    );
    widgets::text(
        r,
        rect.x + 100.,
        rect.y + 4.,
        kind.name(),
        H2,
        Weight::Semibold,
        TEXT,
    );
    let config = ctx.config(kind);
    let address = if config.host.is_empty() {
        format!("{} · not set up", kind.tagline())
    } else {
        format!("{} · {}", kind.tagline(), config.display_address())
    };
    widgets::fitted(
        r,
        rect.x + 100.,
        rect.y + 44.,
        &address,
        SMALL,
        Weight::Regular,
        MUTED,
        520.,
    );
    let state = &ctx.conn[kind.index()];
    let color = state_color(state);
    r.rounded(
        Rect::new(rect.right() - 330., rect.y + 31., 16., 16.),
        8.,
        color,
    );
    widgets::fitted(
        r,
        rect.right() - 304.,
        rect.y + 24.,
        &state.short_label(),
        SMALL,
        Weight::Regular,
        color,
        284.,
    );
}

/// A thin scroll bar for a list of `total` px shown in `view` px, scrolled by `offset`.
fn scroll_bar(r: &mut Renderer, x: f32, y: f32, view: f32, total: f32, offset: f32) {
    if total <= view {
        return;
    }
    r.rounded(Rect::new(x, y, 6., view), 3., TRACK);
    let h = (view / total * view).max(40.);
    let top = y + offset / (total - view).max(1.) * (view - h);
    r.rounded(Rect::new(x, top.min(y + view - h), 6., h), 3., TEXT);
}

impl SettingsScreen {
    /// Every disk Radarr or Sonarr reports, each path once.
    fn disks(&self) -> Vec<Disk> {
        let mut out: Vec<Disk> = Vec::new();
        for d in self.disks.iter().filter_map(|l| l.data.as_ref()).flatten() {
            if !out.iter().any(|o| o.path == d.path) {
                out.push(d.clone());
            }
        }
        out
    }

    /// The root folder card, as tall as the screen allows. Folders that do not fit scroll.
    fn draw_disks(&mut self, r: &mut Renderer, ctx: &Ctx, rect: Rect) {
        let disks = self.disks();
        let title = if disks.is_empty() {
            "Disk space".to_owned()
        } else {
            // Folders on the same drive report the same space: count each drive once.
            let mut drives: Vec<(f64, f64)> = Vec::new();
            for d in &disks {
                let same =
                    |(f, t): &(f64, f64)| (f - d.free).abs() < 1e6 && (t - d.total).abs() < 1e6;
                if !drives.iter().any(same) {
                    drives.push((d.free, d.total));
                }
            }
            let free: f64 = drives.iter().map(|d| d.0).sum();
            let total: f64 = drives.iter().map(|d| d.1).sum();
            format!("{} free of {}", format::bytes(free), format::bytes(total))
        };
        let body = widgets::card(r, ctx.icons, rect, "server-outline", "Root folders", &title);
        if self.disks_focus {
            widgets::focus_ring(r, rect, RADIUS);
        }
        // The last line is kept for the scroll hint when the folders do not all fit.
        let room = rect.bottom() - body - 14.;
        let all_fit = disks.len() as f32 * DISK_STEP <= room;
        let fit = if all_fit {
            disks.len()
        } else {
            ((room - 34.) / DISK_STEP).floor().max(1.) as usize
        };
        self.disks_max = disks.len().saturating_sub(fit);
        self.disks_top = self.disks_top.min(self.disks_max);
        if self.disks_max == 0 {
            self.disks_focus = false;
        }
        for (n, d) in disks.iter().skip(self.disks_top).take(fit).enumerate() {
            let y = body + n as f32 * DISK_STEP;
            let used = 1. - d.free / d.total.max(1.);
            let color = if used > 0.9 {
                RED
            } else if used > 0.75 {
                ORANGE
            } else {
                ACCENT
            };
            let free = format!(
                "{} free of {}",
                format::bytes(d.free),
                format::bytes(d.total)
            );
            let free_w = r.measure(&free, 20., Weight::Semibold);
            widgets::fitted(
                r,
                rect.x + 30.,
                y,
                &d.path,
                20.,
                Weight::Regular,
                TEXT,
                rect.w - free_w - 80.,
            );
            widgets::text_right(
                r,
                rect.right() - 30.,
                y,
                &free,
                20.,
                Weight::Semibold,
                MUTED,
            );
            widgets::progress(
                r,
                Rect::new(rect.x + 30., y + 32., rect.w - 60., 6.),
                used,
                color,
            );
        }
        if self.disks_max > 0 {
            let hint = format!(
                "{}–{} of {} · {}",
                self.disks_top + 1,
                self.disks_top + fit,
                disks.len(),
                if self.disks_focus {
                    "Up and Down scroll, Left goes back"
                } else {
                    "Right to scroll"
                }
            );
            widgets::fitted(
                r,
                rect.x + 30.,
                rect.bottom() - 44.,
                &hint,
                20.,
                Weight::Semibold,
                MUTED,
                rect.w - 60.,
            );
        }
        if disks.is_empty() {
            let configured =
                ctx.configured(ServiceKind::Radarr) || ctx.configured(ServiceKind::Sonarr);
            if !configured {
                widgets::text(
                    r,
                    rect.x + 30.,
                    body,
                    "Set up Radarr or Sonarr to see disk space.",
                    SMALL,
                    Weight::Regular,
                    MUTED,
                );
            } else {
                widgets::status(
                    r,
                    ctx.icons,
                    rect.x + 30.,
                    body,
                    true,
                    self.disks[0]
                        .error
                        .as_deref()
                        .or(self.disks[1].error.as_deref()),
                    false,
                );
            }
        }
    }
}

impl Screen for SettingsScreen {
    fn update(&mut self, ctx: &mut Ctx) {
        for (i, app) in [Arr::Radarr, Arr::Sonarr].into_iter().enumerate() {
            self.disks[i].poll(ctx.jobs);
            let kind = match app {
                Arr::Radarr => ServiceKind::Radarr,
                Arr::Sonarr => ServiceKind::Sonarr,
            };
            if !ctx.configured(kind) {
                continue;
            }
            if self.disks[i].due(ctx.jobs, ctx.time, 600.) {
                let c = ctx.config(kind).clone();
                self.disks[i].request(ctx.jobs, ctx.time, move |t| arr::disk_space(t, &c, app));
            }
        }
    }

    fn point(&mut self, hit: crate::ui::Hit, ctx: &mut Ctx) -> bool {
        if hit.zone == crate::ui::zone::CONTENT {
            self.focus = hit.index.min(listed(ctx).len() + 3);
            self.disks_focus = false;
            return true;
        }
        false
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        if self.disks_focus {
            match key {
                Key::Up => self.disks_top = self.disks_top.saturating_sub(1),
                Key::Down => self.disks_top = (self.disks_top + 1).min(self.disks_max),
                Key::PageUp => self.disks_top = self.disks_top.saturating_sub(5),
                Key::PageDown => self.disks_top = (self.disks_top + 5).min(self.disks_max),
                Key::Left | Key::Back => self.disks_focus = false,
                _ => {}
            }
            return Action::None;
        }
        let services = listed(ctx);
        let n = services.len();
        let (online, more, phone, about) = (n, n + 1, n + 2, n + 3);
        self.focus = self.focus.min(about);
        match key {
            Key::Up if self.focus == about => self.focus = more,
            Key::Up => self.focus = self.focus.saturating_sub(1),
            Key::Down if self.focus < phone => self.focus += 1,
            Key::Right if self.focus == phone => self.focus = about,
            Key::Right if self.disks_max > 0 && ctx.phone.is_none() => self.disks_focus = true,
            Key::Left if self.focus == about => self.focus = phone,
            Key::Left | Key::Back => return Action::FocusRail,
            Key::Ok if self.focus == phone => return Action::StartPhone,
            Key::Ok if self.focus == about => {
                return Action::Push(Box::new(super::about::About));
            }
            Key::Ok if self.focus == online => {
                return Action::Push(Box::new(AccountsEdit::new(ctx.settings)));
            }
            Key::Ok if self.focus == more => {
                return Action::Push(Box::new(MoreServices::default()));
            }
            Key::Ok => {
                let kind = services[self.focus];
                return Action::Push(Box::new(ServiceEdit::new(kind, ctx.config(kind).clone())));
            }
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        let x = CONTENT.x;
        let w = LIST_W;
        widgets::heading(r, x, TOP, "Settings");
        let services = listed(ctx);
        let n = services.len();
        self.focus = self.focus.min(n + 3);
        let (online, more_row, phone_row, about_row) = (n, n + 1, n + 2, n + 3);

        // The services sit in a window of six rows, always the same size: the rows below it
        // stay at the bottom whatever the number of apps. It scrolls only when the apps do not
        // all fit, and never past the last one.
        let view = VISIBLE_SERVICES as f32 * ROW_STEP;
        if n <= VISIBLE_SERVICES {
            self.top_row = 0;
            self.scroll.reset();
        } else {
            // Whole rows only, with one more row in view past the focused one when there is one.
            if self.focus < n {
                if self.focus < self.top_row + 1 {
                    self.top_row = self.focus.saturating_sub(1);
                } else if self.focus + 2 > self.top_row + VISIBLE_SERVICES {
                    self.top_row = self.focus + 2 - VISIBLE_SERVICES;
                }
            }
            self.top_row = self.top_row.min(n - VISIBLE_SERVICES);
            self.scroll.to(self.top_row as f32 * ROW_STEP);
            self.scroll.step();
        }
        r.push_clip(Rect::new(x - 12., ROWS_TOP - 8., w + 24., view));
        for (i, kind) in services.iter().enumerate() {
            let y = ROWS_TOP + i as f32 * ROW_STEP - self.scroll.offset;
            if y + ROW_STEP < ROWS_TOP - 8. || y > ROWS_TOP + view {
                continue;
            }
            let rect = Rect::new(x, y, w, ROW_STEP - 14.);
            crate::ui::hit(rect, crate::ui::zone::CONTENT, i);
            draw_service_row(r, ctx, rect, *kind, self.focus == i && !self.disks_focus);
        }
        r.pop_clip();
        scroll_bar(
            r,
            x + w + 14.,
            ROWS_TOP,
            view - 14.,
            n as f32 * ROW_STEP - 14.,
            self.scroll.offset,
        );

        let accounts = Rect::new(x, ROWS_TOP + view, w, ROW_STEP - 14.);
        crate::ui::hit(accounts, crate::ui::zone::CONTENT, online);
        widgets::row(r, accounts, self.focus == online && !self.disks_focus);
        ctx.icons.draw(
            r,
            "globe-outline",
            Rect::new(accounts.x + 30., accounts.y + 17., 44., 44.),
            TEXT,
        );
        widgets::text(
            r,
            accounts.x + 100.,
            accounts.y + 4.,
            "Online lists",
            H2,
            Weight::Semibold,
            TEXT,
        );
        let linked = [
            if !ctx.settings.tmdb_key.trim().is_empty() {
                Some("TMDB")
            } else {
                ctx.settings.has_tmdb().then_some("TMDB (built in)")
            },
            (!ctx.settings.trakt_client_id.is_empty()).then_some("Trakt"),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
        let summary = if linked.is_empty() {
            "TMDB and Trakt keys for the dashboard rows · not set".to_owned()
        } else {
            format!("Dashboard rows · {} set", linked.join(" and "))
        };
        widgets::fitted(
            r,
            accounts.x + 100.,
            accounts.y + 44.,
            &summary,
            SMALL,
            Weight::Regular,
            MUTED,
            w - 140.,
        );
        let more = Rect::new(x, accounts.y + ROW_STEP, w, ROW_STEP - 14.);
        crate::ui::hit(more, crate::ui::zone::CONTENT, more_row);
        widgets::row(r, more, self.focus == more_row && !self.disks_focus);
        ctx.icons.draw(
            r,
            "grid-outline",
            Rect::new(more.x + 30., more.y + 17., 44., 44.),
            TEXT,
        );
        widgets::text(
            r,
            more.x + 100.,
            more.y + 4.,
            "More services",
            H2,
            Weight::Semibold,
            TEXT,
        );
        let waiting = waiting(ctx).len();
        let sites = if ctx.settings.sites_enabled {
            "My sites on"
        } else {
            "My sites off"
        };
        widgets::fitted(
            r,
            more.x + 100.,
            more.y + 44.,
            &match waiting {
                0 => format!("Every app is in use · {sites}"),
                1 => format!("1 more app to set up · {sites}"),
                n => format!("{n} more apps to set up · {sites}"),
            },
            SMALL,
            Weight::Regular,
            MUTED,
            w - 140.,
        );
        let phone = Rect::new(x, more.bottom() + 24., 520., 72.);
        crate::ui::hit(phone, crate::ui::zone::CONTENT, phone_row);
        widgets::button(
            r,
            ctx.icons,
            phone,
            "qr-code-outline",
            "Set up with your phone",
            self.focus == phone_row && !self.disks_focus,
        );
        let about = Rect::new(phone.right() + 24., phone.y, 360., phone.h);
        crate::ui::hit(about, crate::ui::zone::CONTENT, about_row);
        widgets::button(
            r,
            ctx.icons,
            about,
            "information-circle-outline",
            "About BrewDash",
            self.focus == about_row && !self.disks_focus,
        );
        widgets::text(
            r,
            x,
            phone.bottom() + 24.,
            "Typing on a remote is slow",
            BODY,
            Weight::Semibold,
            TEXT,
        );
        widgets::paragraph(
            r,
            x,
            phone.bottom() + 62.,
            "Scan the code to open a private page on this TV and paste addresses and keys there. They stay on the TV and show masked.",
            SMALL,
            MUTED,
            w,
            2,
        );

        let panel_x = x + w + 60.;
        let panel_w = CONTENT.right() - panel_x;
        match ctx.phone {
            Some(url) => {
                self.disks_focus = false;
                let panel = Rect::new(panel_x, ROWS_TOP, panel_w, 680.);
                r.gradient(panel, RADIUS, CARD_TOP, CARD_BOTTOM);
                widgets::text(
                    r,
                    panel.x + 40.,
                    panel.y + 36.,
                    "Scan with your phone",
                    H2,
                    Weight::Semibold,
                    TEXT,
                );
                widgets::qr(
                    r,
                    Rect::new(panel.x + 40., panel.y + 100., panel.w - 80., 380.),
                    url,
                );
                let lines = widgets::wrap_chars(r, url, 18., panel.w - 80., 3);
                for (i, line) in lines.iter().enumerate() {
                    widgets::text(
                        r,
                        panel.x + 40.,
                        panel.y + 500. + i as f32 * 26.,
                        line,
                        18.,
                        Weight::Regular,
                        MUTED,
                    );
                }
                widgets::text(
                    r,
                    panel.x + 40.,
                    panel.bottom() - 50.,
                    "The page closes after 15 idle minutes.",
                    18.,
                    Weight::Regular,
                    FAINT,
                );
            }
            None => {
                let bottom = 1080. - 40. + LIFT;
                let panel = Rect::new(panel_x, ROWS_TOP, panel_w, bottom - ROWS_TOP);
                // Root folders when Radarr or Sonarr can report them; otherwise what the
                // focused row is.
                let arr_set_up =
                    ctx.configured(ServiceKind::Radarr) || ctx.configured(ServiceKind::Sonarr);
                let loading = self.disks.iter().any(|l| l.loading());
                if arr_set_up && (loading || !self.disks().is_empty()) {
                    self.draw_disks(r, ctx, panel);
                } else {
                    self.disks_focus = false;
                    self.disks_max = 0;
                    let footer =
                        "OK opens it. Root folders show here once Radarr or Sonarr is connected.";
                    if self.focus < n {
                        service_panel(r, ctx, panel, services[self.focus], footer);
                    } else {
                        let (icon, title, what, shows) = if self.focus == online {
                            (
                                "globe-outline",
                                "Online lists",
                                "Keys for TMDB and Trakt, the public film and TV databases, plus the country for the TV schedule and age ratings.",
                                "The trending, popular, upcoming and most anticipated rows on the dashboard. With Seerr set up, most rows come from Seerr and need no key.",
                            )
                        } else if self.focus == more_row {
                            (
                                "grid-outline",
                                "More services",
                                "Every app BrewDash can show that is not in use yet, and the My sites switch.",
                                "Set an app up and enable it: it moves to this list and gets its own screen in the menu.",
                            )
                        } else if self.focus == phone_row {
                            (
                                "qr-code-outline",
                                "Set up with your phone",
                                "A private page on this TV for typing addresses, keys and sites on your phone.",
                                "Scan the code that appears here. Keys stay on the TV and show masked; the page closes after 15 idle minutes.",
                            )
                        } else {
                            (
                                "information-circle-outline",
                                "About BrewDash",
                                "The version, the licence and the credits for the data sources.",
                                "The TMDB notice, the other data sources and every open-source licence in the app.",
                            )
                        };
                        info_panel(
                            r,
                            ctx,
                            panel,
                            icon,
                            title,
                            "",
                            what,
                            shows,
                            &[],
                            "OK opens it.",
                        );
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Enabled,
    Host,
    Port,
    BaseUrl,
    Https,
    ApiKey,
    Username,
    Password,
    ProxyUsername,
    ProxyPassword,
    Save,
}

/// Login apps (NZBGet): their own username and password instead of an API key.
const LOGIN_FIELDS: [Field; 8] = [
    Field::Enabled,
    Field::Host,
    Field::Port,
    Field::BaseUrl,
    Field::Https,
    Field::Username,
    Field::Password,
    Field::Save,
];

/// NZBGet also takes the login of a reverse proxy in front of it.
const LOGIN_PROXY_FIELDS: [Field; 10] = [
    Field::Enabled,
    Field::Host,
    Field::Port,
    Field::BaseUrl,
    Field::Https,
    Field::Username,
    Field::Password,
    Field::ProxyUsername,
    Field::ProxyPassword,
    Field::Save,
];

const FIELDS: [Field; 9] = [
    Field::Enabled,
    Field::Host,
    Field::Port,
    Field::BaseUrl,
    Field::Https,
    Field::ApiKey,
    Field::Username,
    Field::Password,
    Field::Save,
];

pub struct ServiceEdit {
    kind: ServiceKind,
    draft: ServiceConfig,
    focus: usize,
    edited: Inbox<(usize, String)>,
    scroll: widgets::Scroll,
}

impl ServiceEdit {
    pub fn new(kind: ServiceKind, draft: ServiceConfig) -> Self {
        Self {
            kind,
            draft,
            focus: 0,
            edited: inbox(),
            scroll: widgets::Scroll::default(),
        }
    }

    fn fields(&self) -> &'static [Field] {
        match self.kind {
            ServiceKind::Nzbget => &LOGIN_PROXY_FIELDS,
            kind if kind.auth() == crate::core::config::AuthKind::Login => &LOGIN_FIELDS,
            _ => &FIELDS,
        }
    }

    fn login(&self) -> bool {
        self.kind.auth() == crate::core::config::AuthKind::Login
    }

    fn value(&self, field: Field) -> String {
        let d = &self.draft;
        match field {
            Field::Enabled => if d.enabled { "On" } else { "Off" }.into(),
            Field::Https => if d.https { "On" } else { "Off" }.into(),
            Field::Host => d.host.clone(),
            Field::Port => d.port.map(|p| p.to_string()).unwrap_or_default(),
            Field::BaseUrl => d.base_url.clone(),
            Field::ApiKey => mask(&d.api_key),
            Field::Username => d.username.clone(),
            Field::Password => {
                if d.password.is_empty() {
                    "Not set".into()
                } else {
                    "••••••".into()
                }
            }
            Field::ProxyUsername => d.proxy_username.clone(),
            Field::ProxyPassword => {
                if d.proxy_password.is_empty() {
                    "Not set".into()
                } else {
                    "••••••".into()
                }
            }
            Field::Save => String::new(),
        }
    }

    fn label(&self, field: Field) -> &'static str {
        match field {
            Field::Enabled => "Enabled",
            Field::Host => "IP address or hostname",
            Field::Port => "Port",
            Field::BaseUrl => "Base URL",
            Field::Https => "HTTPS",
            Field::ApiKey if self.kind == ServiceKind::Pihole => "App password (optional)",
            Field::ApiKey if self.kind == ServiceKind::UptimeKuma => "API key (optional)",
            Field::ApiKey if self.kind == ServiceKind::Myspeed => "Password (optional)",
            Field::ApiKey => "API key",
            Field::Username if self.login() => "Username",
            Field::Password if self.login() => "Password",
            Field::Username => "Proxy username",
            Field::Password => "Proxy password",
            Field::ProxyUsername => "Proxy username",
            Field::ProxyPassword => "Proxy password",
            Field::Save => "Save and test",
        }
    }

    /// The longer explanation shown beside the fields for the focused one.
    fn tip(&self, field: Field) -> String {
        let name = self.kind.name();
        let kind = self.kind;
        match field {
            Field::Enabled if ServiceKind::MORE.contains(&kind) => format!(
                "While on, {name} has its own screen in the menu and a row in Settings. Off hides it without forgetting what you entered here."
            ),
            Field::Enabled => format!(
                "Off stops BrewDash using {name} without forgetting what you entered here."
            ),
            Field::Host => {
                let extra = match kind {
                    ServiceKind::Sabnzbd => " SABnzbd must listen on 0.0.0.0 (Config > General), not localhost, or the TV cannot reach it.",
                    ServiceKind::Qbittorrent => " Switch the Web UI on first: Tools > Options > Web UI.",
                    ServiceKind::Transmission => " Switch remote access on (Preferences > Remote) and allow the TV's address if Transmission keeps a list.",
                    ServiceKind::Deluge => " Use the Deluge Web UI, and pick a daemon once in its Connection Manager.",
                    _ => "",
                };
                format!(
                    "The local IP address or name of the computer running {name}, such as 192.168.1.20 or nas.local. Not localhost: on the TV that is the TV itself. Only addresses on your own network are accepted. A whole address with port and path can be pasted here too.{extra}"
                )
            }
            Field::Port => format!(
                "{name} listens on port {} unless you changed it. Behind a reverse proxy on port 80 or 443, leave it empty.",
                kind.default_port()
            ),
            Field::BaseUrl => format!(
                "Only needed when {name} is not at the root of its address, for example /{} behind a reverse proxy or a URL base set in {name} itself. Otherwise leave it empty.",
                kind.key()
            ),
            Field::Https => format!(
                "On when {name}, or the proxy in front of it, is reached with https://. Most home setups use plain http."
            ),
            Field::ApiKey => {
                let source = match kind {
                    ServiceKind::Sabnzbd => {
                        "In SABnzbd open Config (the gear) > General > Security and copy the API Key."
                    }
                    ServiceKind::Radarr | ServiceKind::Sonarr => {
                        "Open Settings > General > Security and copy the API Key. It works even when the app asks for a login in the browser."
                    }
                    ServiceKind::Prowlarr | ServiceKind::Bazarr => {
                        "Open Settings > General > Security and copy the API key."
                    }
                    ServiceKind::Seerr => "In Seerr open Settings > General and copy the API Key.",
                    ServiceKind::Pihole => {
                        "Pi-hole v6: Settings > Web interface / API, create an app password. Pi-hole v5: Settings > API > Show API token. Leave it empty if your Pi-hole has no password."
                    }
                    ServiceKind::Tautulli => {
                        "In Tautulli open Settings > Web Interface > API, make sure the API is enabled and copy the API key."
                    }
                    ServiceKind::UptimeKuma => {
                        "In Uptime Kuma open Settings > API Keys and add a key. Once a key exists, its metrics page accepts only keys. Leave it empty only if Disable Auth is on in Uptime Kuma."
                    }
                    ServiceKind::Myspeed => {
                        "MySpeed has no API key. Leave this empty unless you set a password in MySpeed; then enter that password."
                    }
                    _ => "Copy it from the app's settings.",
                };
                format!(
                    "{source} Hold OK to clear it. Long keys are easier to paste on the phone page."
                )
            }
            Field::Username | Field::Password if self.login() => match kind {
                ServiceKind::Nzbget => "NZBGet's Settings > Security: the ControlUsername and ControlPassword (defaults nzbget / tegbzn6789; change them). The Restricted login works too; the Add login cannot read anything. Leave both empty if NZBGet's ControlPassword is empty (no login).".into(),
                ServiceKind::Qbittorrent => "The username and password of qBittorrent's Web UI (Tools > Options > Web UI). Leave both empty if qBittorrent lets the TV in without a login (Web UI > Bypass authentication for clients in whitelisted IP subnets). Too many wrong tries get the TV banned for a while; BrewDash does not retry.".into(),
                ServiceKind::Transmission => "Leave both empty if Transmission has no login. Otherwise use the same login as its web interface.".into(),
                ServiceKind::Deluge => "Deluge has a password only: leave the username empty and enter the Web UI password (the default is deluge; change it).".into(),
                ServiceKind::Adguard => "The account you sign in to AdGuard Home with. It is sent only to this address. Leave both empty if your AdGuard Home has no users (some routers run it that way).".into(),
                ServiceKind::Dashdot => "dashdot has no login. Fill these in only if a reverse proxy in front of it asks for one.".into(),
                _ => format!("The login you use for {name}'s web interface."),
            },
            Field::Username | Field::Password | Field::ProxyUsername | Field::ProxyPassword => {
                format!(
                    "Only if a reverse proxy in front of {name} asks for its own login. Leave empty otherwise."
                )
            }
            Field::Save => format!(
                "Saves these settings and tests the connection. Connected shows the {name} version; otherwise the message says what to fix."
            ),
        }
    }

    /// The short note on a field's own row. The side box (`tip`) explains every field.
    fn hint(&self, field: Field) -> String {
        match field {
            Field::Port => format!(
                "Empty uses 80/443 (reverse proxy). Default {}.",
                self.kind.default_port()
            ),
            Field::BaseUrl => format!("For example /{} behind a proxy, or empty.", self.kind.key()),
            Field::ApiKey | Field::Password | Field::ProxyPassword => "Hold OK to clear.".into(),
            _ => String::new(),
        }
    }
}

impl Screen for ServiceEdit {
    fn point(&mut self, hit: crate::ui::Hit, _ctx: &mut Ctx) -> bool {
        if hit.zone == crate::ui::zone::CONTENT {
            self.focus = hit.index.min(self.fields().len() - 1);
            return true;
        }
        false
    }

    fn update(&mut self, _ctx: &mut Ctx) {
        let edited = self.edited.borrow_mut().take();
        if let Some((index, text)) = edited {
            let patch = match self.fields()[index] {
                Field::Host => ServicePatch {
                    host: Some(text),
                    ..Default::default()
                },
                Field::Port => ServicePatch {
                    port: Some(text),
                    ..Default::default()
                },
                Field::BaseUrl => ServicePatch {
                    base_url: Some(text),
                    ..Default::default()
                },
                Field::ApiKey => ServicePatch {
                    api_key: Some(text),
                    ..Default::default()
                },
                Field::Username => ServicePatch {
                    username: Some(text),
                    ..Default::default()
                },
                Field::Password => ServicePatch {
                    password: Some(text),
                    ..Default::default()
                },
                Field::ProxyUsername => ServicePatch {
                    proxy_username: Some(text),
                    ..Default::default()
                },
                Field::ProxyPassword => ServicePatch {
                    proxy_password: Some(text),
                    ..Default::default()
                },
                _ => ServicePatch::default(),
            };
            patch.apply(&mut self.draft);
            if self.fields()[index] == Field::Host && !self.draft.host.is_empty() {
                self.draft.enabled = true;
            }
        }
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        match key {
            Key::Up => self.focus = self.focus.saturating_sub(1),
            Key::Down => self.focus = (self.focus + 1).min(self.fields().len() - 1),
            Key::Back => return Action::Pop,
            // Hold OK on a secret clears it (saved only with "Save and test").
            Key::Menu if self.fields()[self.focus] == Field::ApiKey => {
                self.draft.api_key.clear();
                return Action::Toast("API key cleared. Save to keep the change.".into());
            }
            Key::Menu if self.fields()[self.focus] == Field::Password => {
                self.draft.password.clear();
                return Action::Toast("Password cleared. Save to keep the change.".into());
            }
            Key::Menu if self.fields()[self.focus] == Field::ProxyPassword => {
                self.draft.proxy_password.clear();
                return Action::Toast("Proxy password cleared. Save to keep the change.".into());
            }
            Key::Ok => {
                let field = self.fields()[self.focus];
                match field {
                    Field::Enabled => self.draft.enabled = !self.draft.enabled,
                    Field::Https => self.draft.https = !self.draft.https,
                    Field::Save => {
                        if let Some(owner) = ctx.settings.key_owner(self.kind, &self.draft.api_key)
                        {
                            return Action::Toast(format!(
                                "That is the {} API key, not the {} one",
                                owner.name(),
                                self.kind.name()
                            ));
                        }
                        let mut settings = ctx.settings.clone();
                        *settings.get_mut(self.kind) = self.draft.clone();
                        return Action::Many(vec![
                            Action::SaveSettings(Box::new(settings)),
                            Action::Pop,
                            Action::Toast(format!("{} saved", self.kind.name())),
                        ]);
                    }
                    _ => {
                        let index = self.focus;
                        let initial = match field {
                            Field::ApiKey | Field::Password | Field::ProxyPassword => String::new(),
                            _ => self.value(field),
                        };
                        let inbox = self.edited.clone();
                        let title = format!("{} · {}", self.kind.name(), self.label(field));
                        return Action::Push(Box::new(Keyboard::new(
                            title,
                            &initial,
                            move |text, _| {
                                *inbox.borrow_mut() = Some((index, text));
                                Action::None
                            },
                        )));
                    }
                }
            }
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        let x = CONTENT.x;
        widgets::heading(r, x, TOP, self.kind.name());
        let state = &ctx.conn[self.kind.index()];
        widgets::fitted(
            r,
            x,
            TOP + 86.,
            &state.label(),
            BODY,
            Weight::Regular,
            state_color(state),
            1200.,
        );
        let top = 220.;
        let view = 1080. - top - 40.;
        let row_h = 104.;
        self.scroll.follow(
            self.focus as f32 * row_h,
            (self.focus + 1) as f32 * row_h,
            view,
        );
        self.scroll.step();
        r.push_clip(Rect::new(x - 20., top - 10., 1240., view + 20.));
        for (i, field) in self.fields().iter().enumerate() {
            let y = top + i as f32 * row_h - self.scroll.offset;
            let rect = Rect::new(x, y, 1180., row_h - 16.);
            let focused = i == self.focus;
            crate::ui::hit(rect, crate::ui::zone::CONTENT, i);
            if *field == Field::Save {
                widgets::button(
                    r,
                    ctx.icons,
                    Rect::new(x, y + 6., 420., 76.),
                    "checkmark-outline",
                    "Save and test",
                    focused,
                );
                continue;
            }
            widgets::row(r, rect, focused);
            widgets::text(
                r,
                rect.x + 30.,
                rect.y + 14.,
                self.label(*field),
                SMALL,
                Weight::Regular,
                MUTED,
            );
            let value = self.value(*field);
            let shown = if value.is_empty() {
                "—".to_owned()
            } else {
                value
            };
            widgets::fitted(
                r,
                rect.x + 30.,
                rect.y + 44.,
                &shown,
                BODY,
                Weight::Semibold,
                TEXT,
                560.,
            );
            let hint = self.hint(*field);
            if !hint.is_empty() {
                widgets::fitted(
                    r,
                    rect.x + 620.,
                    rect.y + 32.,
                    &hint,
                    19.,
                    Weight::Regular,
                    FAINT,
                    530.,
                );
            }
        }
        r.pop_clip();
        // Beside the fields: what the focused one is for, and where to find it.
        let side_x = x + 1240.;
        let side_w = CONTENT.right() - side_x;
        let field = self.fields()[self.focus.min(self.fields().len() - 1)];
        let label = if field == Field::Save {
            "Save and test"
        } else {
            self.label(field)
        };
        let lines = widgets::wrap(
            r,
            &self.tip(field),
            SMALL,
            Weight::Regular,
            side_w - 60.,
            16,
        );
        let side = Rect::new(
            side_x,
            top,
            side_w,
            110. + lines.len() as f32 * SMALL * 1.4 + 20.,
        );
        r.gradient(side, RADIUS, CARD_TOP, CARD_BOTTOM);
        ctx.icons.draw(
            r,
            "information-circle-outline",
            Rect::new(side.x + 30., side.y + 30., 32., 32.),
            ACCENT,
        );
        widgets::fitted(
            r,
            side.x + 76.,
            side.y + 30.,
            label,
            BODY,
            Weight::Semibold,
            TEXT,
            side.w - 106.,
        );
        for (i, line) in lines.iter().enumerate() {
            widgets::text(
                r,
                side.x + 30.,
                side.y + 90. + i as f32 * SMALL * 1.4,
                line,
                SMALL,
                Weight::Regular,
                MUTED.mix(TEXT, 0.4),
            );
        }
    }
}

/// Keys for the online rows on the dashboard. All are optional.
pub struct AccountsEdit {
    tmdb: String,
    trakt: String,
    country: String,
    /// "GB" or "US".
    rating: String,
    focus: usize,
    edited: Inbox<(usize, String)>,
}

impl AccountsEdit {
    pub fn new(settings: &crate::core::config::Settings) -> Self {
        Self {
            tmdb: settings.tmdb_key.clone(),
            trakt: settings.trakt_client_id.clone(),
            country: settings.tv_country.clone(),
            rating: settings.rating_country().to_owned(),
            focus: 0,
            edited: inbox(),
        }
    }
}

/// Age-rating countries offered (TMDB has both; Radarr follows its own setting).
const RATING_COUNTRIES: [(&str, &str); 2] = [("GB", "UK (BBFC)"), ("US", "US (MPA / TV)")];

const ACCOUNT_ROWS: [(&str, &str); 4] = [
    (
        "TMDB API key or read access token",
        "themoviedb.org > Settings > API (free account)",
    ),
    (
        "Trakt client ID",
        "trakt.tv/oauth/applications > New application (free)",
    ),
    (
        "TV schedule country",
        "For Airing tonight, from TVmaze (no key needed). Pick from the list.",
    ),
    (
        "Age ratings",
        "Shown next to the year on online cards. Radarr uses its own country setting.",
    ),
];

impl Screen for AccountsEdit {
    fn update(&mut self, _ctx: &mut Ctx) {
        let edited = self.edited.borrow_mut().take();
        if let Some((index, text)) = edited {
            let text: String = text.trim().chars().take(512).collect();
            match index {
                0 => self.tmdb = text,
                1 => self.trakt = text,
                3 => self.rating = text,
                _ => {
                    self.country = text
                        .chars()
                        .filter(char::is_ascii_alphabetic)
                        .take(2)
                        .collect::<String>()
                        .to_ascii_uppercase()
                }
            }
        }
    }

    fn point(&mut self, hit: crate::ui::Hit, _ctx: &mut Ctx) -> bool {
        if hit.zone == crate::ui::zone::CONTENT {
            self.focus = hit.index.min(ACCOUNT_ROWS.len() + 1);
            return true;
        }
        false
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        // Rows 0..3 are the fields; Clear and Save sit side by side below them.
        let (clear, save) = (ACCOUNT_ROWS.len(), ACCOUNT_ROWS.len() + 1);
        match key {
            Key::Back => return Action::Pop,
            Key::Up if self.focus >= clear => self.focus = clear - 1,
            Key::Up => self.focus = self.focus.saturating_sub(1),
            Key::Down if self.focus < clear => self.focus += 1,
            Key::Right if self.focus == clear => self.focus = save,
            Key::Left if self.focus == save => self.focus = clear,
            Key::Left => return Action::Pop,
            Key::Ok if self.focus == 2 => {
                let current = crate::domain::discover::tv_country_code(&self.country);
                let items = crate::domain::discover::TV_COUNTRIES
                    .iter()
                    .map(|&(code, name)| {
                        let inbox = self.edited.clone();
                        crate::ui::menu::Item::new(
                            format!("{name} ({code})"),
                            "globe-outline",
                            move |_| {
                                *inbox.borrow_mut() = Some((2, code.to_owned()));
                                Action::None
                            },
                        )
                        .checked(code == current)
                    })
                    .collect();
                return Action::Push(Box::new(crate::ui::menu::Menu::new(
                    "TV schedule country",
                    items,
                )));
            }
            Key::Ok if self.focus == 3 => {
                let items = RATING_COUNTRIES
                    .iter()
                    .map(|&(code, name)| {
                        let inbox = self.edited.clone();
                        crate::ui::menu::Item::new(name, "globe-outline", move |_| {
                            *inbox.borrow_mut() = Some((3, code.to_owned()));
                            Action::None
                        })
                        .checked(code == self.rating)
                    })
                    .collect();
                return Action::Push(Box::new(crate::ui::menu::Menu::new("Age ratings", items)));
            }
            Key::Ok if self.focus < ACCOUNT_ROWS.len() => {
                let (index, inbox) = (self.focus, self.edited.clone());
                return Action::Push(Box::new(Keyboard::new(
                    ACCOUNT_ROWS[index].0,
                    "",
                    move |text, _| {
                        *inbox.borrow_mut() = Some((index, text));
                        Action::None
                    },
                )));
            }
            Key::Ok if self.focus == ACCOUNT_ROWS.len() => {
                self.tmdb.clear();
                self.trakt.clear();
            }
            Key::Ok => {
                let mut settings = ctx.settings.clone();
                settings.tmdb_key = self.tmdb.clone();
                settings.trakt_client_id = self.trakt.clone();
                settings.tv_country = self.country.clone();
                settings.rating_country = self.rating.clone();
                return Action::Many(vec![
                    Action::SaveSettings(Box::new(settings)),
                    Action::Pop,
                    Action::Toast("Online lists saved".into()),
                ]);
            }
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        let x = CONTENT.x;
        widgets::heading(r, x, TOP, "Online lists");
        widgets::paragraph(
            r,
            x,
            TOP + 86.,
            "Optional. With Seerr set up, the dashboard's trending, popular and upcoming rows come from Seerr; otherwise from TMDB, which uses the app's built-in key when there is one (enter your own to use it instead). Trakt fills most anticipated and needs your own free client ID.",
            BODY,
            MUTED,
            CONTENT.w,
            2,
        );
        for (i, (label, hint)) in ACCOUNT_ROWS.iter().enumerate() {
            let rect = Rect::new(x, 250. + i as f32 * 120., 1300., 100.);
            crate::ui::hit(rect, crate::ui::zone::CONTENT, i);
            widgets::row(r, rect, self.focus == i);
            widgets::text(
                r,
                rect.x + 30.,
                rect.y + 14.,
                label,
                SMALL,
                Weight::Regular,
                MUTED,
            );
            let shown = match i {
                0 => mask(&self.tmdb),
                1 => mask(&self.trakt),
                3 => RATING_COUNTRIES
                    .iter()
                    .find(|(c, _)| *c == self.rating)
                    .map_or_else(|| self.rating.clone(), |(_, name)| (*name).to_owned()),
                _ => {
                    let code = crate::domain::discover::tv_country_code(&self.country);
                    crate::domain::discover::TV_COUNTRIES
                        .iter()
                        .find(|(c, _)| *c == code)
                        .map_or_else(|| code.clone(), |(c, name)| format!("{name} ({c})"))
                }
            };
            widgets::text(
                r,
                rect.x + 30.,
                rect.y + 46.,
                &shown,
                BODY,
                Weight::Semibold,
                TEXT,
            );
            widgets::fitted(
                r,
                rect.x + 600.,
                rect.y + 36.,
                hint,
                19.,
                Weight::Regular,
                FAINT,
                670.,
            );
        }
        let clear = Rect::new(x, 250. + ACCOUNT_ROWS.len() as f32 * 120. + 10., 300., 72.);
        crate::ui::hit(clear, crate::ui::zone::CONTENT, ACCOUNT_ROWS.len());
        widgets::button(
            r,
            ctx.icons,
            clear,
            "trash-outline",
            "Clear keys",
            self.focus == ACCOUNT_ROWS.len(),
        );
        let save = Rect::new(
            x + 320.,
            250. + ACCOUNT_ROWS.len() as f32 * 120. + 10.,
            300.,
            72.,
        );
        crate::ui::hit(save, crate::ui::zone::CONTENT, ACCOUNT_ROWS.len() + 1);
        widgets::button(
            r,
            ctx.icons,
            save,
            "checkmark-outline",
            "Save",
            self.focus == ACCOUNT_ROWS.len() + 1,
        );
    }
}

fn kind_icon(kind: ServiceKind) -> &'static str {
    match kind {
        ServiceKind::Sabnzbd | ServiceKind::Nzbget => "cloud-download-outline",
        ServiceKind::Radarr => "film-outline",
        ServiceKind::Sonarr => "tv-outline",
        ServiceKind::Seerr => "sparkles-outline",
        ServiceKind::Pihole => "shield-checkmark-outline",
        ServiceKind::Qbittorrent => "swap-vertical-outline",
        ServiceKind::Prowlarr => "search-outline",
        ServiceKind::Tautulli => "eye-outline",
        ServiceKind::Bazarr => "chatbubble-ellipses-outline",
        ServiceKind::Transmission => "arrow-down-outline",
        ServiceKind::Deluge => "flash-outline",
        ServiceKind::UptimeKuma => "pulse-outline",
        ServiceKind::Dashdot => "server-outline",
        ServiceKind::Myspeed => "speedometer-outline",
        ServiceKind::Adguard => "shield-outline",
    }
}

/// What a service is, and what BrewDash shows of it. Shown beside the More services list and,
/// when there is no disk space to show, beside the Settings list.
fn about_service(kind: ServiceKind) -> (&'static str, &'static str) {
    match kind {
        ServiceKind::Sabnzbd => (
            "A Usenet downloader: it fetches NZB downloads from your news servers.",
            "The queue, history and statistics. Pause, resume, reorder, change priority and delete downloads, limit the speed and switch news servers. The dashboard shows two weeks of downloads.",
        ),
        ServiceKind::Radarr => (
            "A movie collection manager: it finds, downloads and organises your movies.",
            "Your library with filters, sorting and an A–Z jump, movie details and searches, the queue, calendar and missing movies, adding movies, and free space on its root folders here in Settings.",
        ),
        ServiceKind::Sonarr => (
            "A series collection manager: it follows your shows and downloads new episodes.",
            "Your series with seasons and episodes, searches and monitoring, the queue, calendar and missing episodes, adding series, Airing next on the dashboard, and free space on its root folders here in Settings.",
        ),
        ServiceKind::Seerr => (
            "A request manager (Seerr, Overseerr or Jellyseerr): people ask for movies and series, and it sends them to Radarr and Sonarr.",
            "Discovery rows, search and requests with a season picker; approve, decline or delete requests, and reply to or resolve issues.",
        ),
        ServiceKind::Pihole => (
            "A network-wide ad and tracker blocker that works as your DNS server.",
            "Today's queries and blocks, a 24-hour chart, top blocked domains and clients, and pausing blocking for a while.",
        ),
        ServiceKind::Nzbget => (
            "A Usenet downloader, like SABnzbd: it fetches NZB downloads from your news servers.",
            "Speed, what is left, free disk space, the queue with progress and the history. Read-only.",
        ),
        ServiceKind::Qbittorrent => (
            "A BitTorrent client with a web interface.",
            "Speeds, the torrents still downloading and the completed ones. Pause, resume or remove a torrent, pause or resume all, and the alternative speed limits.",
        ),
        ServiceKind::Prowlarr => (
            "An indexer manager: it keeps your Usenet and torrent indexers in one place and hands them to Radarr and Sonarr.",
            "Every indexer with whether it works, is blocked or switched off, its searches, grabs and response time, plus Prowlarr's health warnings. Read-only.",
        ),
        ServiceKind::Tautulli => (
            "A monitoring and statistics tool for Plex Media Server.",
            "Who is watching right now, the recent watch history and the size of each library. Read-only.",
        ),
        ServiceKind::Bazarr => (
            "A subtitle manager that works with Radarr and Sonarr.",
            "How many episodes and movies still miss subtitles and in which languages, the subtitle providers and Bazarr's health issues. Read-only.",
        ),
        ServiceKind::Transmission => (
            "A lightweight BitTorrent client.",
            "Speeds, the torrents still downloading and the completed ones. Read-only. Transmission 3 and 4.",
        ),
        ServiceKind::Deluge => (
            "A BitTorrent client; BrewDash talks to its Web UI.",
            "Speeds, the torrents still downloading and the completed ones. Read-only. Deluge 2.",
        ),
        ServiceKind::UptimeKuma => (
            "A self-hosted monitor that checks whether your sites and services are up.",
            "Every monitor with its state (down first), response time and certificate expiry. Read-only.",
        ),
        ServiceKind::Dashdot => (
            "A small dashboard for a server's hardware.",
            "Live processor load and temperature, memory, drive use and network speed, with charts that fill in while the screen is open. Read-only.",
        ),
        ServiceKind::Myspeed => (
            "A speed test tool that tests your internet connection on a schedule and keeps the results.",
            "The latest result, a chart of recent tests and averages, with buttons to run a test now and to pause or resume the schedule.",
        ),
        ServiceKind::Adguard => (
            "A network-wide ad and tracker blocker that works as your DNS server.",
            "Today's queries, blocked share and response time, the last 24 hours, top domains and devices, and pausing or turning off protection.",
        ),
    }
}

/// What My sites is, for the info panel.
const SITES_WHAT: &str =
    "Your own pages on the local network, such as a router, a NAS or a custom dashboard.";
const SITES_SHOWS: &str = "A My sites entry in the menu and a shortcut on the dashboard. Each site opens in the TV's browser, or as its own TV app. Add sites on the phone page.";

/// The panel that explains something: icon, name, a line under it, what it is, what BrewDash
/// does with it, and status lines.
#[allow(clippy::too_many_arguments)]
fn info_panel(
    r: &mut Renderer,
    ctx: &Ctx,
    panel: Rect,
    icon: &str,
    title: &str,
    subtitle: &str,
    what: &str,
    shows: &str,
    status: &[String],
    footer: &str,
) {
    r.gradient(panel, RADIUS, CARD_TOP, CARD_BOTTOM);
    let px = panel.x + 40.;
    let pw = panel.w - 80.;
    ctx.icons
        .draw(r, icon, Rect::new(px, panel.y + 40., 56., 56.), TEXT);
    widgets::fitted(
        r,
        px + 80.,
        panel.y + 38.,
        title,
        H2,
        Weight::Semibold,
        TEXT,
        pw - 80.,
    );
    widgets::fitted(
        r,
        px + 80.,
        panel.y + 80.,
        subtitle,
        SMALL,
        Weight::Regular,
        MUTED,
        pw - 80.,
    );
    let mut y = panel.y + 140.;
    widgets::text(r, px, y, "What it is", SMALL, Weight::Semibold, ACCENT);
    y += 38.;
    y += widgets::paragraph(r, px, y, what, BODY, TEXT, pw, 4) + 24.;
    widgets::text(r, px, y, "In BrewDash", SMALL, Weight::Semibold, ACCENT);
    y += 38.;
    y += widgets::paragraph(r, px, y, shows, BODY, TEXT, pw, 7) + 24.;
    if !status.is_empty() {
        widgets::text(r, px, y, "Status", SMALL, Weight::Semibold, ACCENT);
        y += 38.;
        for (i, line) in status.iter().enumerate() {
            let color = if i == 0 { TEXT } else { MUTED };
            widgets::fitted(r, px, y, line, BODY, Weight::Regular, color, pw);
            y += 40.;
        }
    }
    widgets::paragraph(r, px, panel.bottom() - 84., footer, SMALL, FAINT, pw, 2);
}

/// The info panel for one service.
fn service_panel(r: &mut Renderer, ctx: &Ctx, panel: Rect, kind: ServiceKind, footer: &str) {
    let (what, shows) = about_service(kind);
    let config = ctx.config(kind);
    let state = if ctx.settings.in_use(kind) && config.host.trim().is_empty() {
        "Not set up yet".to_owned()
    } else if config.enabled {
        format!("Enabled · {}", ctx.conn[kind.index()].short_label())
    } else {
        "Not enabled".to_owned()
    };
    info_panel(
        r,
        ctx,
        panel,
        kind_icon(kind),
        kind.name(),
        kind.tagline(),
        what,
        shows,
        &[state, format!("Default port {}", kind.default_port())],
        footer,
    );
}

/// A row of the More services list.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Extra {
    Service(ServiceKind),
    /// Switches My sites on or off.
    Sites,
}

fn extras(ctx: &Ctx) -> Vec<Extra> {
    waiting(ctx)
        .into_iter()
        .map(Extra::Service)
        .chain([Extra::Sites])
        .collect()
}

/// Services not in use, waiting to be set up, plus the My sites switch. An enabled service
/// moves to the Settings list and the menu.
#[derive(Default)]
pub struct MoreServices {
    focus: usize,
    scroll: widgets::Scroll,
}

impl Screen for MoreServices {
    fn point(&mut self, hit: crate::ui::Hit, ctx: &mut Ctx) -> bool {
        if hit.zone == crate::ui::zone::CONTENT {
            self.focus = hit.index.min(extras(ctx).len() - 1);
            return true;
        }
        false
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        let list = extras(ctx);
        self.focus = self.focus.min(list.len() - 1);
        if let Some(f) = super::common::list_move(self.focus, list.len(), key) {
            self.focus = f;
            return Action::None;
        }
        match key {
            Key::Back | Key::Left => Action::Pop,
            Key::Ok => match list[self.focus] {
                Extra::Service(kind) => {
                    Action::Push(Box::new(ServiceEdit::new(kind, ctx.config(kind).clone())))
                }
                Extra::Sites => {
                    let mut settings = ctx.settings.clone();
                    settings.sites_enabled = !settings.sites_enabled;
                    let message = if settings.sites_enabled {
                        "My sites is on: it is in the menu and on the dashboard"
                    } else {
                        "My sites is off"
                    };
                    Action::Many(vec![
                        Action::SaveSettings(Box::new(settings)),
                        Action::Toast(message.into()),
                    ])
                }
            },
            _ => Action::None,
        }
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        let x = CONTENT.x;
        widgets::heading(r, x, TOP, "More services");
        widgets::text(
            r,
            x,
            TOP + 86.,
            "Apps not in use. Once enabled, an app moves to the Settings list and the menu.",
            BODY,
            Weight::Regular,
            MUTED,
        );
        let list = extras(ctx);
        self.focus = self.focus.min(list.len() - 1);
        let top = 190.;
        let bottom = 1080. - 40.;
        let area = Rect::new(x, top, LIST_W, bottom - top);
        let focus = self.focus;
        let sites_on = ctx.settings.sites_enabled;
        super::common::list(
            r,
            area,
            list.len(),
            Some(focus),
            &mut self.scroll,
            ROW_STEP,
            |r, rect, i, focused| match list[i] {
                Extra::Service(kind) => draw_service_row(r, ctx, rect, kind, focused),
                Extra::Sites => {
                    widgets::row(r, rect, focused);
                    ctx.icons.draw(
                        r,
                        "globe-outline",
                        Rect::new(rect.x + 30., rect.y + 17., 44., 44.),
                        TEXT,
                    );
                    widgets::text(
                        r,
                        rect.x + 100.,
                        rect.y + 4.,
                        "My sites",
                        H2,
                        Weight::Semibold,
                        TEXT,
                    );
                    widgets::fitted(
                        r,
                        rect.x + 100.,
                        rect.y + 44.,
                        "Your own pages on the network · OK switches it on or off",
                        SMALL,
                        Weight::Regular,
                        MUTED,
                        520.,
                    );
                    let (label, color) = if sites_on {
                        ("On", ACCENT)
                    } else {
                        ("Off", MUTED)
                    };
                    r.rounded(
                        Rect::new(rect.right() - 330., rect.y + 31., 16., 16.),
                        8.,
                        color,
                    );
                    widgets::text(
                        r,
                        rect.right() - 304.,
                        rect.y + 24.,
                        label,
                        SMALL,
                        Weight::Regular,
                        color,
                    );
                }
            },
        );
        scroll_bar(
            r,
            x + LIST_W + 14.,
            top,
            bottom + LIFT - top,
            list.len() as f32 * ROW_STEP - 14.,
            self.scroll.offset,
        );

        // Beside the list: what the highlighted entry is.
        let panel_x = x + LIST_W + 60.;
        let panel = Rect::new(panel_x, top, CONTENT.right() - panel_x, bottom + LIFT - top);
        match list[focus] {
            Extra::Service(kind) => service_panel(
                r,
                ctx,
                panel,
                kind,
                "OK sets it up. Back returns to Settings.",
            ),
            Extra::Sites => info_panel(
                r,
                ctx,
                panel,
                "globe-outline",
                "My sites",
                "Built into BrewDash",
                SITES_WHAT,
                SITES_SHOWS,
                &[
                    if sites_on { "On" } else { "Off" }.to_owned(),
                    format!("{} sites added", ctx.settings.sites.len()),
                ],
                "OK switches it on or off.",
            ),
        }
    }
}
