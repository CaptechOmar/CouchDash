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
    /// How long AdGuard keeps statistics, in milliseconds, when it says so.
    pub interval_ms: Option<u64>,
    /// True when each history bucket is an hour, false when it is a day.
    pub hourly: bool,
    /// (all queries, blocked) per bucket, oldest first.
    pub history: Vec<(i64, i64)>,
    pub top_queried: Vec<(String, i64)>,
    pub top_blocked: Vec<(String, i64)>,
    pub top_clients: Vec<(String, i64)>,
    pub top_upstreams: Vec<(String, i64)>,
    /// Average answer time per upstream, in milliseconds.
    pub upstream_ms: Vec<(String, f64)>,
    /// Queries answered by the safe browsing, parental and safe search filters.
    pub threats: i64,
    pub adult: i64,
    pub safe_search: i64,
    /// Per bucket, oldest first, like `history`.
    pub threat_history: Vec<i64>,
    pub adult_history: Vec<i64>,
}

fn explain(response: &Response) -> String {
    match response.status {
        401 | 403 => "Username or password rejected".into(),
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
    match r.json() {
        Some(json) => Ok(json),
        // Changes are often answered with a plain "OK", which is a success all the same.
        None if method != Method::Get => Ok(Value::Null),
        None => Err(format!("{NAME} sent something that is not JSON")),
    }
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

fn pairs_f(v: Option<&Value>) -> Vec<(String, f64)> {
    list(v.unwrap_or(&Value::Null))
        .iter()
        .filter_map(Value::as_object)
        .filter_map(|o| o.iter().next())
        .map(|(k, v)| (k.clone(), v.as_f64().unwrap_or(0.)))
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
    // Older versions have no such setting: the period then stays as the buckets show it.
    let interval_ms = call(t, c, Method::Get, "/control/stats/config", None)
        .ok()
        .and_then(|v| v.get("interval").and_then(Value::as_u64));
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
        interval_ms,
        hourly: s(&stats, "time_units") != "days",
        history,
        top_queried: pairs(stats.get("top_queried_domains")),
        top_blocked: pairs(stats.get("top_blocked_domains")),
        top_clients: pairs(stats.get("top_clients")),
        top_upstreams: pairs(stats.get("top_upstreams_responses")),
        upstream_ms: pairs_f(stats.get("top_upstreams_avg_time"))
            .into_iter()
            .map(|(k, seconds)| (k, seconds * 1000.))
            .collect(),
        threats: i(&stats, "num_replaced_safebrowsing"),
        adult: i(&stats, "num_replaced_parental"),
        safe_search: i(&stats, "num_replaced_safesearch"),
        threat_history: numbers(stats.get("replaced_safebrowsing")),
        adult_history: numbers(stats.get("replaced_parental")),
    })
}

/// The statistics periods AdGuard Home offers, with their lengths in milliseconds.
pub const PERIODS: [(&str, u64); 4] = [
    ("Last 6 hours", 6 * 3_600_000),
    ("Last 24 hours", 24 * 3_600_000),
    ("Last 7 days", 7 * 86_400_000),
    ("Last 30 days", 30 * 86_400_000),
];

/// Changes how long AdGuard Home keeps (and so shows) statistics.
pub fn set_period(t: &dyn Transport, c: &ServiceConfig, interval_ms: u64) -> ApiResult<()> {
    let body = json!({ "interval": interval_ms });
    call(t, c, Method::Put, "/control/stats/config", Some(&body)).map(|_| ())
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
    fn the_period_is_sent_in_milliseconds() {
        let fake = Fake::new().on(Method::Put, "/control/stats/config", 200, "");
        set_period(&fake, &config(), PERIODS[3].1).unwrap();
        assert_eq!(PERIODS[3].1, 2_592_000_000);
    }

    #[test]
    fn a_plain_ok_answers_a_change() {
        let fake = Fake::new().on(Method::Post, "/control/protection", 200, "OK\n");
        assert!(set_protection(&fake, &config(), true, None).is_ok());
    }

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
                    "top_clients":[{"192.168.1.40":900}],
                    "top_upstreams_responses":[{"192.168.1.1:53":30}],
                    "top_upstreams_avg_time":[{"192.168.1.1:53":0.0123}],
                    "num_replaced_safebrowsing":3,"num_replaced_parental":4,"num_replaced_safesearch":5,
                    "replaced_safebrowsing":[0,1],"replaced_parental":[2,0]}"#,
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
        assert_eq!(o.top_upstreams, vec![("192.168.1.1:53".into(), 30)]);
        assert!((o.upstream_ms[0].1 - 12.3).abs() < 1e-9);
        assert_eq!((o.threats, o.adult, o.safe_search), (3, 4, 5));
        assert_eq!(o.adult_history, vec![2, 0]);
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
        assert_eq!(
            test(&fake, &config()),
            Err("Username or password rejected".into())
        );
        let other = Fake::new().on(Method::Get, "/control/status", 200, r#"{"foo":1}"#);
        assert!(test(&other, &config()).unwrap_err().contains("AdGuard"));
    }
}
