//! Bazarr over its REST API (`/api`, key in `X-API-KEY`): how many subtitles are missing, the
//! missing episodes and movies, the subtitle providers and Bazarr's own health issues.
//!
//! Read-only. Every field is optional on read. The status call is the only required one (it is
//! also the connection test); the others fail softly and the screen says what is missing.
use super::api::{ApiResult, arr, get_json, i, list, net, s};
use super::connection::ConnState;
use crate::core::{
    config::ServiceConfig,
    http::{KeyAuth, Transport},
};
use serde_json::Value;

const NAME: &str = "Bazarr";
/// Rows asked from each wanted list.
const PAGE: usize = 30;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Media {
    #[default]
    Episode,
    Movie,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Missing {
    pub media: Media,
    /// Series title or movie title.
    pub title: String,
    /// "1x05 · Episode title" for an episode, empty for a movie.
    pub detail: String,
    /// Languages still missing, e.g. "English", "French (forced)".
    pub languages: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Provider {
    pub name: String,
    /// "Good" or the reason it is paused.
    pub status: String,
    /// When Bazarr tries it again, empty if not known.
    pub retry: String,
}

impl Provider {
    pub fn throttled(&self) -> bool {
        !self.status.is_empty() && !self.status.eq_ignore_ascii_case("good")
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Health {
    pub object: String,
    pub issue: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overview {
    pub version: String,
    /// Episodes and movies still missing a subtitle, from Bazarr's own counters.
    pub episodes: i64,
    pub movies: i64,
    pub announcements: i64,
    /// The first rows of each wanted list, episodes first.
    pub missing: Vec<Missing>,
    /// Paused providers first, then by name.
    pub providers: Vec<Provider>,
    pub health: Vec<Health>,
    /// What could not be read besides the status.
    pub note: Option<String>,
}

impl Overview {
    pub fn throttled(&self) -> usize {
        self.providers.iter().filter(|p| p.throttled()).count()
    }
}

/// Bazarr wraps most answers in `{"data": …}`.
fn data(v: &Value) -> &Value {
    v.get("data").unwrap_or(v)
}

/// "English", "French (forced)", "German (HI)" from either an object or a plain string.
fn language(v: &Value) -> String {
    let name = match v {
        Value::String(text) => text.clone(),
        _ => {
            let n = s(v, "name");
            if n.is_empty() { s(v, "code2") } else { n }
        }
    };
    let flag = |key: &str| {
        matches!(v.get(key), Some(Value::Bool(true)))
            || v.get(key).and_then(Value::as_str) == Some("True")
    };
    match (name.is_empty(), flag("forced"), flag("hi")) {
        (true, ..) => String::new(),
        (false, true, _) => format!("{name} (forced)"),
        (false, false, true) => format!("{name} (HI)"),
        _ => name,
    }
}

fn languages(row: &Value) -> Vec<String> {
    arr(row, "missing_subtitles")
        .iter()
        .map(language)
        .filter(|l| !l.is_empty())
        .collect()
}

pub fn parse_wanted(v: &Value, media: Media) -> Vec<Missing> {
    list(data(v))
        .iter()
        .map(|row| match media {
            Media::Episode => {
                let number = s(row, "episode_number");
                let title = s(row, "episodeTitle");
                Missing {
                    media,
                    title: s(row, "seriesTitle"),
                    detail: [number, title]
                        .into_iter()
                        .filter(|p| !p.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · "),
                    languages: languages(row),
                }
            }
            Media::Movie => Missing {
                media,
                title: s(row, "title"),
                detail: String::new(),
                languages: languages(row),
            },
        })
        .filter(|m| !m.title.is_empty())
        .collect()
}

/// Paused providers first, then by name.
pub fn parse_providers(v: &Value) -> Vec<Provider> {
    let mut out: Vec<Provider> = list(data(v))
        .iter()
        .map(|p| Provider {
            name: s(p, "name"),
            status: s(p, "status"),
            retry: match s(p, "retry").as_str() {
                "-" => String::new(),
                other => other.to_string(),
            },
        })
        .filter(|p| !p.name.is_empty())
        .collect();
    out.sort_by_key(|p| (!p.throttled(), p.name.to_lowercase()));
    out
}

pub fn parse_health(v: &Value) -> Vec<Health> {
    list(data(v))
        .iter()
        .map(|h| match h {
            Value::String(text) => Health {
                object: String::new(),
                issue: text.clone(),
            },
            _ => Health {
                object: s(h, "object"),
                issue: {
                    let issue = s(h, "issue");
                    if issue.is_empty() {
                        s(h, "message")
                    } else {
                        issue
                    }
                },
            },
        })
        .filter(|h| !h.issue.is_empty())
        .collect()
}

pub fn overview(t: &dyn Transport, config: &ServiceConfig) -> ApiResult<Overview> {
    let get = |path: &str| get_json(t, config, path, KeyAuth::Header, NAME);
    let status = get("/api/system/status")?;
    let mut note: Option<String> = None;
    let mut soft = |what: &str, result: ApiResult<Value>| match result {
        Ok(v) => v,
        Err(e) => {
            note.get_or_insert(format!("{what}: {e}"));
            Value::Null
        }
    };
    let badges = soft("Counters", get("/api/badges"));
    let episodes = soft(
        "Missing episodes",
        get(&format!("/api/episodes/wanted?start=0&length={PAGE}")),
    );
    let movies = soft(
        "Missing movies",
        get(&format!("/api/movies/wanted?start=0&length={PAGE}")),
    );
    let providers = soft("Providers", get("/api/providers"));
    let health = soft("Health", get("/api/system/health"));
    // The counters win; the wanted lists' own totals are the fallback.
    let count = |key: &str, wanted: &Value| {
        if badges.get(key).is_some() {
            i(&badges, key)
        } else {
            i(wanted, "total")
        }
    };
    let mut missing = parse_wanted(&episodes, Media::Episode);
    missing.extend(parse_wanted(&movies, Media::Movie));
    Ok(Overview {
        version: s(data(&status), "bazarr_version"),
        episodes: count("episodes", &episodes),
        movies: count("movies", &movies),
        announcements: i(&badges, "announcements"),
        missing,
        providers: parse_providers(&providers),
        health: parse_health(&health),
        note,
    })
}

pub fn test(t: &dyn Transport, config: &ServiceConfig) -> ApiResult<ConnState> {
    let response = t
        .get(config, "/api/system/status", KeyAuth::Header)
        .map_err(net)?;
    let json = match (response.status, response.json()) {
        (200, Some(json)) => json,
        _ => return Err(super::api::explain(&response, NAME)),
    };
    let version = s(data(&json), "bazarr_version");
    if version.is_empty() {
        return Err(format!("This address answered, but it is not {NAME}"));
    }
    Ok(ConnState::Connected { version, api: None })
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

    #[test]
    fn episodes_and_movies_are_read_with_their_languages() {
        let eps = json!({"data":[
            {"seriesTitle":"Show","episode_number":"1x05","episodeTitle":"Pilot",
             "missing_subtitles":[{"name":"English","code2":"en","forced":false,"hi":false},
                                  {"name":"French","code2":"fr","forced":true,"hi":false}]},
            {"seriesTitle":"","episode_number":"1x06"}
        ],"total":2});
        let v = parse_wanted(&eps, Media::Episode);
        assert_eq!(v.len(), 1, "a row with no title is dropped");
        assert_eq!(v[0].detail, "1x05 · Pilot");
        assert_eq!(v[0].languages, ["English", "French (forced)"]);

        let movies = json!({"data":[
            {"title":"Film","missing_subtitles":[{"code2":"de","hi":true}, "Spanish"]}
        ]});
        let v = parse_wanted(&movies, Media::Movie);
        assert_eq!(v[0].media, Media::Movie);
        assert_eq!(v[0].detail, "");
        assert_eq!(v[0].languages, ["de (HI)", "Spanish"]);
    }

    #[test]
    fn missing_or_odd_data_does_not_break_parsing() {
        assert!(parse_wanted(&Value::Null, Media::Movie).is_empty());
        assert!(parse_wanted(&json!({"data":"x"}), Media::Episode).is_empty());
        assert!(parse_providers(&json!(5)).is_empty());
        assert!(parse_health(&json!({"data":{}})).is_empty());
        // A bare list without the `data` wrapper is understood too.
        assert_eq!(parse_wanted(&json!([{"title":"A"}]), Media::Movie).len(), 1);
    }

    #[test]
    fn providers_sort_paused_ones_first() {
        let v = parse_providers(&json!({"data":[
            {"name":"zeta","status":"Good","retry":"-"},
            {"name":"Beta","status":"Throttled","retry":"in 30 minutes"},
            {"name":"alpha","status":"Good"}
        ]}));
        let names: Vec<_> = v.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Beta", "alpha", "zeta"]);
        assert!(v[0].throttled());
        assert_eq!(v[0].retry, "in 30 minutes");
        assert_eq!(v[2].retry, "");
        assert!(!v[1].throttled());
    }

    #[test]
    fn health_accepts_objects_and_plain_text() {
        let v = parse_health(&json!({"data":[
            {"object":"Sonarr","issue":"Cannot connect"},
            {"message":"Something else"},
            "Plain",
            {"object":"x"}
        ]}));
        assert_eq!(v.len(), 3);
        assert_eq!(v[0].object, "Sonarr");
        assert_eq!(v[1].issue, "Something else");
        assert_eq!(v[2].issue, "Plain");
    }

    fn routes() -> Fake {
        Fake::new()
            .on(
                Method::Get,
                "/api/system/status",
                200,
                r#"{"data":{"bazarr_version":"1.5.3","sonarr_version":"4.0"}}"#,
            )
            .on(
                Method::Get,
                "/api/badges",
                200,
                r#"{"episodes":7,"movies":3,"providers":1,"status":0,"announcements":2}"#,
            )
            .on(
                Method::Get,
                "/api/episodes/wanted",
                200,
                r#"{"data":[{"seriesTitle":"S","episode_number":"1x01","episodeTitle":"E","missing_subtitles":[{"name":"English"}]}],"total":9}"#,
            )
            .on(
                Method::Get,
                "/api/movies/wanted",
                200,
                r#"{"data":[{"title":"M","missing_subtitles":[]}],"total":4}"#,
            )
            .on(
                Method::Get,
                "/api/providers",
                200,
                r#"{"data":[{"name":"p","status":"Good","retry":"-"}]}"#,
            )
            .on(Method::Get, "/api/system/health", 200, r#"{"data":[]}"#)
    }

    #[test]
    fn overview_reads_every_endpoint_and_prefers_the_counters() {
        let o = overview(&routes(), &cfg()).unwrap();
        assert_eq!(o.version, "1.5.3");
        assert_eq!((o.episodes, o.movies, o.announcements), (7, 3, 2));
        assert_eq!(o.missing.len(), 2);
        assert_eq!(o.missing[1].media, Media::Movie);
        assert_eq!(o.throttled(), 0);
        assert!(o.note.is_none());
    }

    #[test]
    fn the_wanted_totals_are_used_when_there_are_no_counters() {
        let fake = Fake::new()
            .on(
                Method::Get,
                "/api/system/status",
                200,
                r#"{"data":{"bazarr_version":"1"}}"#,
            )
            .on(Method::Get, "/api/badges", 404, "")
            .on(
                Method::Get,
                "/api/episodes/wanted",
                200,
                r#"{"data":[],"total":9}"#,
            )
            .on(
                Method::Get,
                "/api/movies/wanted",
                200,
                r#"{"data":[],"total":4}"#,
            )
            .on(Method::Get, "/api/providers", 200, r#"{"data":[]}"#)
            .on(Method::Get, "/api/system/health", 200, r#"{"data":[]}"#);
        let o = overview(&fake, &cfg()).unwrap();
        assert_eq!((o.episodes, o.movies), (9, 4));
        assert!(o.note.unwrap().starts_with("Counters"));
    }

    #[test]
    fn overview_needs_the_status_and_survives_a_failing_side_call() {
        let fake = Fake::new().on(Method::Get, "/api/system/status", 401, "");
        assert_eq!(overview(&fake, &cfg()).unwrap_err(), "API key rejected");
        let fake = Fake::new().on(
            Method::Get,
            "/api/system/status",
            200,
            r#"{"data":{"bazarr_version":"1"}}"#,
        );
        let o = overview(&fake, &cfg()).unwrap();
        assert!(o.note.is_some());
        assert!(o.missing.is_empty());
    }

    #[test]
    fn test_reports_the_version_and_rejects_other_apps() {
        assert_eq!(
            test(&routes(), &cfg()).unwrap(),
            ConnState::Connected {
                version: "1.5.3".into(),
                api: None
            }
        );
        let fake = Fake::new().on(
            Method::Get,
            "/api/system/status",
            200,
            r#"{"appName":"Radarr","version":"6"}"#,
        );
        assert!(test(&fake, &cfg()).unwrap_err().contains("not Bazarr"));
    }

    #[test]
    fn test_explains_common_mistakes() {
        let fake = Fake::new().on(Method::Get, "/api/system/status", 401, "");
        assert_eq!(test(&fake, &cfg()).unwrap_err(), "API key rejected");
        let fake = Fake::new().on(Method::Get, "/api/system/status", 404, "");
        assert!(test(&fake, &cfg()).unwrap_err().contains("base URL"));
        let fake = Fake::new().on(Method::Get, "/api/system/status", 200, "<html></html>");
        assert!(test(&fake, &cfg()).unwrap_err().contains("web page"));
    }
}
