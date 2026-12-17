//! The phone companion: a short-lived, token-protected page on the TV's LAN address for
//! entering service settings and typing text. Secrets travel phone → TV only; the page shows
//! masked keys. A second, separate kind of server only types (the keyboard's Phone button): its
//! own port, token and page, with no way to read or change settings.
use crate::core::config::{AuthKind, ServiceKind, ServicePatch, Settings, Site, local_url, mask};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{IpAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const PAGE: &str = include_str!("../../assets/companion/index.html");
const TYPE_PAGE: &str = include_str!("../../assets/companion/type.html");

/// What a companion server answers.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// The setup page: settings, sites, accounts and typing.
    Setup,
    /// The search page: typing only.
    Typing,
}
const MAX_BODY: usize = 16 * 1024;
/// The server stops after this long without a request.
const IDLE: Duration = Duration::from_secs(15 * 60);

#[derive(Default)]
struct Shared {
    snapshot: Value,
    patches: Vec<(ServiceKind, ServicePatch)>,
    typed: Vec<String>,
    tests: Vec<ServiceKind>,
    sites: Vec<Event>,
    results: Value,
}

pub struct Companion {
    pub url: String,
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
}

pub enum Event {
    Patch(ServiceKind, ServicePatch),
    Typed(String),
    Test(ServiceKind),
    AddSite(Site),
    /// New TMDB key and/or Trakt client ID (empty string clears).
    Accounts(Option<String>, Option<String>),
    RemoveSite(usize),
}

/// What the phone may see: everything except secrets, which appear masked.
pub fn snapshot(settings: &Settings) -> Value {
    let services: Vec<Value> = ServiceKind::ALL
        .iter()
        .map(|kind| {
            let c = settings.get(*kind);
            json!({
                "key": kind.key(),
                "name": kind.name(),
                "tagline": kind.tagline(),
                "defaultPort": kind.default_port(),
                "enabled": c.enabled,
                "https": c.https,
                "host": c.host,
                "port": c.port.map(|p| p.to_string()).unwrap_or_default(),
                "baseUrl": c.base_url,
                "apiKey": mask(&c.api_key),
                "hasApiKey": !c.api_key.is_empty(),
                "username": c.username,
                "hasPassword": !c.password.is_empty(),
                "auth": if kind.auth() == AuthKind::Login { "login" } else { "key" },
                "proxyLogin": *kind == ServiceKind::Nzbget,
                "proxyUsername": c.proxy_username,
                "hasProxyPassword": !c.proxy_password.is_empty(),
                "secretLabel": match *kind { ServiceKind::Pihole => "App password (v6) or API token (v5), if Pi-hole has a password", ServiceKind::Myspeed => "Password (optional)", ServiceKind::UptimeKuma => "API key (empty if Disable Auth is on)", _ => "API key" },
            })
        })
        .collect();
    json!({
        "services": services,
        "sites": settings.sites,
        "accounts": { "tmdb": mask(&settings.tmdb_key), "trakt": mask(&settings.trakt_client_id) },
    })
}

#[cfg(target_os = "emscripten")]
fn lan_ip() -> Option<IpAddr> {
    None
}

#[cfg(not(target_os = "emscripten"))]
fn lan_ip() -> Option<IpAddr> {
    if_addrs::get_if_addrs()
        .ok()?
        .into_iter()
        .filter(|i| !i.is_loopback())
        .map(|i| i.ip())
        .find(|ip| match ip {
            IpAddr::V4(v4) => v4.is_private(),
            IpAddr::V6(_) => false,
        })
}

fn token() -> String {
    let mut bytes = [0u8; 16];
    if getrandom::getrandom(&mut bytes).is_err() {
        // Fall back to time-based entropy; still unguessable enough for a 15-minute LAN page.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        bytes.copy_from_slice(&nanos.to_le_bytes());
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Constant-time comparison so the token cannot be guessed byte by byte.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0, |acc, (x, y)| acc | (x ^ y))
            == 0
}

