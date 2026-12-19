//! Internet discovery lists: TMDB trending, popular and upcoming, and Trakt's most anticipated.
//! Both need the user's own key (TMDB API key or read access token, Trakt client ID).
use super::api::{ApiResult, get_json, i, list, query_escape, s};
use super::seerr::{MediaType, poster_url};
use crate::core::{config::ServiceConfig, http::KeyAuth, http::Transport};
use serde_json::Value;

/// A movie or series from an online list.
#[derive(Clone, Debug, PartialEq)]
pub struct Title {
    pub kind: MediaType,
    pub tmdb: i64,
    pub tvdb: i64,
    pub title: String,
    pub year: String,
    pub overview: String,
    pub poster: Option<String>,
    pub rating: f64,
    /// Age rating in the chosen country (empty when unknown).
    pub certification: String,
    /// Wide TMDB art for the featured card.
    pub backdrop: Option<String>,
    /// Seerr's availability/request status (0 when unknown): 2 requested, 3 processing, 4 partly
    /// available, 5 available.
    pub status: i64,
}

/// Desktop previews point these at the mock servers (`BREWDASH_TMDB_URL`, `BREWDASH_TRAKT_URL`).
fn overridden(var: &str, key: &str) -> Option<ServiceConfig> {
    let url = std::env::var(var).ok().filter(|v| !v.is_empty())?;
    let mut config = ServiceConfig {
        enabled: true,
        host: url,
        api_key: key.trim().to_owned(),
        ..Default::default()
    };
    config.sanitize();
    Some(config)
}

pub fn tmdb_config(key: &str) -> ServiceConfig {
    if let Some(config) = overridden("BREWDASH_TMDB_URL", key) {
        return config;
    }
    ServiceConfig {
        enabled: true,
        https: true,
        host: "api.themoviedb.org".into(),
        base_url: "/3".into(),
        api_key: key.trim().to_owned(),
        ..Default::default()
    }
}

pub fn trakt_config(client_id: &str) -> ServiceConfig {
    if let Some(config) = overridden("BREWDASH_TRAKT_URL", client_id) {
        return config;
    }
    ServiceConfig {
        enabled: true,
        https: true,
        host: "api.trakt.tv".into(),
        api_key: client_id.trim().to_owned(),
        ..Default::default()
    }
}

