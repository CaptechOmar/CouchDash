//! Prowlarr over its v1 API (`/api/v1`, key in `X-Api-Key`): indexers with their state and
//! usage, plus the app's health warnings.
//!
//! Read-only. Every field is optional on read; only the indexer list is required, the status,
//! statistics and health calls fail softly (the screen says what is missing).
use super::api::{ApiResult, arr, b, get_json, i, list, net, s};
use super::connection::ConnState;
use crate::core::{
    config::ServiceConfig,
    http::{KeyAuth, Transport},
};
use serde_json::Value;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

const NAME: &str = "Prowlarr";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Protocol {
    Usenet,
    Torrent,
    #[default]
    Unknown,
}

impl Protocol {
    pub fn label(self) -> &'static str {
        match self {
            Self::Usenet => "Usenet",
            Self::Torrent => "Torrent",
            Self::Unknown => "Other",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum IndexerState {
    /// Temporarily blocked by Prowlarr after failures.
    Blocked,
    /// Switched off by the user.
    Disabled,
    #[default]
    Ok,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Usage {
    pub queries: i64,
    pub grabs: i64,
    pub failed_queries: i64,
    pub failed_grabs: i64,
    /// Milliseconds, 0 when unknown.
    pub average_ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Indexer {
    pub id: i64,
    pub name: String,
    pub state: IndexerState,
    pub protocol: Protocol,
    /// "Public", "Semi-private", "Private" or empty.
    pub privacy: String,
    pub priority: i64,
    /// RFC 3339, only while the indexer is blocked.
    pub blocked_until: String,
    pub usage: Option<Usage>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Health {
    /// `ok`, `notice`, `warning` or `error`.
    pub level: String,
    pub source: String,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    pub version: String,
    /// Blocked indexers first, then disabled, then by name.
    pub indexers: Vec<Indexer>,
    /// Warnings and errors only, errors first.
    pub health: Vec<Health>,
    /// What could not be read besides the indexer list.
    pub note: Option<String>,
}

impl Overview {
    pub fn count(&self, state: IndexerState) -> usize {
        self.indexers.iter().filter(|x| x.state == state).count()
    }

    pub fn totals(&self) -> Usage {
        self.indexers.iter().filter_map(|x| x.usage.as_ref()).fold(
            Usage::default(),
            |mut total, u| {
                total.queries += u.queries;
                total.grabs += u.grabs;
                total.failed_queries += u.failed_queries;
                total.failed_grabs += u.failed_grabs;
                total
            },
        )
    }

    /// Mean of the indexers' average response times, ignoring those with none.
    pub fn average_ms(&self) -> i64 {
        let times: Vec<i64> = self
            .indexers
            .iter()
            .filter_map(|x| x.usage.as_ref())
            .map(|u| u.average_ms)
            .filter(|ms| *ms > 0)
            .collect();
        if times.is_empty() {
            0
        } else {
            times.iter().sum::<i64>() / times.len() as i64
        }
    }
}

fn protocol(v: &Value) -> Protocol {
    // A name in current versions, a number in older ones.
    match s(v, "protocol").to_ascii_lowercase().as_str() {
        "usenet" | "1" => Protocol::Usenet,
        "torrent" | "2" => Protocol::Torrent,
        _ => Protocol::Unknown,
    }
}

fn privacy(v: &Value) -> String {
    match s(v, "privacy").to_ascii_lowercase().as_str() {
        "public" | "0" => "Public",
        "semiprivate" | "1" => "Semi-private",
        "private" | "2" => "Private",
        _ => "",
    }
    .into()
}

fn parse_time(value: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(value, &Rfc3339).ok()
}

/// The blocked-until time of an indexer's status, if it lies in the future.
fn blocked_until(status: &Value, now: OffsetDateTime) -> Option<String> {
    let till = s(status, "disabledTill");
    parse_time(&till).filter(|at| *at > now).map(|_| till)
}

fn usage(v: &Value) -> Usage {
    Usage {
        queries: i(v, "numberOfQueries") + i(v, "numberOfRssQueries"),
        grabs: i(v, "numberOfGrabs"),
        failed_queries: i(v, "numberOfFailedQueries") + i(v, "numberOfFailedRssQueries"),
        failed_grabs: i(v, "numberOfFailedGrabs"),
        average_ms: i(v, "averageResponseTime"),
    }
}

/// Merges the indexer list with the status and statistics answers (both may be empty).
pub fn parse_indexers(
    indexers: &Value,
    statuses: &Value,
    stats: &Value,
    now: OffsetDateTime,
) -> Vec<Indexer> {
    let mut out: Vec<Indexer> = list(indexers)
        .iter()
        .map(|x| {
            let id = i(x, "id");
            // The list carries the status of each indexer itself; the separate list is used
            // when that is missing.
            let status = x
                .get("status")
                .filter(|v| v.is_object())
                .or_else(|| list(statuses).iter().find(|st| i(st, "indexerId") == id));
            let blocked = status.and_then(|st| blocked_until(st, now));
            let enabled = x.get("enable").is_none() || b(x, "enable");
            Indexer {
                id,
                name: s(x, "name"),
                state: match (enabled, blocked.is_some()) {
                    (false, _) => IndexerState::Disabled,
                    (true, true) => IndexerState::Blocked,
                    (true, false) => IndexerState::Ok,
                },
                protocol: protocol(x),
                privacy: privacy(x),
                priority: i(x, "priority"),
                blocked_until: blocked.unwrap_or_default(),
                usage: arr(stats, "indexers")
                    .iter()
                    .find(|st| i(st, "indexerId") == id)
                    .map(usage),
            }
        })
        .collect();
    out.sort_by_key(|x| (x.state, x.name.to_lowercase()));
    out
}

/// Warnings and errors, errors first. Unknown levels count as warnings.
pub fn parse_health(v: &Value) -> Vec<Health> {
    let level = |h: &Value| match s(h, "type").to_ascii_lowercase().as_str() {
        "ok" | "0" => "ok",
        "notice" | "1" => "notice",
        "error" | "3" => "error",
        _ => "warning",
    };
    let mut out: Vec<Health> = list(v)
        .iter()
        .map(|h| Health {
            level: level(h).into(),
            source: s(h, "source"),
            message: s(h, "message"),
        })
        .filter(|h| h.level != "ok" && h.level != "notice")
        .collect();
    out.sort_by_key(|h| h.level != "error");
    out
}

pub fn overview(
    t: &dyn Transport,
    config: &ServiceConfig,
    now: OffsetDateTime,
) -> ApiResult<Overview> {
    let get = |path: &str| get_json(t, config, path, KeyAuth::Header, NAME);
    let indexers = get("/api/v1/indexer")?;
    let mut note: Option<String> = None;
    let mut soft = |what: &str, result: ApiResult<Value>| match result {
        Ok(v) => v,
        Err(e) => {
            note.get_or_insert(format!("{what}: {e}"));
            Value::Null
        }
    };
    let statuses = soft("Indexer status", get("/api/v1/indexerstatus"));
    let stats = soft("Statistics", get("/api/v1/indexerstats"));
    let health = soft("Health", get("/api/v1/health"));
    let version = get("/api/v1/system/status")
        .map(|v| s(&v, "version"))
        .unwrap_or_default();
    Ok(Overview {
        version,
        indexers: parse_indexers(&indexers, &statuses, &stats, now),
        health: parse_health(&health),
        note,
    })
}

pub fn test(t: &dyn Transport, config: &ServiceConfig) -> ApiResult<ConnState> {
    let response = t
        .get(config, "/api/v1/system/status", KeyAuth::Header)
        .map_err(net)?;
    let json = match (response.status, response.json()) {
        (200, Some(json)) => json,
        _ => return Err(super::api::explain(&response, NAME)),
    };
    let app = json.get("appName").and_then(Value::as_str).unwrap_or(NAME);
    if !app.eq_ignore_ascii_case(NAME) {
        return Err(format!("This address is {app}, not {NAME}"));
    }
    Ok(ConnState::Connected {
        version: s(&json, "version"),
        api: Some("v1".into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::http::Method;
    use crate::domain::api::fake::Fake;
    use serde_json::json;

    fn cfg() -> ServiceConfig {
        ServiceConfig {
            enabled: true,
            host: "nas.local".into(),
            api_key: "k".into(),
            ..Default::default()
        }
    }

    fn now() -> OffsetDateTime {
        parse_time("2026-12-16T12:00:00Z").unwrap()
    }

    #[test]
    fn indexers_merge_status_and_usage_and_sort_problems_first() {
        let indexers = json!([
            {"id":1,"name":"zeta","enable":true,"protocol":"torrent","privacy":"private","priority":25},
            {"id":2,"name":"Alpha","enable":true,"protocol":"usenet","privacy":"semiPrivate"},
            {"id":3,"name":"beta","enable":false,"protocol":"torrent","privacy":"public"},
            {"id":4,"name":"gamma","enable":true,"protocol":"usenet"}
        ]);
        let statuses = json!([
            {"indexerId":1,"disabledTill":"2026-12-16T13:00:00Z"},
            {"indexerId":4,"disabledTill":"2026-12-16T11:00:00Z"}
        ]);
        let stats = json!({"indexers":[
            {"indexerId":2,"numberOfQueries":10,"numberOfRssQueries":5,"numberOfGrabs":3,"numberOfFailedQueries":1,"averageResponseTime":420}
        ]});
        let v = parse_indexers(&indexers, &statuses, &stats, now());
        let names: Vec<_> = v.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["zeta", "beta", "Alpha", "gamma"]);
        assert_eq!(v[0].state, IndexerState::Blocked);
        assert_eq!(v[0].blocked_until, "2026-12-16T13:00:00Z");
        assert_eq!(v[1].state, IndexerState::Disabled);
        // A block that already ended no longer counts.
        assert_eq!(v[3].state, IndexerState::Ok);
        assert_eq!(v[2].protocol, Protocol::Usenet);
        assert_eq!(v[2].privacy, "Semi-private");
        let u = v[2].usage.clone().unwrap();
        assert_eq!((u.queries, u.grabs, u.failed_queries), (15, 3, 1));
        assert!(v[3].usage.is_none());
    }

    #[test]
    fn the_status_inside_an_indexer_is_used_and_numbers_are_understood() {
        let indexers = json!([
            {"id":1,"name":"a","protocol":2,"privacy":0,
             "status":{"indexerId":1,"disabledTill":"2026-12-17T00:00:00Z"}}
        ]);
        let v = parse_indexers(&indexers, &Value::Null, &Value::Null, now());
        assert_eq!(v[0].state, IndexerState::Blocked);
        assert_eq!(v[0].protocol, Protocol::Torrent);
        assert_eq!(v[0].privacy, "Public");
    }

    #[test]
    fn missing_fields_do_not_break_parsing() {
        let v = parse_indexers(&json!([{}]), &json!("x"), &json!(null), now());
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].state, IndexerState::Ok);
        assert_eq!(v[0].protocol, Protocol::Unknown);
        assert!(parse_indexers(&json!({"a":1}), &json!(1), &json!(1), now()).is_empty());
    }

    #[test]
    fn health_keeps_warnings_and_errors_with_errors_first() {
        let h = parse_health(&json!([
            {"source":"A","type":"ok","message":"fine"},
            {"source":"B","type":"warning","message":"w"},
            {"source":"C","type":"error","message":"e"},
            {"source":"D","type":"notice","message":"n"},
            {"source":"E","type":"somethingnew","message":"?"}
        ]));
        let got: Vec<_> = h
            .iter()
            .map(|x| (x.source.as_str(), x.level.as_str()))
            .collect();
        assert_eq!(got, [("C", "error"), ("B", "warning"), ("E", "warning")]);
    }

    #[test]
    fn totals_and_average_ignore_missing_data() {
        let o = Overview {
            indexers: vec![
                Indexer {
                    usage: Some(Usage {
                        queries: 4,
                        grabs: 1,
                        average_ms: 200,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                Indexer {
                    usage: Some(Usage {
                        queries: 6,
                        grabs: 2,
                        average_ms: 0,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                Indexer::default(),
            ],
            ..Default::default()
        };
        let t = o.totals();
        assert_eq!((t.queries, t.grabs), (10, 3));
        assert_eq!(o.average_ms(), 200);
        assert_eq!(Overview::default().average_ms(), 0);
    }

    fn routes() -> Fake {
        Fake::new()
            .on(
                Method::Get,
                "/api/v1/system/status",
                200,
                r#"{"appName":"Prowlarr","version":"3.2.0"}"#,
            )
            .on(
                Method::Get,
                "/api/v1/indexer",
                200,
                r#"[{"id":1,"name":"a"}]"#,
            )
            .on(Method::Get, "/api/v1/indexerstatus", 200, "[]")
            .on(
                Method::Get,
                "/api/v1/indexerstats",
                200,
                r#"{"indexers":[]}"#,
            )
            .on(Method::Get, "/api/v1/health", 200, "[]")
    }

    #[test]
    fn overview_reads_every_endpoint() {
        let o = overview(&routes(), &cfg(), now()).unwrap();
        assert_eq!(o.version, "3.2.0");
        assert_eq!(o.indexers.len(), 1);
        assert!(o.note.is_none());
    }

    #[test]
    fn overview_survives_a_failing_side_call_and_says_so() {
        let fake = Fake::new()
            .on(Method::Get, "/api/v1/indexer", 200, "[]")
            .on(Method::Get, "/api/v1/health", 500, "")
            .on(Method::Get, "/api/v1/indexerstatus", 200, "[]")
            .on(Method::Get, "/api/v1/indexerstats", 200, "{}");
        let o = overview(&fake, &cfg(), now()).unwrap();
        let note = o.note.unwrap();
        assert!(note.starts_with("Health"), "{note}");
        assert_eq!(o.version, "");
    }

    #[test]
    fn overview_needs_the_indexer_list() {
        let fake = Fake::new().on(Method::Get, "/api/v1/indexer", 401, "");
        assert_eq!(
            overview(&fake, &cfg(), now()).unwrap_err(),
            "API key rejected"
        );
    }

    #[test]
    fn test_reports_the_version_and_checks_the_app_name() {
        assert_eq!(
            test(&routes(), &cfg()).unwrap(),
            ConnState::Connected {
                version: "3.2.0".into(),
                api: Some("v1".into())
            }
        );
        let fake = Fake::new().on(
            Method::Get,
            "/api/v1/system/status",
            200,
            r#"{"appName":"Radarr","version":"6"}"#,
        );
        assert_eq!(
            test(&fake, &cfg()).unwrap_err(),
            "This address is Radarr, not Prowlarr"
        );
    }

    #[test]
    fn test_explains_common_mistakes() {
        let fake = Fake::new().on(Method::Get, "/api/v1/system/status", 401, "");
        assert_eq!(test(&fake, &cfg()).unwrap_err(), "API key rejected");
        let fake = Fake::new().on(Method::Get, "/api/v1/system/status", 404, "");
        assert!(test(&fake, &cfg()).unwrap_err().contains("base URL"));
        let fake = Fake::new().on(Method::Get, "/api/v1/system/status", 200, "<html></html>");
        assert!(test(&fake, &cfg()).unwrap_err().contains("web page"));
    }
}