impl Companion {
    /// The setup page.
    pub fn start(settings: &Settings) -> Result<Self, String> {
        Self::start_mode(Some(settings), Mode::Setup)
    }

    /// A typing-only page for the on-screen keyboard: a different port, token and page from
    /// the setup page.
    pub fn start_typing() -> Result<Self, String> {
        Self::start_mode(None, Mode::Typing)
    }

    fn start_mode(settings: Option<&Settings>, mode: Mode) -> Result<Self, String> {
        let ip = lan_ip().ok_or(if cfg!(target_os = "emscripten") {
            "Phone setup works on the TV only: this is the browser demo"
        } else {
            "The TV has no LAN address"
        })?;
        Self::start_at(ip, settings, mode)
    }

    fn start_at(ip: IpAddr, settings: Option<&Settings>, mode: Mode) -> Result<Self, String> {
        // Like Luma: a fresh port from the system's high ephemeral range each session.
        let listener = TcpListener::bind((ip, 0))
            .map_err(|e| format!("Could not open a port for the phone page: {e}"))?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let token = token();
        let url = format!("http://{ip}:{port}/?t={token}");
        let shared = Arc::new(Mutex::new(Shared {
            snapshot: settings.map_or(Value::Null, snapshot),
            results: json!({}),
            ..Default::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        {
            let shared = shared.clone();
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut last = Instant::now();
                while !stop.load(Ordering::Relaxed) && last.elapsed() < IDLE {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            last = Instant::now();
                            let _ = handle(stream, &token, &shared, mode);
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(100)),
                    }
                }
                stop.store(true, Ordering::Relaxed);
            });
        }
        Ok(Self { url, shared, stop })
    }

    pub fn running(&self) -> bool {
        !self.stop.load(Ordering::Relaxed)
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn update_snapshot(&self, settings: &Settings) {
        if let Ok(mut s) = self.shared.lock() {
            s.snapshot = snapshot(settings);
        }
    }

    pub fn set_result(&self, kind: ServiceKind, label: &str, ok: bool) {
        if let Ok(mut s) = self.shared.lock() {
            s.results[kind.key()] = json!({ "label": label, "ok": ok });
        }
    }

    pub fn events(&self) -> Vec<Event> {
        let Ok(mut s) = self.shared.lock() else {
            return Vec::new();
        };
        let mut out: Vec<Event> = s
            .patches
            .drain(..)
            .map(|(k, p)| Event::Patch(k, p))
            .collect();
        out.extend(s.tests.drain(..).map(Event::Test));
        out.extend(s.typed.drain(..).map(Event::Typed));
        out.append(&mut s.sites);
        out
    }
}

impl Drop for Companion {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Request {
    method: String,
    path: String,
    query: String,
    body: Vec<u8>,
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        if buf.len() > 16 * 1024 {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.lines();
    let mut first = lines.next()?.split_whitespace();
    let method = first.next()?.to_owned();
    let target = first.next()?.to_owned();
    let length = lines
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.trim().parse::<usize>().ok())
        .unwrap_or(0);
    if length > MAX_BODY {
        return None;
    }
    let mut body = buf[header_end..].to_vec();
    while body.len() < length {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(length);
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    Some(Request {
        method,
        path: path.to_owned(),
        query: query.to_owned(),
        body,
    })
}

fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)
}

fn query_token(query: &str) -> &str {
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("t="))
        .unwrap_or("")
}

/// The typing page answers only its own page and typed text; everything else is not there.
fn allowed(mode: Mode, method: &str, path: &str) -> bool {
    mode == Mode::Setup || matches!((method, path), ("GET", "/") | ("POST", "/api/type"))
}

