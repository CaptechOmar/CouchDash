//! Seerr (Overseerr/Jellyseerr API, `/api/v1`): discovery, search, requests and issues.
use super::api::{ApiResult, f, get_json, i, list, query_escape, s, send_json};
use crate::core::{
    config::ServiceConfig,
    http::{KeyAuth, Method, Transport},
};
use serde_json::{Value, json};

const NAME: &str = "Seerr";

fn get(t: &dyn Transport, c: &ServiceConfig, path: &str) -> ApiResult<Value> {
    get_json(t, c, &format!("/api/v1{path}"), KeyAuth::Header, NAME)
}

fn send(
    t: &dyn Transport,
    c: &ServiceConfig,
    method: Method,
    path: &str,
    body: Option<&Value>,
) -> ApiResult<Value> {
    send_json(
        t,
        c,
        method,
        &format!("/api/v1{path}"),
        KeyAuth::Header,
        body,
        NAME,
    )
}

/// TMDB poster URL for a `posterPath` such as `/abc.jpg`.
pub fn poster_url(path: &str) -> Option<String> {
    (path.starts_with('/') && path.len() > 1 && !path.contains(".."))
        .then(|| format!("https://image.tmdb.org/t/p/w300{path}"))
}

/// TMDB backdrop URL (780 px wide) for a `backdropPath`.
pub fn backdrop_url(path: &str) -> Option<String> {
    (path.starts_with('/') && path.len() > 1 && !path.contains(".."))
        .then(|| format!("https://image.tmdb.org/t/p/w780{path}"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaType {
    Movie,
    Tv,
}

impl MediaType {
    pub fn key(self) -> &'static str {
        match self {
            Self::Movie => "movie",
            Self::Tv => "tv",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "movie" => Some(Self::Movie),
            "tv" => Some(Self::Tv),
            _ => None,
        }
    }
}

/// Availability as Seerr reports it (`mediaInfo.status`).
pub fn availability_label(status: i64) -> &'static str {
    match status {
        2 => "Requested",
        3 => "Processing",
        4 => "Partly available",
        5 => "Available",
        6 => "Blocklisted",
        7 => "Deleted",
        _ => "",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Media {
    pub tmdb_id: i64,
    pub kind: MediaType,
    pub title: String,
    pub year: String,
    pub overview: String,
    pub poster: Option<String>,
    pub status: i64,
    pub rating: f64,
    /// Age rating in the chosen country, when it has been looked up (empty otherwise).
    pub certification: String,
    pub backdrop: Option<String>,
}

fn parse_media(v: &Value, kind: Option<MediaType>) -> Option<Media> {
    let kind = kind.or_else(|| MediaType::parse(&s(v, "mediaType")))?;
    let title = match kind {
        MediaType::Movie => s(v, "title"),
        MediaType::Tv => s(v, "name"),
    };
    let date = match kind {
        MediaType::Movie => s(v, "releaseDate"),
        MediaType::Tv => s(v, "firstAirDate"),
    };
    Some(Media {
        tmdb_id: i(v, "id"),
        kind,
        title,
        year: date.chars().take(4).collect(),
        overview: s(v, "overview"),
        poster: poster_url(&s(v, "posterPath")),
        status: v
            .pointer("/mediaInfo/status")
            .and_then(Value::as_i64)
            .unwrap_or(0),
        rating: v.get("voteAverage").and_then(Value::as_f64).unwrap_or(0.),
        certification: String::new(),
        backdrop: backdrop_url(&s(v, "backdropPath")),
    })
}

fn results(json: &Value, kind: Option<MediaType>) -> Vec<Media> {
    list(json.get("results").unwrap_or(&Value::Null))
        .iter()
        .filter_map(|v| parse_media(v, kind))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Trending,
    PopularMovies,
    UpcomingMovies,
    PopularTv,
    UpcomingTv,
}

impl Row {
    pub const ALL: [Self; 5] = [
        Self::Trending,
        Self::PopularMovies,
        Self::PopularTv,
        Self::UpcomingMovies,
        Self::UpcomingTv,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Trending => "Trending",
            Self::PopularMovies => "Popular movies",
            Self::UpcomingMovies => "Upcoming movies",
            Self::PopularTv => "Popular series",
            Self::UpcomingTv => "Upcoming series",
        }
    }

    fn path(self) -> (&'static str, Option<MediaType>) {
        match self {
            Self::Trending => ("/discover/trending", None),
            Self::PopularMovies => ("/discover/movies", Some(MediaType::Movie)),
            Self::UpcomingMovies => ("/discover/movies/upcoming", Some(MediaType::Movie)),
            Self::PopularTv => ("/discover/tv", Some(MediaType::Tv)),
            Self::UpcomingTv => ("/discover/tv/upcoming", Some(MediaType::Tv)),
        }
    }
}

pub fn discover(t: &dyn Transport, c: &ServiceConfig, row: Row) -> ApiResult<Vec<Media>> {
    let (path, kind) = row.path();
    let json = get(t, c, &format!("{path}?page=1"))?;
    Ok(results(&json, kind))
}

/// One section of Seerr's Discover page, in the order and with the on/off state the signed-in
/// user's server has set (`/settings/discover`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    RecentlyAdded,
    RecentRequests,
    Watchlist,
    Trending,
    PopularMovies,
    MovieGenres,
    UpcomingMovies,
    Studios,
    PopularTv,
    TvGenres,
    UpcomingTv,
    Networks,
}

impl Section {
    /// Seerr's own order, used when the server's settings cannot be read.
    pub const DEFAULT: [Self; 12] = [
        Self::RecentlyAdded,
        Self::RecentRequests,
        Self::Watchlist,
        Self::Trending,
        Self::PopularMovies,
        Self::MovieGenres,
        Self::UpcomingMovies,
        Self::Studios,
        Self::PopularTv,
        Self::TvGenres,
        Self::UpcomingTv,
        Self::Networks,
    ];

    /// The discover path behind a row of titles, for its "See More" card.
    pub fn more_path(self) -> Option<&'static str> {
        Some(match self {
            Self::Trending => "/discover/trending",
            Self::PopularMovies => "/discover/movies",
            Self::UpcomingMovies => "/discover/movies/upcoming",
            Self::PopularTv => "/discover/tv",
            Self::UpcomingTv => "/discover/tv/upcoming",
            Self::Watchlist => "/discover/watchlist",
            _ => return None,
        })
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::RecentlyAdded => "Recently Added",
            Self::RecentRequests => "Recent Requests",
            Self::Watchlist => "Your Watchlist",
            Self::Trending => "Trending",
            Self::PopularMovies => "Popular Movies",
            Self::MovieGenres => "Movie Genres",
            Self::UpcomingMovies => "Upcoming Movies",
            Self::Studios => "Studios",
            Self::PopularTv => "Popular Series",
            Self::TvGenres => "Series Genres",
            Self::UpcomingTv => "Upcoming Series",
            Self::Networks => "Networks",
        }
    }

    fn from_type(n: i64) -> Option<Self> {
        Some(match n {
            1 => Self::RecentlyAdded,
            2 => Self::RecentRequests,
            3 => Self::Watchlist,
            4 => Self::Trending,
            5 => Self::PopularMovies,
            6 => Self::MovieGenres,
            7 => Self::UpcomingMovies,
            8 => Self::Studios,
            9 => Self::PopularTv,
            10 => Self::TvGenres,
            11 => Self::UpcomingTv,
            12 => Self::Networks,
            _ => return None,
        })
    }
}

