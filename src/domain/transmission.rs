//! Transmission over its RPC (`/transmission/rpc`): transfer speeds and the torrent list.
//!
//! Read-only. Every request needs a session id (`X-Transmission-Session-Id`): a request without
//! a valid one is answered with 409 and the right id in a header, and is sent again with it. The
//! id is kept in memory only (per server and login). Transmission 4.1 and later also speak
//! JSON-RPC 2.0 (snake_case names) and say so in `X-Transmission-Rpc-Version` on that 409; the
//! older bespoke dialect (kebab-case methods, camelCase fields) is used otherwise. The login is
//! optional (HTTP Basic) because Transmission ships without one.
use super::api::{ApiResult, f, i, net, s};
use super::connection::ConnState;
use crate::core::{
    config::{ServiceConfig, ServiceKind},
    http::{Body, Method, Response, Transport},
};
use base64::Engine;
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Mutex};

const KIND: ServiceKind = ServiceKind::Transmission;
const NAME: &str = "Transmission";
const PATH: &str = "/transmission/rpc";

#[derive(Clone, Debug, PartialEq)]
struct Session {
    id: String,
    /// The server announced JSON-RPC 2.0 (`X-Transmission-Rpc-Version`).
    jsonrpc: bool,
}

/// The session per server and login. In memory only.
static SESSIONS: Mutex<Option<HashMap<String, Session>>> = Mutex::new(None);

fn session_key(c: &ServiceConfig) -> String {
    format!(
        "{}|{}|{}",
        c.base().unwrap_or_default(),
        c.username,
        c.password
    )
}

fn cached(c: &ServiceConfig) -> Option<Session> {
    SESSIONS
        .lock()
        .ok()?
        .as_ref()?
        .get(&session_key(c))
        .cloned()
}

