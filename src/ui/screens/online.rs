//! Online rows for the dashboard: trending, popular and upcoming titles (from Seerr when it is
//! set up, else from TMDB), Trakt's most anticipated, TVmaze's schedule and AniList anime.
//! Titles already in Radarr or Sonarr are left out.
use super::radarr::AddMovie;
use super::seerr::MediaDetail;
use super::sonarr::AddSeries;
use crate::core::config::ServiceKind;
use crate::domain::discover::{self, AniList, Title, TmdbList};
use crate::domain::seerr::{self, Media, MediaType};
use crate::domain::{radarr, sonarr};
use crate::ui::{Action, Ctx, jobs::Loader};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    Tonight,
    Tmdb(TmdbList),
    Anticipated(MediaType),
    Anime(AniList),
}

impl Row {
    pub const ALL: [Self; 10] = [
        Self::Tmdb(TmdbList::TrendingMovies),
        Self::Tmdb(TmdbList::TrendingSeries),
        Self::Tmdb(TmdbList::PopularMovies),
        Self::Tmdb(TmdbList::UpcomingMovies),
        Self::Tmdb(TmdbList::PopularSeries),
        Self::Anticipated(MediaType::Movie),
        Self::Anticipated(MediaType::Tv),
        Self::Tonight,
        Self::Anime(AniList::Trending),
        Self::Anime(AniList::ThisSeason),
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Tonight => "Airing tonight",
            Self::Anime(AniList::Trending) => "Trending anime",
            Self::Anime(AniList::ThisSeason) => "This season's anime",
            Self::Tmdb(TmdbList::TrendingMovies) => "Trending movies this week",
            Self::Tmdb(TmdbList::PopularMovies) => "Popular movies",
            Self::Tmdb(TmdbList::UpcomingMovies) => "Upcoming movies",
            Self::Tmdb(TmdbList::TrendingSeries) => "Trending series this week",
            Self::Tmdb(TmdbList::PopularSeries) => "Popular series",
            Self::Anticipated(MediaType::Movie) => "Most anticipated movies",
            Self::Anticipated(MediaType::Tv) => "Most anticipated series",
        }
    }

    /// Settings key for the dashboard layout. Popular and upcoming movies keep the keys their
    /// older dashboard cards had.
    pub fn key(self) -> &'static str {
        match self {
            Self::Tmdb(TmdbList::TrendingMovies) => "trending-movies",
            Self::Tmdb(TmdbList::PopularMovies) => "popular",
            Self::Tmdb(TmdbList::UpcomingMovies) => "upcoming",
            Self::Tmdb(TmdbList::TrendingSeries) => "trending-series",
            Self::Tmdb(TmdbList::PopularSeries) => "popular-series",
            Self::Anticipated(MediaType::Movie) => "anticipated-movies",
            Self::Anticipated(MediaType::Tv) => "anticipated-series",
            Self::Tonight => "tonight",
            Self::Anime(AniList::Trending) => "anime-trending",
            Self::Anime(AniList::ThisSeason) => "anime-season",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Tmdb(TmdbList::UpcomingMovies) => "time-outline",
            Self::Anticipated(_) => "star-outline",
            Self::Tonight => "tv-outline",
            _ => "trending-up-outline",
        }
    }

    pub fn source(self, ctx: &Ctx) -> &'static str {
        match self {
            Self::Tmdb(_) if ctx.configured(ServiceKind::Seerr) => "From Seerr",
            Self::Tmdb(_) => "From TMDB",
            Self::Anticipated(_) => "From Trakt",
            Self::Tonight => "From TVmaze",
            Self::Anime(_) => "From AniList",
        }
    }
}

/// Loaders for every online row, plus the libraries used to leave out what you already have.
pub struct Online {
    pub library: Loader<Vec<radarr::Movie>>,
    pub series: Loader<Vec<sonarr::Series>>,
    lists: Vec<Loader<Vec<Title>>>,
    /// Whether each list came from Seerr, so a change of setup reloads it.
    from_seerr: Vec<bool>,
    /// The age-rating country each list was loaded with, so a change reloads it.
    rated_in: Vec<&'static str>,
}

impl Default for Online {
    fn default() -> Self {
        Self {
            library: Loader::default(),
            series: Loader::default(),
            lists: Row::ALL.iter().map(|_| Loader::default()).collect(),
            from_seerr: vec![false; Row::ALL.len()],
            rated_in: vec![""; Row::ALL.len()],
        }
    }
}

/// Seerr's discover row for a TMDB list, and whether to keep only one kind (Seerr's trending
/// row mixes movies and series).
fn seerr_row(list: TmdbList) -> (seerr::Row, Option<MediaType>) {
    match list {
        TmdbList::TrendingMovies => (seerr::Row::Trending, Some(MediaType::Movie)),
        TmdbList::TrendingSeries => (seerr::Row::Trending, Some(MediaType::Tv)),
        TmdbList::PopularMovies => (seerr::Row::PopularMovies, None),
        TmdbList::UpcomingMovies => (seerr::Row::UpcomingMovies, None),
        TmdbList::PopularSeries => (seerr::Row::PopularTv, None),
    }
}