/// The enabled built-in sections, in the server's order. Custom sliders are left out.
pub fn sections(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<Vec<Section>> {
    let json = get(t, c, "/settings/discover")?;
    let mut found: Vec<(i64, Section)> = list(&json)
        .iter()
        .filter(|v| v.get("enabled").and_then(Value::as_bool).unwrap_or(true))
        .filter_map(|v| Some((i(v, "order"), Section::from_type(i(v, "type"))?)))
        .collect();
    found.sort_by_key(|(order, _)| *order);
    Ok(found.into_iter().map(|(_, section)| section).collect())
}

/// The newest titles in the library, with their details filled in.
pub fn recently_added(t: &dyn Transport, c: &ServiceConfig, take: usize) -> ApiResult<Vec<Media>> {
    let json = get(
        t,
        c,
        &format!("/media?filter=allavailable&take={take}&skip=0&sort=mediaAdded"),
    )?;
    Ok(list(json.get("results").unwrap_or(&Value::Null))
        .iter()
        .filter_map(|v| {
            let kind = MediaType::parse(&s(v, "mediaType"))?;
            let mut media = details(t, c, kind, i(v, "tmdbId")).ok()?.media;
            media.status = i(v, "status").max(media.status);
            Some(media)
        })
        .collect())
}

/// The signed-in user's watchlist as titles (the newest `take`).
pub fn watchlist_media(t: &dyn Transport, c: &ServiceConfig, take: usize) -> ApiResult<Vec<Media>> {
    Ok(watchlist(t, c)?
        .into_iter()
        .take(take)
        .filter_map(|(kind, id)| details(t, c, kind, id).ok().map(|d| d.media))
        .collect())
}

/// A genre card: its name and one backdrop from a title in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Genre {
    pub id: i64,
    pub name: String,
    pub image: Option<String>,
}

/// Genres with the backdrops Seerr shows on its cards. If Seerr's slider is unavailable, the
/// plain genre list is used and the cards have no picture.
pub fn genres(t: &dyn Transport, c: &ServiceConfig, kind: MediaType) -> ApiResult<Vec<Genre>> {
    let slider = get(t, c, &format!("/discover/genreslider/{}", kind.key()));
    let json = match slider {
        Ok(json) if !list(&json).is_empty() => json,
        _ => get(t, c, &format!("/genres/{}", kind.key()))?,
    };
    Ok(list(&json)
        .iter()
        .map(|g| Genre {
            id: i(g, "id"),
            name: s(g, "name"),
            image: g
                .get("backdrops")
                .map(list)
                .and_then(|b| b.first())
                .and_then(Value::as_str)
                .and_then(backdrop_url),
        })
        .filter(|g| g.id > 0 && !g.name.is_empty())
        .collect())
}

/// The logo URL of each studio (`studios` true) or network in the lists above, in order; `None`
/// where Seerr has none or does not answer.
pub fn logos(
    t: &dyn Transport,
    c: &ServiceConfig,
    studios: bool,
) -> ApiResult<Vec<Option<String>>> {
    let ids: Vec<i64> = if studios {
        STUDIOS.iter().map(|s| s.0).collect()
    } else {
        NETWORKS.iter().map(|s| s.0).collect()
    };
    let mut out = Vec::new();
    for id in ids {
        let path = if studios {
            format!("/discover/movies/studio/{id}")
        } else {
            format!("/discover/tv/network/{id}")
        };
        let logo = get(t, c, &path).ok().and_then(|json| {
            let owner = json.get(if studios { "studio" } else { "network" })?;
            poster_url(&s(owner, "logoPath"))
        });
        out.push(logo);
    }
    if out.iter().all(Option::is_none) {
        return Err("Seerr sent no logos".into());
    }
    Ok(out)
}

/// Film studios Seerr offers, as TMDB company ids.
pub const STUDIOS: &[(i64, &str)] = &[
    (2, "Walt Disney Pictures"),
    (3, "Pixar"),
    (420, "Marvel Studios"),
    (1, "Lucasfilm"),
    (9993, "DC Entertainment"),
    (127_928, "20th Century Studios"),
    (34, "Sony Pictures"),
    (174, "Warner Bros. Pictures"),
    (33, "Universal Pictures"),
    (4, "Paramount"),
    (521, "DreamWorks Animation"),
    (41_077, "A24"),
    (1632, "Lionsgate"),
    (3172, "Blumhouse"),
    (923, "Legendary Pictures"),
    (21, "Metro-Goldwyn-Mayer"),
    (10_342, "Studio Ghibli"),
];

/// Networks Seerr offers, as TMDB network ids.
pub const NETWORKS: &[(i64, &str)] = &[
    (213, "Netflix"),
    (2739, "Disney+"),
    (1024, "Prime Video"),
    (2552, "Apple TV+"),
    (49, "HBO"),
    (453, "Hulu"),
    (4330, "Paramount+"),
    (3353, "Peacock"),
    (67, "Showtime"),
    (174, "AMC"),
    (6, "NBC"),
    (16, "CBS"),
    (2, "ABC"),
    (19, "FOX"),
    (71, "The CW"),
    (88, "FX"),
    (56, "Cartoon Network"),
    (13, "Nickelodeon"),
    (80, "Adult Swim"),
    (47, "Comedy Central"),
    (54, "Disney Channel"),
    (318, "Starz"),
    (1112, "Crunchyroll"),
    (64, "Discovery"),
    (4, "BBC One"),
];

/// Titles from any Seerr discover path (a genre, studio or network), first page.
pub fn browse(t: &dyn Transport, c: &ServiceConfig, path: &str) -> ApiResult<Vec<Media>> {
    browse_page(t, c, path, 1)
}

/// Page `page` (from 1) of a discover path. A collection is a single list and has no more pages.
pub fn browse_page(
    t: &dyn Transport,
    c: &ServiceConfig,
    path: &str,
    page: u32,
) -> ApiResult<Vec<Media>> {
    if path.starts_with("/collection") && page > 1 {
        return Ok(Vec::new());
    }
    if path == "/discover/watchlist" {
        // The watchlist names its titles but has no artwork: each one is read for it.
        let json = get(t, c, &format!("{path}?page={page}"))?;
        return Ok(list(json.get("results").unwrap_or(&Value::Null))
            .iter()
            .filter_map(|v| {
                let kind = MediaType::parse(&s(v, "mediaType"))?;
                details(t, c, kind, i(v, "tmdbId")).ok().map(|d| d.media)
            })
            .collect());
    }
    let query = if path.starts_with("/collection") {
        String::new()
    } else {
        format!("?page={page}")
    };
    let json = get(t, c, &format!("{path}{query}"))?;
    // A collection lists its films under `parts`.
    let json = match json.get("parts") {
        Some(parts) => json!({ "results": parts }),
        None => json,
    };
    let kind = (path.starts_with("/discover/movies") || path.starts_with("/collection"))
        .then_some(MediaType::Movie)
        .or_else(|| path.starts_with("/discover/tv").then_some(MediaType::Tv));
    Ok(results(&json, kind))
}

