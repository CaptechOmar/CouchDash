//! Deluge over its Web UI JSON-RPC (`POST /json`): transfer speeds and the torrent list.
//!
//! Read-only. The Web UI has one password and no username. `auth.login` answers `true` and sets
//! a `_session_id` cookie, which is kept in memory only (per server and password) and renewed
//! once when it expires. The Web UI must already be connected to a daemon: BrewDash never
//! changes that.
use super::api::{ApiResult, f, i, net, s};
use super::connection::ConnState;
use crate::core::{
    config::{ServiceConfig, ServiceKind},
    http::{Body, Method, Response, Transport},
};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Mutex};

const KIND: ServiceKind = ServiceKind::Deluge;
const NAME: &str = "Deluge";
const KEYS: [&str; 11] = [
    "name",
    "state",
    "progress",
    "eta",
    "download_payload_rate",
    "upload_payload_rate",
    "total_wanted",
    "ratio",
    "time_added",
    "num_seeds",
    "message",
];

/// `name=value` of the session cookie per server and password. In memory only.
static SESSIONS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

fn session_key(c: &ServiceConfig) -> String {
    format!("{}|{}", c.base().unwrap_or_default(), c.password)
}

fn cached_cookie(c: &ServiceConfig) -> Option<String> {
    SESSIONS
        .lock()
        .ok()?
        .as_ref()?
        .get(&session_key(c))
        .cloned()
}

