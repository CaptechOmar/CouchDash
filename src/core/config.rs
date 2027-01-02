//! Per-service connection settings. Secrets (API keys, proxy passwords) are never shown in full
//! on screen and are redacted from debug output.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServiceKind {
    Sabnzbd,
    Radarr,
    Sonarr,
    Seerr,
    Pihole,
    Adguard,
    Myspeed,
    Dashdot,
    Qbittorrent,
}

/// How a service lets CouchDash in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Needs {
    /// An API key (or Pi-hole's app password).
    Key,
    /// A username (and password): the service's own account.
    Account,
    /// Nothing is required; a password or account may still be given.
    Nothing,
}

/// How many services there are (sizes the per-service state arrays).
pub const SERVICE_COUNT: usize = ServiceKind::ALL.len();

impl ServiceKind {
    /// Build order and display order.
    pub const ALL: [Self; 9] = [
        Self::Sabnzbd,
        Self::Radarr,
        Self::Sonarr,
        Self::Seerr,
        Self::Pihole,
        Self::Adguard,
        Self::Myspeed,
        Self::Dashdot,
        Self::Qbittorrent,
    ];

    pub fn needs(self) -> Needs {
        match self {
            Self::Adguard => Needs::Account,
            Self::Myspeed | Self::Dashdot | Self::Qbittorrent => Needs::Nothing,
            _ => Needs::Key,
        }
    }

    /// True when the username and password fields are the service's own login rather than a
    /// reverse proxy's.
    pub fn own_login(self) -> bool {
        matches!(self, Self::Adguard | Self::Qbittorrent)
    }

    /// True when the API key field is used (MySpeed: its optional password).
    pub fn uses_key(self) -> bool {
        !matches!(self, Self::Adguard | Self::Dashdot | Self::Qbittorrent)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Sabnzbd => "SABnzbd",
            Self::Radarr => "Radarr",
            Self::Sonarr => "Sonarr",
            Self::Seerr => "Seerr",
            Self::Pihole => "Pi-hole",
            Self::Qbittorrent => "qBittorrent",
            Self::Dashdot => "dashdot",
            Self::Myspeed => "MySpeed",
            Self::Adguard => "AdGuard Home",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Sabnzbd => "sabnzbd",
            Self::Radarr => "radarr",
            Self::Sonarr => "sonarr",
            Self::Seerr => "seerr",
            Self::Pihole => "pihole",
            Self::Qbittorrent => "qbittorrent",
            Self::Dashdot => "dashdot",
            Self::Myspeed => "myspeed",
            Self::Adguard => "adguard",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.key() == key)
    }

    pub fn index(self) -> usize {
        self as usize
    }

    /// The port each app listens on out of the box (shown as a hint, not forced).
    pub fn default_port(self) -> u16 {
        match self {
            Self::Sabnzbd => 8080,
            Self::Radarr => 7878,
            Self::Sonarr => 8989,
            Self::Seerr => 5055,
            Self::Pihole => 80,
            Self::Qbittorrent => 8080,
            Self::Dashdot => 3001,
            Self::Myspeed => 5216,
            Self::Adguard => 3000,
        }
    }

    pub fn tagline(self) -> &'static str {
        match self {
            Self::Sabnzbd => "Downloads",
            Self::Radarr => "Movies",
            Self::Sonarr => "TV shows",
            Self::Seerr => "Requests",
            Self::Pihole => "Network ad blocking",
            Self::Qbittorrent => "Torrents",
            Self::Dashdot => "Server stats",
            Self::Myspeed => "Internet speed",
            Self::Adguard => "DNS filtering",
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ServiceConfig {
    pub enabled: bool,
    pub https: bool,
    pub host: String,
    /// `None` uses the scheme's default port (80/443), as behind a reverse proxy.
    pub port: Option<u16>,
    /// Path prefix such as `/sonarr`. Empty when the app is served at the root.
    pub base_url: String,
    pub api_key: String,
    /// Optional HTTP basic auth for reverse proxies that protect the API.
    pub username: String,
    pub password: String,
}

impl std::fmt::Debug for ServiceConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServiceConfig")
            .field("enabled", &self.enabled)
            .field("https", &self.https)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("base_url", &self.base_url)
            .field("api_key", &redacted(&self.api_key))
            .field("username", &self.username)
            .field("password", &redacted(&self.password))
            .finish()
    }
}