fn store(c: &ServiceConfig, session: Option<Session>) {
    if let Ok(mut map) = SESSIONS.lock() {
        let map = map.get_or_insert_with(HashMap::new);
        match session {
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
    pub torrents: u64,
    pub active: u64,
    pub paused: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Torrent {
    pub id: i64,
    pub name: String,
    /// 0 stopped, 1 queued to check, 2 checking, 3 queued to download, 4 downloading,
    /// 5 queued to seed, 6 seeding.
    pub status: i64,
    /// First label, if any.
    pub label: String,
    pub size: u64,
    /// 0..=1.
    pub progress: f32,
    pub dl_speed: u64,
    pub up_speed: u64,
    /// Seconds; `None` when Transmission has no estimate (negative values).
    pub eta: Option<u64>,
    pub ratio: f64,
    pub seeds: i64,
    pub peers: i64,
    pub added: i64,
    /// Transmission's own message when `error` is not 0 (tracker or local problem).
    pub error: String,
}

impl Torrent {
    pub fn done(&self) -> bool {
        self.progress >= 1.
    }

    pub fn problem(&self) -> bool {
        !self.error.is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    pub version: String,
    pub stats: Stats,
    /// The "turtle" speed limits are on.
    pub alt_speed: bool,
    /// Bytes per second; 0 means no limit. The limit that applies now.
    pub dl_limit: u64,
    pub up_limit: u64,
    pub torrents: Vec<Torrent>,
}

fn basic(c: &ServiceConfig) -> Option<String> {
    (!c.username.is_empty()).then(|| {
        let token = base64::engine::general_purpose::STANDARD
            .encode(format!("{}:{}", c.username, c.password));
        format!("Basic {token}")
    })
}

fn headers(c: &ServiceConfig, session: Option<&str>) -> Vec<(String, String)> {
    let mut out = vec![("Accept".to_owned(), "application/json".to_owned())];
    if let Some(auth) = basic(c) {
        out.push(("Authorization".to_owned(), auth));
    }
    if let Some(id) = session {
        out.push(("X-Transmission-Session-Id".to_owned(), id.to_owned()));
    }
    out
}

fn rejected(c: &ServiceConfig) -> String {
    if c.username.is_empty() {
        "Transmission wants a login: enter the username and password".into()
    } else {
        "Login rejected: check the Transmission username and password".into()
    }
}

fn explain(response: &Response) -> String {
    match response.status {
        404 => format!("{NAME} not found here: check the base URL"),
        403 => "Transmission refused this address: add it to the RPC whitelist, or check the \
            host whitelist"
            .into(),
        200..=299 => "Got a web page instead of the API: check the base URL".into(),
        301 | 302 | 307 | 308 => match &response.location {
            Some(to) if to.starts_with("https://") => {
                "The server redirects to HTTPS: switch HTTPS on".into()
            }
            _ => "The server redirected: check the base URL".into(),
        },
        401 if response.basic_challenge => {
            "The proxy wants a login: Transmission cannot also use a proxy login".into()
        }
        502..=504 => "The reverse proxy could not reach the app".into(),
        code => format!("Unexpected answer from the server (HTTP {code})"),
    }
}

/// One RPC call; `method` is the classic name (`torrent-get`). The two argument sets differ in
/// spelling only. Returns the data object of the answer.
fn call(
    t: &dyn Transport,
    c: &ServiceConfig,
    method: &str,
    classic: Value,
    jsonrpc: Value,
) -> ApiResult<Value> {
    if !c.configured_for(KIND) {
        return Err(format!("{NAME} is not set up"));
    }
    let mut session = cached(c);
    // First try, then once with a fresh id, then once more in case the id changed in between.
    for _ in 0..3 {
        let rpc = session.as_ref().is_some_and(|s| s.jsonrpc);
        let payload = if rpc {
            json!({"jsonrpc": "2.0", "method": method.replace('-', "_"), "params": jsonrpc, "id": 1})
        } else {
            json!({"method": method, "arguments": classic})
        };
        let id = session.as_ref().map(|s| s.id.as_str());
        let response = t
            .send_with(Method::Post, c, PATH, &headers(c, id), Body::Json(&payload))
            .map_err(net)?;
        match response.status {
            409 => match response.header("x-transmission-session-id") {
                Some(id) if !id.is_empty() => {
                    let fresh = Session {
                        id: id.to_owned(),
                        jsonrpc: response.header("x-transmission-rpc-version").is_some(),
                    };
                    store(c, Some(fresh.clone()));
                    session = Some(fresh);
                }
                _ => return Err(explain(&response)),
            },
            200..=299 => return answer(&response, rpc),
            401 => return Err(rejected(c)),
            _ => return Err(explain(&response)),
        }
    }
    Err("Transmission kept refusing the session: try again".into())
}

fn answer(response: &Response, jsonrpc: bool) -> ApiResult<Value> {
    let Some(v) = response.json().filter(Value::is_object) else {
        return Err("Got a web page instead of the API: check the base URL".into());
    };
    if jsonrpc {
        if let Some(error) = v.get("error") {
            let message = s(error, "message");
            return Err(format!(
                "{NAME} said: {}",
                if message.is_empty() {
                    "error"
                } else {
                    &message
                }
            ));
        }
        Ok(v.get("result").cloned().unwrap_or(Value::Null))
    } else {
        match v.get("result").and_then(Value::as_str) {
            Some("success") => Ok(v.get("arguments").cloned().unwrap_or(Value::Null)),
            Some(other) => Err(format!("{NAME} said: {other}")),
            None => Err("Got a web page instead of the API: check the base URL".into()),
        }
    }
}

fn gi(v: &Value, classic: &str, rpc: &str) -> i64 {
    if v.get(classic).is_some() {
        i(v, classic)
    } else {
        i(v, rpc)
    }
}

fn gf(v: &Value, classic: &str, rpc: &str) -> f64 {
    if v.get(classic).is_some() {
        f(v, classic)
    } else {
        f(v, rpc)
    }
}

fn gs(v: &Value, classic: &str, rpc: &str) -> String {
    if v.get(classic).is_some() {
        s(v, classic)
    } else {
        s(v, rpc)
    }
}

fn gb(v: &Value, classic: &str, rpc: &str) -> bool {
    v.get(classic)
        .or_else(|| v.get(rpc))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn bytes(v: i64) -> u64 {
    v.max(0) as u64
}

pub fn parse_stats(v: &Value) -> Stats {
    Stats {
        dl_speed: bytes(gi(v, "downloadSpeed", "download_speed")),
        up_speed: bytes(gi(v, "uploadSpeed", "upload_speed")),
        torrents: bytes(gi(v, "torrentCount", "torrent_count")),
        active: bytes(gi(v, "activeTorrentCount", "active_torrent_count")),
        paused: bytes(gi(v, "pausedTorrentCount", "paused_torrent_count")),
    }
}

pub fn parse_torrents(v: &Value) -> Vec<Torrent> {
    let mut out: Vec<Torrent> = v
        .get("torrents")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .map(|t| {
            let eta = gi(t, "eta", "eta");
            let code = i(t, "error");
            let message = gs(t, "errorString", "error_string");
            Torrent {
                id: i(t, "id"),
                name: s(t, "name"),
                status: gi(t, "status", "status"),
                label: t
                    .get("labels")
                    .and_then(Value::as_array)
                    .and_then(|l| l.first())
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                size: bytes(gi(t, "totalSize", "total_size")),
                progress: gf(t, "percentDone", "percent_done").clamp(0., 1.) as f32,
                dl_speed: bytes(gi(t, "rateDownload", "rate_download")),
                up_speed: bytes(gi(t, "rateUpload", "rate_upload")),
                eta: (0..8_640_000).contains(&eta).then_some(eta as u64),
                ratio: gf(t, "uploadRatio", "upload_ratio").max(0.),
                seeds: gi(t, "peersSendingToUs", "peers_sending_to_us"),
                peers: gi(t, "peersGettingFromUs", "peers_getting_from_us"),
                added: gi(t, "addedDate", "added_date"),
                error: if code != 0 {
                    if message.is_empty() {
                        "Error".to_owned()
                    } else {
                        message
                    }
                } else {
                    String::new()
                },
            }
        })
        .collect();
    out.sort_by_key(|t| std::cmp::Reverse(t.added));
    out
}

/// Plain words for a torrent status.
pub fn state_label(status: i64) -> &'static str {
    match status {
        0 => "Stopped",
        1 | 3 | 5 => "Queued",
        2 => "Checking",
        4 => "Downloading",
        6 => "Seeding",
        _ => "Other",
    }
}

/// "RPC 17" (classic) or "RPC 6.0.0" (JSON-RPC), from `session-get`.
fn rpc_label(session: &Value) -> Option<String> {
    let semver = s(session, "rpc_version_semver");
    let number = s(session, "rpc-version");
    [semver, number]
        .into_iter()
        .find(|v| !v.is_empty())
        .map(|v| format!("RPC {v}"))
}

/// A rate limit in kB/s as bytes per second (Transmission counts 1 kB as 1000 bytes).
fn limit(kbps: i64) -> u64 {
    bytes(kbps) * 1000
}

pub struct Settings {
    pub version: String,
    pub rpc: Option<String>,
    pub alt_speed: bool,
    pub dl_limit: u64,
    pub up_limit: u64,
}

pub fn parse_session(v: &Value) -> Settings {
    let alt = gb(v, "alt-speed-enabled", "alt_speed_enabled");
    let (down, up) = if alt {
        (
            gi(v, "alt-speed-down", "alt_speed_down"),
            gi(v, "alt-speed-up", "alt_speed_up"),
        )
    } else {
        (
            if gb(v, "speed-limit-down-enabled", "speed_limit_down_enabled") {
                gi(v, "speed-limit-down", "speed_limit_down")
            } else {
                0
            },
            if gb(v, "speed-limit-up-enabled", "speed_limit_up_enabled") {
                gi(v, "speed-limit-up", "speed_limit_up")
            } else {
                0
            },
        )
    };
    Settings {
        // "4.0.6 (38c164933e)": the revision is noise on a TV.
        version: s(v, "version")
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_owned(),
        rpc: rpc_label(v),
        alt_speed: alt,
        dl_limit: limit(down),
        up_limit: limit(up),
    }
}

const CLASSIC_FIELDS: [&str; 15] = [
    "id",
    "name",
    "status",
    "percentDone",
    "rateDownload",
    "rateUpload",
    "eta",
    "totalSize",
    "addedDate",
    "uploadRatio",
    "error",
    "errorString",
    "peersSendingToUs",
    "peersGettingFromUs",
    "labels",
];

const RPC_FIELDS: [&str; 15] = [
    "id",
    "name",
    "status",
    "percent_done",
    "rate_download",
    "rate_upload",
    "eta",
    "total_size",
    "added_date",
    "upload_ratio",
    "error",
    "error_string",
    "peers_sending_to_us",
    "peers_getting_from_us",
    "labels",
];

fn session_get(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<Settings> {
    call(t, c, "session-get", json!({}), json!({})).map(|v| parse_session(&v))
}

pub fn overview(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<Overview> {
    let settings = session_get(t, c)?;
    let stats = parse_stats(&call(t, c, "session-stats", json!({}), json!({}))?);
    let torrents = parse_torrents(&call(
        t,
        c,
        "torrent-get",
        json!({"fields": CLASSIC_FIELDS}),
        json!({"fields": RPC_FIELDS}),
    )?);
    Ok(Overview {
        version: settings.version,
        stats,
        alt_speed: settings.alt_speed,
        dl_limit: settings.dl_limit,
        up_limit: settings.up_limit,
        torrents,
    })
}

/// Connection test: the handshake and one authenticated read (`session-get`).
pub fn test(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<ConnState> {
    store(c, None);
    let settings = session_get(t, c)?;
    if settings.version.is_empty() {
        return Err("Got a web page instead of the API: check the base URL".into());
    }
    Ok(ConnState::Connected {
        version: settings.version,
        api: settings.rpc,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::http::{HttpError, KeyAuth};
    use std::sync::Mutex;

    type Seen = (Value, Vec<(String, String)>);

    /// A scripted Transmission: answers 409 until the right session id arrives.
    struct Server {
        /// Announce JSON-RPC 2.0 on the 409 (Transmission 4.1 and later).
        jsonrpc: bool,
        id: Mutex<String>,
        /// The Authorization value the server wants, if it has a login.
        login: Option<String>,
        /// (payload, request headers) of every request, in order.
        seen: Mutex<Vec<Seen>>,
    }

    impl Server {
        fn new(jsonrpc: bool) -> Self {
            Self {
                jsonrpc,
                id: Mutex::new("SID1".into()),
                login: None,
                seen: Mutex::default(),
            }
        }

        fn rotate(&self) {
            *self.id.lock().unwrap() = "SID2".into();
        }

        fn count_409(&self) -> usize {
            self.seen
                .lock()
                .unwrap()
                .iter()
                .filter(|(_, h)| {
                    h.iter()
                        .find(|(k, _)| k == "X-Transmission-Session-Id")
                        .is_none_or(|(_, v)| v != "SID1" && v != "SID2")
                })
                .count()
        }

        fn reply(&self, status: u16, headers: Vec<(String, String)>, body: Value) -> Response {
            Response {
                status,
                location: None,
                content_type: "application/json".into(),
                basic_challenge: false,
                headers,
                body: body.to_string().into_bytes(),
            }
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
            assert_eq!(path, "/transmission/rpc");
            let Body::Json(payload) = body else {
                panic!("RPC bodies are JSON");
            };
            self.seen
                .lock()
                .unwrap()
                .push((payload.clone(), headers.to_vec()));
            let header = |name: &str| {
                headers
                    .iter()
                    .find(|(k, _)| k == name)
                    .map(|(_, v)| v.clone())
            };
            if let Some(want) = &self.login
                && header("Authorization").as_ref() != Some(want)
            {
                return Ok(self.reply(401, vec![], json!({})));
            }
            let id = self.id.lock().unwrap().clone();
            if header("X-Transmission-Session-Id") != Some(id.clone()) {
                let mut h = vec![("x-transmission-session-id".to_owned(), id)];
                if self.jsonrpc {
                    h.push(("x-transmission-rpc-version".into(), "6.0.0".into()));
                }
                return Ok(self.reply(409, h, json!({})));
            }
            let method = payload["method"].as_str().unwrap_or_default();
            let data = match method {
                "session-get" => json!({"version": "4.0.6 (38c164933e)", "rpc-version": 17,
                    "alt-speed-enabled": false, "speed-limit-down-enabled": true,
                    "speed-limit-down": 500, "speed-limit-up-enabled": false, "speed-limit-up": 100}),
                "session_get" => json!({"version": "4.1.0 (abc)", "rpc_version_semver": "6.0.0",
                    "alt_speed_enabled": true, "alt_speed_down": 50, "alt_speed_up": 20}),
                "session-stats" => json!({"downloadSpeed": 2_000_000, "uploadSpeed": 500,
                    "torrentCount": 3, "activeTorrentCount": 1, "pausedTorrentCount": 1}),
                "session_stats" => json!({"download_speed": 7, "upload_speed": 8,
                    "torrent_count": 2, "active_torrent_count": 1, "paused_torrent_count": 0}),
                "torrent-get" => json!({"torrents": [
                    {"id":1,"name":"Old","status":6,"percentDone":1,"rateDownload":0,"rateUpload":1500,
                     "eta":-1,"totalSize":1000,"addedDate":10,"uploadRatio":1.5,"error":0,"errorString":"",
                     "peersSendingToUs":0,"peersGettingFromUs":2,"labels":["tv"]},
                    {"id":2,"name":"New","status":4,"percentDone":0.25,"rateDownload":900,"rateUpload":0,
                     "eta":120,"totalSize":4000,"addedDate":20,"uploadRatio":0,"error":3,
                     "errorString":"No space left","peersSendingToUs":4,"peersGettingFromUs":0,"labels":[]}]}),
                "torrent_get" => json!({"torrents": [
                    {"id":9,"name":"Snake","status":4,"percent_done":0.5,"rate_download":10,
                     "eta":60,"total_size":8,"added_date":5,"upload_ratio":0.1,"error":0,
                     "error_string":"","peers_sending_to_us":1,"peers_getting_from_us":0}]}),
                _ => json!({}),
            };
            Ok(self.reply(
                200,
                vec![],
                if method.contains('_') {
                    json!({"jsonrpc": "2.0", "result": data, "id": 1})
                } else {
                    json!({"result": "success", "arguments": data})
                },
            ))
        }

        fn fetch_public(&self, _: &str) -> Result<Vec<u8>, HttpError> {
            Err(HttpError::ConnectionFailed)
        }
    }

    fn fresh() -> ServiceConfig {
        // Each test uses its own port so the shared session map never leaks between tests.
        use std::sync::atomic::{AtomicU16, Ordering};
        static NEXT: AtomicU16 = AtomicU16::new(30_000);
        ServiceConfig {
            enabled: true,
            host: "192.168.1.20".into(),
            port: Some(NEXT.fetch_add(1, Ordering::Relaxed)),
            ..Default::default()
        }
    }

    #[test]
    fn the_session_id_handshake_happens_once_and_the_id_is_reused() {
        let (server, c) = (Server::new(false), fresh());
        let o = overview(&server, &c).unwrap();
        assert_eq!(server.count_409(), 1);
        assert_eq!(server.seen.lock().unwrap().len(), 4, "409 + three calls");
        assert_eq!(o.version, "4.0.6");
        assert_eq!(o.stats.dl_speed, 2_000_000);
        assert_eq!(o.stats.paused, 1);
        assert_eq!(o.dl_limit, 500_000);
        assert_eq!(o.up_limit, 0, "a limit that is off is no limit");
        assert!(!o.alt_speed);
        // The classic dialect: kebab-case method, `arguments`, camelCase fields.
        let seen = server.seen.lock().unwrap();
        let last = &seen.last().unwrap().0;
        assert_eq!(last["method"], "torrent-get");
        assert!(
            last["arguments"]["fields"]
                .as_array()
                .unwrap()
                .contains(&json!("percentDone"))
        );
        assert!(last.get("jsonrpc").is_none());
    }

    #[test]
    fn classic_torrents_are_parsed_newest_first() {
        let (server, c) = (Server::new(false), fresh());
        let o = overview(&server, &c).unwrap();
        assert_eq!(o.torrents[0].name, "New");
        assert_eq!(o.torrents[0].eta, Some(120));
        assert!(o.torrents[0].problem());
        assert_eq!(o.torrents[0].error, "No space left");
        assert_eq!(o.torrents[0].seeds, 4);
        assert_eq!(o.torrents[1].eta, None, "negative means no estimate");
        assert!(o.torrents[1].done());
        assert_eq!(o.torrents[1].label, "tv");
        assert_eq!(o.torrents[1].ratio, 1.5);
        assert_eq!(state_label(o.torrents[1].status), "Seeding");
    }

    #[test]
    fn a_409_with_the_rpc_version_switches_to_json_rpc() {
        let (server, c) = (Server::new(true), fresh());
        let o = overview(&server, &c).unwrap();
        assert_eq!(o.version, "4.1.0");
        assert!(o.alt_speed);
        assert_eq!(o.dl_limit, 50_000, "the alternative limit applies");
        assert_eq!(o.stats.dl_speed, 7);
        assert_eq!(o.torrents[0].name, "Snake");
        assert_eq!(o.torrents[0].progress, 0.5);
        let seen = server.seen.lock().unwrap();
        let last = &seen.last().unwrap().0;
        assert_eq!(last["jsonrpc"], "2.0");
        assert_eq!(last["method"], "torrent_get");
        assert!(
            last["params"]["fields"]
                .as_array()
                .unwrap()
                .contains(&json!("percent_done"))
        );
        assert!(last.get("arguments").is_none());
        drop(seen);
        assert_eq!(
            test(&server, &c).unwrap(),
            ConnState::Connected {
                version: "4.1.0".into(),
                api: Some("RPC 6.0.0".into())
            }
        );
    }

    #[test]
    fn an_expired_session_id_is_renewed_once() {
        let (server, c) = (Server::new(false), fresh());
        overview(&server, &c).unwrap();
        server.rotate();
        let o = overview(&server, &c).unwrap();
        assert_eq!(o.torrents.len(), 2);
        let seen = server.seen.lock().unwrap();
        let renewals = seen
            .iter()
            .filter(|(_, h)| {
                h.iter()
                    .any(|(k, v)| k == "X-Transmission-Session-Id" && v == "SID1")
            })
            .count();
        // SID1 was used by the first overview's three calls, then once more and refused.
        assert_eq!(renewals, 4);
    }

    #[test]
    fn the_connection_test_reports_the_classic_rpc_version() {
        let (server, c) = (Server::new(false), fresh());
        assert_eq!(
            test(&server, &c).unwrap(),
            ConnState::Connected {
                version: "4.0.6".into(),
                api: Some("RPC 17".into())
            }
        );
    }

    #[test]
    fn a_login_is_sent_as_basic_and_a_wrong_one_is_rejected() {
        let mut server = Server::new(false);
        server.login = Some("Basic YWRtaW46c2VjcmV0".into());
        let mut c = fresh();
        assert!(test(&server, &c).unwrap_err().contains("wants a login"));
        c.username = "admin".into();
        c.password = "wrong".into();
        assert!(
            test(&server, &c)
                .unwrap_err()
                .contains("username and password")
        );
        c.password = "secret".into();
        assert!(test(&server, &c).is_ok());
    }

    #[test]
    fn no_login_is_needed_to_be_set_up() {
        let c = fresh();
        assert!(c.configured_for(KIND));
        assert!(
            !ServiceConfig {
                enabled: false,
                ..fresh()
            }
            .configured_for(KIND)
        );
    }

    #[test]
    fn a_web_page_or_an_rpc_error_is_told_apart() {
        struct Page(u16, &'static str);
        impl Transport for Page {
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
                _: &str,
                _: &[(String, String)],
                _: Body<'_>,
            ) -> Result<Response, HttpError> {
                Ok(Response {
                    status: self.0,
                    location: None,
                    content_type: String::new(),
                    basic_challenge: false,
                    headers: vec![],
                    body: self.1.as_bytes().to_vec(),
                })
            }
            fn fetch_public(&self, _: &str) -> Result<Vec<u8>, HttpError> {
                Err(HttpError::ConnectionFailed)
            }
        }
        let c = fresh();
        let e = test(&Page(200, "<html></html>"), &c).unwrap_err();
        assert!(e.contains("web page"), "{e}");
        let e = test(&Page(404, ""), &c).unwrap_err();
        assert!(e.contains("not found"), "{e}");
        let e = test(&Page(403, ""), &c).unwrap_err();
        assert!(e.contains("whitelist"), "{e}");
        let e = test(&Page(409, "{}"), &c).unwrap_err();
        assert!(e.contains("Unexpected"), "{e}");
        let e = test(&Page(200, r#"{"result":"method name not recognized"}"#), &c).unwrap_err();
        assert!(e.contains("method name not recognized"), "{e}");
    }

    #[test]
    fn odd_values_are_tolerated() {
        let t = parse_torrents(&json!({"torrents": [
            {"name": "A", "percentDone": 3, "eta": 9_000_000, "totalSize": "5", "status": 99},
            {}
        ]}));
        assert_eq!(t[0].progress, 1.);
        assert_eq!(t[0].eta, None);
        assert_eq!(t[0].size, 5);
        assert_eq!(state_label(t[0].status), "Other");
        assert!(parse_torrents(&json!(null)).is_empty());
    }
}