fn store_cookie(c: &ServiceConfig, cookie: Option<String>) {
    if let Ok(mut map) = SESSIONS.lock() {
        let map = map.get_or_insert_with(HashMap::new);
        match cookie {
            Some(v) => map.insert(session_key(c), v),
            None => map.remove(&session_key(c)),
        };
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    /// Bytes per second.
    pub dl_speed: u64,
    pub up_speed: u64,
    /// Bytes per second; 0 means no limit.
    pub dl_limit: u64,
    pub up_limit: u64,
    pub connections: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Torrent {
    pub id: String,
    pub name: String,
    pub state: String,
    pub size: u64,
    /// 0..=1.
    pub progress: f32,
    pub dl_speed: u64,
    pub up_speed: u64,
    /// Seconds; `None` when Deluge has no estimate.
    pub eta: Option<u64>,
    pub ratio: f64,
    pub seeds: i64,
    pub added: i64,
    /// Deluge's own message, shown for torrents in the Error state.
    pub error: String,
}

impl Torrent {
    pub fn done(&self) -> bool {
        self.progress >= 1.
    }

    pub fn problem(&self) -> bool {
        self.state == "Error"
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    pub version: String,
    pub stats: Stats,
    pub torrents: Vec<Torrent>,
}

fn headers(cookie: Option<&str>) -> Vec<(String, String)> {
    let mut out = vec![("Accept".to_owned(), "application/json".to_owned())];
    if let Some(cookie) = cookie {
        out.push(("Cookie".to_owned(), cookie.to_owned()));
    }
    out
}

/// `_session_id=abc` out of a `Set-Cookie` value.
fn session_cookie(response: &Response) -> Option<String> {
    response.header_all("set-cookie").find_map(|v| {
        let pair = v.split(';').next()?.trim();
        let (name, value) = pair.split_once('=')?;
        (name == "_session_id" && !value.is_empty()).then(|| pair.to_owned())
    })
}

fn explain(response: &Response) -> String {
    match response.status {
        404 => {
            format!("{NAME} not found here: check the base URL (Deluge's Web UI answers at /json)")
        }
        200..=299 => "Got a web page instead of the API: check the base URL".into(),
        301 | 302 | 307 | 308 => match &response.location {
            Some(to) if to.starts_with("https://") => {
                "The server redirects to HTTPS: switch HTTPS on".into()
            }
            _ => "The server redirected: check the base URL".into(),
        },
        401 | 403 if response.basic_challenge => {
            "The proxy wants a login: Deluge cannot also use a proxy login".into()
        }
        502..=504 => "The reverse proxy could not reach the app".into(),
        code => format!("Unexpected answer from the server (HTTP {code})"),
    }
}

fn rejected() -> String {
    "Login rejected: check the Deluge Web UI password".into()
}

fn envelope(response: &Response) -> ApiResult<Value> {
    if !(200..=299).contains(&response.status) || response.looks_like_html() {
        return Err(explain(response));
    }
    response
        .json()
        .ok_or_else(|| format!("{NAME} sent something that is not JSON"))
}

fn rpc(
    t: &dyn Transport,
    c: &ServiceConfig,
    cookie: Option<&str>,
    method: &str,
    params: Value,
) -> ApiResult<(Response, Value)> {
    let payload = json!({"method": method, "params": params, "id": 1});
    let response = t
        .send_with(
            Method::Post,
            c,
            "/json",
            &headers(cookie),
            Body::Json(&payload),
        )
        .map_err(net)?;
    let value = envelope(&response)?;
    Ok((response, value))
}

/// `Some(message)` when the answer carries an RPC error.
fn rpc_error(v: &Value) -> Option<String> {
    let e = v.get("error").filter(|e| !e.is_null())?;
    Some(
        e.get("message")
            .and_then(Value::as_str)
            .or_else(|| e.as_str())
            .unwrap_or("unknown error")
            .to_owned(),
    )
}

fn not_authenticated(message: &str) -> bool {
    message.to_ascii_lowercase().contains("not authenticated")
}

fn login(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<String> {
    let (response, v) = rpc(t, c, None, "auth.login", json!([c.password]))?;
    if let Some(message) = rpc_error(&v) {
        return Err(format!("{NAME} refused the login: {message}"));
    }
    if v.get("result").and_then(Value::as_bool) != Some(true) {
        return Err(rejected());
    }
    session_cookie(&response).ok_or_else(|| {
        "Deluge accepted the password but sent no session: check the base URL".to_owned()
    })
}

/// One call with the session: signs in on the first call and once more when the session has
/// expired. Returns the `result` of the answer.
pub fn call(t: &dyn Transport, c: &ServiceConfig, method: &str, params: Value) -> ApiResult<Value> {
    if !c.configured_for(KIND) {
        return Err(format!("{NAME} is not set up"));
    }
    if c.password.is_empty() {
        return Err("Enter the Deluge Web UI password".into());
    }
    for attempt in 0..2 {
        let cookie = match cached_cookie(c) {
            Some(cookie) if attempt == 0 => cookie,
            _ => {
                let cookie = login(t, c)?;
                store_cookie(c, Some(cookie.clone()));
                cookie
            }
        };
        let (_, v) = rpc(t, c, Some(&cookie), method, params.clone())?;
        match rpc_error(&v) {
            Some(m) if not_authenticated(&m) && attempt == 0 => store_cookie(c, None),
            Some(m) if not_authenticated(&m) => return Err(rejected()),
            Some(m) => return Err(format!("{NAME}: {m}")),
            None => return Ok(v.get("result").cloned().unwrap_or(Value::Null)),
        }
    }
    Err(rejected())
}

/// Deluge reports -1 for "no limit" (KiB/s).
fn limit(v: &Value, key: &str) -> u64 {
    let kib = f(v, key);
    if kib > 0. { (kib * 1024.) as u64 } else { 0 }
}

pub fn parse_torrents(v: &Value) -> Vec<Torrent> {
    let Some(map) = v.as_object() else {
        return Vec::new();
    };
    let mut out: Vec<Torrent> = map
        .iter()
        .map(|(id, t)| {
            let eta = i(t, "eta");
            Torrent {
                id: id.clone(),
                name: s(t, "name"),
                state: s(t, "state"),
                size: i(t, "total_wanted").max(0) as u64,
                progress: (f(t, "progress") / 100.).clamp(0., 1.) as f32,
                dl_speed: i(t, "download_payload_rate").max(0) as u64,
                up_speed: i(t, "upload_payload_rate").max(0) as u64,
                eta: (eta > 0).then_some(eta as u64),
                ratio: f(t, "ratio").max(0.),
                seeds: i(t, "num_seeds"),
                added: f(t, "time_added") as i64,
                error: if s(t, "state") == "Error" {
                    s(t, "message")
                } else {
                    String::new()
                },
            }
        })
        .collect();
    out.sort_by_key(|t| std::cmp::Reverse(t.added));
    out
}

pub fn parse_stats(v: &Value, torrents: &[Torrent]) -> Stats {
    let sum = |pick: fn(&Torrent) -> u64| torrents.iter().map(pick).sum::<u64>();
    let rate = |key: &str, fallback: u64| {
        if v.get(key).is_some() {
            f(v, key).max(0.) as u64
        } else {
            fallback
        }
    };
    Stats {
        dl_speed: rate("download_rate", sum(|t| t.dl_speed)),
        up_speed: rate("upload_rate", sum(|t| t.up_speed)),
        dl_limit: limit(v, "max_download"),
        up_limit: limit(v, "max_upload"),
        connections: i(v, "num_connections"),
    }
}

/// Plain words for a torrent state.
pub fn state_label(state: &str) -> &'static str {
    match state {
        "Downloading" => "Downloading",
        "Seeding" => "Seeding",
        "Paused" => "Paused",
        "Checking" => "Checking",
        "Queued" => "Queued",
        "Error" => "Error",
        "Allocating" => "Allocating",
        "Moving" => "Moving",
        _ => "Other",
    }
}

fn require_connected(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<()> {
    let connected = call(t, c, "web.connected", json!([]))?;
    if connected.as_bool() == Some(true) {
        Ok(())
    } else {
        Err(
            "The Deluge Web UI is not connected to a daemon: open it once and pick one in the \
            Connection Manager"
                .into(),
        )
    }
}

fn version(t: &dyn Transport, c: &ServiceConfig) -> String {
    ["daemon.get_version", "daemon.info"]
        .iter()
        .find_map(|m| {
            call(t, c, m, json!([]))
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .filter(|v| !v.is_empty())
        })
        .unwrap_or_default()
}

pub fn overview(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<Overview> {
    require_connected(t, c)?;
    let ui = call(t, c, "web.update_ui", json!([KEYS, {}]))?;
    if ui.get("connected").and_then(Value::as_bool) == Some(false) {
        return Err("The Deluge Web UI lost its daemon: pick one in the Connection Manager".into());
    }
    let torrents = parse_torrents(ui.get("torrents").unwrap_or(&Value::Null));
    let stats = parse_stats(ui.get("stats").unwrap_or(&Value::Null), &torrents);
    Ok(Overview {
        version: version(t, c),
        stats,
        torrents,
    })
}

/// Connection test: signs in, checks the daemon link, reads the version.
pub fn test(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<ConnState> {
    store_cookie(c, None);
    require_connected(t, c)?;
    let version = version(t, c);
    Ok(ConnState::Connected {
        version: if version.is_empty() {
            "Web UI".into()
        } else {
            version
        },
        api: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::http::{HttpError, KeyAuth};
    use std::sync::atomic::{AtomicU16, Ordering};

    type Call = (String, Vec<(String, String)>);

    /// A scripted Deluge Web UI: answers by RPC method.
    struct Server {
        password: &'static str,
        connected: bool,
        /// Answer "Not authenticated" to the first request that carries a cookie.
        expire_once: Mutex<bool>,
        calls: Mutex<Vec<Call>>,
    }

    impl Server {
        fn new() -> Self {
            Self {
                password: "deluge",
                connected: true,
                expire_once: Mutex::new(false),
                calls: Mutex::default(),
            }
        }

        fn count(&self, method: &str) -> usize {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .filter(|(m, _)| m == method)
                .count()
        }
    }

    fn reply(headers: Vec<(String, String)>, body: Value) -> Response {
        Response {
            status: 200,
            location: None,
            content_type: "application/json".into(),
            basic_challenge: false,
            headers,
            body: body.to_string().into_bytes(),
        }
    }

    impl Transport for Server {
        fn send(
            &self,
            _: Method,
            _: &ServiceConfig,
            _: &str,
            _: KeyAuth,
            _: Option<&Value>,
        ) -> Result<Response, HttpError> {
            Err(HttpError::ConnectionFailed)
        }

        fn send_with(
            &self,
            _: Method,
            _: &ServiceConfig,
            path: &str,
            headers: &[(String, String)],
            body: Body<'_>,
        ) -> Result<Response, HttpError> {
            assert_eq!(path, "/json");
            let Body::Json(p) = body else {
                panic!("RPC bodies are JSON");
            };
            let method = p["method"].as_str().unwrap().to_owned();
            self.calls
                .lock()
                .unwrap()
                .push((method.clone(), headers.to_vec()));
            let has_cookie = headers
                .iter()
                .any(|(k, v)| k == "Cookie" && v == "_session_id=abc");
            if method == "auth.login" {
                let ok = p["params"][0] == self.password;
                let set = if ok {
                    vec![(
                        "set-cookie".to_owned(),
                        "_session_id=abc; Expires=Fri, 1 Jan 2027; Path=/json; HttpOnly".to_owned(),
                    )]
                } else {
                    vec![]
                };
                return Ok(reply(set, json!({"id": 1, "result": ok, "error": null})));
            }
            let mut expire = self.expire_once.lock().unwrap();
            if !has_cookie || *expire {
                *expire = false;
                return Ok(reply(
                    vec![],
                    json!({"id":1,"result":null,"error":{"message":"Not authenticated","code":1}}),
                ));
            }
            let result = match method.as_str() {
                "web.connected" => json!(self.connected),
                "daemon.get_version" => json!("2.1.1"),
                "web.update_ui" => json!({
                    "connected": true,
                    "torrents": {
                        "aa": {"name":"Old","state":"Seeding","progress":100.0,"eta":0,
                               "download_payload_rate":0,"upload_payload_rate":2048,
                               "total_wanted":1000,"ratio":1.5,"time_added":10.0,"num_seeds":3},
                        "bb": {"name":"New","state":"Downloading","progress":42.5,"eta":90,
                               "download_payload_rate":4096,"upload_payload_rate":0,
                               "total_wanted":5000,"ratio":-1.0,"time_added":20.0,"num_seeds":1},
                        "cc": {"name":"Bad","state":"Error","progress":0.0,"eta":0,
                               "message":"No space left","time_added":5.0}
                    },
                    "stats": {"download_rate":4096.0,"upload_rate":2048.0,
                              "max_download":-1.0,"max_upload":512.0,"num_connections":14}
                }),
                other => panic!("unexpected method {other}"),
            };
            Ok(reply(
                vec![],
                json!({"id": 1, "result": result, "error": null}),
            ))
        }

        fn fetch_public(&self, _: &str) -> Result<Vec<u8>, HttpError> {
            Err(HttpError::ConnectionFailed)
        }
    }

    fn fresh() -> ServiceConfig {
        // Each test uses its own port so the shared session map never leaks between tests.
        static NEXT: AtomicU16 = AtomicU16::new(30_000);
        ServiceConfig {
            enabled: true,
            host: "192.168.1.20".into(),
            port: Some(NEXT.fetch_add(1, Ordering::Relaxed)),
            password: "deluge".into(),
            ..Default::default()
        }
    }

    #[test]
    fn overview_reads_torrents_stats_and_version() {
        let c = fresh();
        let server = Server::new();
        let o = overview(&server, &c).unwrap();
        assert_eq!(o.version, "2.1.1");
        assert_eq!(o.torrents[0].name, "New", "newest first");
        assert_eq!(o.torrents[0].eta, Some(90));
        assert_eq!(o.torrents[0].ratio, 0., "-1 means no ratio");
        assert!((o.torrents[0].progress - 0.425).abs() < 1e-6);
        assert!(o.torrents[1].name == "Old" && o.torrents[1].done());
        let bad = o.torrents.iter().find(|t| t.problem()).unwrap();
        assert_eq!(bad.error, "No space left");
        assert_eq!(o.stats.dl_speed, 4096);
        assert_eq!(o.stats.dl_limit, 0, "-1 is no limit");
        assert_eq!(o.stats.up_limit, 512 * 1024);
        assert_eq!(o.stats.connections, 14);
        // One login for every call.
        assert_eq!(server.count("auth.login"), 1);
    }

    #[test]
    fn the_password_goes_in_the_body_never_the_path_and_the_cookie_is_reused() {
        let c = fresh();
        let server = Server::new();
        test(&server, &c).unwrap();
        let calls = server.calls.lock().unwrap();
        assert!(calls[0].1.iter().all(|(k, _)| k != "Cookie"));
        assert!(
            calls[1]
                .1
                .iter()
                .any(|(k, v)| k == "Cookie" && v == "_session_id=abc")
        );
    }

    #[test]
    fn a_wrong_password_is_readable_and_not_retried() {
        let mut c = fresh();
        c.password = "nope".into();
        let server = Server::new();
        let e = test(&server, &c).unwrap_err();
        assert!(e.contains("Web UI password"), "{e}");
        assert_eq!(server.count("auth.login"), 1);
    }

    #[test]
    fn an_expired_session_signs_in_once_more() {
        let c = fresh();
        store_cookie(&c, Some("_session_id=abc".into()));
        let server = Server::new();
        *server.expire_once.lock().unwrap() = true;
        let v = call(&server, &c, "web.connected", json!([])).unwrap();
        assert_eq!(v, json!(true));
        assert_eq!(server.count("auth.login"), 1);
        assert_eq!(server.count("web.connected"), 2);
    }

    #[test]
    fn a_web_ui_without_a_daemon_says_so() {
        let c = fresh();
        let mut server = Server::new();
        server.connected = false;
        let e = overview(&server, &c).unwrap_err();
        assert!(e.contains("Connection Manager"), "{e}");
        assert_eq!(
            server.count("web.update_ui"),
            0,
            "nothing is changed or read"
        );
    }

    #[test]
    fn needs_a_password_to_be_set_up() {
        let mut c = fresh();
        c.password.clear();
        let e = call(&Server::new(), &c, "web.connected", json!([])).unwrap_err();
        assert!(e.contains("password"), "{e}");
    }

    #[test]
    fn speeds_fall_back_to_the_torrent_sums() {
        let torrents = parse_torrents(&json!({
            "a": {"download_payload_rate": 10, "upload_payload_rate": 5, "state": "Downloading"},
            "b": {"download_payload_rate": 20, "state": "Downloading"}
        }));
        let s = parse_stats(&Value::Null, &torrents);
        assert_eq!((s.dl_speed, s.up_speed), (30, 5));
    }

    #[test]
    fn states_have_words() {
        assert_eq!(state_label("Paused"), "Paused");
        assert_eq!(state_label("Whatever"), "Other");
    }
}
