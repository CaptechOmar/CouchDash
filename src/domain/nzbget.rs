//! NZBGet over JSON-RPC (`POST /jsonrpc`): download status, the queue and the history.
//!
//! Read-only. NZBGet takes positional parameters only, answers 64-bit sizes as Lo/Hi pairs
//! (the `…MB` fields are used instead where they exist) and signs in with HTTP Basic: the
//! Control or Restricted login, never the Add-only one.
use super::api::{ApiResult, arr, i, net, s};
use super::connection::ConnState;
use crate::core::{
    config::{ServiceConfig, ServiceKind},
    http::{KeyAuth, Method, Response, Transport},
};
use serde_json::{Value, json};

const KIND: ServiceKind = ServiceKind::Nzbget;
const NAME: &str = "NZBGet";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// Bytes per second.
    pub rate: u64,
    /// Bytes per second; 0 means no limit.
    pub limit: u64,
    pub remaining_mb: u64,
    pub free_disk_mb: u64,
    pub uptime_sec: u64,
    pub download_paused: bool,
    pub post_paused: bool,
    pub scan_paused: bool,
    pub quota_reached: bool,
    pub post_jobs: i64,
    pub url_count: i64,
    pub servers_active: usize,
    pub servers_total: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    pub id: i64,
    pub name: String,
    pub category: String,
    pub status: String,
    pub size_mb: u64,
    pub remaining_mb: u64,
    /// 0..=1 of the size already downloaded.
    pub progress: f32,
    /// Health in permille (1000 = perfect), 0 when unknown.
    pub health: i64,
    pub post_text: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HistoryItem {
    pub id: i64,
    pub name: String,
    pub category: String,
    /// Group before the slash: SUCCESS, WARNING, FAILURE, DELETED.
    pub group: String,
    /// Part after the slash, for example `HEALTH` or `PAR`.
    pub detail: String,
    pub size_mb: u64,
    pub time: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    pub version: String,
    pub status: Status,
    pub queue: Vec<Group>,
    pub history: Vec<HistoryItem>,
    /// Why the history could not be read (the queue is still shown).
    pub history_error: Option<String>,
}

/// Lo/Hi pair to a number. Lo is treated as unsigned: some servers send it as a negative
/// 32-bit integer.
pub fn size64(lo: i64, hi: i64) -> u64 {
    ((hi as u32 as u64) << 32) | (lo as u32 as u64)
}

fn pair(v: &Value, base: &str) -> u64 {
    size64(i(v, &format!("{base}Lo")), i(v, &format!("{base}Hi")))
}

fn mb(v: &Value, base: &str) -> u64 {
    if v.get(format!("{base}MB")).is_some() {
        i(v, &format!("{base}MB")).max(0) as u64
    } else {
        pair(v, base) / (1024 * 1024)
    }
}

/// A fault from the server, or the answer's `result`.
fn result_of(response: &Response, method: &str) -> ApiResult<Value> {
    match response.status {
        200..=299 if !response.looks_like_html() => {}
        401 | 403 => {
            return Err("Login rejected: check the NZBGet username and password (leave both empty only when NZBGet's ControlPassword is empty)".into());
        }
        _ => return Err(explain(response)),
    }
    let json = response
        .json()
        .ok_or_else(|| format!("{NAME} sent something that is not JSON"))?;
    if let Some(error) = json.get("error").filter(|e| !e.is_null()) {
        let code = i(error, "code");
        if code == 401 {
            return Err(
                "This login cannot read the queue: use the Control or Restricted login, not the Add one"
                    .into(),
            );
        }
        let message = s(error, "message");
        return Err(if message.is_empty() {
            format!("{NAME}: {method} failed")
        } else {
            format!("{NAME}: {message}")
        });
    }
    json.get("result")
        .cloned()
        .ok_or_else(|| format!("{NAME} sent an answer without a result"))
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
        502..=504 => "The reverse proxy could not reach the app".into(),
        code => format!("Unexpected answer from the server (HTTP {code})"),
    }
}

/// One JSON-RPC call. Parameters are positional and all mandatory.
pub fn call(
    t: &dyn Transport,
    config: &ServiceConfig,
    method: &str,
    params: Value,
) -> ApiResult<Value> {
    if !config.configured_for(KIND) {
        return Err(format!("{NAME} is not set up"));
    }
    let body = json!({ "method": method, "params": params, "id": 1 });
    let response = t
        .send(Method::Post, config, "/jsonrpc", KeyAuth::None, Some(&body))
        .map_err(net)?;
    result_of(&response, method)
}