fn redacted(value: &str) -> &'static str {
    if value.is_empty() {
        "<empty>"
    } else {
        "<redacted>"
    }
}

impl ServiceConfig {
    /// Enabled, with a valid address and an API key (the services that need one).
    pub fn configured(&self) -> bool {
        self.ready(ServiceKind::Sabnzbd)
    }

    /// Enabled, with a valid address and whatever `kind` needs to log in.
    pub fn ready(&self, kind: ServiceKind) -> bool {
        self.enabled
            && valid_host(&self.host)
            && match kind.needs() {
                Needs::Key => !self.api_key.is_empty(),
                Needs::Account => !self.username.trim().is_empty(),
                Needs::Nothing => true,
            }
    }

    /// `http(s)://host[:port]/base` without a trailing slash.
    pub fn base(&self) -> Option<String> {
        let host = self.host.trim();
        if !valid_host(host) {
            return None;
        }
        let scheme = if self.https { "https" } else { "http" };
        let base = normalize_base_url(&self.base_url)?;
        Some(match self.port {
            Some(port) => format!("{scheme}://{host}:{port}{base}"),
            None => format!("{scheme}://{host}{base}"),
        })
    }

    /// `path` starts with `/`, for example `/api/v3/system/status`.
    pub fn url(&self, path: &str) -> Option<String> {
        Some(format!("{}{path}", self.base()?))
    }

    /// Short address for display, never including credentials.
    pub fn display_address(&self) -> String {
        self.base().unwrap_or_else(|| "Not set".into())
    }

    /// Trim user input and normalise the base URL so saved settings are canonical.
    pub fn sanitize(&mut self) {
        self.host = self.host.trim().to_owned();
        // People paste whole URLs into the host field; split them up.
        for (prefix, https) in [("http://", false), ("https://", true)] {
            if let Some(rest) = self.host.strip_prefix(prefix) {
                self.https = https;
                self.host = rest.to_owned();
            }
        }
        if let Some((host, path)) = self.host.clone().split_once('/') {
            self.host = host.to_owned();
            if self.base_url.trim().is_empty() {
                self.base_url = path.to_owned();
            }
        }
        if !self.host.starts_with('[')
            && let Some((host, port)) = self.host.clone().rsplit_once(':')
            && let Ok(port) = port.parse::<u16>()
        {
            self.host = host.to_owned();
            self.port = Some(port);
        }
        if self.port == Some(0) {
            self.port = None;
        }
        self.base_url = normalize_base_url(&self.base_url).unwrap_or_default();
        self.api_key = self.api_key.trim().to_owned();
        self.username = self.username.trim().to_owned();
    }
}

/// Hostnames, IPv4 literals and bracketed IPv6 literals only: nothing that could smuggle a path,
/// credentials or a second authority into the URL.
pub fn valid_host(host: &str) -> bool {
    let host = host.trim();
    if host.is_empty() || host.len() > 253 {
        return false;
    }
    if let Some(inner) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        return inner.parse::<std::net::Ipv6Addr>().is_ok();
    }
    host.bytes()
        .all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-')
        && !host.starts_with(['.', '-'])
}

/// `"sonarr/"` → `"/sonarr"`, `"/"` or `""` → `""`. `None` for characters that do not belong in
/// a path prefix.
pub fn normalize_base_url(value: &str) -> Option<String> {
    let trimmed = value.trim().trim_matches('/');
    if trimmed.is_empty() {
        return Some(String::new());
    }
    let ok = trimmed
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || b"-._~/%".contains(&c));
    if !ok
        || trimmed
            .split('/')
            .any(|part| part == ".." || part.is_empty())
    {
        return None;
    }
    Some(format!("/{trimmed}"))
}

/// What the TV shows for a stored secret: the last four characters at most.
pub fn mask(secret: &str) -> String {
    let count = secret.chars().count();
    if count == 0 {
        "Not set".into()
    } else if count <= 6 {
        "••••••".into()
    } else {
        let tail: String = secret.chars().skip(count - 4).collect();
        format!("••••••••{tail}")
    }
}

/// How graphs are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GraphStyle {
    /// Thin bars.
    #[default]
    Bars,
    /// A continuous line with a soft fill.
    Smooth,
}

/// The blurred art behind the pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackdropStyle {
    /// The art fades from one title to the next.
    #[default]
    Fade,
    /// The art changes at once: one picture drawn, never two.
    Still,
    /// No picture, just the page colour.
    Off,
}