pub fn search(t: &dyn Transport, c: &ServiceConfig, query: &str) -> ApiResult<Vec<Media>> {
    let json = get(
        t,
        c,
        &format!("/search?query={}&page=1", query_escape(query)),
    )?;
    Ok(results(&json, None))
}

#[derive(Clone, Debug, PartialEq)]
pub struct SeasonInfo {
    pub number: i64,
    pub name: String,
    pub episodes: i64,
    /// First air date of the season ("" when unknown).
    pub aired: String,
    /// Availability or request status for this season (0 when nothing is known).
    pub status: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Details {
    pub media: Media,
    pub seasons: Vec<SeasonInfo>,
    pub genres: Vec<String>,
    pub runtime: i64,
    pub tagline: String,
    /// Age ratings by country (TMDB's, passed through by Seerr).
    pub certifications: Vec<(String, String)>,
    /// Series only: the TVDB id Sonarr needs (0 when unknown).
    pub tvdb_id: i64,
    /// TMDB's status text ("Released", "Returning Series", ...).
    pub status_text: String,
    /// Release date (films) or first air date (series), as TMDB writes it.
    pub date: String,
    pub revenue: i64,
    pub budget: i64,
    pub language: String,
    pub countries: Vec<String>,
    /// ISO 3166-1 codes of the production countries, in the same order.
    pub country_codes: Vec<String>,
    pub studios: Vec<String>,
    pub networks: Vec<String>,
    pub keywords: Vec<String>,
    /// Key people with what they did: ("Name", "Director, Screenplay").
    pub crew: Vec<(String, String)>,
    pub cast: Vec<Person>,
    /// A YouTube trailer key, when TMDB has one.
    pub trailer: Option<String>,
    /// The collection a film belongs to: (TMDB id, name).
    pub collection: Option<(i64, String)>,
    /// Whether the signed-in user has it on their watchlist, as Seerr says on the title itself.
    pub on_watchlist: Option<bool>,
    /// The title's id in the Jellyfin library, when it is in it.
    pub jellyfin_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub id: i64,
    pub name: String,
    pub role: String,
    pub photo: Option<String>,
}

const CREW_JOBS: [&str; 9] = [
    "Director",
    "Screenplay",
    "Writer",
    "Story",
    "Characters",
    "Editor",
    "Producer",
    "Executive Producer",
    "Original Music Composer",
];

fn names(v: &Value, key: &str, field: &str) -> Vec<String> {
    list(v.get(key).unwrap_or(&Value::Null))
        .iter()
        .map(|x| s(x, field))
        .filter(|n| !n.is_empty())
        .collect()
}

/// The people worth naming, each once with every job they did, in the order of [`CREW_JOBS`].
fn key_crew(json: &Value) -> Vec<(String, String)> {
    let mut out: Vec<(usize, String, Vec<String>)> = Vec::new();
    for name in names(json, "createdBy", "name") {
        out.push((0, name, vec!["Creator".into()]));
    }
    for p in list(json.pointer("/credits/crew").unwrap_or(&Value::Null)) {
        let (job, name) = (s(p, "job"), s(p, "name"));
        let Some(rank) = CREW_JOBS.iter().position(|j| *j == job) else {
            continue;
        };
        match out.iter_mut().find(|e| e.1 == name) {
            Some(e) => {
                e.0 = e.0.min(rank + 1);
                if !e.2.contains(&job) {
                    e.2.push(job);
                }
            }
            None => out.push((rank + 1, name, vec![job])),
        }
    }
    out.sort_by_key(|e| e.0);
    out.into_iter()
        .take(6)
        .map(|(_, n, jobs)| (n, jobs.join(", ")))
        .collect()
}

fn people(json: &Value) -> Vec<Person> {
    list(json.pointer("/credits/cast").unwrap_or(&Value::Null))
        .iter()
        .take(20)
        .map(|p| Person {
            id: i(p, "id"),
            name: s(p, "name"),
            role: s(p, "character"),
            photo: poster_url(&s(p, "profilePath")),
        })
        .collect()
}

/// Who a person is, with everything they appear in.
#[derive(Clone, Debug, PartialEq)]
pub struct PersonPage {
    pub id: i64,
    pub name: String,
    pub photo: Option<String>,
    pub born: String,
    pub birthplace: String,
    pub also_known_as: Vec<String>,
    pub biography: String,
    pub appearances: Vec<Media>,
    /// The character played in each of `appearances`, in the same order (empty when unknown).
    pub roles: Vec<String>,
}

/// A person's details and their films and shows, most popular first.
pub fn person(t: &dyn Transport, c: &ServiceConfig, id: i64) -> ApiResult<PersonPage> {
    let json = get(t, c, &format!("/person/{id}"))?;
    // The credits are a nice extra: a failure still leaves the page worth showing.
    let credits = get(t, c, &format!("/person/{id}/combined_credits")).unwrap_or(Value::Null);
    let mut appearances: Vec<Media> = Vec::new();
    let mut roles: Vec<String> = Vec::new();
    let mut seen = Vec::new();
    let mut cast: Vec<&Value> = list(credits.get("cast").unwrap_or(&Value::Null))
        .iter()
        .collect();
    cast.sort_by(|a, b| f(b, "popularity").total_cmp(&f(a, "popularity")));
    for entry in cast {
        let Some(media) = parse_media(entry, None) else {
            continue;
        };
        if seen.contains(&(media.kind, media.tmdb_id)) {
            continue;
        }
        seen.push((media.kind, media.tmdb_id));
        roles.push(s(entry, "character"));
        appearances.push(media);
    }
    Ok(PersonPage {
        id,
        name: s(&json, "name"),
        photo: poster_url(&s(&json, "profilePath")),
        born: s(&json, "birthday"),
        birthplace: s(&json, "placeOfBirth"),
        also_known_as: list(json.get("alsoKnownAs").unwrap_or(&Value::Null))
            .iter()
            .filter_map(|n| n.as_str().map(str::to_owned))
            .collect(),
        biography: s(&json, "biography"),
        appearances,
        roles,
    })
}

/// More like this (`similar` false) or similar titles (`similar` true).
pub fn related(
    t: &dyn Transport,
    c: &ServiceConfig,
    kind: MediaType,
    tmdb_id: i64,
    similar: bool,
) -> ApiResult<Vec<Media>> {
    let what = if similar {
        "similar"
    } else {
        "recommendations"
    };
    let json = get(t, c, &format!("/{}/{tmdb_id}/{what}", kind.key()))?;
    Ok(results(&json, Some(kind)))
}

pub fn details(
    t: &dyn Transport,
    c: &ServiceConfig,
    kind: MediaType,
    tmdb_id: i64,
) -> ApiResult<Details> {
    let json = get(t, c, &format!("/{}/{tmdb_id}", kind.key()))?;
    let media = parse_media(&json, Some(kind)).ok_or("Seerr sent an unknown item")?;
    let season_status = |n: i64| {
        list(json.pointer("/mediaInfo/seasons").unwrap_or(&Value::Null))
            .iter()
            .find(|s| i(s, "seasonNumber") == n)
            .map_or(0, |s| i(s, "status"))
    };
    Ok(Details {
        seasons: list(json.get("seasons").unwrap_or(&Value::Null))
            .iter()
            .map(|season| SeasonInfo {
                number: i(season, "seasonNumber"),
                name: s(season, "name"),
                episodes: i(season, "episodeCount"),
                aired: s(season, "airDate"),
                status: season_status(i(season, "seasonNumber")),
            })
            .filter(|season| season.number > 0)
            .collect(),
        genres: list(json.get("genres").unwrap_or(&Value::Null))
            .iter()
            .map(|g| s(g, "name"))
            .collect(),
        runtime: i(&json, "runtime"),
        tagline: s(&json, "tagline"),
        tvdb_id: json
            .pointer("/externalIds/tvdbId")
            .and_then(Value::as_i64)
            .unwrap_or(0),
        certifications: super::discover::certifications(
            json.pointer("/releases/results")
                .or_else(|| json.pointer("/contentRatings/results"))
                .unwrap_or(&Value::Null),
        ),
        status_text: s(&json, "status"),
        date: match kind {
            MediaType::Movie => s(&json, "releaseDate"),
            MediaType::Tv => s(&json, "firstAirDate"),
        },
        revenue: i(&json, "revenue"),
        budget: i(&json, "budget"),
        language: {
            let code = s(&json, "originalLanguage");
            list(json.get("spokenLanguages").unwrap_or(&Value::Null))
                .iter()
                .find(|l| s(l, "iso_639_1") == code)
                .map(|l| s(l, "englishName"))
                .filter(|n| !n.is_empty())
                .unwrap_or(code)
        },
        countries: names(&json, "productionCountries", "name"),
        country_codes: names(&json, "productionCountries", "iso_3166_1"),
        studios: names(&json, "productionCompanies", "name"),
        networks: names(&json, "networks", "name"),
        keywords: list(json.pointer("/keywords").unwrap_or(&Value::Null))
            .iter()
            .chain(list(
                json.pointer("/keywords/results").unwrap_or(&Value::Null),
            ))
            .map(|k| s(k, "name"))
            .filter(|n| !n.is_empty())
            .collect(),
        on_watchlist: json.get("onUserWatchlist").and_then(Value::as_bool),
        jellyfin_id: json
            .pointer("/mediaInfo/jellyfinMediaId")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        collection: json
            .get("collection")
            .filter(|v| i(v, "id") > 0)
            .map(|v| (i(v, "id"), s(v, "name"))),
        crew: key_crew(&json),
        cast: people(&json),
        trailer: list(json.pointer("/relatedVideos").unwrap_or(&Value::Null))
            .iter()
            .find(|v| s(v, "type") == "Trailer" && s(v, "site") == "YouTube")
            .map(|v| s(v, "key"))
            .filter(|k| !k.is_empty()),
        media,
    })
}

/// What Seerr lets the user choose when requesting: where the title will be added.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct RequestOptions {
    pub server_id: i64,
    pub server_name: String,
    pub profiles: Vec<(i64, String)>,
    pub folders: Vec<String>,
    pub default_profile: i64,
    pub default_folder: String,
}