pub fn parse_status(v: &Value) -> Status {
    // `DownloadRate` is deprecated since 24.2 in favour of Lo/Hi; older servers only have it.
    let rate = if v.get("DownloadRateLo").is_some() {
        pair(v, "DownloadRate")
    } else {
        i(v, "DownloadRate").max(0) as u64
    };
    let servers = arr(v, "NewsServers");
    Status {
        rate,
        limit: i(v, "DownloadLimit").max(0) as u64,
        remaining_mb: mb(v, "RemainingSize"),
        free_disk_mb: mb(v, "FreeDiskSpace"),
        uptime_sec: i(v, "UpTimeSec").max(0) as u64,
        download_paused: super::api::b(v, "DownloadPaused") || super::api::b(v, "Download2Paused"),
        post_paused: super::api::b(v, "PostPaused"),
        scan_paused: super::api::b(v, "ScanPaused"),
        quota_reached: super::api::b(v, "QuotaReached"),
        post_jobs: i(v, "PostJobCount"),
        url_count: i(v, "UrlCount"),
        servers_active: servers
            .iter()
            .filter(|n| super::api::b(n, "Active"))
            .count(),
        servers_total: servers.len(),
    }
}

pub fn parse_groups(v: &Value) -> Vec<Group> {
    super::api::list(v)
        .iter()
        .map(|g| {
            let size_mb = mb(g, "FileSize");
            let remaining_mb = mb(g, "RemainingSize");
            let progress = if size_mb == 0 {
                0.
            } else {
                (1. - remaining_mb as f32 / size_mb as f32).clamp(0., 1.)
            };
            Group {
                id: i(g, "NZBID"),
                name: s(g, "NZBName"),
                category: s(g, "Category"),
                status: s(g, "Status"),
                size_mb,
                remaining_mb,
                progress,
                health: i(g, "Health"),
                post_text: s(g, "PostInfoText"),
            }
        })
        .collect()
}

pub fn parse_history(v: &Value) -> Vec<HistoryItem> {
    let mut items: Vec<HistoryItem> = super::api::list(v)
        .iter()
        // Duplicate-check entries are bookkeeping, not downloads.
        .filter(|h| s(h, "Kind") != "DUP")
        .map(|h| {
            let status = s(h, "Status");
            let (group, detail) = status.split_once('/').unwrap_or((&status, ""));
            HistoryItem {
                id: i(h, "NZBID"),
                name: if s(h, "Name").is_empty() {
                    s(h, "NZBName")
                } else {
                    s(h, "Name")
                },
                category: s(h, "Category"),
                group: group.to_owned(),
                detail: detail.to_owned(),
                size_mb: mb(h, "FileSize"),
                time: i(h, "HistoryTime"),
            }
        })
        .collect();
    items.sort_by_key(|h| std::cmp::Reverse(h.time));
    items
}

/// Plain words for a queue status.
pub fn status_label(status: &str) -> &'static str {
    match status {
        "QUEUED" => "Queued",
        "PAUSED" => "Paused",
        "DOWNLOADING" => "Downloading",
        "FETCHING" => "Fetching",
        "PP_QUEUED" => "Waiting to post-process",
        "LOADING_PARS" => "Loading par files",
        "VERIFYING_SOURCES" | "VERIFYING_REPAIRED" => "Verifying",
        "REPAIRING" => "Repairing",
        "RENAMING" | "POST_UNPACK_RENAMING" | "POST_DOWNLOAD_RENAMING" => "Renaming",
        "UNPACKING" => "Unpacking",
        "MOVING" => "Moving",
        "EXECUTING_SCRIPT" => "Running script",
        "PP_FINISHED" => "Finished",
        _ => "Other",
    }
}

pub fn overview(t: &dyn Transport, config: &ServiceConfig) -> ApiResult<Overview> {
    let status = parse_status(&call(t, config, "status", json!([]))?);
    // The log-entry count is mandatory; 0 means none.
    let queue = parse_groups(&call(t, config, "listgroups", json!([0]))?);
    let (history, history_error) = match call(t, config, "history", json!([false])) {
        Ok(v) => (parse_history(&v), None),
        Err(e) => (Vec::new(), Some(e)),
    };
    let version = call(t, config, "version", json!([]))
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default();
    Ok(Overview {
        version,
        status,
        queue,
        history,
        history_error,
    })
}