/// The Jellyfin app on the TV that the Play button on a Seerr title opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JellyfinClient {
    /// No button.
    #[default]
    Off,
    /// Litefin plays the title at once.
    Litefin,
    /// Native Jelly opens the title's page.
    Native,
    /// The nightly build of Native Jelly, which installs beside the normal one.
    NativeNightly,
}

impl JellyfinClient {
    pub const ALL: [Self; 4] = [Self::Off, Self::Litefin, Self::Native, Self::NativeNightly];

    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Litefin => "Litefin",
            Self::Native => "Native Jelly",
            Self::NativeNightly => "Native Jelly Nightly",
        }
    }

    /// The label of the button on a title.
    pub fn button(self) -> &'static str {
        match self {
            Self::Off => "",
            Self::Litefin => "Play in Litefin",
            Self::Native => "Open in Native Jelly",
            Self::NativeNightly => "Open in Native Jelly Nightly",
        }
    }

    /// The app to launch and the launch parameters for one title, when the client can take it.
    /// `item` is the title's id in Jellyfin as Seerr reports it.
    pub fn launch(
        self,
        series: bool,
        tmdb: i64,
        item: &str,
    ) -> Option<(&'static str, serde_json::Value)> {
        let item: String = item.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        let valid = item.len() == 32;
        match self {
            Self::Off => None,
            // Litefin falls back to the TMDB id when the item id is not one it can see.
            Self::Litefin => Some((
                "org.litefin.app",
                serde_json::json!({
                    "tmdbId": tmdb,
                    "mediaType": if series { "tv" } else { "movie" },
                    "itemId": item,
                    "play": valid,
                }),
            )),
            // Native Jelly needs the Jellyfin id and opens the page, never playback.
            Self::Native if valid => Some((
                "com.sostk.nativejelly",
                serde_json::json!({ "itemId": item }),
            )),
            Self::NativeNightly if valid => Some((
                "com.sostk.nativejelly.nightly",
                serde_json::json!({ "itemId": item }),
            )),
            Self::Native | Self::NativeNightly => None,
        }
    }
}

/// How the side menu looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SidebarStyle {
    /// A strip that reaches the edges of the screen.
    #[default]
    Docked,
    /// A rounded panel that floats inside the screen edges.
    Floating,
}

/// How far back the MySpeed page looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpeedRange {
    #[default]
    Day,
    TwoDays,
    Week,
    Month,
}

impl SpeedRange {
    pub const ALL: [Self; 4] = [Self::Day, Self::TwoDays, Self::Week, Self::Month];

    pub fn hours(self) -> i64 {
        match self {
            Self::Day => 24,
            Self::TwoDays => 48,
            Self::Week => 7 * 24,
            Self::Month => 30 * 24,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Day => "24 hours",
            Self::TwoDays => "2 days",
            Self::Week => "7 days",
            Self::Month => "30 days",
        }
    }

    /// The next range, wrapping around.
    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|r| *r == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }

    /// Long ranges are drawn as one average per day instead of every test.
    pub fn daily(self) -> bool {
        matches!(self, Self::Week | Self::Month)
    }
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub sabnzbd: ServiceConfig,
    pub radarr: ServiceConfig,
    pub sonarr: ServiceConfig,
    pub seerr: ServiceConfig,
    pub pihole: ServiceConfig,
    pub adguard: ServiceConfig,
    pub myspeed: ServiceConfig,
    pub dashdot: ServiceConfig,
    pub qbittorrent: ServiceConfig,
    /// The user's own local web pages, opened in the TV's browser.
    pub sites: Vec<Site>,
    /// TMDB API key (v3) or read access token (v4), for trending and upcoming lists.
    pub tmdb_key: String,
    /// Trakt client ID, for the most anticipated lists.
    pub trakt_client_id: String,
    /// Two-letter country for the TVmaze "airing tonight" schedule (empty: US).
    pub tv_country: String,
    /// Country for age ratings: "GB" or "US" (empty: follows the TV schedule country).
    pub rating_country: String,
    /// Dashboard card keys in the user's order (cards not listed follow in the default order).
    pub dashboard_order: Vec<String>,
    /// Dashboard cards the user hid.
    pub dashboard_hidden: Vec<String>,
    /// The Jellyfin app the Play button on a Seerr title opens.
    pub jellyfin_client: JellyfinClient,
    /// Bars or continuous lines for the graphs.
    pub graph_style: GraphStyle,
    /// Docked or floating side menu.
    pub sidebar_style: SidebarStyle,
    /// The blurred art behind the pages.
    pub backdrop: BackdropStyle,
    /// Show the frame rate in a corner while the screen moves.
    pub show_fps: bool,
    /// How far back the MySpeed page looks.
    pub myspeed_range: SpeedRange,
}

