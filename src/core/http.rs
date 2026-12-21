//! Minimal blocking HTTP client for LAN services. Runs on worker threads only.
use crate::core::config::ServiceConfig;
use base64::Engine;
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
    /// `NAME=value` of the first `Set-Cookie` header (qBittorrent's session).
    pub set_cookie: Option<String>,
    pub body: Vec<u8>,
}

impl Response {
    /// The body as text, for the services that answer with a plain string.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).trim().to_owned()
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

#[derive(Clone)]
pub struct Client {
    agent: ureq::Agent,
}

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
            .user_agent(concat!("CouchDash/", env!("CARGO_PKG_VERSION")))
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
        let url = config
            .url(path_and_query)
            .ok_or(HttpError::InvalidAddress)?;
        let mut headers: Vec<(&str, String)> = vec![("Accept", "application/json".into())];
        if !config.api_key.is_empty() {
            match auth {
                KeyAuth::Header => headers.push(("X-Api-Key", config.api_key.clone())),
                KeyAuth::Bearer => {
                    headers.push(("Authorization", format!("Bearer {}", config.api_key)))
                }
                KeyAuth::Trakt => {
                    headers.push(("trakt-api-key", config.api_key.clone()));
                    headers.push(("trakt-api-version", "2".into()));
                }
                KeyAuth::Password => {
                    headers.push((
                        "x-password",
                        crate::domain::api::query_escape(&config.api_key),
                    ));
                    if config.api_key.is_ascii() {
                        headers.push(("password", config.api_key.clone()));
                    }
                }
                KeyAuth::None => {}
            }
        }
        if !config.username.is_empty() {
            let token = base64::engine::general_purpose::STANDARD
                .encode(format!("{}:{}", config.username, config.password));
            headers.push(("Authorization", format!("Basic {token}")));
        }
        let result = match method {
            Method::Get | Method::Delete => {
                let mut request = if method == Method::Get {
                    self.agent.get(&url)
                } else {
                    self.agent.delete(&url)
                };
                for (name, value) in &headers {
                    request = request.header(*name, value);
                }
                request.call()
            }
            Method::Post | Method::Put => {
                let mut request = if method == Method::Post {
                    self.agent.post(&url)
                } else {
                    self.agent.put(&url)
                };
                for (name, value) in &headers {
                    request = request.header(*name, value);
                }
                let bytes = body.map(|b| b.to_string()).unwrap_or_default();
                request
                    .header("Content-Type", "application/json")
                    .send(bytes.as_bytes())
            }
        };
        into_response(result.map_err(map_error)?)
    }

    /// A request with extra headers and an optional form body, for qBittorrent's login and
    /// actions. No API key and no proxy login are added: the caller supplies what is needed.
    pub fn send_form(
        &self,
        method: Method,
        config: &ServiceConfig,
        path_and_query: &str,
        headers: &[(&str, String)],
        form: Option<&str>,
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
                    request = request.header(*name, value);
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
                    request = request.header(*name, value);
                }
                request
                    .header("Content-Type", "application/x-www-form-urlencoded")
                    .send(form.unwrap_or_default().as_bytes())
            }
        };
        into_response(result.map_err(map_error)?)
    }
}

fn into_response(mut response: ureq::http::Response<ureq::Body>) -> Result<Response, HttpError> {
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
    let set_cookie = header("set-cookie")
        .and_then(|v| v.split(';').next().map(|c| c.trim().to_owned()))
        .filter(|c| c.contains('='));
    let status = response.status().as_u16();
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
        set_cookie,
        body: bytes,
    })
}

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

    /// A request with extra headers and an optional form body (qBittorrent).
    fn send_form(
        &self,
        method: Method,
        config: &ServiceConfig,
        path_and_query: &str,
        headers: &[(&str, String)],
        form: Option<&str>,
    ) -> Result<Response, HttpError>;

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

    fn send_form(
        &self,
        method: Method,
        config: &ServiceConfig,
        path_and_query: &str,
        headers: &[(&str, String)],
        form: Option<&str>,
    ) -> Result<Response, HttpError> {
        Client::send_form(self, method, config, path_and_query, headers, form)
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

/// The app's transport: a normal client, plus a patient one for indexer searches, which can
/// take a minute or more.
pub struct LiveTransport {
    normal: Client,
    slow: Client,
}

impl LiveTransport {
    pub fn new() -> Self {
        Self {
            normal: Client::new(Duration::from_secs(15)),
            slow: Client::new(Duration::from_secs(150)),
        }
    }
}

impl Default for LiveTransport {
    fn default() -> Self {
        Self::new()
    }
}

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

    fn send_form(
        &self,
        method: Method,
        config: &ServiceConfig,
        path_and_query: &str,
        headers: &[(&str, String)],
        form: Option<&str>,
    ) -> Result<Response, HttpError> {
        self.normal
            .send_form(method, config, path_and_query, headers, form)
    }

    fn fetch_public(&self, url: &str) -> Result<Vec<u8>, HttpError> {
        self.normal.fetch_public(url)
    }
}
