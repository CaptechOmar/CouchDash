//! MySpeed: the speed test history, running a test now and pausing the schedule. MySpeed has no
//! API key; an optional password goes in the `password` headers (see `KeyAuth::Password`).
use super::api::{ApiResult, f, i, list, net, s};
use crate::core::{
    config::ServiceConfig,
    http::{KeyAuth, Method, Response, Transport},
};
use serde_json::{Value, json};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

const NAME: &str = "MySpeed";
/// Most results to read (newest first). MySpeed answers only the last 24 hours unless asked for
/// more with `hours`.
const HISTORY: usize = 5000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Test {
    pub id: i64,
    /// Milliseconds.
    pub ping: f64,
    pub jitter: f64,
    /// Megabits per second.
    pub download: f64,
    pub upload: f64,
    /// "auto" or "custom" (started by hand).
    pub kind: String,
    /// Seconds the test took.
    pub duration: f64,
    /// Unix time the test finished.
    pub at: i64,
    /// Set when the test failed.
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    /// Newest first.
    pub tests: Vec<Test>,
    pub paused: bool,
    pub running: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Averages {
    pub download: f64,
    pub upload: f64,
    pub ping: f64,
    pub best_download: f64,
    pub best_upload: f64,
    pub count: usize,
}

/// Lowest, highest and mean of a series.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Range {
    pub min: f64,
    pub max: f64,
    pub avg: f64,
}

impl Range {
    fn of(values: impl Iterator<Item = f64>) -> Self {
        let v: Vec<f64> = values.collect();
        if v.is_empty() {
            return Self::default();
        }
        Self {
            min: v.iter().copied().fold(f64::MAX, f64::min),
            max: v.iter().copied().fold(0., f64::max),
            avg: v.iter().sum::<f64>() / v.len() as f64,
        }
    }
}

/// The tests since some moment, counted the way the MySpeed overview does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Summary {
    pub total: usize,
    pub failed: usize,
    /// Tests started by hand.
    pub manual: usize,
    /// Mean seconds a finished test took.
    pub duration: f64,
    pub download: Range,
    pub upload: Range,
    pub ping: Range,
}

impl Overview {
    /// Counts and ranges of the tests that finished at or after unix time `since`.
    pub fn summary(&self, since: i64) -> Summary {
        let all: Vec<&Test> = self.tests.iter().filter(|t| t.at >= since).collect();
        let ok = || all.iter().filter(|t| t.error.is_empty());
        let finished = ok().count();
        Summary {
            total: all.len(),
            failed: all.len() - finished,
            manual: all.iter().filter(|t| t.kind == "custom").count(),
            duration: if finished == 0 {
                0.
            } else {
                ok().map(|t| t.duration).sum::<f64>() / finished as f64
            },
            download: Range::of(ok().map(|t| t.download)),
            upload: Range::of(ok().map(|t| t.upload)),
            ping: Range::of(ok().map(|t| t.ping)),
        }
    }

    /// The newest test that finished without an error.
    pub fn latest(&self) -> Option<&Test> {
        self.tests.iter().find(|t| t.error.is_empty())
    }

    pub fn averages(&self) -> Averages {
        let ok: Vec<&Test> = self.tests.iter().filter(|t| t.error.is_empty()).collect();
        if ok.is_empty() {
            return Averages::default();
        }
        let n = ok.len() as f64;
        let max = |pick: fn(&Test) -> f64| ok.iter().map(|t| pick(t)).fold(0., f64::max);
        Averages {
            download: ok.iter().map(|t| t.download).sum::<f64>() / n,
            upload: ok.iter().map(|t| t.upload).sum::<f64>() / n,
            ping: ok.iter().map(|t| t.ping).sum::<f64>() / n,
            best_download: max(|t| t.download),
            best_upload: max(|t| t.upload),
            count: ok.len(),
        }
    }
}

