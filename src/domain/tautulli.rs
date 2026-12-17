//! Tautulli over its v2 API (`/api/v2?apikey=…&cmd=…`): who is watching right now, the recent
//! watch history and the library sizes.
//!
//! Read-only. The key travels in the query string, which every Tautulli version accepts (the
//! `X-Api-Key` header needs 2.18). Every error text is scrubbed of the key before it leaves this
//! module, and the `callback` parameter is never sent. Only the activity call is required; the
//! history, libraries and version calls fail softly (the screen says what is missing).
use super::api::{ApiResult, arr, get_json, i, list, query_escape, s};
use super::connection::ConnState;
use crate::core::{
    config::ServiceConfig,
    http::{KeyAuth, Transport},
};
use serde_json::Value;

const NAME: &str = "Tautulli";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    /// Display name of the viewer.
    pub user: String,
    pub title: String,
    /// "playing", "paused" or "buffering"; anything else is passed through.
    pub state: String,
    pub percent: i64,
    /// "Direct play", "Direct stream" or "Transcode"; empty when unknown.
    pub decision: String,
    pub player: String,
    /// Kilobits per second, 0 when unknown.
    pub bandwidth_kbps: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Activity {
    pub sessions: Vec<Session>,
    pub direct_play: i64,
    pub direct_stream: i64,
    pub transcode: i64,
    /// Kilobits per second.
    pub total_kbps: i64,
    pub wan_kbps: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Play {
    pub user: String,
    pub title: String,
    pub media_type: String,
    /// Unix seconds.
    pub started: i64,
    pub percent: i64,
    pub watched: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    pub name: String,
    /// "movie", "show", "artist", "photo" or whatever Tautulli sends.
    pub kind: String,
    pub count: i64,
    /// Seasons or albums.
    pub parent_count: i64,
    /// Episodes or tracks.
    pub child_count: i64,
}

impl Library {
    /// "1,204 movies", "86 shows · 2,310 episodes", "40 artists · 512 tracks".
    pub fn summary(&self) -> String {
        let n = |v: i64, one: &str, many: &str| {
            format!("{} {}", thousands(v), if v == 1 { one } else { many })
        };
        match self.kind.as_str() {
            "movie" => n(self.count, "movie", "movies"),
            "show" => format!(
                "{} · {}",
                n(self.count, "show", "shows"),
                n(self.child_count, "episode", "episodes")
            ),
            "artist" => format!(
                "{} · {}",
                n(self.count, "artist", "artists"),
                n(self.child_count, "track", "tracks")
            ),
            "photo" => n(self.count, "photo", "photos"),
            _ => n(self.count, "item", "items"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    pub version: String,
    pub activity: Activity,
    /// Newest first.
    pub history: Vec<Play>,
    pub libraries: Vec<Library>,
    /// What could not be read besides the activity.
    pub note: Option<String>,
}

pub fn thousands(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (k, c) in digits.chars().enumerate() {
        if k > 0 && (digits.len() - k).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// "4.2 Mbps", "850 kbps".
pub fn bandwidth(kbps: i64) -> String {
    if kbps >= 1000 {
        format!("{:.1} Mbps", kbps as f64 / 1000.)
    } else {
        format!("{kbps} kbps")
    }
}

/// Replaces the API key in a text, so no error line or log can show it.
pub fn redact(text: &str, key: &str) -> String {
    if key.is_empty() {
        return text.to_owned();
    }
    let mut out = text.replace(key, "…");
    let escaped = query_escape(key);
    if escaped != key {
        out = out.replace(&escaped, "…");
    }
    out
}

/// One command. `extra` is already escaped (`length=30`). Returns the envelope's `data`.
fn call(t: &dyn Transport, c: &ServiceConfig, cmd: &str, extra: &str) -> ApiResult<Value> {
    let mut path = format!(
        "/api/v2?apikey={}&cmd={}",
        query_escape(&c.api_key),
        query_escape(cmd)
    );
    if !extra.is_empty() {
        path.push('&');
        path.push_str(extra);
    }
    let json = get_json(t, c, &path, KeyAuth::None, NAME).map_err(|e| redact(&e, &c.api_key))?;
    unwrap_envelope(&json).map_err(|e| redact(&e, &c.api_key))
}

/// `{"response":{"result":"success","data":…}}` -> `data`. A bare object is passed through.
fn unwrap_envelope(json: &Value) -> ApiResult<Value> {
    let Some(response) = json.get("response") else {
        return Ok(json.clone());
    };
    if s(response, "result") == "error" {
        let message = s(response, "message");
        return Err(match message.to_ascii_lowercase().as_str() {
            m if m.contains("apikey") || m.contains("api key") => "API key rejected".into(),
            "" => "Tautulli reported an error".into(),
            _ => format!("{NAME}: {message}"),
        });
    }
    Ok(response.get("data").cloned().unwrap_or(Value::Null))
}

fn decision(v: &Value) -> String {
    match s(v, "transcode_decision").to_ascii_lowercase().as_str() {
        "direct play" | "directplay" => "Direct play",
        "copy" | "direct stream" | "directstream" => "Direct stream",
        "transcode" => "Transcode",
        _ => "",
    }
    .into()
}

pub fn parse_activity(data: &Value) -> Activity {
    Activity {
        sessions: arr(data, "sessions")
            .iter()
            .map(|x| Session {
                user: [s(x, "friendly_name"), s(x, "user")]
                    .into_iter()
                    .find(|n| !n.is_empty())
                    .unwrap_or_default(),
                title: [s(x, "full_title"), s(x, "title")]
                    .into_iter()
                    .find(|n| !n.is_empty())
                    .unwrap_or_default(),
                state: s(x, "state"),
                percent: i(x, "progress_percent").clamp(0, 100),
                decision: decision(x),
                player: s(x, "player"),
                bandwidth_kbps: i(x, "bandwidth"),
            })
            .collect(),
        direct_play: i(data, "stream_count_direct_play"),
        direct_stream: i(data, "stream_count_direct_stream"),
        transcode: i(data, "stream_count_transcode"),
        total_kbps: i(data, "total_bandwidth"),
        wan_kbps: i(data, "wan_bandwidth"),
    }
}

/// `get_history` answers an object with a `data` list; older builds may send the list itself.
pub fn parse_history(data: &Value) -> Vec<Play> {
    let rows = if data.is_array() {
        list(data)
    } else {
        arr(data, "data")
    };
    let mut out: Vec<Play> = rows
        .iter()
        .map(|x| Play {
            user: [s(x, "friendly_name"), s(x, "user")]
                .into_iter()
                .find(|n| !n.is_empty())
                .unwrap_or_default(),
            title: [s(x, "full_title"), s(x, "title")]
                .into_iter()
                .find(|n| !n.is_empty())
                .unwrap_or_default(),
            media_type: s(x, "media_type"),
            started: i(x, "started"),
            percent: i(x, "percent_complete").clamp(0, 100),
            watched: i(x, "watched_status") == 1,
        })
        .collect();
    out.sort_by_key(|p| std::cmp::Reverse(p.started));
    out
}

pub fn parse_libraries(data: &Value) -> Vec<Library> {
    let mut out: Vec<Library> = list(data)
        .iter()
        .map(|x| Library {
            name: s(x, "section_name"),
            kind: s(x, "section_type").to_ascii_lowercase(),
            count: i(x, "count"),
            parent_count: i(x, "parent_count"),
            child_count: i(x, "child_count"),
        })
        .collect();
    out.sort_by_key(|l| l.name.to_lowercase());
    out
}

pub fn overview(t: &dyn Transport, config: &ServiceConfig) -> ApiResult<Overview> {
    let activity = parse_activity(&call(t, config, "get_activity", "")?);
    let mut note: Option<String> = None;
    let mut soft = |what: &str, result: ApiResult<Value>| match result {
        Ok(v) => v,
        Err(e) => {
            note.get_or_insert(format!("{what}: {e}"));
            Value::Null
        }
    };
    let history = soft(
        "History",
        call(
            t,
            config,
            "get_history",
            "length=30&order_column=date&order_dir=desc",
        ),
    );
    let libraries = soft("Libraries", call(t, config, "get_libraries", ""));
    let info = call(t, config, "get_tautulli_info", "").unwrap_or(Value::Null);
    Ok(Overview {
        version: s(&info, "tautulli_version"),
        activity,
        history: parse_history(&history),
        libraries: parse_libraries(&libraries),
        note,
    })
}

pub fn test(t: &dyn Transport, config: &ServiceConfig) -> ApiResult<ConnState> {
    // `get_activity` needs a valid key and exists in every version.
    call(t, config, "get_activity", "")?;
    let info = call(t, config, "get_tautulli_info", "").unwrap_or(Value::Null);
    Ok(ConnState::Connected {
        version: s(&info, "tautulli_version"),
        api: Some("v2".into()),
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
            api_key: "k3y/with+odd&chars".into(),
            ..Default::default()
        }
    }

    fn ok(data: &str) -> String {
        format!(r#"{{"response":{{"result":"success","message":null,"data":{data}}}}}"#)
    }

    fn routes() -> Fake {
        Fake::new()
            .on(
                Method::Get,
                "/api/v2?apikey=k3y%2Fwith%2Bodd%26chars&cmd=get_activity",
                200,
                &ok(
                    r#"{"stream_count":"1","stream_count_direct_play":0,"stream_count_direct_stream":0,"stream_count_transcode":1,"total_bandwidth":4200,"wan_bandwidth":4200,"sessions":[{"friendly_name":"Sam","user":"sam1","full_title":"Show - Pilot","state":"paused","progress_percent":"37","transcode_decision":"transcode","player":"TV","bandwidth":"4200"}]}"#,
                ),
            )
            .on(
                Method::Get,
                "/api/v2?apikey=k3y%2Fwith%2Bodd%26chars&cmd=get_history",
                200,
                &ok(
                    r#"{"recordsTotal":2,"data":[{"started":100,"friendly_name":"A","full_title":"Old","percent_complete":100,"watched_status":1,"media_type":"movie"},{"started":300,"user":"b","title":"New","percent_complete":12,"watched_status":0,"media_type":"episode"}]}"#,
                ),
            )
            .on(
                Method::Get,
                "/api/v2?apikey=k3y%2Fwith%2Bodd%26chars&cmd=get_libraries",
                200,
                &ok(
                    r#"[{"section_name":"TV","section_type":"show","count":"86","parent_count":"300","child_count":"2310"},{"section_name":"Films","section_type":"movie","count":"1204"}]"#,
                ),
            )
            .on(
                Method::Get,
                "/api/v2?apikey=k3y%2Fwith%2Bodd%26chars&cmd=get_tautulli_info",
                200,
                &ok(r#"{"tautulli_version":"2.17.1"}"#),
            )
    }

    #[test]
    fn overview_reads_every_command() {
        let o = overview(&routes(), &cfg()).unwrap();
        assert_eq!(o.version, "2.17.1");
        assert!(o.note.is_none());
        let a = &o.activity;
        assert_eq!((a.transcode, a.total_kbps), (1, 4200));
        let session = &a.sessions[0];
        assert_eq!(session.user, "Sam");
        assert_eq!(session.title, "Show - Pilot");
        assert_eq!(session.percent, 37);
        assert_eq!(session.decision, "Transcode");
        assert_eq!(session.bandwidth_kbps, 4200);
        // Newest first; a missing friendly name falls back to the account name.
        assert_eq!(o.history[0].title, "New");
        assert_eq!(o.history[0].user, "b");
        assert!(o.history[1].watched);
        assert_eq!(o.libraries[0].name, "Films");
        assert_eq!(o.libraries[1].summary(), "86 shows · 2,310 episodes");
    }

    #[test]
    fn the_key_goes_in_the_query_escaped_and_never_a_callback() {
        let fake = routes();
        overview(&fake, &cfg()).unwrap();
        let calls = fake.calls.lock().unwrap();
        assert!(calls.len() >= 4);
        for (_, path, _) in calls.iter() {
            assert!(path.starts_with("/api/v2?apikey=k3y%2Fwith%2Bodd%26chars&cmd="));
            assert!(!path.contains("callback"));
        }
    }

    #[test]
    fn a_failing_side_call_is_noted_and_activity_is_required() {
        let fake = Fake::new().on(
            Method::Get,
            "/api/v2?apikey=k3y%2Fwith%2Bodd%26chars&cmd=get_activity",
            200,
            &ok("{}"),
        );
        let o = overview(&fake, &cfg()).unwrap();
        assert!(o.note.unwrap().starts_with("History"));
        assert!(o.activity.sessions.is_empty());
        let none = Fake::new();
        assert!(overview(&none, &cfg()).is_err());
    }

    #[test]
    fn an_error_envelope_is_an_error_even_with_http_200() {
        let body = r#"{"response":{"result":"error","message":"Invalid apikey","data":{}}}"#;
        let fake = Fake::new().on(Method::Get, "/api/v2", 200, body);
        assert_eq!(test(&fake, &cfg()).unwrap_err(), "API key rejected");
        let body = r#"{"response":{"result":"error","message":"Boom","data":{}}}"#;
        let fake = Fake::new().on(Method::Get, "/api/v2", 200, body);
        assert_eq!(test(&fake, &cfg()).unwrap_err(), "Tautulli: Boom");
    }

    #[test]
    fn http_statuses_are_explained() {
        let fake = Fake::new().on(Method::Get, "/api/v2", 401, "");
        assert_eq!(test(&fake, &cfg()).unwrap_err(), "API key rejected");
        let fake = Fake::new().on(Method::Get, "/api/v2", 404, "");
        assert!(test(&fake, &cfg()).unwrap_err().contains("base URL"));
        let fake = Fake::new().on(Method::Get, "/api/v2", 200, "<html></html>");
        assert!(test(&fake, &cfg()).unwrap_err().contains("web page"));
    }

    #[test]
    fn no_error_text_contains_the_key() {
        let c = cfg();
        // A message that echoes the key (raw or escaped) is scrubbed.
        let body = format!(
            r#"{{"response":{{"result":"error","message":"bad {} / {}","data":{{}}}}}}"#,
            c.api_key,
            query_escape(&c.api_key)
        );
        let fake = Fake::new().on(Method::Get, "/api/v2", 200, &body);
        let e = test(&fake, &c).unwrap_err();
        assert!(
            !e.contains(&c.api_key) && !e.contains(&query_escape(&c.api_key)),
            "{e}"
        );
        assert_eq!(
            redact(
                "x k3y/with+odd&chars y k3y%2Fwith%2Bodd%26chars",
                &c.api_key
            ),
            "x … y …"
        );
        assert_eq!(redact("same", ""), "same");
    }

    #[test]
    fn test_reports_version_and_survives_missing_info() {
        assert_eq!(
            test(&routes(), &cfg()).unwrap(),
            ConnState::Connected {
                version: "2.17.1".into(),
                api: Some("v2".into())
            }
        );
        let fake = Fake::new().on(
            Method::Get,
            "/api/v2?apikey=k3y%2Fwith%2Bodd%26chars&cmd=get_activity",
            200,
            &ok("{}"),
        );
        assert_eq!(
            test(&fake, &cfg()).unwrap(),
            ConnState::Connected {
                version: String::new(),
                api: Some("v2".into())
            }
        );
    }

    #[test]
    fn missing_fields_do_not_break_parsing() {
        assert!(parse_activity(&json!(null)).sessions.is_empty());
        assert_eq!(parse_activity(&json!({"sessions":[{}]})).sessions.len(), 1);
        assert!(parse_history(&json!("x")).is_empty());
        assert_eq!(parse_history(&json!([{"started":1}])).len(), 1);
        assert!(parse_libraries(&json!({})).is_empty());
        let p = parse_activity(&json!({"sessions":[{"progress_percent":"250"}]}));
        assert_eq!(p.sessions[0].percent, 100);
    }

    #[test]
    fn numbers_read_well() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1204), "1,204");
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(bandwidth(850), "850 kbps");
        assert_eq!(bandwidth(4200), "4.2 Mbps");
        let l = Library {
            kind: "movie".into(),
            count: 1,
            ..Default::default()
        };
        assert_eq!(l.summary(), "1 movie");
    }
}
