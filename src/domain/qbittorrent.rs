//! qBittorrent (WebUI API v2): the torrent list, transfer speeds, pausing, resuming, removing and
//! the alternative speed limits. The WebUI uses a session cookie from a form login; when the
//! server lets this network in without a login, no username is needed. qBittorrent 5 renamed
//! pause and resume to stop and start, so the new names are tried first.
use super::api::{ApiResult, explain, f, i, list, net, query_escape, s};
use crate::core::{
    config::ServiceConfig,
    http::{Method, Response, Transport},
};
use serde_json::Value;
use std::{collections::HashMap, sync::Mutex};

const NAME: &str = "qBittorrent";
const REJECTED: &str = "Username or password rejected";

/// Session cookies per server, reused until qBittorrent rejects them.
static SESSIONS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

fn server_key(c: &ServiceConfig) -> String {
    c.base().unwrap_or_default()
}

fn cached(c: &ServiceConfig) -> Option<String> {
    SESSIONS.lock().ok()?.as_ref()?.get(&server_key(c)).cloned()
}

fn store(c: &ServiceConfig, cookie: Option<String>) {
    if let Ok(mut map) = SESSIONS.lock() {
        let map = map.get_or_insert_with(HashMap::new);
        match cookie {
            Some(cookie) => map.insert(server_key(c), cookie),
            None => map.remove(&server_key(c)),
        };
    }
}

/// The username and password are qBittorrent's own login here, not a proxy's: keep them out of
/// the HTTP basic auth header.
fn plain(c: &ServiceConfig) -> ServiceConfig {
    let mut c = c.clone();
    c.username.clear();
    c.password.clear();
    c
}