impl std::fmt::Debug for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Settings")
            .field("version", &self.version)
            .field("sabnzbd", &self.sabnzbd)
            .field("radarr", &self.radarr)
            .field("sonarr", &self.sonarr)
            .field("seerr", &self.seerr)
            .field("pihole", &self.pihole)
            .field("adguard", &self.adguard)
            .field("myspeed", &self.myspeed)
            .field("dashdot", &self.dashdot)
            .field("qbittorrent", &self.qbittorrent)
            .field("sites", &self.sites)
            .field("tmdb_key", &redacted(&self.tmdb_key))
            .field("trakt_client_id", &redacted(&self.trakt_client_id))
            .field("tv_country", &self.tv_country)
            .field("rating_country", &self.rating_country)
            .field("dashboard_order", &self.dashboard_order)
            .field("dashboard_hidden", &self.dashboard_hidden)
            .field("graph_style", &self.graph_style)
            .field("sidebar_style", &self.sidebar_style)
            .field("jellyfin_client", &self.jellyfin_client)
            .field("backdrop", &self.backdrop)
            .field("show_fps", &self.show_fps)
            .field("myspeed_range", &self.myspeed_range)
            .finish()
    }
}

impl Settings {
    /// TMDB key to use: the user's own if set, otherwise the one built into this release.
    pub fn tmdb(&self) -> String {
        let own = self.tmdb_key.trim();
        if own.is_empty() {
            super::builtin::tmdb_token().unwrap_or_default()
        } else {
            own.to_owned()
        }
    }

