//! One search across everything: titles already in Radarr and Sonarr, then new ones to add or
//! request (through Seerr when it is set up, otherwise straight from Radarr and Sonarr).
use super::common::{arr_poster, public_poster};
use super::radarr::{AddMovie, MovieDetail};
use super::seerr::MediaDetail;
use super::sonarr::{AddSeries, SeriesDetail};
use crate::core::config::ServiceKind;
use crate::domain::arr::Arr;
use crate::domain::seerr::{self, Media, MediaType};
use crate::domain::{radarr, sonarr};
use crate::graphics::renderer::{Rect, Renderer, Weight};
use crate::ui::{
    Action, Ctx, Hit, Key, Screen, format,
    jobs::Loader,
    theme::*,
    widgets::{self, Scroll},
    zone,
};

const ROWS: [&str; 4] = [
    "In Radarr",
    "In Sonarr",
    "Add or request",
    "Add a movie or series",
];

pub struct Search {
    query: String,
    movies: Loader<Vec<radarr::Movie>>,
    series: Loader<Vec<sonarr::Series>>,
    discover: Loader<Vec<Media>>,
    lookup: Loader<(Vec<radarr::Movie>, Vec<sonarr::Series>)>,
    row: usize,
    columns: [usize; 4],
    row_scroll: [Scroll; 4],
    scroll: Scroll,
    started: bool,
}

impl Search {
    pub fn new(query: String) -> Self {
        Self {
            query,
            movies: Loader::default(),
            series: Loader::default(),
            discover: Loader::default(),
            lookup: Loader::default(),
            row: 0,
            columns: [0; 4],
            row_scroll: [Scroll::default(); 4],
            scroll: Scroll::default(),
            started: false,
        }
    }

    fn matches(&self, title: &str) -> bool {
        let q = self.query.to_lowercase();
        title.to_lowercase().contains(q.trim())
    }

    fn library_movies(&self) -> Vec<&radarr::Movie> {
        self.movies
            .data
            .iter()
            .flatten()
            .filter(|m| self.matches(&m.title))
            .take(30)
            .collect()
    }

    fn library_series(&self) -> Vec<&sonarr::Series> {
        self.series
            .data
            .iter()
            .flatten()
            .filter(|s| self.matches(&s.title))
            .take(30)
            .collect()
    }

    /// (title, subtitle, poster) for row `row`, item `i`.
    fn len(&self, row: usize) -> usize {
        match row {
            0 => self.library_movies().len(),
            1 => self.library_series().len(),
            2 => self.discover.data.as_ref().map_or(0, Vec::len),
            _ => self
                .lookup
                .data
                .as_ref()
                .map_or(0, |(m, s)| m.len() + s.len()),
        }
    }

    fn rows(&self) -> Vec<usize> {
        (0..ROWS.len()).filter(|r| self.len(*r) > 0).collect()
    }
}

impl Screen for Search {
    fn update(&mut self, ctx: &mut Ctx) {
        for done in [
            self.movies.poll(ctx.jobs),
            self.series.poll(ctx.jobs),
            self.discover.poll(ctx.jobs),
            self.lookup.poll(ctx.jobs),
        ] {
            let _ = done;
        }
        if self.started {
            return;
        }
        self.started = true;
        let t = ctx.time;
        let q = self.query.clone();
        if ctx.configured(ServiceKind::Radarr) {
            let c = ctx.config(ServiceKind::Radarr).clone();
            self.movies
                .request(ctx.jobs, t, move |tr| radarr::movies(tr, &c));
        }
        if ctx.configured(ServiceKind::Sonarr) {
            let c = ctx.config(ServiceKind::Sonarr).clone();
            self.series
                .request(ctx.jobs, t, move |tr| sonarr::series(tr, &c));
        }
        if ctx.configured(ServiceKind::Seerr) {
            let c = ctx.config(ServiceKind::Seerr).clone();
            let q = q.clone();
            self.discover
                .request(ctx.jobs, t, move |tr| seerr::search(tr, &c, &q));
        } else {
            let radarr = ctx
                .configured(ServiceKind::Radarr)
                .then(|| ctx.config(ServiceKind::Radarr).clone());
            let sonarr = ctx
                .configured(ServiceKind::Sonarr)
                .then(|| ctx.config(ServiceKind::Sonarr).clone());
            self.lookup.request(ctx.jobs, t, move |tr| {
                let movies = match &radarr {
                    Some(c) => radarr::lookup(tr, c, &q)?
                        .into_iter()
                        .filter(|m| m.id == 0)
                        .take(15)
                        .collect(),
                    None => Vec::new(),
                };
                let series = match &sonarr {
                    Some(c) => sonarr::lookup(tr, c, &q)?
                        .into_iter()
                        .filter(|s| s.id == 0)
                        .take(15)
                        .collect(),
                    None => Vec::new(),
                };
                Ok((movies, series))
            });
        }
    }