/// The choices a request offers, from the default Radarr (films) or Sonarr (series) server.
/// Seerr only shares these with users allowed to make advanced requests: an error means "just
/// request it".
pub fn request_options(
    t: &dyn Transport,
    c: &ServiceConfig,
    kind: MediaType,
) -> ApiResult<RequestOptions> {
    let service = match kind {
        MediaType::Movie => "radarr",
        MediaType::Tv => "sonarr",
    };
    let servers = get(t, c, &format!("/service/{service}"))?;
    let all = list(&servers);
    let server = all
        .iter()
        .find(|v| {
            v.get("isDefault").and_then(Value::as_bool) == Some(true)
                && v.get("is4k").and_then(Value::as_bool) != Some(true)
        })
        .or_else(|| all.first())
        .ok_or("No server to request from")?;
    let id = i(server, "id");
    let detail = get(t, c, &format!("/service/{service}/{id}"))?;
    Ok(RequestOptions {
        server_id: id,
        server_name: s(server, "name"),
        profiles: list(detail.get("profiles").unwrap_or(&Value::Null))
            .iter()
            .map(|p| (i(p, "id"), s(p, "name")))
            .collect(),
        folders: list(detail.get("rootFolders").unwrap_or(&Value::Null))
            .iter()
            .map(|f| s(f, "path"))
            .filter(|p| !p.is_empty())
            .collect(),
        default_profile: i(server, "activeProfileId"),
        default_folder: s(server, "activeDirectory"),
    })
}

/// `seasons` is ignored for movies; an empty list requests every season of a series.
pub fn request(
    t: &dyn Transport,
    c: &ServiceConfig,
    kind: MediaType,
    tmdb_id: i64,
    seasons: &[i64],
) -> ApiResult<()> {
    request_with(t, c, kind, tmdb_id, seasons, None)
}

/// Like [`request`], optionally into a chosen quality profile and root folder.
pub fn request_with(
    t: &dyn Transport,
    c: &ServiceConfig,
    kind: MediaType,
    tmdb_id: i64,
    seasons: &[i64],
    choice: Option<(&RequestOptions, i64, &str)>,
) -> ApiResult<()> {
    let mut body = json!({ "mediaType": kind.key(), "mediaId": tmdb_id });
    if kind == MediaType::Tv {
        body["seasons"] = if seasons.is_empty() {
            json!("all")
        } else {
            json!(seasons)
        };
    }
    if let Some((o, profile, folder)) = choice {
        body["serverId"] = json!(o.server_id);
        body["profileId"] = json!(profile);
        if !folder.is_empty() {
            body["rootFolder"] = json!(folder);
        }
    }
    send(t, c, Method::Post, "/request", Some(&body)).map(|_| ())
}

/// What the dashboard's featured card shows beyond what the lists carry.
#[derive(Clone, Debug, PartialEq)]
pub struct HeroInfo {
    pub kind: MediaType,
    pub tmdb: i64,
    pub genres: Vec<String>,
    /// Minutes: the film, or one episode (0 when unknown).
    pub runtime: i64,
    /// Rotten Tomatoes critics score, when Seerr could get one.
    pub rotten: Option<i64>,
    /// Availability: 2 requested, 3 processing, 4 partly available, 5 available.
    pub status: i64,
    /// Each request on the title: (status as in [`Request`], who asked).
    pub requests: Vec<(i64, String)>,
}

