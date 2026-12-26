//! The Seerr page's Discover view: the sections the signed-in user has switched on in Seerr, in
//! the order they set there (Recently Added, Recent Requests, Watchlist, Trending, ...).
use super::recent;
use super::seerr::{MediaDetail, SearchResults, request_menu};
use super::shelf::{self, Poster};
use crate::core::config::ServiceKind;
use crate::domain::seerr::{self, Media, MediaType, Request, Row, Section};
use crate::graphics::renderer::{Rect, Renderer, Weight};
use crate::ui::{Action, Ctx, Key, format, jobs::Loader, theme::*, widgets};

const KIND: ServiceKind = ServiceKind::Seerr;
const SLOTS: usize = Section::DEFAULT.len();
/// Space between one section and the next.
const BETWEEN: f32 = 24.;

fn slot(s: Section) -> usize {
    Section::DEFAULT.iter().position(|d| *d == s).unwrap_or(0)
}

/// What a key did: nothing for the page to react to, an action, or "go up into the tab row".
pub enum Outcome {
    Action(Action),
    TabsUp,
}

#[derive(Default)]
pub struct Discover {
    sections: Loader<Vec<Section>>,
    media: [Loader<Vec<Media>>; SLOTS],
    genres: [Loader<Vec<seerr::Genre>>; 2],
    /// Logos of the studios and of the networks.
    logos: [Loader<Vec<Option<String>>>; 2],
    requests: Loader<Vec<Request>>,
    recent: recent::State,
    shelves: [shelf::State; SLOTS],
    scrolls: [widgets::Scroll; SLOTS],
    columns: [usize; SLOTS],
    row: usize,
    scroll: widgets::Scroll,
}

impl Discover {
    /// The sections to show: the server's choice, or Seerr's own order until it has answered.
    fn order(&self) -> Vec<Section> {
        match &self.sections.data {
            Some(list) if !list.is_empty() => list.clone(),
            _ => Section::DEFAULT.to_vec(),
        }
    }

    fn len(&self, s: Section) -> usize {
        match s {
            Section::RecentRequests => self.requests.data.as_ref().map_or(0, Vec::len),
            Section::MovieGenres => self.genres[0].data.as_ref().map_or(0, Vec::len),
            Section::TvGenres => self.genres[1].data.as_ref().map_or(0, Vec::len),
            Section::Studios => seerr::STUDIOS.len(),
            Section::Networks => seerr::NETWORKS.len(),
            _ => {
                let shown = self.media[slot(s)].data.as_ref().map_or(0, Vec::len);
                // Rows with a "See More" card have one more place to stop on.
                shown + usize::from(shown > 0 && s.more_path().is_some())
            }
        }
    }

    fn height(s: Section) -> f32 {
        BETWEEN
            + match s {
                Section::RecentRequests => recent::HEIGHT,
                Section::MovieGenres | Section::TvGenres | Section::Studios | Section::Networks => {
                    shelf::TILES_HEIGHT
                }
                _ => shelf::POSTERS_HEIGHT,
            }
    }

    pub fn point(&mut self, hit: crate::ui::Hit) -> bool {
        let rows = crate::ui::zone::ROWS;
        if hit.zone >= rows && ((hit.zone - rows) as usize) < self.order().len() {
            self.row = (hit.zone - rows) as usize;
            let at = slot(self.order()[self.row]);
            self.columns[at] = hit.index;
            return true;
        }
        false
    }