    /// Country whose age ratings to show: "GB" or "US". Unset follows the TV schedule
    /// country when that is the UK, otherwise US.
    pub fn rating_country(&self) -> &'static str {
        match self.rating_country.trim().to_ascii_uppercase().as_str() {
            "GB" | "UK" => "GB",
            "US" => "US",
            _ => match self.tv_country.trim().to_ascii_uppercase().as_str() {
                "GB" | "UK" => "GB",
                _ => "US",
            },
        }
    }

    /// True when TMDB lists can load (own key or built-in).
    pub fn has_tmdb(&self) -> bool {
        !self.tmdb_key.trim().is_empty() || super::builtin::tmdb_token().is_some()
    }

    pub const VERSION: u32 = 1;

    pub fn get(&self, kind: ServiceKind) -> &ServiceConfig {
        match kind {
            ServiceKind::Sabnzbd => &self.sabnzbd,
            ServiceKind::Radarr => &self.radarr,
            ServiceKind::Sonarr => &self.sonarr,
            ServiceKind::Seerr => &self.seerr,
            ServiceKind::Pihole => &self.pihole,
            ServiceKind::Adguard => &self.adguard,
            ServiceKind::Myspeed => &self.myspeed,
            ServiceKind::Dashdot => &self.dashdot,
            ServiceKind::Qbittorrent => &self.qbittorrent,
        }
    }

    /// Another service that already uses `key` (keys are unique per app, so a match means the
    /// wrong key was entered or filled in).
    pub fn key_owner(&self, kind: ServiceKind, key: &str) -> Option<ServiceKind> {
        let key = key.trim();
        if key.is_empty() {
            return None;
        }
        if kind.needs() != Needs::Key {
            return None;
        }
        ServiceKind::ALL.into_iter().find(|other| {
            *other != kind && other.needs() == Needs::Key && self.get(*other).api_key == key
        })
    }

    pub fn get_mut(&mut self, kind: ServiceKind) -> &mut ServiceConfig {
        match kind {
            ServiceKind::Sabnzbd => &mut self.sabnzbd,
            ServiceKind::Radarr => &mut self.radarr,
            ServiceKind::Sonarr => &mut self.sonarr,
            ServiceKind::Seerr => &mut self.seerr,
            ServiceKind::Pihole => &mut self.pihole,
            ServiceKind::Adguard => &mut self.adguard,
            ServiceKind::Myspeed => &mut self.myspeed,
            ServiceKind::Dashdot => &mut self.dashdot,
            ServiceKind::Qbittorrent => &mut self.qbittorrent,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Site {
    pub name: String,
    pub url: String,
}

pub const MAX_SITES: usize = 24;

/// The app ID of a site's own launcher app, built by `tools/site-apps.mjs` (keep the two in step).
pub fn site_app_id(name: &str) -> String {
    let mut slug = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug: String = slug.chars().take(24).collect();
    let slug = slug.trim_end_matches('-');
    format!(
        "app.brewdash.site.{}",
        if slug.is_empty() { "site" } else { slug }
    )
}

/// Checks a site address and returns it in canonical form. Only `http(s)://` addresses on the
/// local network are accepted: private, loopback or link-local IPs, or local hostnames
/// (`.local`, `.lan`, `.home`, `.home.arpa`, `.internal`, or a name without dots).
pub fn local_url(input: &str) -> Result<String, &'static str> {
    let input = input.trim();
    let (https, rest) = if let Some(rest) = input.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = input.strip_prefix("http://") {
        (false, rest)
    } else if input.contains("://") {
        return Err("Only http and https addresses are allowed");
    } else {
        (false, input)
    };
    let (authority, path) = match rest.find(['/', '?', '#']) {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    if authority.contains('@') {
        return Err("Addresses with a login in them are not allowed");
    }
    let (host, port) = if let Some(inner) = authority.strip_prefix('[') {
        let (h, after) = inner.split_once(']').ok_or("Invalid IPv6 address")?;
        (format!("[{h}]"), after.strip_prefix(':'))
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => (h.to_owned(), Some(p)),
            None => (authority.to_owned(), None),
        }
    };
    if let Some(p) = port
        && p.parse::<u16>().map_or(true, |p| p == 0)
    {
        return Err("The port must be a number from 1 to 65535");
    }
    if !valid_host(&host) {
        return Err("Enter an IP address or hostname");
    }
    if !is_local_host(&host) {
        return Err("Only addresses on your local network are allowed");
    }
    if path.chars().any(|c| c.is_control() || c == ' ') {
        return Err("The address contains spaces or invalid characters");
    }
    let scheme = if https { "https" } else { "http" };
    let port = port.map(|p| format!(":{p}")).unwrap_or_default();
    let path = if path.is_empty() { "/" } else { path };
    Ok(format!(
        "{scheme}://{}{port}{path}",
        host.to_ascii_lowercase()
    ))
}

pub fn is_local_host(host: &str) -> bool {
    use std::net::IpAddr;
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = bare.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => v4.is_private() || v4.is_loopback() || v4.is_link_local(),
            IpAddr::V6(v6) => {
                v6.is_loopback()
                    || (v6.segments()[0] & 0xfe00) == 0xfc00
                    || (v6.segments()[0] & 0xffc0) == 0xfe80
            }
        };
    }
    // A dotted all-number name that did not parse is not a hostname.
    if bare
        .split('.')
        .all(|part| part.chars().all(|c| c.is_ascii_digit()))
    {
        return false;
    }
    let lower = bare.to_ascii_lowercase();
    !lower.contains('.')
        || [
            ".local",
            ".lan",
            ".home",
            ".home.arpa",
            ".internal",
            ".localdomain",
        ]
        .iter()
        .any(|suffix| lower.ends_with(suffix))
}

/// A change sent from the phone page. `None` keeps the stored value, so secrets never need to
/// travel back to the phone.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ServicePatch {
    pub enabled: Option<bool>,
    pub https: Option<bool>,
    pub host: Option<String>,
    pub port: Option<String>,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub clear_api_key: bool,
    pub clear_password: bool,
}

