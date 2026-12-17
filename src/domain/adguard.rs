//! AdGuard Home: today's numbers, the query history, top lists and pausing protection. The
//! control API uses the account's username and password as HTTP basic auth, which the HTTP
//! client adds from the service settings.
use super::api::{ApiResult, f, i, list, net, s};
use crate::core::{
    config::ServiceConfig,
    http::{KeyAuth, Method, Response, Transport},
};
use serde_json::{Value, json};

const NAME: &str = "AdGuard Home";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub queries: i64,
    pub blocked: i64,
    pub percent: f64,
    /// Average time to answer a query, in milliseconds.
    pub avg_ms: f64,
    pub enabled: bool,
    /// Milliseconds until protection turns back on, when paused with a timer.
    pub resume_in: Option<i64>,
    pub version: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    pub summary: Summary,
    /// True when each history bucket is an hour, false when it is a day.
    pub hourly: bool,
    /// (all queries, blocked) per bucket, oldest first.
    pub history: Vec<(i64, i64)>,
    pub top_queried: Vec<(String, i64)>,
    pub top_blocked: Vec<(String, i64)>,
    pub top_clients: Vec<(String, i64)>,
}

fn explain(response: &Response) -> String {
    match response.status {
        401 | 403 => {
            "Username or password rejected (leave them empty only when AdGuard Home has no users)"
                .into()
        }
        _ => super::api::explain(response, NAME),
    }
}

fn call(
    t: &dyn Transport,
    c: &ServiceConfig,
    method: Method,
    path: &str,
    body: Option<&Value>,
) -> ApiResult<Value> {
    let r = t.send(method, c, path, KeyAuth::None, body).map_err(net)?;
    if r.status / 100 != 2 || r.looks_like_html() {
        return Err(explain(&r));
    }
    if r.body.iter().all(u8::is_ascii_whitespace) {
        return Ok(Value::Null);
    }
    r.json()
        .ok_or_else(|| format!("{NAME} sent something that is not JSON"))
}

/// Connection test: the server version, from a call that needs the login.
pub fn test(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<String> {
    let status = call(t, c, Method::Get, "/control/status", None)?;
    if status.get("protection_enabled").is_none() && status.get("version").is_none() {
        return Err("This address does not look like AdGuard Home".into());
    }
    Ok(s(&status, "version").trim_start_matches('v').to_owned())
}

/// AdGuard answers top lists as `[{"name": count}, ...]`.
fn pairs(v: Option<&Value>) -> Vec<(String, i64)> {
    list(v.unwrap_or(&Value::Null))
        .iter()
        .filter_map(Value::as_object)
        .filter_map(|o| o.iter().next())
        .map(|(k, v)| (k.clone(), v.as_i64().unwrap_or(0)))
        .collect()
}

fn numbers(v: Option<&Value>) -> Vec<i64> {
    list(v.unwrap_or(&Value::Null))
        .iter()
        .map(|n| n.as_i64().unwrap_or(0))
        .collect()
}

pub fn overview(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<Overview> {
    let status = call(t, c, Method::Get, "/control/status", None)?;
    let stats = call(t, c, Method::Get, "/control/stats", None)?;
    let queries = i(&stats, "num_dns_queries");
    let blocked = i(&stats, "num_blocked_filtering");
    let total = numbers(stats.get("dns_queries"));
    let blocks = numbers(stats.get("blocked_filtering"));
    let history = total
        .iter()
        .enumerate()
        .map(|(n, q)| (*q, blocks.get(n).copied().unwrap_or(0)))
        .collect();
    let paused_for = i(&status, "protection_disabled_duration");
    let enabled = status
        .get("protection_enabled")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    Ok(Overview {
        summary: Summary {
            queries,
            blocked,
            percent: if queries > 0 {
                blocked as f64 * 100. / queries as f64
            } else {
                0.
            },
            avg_ms: f(&stats, "avg_processing_time") * 1000.,
            enabled,
            resume_in: (!enabled && paused_for > 0).then_some(paused_for),
            version: s(&status, "version").trim_start_matches('v').to_owned(),
        },
        hourly: s(&stats, "time_units") != "days",
        history,
        top_queried: pairs(stats.get("top_queried_domains")),
        top_blocked: pairs(stats.get("top_blocked_domains")),
        top_clients: pairs(stats.get("top_clients")),
    })
}

/// Turns protection on, or off for `seconds` (None: until turned back on).
pub fn set_protection(
    t: &dyn Transport,
    c: &ServiceConfig,
    enabled: bool,
    seconds: Option<u32>,
) -> ApiResult<()> {
    let body = match (enabled, seconds) {
        (false, Some(s)) => json!({ "enabled": false, "duration": u64::from(s) * 1000 }),
        _ => json!({ "enabled": enabled }),
    };
    call(t, c, Method::Post, "/control/protection", Some(&body)).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::fake::{Fake, config};

    #[test]
    fn reads_status_and_statistics() {
        let fake = Fake::new()
            .on(
                Method::Get,
                "/control/status",
                200,
                r#"{"protection_enabled":false,"protection_disabled_duration":90000,"version":"v0.107.52","running":true}"#,
            )
            .on(
                Method::Get,
                "/control/stats",
                200,
                r#"{"time_units":"hours","num_dns_queries":2000,"num_blocked_filtering":500,"avg_processing_time":0.0125,
                    "dns_queries":[10,20,30],"blocked_filtering":[1,2],
                    "top_queried_domains":[{"a.example":40},{"b.example":10}],
                    "top_blocked_domains":[{"ads.example":25}],
                    "top_clients":[{"192.168.1.40":900}]}"#,
            );
        let o = overview(&fake, &config()).unwrap();
        assert_eq!(o.summary.queries, 2000);
        assert_eq!(o.summary.percent, 25.);
        assert!((o.summary.avg_ms - 12.5).abs() < 1e-9);
        assert!(!o.summary.enabled);
        assert_eq!(o.summary.resume_in, Some(90_000));
        assert_eq!(o.summary.version, "0.107.52");
        assert!(o.hourly);
        assert_eq!(o.history, vec![(10, 1), (20, 2), (30, 0)]);
        assert_eq!(o.top_queried[0], ("a.example".into(), 40));
        assert_eq!(o.top_clients, vec![("192.168.1.40".into(), 900)]);
    }

    #[test]
    fn pausing_sends_the_duration_in_milliseconds() {
        let fake = Fake::new().on(Method::Post, "/control/protection", 200, "");
        set_protection(&fake, &config(), false, Some(300)).unwrap();
        assert_eq!(
            fake.called(Method::Post, "/control/protection"),
            Some(Some(json!({"enabled": false, "duration": 300000})))
        );
        set_protection(&fake, &config(), true, None).unwrap();
        let calls = fake.calls.lock().unwrap();
        assert_eq!(calls[1].2, Some(json!({"enabled": true})));
    }

    #[test]
    fn a_wrong_login_is_explained() {
        let fake = Fake::new().on(Method::Get, "/control/status", 401, "");
        assert!(
            test(&fake, &config())
                .unwrap_err()
                .starts_with("Username or password rejected")
        );
        let other = Fake::new().on(Method::Get, "/control/status", 200, r#"{"foo":1}"#);
        assert!(test(&other, &config()).unwrap_err().contains("AdGuard"));
    }
}
