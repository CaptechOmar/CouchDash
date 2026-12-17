//! Minimal blocking HTTP client for LAN services. Runs on worker threads only.
use crate::core::config::ServiceConfig;
#[cfg(not(target_os = "emscripten"))]
use base64::Engine;
#[cfg(not(target_os = "emscripten"))]
use std::{io::Read, time::Duration};

pub const RESPONSE_LIMIT: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Delete,
}

/// How the API key travels: a header for the *arr apps and Seerr, a query parameter for SABnzbd
/// (added by the caller), or not at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAuth {
    Header,
    /// `Authorization: Bearer <key>` (TMDB read access tokens).
    Bearer,
    /// Trakt's `trakt-api-key` client ID header.
    Trakt,
    /// MySpeed's optional password, sent as `x-password` (URL-encoded) and `password`.
    Password,
    None,
}

#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub location: Option<String>,
    pub content_type: String,
    pub basic_challenge: bool,
    /// Every response header, names in lower case (`set-cookie` may repeat).
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// A request body for `Transport::send_with`.
#[derive(Clone, Copy, Debug)]
pub enum Body<'a> {
    None,
    Json(&'a serde_json::Value),
    /// `application/x-www-form-urlencoded`.
    Form(&'a [(&'a str, &'a str)]),
}

/// Percent-encodes one form or query component.
pub fn form_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn form_encode(fields: &[(&str, &str)]) -> String {
    fields
        .iter()
        .map(|(k, v)| format!("{}={}", form_escape(k), form_escape(v)))
        .collect::<Vec<_>>()
        .join("&")
}

impl Response {
    /// The first header with this (lower-case) name.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// Every value of this (lower-case) header.
    pub fn header_all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.headers
            .iter()
            .filter(move |(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn json(&self) -> Option<serde_json::Value> {
        serde_json::from_slice(&self.body).ok()
    }

    pub fn looks_like_html(&self) -> bool {
        self.content_type.contains("text/html")
            || self
                .body
                .iter()
                .skip_while(|b| b.is_ascii_whitespace())
                .take(1)
                .any(|b| *b == b'<')
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpError {
    InvalidAddress,
    HostNotFound,
    ConnectionFailed,
    Timeout,
    Tls(String),
    TooLarge,
    Other(String),
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidAddress => write!(f, "The address is incomplete or invalid"),
            Self::HostNotFound => write!(f, "Host not found"),
            Self::ConnectionFailed => {
                write!(f, "Could not connect (wrong IP or port, or server down)")
            }
            Self::Timeout => write!(f, "The server did not answer in time"),
            Self::Tls(e) => write!(f, "HTTPS failed: {e}"),
            Self::TooLarge => write!(f, "The response was too large"),
            Self::Other(e) => write!(f, "{e}"),
        }
    }
}

#[cfg(not(target_os = "emscripten"))]
#[derive(Clone)]
pub struct Client {
    agent: ureq::Agent,
}

#[cfg(not(target_os = "emscripten"))]
impl Client {
    pub fn new(timeout: Duration) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
            // A redirect usually means a wrong base URL or http/https; report it instead of
            // replaying the API key to wherever it points.
            .max_redirects(0)
            .proxy(None)
            // A generic name only: public APIs ask clients to identify the app, not the user.
            .user_agent(concat!("BrewDash/", env!("CARGO_PKG_VERSION")))
            .build()
            .new_agent();
        Self { agent }
    }

    pub fn send(
        &self,
        method: Method,
        config: &ServiceConfig,
        path_and_query: &str,
        auth: KeyAuth,
        body: Option<&serde_json::Value>,
    ) -> Result<Response, HttpError> {
        let mut headers: Vec<(String, String)> = vec![("Accept".into(), "application/json".into())];
        if !config.api_key.is_empty() {
            match auth {
                KeyAuth::Header => headers.push(("X-Api-Key".into(), config.api_key.clone())),
                KeyAuth::Bearer => {
                    headers.push(("Authorization".into(), format!("Bearer {}", config.api_key)))
                }
                KeyAuth::Trakt => {
                    headers.push(("trakt-api-key".into(), config.api_key.clone()));
                    headers.push(("trakt-api-version".into(), "2".into()));
                }
                KeyAuth::Password => {
                    headers.push((
                        "x-password".into(),
                        crate::domain::api::query_escape(&config.api_key),
                    ));
                    if config.api_key.is_ascii() {
                        headers.push(("password".into(), config.api_key.clone()));
                    }
                }
                KeyAuth::None => {}
            }
        }
        headers.extend(
            login_headers(config)
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v)),
        );
        let body = body.map(Body::Json).unwrap_or(Body::None);
        self.execute(method, config, path_and_query, &headers, body)
    }

    /// The raw request: exactly the given headers (no key, no login), any body type.
    pub fn execute(
        &self,
        method: Method,
        config: &ServiceConfig,
        path_and_query: &str,
        headers: &[(String, String)],
        body: Body<'_>,
    ) -> Result<Response, HttpError> {
        let url = config
            .url(path_and_query)
            .ok_or(HttpError::InvalidAddress)?;
        let result = match method {
            Method::Get | Method::Delete => {
                let mut request = if method == Method::Get {
                    self.agent.get(&url)
                } else {
                    self.agent.delete(&url)
                };
                for (name, value) in headers {
                    request = request.header(name.as_str(), value.as_str());
                }
                request.call()
            }
            Method::Post | Method::Put => {
                let mut request = if method == Method::Post {
                    self.agent.post(&url)
                } else {
                    self.agent.put(&url)
                };
                for (name, value) in headers {
                    request = request.header(name.as_str(), value.as_str());
                }
                let (content_type, bytes) = match body {
                    Body::Form(fields) => (
                        "application/x-www-form-urlencoded",
                        form_encode(fields).into_bytes(),
                    ),
                    Body::Json(v) => ("application/json", v.to_string().into_bytes()),
                    Body::None => ("application/json", Vec::new()),
                };
                request
                    .header("Content-Type", content_type)
                    .send(&bytes[..])
            }
        };
        let mut response = result.map_err(map_error)?;
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned)
        };
        let location = header("location");
        let content_type = header("content-type").unwrap_or_default();
        let basic_challenge =
            header("www-authenticate").is_some_and(|v| v.to_ascii_lowercase().starts_with("basic"));
        let status = response.status().as_u16();
        let headers_out: Vec<(String, String)> = response
            .headers()
            .iter()
            .filter_map(|(k, v)| Some((k.as_str().to_owned(), v.to_str().ok()?.to_owned())))
            .collect();
        let mut bytes = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take(RESPONSE_LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| HttpError::Other(e.to_string()))?;
        if bytes.len() > RESPONSE_LIMIT {
            return Err(HttpError::TooLarge);
        }
        Ok(Response {
            status,
            location,
            content_type,
            basic_challenge,
            headers: headers_out,
            body: bytes,
        })
    }
}

