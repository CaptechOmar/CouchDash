//! One calendar for everything coming up: Sonarr episodes and Radarr cinema, digital and
//! physical releases, grouped by day.
use super::common::{arr_poster, list, list_move};
use super::radarr::MovieDetail;
use super::sonarr::SeriesDetail;
use crate::core::config::ServiceKind;
use crate::domain::arr::Arr;
use crate::domain::{radarr, sonarr};
use crate::graphics::renderer::{Rect, Renderer, Weight};
use crate::ui::{
    Action, Ctx, Hit, Key, Screen, format,
    jobs::Loader,
    menu::{Item, Menu},
    theme::*,
    widgets::{self, Scroll},
    zone,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub when: String,
    pub app: Arr,
    pub id: i64,
    pub title: String,
    pub detail: String,
    pub has_file: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Show {
    All,
    Episodes,
    Movies,
}

/// Each movie release date inside `[start, end)` becomes its own entry.
pub fn movie_entries(movies: &[radarr::Movie], start: &str, end: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    for m in movies {
        for (date, kind) in [
            (&m.in_cinemas, "In cinemas"),
            (&m.digital_release, "Digital release"),
            (&m.physical_release, "Physical release"),
        ] {
            if !date.is_empty() && date.as_str() >= start && date.as_str() < end {
                out.push(Entry {
                    when: date.clone(),
                    app: Arr::Radarr,
                    id: m.id,
                    title: m.title.clone(),
                    detail: kind.into(),
                    has_file: m.has_file,
                });
            }
        }
    }
    out
}

pub fn episode_entries(episodes: &[sonarr::Episode]) -> Vec<Entry> {
    episodes
        .iter()
        .map(|e| Entry {
            when: e.air_date_utc.clone(),
            app: Arr::Sonarr,
            id: e.series_id,
            title: e.series.clone(),
            detail: format!("{} · {}", e.code(), e.title),
            has_file: e.has_file,
        })
        .collect()
}

pub struct Calendar {
    movies: Loader<Vec<Entry>>,
    episodes: Loader<Vec<Entry>>,
    show: Show,
    pending: Option<crate::ui::Inbox<Show>>,
    focus: usize,
    scroll: Scroll,
}

impl Default for Calendar {
    fn default() -> Self {
        Self {
            movies: Loader::default(),
            episodes: Loader::default(),
            show: Show::All,
            pending: None,
            focus: 0,
            scroll: Scroll::default(),
        }
    }
}

impl Calendar {
    fn entries(&self) -> Vec<Entry> {
        let mut all: Vec<Entry> = Vec::new();
        if self.show != Show::Movies {
            all.extend(self.episodes.data.iter().flatten().cloned());
        }
        if self.show != Show::Episodes {
            all.extend(self.movies.data.iter().flatten().cloned());
        }
        all.sort_by(|a, b| a.when.cmp(&b.when));
        all
    }
}

impl Screen for Calendar {
    fn update(&mut self, ctx: &mut Ctx) {
        self.movies.poll(ctx.jobs);
        self.episodes.poll(ctx.jobs);
        let now = format::now();
        // From the start of today, so tonight's episodes stay visible after they air.
        let today = now.replace_time(time::Time::MIDNIGHT);
        if ctx.configured(ServiceKind::Sonarr) && self.episodes.due(ctx.jobs, ctx.time, 600.) {
            let c = ctx.config(ServiceKind::Sonarr).clone();
            let (start, end) = (
                format::rfc3339(today),
                format::rfc3339(today + time::Duration::days(31)),
            );
            self.episodes.request(ctx.jobs, ctx.time, move |t| {
                Ok(episode_entries(&sonarr::calendar(t, &c, &start, &end)?))
            });
        }
        if ctx.configured(ServiceKind::Radarr) && self.movies.due(ctx.jobs, ctx.time, 600.) {
            let c = ctx.config(ServiceKind::Radarr).clone();
            let (start, end) = (
                format::rfc3339(today),
                format::rfc3339(today + time::Duration::days(61)),
            );
            self.movies.request(ctx.jobs, ctx.time, move |t| {
                Ok(movie_entries(
                    &radarr::calendar(t, &c, &start, &end)?,
                    &start,
                    &end,
                ))
            });
        }
    }

    fn point(&mut self, hit: Hit, _ctx: &mut Ctx) -> bool {
        if hit.zone == zone::CONTENT {
            self.focus = hit.index;
            return true;
        }
        false
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        let entries = self.entries();
        if let Some(next) = list_move(self.focus, entries.len(), key) {
            self.focus = next;
            return Action::None;
        }
        match key {
            Key::Left | Key::Back => Action::FocusRail,
            Key::Menu => {
                let choices = [
                    (Show::All, "Everything"),
                    (Show::Episodes, "Episodes only"),
                    (Show::Movies, "Movies only"),
                ];
                let current = self.show;
                let pick: crate::ui::Inbox<Show> = crate::ui::inbox();
                self.pending = Some(pick.clone());
                let items = choices
                    .into_iter()
                    .map(|(show, label)| {
                        let pick = pick.clone();
                        Item::new(label, "", move |_| {
                            *pick.borrow_mut() = Some(show);
                            Action::None
                        })
                        .checked(show == current)
                    })
                    .collect();
                Action::Push(Box::new(Menu::new("Show in the calendar", items)))
            }
            Key::Ok => match entries.get(self.focus) {
                Some(e) if e.app == Arr::Radarr => {
                    Action::Push(Box::new(MovieDetail::new(radarr::Movie {
                        id: e.id,
                        title: e.title.clone(),
                        ..Default::default()
                    })))
                }
                Some(e) => Action::Push(Box::new(SeriesDetail::by_id(e.id, e.title.clone()))),
                None => Action::None,
            },
            _ => {
                let _ = ctx;
                Action::None
            }
        }
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        if let Some(pick) = self.pending.as_ref().and_then(|p| p.borrow_mut().take()) {
            self.show = pick;
            self.focus = 0;
            self.scroll.reset();
        }
        widgets::app_heading(r, ctx.icons, content().x, TOP, "nav-calendar", "Calendar");
        let label = match self.show {
            Show::All => "Episodes and movies · hold OK to filter",
            Show::Episodes => "Episodes only · hold OK to filter",
            Show::Movies => "Movies only · hold OK to filter",
        };
        widgets::text_right(
            r,
            content().right(),
            TOP + 30.,
            label,
            SMALL,
            Weight::Regular,
            MUTED,
        );
        let area = Rect::new(content().x, 170., content().w, 1080. - 200.);
        let none = !ctx.configured(ServiceKind::Sonarr) && !ctx.configured(ServiceKind::Radarr);
        if none {
            widgets::empty(
                r,
                ctx.icons,
                area.x,
                area.y,
                "settings-outline",
                "Set up Sonarr or Radarr to fill the calendar",
            );
            return;
        }
        let entries = self.entries();
        let loading = self.movies.loading() || self.episodes.loading();
        let error = self.episodes.error.clone().or(self.movies.error.clone());
        if entries.is_empty() {
            if !widgets::status(
                r,
                ctx.icons,
                area.x,
                area.y,
                loading,
                error.as_deref(),
                false,
            ) {
                widgets::empty(
                    r,
                    ctx.icons,
                    area.x,
                    area.y,
                    "calendar-outline",
                    "Nothing coming up",
                );
            }
            return;
        }
        if let Some(error) = &error {
            widgets::fitted(
                r,
                content().x + 420.,
                TOP + 34.,
                error,
                SMALL,
                Weight::Regular,
                RED,
                900.,
            );
        }
        self.focus = self.focus.min(entries.len() - 1);
        let now = format::now();
        let posters: Vec<_> = entries
            .iter()
            .map(|e| arr_poster(ctx, e.app, e.id))
            .collect();
        list(
            r,
            area,
            entries.len(),
            Some(self.focus),
            &mut self.scroll,
            120.,
            |r, rect, i, focused| {
                let e = &entries[i];
                let at = format::parse(&e.when);
                let day = at.map(|d| d.date());
                let first_of_day =
                    i == 0 || format::parse(&entries[i - 1].when).map(|d| d.date()) != day;
                if first_of_day && let Some(day) = day {
                    let days = (day - now.date()).whole_days();
                    let name = match days {
                        0 => "Today".to_owned(),
                        1 => "Tomorrow".to_owned(),
                        _ => format::weekday(day).to_owned(),
                    };
                    widgets::text(
                        r,
                        rect.x,
                        rect.y + 16.,
                        &name,
                        BODY,
                        Weight::Semibold,
                        if days == 0 { ACCENT } else { TEXT },
                    );
                    widgets::text(
                        r,
                        rect.x,
                        rect.y + 52.,
                        &format::short_date(day),
                        SMALL,
                        Weight::Regular,
                        MUTED,
                    );
                }
                let row = Rect::new(rect.x + 200., rect.y, rect.w - 200., rect.h);
                widgets::row(r, row, focused);
                let art = Rect::new(row.x + 14., row.y + 10., 64., row.h - 20.);
                match posters[i] {
                    Some(t) => r.image(t, art, 8., TEXT),
                    None => r.rounded(art, 8., PANEL_HI),
                }
                widgets::fitted(
                    r,
                    row.x + 100.,
                    row.y + 16.,
                    &e.title,
                    BODY,
                    Weight::Semibold,
                    TEXT,
                    row.w - 480.,
                );
                widgets::fitted(
                    r,
                    row.x + 100.,
                    row.y + 54.,
                    &e.detail,
                    SMALL,
                    Weight::Regular,
                    MUTED,
                    row.w - 480.,
                );
                let clock = at
                    .map(|d| format!("{:02}:{:02}", d.hour(), d.minute()))
                    .unwrap_or_default();
                let (state, color) = if e.has_file {
                    ("Downloaded", ACCENT)
                } else if e.app == Arr::Radarr {
                    ("Movie", BLUE)
                } else {
                    ("Episode", ORANGE)
                };
                let right = if e.app == Arr::Sonarr {
                    clock
                } else {
                    String::new()
                };
                widgets::text_right(
                    r,
                    row.right() - 28.,
                    row.y + 16.,
                    state,
                    SMALL,
                    Weight::Semibold,
                    color,
                );
                widgets::text_right(
                    r,
                    row.right() - 28.,
                    row.y + 54.,
                    &right,
                    19.,
                    Weight::Regular,
                    MUTED,
                );
            },
        );
    }
}