/// Fills in each title's age rating for `country`: from TMDB when there is a key, otherwise
/// from Seerr's details. Titles without a TMDB id are left as they are.
fn rate(
    tr: &dyn crate::core::http::Transport,
    titles: &mut [Title],
    tmdb_key: &str,
    seerr_config: Option<&crate::core::config::ServiceConfig>,
    country: &str,
) {
    for title in titles.iter_mut().filter(|x| x.tmdb > 0) {
        title.certification = if !tmdb_key.is_empty() {
            discover::tmdb_certification(tr, tmdb_key, title.kind, title.tmdb, country)
        } else if let Some(c) = seerr_config {
            seerr::details(tr, c, title.kind, title.tmdb)
                .map(|d| discover::pick_certification(&d.certifications, country))
                .unwrap_or_default()
        } else {
            String::new()
        };
    }
}

fn from_media(m: Media) -> Title {
    Title {
        kind: m.kind,
        tmdb: m.tmdb_id,
        tvdb: 0,
        title: m.title,
        year: m.year,
        overview: m.overview,
        poster: m.poster,
        rating: m.rating,
        certification: String::new(),
        backdrop: m.backdrop,
        status: m.status,
    }
}

impl Online {
    /// Whether a row has a source with the current setup.
    pub fn available(row: Row, ctx: &Ctx) -> bool {
        match row {
            Row::Tmdb(_) => ctx.configured(ServiceKind::Seerr) || ctx.settings.has_tmdb(),
            Row::Anticipated(_) => !ctx.settings.trakt_client_id.is_empty(),
            Row::Tonight | Row::Anime(_) => true,
        }
    }

    fn index(row: Row) -> usize {
        Row::ALL.iter().position(|r| *r == row).unwrap_or(0)
    }

    pub fn loading(&self, row: Row) -> bool {
        self.lists[Self::index(row)].loading()
    }

    pub fn error(&self, row: Row) -> Option<String> {
        self.lists[Self::index(row)].error.clone()
    }

    /// The titles of a row, without those already in Radarr or Sonarr (or available in Seerr).
    /// A row's titles with none left out, for the Popular strip: a title that was requested
    /// is in Radarr or Sonarr by now, and still belongs there.
    pub fn all_titles(&self, row: Row) -> Vec<&Title> {
        self.lists[Self::index(row)].data.iter().flatten().collect()
    }

    pub fn titles(&self, row: Row) -> Vec<&Title> {
        let movies: HashSet<i64> = self
            .library
            .data
            .iter()
            .flatten()
            .map(|m| m.tmdb_id)
            .collect();
        let tvdb: HashSet<i64> = self
            .series
            .data
            .iter()
            .flatten()
            .map(|s| s.tvdb_id)
            .collect();
        let tmdb_tv: HashSet<i64> = self
            .series
            .data
            .iter()
            .flatten()
            .map(|s| s.tmdb_id)
            .filter(|id| *id > 0)
            .collect();
        let filter = matches!(row, Row::Tmdb(_) | Row::Anticipated(_));
        self.lists[Self::index(row)]
            .data
            .iter()
            .flatten()
            .filter(|t| {
                !filter
                    || match t.kind {
                        MediaType::Movie => !movies.contains(&t.tmdb),
                        MediaType::Tv => {
                            !(tmdb_tv.contains(&t.tmdb) || (t.tvdb > 0 && tvdb.contains(&t.tvdb)))
                        }
                    }
            })
            .collect()
    }

