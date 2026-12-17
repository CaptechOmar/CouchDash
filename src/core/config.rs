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
}

/// How an app is signed in to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthKind {
    /// An API key; username and password are only for a reverse proxy.
    Key,
    /// The app's own username and password (no API key).
    Login,
}

impl ServiceKind {
    /// Build order and display order.
    pub const ALL: [Self; 16] = [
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
    ];

    /// The services listed directly in Settings.
    pub const CORE: [Self; 5] = [
        Self::Sabnzbd,
        Self::Radarr,
        Self::Sonarr,
        Self::Seerr,
        Self::Pihole,
    ];

    /// Further apps, listed under "More services" in Settings and shown in the rail only once
    /// enabled.
    pub const MORE: [Self; 11] = [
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
    ];

    pub fn is_more(self) -> bool {
        Self::MORE.contains(&self)
    }

    pub fn auth(self) -> AuthKind {
        match self {
            Self::Nzbget
            | Self::Qbittorrent
            | Self::Transmission
            | Self::Deluge
            | Self::Dashdot
            | Self::Adguard => AuthKind::Login,
            _ => AuthKind::Key,
        }
    }

    /// A login app that can run without a username: Transmission ships with no login at all,
    /// Deluge's Web UI has a password only, dashdot has no login (the fields are for a reverse
    /// proxy), qBittorrent can skip its login for chosen local addresses, NZBGet turns its
    /// login off with an empty ControlPassword, and AdGuard Home can run with no users.
    pub fn login_optional(self) -> bool {
        matches!(
            self,
            Self::Transmission
                | Self::Deluge
                | Self::Dashdot
                | Self::Qbittorrent
                | Self::Nzbget
                | Self::Adguard
        )
    }

    /// An API-key app whose key may stay empty: MySpeed has no key, only an optional password
    /// (kept in the key field and sent in its `password` headers); Pi-hole runs without a
    /// password when none is set; Uptime Kuma's metrics are open with "Disable Auth" on.
    pub fn key_optional(self) -> bool {
        matches!(self, Self::Myspeed | Self::Pihole | Self::UptimeKuma)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Sabnzbd => "SABnzbd",
            Self::Radarr => "Radarr",
            Self::Sonarr => "Sonarr",
            Self::Seerr => "Seerr",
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
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Sabnzbd => "sabnzbd",
            Self::Radarr => "radarr",
            Self::Sonarr => "sonarr",
            Self::Seerr => "seerr",
            Self::Pihole => "pihole",
            Self::Nzbget => "nzbget",
            Self::Qbittorrent => "qbittorrent",
            Self::Prowlarr => "prowlarr",
            Self::Tautulli => "tautulli",
            Self::Bazarr => "bazarr",
            Self::Transmission => "transmission",
            Self::Deluge => "deluge",
            Self::UptimeKuma => "uptimekuma",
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
            Self::Nzbget => 6789,
            Self::Qbittorrent => 8080,
            Self::Prowlarr => 9696,
            Self::Tautulli => 8181,
            Self::Bazarr => 6767,
            Self::Transmission => 9091,
            Self::Deluge => 8112,
            Self::UptimeKuma => 3001,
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
            Self::Nzbget => "Usenet downloads",
            Self::Qbittorrent => "Torrent downloads",
            Self::Prowlarr => "Indexers",
            Self::Tautulli => "Watch activity",
            Self::Bazarr => "Subtitles",
            Self::Transmission => "Torrent downloads",
            Self::Deluge => "Torrent downloads",
            Self::UptimeKuma => "Service uptime",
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
    /// A reverse proxy's login, only for apps that accept their own login in `X-Authorization`
    /// (NZBGet). For every other app `username`/`password` are the proxy login.
    pub proxy_username: String,
    pub proxy_password: String,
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
            .field("proxy_username", &self.proxy_username)
            .field("proxy_password", &redacted(&self.proxy_password))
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
    pub fn configured(&self) -> bool {
        self.enabled && valid_host(&self.host) && !self.api_key.is_empty()
    }

    /// Like `configured`, for the app's own sign-in: a key, or a username for login apps.
    pub fn configured_for(&self, kind: ServiceKind) -> bool {
        match kind.auth() {
            AuthKind::Key if kind.key_optional() => self.enabled && valid_host(&self.host),
            AuthKind::Key => self.configured(),
            AuthKind::Login => {
                self.enabled
                    && valid_host(&self.host)
                    && (kind.login_optional() || !self.username.is_empty())
            }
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
        self.proxy_username = self.proxy_username.trim().to_owned();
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

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub sabnzbd: ServiceConfig,
    pub radarr: ServiceConfig,
    pub sonarr: ServiceConfig,
    pub seerr: ServiceConfig,
    pub pihole: ServiceConfig,
    pub nzbget: ServiceConfig,
    pub qbittorrent: ServiceConfig,
    pub prowlarr: ServiceConfig,
    pub tautulli: ServiceConfig,
    pub bazarr: ServiceConfig,
    pub transmission: ServiceConfig,
    pub deluge: ServiceConfig,
    pub uptimekuma: ServiceConfig,
    pub dashdot: ServiceConfig,
    pub myspeed: ServiceConfig,
    pub adguard: ServiceConfig,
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
    /// Dashboard card widths the user chose: key → true for half width, false for full.
    /// Cards not listed use their default width.
    pub dashboard_half: std::collections::BTreeMap<String, bool>,
    /// My sites (own pages opened in the TV's browser) is off until switched on under
    /// Settings → More services.
    pub sites_enabled: bool,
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
            .field("nzbget", &self.nzbget)
            .field("qbittorrent", &self.qbittorrent)
            .field("prowlarr", &self.prowlarr)
            .field("tautulli", &self.tautulli)
            .field("bazarr", &self.bazarr)
            .field("transmission", &self.transmission)
            .field("deluge", &self.deluge)
            .field("uptimekuma", &self.uptimekuma)
            .field("dashdot", &self.dashdot)
            .field("myspeed", &self.myspeed)
            .field("adguard", &self.adguard)
            .field("sites", &self.sites)
            .field("tmdb_key", &redacted(&self.tmdb_key))
            .field("trakt_client_id", &redacted(&self.trakt_client_id))
            .field("tv_country", &self.tv_country)
            .field("rating_country", &self.rating_country)
            .field("dashboard_order", &self.dashboard_order)
            .field("dashboard_hidden", &self.dashboard_hidden)
            .field("dashboard_half", &self.dashboard_half)
            .field("sites_enabled", &self.sites_enabled)
            .finish()
    }
}

impl Settings {
    /// Whether a service is in use: it gets a row in Settings and an entry in the menu, rather
    /// than waiting under More services. An enabled service is in use. So is one of the main
    /// five that was never set up, as long as no extra app is enabled: a fresh install starts
    /// with the main five, and once someone enables, say, NZBGet instead of SABnzbd, the unused
    /// SABnzbd moves to More services. A service switched off after being set up moves there
    /// too.
    pub fn in_use(&self, kind: ServiceKind) -> bool {
        let config = self.get(kind);
        config.enabled
            || (ServiceKind::CORE.contains(&kind)
                && config.host.trim().is_empty()
                && !ServiceKind::MORE.iter().any(|k| self.get(*k).enabled))
    }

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
            ServiceKind::Nzbget => &self.nzbget,
            ServiceKind::Qbittorrent => &self.qbittorrent,
            ServiceKind::Prowlarr => &self.prowlarr,
            ServiceKind::Tautulli => &self.tautulli,
            ServiceKind::Bazarr => &self.bazarr,
            ServiceKind::Transmission => &self.transmission,
            ServiceKind::Deluge => &self.deluge,
            ServiceKind::UptimeKuma => &self.uptimekuma,
            ServiceKind::Dashdot => &self.dashdot,
            ServiceKind::Myspeed => &self.myspeed,
            ServiceKind::Adguard => &self.adguard,
        }
    }

