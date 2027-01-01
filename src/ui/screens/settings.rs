//! Settings: the four services, their connection state, phone setup and per-field editing.
use crate::core::config::{JellyfinClient, ServiceConfig, ServiceKind, ServicePatch, mask};
use crate::domain::arr::{self, Arr, Disk, Health};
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
    scroll: widgets::Scroll,
    /// Disk space and health checks from Radarr (0) and Sonarr (1).
    disks: [Loader<Vec<Disk>>; 2],
    health: [Loader<Vec<Health>>; 2],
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

    fn issues(&self) -> Vec<(Arr, Health)> {
        [Arr::Radarr, Arr::Sonarr]
            .iter()
            .zip(&self.health)
            .flat_map(|(app, l)| l.data.iter().flatten().map(|h| (*app, h.clone())))
            .collect()
    }

    fn draw_disks(&self, r: &mut Renderer, ctx: &Ctx, rect: Rect) {
        let disks = self.disks();
        let title = if disks.is_empty() {
            "Disk space".to_owned()
        } else {
            let free: f64 = disks.iter().map(|d| d.free).sum();
            format!("{} free", format::bytes(free))
        };
        let body = widgets::card(r, ctx.icons, rect, "server-outline", "Root folders", &title);
        let step = 58.;
        let fit = ((rect.bottom() - body - 14.) / step).floor().max(1.) as usize;
        // Leave the last line for "+N more" when they do not all fit.
        let shown = if disks.len() > fit {
            fit - 1
        } else {
            disks.len()
        };
        for (n, d) in disks.iter().take(shown).enumerate() {
            let y = body + n as f32 * step;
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
        if disks.len() > shown {
            widgets::text(
                r,
                rect.x + 30.,
                body + shown as f32 * step,
                &format!("+{} more", disks.len() - shown),
                20.,
                Weight::Semibold,
                MUTED,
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

    fn draw_issues(&self, r: &mut Renderer, ctx: &Ctx, rect: Rect) {
        let issues = self.issues();
        let title = if issues.is_empty() {
            "No problems found".to_owned()
        } else {
            format!("{} to look at", issues.len())
        };
        let body = widgets::card(
            r,
            ctx.icons,
            rect,
            "warning-outline",
            "Server health",
            &title,
        );
        // Each message gets up to two lines; stop when the next would not fit.
        let line = 27.;
        let width = rect.w - 86.;
        let mut y = body;
        let mut shown = 0;
        for (app, h) in &issues {
            let lines = widgets::wrap(
                r,
                &format!("{}: {}", app.name(), h.message),
                20.,
                Weight::Regular,
                width,
                2,
            );
            let needed = lines.len() as f32 * line + 12.;
            let more_room = if shown + 1 < issues.len() { line } else { 0. };
            if y + needed + more_room > rect.bottom() - 14. {
                break;
            }
            let color = if h.level == "error" { RED } else { ORANGE };
            r.rounded(Rect::new(rect.x + 30., y + 8., 12., 12.), 6., color);
            for (i, l) in lines.iter().enumerate() {
                widgets::text(
                    r,
                    rect.x + 56.,
                    y + i as f32 * line,
                    l,
                    20.,
                    Weight::Regular,
                    TEXT,
                );
            }
            y += needed;
            shown += 1;
        }
        if issues.len() > shown {
            widgets::text(
                r,
                rect.x + 56.,
                y,
                &format!("+{} more", issues.len() - shown),
                20.,
                Weight::Semibold,
                MUTED,
            );
        }
        if issues.is_empty() {
            widgets::text(
                r,
                rect.x + 30.,
                body,
                if ctx.configured(ServiceKind::Radarr) || ctx.configured(ServiceKind::Sonarr) {
                    "Radarr and Sonarr report no health issues."
                } else {
                    "Set up Radarr or Sonarr to see their health checks."
                },
                SMALL,
                Weight::Regular,
                MUTED,
            );
        }
    }
}

/// The services in the Settings list: those switched on.
fn listed(ctx: &Ctx) -> Vec<ServiceKind> {
    ServiceKind::ALL
        .iter()
        .filter(|k| ctx.settings.get(**k).enabled)
        .copied()
        .collect()
}

/// The services waiting under More services: every one that is switched off.
fn waiting(ctx: &Ctx) -> Vec<ServiceKind> {
    ServiceKind::ALL
        .iter()
        .filter(|k| !ctx.settings.get(**k).enabled)
        .copied()
        .collect()
}

fn kind_icon(kind: ServiceKind) -> &'static str {
    match kind {
        ServiceKind::Sabnzbd => "cloud-download-outline",
        ServiceKind::Radarr => "film-outline",
        ServiceKind::Sonarr => "tv-outline",
        ServiceKind::Seerr => "seerr",
        ServiceKind::Pihole => "shield-checkmark-outline",
        ServiceKind::Adguard => "shield-outline",
        ServiceKind::Myspeed => "myspeed",
        ServiceKind::Dashdot => "server-outline",
        ServiceKind::Qbittorrent => "nav-qbittorrent",
    }
}

const ROWS_TOP: f32 = 190.;
const ROW_STEP: f32 = 104.;

/// Where the rows after the services in use sit: Online lists, Appearance and More services
/// close the list, and the phone and About buttons come below it.
#[derive(Clone, Copy)]
struct Rows {
    services: usize,
}

impl Rows {
    fn of(ctx: &Ctx) -> Self {
        Self {
            services: listed(ctx).len(),
        }
    }
    fn accounts(self) -> usize {
        self.services
    }
    fn appearance(self) -> usize {
        self.services + 1
    }
    /// The pages added to the side menu (My sites).
    fn sites(self) -> usize {
        self.services + 2
    }
    /// The last row of the list: the services that are switched off.
    fn more(self) -> usize {
        self.services + 3
    }
    fn phone(self) -> usize {
        self.services + 4
    }
    /// Beside the phone button: About and the data-source credits.
    fn about(self) -> usize {
        self.services + 5
    }
}

impl Screen for SettingsScreen {
    fn update(&mut self, ctx: &mut Ctx) {
        self.focus = self.focus.min(Rows::of(ctx).about());
        for (i, app) in [Arr::Radarr, Arr::Sonarr].into_iter().enumerate() {
            self.disks[i].poll(ctx.jobs);
            self.health[i].poll(ctx.jobs);
            let kind = match app {
                Arr::Radarr => ServiceKind::Radarr,
                Arr::Sonarr => ServiceKind::Sonarr,
            };
            if !ctx.configured(kind) {
                continue;
            }
            let c = ctx.config(kind).clone();
            if self.disks[i].due(ctx.jobs, ctx.time, 600.) {
                let c = c.clone();
                self.disks[i].request(ctx.jobs, ctx.time, move |t| arr::disk_space(t, &c, app));
            }
            if self.health[i].due(ctx.jobs, ctx.time, 300.) {
                self.health[i].request(ctx.jobs, ctx.time, move |t| arr::health(t, &c, app));
            }
        }
    }

    fn point(&mut self, hit: crate::ui::Hit, ctx: &mut Ctx) -> bool {
        if hit.zone == crate::ui::zone::CONTENT {
            self.focus = hit.index.min(Rows::of(ctx).about());
            return true;
        }
        false
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        let rows = Rows::of(ctx);
        self.focus = self.focus.min(rows.about());
        match key {
            Key::Up if self.focus == rows.about() => self.focus = rows.more(),
            Key::Up => self.focus = self.focus.saturating_sub(1),
            Key::Down => self.focus = (self.focus + 1).min(rows.phone()),
            Key::Right if self.focus == rows.phone() => self.focus = rows.about(),
            Key::Left if self.focus == rows.about() => self.focus = rows.phone(),
            Key::Left | Key::Back => return Action::FocusRail,
            Key::Ok if self.focus == rows.phone() => return Action::StartPhone,
            Key::Ok if self.focus == rows.about() => {
                return Action::Push(Box::new(super::about::About));
            }
            Key::Ok if self.focus == rows.more() => {
                if waiting(ctx).is_empty() {
                    return Action::Toast("Every service is in use".into());
                }
                return Action::Push(Box::new(MoreServices::default()));
            }
            Key::Ok if self.focus == rows.sites() => {
                return Action::Push(Box::new(super::sites::Sites::from_settings()));
            }
            Key::Ok if self.focus == rows.appearance() => {
                return Action::Push(Box::new(super::appearance::Appearance::new(ctx.settings)));
            }
            Key::Ok if self.focus == rows.accounts() => {
                return Action::Push(Box::new(AccountsEdit::new(ctx.settings)));
            }
            Key::Ok => {
                let kind = listed(ctx)[self.focus];
                return Action::Push(Box::new(ServiceEdit::new(
                    kind,
                    ctx.config(kind).clone(),
                    ctx.settings.jellyfin_client,
                )));
            }
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        let x = content().x;
        widgets::app_heading(r, ctx.icons, x, TOP, "settings-outline", "Settings");
        widgets::text(
            r,
            x,
            TOP + 86.,
            "Connect your servers. Everything stays on your network.",
            BODY,
            Weight::Regular,
            MUTED,
        );
        let w = 1000.;
        let rows = Rows::of(ctx);
        self.focus = self.focus.min(rows.about());
        // The list is longer than the screen: it scrolls to keep the focused row in view.
        let view = 1080. - ROWS_TOP - 30.;
        let (start, end) = if self.focus <= rows.more() {
            (
                self.focus as f32 * ROW_STEP,
                (self.focus + 1) as f32 * ROW_STEP,
            )
        } else {
            let below = (rows.more() + 1) as f32 * ROW_STEP;
            (below, below + 130.)
        };
        self.scroll.follow(start, end, view);
        self.scroll.step();
        let shift = self.scroll.offset;
        r.push_clip(Rect::new(
            x - 20.,
            ROWS_TOP - 10.,
            w + 40.,
            1080. - ROWS_TOP + 10.,
        ));
        for (i, kind) in listed(ctx).iter().enumerate() {
            let rect = Rect::new(x, ROWS_TOP + i as f32 * ROW_STEP - shift, w, ROW_STEP - 14.);
            let focused = self.focus == i;
            crate::ui::hit(rect, crate::ui::zone::CONTENT, i);
            widgets::row(r, rect, focused);
            let icon = kind_icon(*kind);
            ctx.icons.draw(
                r,
                icon,
                Rect::new(rect.x + 30., rect.y + 23., 44., 44.),
                TEXT,
            );
            widgets::text(
                r,
                rect.x + 100.,
                rect.y + 8.,
                kind.name(),
                H2,
                Weight::Semibold,
                TEXT,
            );
            let config = ctx.config(*kind);
            let address = if config.host.is_empty() {
                format!("{} · not set up", kind.tagline())
            } else {
                format!("{} · {}", kind.tagline(), config.display_address())
            };
            widgets::fitted(
                r,
                rect.x + 100.,
                rect.y + 50.,
                &address,
                SMALL,
                Weight::Regular,
                MUTED,
                520.,
            );
            let state = &ctx.conn[kind.index()];
            let color = state_color(state);
            r.rounded(
                Rect::new(rect.right() - 330., rect.y + 37., 16., 16.),
                8.,
                color,
            );
            widgets::fitted(
                r,
                rect.right() - 304.,
                rect.y + 30.,
                &state.short_label(),
                SMALL,
                Weight::Regular,
                color,
                284.,
            );
        }
        let accounts = Rect::new(
            x,
            ROWS_TOP + rows.accounts() as f32 * ROW_STEP - shift,
            w,
            ROW_STEP - 14.,
        );
        crate::ui::hit(accounts, crate::ui::zone::CONTENT, rows.accounts());
        widgets::row(r, accounts, self.focus == rows.accounts());
        ctx.icons.draw(
            r,
            "globe-outline",
            Rect::new(accounts.x + 30., accounts.y + 23., 44., 44.),
            TEXT,
        );
        widgets::text(
            r,
            accounts.x + 100.,
            accounts.y + 8.,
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
            accounts.y + 50.,
            &summary,
            SMALL,
            Weight::Regular,
            MUTED,
            w - 140.,
        );
        let appearance = Rect::new(
            x,
            ROWS_TOP + rows.appearance() as f32 * ROW_STEP - shift,
            w,
            ROW_STEP - 14.,
        );
        crate::ui::hit(appearance, crate::ui::zone::CONTENT, rows.appearance());
        widgets::row(r, appearance, self.focus == rows.appearance());
        ctx.icons.draw(
            r,
            "pulse-outline",
            Rect::new(appearance.x + 30., appearance.y + 23., 44., 44.),
            TEXT,
        );
        widgets::text(
            r,
            appearance.x + 100.,
            appearance.y + 8.,
            "Appearance",
            H2,
            Weight::Semibold,
            TEXT,
        );
        let style = match ctx.settings.graph_style {
            crate::core::config::GraphStyle::Bars => "Bars",
            crate::core::config::GraphStyle::Smooth => "Continuous",
        };
        widgets::fitted(
            r,
            appearance.x + 100.,
            appearance.y + 50.,
            &format!(
                "Graph style · {style} · Sidebar · {}",
                match ctx.settings.sidebar_style {
                    crate::core::config::SidebarStyle::Docked => "Docked",
                    crate::core::config::SidebarStyle::Floating => "Floating",
                }
            ),
            SMALL,
            Weight::Regular,
            MUTED,
            w - 140.,
        );
        let sites = Rect::new(
            x,
            ROWS_TOP + rows.sites() as f32 * ROW_STEP - shift,
            w,
            ROW_STEP - 14.,
        );
        crate::ui::hit(sites, crate::ui::zone::CONTENT, rows.sites());
        widgets::row(r, sites, self.focus == rows.sites());
        ctx.icons.draw(
            r,
            "globe-outline",
            Rect::new(sites.x + 30., sites.y + 23., 44., 44.),
            TEXT,
        );
        widgets::text(
            r,
            sites.x + 100.,
            sites.y + 8.,
            "My sites",
            H2,
            Weight::Semibold,
            TEXT,
        );
        let count = ctx.settings.sites.len();
        let summary = if count == 0 {
            "None added · the page shows in the side menu once you add one".to_owned()
        } else {
            format!("{count} added · shown in the side menu")
        };
        widgets::fitted(
            r,
            sites.x + 100.,
            sites.y + 50.,
            &summary,
            SMALL,
            Weight::Regular,
            MUTED,
            w - 140.,
        );
        let more = Rect::new(
            x,
            ROWS_TOP + rows.more() as f32 * ROW_STEP - shift,
            w,
            ROW_STEP - 14.,
        );
        crate::ui::hit(more, crate::ui::zone::CONTENT, rows.more());
        widgets::row(r, more, self.focus == rows.more());
        ctx.icons.draw(
            r,
            "add-circle-outline",
            Rect::new(more.x + 30., more.y + 23., 44., 44.),
            TEXT,
        );
        widgets::text(
            r,
            more.x + 100.,
            more.y + 8.,
            "More services",
            H2,
            Weight::Semibold,
            TEXT,
        );
        let off = waiting(ctx);
        let summary = if off.is_empty() {
            "Every service is in use".to_owned()
        } else {
            let names: Vec<&str> = off.iter().map(|k| k.name()).collect();
            format!("Not in use: {}", names.join(", "))
        };
        widgets::fitted(
            r,
            more.x + 100.,
            more.y + 50.,
            &summary,
            SMALL,
            Weight::Regular,
            MUTED,
            w - 140.,
        );
        let phone = Rect::new(x, more.bottom() + 24., 520., 72.);
        crate::ui::hit(phone, crate::ui::zone::CONTENT, rows.phone());
        widgets::button(
            r,
            ctx.icons,
            phone,
            "qr-code-outline",
            "Set up with your phone",
            self.focus == rows.phone(),
        );
        let about = Rect::new(phone.right() + 24., phone.y, 360., phone.h);
        crate::ui::hit(about, crate::ui::zone::CONTENT, rows.about());
        widgets::button(
            r,
            ctx.icons,
            about,
            "information-circle-outline",
            "About CouchDash",
            self.focus == rows.about(),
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
            "Scan the code with your phone to open a private page on this TV, where you can paste addresses and API keys. Keys are stored on the TV and shown masked.",
            SMALL,
            MUTED,
            w,
            3,
        );
        r.pop_clip();

        let panel_x = x + w + 60.;
        let panel_w = content().right() - panel_x;
        match ctx.phone {
            Some(url) => {
                let panel = Rect::new(panel_x, ROWS_TOP, panel_w, 680.);
                crate::ui::widgets::frost(r, panel);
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
                let lines = widgets::wrap(r, url, 18., Weight::Regular, panel.w - 80., 3);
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
                // Split panel: disk space above, health checks below.
                let total = 1080. - 40. - ROWS_TOP;
                let half = (total - 30.) / 2.;
                self.draw_disks(r, ctx, Rect::new(panel_x, ROWS_TOP, panel_w, half));
                self.draw_issues(
                    r,
                    ctx,
                    Rect::new(panel_x, ROWS_TOP + half + 30., panel_w, half),
                );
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
    /// Seerr only: which Jellyfin app the Play button opens.
    Player,
    ApiKey,
    Username,
    Password,
    Save,
}

/// The fields a service uses: dashdot, AdGuard Home and qBittorrent have no API key.
fn fields_for(kind: ServiceKind) -> Vec<Field> {
    let mut fields = vec![
        Field::Enabled,
        Field::Host,
        Field::Port,
        Field::BaseUrl,
        Field::Https,
    ];
    if kind.uses_key() {
        fields.push(Field::ApiKey);
    }
    fields.extend([Field::Username, Field::Password]);
    if kind == ServiceKind::Seerr {
        fields.push(Field::Player);
    }
    fields.push(Field::Save);
    fields
}

pub struct ServiceEdit {
    kind: ServiceKind,
    draft: ServiceConfig,
    client: JellyfinClient,
    fields: Vec<Field>,
    focus: usize,
    edited: Inbox<(usize, String)>,
    scroll: widgets::Scroll,
}

impl ServiceEdit {
    pub fn new(kind: ServiceKind, draft: ServiceConfig, client: JellyfinClient) -> Self {
        Self {
            kind,
            draft,
            client,
            fields: fields_for(kind),
            focus: 0,
            edited: inbox(),
            scroll: widgets::Scroll::default(),
        }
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
            Field::Player => self.client.name().into(),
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
            Field::ApiKey if self.kind == ServiceKind::Pihole => "App password or API token",
            Field::ApiKey if self.kind == ServiceKind::Myspeed => "Password (optional)",
            Field::ApiKey => "API key",
            Field::Username if self.kind.own_login() => "Username",
            Field::Password if self.kind.own_login() => "Password",
            Field::Username => "Proxy username",
            Field::Password => "Proxy password",
            Field::Player => "Jellyfin app",
            Field::Save => "Save and test",
        }
    }

    fn hint(&self, field: Field) -> String {
        match field {
            Field::Port => format!(
                "Empty uses 80/443 (reverse proxy). Default {}.",
                self.kind.default_port()
            ),
            Field::BaseUrl => format!("For example /{} behind a proxy, or empty.", self.kind.key()),
            Field::ApiKey if self.kind == ServiceKind::Pihole => {
                "v6: Settings > Web interface/API > App password. v5: API token.".into()
            }
            Field::ApiKey if self.kind == ServiceKind::Myspeed => {
                "Only if you set a password in MySpeed. Hold OK to clear.".into()
            }
            Field::ApiKey => "Settings > General in the app. Hold OK to clear.".into(),
            Field::Username | Field::Password if self.kind == ServiceKind::Adguard => {
                "The account you sign in to AdGuard Home with.".into()
            }
            Field::Username | Field::Password if self.kind == ServiceKind::Qbittorrent => {
                "The Web UI login. Leave empty if this TV is allowed in without one.".into()
            }
            Field::Username | Field::Password => {
                "Only if your reverse proxy asks for a login.".into()
            }
            Field::Player => {
                "OK switches. Adds a play button to titles in your Jellyfin library.".into()
            }
            _ => String::new(),
        }
    }
}

impl Screen for ServiceEdit {
    fn point(&mut self, hit: crate::ui::Hit, _ctx: &mut Ctx) -> bool {
        if hit.zone == crate::ui::zone::CONTENT {
            self.focus = hit.index.min(self.fields.len() - 1);
            return true;
        }
        false
    }

    fn update(&mut self, _ctx: &mut Ctx) {
        let edited = self.edited.borrow_mut().take();
        if let Some((index, text)) = edited {
            let patch = match self.fields[index] {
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
                _ => ServicePatch::default(),
            };
            patch.apply(&mut self.draft);
            if self.fields[index] == Field::Host && !self.draft.host.is_empty() {
                self.draft.enabled = true;
            }
        }
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        match key {
            Key::Up => self.focus = self.focus.saturating_sub(1),
            Key::Down => self.focus = (self.focus + 1).min(self.fields.len() - 1),
            Key::Back => return Action::Pop,
            // Hold OK on a secret clears it (saved only with "Save and test").
            Key::Menu if self.fields[self.focus] == Field::ApiKey => {
                self.draft.api_key.clear();
                return Action::Toast("API key cleared. Save to keep the change.".into());
            }
            Key::Menu if self.fields[self.focus] == Field::Password => {
                self.draft.password.clear();
                return Action::Toast("Password cleared. Save to keep the change.".into());
            }
            Key::Ok => {
                let field = self.fields[self.focus];
                match field {
                    Field::Enabled => self.draft.enabled = !self.draft.enabled,
                    Field::Https => self.draft.https = !self.draft.https,
                    Field::Player => {
                        let all = JellyfinClient::ALL;
                        let at = all.iter().position(|c| *c == self.client).unwrap_or(0);
                        self.client = all[(at + 1) % all.len()];
                    }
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
                        if self.kind == ServiceKind::Seerr {
                            settings.jellyfin_client = self.client;
                        }
                        return Action::Many(vec![
                            Action::SaveSettings(Box::new(settings)),
                            Action::Pop,
                            Action::Toast(format!("{} saved", self.kind.name())),
                        ]);
                    }
                    _ => {
                        let index = self.focus;
                        let initial = match field {
                            Field::ApiKey | Field::Password => String::new(),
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
        let x = content().x;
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
        for (i, field) in self.fields.iter().enumerate() {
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
        let side = Rect::new(x + 1240., top, content().right() - x - 1240., 300.);
        crate::ui::widgets::frost(r, side);
        widgets::paragraph(
            r,
            side.x + 30.,
            side.y + 30.,
            "Behind a reverse proxy on port 80, leave the port empty and set the base URL. Pasting a full address into the host field also works.",
            SMALL,
            MUTED,
            side.w - 60.,
            8,
        );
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
        let x = content().x;
        widgets::heading(r, x, TOP, "Online lists");
        widgets::paragraph(
            r,
            x,
            TOP + 86.,
            "Optional. With Seerr set up, the dashboard's trending, popular and upcoming rows come from Seerr; otherwise from TMDB, which uses the app's built-in key when there is one (enter your own to use it instead). Trakt fills most anticipated and needs your own free client ID.",
            BODY,
            MUTED,
            content().w,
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
/// The services that are switched off. OK on one opens its settings; once it is on it moves up
/// into the Settings list.
#[derive(Default)]
pub struct MoreServices {
    focus: usize,
    scroll: widgets::Scroll,
}

impl Screen for MoreServices {
    fn point(&mut self, hit: crate::ui::Hit, ctx: &mut Ctx) -> bool {
        if hit.zone == crate::ui::zone::CONTENT {
            self.focus = hit.index.min(waiting(ctx).len().saturating_sub(1));
            return true;
        }
        false
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        let off = waiting(ctx);
        if off.is_empty() {
            return Action::Pop;
        }
        self.focus = self.focus.min(off.len() - 1);
        match key {
            Key::Up => self.focus = self.focus.saturating_sub(1),
            Key::Down => self.focus = (self.focus + 1).min(off.len() - 1),
            Key::Back | Key::Left => return Action::Pop,
            Key::Ok => {
                let kind = off[self.focus];
                return Action::Push(Box::new(ServiceEdit::new(
                    kind,
                    ctx.config(kind).clone(),
                    ctx.settings.jellyfin_client,
                )));
            }
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        let x = content().x;
        let off = waiting(ctx);
        self.focus = self.focus.min(off.len().saturating_sub(1));
        widgets::heading(r, x, TOP, "More services");
        widgets::text(
            r,
            x,
            TOP + 86.,
            "Switched off for now. Set one up and it moves to the Settings list.",
            BODY,
            Weight::Regular,
            MUTED,
        );
        let w = 1000.;
        let view = 1080. - ROWS_TOP - 30.;
        self.scroll.follow(
            self.focus as f32 * ROW_STEP,
            (self.focus + 1) as f32 * ROW_STEP,
            view,
        );
        self.scroll.step();
        let shift = self.scroll.offset;
        r.push_clip(Rect::new(
            x - 20.,
            ROWS_TOP - 10.,
            w + 40.,
            1080. - ROWS_TOP + 10.,
        ));
        for (i, kind) in off.iter().enumerate() {
            let rect = Rect::new(x, ROWS_TOP + i as f32 * ROW_STEP - shift, w, ROW_STEP - 14.);
            crate::ui::hit(rect, crate::ui::zone::CONTENT, i);
            widgets::row(r, rect, self.focus == i);
            ctx.icons.draw(
                r,
                kind_icon(*kind),
                Rect::new(rect.x + 30., rect.y + 23., 44., 44.),
                TEXT,
            );
            widgets::text(
                r,
                rect.x + 100.,
                rect.y + 8.,
                kind.name(),
                H2,
                Weight::Semibold,
                TEXT,
            );
            widgets::fitted(
                r,
                rect.x + 100.,
                rect.y + 50.,
                &format!("{} · off", kind.tagline()),
                SMALL,
                Weight::Regular,
                MUTED,
                w - 140.,
            );
        }
        r.pop_clip();
    }
}