    pub fn update(&mut self, ctx: &mut Ctx) {
        let config = ctx.config(KIND).clone();
        self.sections.poll(ctx.jobs);
        if self.sections.due(ctx.jobs, ctx.time, 600.) {
            let c = config.clone();
            self.sections
                .request(ctx.jobs, ctx.time, move |t| seerr::sections(t, &c));
        }
        self.requests.poll(ctx.jobs);
        for loader in &mut self.media {
            loader.poll(ctx.jobs);
        }
        for loader in self.genres.iter_mut() {
            loader.poll(ctx.jobs);
        }
        for loader in self.logos.iter_mut() {
            loader.poll(ctx.jobs);
        }
        // Only the sections near the one in view are loaded.
        let order = self.order();
        for (n, section) in order.iter().copied().enumerate() {
            if n > self.row + 2 {
                break;
            }
            let c = config.clone();
            let (jobs, time) = (&mut *ctx.jobs, ctx.time);
            match section {
                Section::RecentRequests => {
                    if self.requests.due(jobs, time, 120.) {
                        self.requests.request(jobs, time, move |t| {
                            seerr::recent_requests(t, &c, recent::TAKE)
                        });
                    }
                }
                Section::MovieGenres | Section::TvGenres => {
                    let (i, kind) = if section == Section::MovieGenres {
                        (0, MediaType::Movie)
                    } else {
                        (1, MediaType::Tv)
                    };
                    if self.genres[i].due(jobs, time, 3600.) {
                        self.genres[i].request(jobs, time, move |t| seerr::genres(t, &c, kind));
                    }
                }
                Section::Studios | Section::Networks => {
                    let studios = section == Section::Studios;
                    let loader = &mut self.logos[usize::from(!studios)];
                    if loader.due(jobs, time, 86_400.) {
                        loader.request(jobs, time, move |t| seerr::logos(t, &c, studios));
                    }
                }
                _ => {
                    let loader = &mut self.media[slot(section)];
                    if loader.due(jobs, time, 900.) {
                        loader.request(jobs, time, move |t| match section {
                            Section::RecentlyAdded => seerr::recently_added(t, &c, 10),
                            Section::Watchlist => seerr::watchlist_media(t, &c, 12),
                            Section::Trending => seerr::discover(t, &c, Row::Trending),
                            Section::PopularMovies => seerr::discover(t, &c, Row::PopularMovies),
                            Section::UpcomingMovies => seerr::discover(t, &c, Row::UpcomingMovies),
                            Section::PopularTv => seerr::discover(t, &c, Row::PopularTv),
                            _ => seerr::discover(t, &c, Row::UpcomingTv),
                        });
                    }
                }
            }
        }
    }

    pub fn key(&mut self, key: Key, ctx: &mut Ctx) -> Option<Outcome> {
        let order = self.order();
        self.row = self.row.min(order.len().saturating_sub(1));
        let section = *order.get(self.row)?;
        let at = slot(section);
        let len = self.len(section);
        match key {
            Key::Up if self.row == 0 => return Some(Outcome::TabsUp),
            Key::Up => self.row -= 1,
            Key::Down if self.row + 1 < order.len() => self.row += 1,
            Key::Left if self.columns[at] == 0 => return Some(Outcome::Action(Action::FocusRail)),
            Key::Left => self.columns[at] -= 1,
            Key::Right if self.columns[at] + 1 < len => self.columns[at] += 1,
            Key::Ok => {
                return self
                    .open(section, self.columns[at], ctx)
                    .map(Outcome::Action);
            }
            _ => {}
        }
        None
    }

    fn open(&self, section: Section, index: usize, ctx: &Ctx) -> Option<Action> {
        let browse = |title: String, path: String| {
            Action::Push(Box::new(SearchResults::browse(title, path)))
        };
        Some(match section {
            Section::RecentRequests => Action::Push(Box::new(request_menu(
                ctx,
                self.requests.data.as_ref()?.get(index)?,
            ))),
            Section::MovieGenres => {
                let g = self.genres[0].data.as_ref()?.get(index)?;
                let (id, name) = (g.id, &g.name);
                browse(
                    format!("{name} movies"),
                    format!("/discover/movies/genre/{id}"),
                )
            }
            Section::TvGenres => {
                let g = self.genres[1].data.as_ref()?.get(index)?;
                let (id, name) = (g.id, &g.name);
                browse(format!("{name} series"), format!("/discover/tv/genre/{id}"))
            }
            Section::Studios => {
                let (id, name) = seerr::STUDIOS.get(index)?;
                browse((*name).to_owned(), format!("/discover/movies/studio/{id}"))
            }
            Section::Networks => {
                let (id, name) = seerr::NETWORKS.get(index)?;
                browse((*name).to_owned(), format!("/discover/tv/network/{id}"))
            }
            _ => {
                let items = self.media[slot(section)].data.as_ref()?;
                if index >= items.len() {
                    return section
                        .more_path()
                        .map(|path| browse(section.title().to_owned(), path.to_owned()));
                }
                Action::Push(Box::new(MediaDetail::new(items[index].clone())))
            }
        })
    }