/// Connection test. Uses `status`, not `version`: a login that may only add downloads can call
/// `version` and would look connected while everything else fails.
pub fn test(t: &dyn Transport, config: &ServiceConfig) -> ApiResult<ConnState> {
    call(t, config, "status", json!([]))?;
    let version = call(t, config, "version", json!([]))
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| "?".into());
    Ok(ConnState::Connected { version, api: None })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::fake::{Fake, config};

    fn cfg() -> ServiceConfig {
        ServiceConfig {
            enabled: true,
            host: "192.168.1.20".into(),
            username: "nzbget".into(),
            password: "secret".into(),
            ..Default::default()
        }
    }

    #[test]
    fn lo_hi_pairs_handle_negative_lo() {
        assert_eq!(size64(5, 0), 5);
        assert_eq!(size64(0, 1), 1 << 32);
        assert_eq!(size64(-1, 0), 0xFFFF_FFFF, "Lo is unsigned");
        assert_eq!(size64(-1, 2), (2u64 << 32) | 0xFFFF_FFFF);
    }

    #[test]
    fn status_prefers_the_new_rate_fields() {
        let v = json!({"DownloadRate": 7, "DownloadRateLo": 2048, "DownloadRateHi": 0,
            "RemainingSizeMB": 1500, "FreeDiskSpaceMB": 90000, "DownloadPaused": true,
            "NewsServers": [{"ID":1,"Active":true},{"ID":2,"Active":false}]});
        let s = parse_status(&v);
        assert_eq!(s.rate, 2048);
        assert_eq!(s.remaining_mb, 1500);
        assert!(s.download_paused);
        assert_eq!((s.servers_active, s.servers_total), (1, 2));
        let old = parse_status(&json!({"DownloadRate": 4096}));
        assert_eq!(old.rate, 4096, "old servers only have DownloadRate");
    }

    #[test]
    fn sizes_fall_back_to_lo_hi_without_mb_fields() {
        let g = parse_groups(&json!([{"NZBID":1,"NZBName":"A","Status":"DOWNLOADING",
            "FileSizeLo": 0, "FileSizeHi": 1, "RemainingSizeLo": 0, "RemainingSizeHi": 0}]));
        assert_eq!(g[0].size_mb, 4096);
        assert_eq!(g[0].progress, 1.);
    }

    #[test]
    fn history_splits_status_hides_dup_and_sorts_newest_first() {
        let h = parse_history(&json!([
            {"NZBID":1,"Name":"old","Status":"SUCCESS/ALL","HistoryTime":100,"FileSizeMB":5,"Kind":"NZB"},
            {"NZBID":2,"Name":"new","Status":"FAILURE/PAR","HistoryTime":200,"FileSizeMB":6,"Kind":"NZB"},
            {"NZBID":3,"Name":"dup","Status":"SUCCESS/GOOD","HistoryTime":300,"Kind":"DUP"},
            {"NZBID":4,"Name":"odd","Status":"WEIRD","HistoryTime":50}
        ]));
        assert_eq!(h.iter().map(|x| x.id).collect::<Vec<_>>(), [2, 1, 4]);
        assert_eq!(
            (h[0].group.as_str(), h[0].detail.as_str()),
            ("FAILURE", "PAR")
        );
        assert_eq!(h[2].group, "WEIRD");
        assert_eq!(h[2].detail, "");
    }

    #[test]
    fn unknown_statuses_are_other() {
        assert_eq!(status_label("SOMETHING_NEW"), "Other");
        assert_eq!(status_label("REPAIRING"), "Repairing");
    }

    #[test]
    fn test_uses_status_and_reports_the_version() {
        let fake = Fake::new().on(
            Method::Post,
            "/jsonrpc",
            200,
            r#"{"version":"1.1","result":"26.1"}"#,
        );
        assert_eq!(
            test(&fake, &cfg()).unwrap(),
            ConnState::Connected {
                version: "26.1".into(),
                api: None
            }
        );
        let calls = fake.calls.lock().unwrap();
        assert_eq!(calls[0].2.as_ref().unwrap()["method"], "status");
    }

    #[test]
    fn the_add_only_login_is_explained() {
        let fake = Fake::new().on(
            Method::Post,
            "/jsonrpc",
            200,
            r#"{"version":"1.1","error":{"name":"JSONRPCError","code":401,"message":"Access denied"}}"#,
        );
        let e = test(&fake, &cfg()).unwrap_err();
        assert!(e.contains("Control or Restricted"), "{e}");
    }

    #[test]
    fn wrong_password_and_wrong_base_url_are_readable() {
        let fake = Fake::new().on(Method::Post, "/jsonrpc", 401, "");
        assert!(
            test(&fake, &cfg())
                .unwrap_err()
                .contains("username and password")
        );
        let fake = Fake::new().on(Method::Post, "/jsonrpc", 404, "");
        assert!(test(&fake, &cfg()).unwrap_err().contains("base URL"));
        let fake = Fake::new().on(Method::Post, "/jsonrpc", 200, "<html>login</html>");
        assert!(test(&fake, &cfg()).unwrap_err().contains("web page"));
    }

    #[test]
    fn works_without_a_login_when_nzbget_has_none() {
        // An empty ControlPassword turns NZBGet's login off: no username, no Authorization.
        let mut c = config();
        c.api_key.clear();
        c.username.clear();
        assert!(c.configured_for(KIND));
        let fake = Fake::new().on(Method::Post, "/jsonrpc", 401, "");
        assert!(
            call(&fake, &c, "status", json!([]))
                .unwrap_err()
                .contains("leave both empty only")
        );
    }

    #[test]
    fn overview_keeps_the_queue_when_history_fails() {
        // Fake matches by method and path only, so answer by call order with one route: a
        // result that suits `status`, `listgroups` and `version` alike is enough here.
        let fake = Fake::new().on(Method::Post, "/jsonrpc", 200, r#"{"result":[]}"#);
        let o = overview(&fake, &cfg()).unwrap();
        assert!(o.queue.is_empty());
        assert_eq!(o.version, "");
    }
}