fn handle(
    mut stream: TcpStream,
    token: &str,
    shared: &Mutex<Shared>,
    mode: Mode,
) -> std::io::Result<()> {
    let _ = stream.set_nonblocking(false);
    let Some(request) = read_request(&mut stream) else {
        return respond(&mut stream, "400 Bad Request", "text/plain", b"Bad request");
    };
    if !same(query_token(&request.query), token) {
        return respond(
            &mut stream,
            "403 Forbidden",
            "text/plain",
            b"This link has expired. Scan the QR code on the TV again.",
        );
    }
    let json_ok = |stream: &mut TcpStream, value: &Value| {
        respond(
            stream,
            "200 OK",
            "application/json",
            value.to_string().as_bytes(),
        )
    };
    if !allowed(mode, &request.method, &request.path) {
        return respond(&mut stream, "404 Not Found", "text/plain", b"Not found");
    }
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") if mode == Mode::Typing => respond(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            TYPE_PAGE.as_bytes(),
        ),
        ("GET", "/") => respond(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            PAGE.as_bytes(),
        ),
        ("GET", "/api/state") => {
            let value = shared
                .lock()
                .map(|s| {
                    let mut v = s.snapshot.clone();
                    v["results"] = s.results.clone();
                    v
                })
                .unwrap_or(Value::Null);
            json_ok(&mut stream, &value)
        }
        ("POST", "/api/service") => {
            let Ok(body) = serde_json::from_slice::<Value>(&request.body) else {
                return respond(&mut stream, "400 Bad Request", "text/plain", b"Bad JSON");
            };
            let kind = body
                .get("key")
                .and_then(Value::as_str)
                .and_then(ServiceKind::from_key);
            let patch = body
                .get("patch")
                .cloned()
                .and_then(|p| serde_json::from_value::<ServicePatch>(p).ok());
            match (kind, patch) {
                (Some(kind), Some(patch)) => {
                    if let Ok(mut s) = shared.lock() {
                        s.patches.push((kind, patch));
                        if body.get("test").and_then(Value::as_bool) == Some(true) {
                            s.tests.push(kind);
                            s.results[kind.key()] = json!({ "label": "Testing…", "ok": false });
                        }
                    }
                    json_ok(&mut stream, &json!({ "ok": true }))
                }
                _ => respond(
                    &mut stream,
                    "400 Bad Request",
                    "text/plain",
                    b"Unknown service",
                ),
            }
        }
        ("POST", "/api/sites") => {
            let body = serde_json::from_slice::<Value>(&request.body).unwrap_or(Value::Null);
            let event = match body.get("action").and_then(Value::as_str) {
                Some("add") => {
                    let name: String = body
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(60)
                        .collect();
                    let url = body.get("url").and_then(Value::as_str).unwrap_or("");
                    match local_url(url) {
                        Ok(url) => Event::AddSite(Site {
                            name: if name.trim().is_empty() {
                                "My site".into()
                            } else {
                                name
                            },
                            url,
                        }),
                        Err(error) => {
                            return respond(
                                &mut stream,
                                "400 Bad Request",
                                "text/plain; charset=utf-8",
                                error.as_bytes(),
                            );
                        }
                    }
                }
                Some("remove") => match body.get("index").and_then(Value::as_u64) {
                    Some(i) => Event::RemoveSite(i as usize),
                    None => {
                        return respond(
                            &mut stream,
                            "400 Bad Request",
                            "text/plain",
                            b"Missing index",
                        );
                    }
                },
                _ => {
                    return respond(
                        &mut stream,
                        "400 Bad Request",
                        "text/plain",
                        b"Unknown action",
                    );
                }
            };
            if let Ok(mut s) = shared.lock() {
                s.sites.push(event);
            }
            json_ok(&mut stream, &json!({ "ok": true }))
        }
        ("POST", "/api/accounts") => {
            let body = serde_json::from_slice::<Value>(&request.body).unwrap_or(Value::Null);
            let field = |name: &str| {
                body.get(name).and_then(Value::as_str).map(|v| {
                    v.trim()
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(512)
                        .collect::<String>()
                })
            };
            let (tmdb, trakt) = (field("tmdb"), field("trakt"));
            if (tmdb.is_some() || trakt.is_some())
                && let Ok(mut s) = shared.lock()
            {
                s.sites.push(Event::Accounts(tmdb, trakt));
            }
            json_ok(&mut stream, &json!({ "ok": true }))
        }
        ("POST", "/api/type") => {
            let text = serde_json::from_slice::<Value>(&request.body)
                .ok()
                .and_then(|v| v.get("text").and_then(Value::as_str).map(str::to_owned))
                .unwrap_or_default();
            let text: String = text.chars().filter(|c| !c.is_control()).take(200).collect();
            if !text.is_empty()
                && let Ok(mut s) = shared.lock()
            {
                s.typed.push(text);
            }
            json_ok(&mut stream, &json!({ "ok": true }))
        }
        _ => respond(&mut stream, "404 Not Found", "text/plain", b"Not found"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshots_never_contain_secrets() {
        let mut settings = Settings::default();
        settings.radarr.api_key = "0123456789abcdefSECRET".into();
        settings.radarr.password = "hunter2".into();
        let text = snapshot(&settings).to_string();
        assert!(!text.contains("0123456789abcdefSECRET"));
        assert!(!text.contains("hunter2"));
        assert!(
            text.contains("CRET"),
            "the last four characters identify the key"
        );
    }

    /// A plain GET against a running companion; returns the status line and the body.
    fn get(url: &str, path_and_query: &str) -> (String, String) {
        let addr = url
            .trim_start_matches("http://")
            .split('/')
            .next()
            .unwrap()
            .to_owned();
        let mut stream = TcpStream::connect(addr).unwrap();
        write!(stream, "GET {path_and_query} HTTP/1.1\r\nHost: tv\r\n\r\n").unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        let status = reply.lines().next().unwrap_or("").to_owned();
        let body = reply.split("\r\n\r\n").nth(1).unwrap_or("").to_owned();
        (status, body)
    }

    #[test]
    fn the_typing_server_serves_its_own_page_and_token_only() {
        let typing = Companion::start_at(IpAddr::from([127, 0, 0, 1]), None, Mode::Typing).unwrap();
        let setup = Companion::start_at(
            IpAddr::from([127, 0, 0, 1]),
            Some(&Settings::default()),
            Mode::Setup,
        )
        .unwrap();
        assert_ne!(typing.url, setup.url, "own port and token");
        let query = |c: &Companion| c.url.split_once('?').unwrap().1.to_owned();
        let (status, body) = get(&typing.url, &format!("/?{}", query(&typing)));
        assert!(status.contains("200"), "{status}");
        assert!(body.contains("Search on the TV"));
        let (status, _) = get(&typing.url, &format!("/api/state?{}", query(&typing)));
        assert!(
            status.contains("404"),
            "no settings on the typing page: {status}"
        );
        let (status, _) = get(&typing.url, &format!("/?{}", query(&setup)));
        assert!(
            status.contains("403"),
            "the setup token does not open it: {status}"
        );
        typing.stop();
        setup.stop();
    }

    #[test]
    fn the_typing_page_cannot_reach_settings() {
        assert!(allowed(Mode::Typing, "GET", "/"));
        assert!(allowed(Mode::Typing, "POST", "/api/type"));
        for (method, path) in [
            ("GET", "/api/state"),
            ("POST", "/api/service"),
            ("POST", "/api/sites"),
            ("POST", "/api/accounts"),
        ] {
            assert!(!allowed(Mode::Typing, method, path), "{method} {path}");
            assert!(allowed(Mode::Setup, method, path));
        }
    }

    #[test]
    fn token_comparison_and_parsing() {
        assert!(same("abc", "abc"));
        assert!(!same("abc", "abd"));
        assert!(!same("abc", "ab"));
        assert_eq!(query_token("x=1&t=tok"), "tok");
        assert_eq!(token().len(), 32);
    }
}