impl ServicePatch {
    pub fn apply(&self, config: &mut ServiceConfig) {
        let limit = |s: &String| s.chars().take(512).collect::<String>();
        if let Some(v) = self.enabled {
            config.enabled = v;
        }
        if let Some(v) = self.https {
            config.https = v;
        }
        if let Some(v) = &self.host {
            config.host = limit(v);
        }
        if let Some(v) = &self.port {
            config.port = v.trim().parse::<u16>().ok().filter(|p| *p != 0);
        }
        if let Some(v) = &self.base_url {
            config.base_url = limit(v);
        }
        if self.clear_api_key {
            config.api_key.clear();
        } else if let Some(v) = self.api_key.as_ref().filter(|v| !v.trim().is_empty()) {
            config.api_key = limit(v);
        }
        if let Some(v) = &self.username {
            config.username = limit(v);
        }
        if self.clear_password {
            config.password.clear();
        } else if let Some(v) = self.password.as_ref().filter(|v| !v.is_empty()) {
            config.password = limit(v);
        }
        config.sanitize();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_jellyfin_client_is_given_what_it_can_use() {
        let id = "0a1b2c3d-4e5f-6071-8293-a4b5c6d7e8f9";
        let (app, params) = JellyfinClient::Litefin.launch(false, 603, id).unwrap();
        assert_eq!(app, "org.litefin.app");
        assert_eq!(params["itemId"], "0a1b2c3d4e5f60718293a4b5c6d7e8f9");
        assert_eq!(
            (params["mediaType"].as_str(), params["play"].as_bool()),
            (Some("movie"), Some(true))
        );
        let (app, params) = JellyfinClient::Native.launch(true, 1, id).unwrap();
        assert_eq!(app, "com.sostk.nativejelly");
        assert_eq!(
            params,
            serde_json::json!({ "itemId": "0a1b2c3d4e5f60718293a4b5c6d7e8f9" })
        );
        // Litefin still opens the title when the id is no good; Native Jelly cannot.
        assert_eq!(
            JellyfinClient::Litefin.launch(true, 9, "x").unwrap().1["play"],
            false
        );
        assert!(JellyfinClient::Native.launch(false, 9, "x").is_none());
        let (app, params) = JellyfinClient::NativeNightly.launch(false, 1, id).unwrap();
        assert_eq!(app, "com.sostk.nativejelly.nightly");
        assert_eq!(params["itemId"], "0a1b2c3d4e5f60718293a4b5c6d7e8f9");
        assert!(JellyfinClient::Off.launch(false, 9, id).is_none());
    }

    use super::*;

    #[test]
    fn own_tmdb_key_beats_the_built_in_one() {
        let settings = Settings {
            tmdb_key: "  own-key ".into(),
            ..Default::default()
        };
        assert_eq!(settings.tmdb(), "own-key");
        assert!(settings.has_tmdb());
        let blank = Settings::default();
        assert_eq!(
            blank.has_tmdb(),
            crate::core::builtin::tmdb_token().is_some()
        );
        assert_eq!(
            blank.tmdb(),
            crate::core::builtin::tmdb_token().unwrap_or_default()
        );
    }

    #[test]
    fn site_app_ids_match_the_build_script() {
        assert_eq!(
            site_app_id("Home Assistant"),
            "app.brewdash.site.home-assistant"
        );
        assert_eq!(
            site_app_id("  NAS (admin)!  "),
            "app.brewdash.site.nas-admin"
        );
        assert_eq!(site_app_id("Caf\u{e9}"), "app.brewdash.site.caf");
        assert_eq!(site_app_id("***"), "app.brewdash.site.site");
        assert_eq!(
            site_app_id("a very long site name that goes on"),
            "app.brewdash.site.a-very-long-site-name-th"
        );
    }

    fn sample() -> ServiceConfig {
        ServiceConfig {
            enabled: true,
            host: "192.168.1.20".into(),
            base_url: "sonarr/".into(),
            api_key: "0123456789abcdef".into(),
            ..Default::default()
        }
    }

    #[test]
    fn base_url_joins_scheme_host_port_and_prefix() {
        let mut c = sample();
        assert_eq!(c.base().unwrap(), "http://192.168.1.20/sonarr");
        c.port = Some(8989);
        c.https = true;
        c.base_url = String::new();
        assert_eq!(
            c.url("/api/v3/system/status").unwrap(),
            "https://192.168.1.20:8989/api/v3/system/status"
        );
    }

    #[test]
    fn rejects_hosts_that_could_inject_authority_or_path() {
        for bad in ["", "a b", "user@host", "host/x", "host?x", "-x", "[zz]"] {
            assert!(!valid_host(bad), "{bad}");
        }
        for good in ["192.168.1.2", "nas.local", "[::1]", "my-server"] {
            assert!(valid_host(good), "{good}");
        }
        assert_eq!(normalize_base_url("/a/../b"), None);
        assert_eq!(normalize_base_url("/"), Some(String::new()));
    }

    #[test]
    fn sanitize_splits_pasted_urls() {
        let mut c = ServiceConfig {
            host: " https://nas.local:8443/radarr/ ".into(),
            ..Default::default()
        };
        c.sanitize();
        assert!(c.https);
        assert_eq!(c.host, "nas.local");
        assert_eq!(c.port, Some(8443));
        assert_eq!(c.base_url, "/radarr");
    }

    #[test]
    fn masks_show_only_the_last_four_characters() {
        assert_eq!(mask(""), "Not set");
        assert_eq!(mask("abc"), "••••••");
        assert_eq!(mask("0123456789a1b2"), "••••••••a1b2");
        let debug = format!("{:?}", sample());
        assert!(!debug.contains("0123456789abcdef"));
    }

    #[test]
    fn addresses_have_exactly_one_slash_between_parts() {
        let mut c = sample();
        c.port = Some(7878);
        for (base, expected) in [
            ("", "http://192.168.1.20:7878/api/v3/system/status"),
            ("/", "http://192.168.1.20:7878/api/v3/system/status"),
            (
                "radarr",
                "http://192.168.1.20:7878/radarr/api/v3/system/status",
            ),
            (
                "/radarr/",
                "http://192.168.1.20:7878/radarr/api/v3/system/status",
            ),
            (
                " /radarr ",
                "http://192.168.1.20:7878/radarr/api/v3/system/status",
            ),
        ] {
            c.base_url = base.into();
            assert_eq!(
                c.url("/api/v3/system/status").unwrap(),
                expected,
                "base {base:?}"
            );
        }
        c.port = None;
        c.base_url = String::new();
        assert_eq!(
            c.url("/api/v3/queue").unwrap(),
            "http://192.168.1.20/api/v3/queue"
        );
    }

    #[test]
    fn clearing_then_entering_a_key_replaces_it() {
        let mut c = sample();
        ServicePatch {
            clear_api_key: true,
            ..Default::default()
        }
        .apply(&mut c);
        assert!(c.api_key.is_empty());
        ServicePatch {
            api_key: Some(" newkey0123456789 ".into()),
            ..Default::default()
        }
        .apply(&mut c);
        assert_eq!(c.api_key, "newkey0123456789", "trimmed and stored");
        // Replacing directly, without clearing first, works too.
        ServicePatch {
            api_key: Some("another0123456789".into()),
            ..Default::default()
        }
        .apply(&mut c);
        assert_eq!(c.api_key, "another0123456789");
        // Clear wins over a value sent in the same change.
        ServicePatch {
            clear_api_key: true,
            api_key: Some("x".into()),
            ..Default::default()
        }
        .apply(&mut c);
        assert!(c.api_key.is_empty());
    }

    #[test]
    fn finds_a_key_that_belongs_to_another_service() {
        let mut s = Settings::default();
        s.sabnzbd.api_key = "0123456789abcdef".into();
        assert_eq!(
            s.key_owner(ServiceKind::Radarr, " 0123456789abcdef "),
            Some(ServiceKind::Sabnzbd)
        );
        assert_eq!(s.key_owner(ServiceKind::Sabnzbd, "0123456789abcdef"), None);
        assert_eq!(s.key_owner(ServiceKind::Radarr, ""), None);
    }

    #[test]
    fn sites_must_stay_on_the_local_network() {
        assert_eq!(
            local_url("192.168.1.30:8080").unwrap(),
            "http://192.168.1.30:8080/"
        );
        assert_eq!(
            local_url("https://NAS.local/admin").unwrap(),
            "https://nas.local/admin"
        );
        assert_eq!(
            local_url("http://[fd00::5]:81/x").unwrap(),
            "http://[fd00::5]:81/x"
        );
        assert!(local_url("pihole").is_ok());
        for bad in [
            "http://8.8.8.8/",
            "https://example.com",
            "ftp://192.168.1.2",
            "http://user@192.168.1.2",
            "http://192.168.1.2:99999",
            "http://10.0.0.1/a b",
            "http://999.1.1.1",
            "http://[2001:db8::1]/",
        ] {
            assert!(local_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn patches_keep_secrets_unless_replaced_or_cleared() {
        let mut c = sample();
        ServicePatch {
            api_key: Some(String::new()),
            host: Some("10.0.0.2".into()),
            ..Default::default()
        }
        .apply(&mut c);
        assert_eq!(c.api_key, "0123456789abcdef");
        assert_eq!(c.host, "10.0.0.2");
        ServicePatch {
            clear_api_key: true,
            ..Default::default()
        }
        .apply(&mut c);
        assert!(c.api_key.is_empty());
    }
}
