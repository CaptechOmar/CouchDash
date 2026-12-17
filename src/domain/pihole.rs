//! Pi-hole: summary, 24-hour history, top lists and pausing blocking. Speaks the v6 REST API
//! (`/api`, session from the app password) and falls back to v5 (`/admin/api.php`, API token).
use super::api::{ApiResult, b, explain, f, i, list, net, query_escape, s};
use crate::core::{
    config::ServiceConfig,
    http::{KeyAuth, Method, Transport},
};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Mutex};

const NAME: &str = "Pi-hole";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    V6,
    V5,
}

/// v6 sessions per server, reused until Pi-hole rejects them (it allows only a few at once).
static SESSIONS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

fn server_key(c: &ServiceConfig) -> String {
    c.base().unwrap_or_default()
}

fn cached_sid(c: &ServiceConfig) -> Option<String> {
    SESSIONS.lock().ok()?.as_ref()?.get(&server_key(c)).cloned()
}

fn store_sid(c: &ServiceConfig, sid: Option<String>) {
    if let Ok(mut map) = SESSIONS.lock() {
        let map = map.get_or_insert_with(HashMap::new);
        match sid {
            Some(sid) => map.insert(server_key(c), sid),
            None => map.remove(&server_key(c)),
        };
    }
}

fn login(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<String> {
    let body = json!({ "password": c.api_key });
    let r = t
        .send(Method::Post, c, "/api/auth", KeyAuth::None, Some(&body))
        .map_err(net)?;
    let json = r.json().unwrap_or(Value::Null);
    if r.status == 401 || json.pointer("/session/valid") == Some(&Value::Bool(false)) {
        return Err(if c.api_key.is_empty() {
            "Pi-hole has a password: enter its app password from Pi-hole's settings".into()
        } else {
            "Password rejected: use the app password from Pi-hole's settings".into()
        });
    }
    if r.status / 100 != 2 {
        return Err(explain(&r, NAME));
    }
    let sid = json
        .pointer("/session/sid")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    store_sid(c, Some(sid.clone()));
    Ok(sid)
}

/// A v6 call with the session added; logs in again once if the session expired.
fn v6(
    t: &dyn Transport,
    c: &ServiceConfig,
    method: Method,
    path: &str,
    body: Option<&Value>,
) -> ApiResult<Value> {
    for attempt in 0..2 {
        let sid = match cached_sid(c) {
            Some(sid) if attempt == 0 => sid,
            _ => login(t, c)?,
        };
        let sep = if path.contains('?') { '&' } else { '?' };
        let full = if sid.is_empty() {
            path.to_owned()
        } else {
            format!("{path}{sep}sid={}", query_escape(&sid))
        };
        let r = t.send(method, c, &full, KeyAuth::None, body).map_err(net)?;
        if r.status == 401 && attempt == 0 {
            store_sid(c, None);
            continue;
        }
        if r.status / 100 != 2 {
            return Err(explain(&r, NAME));
        }
        return Ok(r.json().unwrap_or(Value::Null));
    }
    Err("Pi-hole keeps rejecting the session".into())
}

fn v5(t: &dyn Transport, c: &ServiceConfig, query: &str) -> ApiResult<Value> {
    let path = format!("/admin/api.php?{query}&auth={}", query_escape(&c.api_key));
    let r = t.get(c, &path, KeyAuth::None).map_err(net)?;
    if r.status / 100 != 2 {
        return Err(explain(&r, NAME));
    }
    match r.json() {
        // v5 answers [] when the token is wrong.
        Some(Value::Array(a)) if a.is_empty() => Err("API token rejected".into()),
        Some(json) => Ok(json),
        None => Err(explain(&r, NAME)),
    }
}

/// Which API the server speaks: v6 answers `/api/auth`, v5 only has `/admin/api.php`.
pub fn version(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<Version> {
    let r = t.get(c, "/api/auth", KeyAuth::None).map_err(net)?;
    if r.json().is_some_and(|j| j.get("session").is_some()) {
        return Ok(Version::V6);
    }
    let r = t
        .get(c, "/admin/api.php?versions", KeyAuth::None)
        .map_err(net)?;
    if r.status == 200 && r.json().is_some() {
        return Ok(Version::V5);
    }
    Err(explain(&r, NAME))
}

/// Connection test: version plus a call that needs the password or token.
pub fn test(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<(Version, String)> {
    let version = version(t, c)?;
    let label = match version {
        Version::V6 => {
            let info = v6(t, c, Method::Get, "/api/info/version", None)?;
            info.pointer("/version/core/local/version")
                .and_then(Value::as_str)
                .unwrap_or("6")
                .trim_start_matches('v')
                .to_owned()
        }
        Version::V5 => {
            v5(t, c, "summaryRaw")?;
            "5".into()
        }
    };
    Ok((version, label))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub queries: i64,
    pub blocked: i64,
    pub percent: f64,
    pub blocklist: i64,
    pub clients: i64,
    pub enabled: bool,
    /// Seconds until blocking turns back on, when paused with a timer.
    pub timer: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    pub summary: Summary,
    /// (unix time, total, blocked), oldest first, 10-minute buckets.
    pub history: Vec<(i64, i64, i64)>,
    pub top_blocked: Vec<(String, i64)>,
    pub top_clients: Vec<(String, i64)>,
}

fn pairs(v: Option<&Value>) -> Vec<(String, i64)> {
    let mut out: Vec<(String, i64)> = v
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .map(|(k, v)| (k.clone(), v.as_i64().unwrap_or(0)))
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out
}

pub fn overview(t: &dyn Transport, c: &ServiceConfig, version: Version) -> ApiResult<Overview> {
    match version {
        Version::V6 => {
            let sum = v6(t, c, Method::Get, "/api/stats/summary", None)?;
            let blocking = v6(t, c, Method::Get, "/api/dns/blocking", None)?;
            let history = v6(t, c, Method::Get, "/api/history", None)?;
            let blocked = v6(
                t,
                c,
                Method::Get,
                "/api/stats/top_domains?blocked=true&count=10",
                None,
            )?;
            let clients = v6(t, c, Method::Get, "/api/stats/top_clients?count=10", None)?;
            let q = sum.get("queries").unwrap_or(&Value::Null);
            Ok(Overview {
                summary: Summary {
                    queries: i(q, "total"),
                    blocked: i(q, "blocked"),
                    percent: f(q, "percent_blocked"),
                    blocklist: sum
                        .pointer("/gravity/domains_being_blocked")
                        .and_then(Value::as_i64)
                        .unwrap_or(0),
                    clients: sum
                        .pointer("/clients/active")
                        .and_then(Value::as_i64)
                        .unwrap_or(0),
                    enabled: s(&blocking, "blocking") != "disabled",
                    timer: blocking.get("timer").and_then(Value::as_f64),
                },
                history: list(history.get("history").unwrap_or(&Value::Null))
                    .iter()
                    .map(|h| (i(h, "timestamp"), i(h, "total"), i(h, "blocked")))
                    .collect(),
                top_blocked: list(blocked.get("domains").unwrap_or(&Value::Null))
                    .iter()
                    .map(|d| (s(d, "domain"), i(d, "count")))
                    .collect(),
                top_clients: list(clients.get("clients").unwrap_or(&Value::Null))
                    .iter()
                    .map(|d| {
                        let name = s(d, "name");
                        (
                            if name.is_empty() { s(d, "ip") } else { name },
                            i(d, "count"),
                        )
                    })
                    .collect(),
            })
        }
        Version::V5 => {
            let sum = v5(t, c, "summaryRaw")?;
            let over = v5(t, c, "overTimeData10mins")?;
            let top = v5(t, c, "topItems=10")?;
            let clients = v5(t, c, "topClients=10")?;
            let totals = pairs(over.get("domains_over_time"));
            let ads: HashMap<String, i64> = pairs(over.get("ads_over_time")).into_iter().collect();
            let mut history: Vec<(i64, i64, i64)> = totals
                .iter()
                .map(|(ts, n)| {
                    (
                        ts.parse().unwrap_or(0),
                        *n,
                        ads.get(ts).copied().unwrap_or(0),
                    )
                })
                .collect();
            history.sort_by_key(|h| h.0);
            Ok(Overview {
                summary: Summary {
                    queries: i(&sum, "dns_queries_today"),
                    blocked: i(&sum, "ads_blocked_today"),
                    percent: f(&sum, "ads_percentage_today"),
                    blocklist: i(&sum, "domains_being_blocked"),
                    clients: i(&sum, "unique_clients"),
                    enabled: s(&sum, "status") != "disabled",
                    timer: None,
                },
                history,
                top_blocked: pairs(top.get("top_ads")),
                top_clients: pairs(clients.get("top_sources"))
                    .into_iter()
                    .map(|(k, n)| (k.split('|').next().unwrap_or_default().to_owned(), n))
                    .collect(),
            })
        }
    }
}

/// Turns blocking on, or off for `seconds` (None: until turned back on).
pub fn set_blocking(
    t: &dyn Transport,
    c: &ServiceConfig,
    version: Version,
    enabled: bool,
    seconds: Option<u32>,
) -> ApiResult<()> {
    match version {
        Version::V6 => {
            let body =
                json!({ "blocking": enabled, "timer": if enabled { None } else { seconds } });
            let r = v6(t, c, Method::Post, "/api/dns/blocking", Some(&body))?;
            if r.get("blocking").is_some() || r.is_null() || b(&r, "success") || r.is_object() {
                Ok(())
            } else {
                Err("Pi-hole did not confirm the change".into())
            }
        }
        Version::V5 => {
            let query = if enabled {
                "enable".to_owned()
            } else {
                format!("disable={}", seconds.unwrap_or(0))
            };
            v5(t, c, &query).map(|_| ())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::fake::{Fake, config};

    #[test]
    fn v6_without_a_password_needs_no_session() {
        // A Pi-hole with no password set: sign-in succeeds without a session ID, and calls go
        // out without `sid`.
        let mut c = config();
        c.api_key.clear();
        c.port = Some(8081);
        assert!(c.configured_for(crate::core::config::ServiceKind::Pihole));
        store_sid(&c, None);
        let fake = Fake::new()
            .on(
                Method::Post,
                "/api/auth",
                200,
                r#"{"session":{"valid":true,"sid":null}}"#,
            )
            .on(
                Method::Get,
                "/api/info/version",
                200,
                r#"{"version":{"core":{"local":{"version":"v6.1"}}}}"#,
            );
        let info = v6(&fake, &c, Method::Get, "/api/info/version", None).unwrap();
        assert!(info.pointer("/version/core/local/version").is_some());
        assert!(
            !fake
                .calls
                .lock()
                .unwrap()
                .iter()
                .any(|call| call.1.contains("sid="))
        );
    }

    #[test]
    fn v6_logs_in_once_and_reads_the_overview() {
        store_sid(&config(), None);
        let fake = Fake::new()
            .on(Method::Get, "/api/auth", 401, r#"{"session":{"valid":false}}"#)
            .on(Method::Post, "/api/auth", 200, r#"{"session":{"valid":true,"sid":"abc"}}"#)
            .on(
                Method::Get,
                "/api/stats/summary",
                200,
                r#"{"queries":{"total":1000,"blocked":120,"percent_blocked":12.0},"clients":{"active":7},"gravity":{"domains_being_blocked":90000}}"#,
            )
            .on(Method::Get, "/api/dns/blocking", 200, r#"{"blocking":"disabled","timer":250}"#)
            .on(Method::Get, "/api/history", 200, r#"{"history":[{"timestamp":1,"total":10,"blocked":2}]}"#)
            .on(Method::Get, "/api/stats/top_domains", 200, r#"{"domains":[{"domain":"ads.example","count":40}]}"#)
            .on(Method::Get, "/api/stats/top_clients", 200, r#"{"clients":[{"name":"","ip":"192.168.1.40","count":500}]}"#);
        assert_eq!(version(&fake, &config()).unwrap(), Version::V6);
        let o = overview(&fake, &config(), Version::V6).unwrap();
        assert_eq!(o.summary.queries, 1000);
        assert!(!o.summary.enabled);
        assert_eq!(o.summary.timer, Some(250.));
        assert_eq!(o.top_clients[0].0, "192.168.1.40");
        let logins = fake
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.0 == Method::Post)
            .count();
        assert_eq!(logins, 1, "the session is reused");
        assert!(
            fake.calls
                .lock()
                .unwrap()
                .iter()
                .any(|c| c.1.contains("sid=abc"))
        );
    }

    #[test]
    fn v5_reads_raw_summary_and_reports_bad_tokens() {
        let fake = Fake::new()
            .on(Method::Get, "/api/auth", 404, "")
            .on(
                Method::Get,
                "/admin/api.php?versions",
                200,
                r#"{"core_current":"v5.18"}"#,
            )
            .on(Method::Get, "/admin/api.php?summaryRaw", 200, "[]");
        assert_eq!(version(&fake, &config()).unwrap(), Version::V5);
        assert_eq!(test(&fake, &config()), Err("API token rejected".into()));
    }
}