pub fn hero_info(
    t: &dyn Transport,
    c: &ServiceConfig,
    kind: MediaType,
    tmdb: i64,
) -> ApiResult<HeroInfo> {
    let json = get(t, c, &format!("/{}/{tmdb}", kind.key()))?;
    let runtime = match kind {
        MediaType::Movie => i(&json, "runtime"),
        MediaType::Tv => json
            .get("episodeRunTime")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(Value::as_i64)
            .unwrap_or(0),
    };
    let ratings = match kind {
        MediaType::Movie => format!("/movie/{tmdb}/ratingscombined"),
        MediaType::Tv => format!("/tv/{tmdb}/ratings"),
    };
    let rotten = get(t, c, &ratings).ok().and_then(|r| {
        r.pointer("/rt/criticsScore")
            .or_else(|| r.get("criticsScore"))
            .and_then(Value::as_i64)
    });
    Ok(HeroInfo {
        kind,
        tmdb,
        genres: list(json.get("genres").unwrap_or(&Value::Null))
            .iter()
            .map(|g| s(g, "name"))
            .collect(),
        runtime,
        rotten,
        status: json
            .pointer("/mediaInfo/status")
            .and_then(Value::as_i64)
            .unwrap_or(0),
        requests: list(json.pointer("/mediaInfo/requests").unwrap_or(&Value::Null))
            .iter()
            .map(|r| {
                let who = r
                    .pointer("/requestedBy/displayName")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                (i(r, "status"), who)
            })
            .collect(),
    })
}

/// One episode of a season, as Seerr lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Episode {
    pub number: i64,
    pub name: String,
    /// "YYYY-MM-DD", empty when unknown.
    pub aired: String,
    pub overview: String,
}

pub fn season_episodes(
    t: &dyn Transport,
    c: &ServiceConfig,
    tmdb: i64,
    season: i64,
) -> ApiResult<Vec<Episode>> {
    let json = get(t, c, &format!("/tv/{tmdb}/season/{season}"))?;
    Ok(list(json.get("episodes").unwrap_or(&Value::Null))
        .iter()
        .map(|e| Episode {
            number: i(e, "episodeNumber"),
            name: s(e, "name"),
            aired: s(e, "airDate"),
            overview: s(e, "overview"),
        })
        .collect())
}

/// Critics' and audience scores from Rotten Tomatoes, as far as Seerr could get them.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Ratings {
    pub critics: Option<i64>,
    pub audience: Option<i64>,
    /// The IMDb rating out of 10, when Seerr could get one.
    pub imdb: Option<f64>,
}

pub fn ratings(
    t: &dyn Transport,
    c: &ServiceConfig,
    kind: MediaType,
    tmdb: i64,
) -> ApiResult<Ratings> {
    let path = match kind {
        MediaType::Movie => format!("/movie/{tmdb}/ratingscombined"),
        MediaType::Tv => format!("/tv/{tmdb}/ratings"),
    };
    let json = get(t, c, &path)?;
    let score = |key: &str| {
        json.pointer(&format!("/rt/{key}"))
            .or_else(|| json.get(key))
            .and_then(Value::as_i64)
    };
    Ok(Ratings {
        critics: score("criticsScore"),
        audience: score("audienceScore"),
        imdb: json
            .pointer("/imdb/criticsScore")
            .and_then(Value::as_f64)
            .filter(|v| *v > 0.),
    })
}

/// The signed-in user's Seerr watchlist (the first few pages).
pub fn watchlist(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<Vec<(MediaType, i64)>> {
    let mut out = Vec::new();
    for page in 1..=5 {
        let json = get(t, c, &format!("/discover/watchlist?page={page}"))?;
        for v in list(json.get("results").unwrap_or(&Value::Null)) {
            if let Some(kind) = MediaType::parse(&s(v, "mediaType")) {
                out.push((kind, i(v, "tmdbId")));
            }
        }
        if page >= i(&json, "totalPages") {
            break;
        }
    }
    Ok(out)
}

pub fn watchlist_add(
    t: &dyn Transport,
    c: &ServiceConfig,
    kind: MediaType,
    tmdb: i64,
    title: &str,
) -> ApiResult<()> {
    let body = json!({ "tmdbId": tmdb, "mediaType": kind.key(), "title": title });
    // 409 means it is already there, which is what was asked for.
    tolerate(
        send(t, c, Method::Post, "/watchlist", Some(&body)),
        "HTTP 409",
    )
}

/// Success, or an error that only says nothing needed doing.
fn tolerate(result: ApiResult<Value>, harmless: &str) -> ApiResult<()> {
    match result {
        Err(e) if e.contains(harmless) => Ok(()),
        other => other.map(|_| ()),
    }
}

/// Seerr needs the media type in the query as well as the id.
pub fn watchlist_remove(
    t: &dyn Transport,
    c: &ServiceConfig,
    kind: MediaType,
    tmdb: i64,
) -> ApiResult<()> {
    let path = format!("/watchlist/{tmdb}?mediaType={}", kind.key());
    // 404 means it is not there any more, which is what was asked for.
    tolerate(send(t, c, Method::Delete, &path, None), "not found here")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    Pending,
    All,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub id: i64,
    /// 1 pending approval, 2 approved, 3 declined, 4 failed, 5 completed.
    pub status: i64,
    pub kind: MediaType,
    pub tmdb_id: i64,
    pub media_status: i64,
    pub requested_by: String,
    pub created: String,
    pub seasons: Vec<i64>,
    /// Filled from the details endpoint (the request list has no titles).
    pub title: String,
    pub poster: Option<String>,
    /// Release year, wide art and the requester's picture (a TMDB/Gravatar URL, or a path on
    /// Seerr itself such as `/avatarproxy/...`), for the dashboard's recent requests.
    pub year: String,
    pub backdrop: Option<String>,
    pub avatar: Option<String>,
    /// How much of the download is done (0 to 1), when Radarr or Sonarr reports one.
    pub progress: Option<f32>,
}

/// How a request reads on the dashboard: a short label and a tone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Available,
    Processing,
    Pending,
    Declined,
}

impl Request {
    /// The request's state in one word: finished, still being fetched, waiting for approval, or
    /// refused.
    pub fn outcome(&self) -> (Outcome, &'static str) {
        match (self.status, self.media_status) {
            (3, _) => (Outcome::Declined, "Declined"),
            (4, _) => (Outcome::Declined, "Failed"),
            (_, 5) | (5, _) => (Outcome::Available, "Available"),
            (_, 4) => (Outcome::Available, "Partly available"),
            (1, _) => (Outcome::Pending, "Pending"),
            _ => (Outcome::Processing, "Processing"),
        }
    }

    pub fn status_label(&self) -> &'static str {
        match self.status {
            1 => "Pending approval",
            2 => "Approved",
            3 => "Declined",
            4 => "Failed",
            5 => "Completed",
            _ => "Unknown",
        }
    }
}

/// Requests, newest first, with titles and posters filled in.
pub fn requests(t: &dyn Transport, c: &ServiceConfig, filter: Filter) -> ApiResult<Vec<Request>> {
    requests_taking(t, c, filter, 40)
}