    pub fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx, area: Rect, focused: bool) {
        let order = self.order();
        self.row = self.row.min(order.len().saturating_sub(1));
        let heights: Vec<f32> = order.iter().map(|s| Self::height(*s)).collect();
        let starts: Vec<f32> = heights
            .iter()
            .scan(0., |y, h| {
                let start = *y;
                *y += h;
                Some(start)
            })
            .collect();
        if let Some(start) = starts.get(self.row) {
            self.scroll
                .follow(*start, start + heights[self.row], area.h);
        }
        self.scroll.step();
        r.push_clip(Rect::new(
            area.x - 24.,
            area.y - 8.,
            area.w + 48.,
            area.h + 8.,
        ));
        for (n, section) in order.iter().copied().enumerate() {
            let y = area.y + starts[n] - self.scroll.offset;
            if y + heights[n] < area.y - 40. || y > area.bottom() + 40. {
                continue;
            }
            let rect = Rect::new(area.x, y, area.w, heights[n]);
            let at = slot(section);
            let zone = crate::ui::zone::ROWS + n as u16;
            let here = focused && n == self.row;
            let column = self.columns[at];
            let scroll = &mut self.scrolls[at];
            let state = &mut self.shelves[at];
            match section {
                Section::RecentRequests => match self.requests.data.as_deref() {
                    Some(items) if !items.is_empty() => {
                        recent::draw(
                            r,
                            ctx,
                            rect,
                            items,
                            column,
                            here,
                            scroll,
                            &mut self.recent,
                            zone,
                        );
                    }
                    _ => placeholder(
                        r,
                        ctx,
                        rect,
                        section,
                        self.requests.loading(),
                        self.requests.error.as_deref(),
                        self.requests.data.is_some(),
                    ),
                },
                Section::MovieGenres | Section::TvGenres => {
                    let loader = &self.genres[usize::from(section == Section::TvGenres)];
                    match loader.data.as_deref() {
                        Some(items) if !items.is_empty() => {
                            let tiles: Vec<shelf::Tile> = items
                                .iter()
                                .map(|g| shelf::Tile {
                                    label: &g.name,
                                    image: g.image.as_deref(),
                                    logo: false,
                                })
                                .collect();
                            shelf::tiles(
                                r,
                                ctx,
                                rect,
                                section.title(),
                                &tiles,
                                column,
                                here,
                                scroll,
                                state,
                                zone,
                            );
                        }
                        _ => placeholder(
                            r,
                            ctx,
                            rect,
                            section,
                            loader.loading(),
                            loader.error.as_deref(),
                            loader.data.is_some(),
                        ),
                    }
                }
                Section::Studios | Section::Networks => {
                    let studios = section == Section::Studios;
                    let names: Vec<&str> = if studios {
                        seerr::STUDIOS.iter().map(|s| s.1).collect()
                    } else {
                        seerr::NETWORKS.iter().map(|s| s.1).collect()
                    };
                    let logos = self.logos[usize::from(!studios)].data.as_deref();
                    let tiles: Vec<shelf::Tile> = names
                        .iter()
                        .enumerate()
                        .map(|(n, name)| shelf::Tile {
                            label: name,
                            image: logos.and_then(|l| l.get(n)).and_then(|l| l.as_deref()),
                            logo: true,
                        })
                        .collect();
                    shelf::tiles(
                        r,
                        ctx,
                        rect,
                        section.title(),
                        &tiles,
                        column,
                        here,
                        scroll,
                        state,
                        zone,
                    );
                }
                _ => {
                    let loader = &self.media[at];
                    match loader.data.as_deref() {
                        Some(items) if !items.is_empty() => {
                            let cards: Vec<Poster> = items
                                .iter()
                                .map(|m| Poster {
                                    poster: m.poster.as_deref(),
                                    title: &m.title,
                                    sub: format::year_rated(&m.year, &m.certification),
                                    series: m.kind == MediaType::Tv,
                                    badge: true,
                                    status: m.status,
                                })
                                .collect();
                            let draw = if section.more_path().is_some() {
                                shelf::posters_more
                            } else {
                                shelf::posters
                            };
                            draw(
                                r,
                                ctx,
                                rect,
                                section.title(),
                                &cards,
                                column,
                                here,
                                scroll,
                                state,
                                zone,
                            );
                        }
                        _ => placeholder(
                            r,
                            ctx,
                            rect,
                            section,
                            loader.loading(),
                            loader.error.as_deref(),
                            loader.data.is_some(),
                        ),
                    }
                }
            }
        }
        r.pop_clip();
    }
}

/// A section's title with what it is waiting for, or that it is empty.
fn placeholder(
    r: &mut Renderer,
    ctx: &Ctx,
    rect: Rect,
    section: Section,
    loading: bool,
    error: Option<&str>,
    loaded: bool,
) {
    widgets::text(
        r,
        rect.x,
        rect.y,
        section.title(),
        H2,
        Weight::Semibold,
        TEXT,
    );
    if !widgets::status(r, ctx.icons, rect.x, rect.y + 70., loading, error, false) && loaded {
        widgets::text(
            r,
            rect.x,
            rect.y + 76.,
            "Nothing here yet",
            BODY,
            Weight::Regular,
            MUTED,
        );
    }
}