/// The login headers: a reverse proxy's login in `Authorization`; an app that takes its own
/// login in `X-Authorization` (NZBGet) puts it there while a proxy login is set.
#[cfg(not(target_os = "emscripten"))]
fn login_headers(config: &ServiceConfig) -> Vec<(&'static str, String)> {
    let basic = |user: &str, pass: &str| {
        let token = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}"));
        format!("Basic {token}")
    };
    let mut out = Vec::new();
    if !config.proxy_username.is_empty() {
        out.push((
            "Authorization",
            basic(&config.proxy_username, &config.proxy_password),
        ));
        if !config.username.is_empty() {
            out.push(("X-Authorization", basic(&config.username, &config.password)));
        }
    } else if !config.username.is_empty() {
        out.push(("Authorization", basic(&config.username, &config.password)));
    }
    out
}

#[cfg(all(test, not(target_os = "emscripten")))]
mod tests {
    use super::*;

    fn cfg(user: &str, proxy: &str) -> ServiceConfig {
        ServiceConfig {
            username: user.into(),
            password: "pw".into(),
            proxy_username: proxy.into(),
            proxy_password: "ppw".into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_single_login_goes_in_authorization() {
        let h = login_headers(&cfg("u", ""));
        assert_eq!(h.len(), 1);
        assert_eq!(h[0], ("Authorization", "Basic dTpwdw==".to_owned()));
        assert!(login_headers(&cfg("", "")).is_empty());
    }

    #[test]
    fn a_proxy_login_takes_authorization_and_the_app_login_x_authorization() {
        let h = login_headers(&cfg("u", "p"));
        assert_eq!(h[0], ("Authorization", "Basic cDpwcHc=".to_owned()));
        assert_eq!(h[1], ("X-Authorization", "Basic dTpwdw==".to_owned()));
        // A proxy login alone still goes out as Authorization.
        assert_eq!(login_headers(&cfg("", "p")).len(), 1);
    }
}

#[cfg(not(target_os = "emscripten"))]
fn map_error(error: ureq::Error) -> HttpError {
    match error {
        ureq::Error::HostNotFound => HttpError::HostNotFound,
        ureq::Error::ConnectionFailed => HttpError::ConnectionFailed,
        ureq::Error::Timeout(_) => HttpError::Timeout,
        ureq::Error::BadUri(_) => HttpError::InvalidAddress,
        ureq::Error::Tls(e) => HttpError::Tls(e.into()),
        ureq::Error::Rustls(e) => HttpError::Tls(e.to_string()),
        ureq::Error::Io(e) => match e.kind() {
            std::io::ErrorKind::ConnectionRefused => HttpError::ConnectionFailed,
            std::io::ErrorKind::TimedOut => HttpError::Timeout,
            _ => HttpError::Other(e.to_string()),
        },
        other => HttpError::Other(other.to_string()),
    }
}

/// The network boundary. Everything above this trait (domain parsing, screens) runs against
/// fakes in tests.
pub trait Transport: Send + Sync {
    fn send(
        &self,
        method: Method,
        config: &ServiceConfig,
        path_and_query: &str,
        auth: KeyAuth,
        body: Option<&serde_json::Value>,
    ) -> Result<Response, HttpError>;

    /// A request with exactly the given headers (no API key, no login added) and any body type:
    /// for apps with their own session (qBittorrent's cookie, Transmission's session id).
    fn send_with(
        &self,
        _method: Method,
        _config: &ServiceConfig,
        _path_and_query: &str,
        _headers: &[(String, String)],
        _body: Body<'_>,
    ) -> Result<Response, HttpError> {
        Err(HttpError::Other("Not supported here".into()))
    }

    /// A public image URL (for example a TMDB poster that Seerr links to). No credentials are
    /// sent.
    fn fetch_public(&self, url: &str) -> Result<Vec<u8>, HttpError>;

    fn get(
        &self,
        config: &ServiceConfig,
        path_and_query: &str,
        auth: KeyAuth,
    ) -> Result<Response, HttpError> {
        self.send(Method::Get, config, path_and_query, auth, None)
    }
}

#[cfg(not(target_os = "emscripten"))]
impl Transport for Client {
    fn send(
        &self,
        method: Method,
        config: &ServiceConfig,
        path_and_query: &str,
        auth: KeyAuth,
        body: Option<&serde_json::Value>,
    ) -> Result<Response, HttpError> {
        Client::send(self, method, config, path_and_query, auth, body)
    }

    fn send_with(
        &self,
        method: Method,
        config: &ServiceConfig,
        path_and_query: &str,
        headers: &[(String, String)],
        body: Body<'_>,
    ) -> Result<Response, HttpError> {
        self.execute(method, config, path_and_query, headers, body)
    }

    fn fetch_public(&self, url: &str) -> Result<Vec<u8>, HttpError> {
        const HOSTS: [&str; 4] = [
            "https://image.tmdb.org/",
            "https://artworks.thetvdb.com/",
            "https://static.tvmaze.com/",
            "https://s4.anilist.co/",
        ];
        if !HOSTS.iter().any(|host| url.starts_with(host)) {
            return Err(HttpError::InvalidAddress);
        }
        let mut response = self.agent.get(url).call().map_err(map_error)?;
        if response.status().as_u16() / 100 != 2 {
            return Err(HttpError::Other(format!("HTTP {}", response.status())));
        }
        let mut bytes = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take(RESPONSE_LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| HttpError::Other(e.to_string()))?;
        if bytes.len() > RESPONSE_LIMIT {
            return Err(HttpError::TooLarge);
        }
        Ok(bytes)
    }
}

#[cfg(not(target_os = "emscripten"))]
/// The app's transport: a normal client, plus a patient one for indexer searches, which can
/// take a minute or more.
pub struct LiveTransport {
    normal: Client,
    slow: Client,
}

#[cfg(not(target_os = "emscripten"))]
impl LiveTransport {
    pub fn new() -> Self {
        Self {
            normal: Client::new(Duration::from_secs(15)),
            slow: Client::new(Duration::from_secs(150)),
        }
    }
}

#[cfg(not(target_os = "emscripten"))]
impl Default for LiveTransport {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(target_os = "emscripten"))]
impl Transport for LiveTransport {
    fn send(
        &self,
        method: Method,
        config: &ServiceConfig,
        path_and_query: &str,
        auth: KeyAuth,
        body: Option<&serde_json::Value>,
    ) -> Result<Response, HttpError> {
        let client = if path_and_query.starts_with("/api/v3/release") {
            &self.slow
        } else {
            &self.normal
        };
        Client::send(client, method, config, path_and_query, auth, body)
    }

    fn send_with(
        &self,
        method: Method,
        config: &ServiceConfig,
        path_and_query: &str,
        headers: &[(String, String)],
        body: Body<'_>,
    ) -> Result<Response, HttpError> {
        self.normal
            .execute(method, config, path_and_query, headers, body)
    }

    fn fetch_public(&self, url: &str) -> Result<Vec<u8>, HttpError> {
        self.normal.fetch_public(url)
    }
}