/// The newest `take` requests of any state, for the dashboard.
pub fn recent_requests(
    t: &dyn Transport,
    c: &ServiceConfig,
    take: usize,
) -> ApiResult<Vec<Request>> {
    requests_taking(t, c, Filter::All, take)
}

fn requests_taking(
    t: &dyn Transport,
    c: &ServiceConfig,
    filter: Filter,
    take: usize,
) -> ApiResult<Vec<Request>> {
    let filter = match filter {
        Filter::Pending => "pending",
        Filter::All => "all",
    };
    let json = get(
        t,
        c,
        &format!("/request?take={take}&skip=0&filter={filter}&sort=added"),
    )?;
    let mut out: Vec<Request> = list(json.get("results").unwrap_or(&Value::Null))
        .iter()
        .filter_map(|r| {
            let media = r.get("media")?;
            Some(Request {
                id: i(r, "id"),
                status: i(r, "status"),
                kind: MediaType::parse(&s(r, "type"))
                    .or_else(|| MediaType::parse(&s(media, "mediaType")))?,
                tmdb_id: i(media, "tmdbId"),
                media_status: i(media, "status"),
                requested_by: r
                    .pointer("/requestedBy/displayName")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                created: s(r, "createdAt"),
                seasons: list(r.get("seasons").unwrap_or(&Value::Null))
                    .iter()
                    .map(|s| i(s, "seasonNumber"))
                    .collect(),
                title: String::new(),
                poster: None,
                year: String::new(),
                backdrop: None,
                avatar: r
                    .pointer("/requestedBy/avatar")
                    .and_then(Value::as_str)
                    .filter(|a| !a.is_empty())
                    .map(str::to_owned),
                progress: download_progress(media),
            })
        })
        .collect();
    for request in &mut out {
        if let Ok(d) = details(t, c, request.kind, request.tmdb_id) {
            request.title = d.media.title;
            request.poster = d.media.poster;
            request.year = d.media.year;
            request.backdrop = d.media.backdrop;
        } else {
            request.title = format!("TMDB {}", request.tmdb_id);
        }
    }
    Ok(out)
}

/// The share of a title's download that is finished, from the queue entries Seerr attaches to
/// its media (a series can have several, one per episode being fetched).
fn download_progress(media: &Value) -> Option<f32> {
    let queue = list(media.get("downloadStatus")?);
    let size: f64 = queue.iter().map(|d| f(d, "size")).sum();
    let left: f64 = queue.iter().map(|d| f(d, "sizeLeft")).sum();
    (size > 0.).then(|| (1. - left / size).clamp(0., 1.) as f32)
}

pub fn approve(t: &dyn Transport, c: &ServiceConfig, id: i64) -> ApiResult<()> {
    send(t, c, Method::Post, &format!("/request/{id}/approve"), None).map(|_| ())
}

pub fn decline(t: &dyn Transport, c: &ServiceConfig, id: i64) -> ApiResult<()> {
    send(t, c, Method::Post, &format!("/request/{id}/decline"), None).map(|_| ())
}