    /// Another service that already uses `key` (keys are unique per app, so a match means the
    /// wrong key was entered or filled in).
    pub fn key_owner(&self, kind: ServiceKind, key: &str) -> Option<ServiceKind> {
        let key = key.trim();
        if key.is_empty() {
            return None;
        }
        ServiceKind::ALL.into_iter().find(|other| {
            *other != kind
                && other.auth() == AuthKind::Key
                && !other.key_optional()
                && self.get(*other).api_key == key
        })
    }

    pub fn get_mut(&mut self, kind: ServiceKind) -> &mut ServiceConfig {
        match kind {
            ServiceKind::Sabnzbd => &mut self.sabnzbd,
            ServiceKind::Radarr => &mut self.radarr,
            ServiceKind::Sonarr => &mut self.sonarr,
            ServiceKind::Seerr => &mut self.seerr,
            ServiceKind::Pihole => &mut self.pihole,
            ServiceKind::Nzbget => &mut self.nzbget,
            ServiceKind::Qbittorrent => &mut self.qbittorrent,
            ServiceKind::Prowlarr => &mut self.prowlarr,
            ServiceKind::Tautulli => &mut self.tautulli,
            ServiceKind::Bazarr => &mut self.bazarr,
            ServiceKind::Transmission => &mut self.transmission,
            ServiceKind::Deluge => &mut self.deluge,
            ServiceKind::UptimeKuma => &mut self.uptimekuma,
            ServiceKind::Dashdot => &mut self.dashdot,
            ServiceKind::Myspeed => &mut self.myspeed,
            ServiceKind::Adguard => &mut self.adguard,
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
    pub proxy_username: Option<String>,
    pub proxy_password: Option<String>,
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
        if let Some(v) = &self.proxy_username {
            config.proxy_username = limit(v);
        }
        if let Some(v) = self.proxy_password.as_ref().filter(|v| !v.is_empty()) {
            config.proxy_password = limit(v);
        }
        config.sanitize();
    }
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn services_in_use_follow_what_was_set_up() {
        // A fresh install shows the main five and nothing else.
        let mut s = Settings::default();
        assert!(ServiceKind::CORE.iter().all(|k| s.in_use(*k)));
        assert!(!s.in_use(ServiceKind::Nzbget));
        // Someone who uses NZBGet instead of SABnzbd: the unused SABnzbd moves away.
        s.nzbget.enabled = true;
        assert!(s.in_use(ServiceKind::Nzbget));
        assert!(!s.in_use(ServiceKind::Sabnzbd));
        // A main service that was set up and then switched off moves away too.
        let mut s = Settings::default();
        s.pihole.host = "192.168.1.20".into();
        s.pihole.enabled = false;
        assert!(!s.in_use(ServiceKind::Pihole));
        s.pihole.enabled = true;
        assert!(s.in_use(ServiceKind::Pihole));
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
    fn myspeed_works_without_a_password_and_is_not_a_key_owner() {
        let mut s = Settings::default();
        s.myspeed.enabled = true;
        s.myspeed.host = "192.168.1.20".into();
        assert!(s.myspeed.configured_for(ServiceKind::Myspeed));
        assert!(
            !s.myspeed.configured_for(ServiceKind::Radarr),
            "other apps still need a key"
        );
        s.myspeed.api_key = "0123456789abcdef".into();
        assert_eq!(s.key_owner(ServiceKind::Radarr, "0123456789abcdef"), None);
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