/// TMDB accepts a v4 read access token (a JWT) as a bearer token, or a v3 key as a query value.
fn tmdb_get(t: &dyn Transport, c: &ServiceConfig, path: &str) -> ApiResult<Value> {
    if c.api_key.starts_with("eyJ") {
        get_json(t, c, path, KeyAuth::Bearer, "TMDB")
    } else {
        let sep = if path.contains('?') { '&' } else { '?' };
        let path = format!("{path}{sep}api_key={}", query_escape(&c.api_key));
        get_json(t, c, &path, KeyAuth::None, "TMDB")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TmdbList {
    TrendingMovies,
    PopularMovies,
    UpcomingMovies,
    TrendingSeries,
    PopularSeries,
}

impl TmdbList {
    fn path(self) -> (&'static str, MediaType) {
        match self {
            Self::TrendingMovies => ("/trending/movie/week", MediaType::Movie),
            Self::PopularMovies => ("/movie/popular", MediaType::Movie),
            Self::UpcomingMovies => ("/movie/upcoming", MediaType::Movie),
            Self::TrendingSeries => ("/trending/tv/week", MediaType::Tv),
            Self::PopularSeries => ("/tv/popular", MediaType::Tv),
        }
    }
}

fn tmdb_title(v: &Value, kind: MediaType) -> Title {
    let (title, date) = match kind {
        MediaType::Movie => (s(v, "title"), s(v, "release_date")),
        MediaType::Tv => (s(v, "name"), s(v, "first_air_date")),
    };
    Title {
        kind,
        tmdb: i(v, "id"),
        tvdb: 0,
        title,
        year: date.chars().take(4).collect(),
        overview: s(v, "overview"),
        poster: poster_url(&s(v, "poster_path")),
        rating: v.get("vote_average").and_then(Value::as_f64).unwrap_or(0.),
        certification: String::new(),
        backdrop: super::seerr::backdrop_url(&s(v, "backdrop_path")),
        status: 0,
    }
}

pub fn tmdb(t: &dyn Transport, key: &str, which: TmdbList) -> ApiResult<Vec<Title>> {
    let c = tmdb_config(key);
    let (path, kind) = which.path();
    let json = tmdb_get(t, &c, &format!("{path}?language=en-US&page=1"))?;
    Ok(list(json.get("results").unwrap_or(&Value::Null))
        .iter()
        .map(|v| tmdb_title(v, kind))
        .collect())
}

/// Poster path for one title, for lists (like Trakt's) that do not include artwork.
pub fn tmdb_poster(t: &dyn Transport, key: &str, kind: MediaType, id: i64) -> Option<String> {
    let c = tmdb_config(key);
    let json = tmdb_get(t, &c, &format!("/{}/{id}", kind.key())).ok()?;
    poster_url(&s(&json, "poster_path"))
}

/// Age ratings by country from TMDB-shaped data: a movie's `release_dates` results
/// (`{iso_3166_1, release_dates: [{certification, type}]}`) or a series' `content_ratings`
/// results (`{iso_3166_1, rating}`). Seerr passes the same lists through.
pub fn certifications(results: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for entry in list(results) {
        let country = s(entry, "iso_3166_1").to_ascii_uppercase();
        let rating = s(entry, "rating");
        if !rating.trim().is_empty() {
            out.push((country, rating.trim().to_owned()));
            continue;
        }
        // Theatrical (3) first, then the others in TMDB's order.
        let mut dates: Vec<&Value> = list(entry.get("release_dates").unwrap_or(&Value::Null))
            .iter()
            .collect();
        dates.sort_by_key(|d| i(d, "type") != 3);
        if let Some(c) = dates
            .iter()
            .map(|d| s(d, "certification"))
            .find(|c| !c.trim().is_empty())
        {
            out.push((country, c.trim().to_owned()));
        }
    }
    out
}

/// The rating for `country` ("GB" or "US"), if there is one.
pub fn pick_certification(ratings: &[(String, String)], country: &str) -> String {
    ratings
        .iter()
        .find(|(c, _)| c == country)
        .map(|(_, r)| r.clone())
        .unwrap_or_default()
}

/// A series' TVDB id from TMDB (0 when unknown or there is no key).
pub fn tmdb_tvdb_id(t: &dyn Transport, key: &str, tmdb: i64) -> i64 {
    if key.is_empty() {
        return 0;
    }
    let c = tmdb_config(key);
    tmdb_get(t, &c, &format!("/tv/{tmdb}/external_ids"))
        .map(|json| i(&json, "tvdb_id"))
        .unwrap_or(0)
}

/// A title's age rating in `country`, from TMDB.
pub fn tmdb_certification(
    t: &dyn Transport,
    key: &str,
    kind: MediaType,
    id: i64,
    country: &str,
) -> String {
    let c = tmdb_config(key);
    let path = match kind {
        MediaType::Movie => format!("/movie/{id}/release_dates"),
        MediaType::Tv => format!("/tv/{id}/content_ratings"),
    };
    tmdb_get(t, &c, &path)
        .ok()
        .map(|json| {
            pick_certification(
                &certifications(json.get("results").unwrap_or(&Value::Null)),
                country,
            )
        })
        .unwrap_or_default()
}

/// Trakt's most anticipated movies or shows (by watchlist count).
pub fn trakt_anticipated(
    t: &dyn Transport,
    client_id: &str,
    kind: MediaType,
) -> ApiResult<Vec<Title>> {
    let c = trakt_config(client_id);
    let path = match kind {
        MediaType::Movie => "/movies/anticipated?limit=20&extended=full",
        MediaType::Tv => "/shows/anticipated?limit=20&extended=full",
    };
    let json = get_json(t, &c, path, KeyAuth::Trakt, "Trakt")?;
    let field = if kind == MediaType::Movie {
        "movie"
    } else {
        "show"
    };
    Ok(list(&json)
        .iter()
        .filter_map(|entry| entry.get(field))
        .map(|m| {
            let date = match kind {
                MediaType::Movie => s(m, "released"),
                MediaType::Tv => s(m, "first_aired"),
            };
            Title {
                kind,
                tmdb: m.pointer("/ids/tmdb").and_then(Value::as_i64).unwrap_or(0),
                tvdb: m.pointer("/ids/tvdb").and_then(Value::as_i64).unwrap_or(0),
                title: s(m, "title"),
                year: if date.is_empty() {
                    s(m, "year")
                } else {
                    date.chars().take(4).collect()
                },
                overview: s(m, "overview"),
                poster: None,
                rating: m.get("rating").and_then(Value::as_f64).unwrap_or(0.),
                certification: String::new(),
                backdrop: None,
                status: 0,
            }
        })
        .collect())
}

/// Keyless sources: TVmaze (schedule) and AniList (anime). Both are public APIs without keys;
/// requests stay well under their rate limits (a few per hour).
fn public_config(host: &str) -> ServiceConfig {
    let var = match host {
        "api.tvmaze.com" => "BREWDASH_TVMAZE_URL",
        _ => "BREWDASH_ANILIST_URL",
    };
    if let Some(config) = overridden(var, "") {
        return config;
    }
    ServiceConfig {
        enabled: true,
        https: true,
        host: host.into(),
        ..Default::default()
    }
}

fn public_json(
    t: &dyn Transport,
    host: &str,
    method: crate::core::http::Method,
    path: &str,
    body: Option<&Value>,
    name: &str,
) -> ApiResult<Value> {
    let c = public_config(host);
    let r = t
        .send(method, &c, path, KeyAuth::None, body)
        .map_err(super::api::net)?;
    if r.status / 100 != 2 {
        return Err(super::api::explain(&r, name));
    }
    r.json()
        .ok_or_else(|| format!("{name} sent something that is not JSON"))
}

/// Countries offered for the TVmaze schedule: ISO 3166-1 alpha-2 code and name.
pub const TV_COUNTRIES: [(&str, &str); 22] = [
    ("US", "United States"),
    ("GB", "United Kingdom"),
    ("IE", "Ireland"),
    ("CA", "Canada"),
    ("AU", "Australia"),
    ("NZ", "New Zealand"),
    ("DE", "Germany"),
    ("AT", "Austria"),
    ("CH", "Switzerland"),
    ("FR", "France"),
    ("BE", "Belgium"),
    ("NL", "Netherlands"),
    ("ES", "Spain"),
    ("IT", "Italy"),
    ("SE", "Sweden"),
    ("NO", "Norway"),
    ("DK", "Denmark"),
    ("FI", "Finland"),
    ("JP", "Japan"),
    ("KR", "South Korea"),
    ("BR", "Brazil"),
    ("MX", "Mexico"),
];

/// The ISO code to send TVmaze for a saved country: letters only, upper case, "UK" (not an ISO
/// code) becomes "GB", and anything that is not two letters falls back to "US".
pub fn tv_country_code(saved: &str) -> String {
    let code: String = saved
        .chars()
        .filter(char::is_ascii_alphabetic)
        .take(3)
        .collect::<String>()
        .to_ascii_uppercase();
    match code.as_str() {
        "UK" => "GB".into(),
        c if c.len() == 2 => code,
        _ => "US".into(),
    }
}

/// Episodes airing today in `country` (two letters), one entry per show, from TVmaze.
pub fn tvmaze_tonight(t: &dyn Transport, country: &str, date: &str) -> ApiResult<Vec<Title>> {
    let country = tv_country_code(country);
    let path = format!("/schedule?country={country}&date={}", query_escape(date));
    let json = public_json(
        t,
        "api.tvmaze.com",
        crate::core::http::Method::Get,
        &path,
        None,
        "TVmaze",
    )?;
    let mut seen = std::collections::HashSet::new();
    Ok(list(&json)
        .iter()
        .filter_map(|e| {
            let show = e.get("show")?;
            let id = i(show, "id");
            seen.insert(id).then_some(())?;
            let time = s(e, "airtime");
            let code = format!("S{:02}E{:02}", i(e, "season"), i(e, "number"));
            Some(Title {
                kind: MediaType::Tv,
                tmdb: 0,
                tvdb: show
                    .pointer("/externals/thetvdb")
                    .and_then(Value::as_i64)
                    .unwrap_or(0),
                title: s(show, "name"),
                year: if time.is_empty() {
                    code
                } else {
                    format!("{time} · {code}")
                },
                overview: s(show, "summary"),
                poster: show
                    .pointer("/image/medium")
                    .and_then(Value::as_str)
                    .filter(|u| u.starts_with("https://static.tvmaze.com/"))
                    .map(str::to_owned),
                rating: show
                    .pointer("/rating/average")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.),
                certification: String::new(),
                backdrop: None,
                status: 0,
            })
        })
        .collect())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AniList {
    Trending,
    ThisSeason,
}

/// Trending anime, or this season's most popular airing anime, from AniList's GraphQL API.
pub fn anilist(
    t: &dyn Transport,
    which: AniList,
    season: &str,
    year: i32,
) -> ApiResult<Vec<Title>> {
    let filter = match which {
        AniList::Trending => "sort: TRENDING_DESC".to_owned(),
        AniList::ThisSeason => {
            format!("sort: POPULARITY_DESC, season: {season}, seasonYear: {year}")
        }
    };
    let query = format!(
        "query {{ Page(perPage: 20) {{ media(type: ANIME, isAdult: false, {filter}) {{ \
         id format seasonYear title {{ english romaji }} coverImage {{ large }} averageScore \
         nextAiringEpisode {{ episode }} }} }} }}"
    );
    let body = serde_json::json!({ "query": query });
    let json = public_json(
        t,
        "graphql.anilist.co",
        crate::core::http::Method::Post,
        "/",
        Some(&body),
        "AniList",
    )?;
    Ok(
        list(json.pointer("/data/Page/media").unwrap_or(&Value::Null))
            .iter()
            .map(|m| {
                let english = m
                    .pointer("/title/english")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let romaji = m
                    .pointer("/title/romaji")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let next = m
                    .pointer("/nextAiringEpisode/episode")
                    .and_then(Value::as_i64);
                Title {
                    kind: if s(m, "format") == "MOVIE" {
                        MediaType::Movie
                    } else {
                        MediaType::Tv
                    },
                    tmdb: 0,
                    tvdb: 0,
                    title: if english.is_empty() {
                        romaji.to_owned()
                    } else {
                        english.to_owned()
                    },
                    year: match next {
                        Some(n) => format!("Episode {n} next"),
                        None => s(m, "seasonYear"),
                    },
                    overview: String::new(),
                    poster: m
                        .pointer("/coverImage/large")
                        .and_then(Value::as_str)
                        .filter(|u| u.starts_with("https://s4.anilist.co/"))
                        .map(str::to_owned),
                    rating: m.get("averageScore").and_then(Value::as_f64).unwrap_or(0.) / 10.,
                    certification: String::new(),
                    backdrop: None,
                    status: 0,
                }
            })
            .collect(),
    )
}

/// AniList season name for a month (WINTER is Dec-Feb).
pub fn anime_season(month: u8, year: i32) -> (&'static str, i32) {
    match month {
        12 => ("WINTER", year + 1),
        1 | 2 => ("WINTER", year),
        3..=5 => ("SPRING", year),
        6..=8 => ("SUMMER", year),
        _ => ("FALL", year),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::http::Method;
    use crate::domain::api::fake::Fake;

    #[test]
    fn tmdb_lists_use_the_key_style_the_user_has() {
        let body = r#"{"results":[{"id":603,"title":"A","release_date":"1999-03-31","poster_path":"/p.jpg"}]}"#;
        let fake = Fake::new().on(Method::Get, "/trending/movie/week", 200, body);
        let list = tmdb(&fake, "abc123", TmdbList::TrendingMovies).unwrap();
        assert_eq!(list[0].tmdb, 603);
        assert_eq!(list[0].year, "1999");
        assert!(
            fake.called(
                Method::Get,
                "/trending/movie/week?language=en-US&page=1&api_key=abc123"
            )
            .is_some()
        );
        let fake = Fake::new().on(Method::Get, "/movie/popular", 200, body);
        tmdb(&fake, "eyJhbGciOi.token", TmdbList::PopularMovies).unwrap();
        assert!(
            fake.called(Method::Get, "/movie/popular?language=en-US&page=1")
                .is_some()
        );
        assert!(
            !fake.calls.lock().unwrap()[0].1.contains("api_key"),
            "bearer tokens stay out of the URL"
        );
    }

    #[test]
    fn certifications_prefer_theatrical_and_read_tv_ratings() {
        let movie = serde_json::json!([
            {"iso_3166_1": "GB", "release_dates": [
                {"certification": "", "type": 1},
                {"certification": "15", "type": 4},
                {"certification": "12A", "type": 3}]},
            {"iso_3166_1": "US", "release_dates": [{"certification": "PG-13", "type": 3}]}
        ]);
        let ratings = certifications(&movie);
        assert_eq!(pick_certification(&ratings, "GB"), "12A");
        assert_eq!(pick_certification(&ratings, "US"), "PG-13");
        assert_eq!(pick_certification(&ratings, "DE"), "");
        let tv = serde_json::json!([{"iso_3166_1": "GB", "rating": "15"}]);
        assert_eq!(pick_certification(&certifications(&tv), "GB"), "15");
    }

    #[test]
    fn tv_country_codes_are_iso() {
        assert_eq!(tv_country_code("uk"), "GB");
        assert_eq!(tv_country_code(" gb "), "GB");
        assert_eq!(tv_country_code(""), "US");
        assert_eq!(tv_country_code("USA"), "US");
        assert!(TV_COUNTRIES.iter().all(|(c, _)| tv_country_code(c) == *c));
    }

    #[test]
    fn tvmaze_lists_each_show_once_with_its_tvdb_id() {
        let fake = Fake::new().on(
            Method::Get,
            "/schedule?country=GB",
            200,
            r#"[{"airtime":"20:00","season":2,"number":3,"show":{"id":1,"name":"A","externals":{"thetvdb":55},"image":{"medium":"https://static.tvmaze.com/a.jpg"}}},
                {"airtime":"20:30","season":2,"number":4,"show":{"id":1,"name":"A"}}]"#,
        );
        let list = tvmaze_tonight(&fake, "gb", "2026-11-28").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].tvdb, 55);
        assert_eq!(list[0].year, "20:00 · S02E03");
    }

    #[test]
    fn anilist_prefers_english_titles_and_maps_movies() {
        let fake = Fake::new().on(
            Method::Post,
            "/",
            200,
            r#"{"data":{"Page":{"media":[{"format":"MOVIE","seasonYear":2026,"title":{"english":null,"romaji":"R"},
               "coverImage":{"large":"https://s4.anilist.co/c.jpg"},"averageScore":81}]}}}"#,
        );
        let list = anilist(&fake, AniList::Trending, "FALL", 2026).unwrap();
        assert_eq!(list[0].title, "R");
        assert_eq!(list[0].kind, MediaType::Movie);
        assert_eq!(list[0].rating, 8.1);
        assert_eq!(anime_season(12, 2026), ("WINTER", 2027));
    }

    #[test]
    fn trakt_anticipated_keeps_ids_for_matching() {
        let fake = Fake::new().on(
            Method::Get,
            "/shows/anticipated",
            200,
            r#"[{"list_count":5,"show":{"title":"S","year":2027,"ids":{"tmdb":11,"tvdb":22}}}]"#,
        );
        let list = trakt_anticipated(&fake, "client", MediaType::Tv).unwrap();
        assert_eq!((list[0].tmdb, list[0].tvdb), (11, 22));
        assert_eq!(list[0].year, "2027");
    }
}