pub fn delete_request(t: &dyn Transport, c: &ServiceConfig, id: i64) -> ApiResult<()> {
    send(t, c, Method::Delete, &format!("/request/{id}"), None).map(|_| ())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counts {
    pub pending: i64,
    pub approved: i64,
    pub processing: i64,
    pub available: i64,
    pub total: i64,
}

pub fn counts(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<Counts> {
    let json = get(t, c, "/request/count")?;
    Ok(Counts {
        pending: i(&json, "pending"),
        approved: i(&json, "approved"),
        processing: i(&json, "processing"),
        available: i(&json, "available"),
        total: i(&json, "total"),
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub id: i64,
    pub kind: String,
    pub open: bool,
    pub title: String,
    pub poster: Option<String>,
    pub reporter: String,
    pub message: String,
    pub created: String,
}

pub fn issues(t: &dyn Transport, c: &ServiceConfig) -> ApiResult<Vec<Issue>> {
    let json = get(t, c, "/issue?take=30&skip=0&sort=added&filter=open")?;
    let mut out = Vec::new();
    for v in list(json.get("results").unwrap_or(&Value::Null)) {
        let media = v.get("media").unwrap_or(&Value::Null);
        let kind = MediaType::parse(&s(media, "mediaType")).unwrap_or(MediaType::Movie);
        let tmdb = i(media, "tmdbId");
        let (title, poster) = match details(t, c, kind, tmdb) {
            Ok(d) => (d.media.title, d.media.poster),
            Err(_) => (format!("TMDB {tmdb}"), None),
        };
        out.push(Issue {
            id: i(v, "id"),
            kind: match i(v, "issueType") {
                1 => "Video",
                2 => "Audio",
                3 => "Subtitles",
                _ => "Other",
            }
            .into(),
            open: i(v, "status") == 1,
            title,
            poster,
            reporter: v
                .pointer("/createdBy/displayName")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            message: list(v.get("comments").unwrap_or(&Value::Null))
                .first()
                .map(|c| s(c, "message"))
                .unwrap_or_default(),
            created: s(v, "createdAt"),
        });
    }
    Ok(out)
}

pub fn comment_issue(
    t: &dyn Transport,
    c: &ServiceConfig,
    id: i64,
    message: &str,
) -> ApiResult<()> {
    let body = json!({ "message": message });
    send(
        t,
        c,
        Method::Post,
        &format!("/issue/{id}/comment"),
        Some(&body),
    )
    .map(|_| ())
}

pub fn resolve_issue(t: &dyn Transport, c: &ServiceConfig, id: i64) -> ApiResult<()> {
    send(t, c, Method::Post, &format!("/issue/{id}/resolved"), None).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::fake::{Fake, config};

    #[test]
    fn requests_get_titles_from_details() {
        let fake = Fake::new()
            .on(
                Method::Get,
                "/api/v1/request?",
                200,
                r#"{"results":[{"id":5,"status":1,"type":"tv","createdAt":"2026-11-01T00:00:00Z",
                "requestedBy":{"displayName":"Sam"},"seasons":[{"seasonNumber":2}],
                "media":{"tmdbId":77,"mediaType":"tv","status":2}}]}"#,
            )
            .on(
                Method::Get,
                "/api/v1/tv/77",
                200,
                r#"{"id":77,"name":"A Show","firstAirDate":"2020-01-01","posterPath":"/p.jpg",
                "seasons":[{"seasonNumber":0},{"seasonNumber":1,"episodeCount":8}]}"#,
            );
        let list = requests(&fake, &config(), Filter::Pending).unwrap();
        assert_eq!(list[0].title, "A Show");
        assert_eq!(
            list[0].poster.as_deref(),
            Some("https://image.tmdb.org/t/p/w300/p.jpg")
        );
        assert_eq!(list[0].seasons, [2]);
        assert_eq!(list[0].status_label(), "Pending approval");
        let d = details(&fake, &config(), MediaType::Tv, 77).unwrap();
        assert_eq!(d.seasons.len(), 1, "specials are not requestable");
    }

    #[test]
    fn recent_requests_carry_year_art_and_requester() {
        let fake = Fake::new()
            .on(
                Method::Get,
                "/api/v1/request?take=12&skip=0&filter=all",
                200,
                r#"{"results":[{"id":9,"status":2,"type":"movie","createdAt":"2026-11-01T00:00:00Z",
                "requestedBy":{"displayName":"Sam","avatar":"/avatarproxy/abc"},
                "media":{"tmdbId":5,"mediaType":"movie","status":5}}]}"#,
            )
            .on(
                Method::Get,
                "/api/v1/movie/5",
                200,
                r#"{"id":5,"title":"A Film","releaseDate":"2003-05-01","posterPath":"/p.jpg",
                "backdropPath":"/b.jpg"}"#,
            );
        let list = recent_requests(&fake, &config(), 12).unwrap();
        assert_eq!(list[0].year, "2003");
        assert_eq!(
            list[0].backdrop.as_deref(),
            Some("https://image.tmdb.org/t/p/w780/b.jpg")
        );
        assert_eq!(list[0].avatar.as_deref(), Some("/avatarproxy/abc"));
        assert_eq!(list[0].outcome(), (Outcome::Available, "Available"));
    }

    #[test]
    fn download_progress_adds_up_the_queue() {
        let media = json!({"downloadStatus": [{"size": 3000.0, "sizeLeft": 1500.0}, {"size": 1000.0, "sizeLeft": 0.0}]});
        assert_eq!(download_progress(&media), Some(0.625));
        assert_eq!(download_progress(&json!({"downloadStatus": []})), None);
        assert_eq!(download_progress(&json!({})), None);
    }

    #[test]
    fn outcomes_read_in_plain_words() {
        let mut r = Request {
            id: 1,
            status: 1,
            kind: MediaType::Movie,
            tmdb_id: 1,
            media_status: 0,
            requested_by: String::new(),
            created: String::new(),
            seasons: vec![],
            title: String::new(),
            poster: None,
            year: String::new(),
            backdrop: None,
            avatar: None,
            progress: None,
        };
        assert_eq!(r.outcome().1, "Pending");
        r.status = 2;
        r.media_status = 3;
        assert_eq!(r.outcome().1, "Processing");
        r.media_status = 4;
        assert_eq!(r.outcome().1, "Partly available");
        r.status = 3;
        assert_eq!(r.outcome(), (Outcome::Declined, "Declined"));
    }

    #[test]
    fn sections_follow_the_servers_order_and_skip_disabled_ones() {
        let fake = Fake::new().on(
            Method::Get,
            "/api/v1/settings/discover",
            200,
            r#"[{"id":1,"type":4,"enabled":true,"order":2},
                {"id":2,"type":1,"enabled":true,"order":0},
                {"id":3,"type":8,"enabled":false,"order":1},
                {"id":4,"type":13,"enabled":true,"order":3}]"#,
        );
        assert_eq!(
            sections(&fake, &config()).unwrap(),
            vec![Section::RecentlyAdded, Section::Trending]
        );
    }

    #[test]
    fn genres_and_browsing_read_titles() {
        let fake = Fake::new()
            .on(
                Method::Get,
                "/api/v1/genres/movie",
                200,
                r#"[{"id":28,"name":"Action"},{"id":12,"name":"Adventure"}]"#,
            )
            .on(
                Method::Get,
                "/api/v1/discover/movies/genre/28",
                200,
                r#"{"results":[{"id":1,"title":"A","releaseDate":"2020-01-01"}]}"#,
            );
        // Without Seerr's slider the plain list is used, and the cards have no picture.
        let plain = genres(&fake, &config(), MediaType::Movie).unwrap();
        assert_eq!((plain[0].id, plain[0].name.as_str()), (28, "Action"));
        assert_eq!(plain[0].image, None);
        let fake = fake.on(
            Method::Get,
            "/api/v1/discover/genreslider/movie",
            200,
            r#"[{"id":28,"name":"Action","backdrops":["/a.jpg","/b.jpg"]}]"#,
        );
        let cards = genres(&fake, &config(), MediaType::Movie).unwrap();
        assert_eq!(
            cards[0].image.as_deref(),
            Some("https://image.tmdb.org/t/p/w780/a.jpg")
        );
        let items = browse(&fake, &config(), "/discover/movies/genre/28").unwrap();
        assert_eq!(items[0].title, "A");
        assert_eq!(items[0].kind, MediaType::Movie);
    }

    #[test]
    fn a_person_lists_their_work_once_each_most_popular_first() {
        let fake = Fake::new()
            .on(
                Method::Get,
                "/api/v1/person/5",
                200,
                r#"{"name":"Jo","birthday":"1968-10-12","placeOfBirth":"Sydney",
                   "alsoKnownAs":["J","Joey"],"biography":"Hi","profilePath":"/p.jpg"}"#,
            )
            .on(
                Method::Get,
                "/api/v1/person/5/combined_credits",
                200,
                r#"{"cast":[
                  {"id":1,"mediaType":"movie","title":"Low","popularity":1,"character":"Ann"},
                  {"id":2,"mediaType":"tv","name":"High","popularity":9},
                  {"id":2,"mediaType":"tv","name":"High","popularity":9},
                  {"id":3,"mediaType":"person","name":"X"}]}"#,
            );
        let p = person(&fake, &config(), 5).unwrap();
        assert_eq!(p.name, "Jo");
        assert_eq!(p.also_known_as, vec!["J", "Joey"]);
        let titles: Vec<_> = p.appearances.iter().map(|m| m.title.as_str()).collect();
        assert_eq!(titles, ["High", "Low"]);
        assert_eq!(p.roles, ["", "Ann"]);
    }

    #[test]
    fn details_carry_crew_cast_and_facts() {
        let fake = Fake::new().on(
            Method::Get,
            "/api/v1/movie/9",
            200,
            r#"{"id":9,"title":"Dune","releaseDate":"2021-09-15","status":"Released",
               "revenue":400,"budget":165,"originalLanguage":"en",
               "spokenLanguages":[{"iso_639_1":"en","englishName":"English"}],
               "productionCountries":[{"name":"United States"}],
               "productionCompanies":[{"name":"Legendary"}],
               "keywords":[{"id":1,"name":"desert"}],
               "credits":{"cast":[{"name":"A","character":"Paul","profilePath":"/p.jpg"}],
                 "crew":[{"name":"D V","job":"Director"},{"name":"D V","job":"Screenplay"},
                         {"name":"X","job":"Gaffer"},{"name":"E","job":"Editor"}]},
               "relatedVideos":[{"site":"YouTube","type":"Trailer","key":"abc"}]}"#,
        );
        let d = details(&fake, &config(), MediaType::Movie, 9).unwrap();
        assert_eq!(d.language, "English");
        assert_eq!(d.keywords, vec!["desert"]);
        assert_eq!(
            d.crew,
            vec![
                ("D V".to_owned(), "Director, Screenplay".to_owned()),
                ("E".to_owned(), "Editor".to_owned())
            ]
        );
        assert_eq!(d.cast[0].role, "Paul");
        assert_eq!(d.trailer.as_deref(), Some("abc"));
        assert_eq!((d.revenue, d.budget), (400, 165));
    }

    #[test]
    fn requests_can_name_a_profile_and_a_collection_lists_its_parts() {
        let fake = Fake::new()
            .on(
                Method::Get,
                "/api/v1/service/radarr",
                200,
                r#"[{"id":2,"name":"4K","isDefault":true,"is4k":true},
                    {"id":1,"name":"HD","isDefault":true,"is4k":false,"activeProfileId":4,"activeDirectory":"/movies"}]"#,
            )
            .on(
                Method::Get,
                "/api/v1/service/radarr/1",
                200,
                r#"{"profiles":[{"id":4,"name":"HD-1080p"},{"id":6,"name":"Any"}],
                    "rootFolders":[{"id":1,"path":"/movies"}]}"#,
            )
            .on(Method::Post, "/api/v1/request", 201, "{}")
            .on(
                Method::Get,
                "/api/v1/collection/5",
                200,
                r#"{"parts":[{"id":1,"title":"Part one","releaseDate":"2021-01-01"}]}"#,
            );
        let o = request_options(&fake, &config(), MediaType::Movie).unwrap();
        assert_eq!((o.server_id, o.default_profile), (1, 4));
        assert_eq!(o.profiles[1], (6, "Any".to_owned()));
        request_with(
            &fake,
            &config(),
            MediaType::Movie,
            9,
            &[],
            Some((&o, 6, "/movies")),
        )
        .unwrap();
        let body = fake
            .called(Method::Post, "/api/v1/request")
            .unwrap()
            .unwrap();
        assert_eq!(
            (body["profileId"].as_i64(), body["serverId"].as_i64()),
            (Some(6), Some(1))
        );
        let parts = browse(&fake, &config(), "/collection/5").unwrap();
        assert_eq!(parts[0].title, "Part one");
    }

    #[test]
    fn tv_requests_send_seasons_or_all() {
        let fake = Fake::new().on(Method::Post, "/api/v1/request", 201, "{}");
        request(&fake, &config(), MediaType::Tv, 1, &[]).unwrap();
        let body = fake
            .called(Method::Post, "/api/v1/request")
            .unwrap()
            .unwrap();
        assert_eq!(body["seasons"], "all");
        request(&fake, &config(), MediaType::Movie, 2, &[1]).unwrap();
    }

    #[test]
    fn hero_info_reads_genres_runtime_score_and_requests() {
        let fake = Fake::new()
            .on(
                Method::Get,
                "/api/v1/movie/9/ratingscombined",
                200,
                r#"{"rt":{"criticsScore":94},"imdb":{"criticsScore":7.8}}"#,
            )
            .on(
                Method::Get,
                "/api/v1/movie/9",
                200,
                r#"{"id":9,"title":"A","runtime":166,"genres":[{"name":"Sci-Fi"},{"name":"Drama"}],
                "mediaInfo":{"status":3,"requests":[{"status":2,"requestedBy":{"displayName":"Sam"}}]}}"#,
            );
        let info = hero_info(&fake, &config(), MediaType::Movie, 9).unwrap();
        assert_eq!(info.genres, ["Sci-Fi", "Drama"]);
        assert_eq!((info.runtime, info.rotten, info.status), (166, Some(94), 3));
        assert_eq!(info.requests, [(2, "Sam".to_owned())]);
    }

    #[test]
    fn the_watchlist_pages_and_changes() {
        let fake = Fake::new()
            .on(
                Method::Get,
                "/api/v1/discover/watchlist?page=1",
                200,
                r#"{"totalPages":1,"results":[{"tmdbId":5,"mediaType":"tv"},{"tmdbId":6,"mediaType":"movie"}]}"#,
            )
            .on(Method::Post, "/api/v1/watchlist", 201, "{}")
            .on(Method::Delete, "/api/v1/watchlist/5?mediaType=tv", 204, "");
        let list = watchlist(&fake, &config()).unwrap();
        assert_eq!(list, [(MediaType::Tv, 5), (MediaType::Movie, 6)]);
        watchlist_add(&fake, &config(), MediaType::Movie, 7, "Film").unwrap();
        let body = fake
            .called(Method::Post, "/api/v1/watchlist")
            .unwrap()
            .unwrap();
        assert_eq!(body["tmdbId"], 7);
        watchlist_remove(&fake, &config(), MediaType::Tv, 5).unwrap();
    }

    #[test]
    fn ratings_carry_the_imdb_score() {
        let fake = Fake::new().on(
            Method::Get,
            "/api/v1/movie/9/ratingscombined",
            200,
            r#"{"rt":{"criticsScore":94,"audienceScore":90},"imdb":{"criticsScore":7.8}}"#,
        );
        let r = ratings(&fake, &config(), MediaType::Movie, 9).unwrap();
        assert_eq!(
            (r.critics, r.audience, r.imdb),
            (Some(94), Some(90), Some(7.8))
        );
    }

    #[test]
    fn a_duplicate_or_missing_watchlist_entry_is_not_an_error() {
        let fake = Fake::new()
            .on(Method::Post, "/api/v1/watchlist", 409, "{}")
            .on(
                Method::Delete,
                "/api/v1/watchlist/5?mediaType=movie",
                404,
                "{}",
            );
        watchlist_add(&fake, &config(), MediaType::Movie, 5, "Film").unwrap();
        watchlist_remove(&fake, &config(), MediaType::Movie, 5).unwrap();
    }

    #[test]
    fn details_carry_the_jellyfin_id() {
        let fake = Fake::new().on(
            Method::Get,
            "/api/v1/movie/9",
            200,
            r#"{"id":9,"mediaInfo":{"status":5,"jellyfinMediaId":"abc"}}"#,
        );
        let d = details(&fake, &config(), MediaType::Movie, 9).unwrap();
        assert_eq!(d.jellyfin_id.as_deref(), Some("abc"));
    }

    #[test]
    fn a_season_lists_its_episodes() {
        let fake = Fake::new().on(
            Method::Get,
            "/api/v1/tv/9/season/1",
            200,
            r#"{"episodes":[{"episodeNumber":1,"name":"Pilot","airDate":"2026-12-25","overview":"Hi"},{"episodeNumber":2,"name":"Two"}]}"#,
        );
        let eps = season_episodes(&fake, &config(), 9, 1).unwrap();
        assert_eq!(eps.len(), 2);
        assert_eq!(
            (eps[0].name.as_str(), eps[0].aired.as_str()),
            ("Pilot", "2026-12-25")
        );
        assert_eq!(eps[1].aired, "");
    }

    #[test]
    fn poster_paths_cannot_escape_tmdb() {
        assert_eq!(poster_url(""), None);
        assert_eq!(poster_url("/../x"), None);
        assert!(poster_url("/a.jpg").is_some());
    }
}