fn login(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<String> {
    let form = format!(
        "username={}&password={}",
        query_escape(&c.username),
        query_escape(&c.password)
    );
    let referer = c.base().unwrap_or_default();
    let r = t
        .send_form(
            Method::Post,
            &plain(c),
            "/api/v2/auth/login",
            &[("Referer", referer)],
            Some(&form),
        )
        .map_err(net)?;
    match r.status {
        401 => Err(REJECTED.into()),
        403 => Err(
            "qBittorrent banned this TV after too many failed logins: wait a while, then retry"
                .into(),
        ),
        200 | 204 => {
            // Versions before 5.2 answer 200 "Fails." for a wrong password.
            if r.text().eq_ignore_ascii_case("fails.") {
                return Err(REJECTED.into());
            }
            let cookie = r
                .set_cookie
                .ok_or("qBittorrent did not start a session: check the address")?;
            store(c, Some(cookie.clone()));
            Ok(cookie)
        }
        _ => Err(explain(&r, NAME)),
    }
}

/// One call with the session; logs in and retries once when the session is missing or expired.
fn request(
    t: &dyn Transport,
    c: &ServiceConfig,
    method: Method,
    path: &str,
    form: Option<&str>,
) -> ApiResult<Response> {
    let plain = plain(c);
    let mut cookie = cached(c);
    for attempt in 0..2 {
        let headers: Vec<(&str, String)> = cookie.iter().map(|k| ("Cookie", k.clone())).collect();
        let r = t
            .send_form(method, &plain, path, &headers, form)
            .map_err(net)?;
        if matches!(r.status, 401 | 403) {
            if attempt == 1 {
                return Err(REJECTED.into());
            }
            if c.username.trim().is_empty() {
                return Err("qBittorrent wants a login: enter the username and password".into());
            }
            store(c, None);
            cookie = Some(login(t, c)?);
            continue;
        }
        if r.status / 100 != 2 && r.status != 404 {
            return Err(explain(&r, NAME));
        }
        return Ok(r);
    }
    Err(REJECTED.into())
}

fn ok_json(r: Response) -> ApiResult<Value> {
    if r.status / 100 != 2 || r.looks_like_html() {
        return Err(explain(&r, NAME));
    }
    r.json()
        .ok_or_else(|| format!("{NAME} sent something that is not JSON"))
}

/// Connection test: the version, from a call that needs the login.
pub fn test(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<String> {
    let r = request(t, c, Method::Get, "/api/v2/app/version", None)?;
    let text = r.text();
    if r.status / 100 != 2
        || text.starts_with('<')
        || !text.starts_with(|ch: char| ch == 'v' || ch.is_ascii_digit())
    {
        return Err(explain(&r, NAME));
    }
    Ok(text.trim_start_matches('v').to_owned())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Downloading,
    Stalled,
    Queued,
    Seeding,
    Paused,
    Checking,
    Error,
}

impl Phase {
    pub fn of(state: &str) -> Self {
        match state {
            "downloading" | "forcedDL" | "metaDL" | "forcedMetaDL" => Self::Downloading,
            "stalledDL" => Self::Stalled,
            "queuedDL" | "queuedUP" => Self::Queued,
            "uploading" | "stalledUP" | "forcedUP" => Self::Seeding,
            "pausedDL" | "pausedUP" | "stoppedDL" | "stoppedUP" => Self::Paused,
            "error" | "missingFiles" => Self::Error,
            _ => Self::Checking,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Downloading => "Downloading",
            Self::Stalled => "Stalled",
            Self::Queued => "Queued",
            Self::Seeding => "Seeding",
            Self::Paused => "Paused",
            Self::Checking => "Checking",
            Self::Error => "Error",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Torrent {
    pub hash: String,
    pub name: String,
    pub state: String,
    /// 0 to 1.
    pub progress: f64,
    pub down: i64,
    pub up: i64,
    pub size: i64,
    /// Seconds; qBittorrent reports 8640000 for "never".
    pub eta: i64,
    pub category: String,
    pub ratio: f64,
    pub seeds: i64,
    pub peers: i64,
    /// Comma-separated, as qBittorrent sends them.
    pub tags: String,
    pub tracker: String,
    pub save_path: String,
    pub content_path: String,
    /// Bytes moved for this torrent so far.
    pub downloaded: i64,
    pub uploaded: i64,
    /// Size of all the files, whether or not they are selected (`size` is the selected ones).
    pub total_size: i64,
}

impl Torrent {
    /// Stopped with everything downloaded: finished, not merely paused.
    pub fn done(&self) -> bool {
        self.phase() == Phase::Paused && self.progress >= 1.
    }

    /// The state as shown: "Done" for a finished torrent that is stopped.
    pub fn label(&self) -> &'static str {
        if self.done() {
            "Done"
        } else {
            self.phase().label()
        }
    }

    pub fn phase(&self) -> Phase {
        Phase::of(&self.state)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    pub version: String,
    pub down: i64,
    pub up: i64,
    /// Data moved since qBittorrent started, in bytes.
    pub down_total: i64,
    pub up_total: i64,
    pub alt_speeds: bool,
    /// "connected", "firewalled" or "disconnected".
    pub connection: String,
    pub torrents: Vec<Torrent>,
}

pub fn overview(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<Overview> {
    let torrents = ok_json(request(
        t,
        c,
        Method::Get,
        "/api/v2/torrents/info?sort=added_on&reverse=true",
        None,
    )?)?;
    let transfer = ok_json(request(t, c, Method::Get, "/api/v2/transfer/info", None)?)?;
    // Both are plain text; neither is worth failing the whole screen for.
    let alt = request(t, c, Method::Get, "/api/v2/transfer/speedLimitsMode", None)
        .map(|r| r.text() == "1")
        .unwrap_or(false);
    let version = request(t, c, Method::Get, "/api/v2/app/version", None)
        .map(|r| r.text().trim_start_matches('v').to_owned())
        .unwrap_or_default();
    Ok(Overview {
        version,
        down: i(&transfer, "dl_info_speed"),
        up: i(&transfer, "up_info_speed"),
        down_total: i(&transfer, "dl_info_data"),
        up_total: i(&transfer, "up_info_data"),
        alt_speeds: alt,
        connection: s(&transfer, "connection_status"),
        torrents: list(&torrents)
            .iter()
            .map(|v| Torrent {
                hash: s(v, "hash"),
                name: s(v, "name"),
                state: s(v, "state"),
                progress: f(v, "progress"),
                down: i(v, "dlspeed"),
                up: i(v, "upspeed"),
                size: i(v, "size"),
                eta: i(v, "eta"),
                category: s(v, "category"),
                ratio: f(v, "ratio"),
                seeds: i(v, "num_seeds"),
                peers: i(v, "num_leechs"),
                tags: s(v, "tags"),
                tracker: s(v, "tracker"),
                save_path: s(v, "save_path"),
                content_path: s(v, "content_path"),
                downloaded: i(v, "downloaded"),
                uploaded: i(v, "uploaded"),
                total_size: i(v, "total_size"),
            })
            .collect(),
    })
}

/// Totals qBittorrent keeps across sessions, from the sync data's server state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Totals {
    /// Bytes downloaded and uploaded over all time.
    pub down_all: i64,
    pub up_all: i64,
    /// Share ratio over all time.
    pub ratio: f64,
    /// Free bytes on the disk of the default save path.
    pub free: i64,
}

pub fn totals(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<Totals> {
    let sync = ok_json(request(
        t,
        c,
        Method::Get,
        "/api/v2/sync/maindata?rid=0",
        None,
    )?)?;
    let state = sync
        .get("server_state")
        .ok_or("qBittorrent sent no totals")?;
    Ok(Totals {
        down_all: i(state, "alltime_dl"),
        up_all: i(state, "alltime_ul"),
        // The ratio comes as text ("1.52"), the other numbers as numbers.
        ratio: s(state, "global_ratio")
            .parse()
            .unwrap_or_else(|_| f(state, "global_ratio")),
        free: i(state, "free_space_on_disk"),
    })
}

/// What the torrent's details page needs beyond the list: averages, pieces and dates.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Properties {
    pub comment: String,
    pub pieces_have: i64,
    pub pieces_num: i64,
    pub piece_size: i64,
    /// Average speeds over the torrent's life, in bytes a second.
    pub avg_down: i64,
    pub avg_up: i64,
    /// Unix seconds; completion is -1 until the torrent is complete.
    pub added: i64,
    pub completed: i64,
}

pub fn properties(t: &dyn Transport, c: &ServiceConfig, hash: &str) -> ApiResult<Properties> {
    let v = ok_json(request(
        t,
        c,
        Method::Get,
        &format!("/api/v2/torrents/properties?hash={}", query_escape(hash)),
        None,
    )?)?;
    Ok(Properties {
        comment: s(&v, "comment"),
        pieces_have: i(&v, "pieces_have"),
        pieces_num: i(&v, "pieces_num"),
        piece_size: i(&v, "piece_size"),
        avg_down: i(&v, "dl_speed_avg"),
        avg_up: i(&v, "up_speed_avg"),
        added: i(&v, "addition_date"),
        completed: i(&v, "completion_date"),
    })
}

/// One file of a torrent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct File {
    pub index: i64,
    /// The path inside the torrent, with `/` between folders.
    pub name: String,
    pub size: i64,
    /// 0 to 1.
    pub progress: f64,
    /// False when the file is set to "do not download".
    pub wanted: bool,
}

pub fn files(t: &dyn Transport, c: &ServiceConfig, hash: &str) -> ApiResult<Vec<File>> {
    let v = ok_json(request(
        t,
        c,
        Method::Get,
        &format!("/api/v2/torrents/files?hash={}", query_escape(hash)),
        None,
    )?)?;
    Ok(list(&v)
        .iter()
        .enumerate()
        .map(|(n, f)| File {
            index: v_index(f, n),
            name: s(f, "name"),
            size: i(f, "size"),
            progress: self::f(f, "progress"),
            wanted: i(f, "priority") != 0,
        })
        .collect())
}

/// Older versions leave out `index`: the position in the list is the file's id then.
fn v_index(file: &Value, position: usize) -> i64 {
    file.get("index")
        .and_then(Value::as_i64)
        .unwrap_or(position as i64)
}

/// Selects (normal priority) or deselects (do not download) files of a torrent.
pub fn set_wanted(
    t: &dyn Transport,
    c: &ServiceConfig,
    hash: &str,
    ids: &[i64],
    wanted: bool,
) -> ApiResult<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let ids: Vec<String> = ids.iter().map(i64::to_string).collect();
    let form = format!(
        "hash={}&id={}&priority={}",
        query_escape(hash),
        query_escape(&ids.join("|")),
        i32::from(wanted)
    );
    let r = request(t, c, Method::Post, "/api/v2/torrents/filePrio", Some(&form))?;
    if r.status / 100 != 2 {
        return Err(explain(&r, NAME));
    }
    Ok(())
}

fn hashes(hash: Option<&str>) -> String {
    format!("hashes={}", query_escape(hash.unwrap_or("all")))
}

/// Tries the qBittorrent 5 name first and the older one when the server does not know it.
fn either(t: &dyn Transport, c: &ServiceConfig, new: &str, old: &str, form: &str) -> ApiResult<()> {
    let r = request(t, c, Method::Post, new, Some(form))?;
    if r.status == 404 {
        let r = request(t, c, Method::Post, old, Some(form))?;
        if r.status / 100 != 2 {
            return Err(explain(&r, NAME));
        }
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

pub fn resume(t: &dyn Transport, c: &ServiceConfig, hash: Option<&str>) -> ApiResult<()> {
    either(
        t,
        c,
        "/api/v2/torrents/start",
        "/api/v2/torrents/resume",
        &hashes(hash),
    )
}

pub fn delete(t: &dyn Transport, c: &ServiceConfig, hash: &str, files: bool) -> ApiResult<()> {
    let form = format!("{}&deleteFiles={files}", hashes(Some(hash)));
    let r = request(t, c, Method::Post, "/api/v2/torrents/delete", Some(&form))?;
    if r.status / 100 != 2 {
        return Err(explain(&r, NAME));
    }
    Ok(())
}

pub fn toggle_alt_speeds(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<()> {
    let r = request(
        t,
        c,
        Method::Post,
        "/api/v2/transfer/toggleSpeedLimitsMode",
        Some(""),
    )?;
    if r.status / 100 != 2 {
        return Err(explain(&r, NAME));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::fake::{Fake, config};
    use serde_json::json;

    /// Each test uses its own address so the shared session cache cannot leak between them.
    fn config_for(host: &str) -> ServiceConfig {
        ServiceConfig {
            host: host.into(),
            username: "admin".into(),
            password: "pa ss&".into(),
            ..config()
        }
    }

    #[test]
    fn logs_in_with_a_form_and_keeps_the_cookie() {
        let c = config_for("192.168.1.31");
        store(&c, None);
        let fake = Fake::new()
            .on(Method::Post, "/api/v2/auth/login", 200, "Ok.")
            .cookie("/api/v2/auth/login", "SID=abc");
        assert_eq!(login(&fake, &c).unwrap(), "SID=abc");
        let sent = fake.called(Method::Post, "/api/v2/auth/login").unwrap();
        assert_eq!(
            sent,
            Some(json!("username=admin&password=pa%20ss%26|")),
            "the form is URL-encoded and no cookie is sent yet"
        );
        assert_eq!(cached(&c), Some("SID=abc".into()));
    }

    #[test]
    fn a_wrong_password_and_a_ban_are_explained() {
        let c = config_for("192.168.1.32");
        let fails = Fake::new().on(Method::Post, "/api/v2/auth/login", 200, "Fails.");
        assert_eq!(login(&fails, &c), Err(REJECTED.into()));
        let v5 = Fake::new().on(Method::Post, "/api/v2/auth/login", 401, "");
        assert_eq!(login(&v5, &c), Err(REJECTED.into()));
        let banned = Fake::new().on(Method::Post, "/api/v2/auth/login", 403, "");
        assert!(login(&banned, &c).unwrap_err().contains("banned"));
    }

    #[test]
    fn without_a_username_a_login_request_is_explained() {
        let mut c = config_for("192.168.1.33");
        c.username.clear();
        store(&c, None);
        let fake = Fake::new().on(Method::Get, "/api/v2/app/version", 403, "Forbidden");
        assert!(test(&fake, &c).unwrap_err().contains("wants a login"));
    }

    #[test]
    fn reads_torrents_and_transfer_info() {
        let c = config_for("192.168.1.34");
        store(&c, Some("SID=x".into()));
        let fake = Fake::new()
            .on(
                Method::Get,
                "/api/v2/torrents/info",
                200,
                r#"[{"hash":"h1","name":"Linux ISO","state":"downloading","progress":0.5,"dlspeed":2000,"upspeed":10,
                     "size":4000,"eta":60,"category":"iso","ratio":0.25,"num_seeds":4,"num_leechs":2},
                    {"hash":"h2","name":"Old","state":"stoppedUP","progress":1,"dlspeed":0,"upspeed":0,"size":10,"eta":8640000}]"#,
            )
            .on(
                Method::Get,
                "/api/v2/transfer/info",
                200,
                r#"{"dl_info_speed":2000,"up_info_speed":10,"dl_info_data":99,"up_info_data":7,"connection_status":"connected"}"#,
            )
            .on(Method::Get, "/api/v2/transfer/speedLimitsMode", 200, "1")
            .on(Method::Get, "/api/v2/app/version", 200, "v5.0.2");
        let o = overview(&fake, &c).unwrap();
        assert_eq!(o.version, "5.0.2");
        assert!(o.alt_speeds);
        assert_eq!(o.torrents.len(), 2);
        assert_eq!(o.torrents[0].phase(), Phase::Downloading);
        assert_eq!(o.torrents[1].phase(), Phase::Paused);
        assert_eq!(o.torrents[0].peers, 2);
        let calls = fake.calls.lock().unwrap();
        assert!(
            calls.iter().all(|c| c
                .2
                .as_ref()
                .is_some_and(|b| b.as_str().unwrap().ends_with("|SID=x"))),
            "every call carries the session cookie"
        );
    }

    #[test]
    fn reads_files_and_selects_them() {
        let c = config_for("192.168.1.38");
        store(&c, Some("SID=x".into()));
        let fake = Fake::new()
            .on(
                Method::Get,
                "/api/v2/torrents/files",
                200,
                r#"[{"index":0,"name":"Movie/a.mkv","size":100,"progress":0.5,"priority":1},
                    {"index":1,"name":"Movie/Subs/en.srt","size":5,"progress":1,"priority":0}]"#,
            )
            .on(Method::Post, "/api/v2/torrents/filePrio", 200, "");
        let files = files(&fake, &c, "abc").unwrap();
        assert!(files[0].wanted && !files[1].wanted);
        assert_eq!(files[1].name, "Movie/Subs/en.srt");
        set_wanted(&fake, &c, "abc", &[0, 1], false).unwrap();
        assert_eq!(
            fake.called(Method::Post, "/api/v2/torrents/filePrio"),
            Some(Some(json!("hash=abc&id=0%7C1&priority=0|SID=x")))
        );
    }

    #[test]
    fn reads_a_torrents_properties() {
        let c = config_for("192.168.1.39");
        store(&c, Some("SID=x".into()));
        let fake = Fake::new().on(
            Method::Get,
            "/api/v2/torrents/properties",
            200,
            r#"{"pieces_have":365,"pieces_num":1025,"piece_size":1048576,"dl_speed_avg":3000,"up_speed_avg":1000,"addition_date":1700000000,"completion_date":-1}"#,
        );
        let p = properties(&fake, &c, "abc").unwrap();
        assert_eq!((p.pieces_have, p.pieces_num, p.avg_down), (365, 1025, 3000));
        assert_eq!(p.completed, -1);
    }

    #[test]
    fn a_stopped_finished_torrent_is_done() {
        let mut t = Torrent {
            state: "stoppedUP".into(),
            progress: 1.,
            ..Torrent::default()
        };
        assert_eq!(t.label(), "Done");
        t.progress = 0.4;
        assert_eq!(t.label(), "Paused");
        t.state = "downloading".into();
        t.progress = 1.;
        assert_eq!(t.label(), "Downloading");
    }

    #[test]
    fn pause_falls_back_to_the_pre_5_name() {
        let c = config_for("192.168.1.35");
        store(&c, Some("SID=x".into()));
        let fake = Fake::new()
            .on(Method::Post, "/api/v2/torrents/stop", 404, "")
            .on(Method::Post, "/api/v2/torrents/pause", 200, "");
        pause(&fake, &c, Some("abc")).unwrap();
        pause(&fake, &c, None).unwrap();
        let calls = fake.calls.lock().unwrap();
        assert_eq!(calls[1].1, "/api/v2/torrents/pause");
        assert_eq!(calls[1].2, Some(json!("hashes=abc|SID=x")));
        assert_eq!(calls[3].2, Some(json!("hashes=all|SID=x")));
    }

    #[test]
    fn delete_says_whether_to_remove_the_files() {
        let c = config_for("192.168.1.36");
        store(&c, Some("SID=x".into()));
        let fake = Fake::new().on(Method::Post, "/api/v2/torrents/delete", 200, "");
        delete(&fake, &c, "abc", true).unwrap();
        assert_eq!(
            fake.called(Method::Post, "/api/v2/torrents/delete"),
            Some(Some(json!("hashes=abc&deleteFiles=true|SID=x")))
        );
    }

    #[test]
    fn totals_come_from_the_server_state() {
        let c = config_for("192.168.1.37");
        store(&c, Some("SID=x".into()));
        let fake = Fake::new().on(
            Method::Get,
            "/api/v2/sync/maindata",
            200,
            r#"{"server_state":{"alltime_dl":5000,"alltime_ul":7500,
                "global_ratio":"1.50","free_space_on_disk":123456}}"#,
        );
        let totals = totals(&fake, &c).unwrap();
        assert_eq!((totals.down_all, totals.up_all), (5000, 7500));
        assert_eq!((totals.ratio, totals.free), (1.5, 123_456));
    }

    #[test]
    fn states_group_into_phases() {
        assert_eq!(Phase::of("forcedUP"), Phase::Seeding);
        assert_eq!(Phase::of("pausedDL"), Phase::Paused);
        assert_eq!(Phase::of("queuedDL"), Phase::Queued);
        assert_eq!(Phase::of("missingFiles"), Phase::Error);
        assert_eq!(Phase::of("checkingResumeData"), Phase::Checking);
    }
}