    /// Polls the loaders and starts the rows in `wanted` that are due (hourly).
    pub fn update(&mut self, ctx: &mut Ctx, wanted: &[Row]) {
        let t = ctx.time;
        self.library.poll(ctx.jobs);
        self.series.poll(ctx.jobs);
        if ctx.configured(ServiceKind::Radarr) && self.library.due(ctx.jobs, t, 300.) {
            let c = ctx.config(ServiceKind::Radarr).clone();
            self.library
                .request(ctx.jobs, t, move |tr| radarr::movies(tr, &c));
        }
        if ctx.configured(ServiceKind::Sonarr) && self.series.due(ctx.jobs, t, 300.) {
            let c = ctx.config(ServiceKind::Sonarr).clone();
            self.series
                .request(ctx.jobs, t, move |tr| sonarr::series(tr, &c));
        }
        let tmdb = ctx.settings.tmdb();
        let trakt = ctx.settings.trakt_client_id.clone();
        let seerr_config = ctx
            .configured(ServiceKind::Seerr)
            .then(|| ctx.config(ServiceKind::Seerr).clone());
        let country = ctx.settings.rating_country();
        for (i, row) in Row::ALL.iter().enumerate() {
            let loader = &mut self.lists[i];
            loader.poll(ctx.jobs);
            if !wanted.contains(row) {
                continue;
            }
            // Seerr was set up or removed since this list loaded: load it again.
            let seerr_now = seerr_config.is_some();
            let rated = matches!(row, Row::Tmdb(_) | Row::Anticipated(_));
            let stale = (matches!(row, Row::Tmdb(_)) && self.from_seerr[i] != seerr_now)
                || (rated && loader.data.is_some() && self.rated_in[i] != country);
            if !stale && !loader.due(ctx.jobs, t, 3600.) {
                continue;
            }
            if stale && loader.loading() {
                continue;
            }
            self.rated_in[i] = country;
            match *row {
                Row::Tmdb(list) if seerr_now => {
                    self.from_seerr[i] = true;
                    let c = seerr_config.clone().expect("Seerr is set up");
                    let (which, keep) = seerr_row(list);
                    let key = tmdb.clone();
                    loader.request(ctx.jobs, t, move |tr| {
                        let mut titles: Vec<Title> = seerr::discover(tr, &c, which)?
                            .into_iter()
                            .filter(|m| keep.is_none_or(|k| m.kind == k) && m.status != 5)
                            .map(from_media)
                            .collect();
                        rate(tr, &mut titles, &key, Some(&c), country);
                        Ok(titles)
                    });
                }
                Row::Tmdb(list) if !tmdb.is_empty() => {
                    self.from_seerr[i] = false;
                    let key = tmdb.clone();
                    loader.request(ctx.jobs, t, move |tr| {
                        let mut titles = discover::tmdb(tr, &key, list)?;
                        rate(tr, &mut titles, &key, None, country);
                        Ok(titles)
                    });
                }
                Row::Tonight => {
                    let country = ctx.settings.tv_country.clone();
                    let today = crate::ui::format::now().date();
                    let date = format!(
                        "{:04}-{:02}-{:02}",
                        today.year(),
                        u8::from(today.month()),
                        today.day()
                    );
                    loader.request(ctx.jobs, t, move |tr| {
                        discover::tvmaze_tonight(tr, &country, &date)
                    });
                }
                Row::Anime(which) => {
                    let today = crate::ui::format::now().date();
                    let (season, year) =
                        discover::anime_season(u8::from(today.month()), today.year());
                    loader.request(ctx.jobs, t, move |tr| {
                        discover::anilist(tr, which, season, year)
                    });
                }
                Row::Anticipated(kind) if !trakt.is_empty() => {
                    let (client, key, seerr_config) =
                        (trakt.clone(), tmdb.clone(), seerr_config.clone());
                    loader.request(ctx.jobs, t, move |tr| {
                        let mut titles = discover::trakt_anticipated(tr, &client, kind)?;
                        // Trakt has no artwork: ask Seerr, or TMDB, for each poster.
                        for title in titles.iter_mut().filter(|x| x.tmdb > 0) {
                            title.poster = if let Some(c) = &seerr_config {
                                seerr::details(tr, c, kind, title.tmdb)
                                    .ok()
                                    .and_then(|d| d.media.poster)
                            } else if !key.is_empty() {
                                discover::tmdb_poster(tr, &key, kind, title.tmdb)
                            } else {
                                None
                            };
                        }
                        rate(tr, &mut titles, &key, seerr_config.as_ref(), country);
                        Ok(titles)
                    });
                }
                _ => {}
            }
        }
    }
}

/// OK on an online title: open it in Seerr, or add it with Radarr/Sonarr.
pub fn open_title(ctx: &Ctx, t: &Title) -> Action {
    // With Seerr set up its own page comes first (requests and the watchlist live there).
    if ctx.configured(ServiceKind::Seerr) && t.tmdb > 0 {
        return Action::Push(Box::new(MediaDetail::new(Media {
            tmdb_id: t.tmdb,
            kind: t.kind,
            title: t.title.clone(),
            year: t.year.clone(),
            overview: t.overview.clone(),
            poster: t.poster.clone(),
            status: t.status,
            rating: t.rating,
            certification: t.certification.clone(),
            backdrop: t.backdrop.clone(),
        })));
    }
    match t.kind {
        MediaType::Movie if ctx.configured(ServiceKind::Radarr) => {
            let term = if t.tmdb > 0 {
                format!("tmdb:{}", t.tmdb)
            } else {
                t.title.clone()
            };
            Action::Push(Box::new(AddMovie::new(term)))
        }
        MediaType::Tv if ctx.configured(ServiceKind::Sonarr) => {
            let term = if t.tvdb > 0 {
                format!("tvdb:{}", t.tvdb)
            } else if t.tmdb > 0 {
                format!("tmdb:{}", t.tmdb)
            } else {
                t.title.clone()
            };
            Action::Push(Box::new(AddSeries::new(term)))
        }
        _ => Action::Toast("Set up Radarr, Sonarr or Seerr to add this".into()),
    }
}