    fn point(&mut self, hit: Hit, _ctx: &mut Ctx) -> bool {
        if hit.zone < zone::ROWS || (hit.zone - zone::ROWS) as usize >= ROWS.len() {
            return false;
        }
        self.row = (hit.zone - zone::ROWS) as usize;
        self.columns[self.row] = hit.index;
        true
    }

    fn key(&mut self, key: Key, _ctx: &mut Ctx) -> Action {
        let rows = self.rows();
        if key == Key::Back {
            return Action::Pop;
        }
        if rows.is_empty() {
            return Action::None;
        }
        let mut position = rows.iter().position(|r| *r == self.row).unwrap_or(0);
        self.row = rows[position];
        let len = self.len(self.row);
        let column = &mut self.columns[self.row];
        match key {
            Key::Up if position > 0 => position -= 1,
            Key::Down if position + 1 < rows.len() => position += 1,
            Key::Left if *column > 0 => *column -= 1,
            Key::Right if *column + 1 < len => *column += 1,
            Key::Ok => {
                let i = (*column).min(len.saturating_sub(1));
                return match self.row {
                    0 => self.library_movies().get(i).map_or(Action::None, |m| {
                        Action::Push(Box::new(MovieDetail::new((*m).clone())))
                    }),
                    1 => self.library_series().get(i).map_or(Action::None, |s| {
                        Action::Push(Box::new(SeriesDetail::new((*s).clone())))
                    }),
                    2 => self
                        .discover
                        .data
                        .as_ref()
                        .and_then(|d| d.get(i))
                        .map_or(Action::None, |m| {
                            Action::Push(Box::new(MediaDetail::new(m.clone())))
                        }),
                    _ => match &self.lookup.data {
                        Some((movies, series)) if i < movies.len() => Action::Push(Box::new(
                            AddMovie::new(format!("tmdb:{}", movies[i].tmdb_id)),
                        )),
                        Some((movies, series)) => {
                            series.get(i - movies.len()).map_or(Action::None, |s| {
                                Action::Push(Box::new(AddSeries::new(format!(
                                    "tvdb:{}",
                                    s.tvdb_id
                                ))))
                            })
                        }
                        None => Action::None,
                    },
                };
            }
            _ => {}
        }
        self.row = rows[position];
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        let rows = self.rows();
        let row_h = 470.;
        let position = rows.iter().position(|x| *x == self.row).unwrap_or(0);
        self.scroll.follow(
            position as f32 * row_h,
            (position + 1) as f32 * row_h,
            1080. - 200.,
        );
        self.scroll.step();
        widgets::heading(r, content().x, TOP - self.scroll.offset, "Search");
        widgets::fitted(
            r,
            content().x,
            TOP + 86. - self.scroll.offset,
            &format!("Results for \u{201c}{}\u{201d}", self.query),
            BODY,
            Weight::Regular,
            MUTED,
            1500.,
        );
        let loading = self.movies.loading()
            || self.series.loading()
            || self.discover.loading()
            || self.lookup.loading();
        if rows.is_empty() {
            let error = self
                .discover
                .error
                .clone()
                .or(self.lookup.error.clone())
                .or(self.movies.error.clone());
            if !widgets::status(
                r,
                ctx.icons,
                content().x,
                220.,
                loading,
                error.as_deref(),
                false,
            ) {
                widgets::empty(
                    r,
                    ctx.icons,
                    content().x,
                    220.,
                    "search-outline",
                    "Nothing found",
                );
            }
            return;
        }
        let area = Rect::new(content().x, 220., content().w, 1080. - 220.);
        r.push_clip(Rect::new(
            area.x - 20.,
            area.y - 10.,
            area.w + 40.,
            area.h + 10.,
        ));
        let poster_w = 190.;
        let step = poster_w + 30.;
        for (n, row) in rows.iter().copied().enumerate() {
            let y = area.y + n as f32 * row_h - self.scroll.offset;
            if y + row_h < area.y || y > 1080. {
                continue;
            }
            widgets::text(r, area.x, y, ROWS[row], H2, Weight::Semibold, TEXT);
            let line = Rect::new(area.x, y + 60., area.w, row_h - 80.);
            let count = self.len(row);
            let column = self.columns[row].min(count.saturating_sub(1));
            if row == self.row {
                self.row_scroll[row].follow(
                    column as f32 * step,
                    column as f32 * step + poster_w,
                    line.w,
                );
            }
            self.row_scroll[row].step();
            let offset = self.row_scroll[row].offset;
            for i in 0..count {
                let x = line.x + i as f32 * step - offset;
                if x + step < line.x - 20. || x > line.right() + 20. {
                    continue;
                }
                let (texture, title, subtitle) = match row {
                    0 => {
                        let (id, title, sub) = {
                            let m = self.library_movies()[i];
                            (
                                m.id,
                                m.title.clone(),
                                format::year_rated(m.year, &m.certification),
                            )
                        };
                        (arr_poster(ctx, Arr::Radarr, id), title, sub)
                    }
                    1 => {
                        let (id, title, sub) = {
                            let s = self.library_series()[i];
                            (
                                s.id,
                                s.title.clone(),
                                format::year_rated(s.year, &s.certification),
                            )
                        };
                        (arr_poster(ctx, Arr::Sonarr, id), title, sub)
                    }
                    2 => {
                        let (poster, title, sub) = {
                            let m = &self.discover.data.as_ref().unwrap()[i];
                            let kind = if m.kind == MediaType::Movie {
                                "Movie"
                            } else {
                                "Series"
                            };
                            (
                                m.poster.clone(),
                                m.title.clone(),
                                format!("{kind} · {}", m.year),
                            )
                        };
                        (public_poster(ctx, poster.as_deref()), title, sub)
                    }
                    _ => {
                        let (poster, title, sub) = {
                            let (movies, series) = self.lookup.data.as_ref().unwrap();
                            if i < movies.len() {
                                let m = &movies[i];
                                (
                                    m.remote_poster.clone(),
                                    m.title.clone(),
                                    format::year_rated(
                                        format!("Movie · {}", m.year),
                                        &m.certification,
                                    ),
                                )
                            } else {
                                let s = &series[i - movies.len()];
                                (
                                    s.remote_poster.clone(),
                                    s.title.clone(),
                                    format::year_rated(
                                        format!("Series · {}", s.year),
                                        &s.certification,
                                    ),
                                )
                            }
                        };
                        (public_poster(ctx, poster.as_deref()), title, sub)
                    }
                };
                let rect = Rect::new(x, line.y, poster_w, line.h);
                widgets::poster(
                    r,
                    ctx.icons,
                    rect,
                    texture,
                    &title,
                    &subtitle,
                    row == self.row && i == column,
                    None,
                );
                crate::ui::hit(
                    Rect::new(x, line.y, poster_w, poster_w * 1.5),
                    zone::ROWS + row as u16,
                    i,
                );
            }
        }
        r.pop_clip();
    }
}