fn explain(response: &Response) -> String {
    match response.status {
        401 | 403 => "Password rejected: enter the MySpeed password".into(),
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
    let r = t
        .send(method, c, path, KeyAuth::Password, body)
        .map_err(net)?;
    if r.status / 100 != 2 || r.looks_like_html() {
        return Err(explain(&r));
    }
    if r.body.iter().all(u8::is_ascii_whitespace) {
        return Ok(Value::Null);
    }
    r.json()
        .ok_or_else(|| format!("{NAME} sent something that is not JSON"))
}

/// Connection test: the version, from a call that needs the password when one is set.
pub fn test(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<String> {
    let version = call(t, c, Method::Get, "/api/info/version", None)?;
    let local = s(&version, "local");
    if local.is_empty() {
        return Err("This address does not look like MySpeed".into());
    }
    // The list needs the password too, so a wrong one shows up here.
    call(t, c, Method::Get, "/api/speedtests?limit=1", None)?;
    Ok(local)
}

fn parse(v: &Value) -> Test {
    Test {
        id: i(v, "id"),
        ping: f(v, "ping"),
        jitter: f(v, "jitter"),
        download: f(v, "download"),
        upload: f(v, "upload"),
        duration: f(v, "time"),
        kind: s(v, "type"),
        at: OffsetDateTime::parse(&s(v, "created"), &Rfc3339)
            .map(OffsetDateTime::unix_timestamp)
            .unwrap_or(0),
        error: s(v, "error"),
    }
}

pub fn overview(t: &dyn Transport, c: &ServiceConfig, hours: i64) -> ApiResult<Overview> {
    let tests = call(
        t,
        c,
        Method::Get,
        &format!("/api/speedtests?hours={hours}&limit={HISTORY}"),
        None,
    )?;
    // Older versions lack the status call; the history alone is still useful.
    let status = call(t, c, Method::Get, "/api/speedtests/status", None).unwrap_or(Value::Null);
    Ok(Overview {
        tests: list(&tests).iter().map(parse).collect(),
        paused: status
            .get("paused")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        running: status
            .get("running")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

pub fn run_test(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<()> {
    call(t, c, Method::Post, "/api/speedtests/run", None).map(|_| ())
}

/// Pauses the schedule until it is resumed.
pub fn pause(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<()> {
    call(
        t,
        c,
        Method::Post,
        "/api/speedtests/pause",
        Some(&json!({ "resumeIn": -1 })),
    )
    .map(|_| ())
}

pub fn resume(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<()> {
    call(t, c, Method::Post, "/api/speedtests/continue", None).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::fake::{Fake, config};

    fn fake() -> Fake {
        Fake::new()
            .on(
                Method::Get,
                "/api/speedtests/status",
                200,
                r#"{"paused":true,"running":false}"#,
            )
            .on(
                Method::Get,
                "/api/speedtests?hours=24&limit=5000",
                200,
                r#"[
                  {"id":3,"ping":12,"jitter":1.5,"download":0,"upload":0,"time":0,"type":"auto","created":"2026-12-16T08:00:00.000Z","error":"Timeout"},
                  {"id":2,"ping":10,"jitter":1.0,"download":200.5,"upload":50.25,"time":30,"type":"custom","created":"2026-12-16T07:00:00.000Z"},
                  {"id":1,"ping":20,"jitter":2.0,"download":100,"upload":30,"time":10,"type":"auto","created":"2026-12-16T06:00:00.000Z"}
                ]"#,
            )
    }

    #[test]
    fn reads_history_and_status() {
        let o = overview(&fake(), &config(), 24).unwrap();
        assert!(o.paused && !o.running);
        assert_eq!(o.tests.len(), 3);
        assert_eq!(o.tests[1].kind, "custom");
        assert_eq!(o.tests[1].at, 1_797_404_400);
        assert_eq!(o.latest().unwrap().id, 2, "failed tests are skipped");
    }

    #[test]
    fn averages_ignore_failed_tests() {
        let a = overview(&fake(), &config(), 24).unwrap().averages();
        assert_eq!(a.count, 2);
        assert!((a.download - 150.25).abs() < 1e-9);
        assert_eq!(a.best_download, 200.5);
        assert_eq!(a.ping, 15.);
    }

    #[test]
    fn summary_counts_the_window() {
        let o = overview(&fake(), &config(), 24).unwrap();
        let all = o.summary(0);
        assert_eq!((all.total, all.failed, all.manual), (3, 1, 1));
        assert_eq!(all.duration, 20.);
        assert_eq!(all.download.min, 100.);
        assert_eq!(all.download.max, 200.5);
        assert_eq!(all.upload.avg, 40.125);
        // Only the newest test is inside this window, and it failed.
        let recent = o.summary(1_797_408_000);
        assert_eq!((recent.total, recent.failed), (1, 1));
        assert_eq!(recent.download, Range::default());
    }

    #[test]
    fn controls_post_to_the_right_paths() {
        let fake = Fake::new()
            .on(
                Method::Post,
                "/api/speedtests/run",
                200,
                r#"{"message":"ok"}"#,
            )
            .on(
                Method::Post,
                "/api/speedtests/pause",
                200,
                r#"{"message":"ok"}"#,
            )
            .on(
                Method::Post,
                "/api/speedtests/continue",
                200,
                r#"{"message":"ok"}"#,
            );
        run_test(&fake, &config()).unwrap();
        pause(&fake, &config()).unwrap();
        resume(&fake, &config()).unwrap();
        assert_eq!(
            fake.called(Method::Post, "/api/speedtests/pause"),
            Some(Some(json!({"resumeIn": -1})))
        );
    }

    #[test]
    fn running_twice_reports_the_servers_reason() {
        let fake = Fake::new().on(
            Method::Post,
            "/api/speedtests/run",
            409,
            r#"{"message":"An speedtest is already running"}"#,
        );
        assert!(
            run_test(&fake, &config())
                .unwrap_err()
                .contains("already running")
        );
    }

    #[test]
    fn a_wrong_password_is_explained() {
        let fake = Fake::new()
            .on(
                Method::Get,
                "/api/info/version",
                200,
                r#"{"local":"1.0.9"}"#,
            )
            .on(
                Method::Get,
                "/api/speedtests",
                401,
                r#"{"message":"Please provide"}"#,
            );
        assert!(test(&fake, &config()).unwrap_err().contains("Password"));
    }
}
