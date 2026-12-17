//! qBittorrent over its Web API (`/api/v2`): transfer speeds and the torrent list.
//!
//! Pausing, resuming, removing and the alternative speed limits are POSTs with the same session.
//! The app signs in with a form login and answers with a session cookie, which is
//! kept in memory only (per server and login) and renewed once when it expires. A login that
//! fails too often bans the client address: 403 on the login is shown as "banned" and never
//! retried.
use super::api::{ApiResult, f, i, net, s};
use super::connection::ConnState;
use crate::core::{
    config::{ServiceConfig, ServiceKind},
    http::{Body, Method, Response, Transport},
};
use serde_json::Value;
use std::{collections::HashMap, sync::Mutex};

const KIND: ServiceKind = ServiceKind::Qbittorrent;
const NAME: &str = "qBittorrent";
/// Torrents listed when the whole list is too large for one answer.
const FALLBACK_LIMIT: usize = 300;

/// `name=value` of the session cookie per server and login. In memory only.
static SESSIONS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

fn session_key(c: &ServiceConfig) -> String {
    format!(
        "{}|{}|{}",
        c.base().unwrap_or_default(),
        c.username,
        c.password
    )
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
pub struct Transfer {
    /// Bytes per second.
    pub dl_speed: u64,
    pub up_speed: u64,
    /// Bytes per second; 0 means no limit.
    pub dl_limit: u64,
    pub up_limit: u64,
    /// `connected`, `firewalled` or `disconnected`.
    pub connection: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Torrent {
    pub hash: String,
    pub name: String,
    pub state: String,
    pub category: String,
    pub size: u64,
    /// 0..=1.
    pub progress: f32,
    pub dl_speed: u64,
    pub up_speed: u64,
    /// Seconds; `None` when qBittorrent reports "unknown" (8 640 000).
    pub eta: Option<u64>,
    pub ratio: f64,
    pub seeds: i64,
    pub peers: i64,
    pub added: i64,
}

impl Torrent {
    pub fn done(&self) -> bool {
        self.progress >= 1.
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    pub version: String,
    pub transfer: Transfer,
    pub torrents: Vec<Torrent>,
    /// The list was cut to the newest torrents because the whole list was too large.
    pub truncated: bool,
    /// The alternative speed limits are on.
    pub alt_speeds: bool,
}

fn origin(base: &str) -> String {
    match base.split_once("://") {
        Some((scheme, rest)) => {
            let authority = rest.split('/').next().unwrap_or(rest);
            format!("{scheme}://{authority}")
        }
        None => base.to_owned(),
    }
}

/// qBittorrent rejects requests whose Origin/Referer is not its own address.
fn headers(c: &ServiceConfig, cookie: Option<&str>) -> Vec<(String, String)> {
    let base = c.base().unwrap_or_default();
    let mut out = vec![
        ("Accept".to_owned(), "*/*".to_owned()),
        ("Origin".to_owned(), origin(&base)),
        ("Referer".to_owned(), format!("{base}/")),
    ];
    if let Some(cookie) = cookie {
        out.push(("Cookie".to_owned(), cookie.to_owned()));
    }
    out
}

/// `SID=abc` out of a `Set-Cookie` value (the cookie name varies: `SID`, `QBT_SID_8080`).
fn session_cookie(response: &Response) -> Option<String> {
    response.header_all("set-cookie").find_map(|v| {
        let pair = v.split(';').next()?.trim();
        let (name, value) = pair.split_once('=')?;
        (name.contains("SID") && !value.is_empty()).then(|| pair.to_owned())
    })
}

/// Signs in. `Ok(None)` is a success without a cookie (the server lets this address in without
/// a login).
fn login(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<Option<String>> {
    let fields = [
        ("username", c.username.as_str()),
        ("password", c.password.as_str()),
    ];
    let response = t
        .send_with(
            Method::Post,
            c,
            "/api/v2/auth/login",
            &headers(c, None),
            Body::Form(&fields),
        )
        .map_err(net)?;
    let text = String::from_utf8_lossy(&response.body)
        .trim()
        .to_ascii_lowercase();
    match response.status {
        // 5.2 and later answer 204; earlier versions answer 200 with "Ok." or "Fails.".
        204 => Ok(session_cookie(&response)),
        200 if text.contains("fail") => Err(rejected()),
        200 if text.starts_with("ok") || session_cookie(&response).is_some() => {
            Ok(session_cookie(&response))
        }
        401 => Err(rejected()),
        403 => Err(
            "qBittorrent banned this address after too many failed logins: wait, or \
            clear the ban in qBittorrent, then try again"
                .into(),
        ),
        _ => Err(explain(&response)),
    }
}

fn rejected() -> String {
    "Login rejected: check the qBittorrent username and password".into()
}

fn explain(response: &Response) -> String {
    match response.status {
        404 => format!("{NAME} not found here: check the base URL"),
        200..=299 => "Got a web page instead of the API: check the base URL".into(),
        301 | 302 | 307 | 308 => match &response.location {
            Some(to) if to.starts_with("https://") => {
                "The server redirects to HTTPS: switch HTTPS on".into()
            }
            _ => "The server redirected: check the base URL".into(),
        },
        401 | 403 if response.basic_challenge => {
            "The proxy wants a login: qBittorrent cannot also use a proxy login".into()
        }
        502..=504 => "The reverse proxy could not reach the app".into(),
        code => format!("Unexpected answer from the server (HTTP {code})"),
    }
}

/// A GET with the session: signs in on the first call and once more when the session has
/// expired (the app answers 403 to a request without a valid session).
pub fn get(t: &dyn Transport, c: &ServiceConfig, path: &str) -> ApiResult<Response> {
    send(t, c, Method::Get, path, Body::None, false)
}

/// One request with the session. With `allow_missing`, a 404 is returned instead of an error
/// (qBittorrent 5 renamed some actions, so the caller tries the old name next).
fn send(
    t: &dyn Transport,
    c: &ServiceConfig,
    method: Method,
    path: &str,
    body: Body<'_>,
    allow_missing: bool,
) -> ApiResult<Response> {
    if !c.configured_for(KIND) {
        return Err(format!("{NAME} is not set up"));
    }
    // Without a username there is no login: qBittorrent lets this address in on its own
    // ("Bypass authentication for clients on localhost / in whitelisted IP subnets").
    let anonymous = c.username.trim().is_empty();
    for attempt in 0..2 {
        let cookie = match cached_cookie(c) {
            _ if anonymous => None,
            Some(cookie) if attempt == 0 => Some(cookie),
            _ => {
                let cookie = login(t, c)?;
                store_cookie(c, cookie.clone());
                cookie
            }
        };
        let response = t
            .send_with(method, c, path, &headers(c, cookie.as_deref()), body)
            .map_err(net)?;
        match response.status {
            200..=299 if !response.looks_like_html() || path.starts_with("/api/v2/app/") => {
                return Ok(response);
            }
            404 if allow_missing => return Ok(response),
            401 | 403 if anonymous => {
                return Err(
                    "qBittorrent wants a login: enter its username and password, or let \
                    this TV in without one (Web UI > Bypass authentication for clients in \
                    whitelisted IP subnets)"
                        .into(),
                );
            }
            401 | 403 if attempt == 0 => store_cookie(c, None),
            401 | 403 => return Err(rejected()),
            _ => return Err(explain(&response)),
        }
    }
    Err(rejected())
}

/// A form POST with the session.
fn post(
    t: &dyn Transport,
    c: &ServiceConfig,
    path: &str,
    fields: &[(&str, &str)],
) -> ApiResult<()> {
    send(t, c, Method::Post, path, Body::Form(fields), false).map(|_| ())
}

/// `hashes` is one torrent, or every torrent (`None`).
fn hashes(hash: Option<&str>) -> [(&str, &str); 1] {
    [("hashes", hash.unwrap_or("all"))]
}

/// Tries the qBittorrent 5 name first and the older one when the server does not know it.
fn either(
    t: &dyn Transport,
    c: &ServiceConfig,
    new: &str,
    old: &str,
    fields: &[(&str, &str)],
) -> ApiResult<()> {
    let r = send(t, c, Method::Post, new, Body::Form(fields), true)?;
    if r.status == 404 {
        post(t, c, old, fields)?;
    }
    Ok(())
}

/// Pauses one torrent, or all of them (`None`).
pub fn pause(t: &dyn Transport, c: &ServiceConfig, hash: Option<&str>) -> ApiResult<()> {
    either(
        t,
        c,
        "/api/v2/torrents/stop",
        "/api/v2/torrents/pause",
        &hashes(hash),
    )
}

/// Resumes one torrent, or all of them (`None`).
pub fn resume(t: &dyn Transport, c: &ServiceConfig, hash: Option<&str>) -> ApiResult<()> {
    either(
        t,
        c,
        "/api/v2/torrents/start",
        "/api/v2/torrents/resume",
        &hashes(hash),
    )
}

/// Removes one torrent; `files` also deletes what it downloaded.
pub fn delete(t: &dyn Transport, c: &ServiceConfig, hash: &str, files: bool) -> ApiResult<()> {
    let files = if files { "true" } else { "false" };
    post(
        t,
        c,
        "/api/v2/torrents/delete",
        &[("hashes", hash), ("deleteFiles", files)],
    )
}

/// Switches the alternative speed limits on or off.
pub fn toggle_alt_speeds(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<()> {
    post(t, c, "/api/v2/transfer/toggleSpeedLimitsMode", &[])
}

fn text_of(response: &Response) -> String {
    String::from_utf8_lossy(&response.body)
        .trim()
        .trim_matches('"')
        .to_owned()
}

pub fn parse_transfer(v: &Value) -> Transfer {
    Transfer {
        dl_speed: i(v, "dl_info_speed").max(0) as u64,
        up_speed: i(v, "up_info_speed").max(0) as u64,
        dl_limit: i(v, "dl_rate_limit").max(0) as u64,
        up_limit: i(v, "up_rate_limit").max(0) as u64,
        connection: s(v, "connection_status"),
    }
}

pub fn parse_torrents(v: &Value) -> Vec<Torrent> {
    let mut out: Vec<Torrent> = super::api::list(v)
        .iter()
        .map(|t| {
            let eta = i(t, "eta");
            Torrent {
                hash: s(t, "hash"),
                name: s(t, "name"),
                state: s(t, "state"),
                category: s(t, "category"),
                size: i(t, "size").max(0) as u64,
                progress: f(t, "progress").clamp(0., 1.) as f32,
                dl_speed: i(t, "dlspeed").max(0) as u64,
                up_speed: i(t, "upspeed").max(0) as u64,
                eta: (0..8_640_000).contains(&eta).then_some(eta as u64),
                ratio: f(t, "ratio").max(0.),
                seeds: i(t, "num_seeds"),
                peers: i(t, "num_leechs"),
                added: i(t, "added_on"),
            }
        })
        .collect();
    out.sort_by_key(|t| std::cmp::Reverse(t.added));
    out
}

/// Plain words for a torrent state. Version 5 renamed `paused…` to `stopped…`; both are known.
/// True when the torrent is stopped (`paused…` before qBittorrent 5, `stopped…` after).
pub fn is_stopped(state: &str) -> bool {
    matches!(state, "pausedDL" | "pausedUP" | "stoppedDL" | "stoppedUP")
}

pub fn state_label(state: &str) -> &'static str {
    match state {
        "downloading" | "forcedDL" => "Downloading",
        "metaDL" | "forcedMetaDL" => "Fetching metadata",
        "stalledDL" => "Stalled",
        "queuedDL" | "queuedUP" => "Queued",
        "checkingDL" | "checkingUP" | "checkingResumeData" => "Checking",
        "pausedDL" | "pausedUP" | "stoppedDL" | "stoppedUP" => "Stopped",
        "uploading" | "forcedUP" => "Seeding",
        "stalledUP" => "Seeding (idle)",
        "allocating" => "Allocating",
        "moving" => "Moving",
        "error" => "Error",
        "missingFiles" => "Files missing",
        _ => "Other",
    }
}

pub fn is_problem(state: &str) -> bool {
    matches!(state, "error" | "missingFiles")
}

pub fn overview(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<Overview> {
    let transfer = parse_transfer(
        &get(t, c, "/api/v2/transfer/info")?
            .json()
            .ok_or_else(|| format!("{NAME} sent something that is not JSON"))?,
    );
    let (list, truncated) = match get(t, c, "/api/v2/torrents/info?sort=added_on&reverse=true") {
        Ok(r) => (r, false),
        Err(e) if e.contains("too large") => (
            get(
                t,
                c,
                &format!("/api/v2/torrents/info?sort=added_on&reverse=true&limit={FALLBACK_LIMIT}"),
            )?,
            true,
        ),
        Err(e) => return Err(e),
    };
    let torrents = parse_torrents(
        &list
            .json()
            .ok_or_else(|| format!("{NAME} sent something that is not JSON"))?,
    );
    let version = get(t, c, "/api/v2/app/version")
        .map(|r| text_of(&r))
        .unwrap_or_default();
    // Plain text "1" or "0"; not worth failing the whole screen for.
    let alt_speeds = get(t, c, "/api/v2/transfer/speedLimitsMode")
        .map(|r| text_of(&r) == "1")
        .unwrap_or(false);
    Ok(Overview {
        version,
        transfer,
        torrents,
        truncated,
        alt_speeds,
    })
}

/// Connection test: signs in, then one authenticated read (the version).
pub fn test(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<ConnState> {
    store_cookie(c, None);
    let version = text_of(&get(t, c, "/api/v2/app/version")?);
    if version.is_empty() || version.contains('<') {
        return Err("Got a web page instead of the API: check the base URL".into());
    }
    let api = get(t, c, "/api/v2/app/webapiVersion")
        .map(|r| text_of(&r))
        .ok()
        .filter(|v| !v.is_empty() && !v.contains('<'));
    Ok(ConnState::Connected {
        version: version.trim_start_matches('v').to_owned(),
        api,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::fake::Fake;
    use serde_json::json;

    fn cfg() -> ServiceConfig {
        ServiceConfig {
            enabled: true,
            host: "192.168.1.20".into(),
            port: Some(8080),
            username: "admin".into(),
            password: "secret".into(),
            ..Default::default()
        }
    }

    fn fresh() -> ServiceConfig {
        // Each test uses its own port so the shared session map never leaks between tests.
        use std::sync::atomic::{AtomicU16, Ordering};
        static NEXT: AtomicU16 = AtomicU16::new(20_000);
        ServiceConfig {
            port: Some(NEXT.fetch_add(1, Ordering::Relaxed)),
            ..cfg()
        }
    }

    const COOKIE: &[(&str, &str)] = &[("set-cookie", "QBT_SID_8080=abc123; HttpOnly; path=/")];

    #[test]
    fn eta_unknown_and_progress_are_tolerated() {
        let t = parse_torrents(&json!([
            {"hash":"a","name":"A","state":"downloading","size":100,"progress":0.5,"eta":60,"added_on":1},
            {"hash":"b","name":"B","state":"stalledDL","size":"7","progress":1.7,"eta":8640000,"added_on":2},
            {"name":"C"}
        ]));
        assert_eq!(t[0].name, "B", "newest first");
        assert_eq!(t[0].eta, None);
        assert_eq!(t[0].progress, 1.);
        assert_eq!(t[0].size, 7);
        assert_eq!(t[1].eta, Some(60));
        assert!(t.last().unwrap().state.is_empty());
    }

    #[test]
    fn without_a_username_it_skips_the_login() {
        // qBittorrent's "Bypass authentication" for the TV's address: no login call at all.
        let mut c = fresh();
        c.username.clear();
        c.password.clear();
        assert!(c.configured_for(KIND));
        let fake = Fake::new().on(Method::Get, "/api/v2/app/version", 200, "v5.0.2");
        assert!(get(&fake, &c, "/api/v2/app/version").is_ok());
        assert!(fake.called(Method::Post, "/api/v2/auth/login").is_none());
        let refused = Fake::new().on(Method::Get, "/api/v2/app/version", 403, "Forbidden");
        assert!(
            get(&refused, &c, "/api/v2/app/version")
                .unwrap_err()
                .contains("wants a login")
        );
        assert!(refused.called(Method::Post, "/api/v2/auth/login").is_none());
    }

    #[test]
    fn states_from_both_api_generations_have_words() {
        assert_eq!(state_label("pausedUP"), "Stopped");
        assert_eq!(state_label("stoppedDL"), "Stopped");
        assert_eq!(state_label("somethingNew"), "Other");
        assert!(is_problem("missingFiles"));
    }

    #[test]
    fn sign_in_sends_the_form_and_the_cookie_is_reused() {
        let c = fresh();
        let fake = Fake::new()
            .on_headers(Method::Post, "/api/v2/auth/login", 204, "", COOKIE)
            .on(Method::Get, "/api/v2/app/version", 200, "v5.3.0")
            .on(Method::Get, "/api/v2/app/webapiVersion", 200, "2.12.0");
        assert_eq!(
            test(&fake, &c).unwrap(),
            ConnState::Connected {
                version: "5.3.0".into(),
                api: Some("2.12.0".into())
            }
        );
        let calls = fake.calls.lock().unwrap();
        let form = calls[0].2.as_ref().unwrap();
        assert_eq!(form["username"], "admin");
        assert_eq!(form["password"], "secret");
        let sent = fake.sent_headers.lock().unwrap();
        let has = |n: usize, name: &str| {
            sent[n]
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.clone())
        };
        assert_eq!(has(1, "Cookie").as_deref(), Some("QBT_SID_8080=abc123"));
        assert!(has(0, "Cookie").is_none());
        assert_eq!(
            has(0, "Origin").unwrap(),
            has(0, "Referer").unwrap().trim_end_matches('/')
        );
        // One login for both reads.
        assert_eq!(
            calls.iter().filter(|c| c.1.contains("auth/login")).count(),
            1
        );
    }

    #[test]
    fn old_versions_answer_200_with_ok_or_fails() {
        let c = fresh();
        let ok = Fake::new()
            .on_headers(Method::Post, "/api/v2/auth/login", 200, "Ok.", COOKIE)
            .on(Method::Get, "/api/v2/app/version", 200, "v4.6.7");
        assert!(test(&ok, &c).is_ok());
        let c = fresh();
        let bad = Fake::new().on(Method::Post, "/api/v2/auth/login", 200, "Fails.");
        assert!(
            test(&bad, &c)
                .unwrap_err()
                .contains("username and password")
        );
    }

    #[test]
    fn a_ban_and_a_wrong_password_are_told_apart() {
        let c = fresh();
        let fake = Fake::new().on(Method::Post, "/api/v2/auth/login", 403, "");
        let e = test(&fake, &c).unwrap_err();
        assert!(e.contains("banned"), "{e}");
        assert_eq!(fake.calls.lock().unwrap().len(), 1, "a ban is not retried");
        let c = fresh();
        let fake = Fake::new().on(Method::Post, "/api/v2/auth/login", 401, "");
        assert!(
            test(&fake, &c)
                .unwrap_err()
                .contains("username and password")
        );
    }

    #[test]
    fn a_login_without_a_cookie_still_works_when_the_server_allows_it() {
        let c = fresh();
        let fake = Fake::new()
            .on(Method::Post, "/api/v2/auth/login", 204, "")
            .on(Method::Get, "/api/v2/app/version", 200, "v5.0.0");
        assert!(test(&fake, &c).is_ok());
        let sent = fake.sent_headers.lock().unwrap();
        assert!(sent[1].iter().all(|(k, _)| k != "Cookie"));
    }

    /// A server that signs in and keeps the session, for the control tests.
    fn signed_in() -> Fake {
        Fake::new().on_headers(Method::Post, "/api/v2/auth/login", 204, "", COOKIE)
    }

    #[test]
    fn controls_use_the_new_names_and_fall_back_to_the_old_ones() {
        let c = fresh();
        let v5 = signed_in()
            .on(Method::Post, "/api/v2/torrents/stop", 200, "")
            .on(Method::Post, "/api/v2/torrents/start", 200, "");
        pause(&v5, &c, Some("abc")).unwrap();
        resume(&v5, &c, None).unwrap();
        assert_eq!(
            v5.called(Method::Post, "/api/v2/torrents/stop"),
            Some(Some(serde_json::json!({"hashes": "abc"})))
        );
        assert_eq!(
            v5.called(Method::Post, "/api/v2/torrents/start"),
            Some(Some(serde_json::json!({"hashes": "all"})))
        );
        let c = fresh();
        let v4 = signed_in()
            .on(Method::Post, "/api/v2/torrents/stop", 404, "")
            .on(Method::Post, "/api/v2/torrents/pause", 200, "");
        pause(&v4, &c, None).unwrap();
        assert!(v4.called(Method::Post, "/api/v2/torrents/pause").is_some());
    }

    #[test]
    fn removing_says_whether_the_files_go_too() {
        let c = fresh();
        let fake = signed_in().on(Method::Post, "/api/v2/torrents/delete", 200, "");
        delete(&fake, &c, "abc", true).unwrap();
        assert_eq!(
            fake.called(Method::Post, "/api/v2/torrents/delete"),
            Some(Some(
                serde_json::json!({"hashes": "abc", "deleteFiles": "true"})
            ))
        );
        let c = fresh();
        let fake = signed_in().on(Method::Post, "/api/v2/torrents/delete", 200, "");
        delete(&fake, &c, "abc", false).unwrap();
        assert_eq!(
            fake.called(Method::Post, "/api/v2/torrents/delete"),
            Some(Some(
                serde_json::json!({"hashes": "abc", "deleteFiles": "false"})
            ))
        );
    }

    #[test]
    fn a_failed_control_is_an_error_and_alt_speeds_toggle() {
        let c = fresh();
        let fake = signed_in()
            .on(Method::Post, "/api/v2/torrents/delete", 409, "")
            .on(
                Method::Post,
                "/api/v2/transfer/toggleSpeedLimitsMode",
                200,
                "",
            );
        assert!(delete(&fake, &c, "abc", false).is_err());
        toggle_alt_speeds(&fake, &c).unwrap();
        assert!(
            fake.called(Method::Post, "/api/v2/transfer/toggleSpeedLimitsMode")
                .is_some()
        );
    }

    #[test]
    fn an_expired_session_signs_in_once_more() {
        let c = fresh();
        store_cookie(&c, Some("SID=old".into()));
        let fake = Fake::new()
            .on(Method::Get, "/api/v2/app/version", 403, "Forbidden")
            .on_headers(Method::Post, "/api/v2/auth/login", 204, "", COOKIE);
        // The Fake answers the same route twice, so the retry is also refused: it must give up.
        let e = get(&fake, &c, "/api/v2/app/version").unwrap_err();
        assert!(e.contains("username and password"), "{e}");
        let calls = fake.calls.lock().unwrap();
        assert_eq!(
            calls.iter().filter(|c| c.1.contains("auth/login")).count(),
            1
        );
        assert_eq!(
            calls.iter().filter(|c| c.1.contains("app/version")).count(),
            2
        );
    }

    #[test]
    fn wrong_base_url_and_web_pages_are_readable() {
        let c = fresh();
        let fake = Fake::new().on(Method::Post, "/api/v2/auth/login", 404, "");
        assert!(test(&fake, &c).unwrap_err().contains("base URL"));
        let c = fresh();
        let fake = Fake::new()
            .on(Method::Post, "/api/v2/auth/login", 204, "")
            .on(
                Method::Get,
                "/api/v2/app/version",
                200,
                "<html>login</html>",
            );
        assert!(test(&fake, &c).unwrap_err().contains("web page"));
    }

    #[test]
    fn the_secret_never_appears_in_a_request_path() {
        let c = fresh();
        let fake = Fake::new()
            .on(Method::Post, "/api/v2/auth/login", 204, "")
            .on(
                Method::Get,
                "/api/v2/transfer/info",
                200,
                r#"{"dl_info_speed":5}"#,
            )
            .on(Method::Get, "/api/v2/torrents/info", 200, "[]")
            .on(Method::Get, "/api/v2/app/version", 200, "v5");
        let o = overview(&fake, &c).unwrap();
        assert_eq!(o.transfer.dl_speed, 5);
        assert!(
            fake.calls
                .lock()
                .unwrap()
                .iter()
                .all(|call| !call.1.contains("secret"))
        );
    }

    #[test]
    fn needs_a_username_to_be_set_up() {
        let mut c = cfg();
        c.username.clear();
        assert!(get(&Fake::new(), &c, "/api/v2/app/version").is_err());
    }

    #[test]
    fn the_origin_drops_the_base_path() {
        assert_eq!(
            origin("https://nas.local:8443/qbt"),
            "https://nas.local:8443"
        );
        assert_eq!(
            origin("http://192.168.1.20:8080"),
            "http://192.168.1.20:8080"
        );
    }
}
