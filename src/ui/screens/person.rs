//! An actor, director or other person from Seerr: photo, birth details, biography and everything
//! they appear in, like Seerr's own person page.
use super::common::public_poster;
use super::shelf::{self, Poster};
use super::title::{MediaDetail, long_date};
use crate::core::config::ServiceKind;
use crate::domain::seerr::{self, Media, MediaType, PersonPage};
use crate::graphics::renderer::{Color, Rect, Renderer, Weight};
use crate::ui::{
    Action, Ctx, Key, Screen, format,
    jobs::Loader,
    theme::*,
    widgets::{self, Scroll},
};

const KIND: ServiceKind = ServiceKind::Seerr;
const PHOTO: f32 = 280.;
const LINE: f32 = 32.;
const SHORT: usize = 5;
const LONG: usize = 14;
const ZONE_BIO: u16 = crate::ui::zone::CONTENT;
const ZONE_FILTER: u16 = crate::ui::zone::BUTTONS;
const ZONE_SHELF: u16 = crate::ui::zone::ROWS;
const GAP: f32 = 28.;
/// Room under a row of posters while no title shows, and what the focused row adds for its name
/// and year, as on a Jellyfin library grid.
const PAD: f32 = 40.;
const OPEN: f32 = 74.;
const GROW: f32 = 12.;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Bio,
    Filter,
    Shelf,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Filter {
    #[default]
    All,
    Movies,
    Series,
}

impl Filter {
    fn next(self) -> Self {
        match self {
            Self::All => Self::Movies,
            Self::Movies => Self::Series,
            Self::Series => Self::All,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Movies => "Movies",
            Self::Series => "Series",
        }
    }

    fn keeps(self, m: &Media) -> bool {
        match self {
            Self::All => true,
            Self::Movies => m.kind == MediaType::Movie,
            Self::Series => m.kind == MediaType::Tv,
        }
    }
}

pub struct PersonScreen {
    id: i64,
    name: String,
    photo: Option<String>,
    page: Loader<PersonPage>,
    started: bool,
    focus: Part,
    expanded: bool,
    filter: Filter,
    column: usize,
    cols: usize,
    /// How far each row's caption band is open (0 to 1), and how far each poster has grown.
    bands: Vec<f32>,
    grows: Vec<f32>,
    last: Option<std::time::Instant>,
    scroll: Scroll,
    /// Whether the biography runs past its short form (known after drawing).
    long_bio: bool,
}

impl PersonScreen {
    pub fn new(id: i64, name: String, photo: Option<String>) -> Self {
        Self {
            id,
            name,
            photo,
            page: Loader::default(),
            started: false,
            focus: Part::Filter,
            expanded: false,
            filter: Filter::All,
            column: 0,
            cols: 6,
            bands: Vec::new(),
            grows: Vec::new(),
            last: None,
            scroll: Scroll::default(),
            long_bio: false,
        }
    }

    fn parts(&self) -> Vec<Part> {
        let mut out = Vec::new();
        if self.long_bio {
            out.push(Part::Bio);
        }
        out.push(Part::Filter);
        if !self.shown().is_empty() {
            out.push(Part::Shelf);
        }
        out
    }

    fn shown(&self) -> Vec<&Media> {
        self.page
            .data
            .iter()
            .flat_map(|p| p.appearances.iter())
            .filter(|m| self.filter.keeps(m))
            .collect()
    }
}

impl Screen for PersonScreen {
    fn point(&mut self, hit: crate::ui::Hit, _ctx: &mut Ctx) -> bool {
        match hit.zone {
            ZONE_BIO => self.focus = Part::Bio,
            ZONE_FILTER => self.focus = Part::Filter,
            ZONE_SHELF => {
                self.focus = Part::Shelf;
                self.column = hit.index;
            }
            _ => return false,
        }
        true
    }

    fn update(&mut self, ctx: &mut Ctx) {
        self.page.poll(ctx.jobs);
        if !self.started || self.page.due(ctx.jobs, ctx.time, 1800.) {
            self.started = true;
            let (c, id) = (ctx.config(KIND).clone(), self.id);
            self.page
                .request(ctx.jobs, ctx.time, move |t| seerr::person(t, &c, id));
        }
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        let _ = ctx;
        let parts = self.parts();
        if !parts.contains(&self.focus) {
            self.focus = Part::Filter;
        }
        let at = parts.iter().position(|p| *p == self.focus).unwrap_or(0);
        match key {
            Key::Back => return Action::Pop,
            Key::Up if self.focus == Part::Shelf && self.column >= self.cols => {
                self.column -= self.cols;
            }
            Key::Up => self.focus = parts[at.saturating_sub(1)],
            Key::Down if self.focus == Part::Shelf => {
                let len = self.shown().len();
                let last_row = len.saturating_sub(1) / self.cols;
                if self.column / self.cols < last_row {
                    self.column = (self.column + self.cols).min(len - 1);
                }
            }
            Key::Down => self.focus = parts[(at + 1).min(parts.len() - 1)],
            Key::Left => {
                if self.focus != Part::Shelf || self.column.is_multiple_of(self.cols) {
                    return Action::FocusRail;
                }
                self.column -= 1;
            }
            Key::Right if self.focus == Part::Shelf => {
                let len = self.shown().len();
                if self.column + 1 < len && !(self.column + 1).is_multiple_of(self.cols) {
                    self.column += 1;
                }
            }
            Key::Ok => match self.focus {
                Part::Bio => self.expanded = !self.expanded,
                Part::Filter => {
                    self.filter = self.filter.next();
                    self.column = 0;
                }
                Part::Shelf => {
                    if let Some(m) = self.shown().get(self.column) {
                        return Action::Push(Box::new(MediaDetail::new((*m).clone())));
                    }
                }
            },
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        let x = content().x;
        let w = content().w;
        let data = self.page.data.clone();
        let per = ((w + GAP) / (shelf::POSTER_W + GAP)).floor() as usize;
        self.cols = per.clamp(1, 12);

        // Scroll to the focused part, using last frame's layout.
        let (bio_top, bio_h, filter_y, shelf_y) = self.layout(r, data.as_ref());
        let (top, bottom) = match self.focus {
            Part::Bio => (bio_top, bio_top + bio_h),
            Part::Filter => (filter_y, filter_y + 64.),
            Part::Shelf => {
                let row = self.column / self.cols.max(1);
                let top = shelf_y + 64. + row as f32 * (shelf::POSTER_H + PAD) + GROW;
                (top, top + shelf::POSTER_H + OPEN)
            }
        };
        if self.focus == Part::Filter || self.focus == Part::Bio && bio_top < 300. {
            self.scroll.follow(0., 1., 1080.);
        } else {
            self.scroll.follow(top, bottom + 20., 1080.);
        }
        self.scroll.step();
        let off = self.scroll.offset;

        // Faded backdrop from the most popular title.
        let backdrop = data
            .iter()
            .flat_map(|p| p.appearances.iter())
            .find_map(|m| m.backdrop.clone());
        if let Some(t) = public_poster(ctx, backdrop.as_deref()) {
            let left = x - 40.;
            r.image_fade(
                t,
                Rect::new(left, -off, 1920. - left, 600.),
                TEXT.alpha(0.35),
                TEXT.alpha(0.),
            );
        }

        // Photo, as a circle.
        let photo = Rect::new(x, 110. - off, PHOTO, PHOTO);
        let url = data
            .as_ref()
            .and_then(|p| p.photo.clone())
            .or_else(|| self.photo.clone());
        match public_poster(ctx, url.as_deref()) {
            Some(t) => r.image(t, photo, PHOTO / 2., Color::rgb(0xffffff)),
            None => r.rounded(photo, PHOTO / 2., TEXT.alpha(0.1)),
        }
        r.border(photo, PHOTO / 2., 2., TEXT.alpha(0.2));

        let tx = photo.right() + 50.;
        let tw = x + w - tx;
        let name = data
            .as_ref()
            .map_or(self.name.as_str(), |p| p.name.as_str());
        widgets::fitted(r, tx, 100. - off, name, 54., Weight::Semibold, TEXT, tw);
        let Some(p) = &data else {
            widgets::status(
                r,
                ctx.icons,
                tx,
                190. - off,
                self.page.loading(),
                self.page.error.as_deref(),
                false,
            );
            return;
        };
        let mut y = 176.;
        let born = match (p.born.is_empty(), p.birthplace.is_empty()) {
            (false, false) => format!("Born {}  |  {}", long_date(&p.born), p.birthplace),
            (false, true) => format!("Born {}", long_date(&p.born)),
            (true, false) => format!("Born in {}", p.birthplace),
            (true, true) => String::new(),
        };
        if !born.is_empty() {
            widgets::fitted(r, tx, y - off, &born, BODY, Weight::Regular, MUTED, tw);
            y += 40.;
        }
        if !p.also_known_as.is_empty() {
            let aka = format!("Also Known As: {}", p.also_known_as.join(", "));
            widgets::fitted(r, tx, y - off, &aka, SMALL, Weight::Regular, MUTED, tw);
        }

        // Biography.
        let story = if p.biography.is_empty() {
            "We don't have a biography for this person."
        } else {
            &p.biography
        };
        let max = if self.expanded { LONG } else { SHORT };
        let lines = widgets::wrap(r, story, SMALL, Weight::Regular, tw, max + 1);
        self.long_bio = lines.len() > SHORT;
        let more = lines.len() > max;
        let shown = lines.len().min(max);
        let area = Rect::new(tx - 16., bio_top - off - 8., tw + 32., bio_h + 16.);
        crate::ui::hit(area, ZONE_BIO, 0);
        if self.focus == Part::Bio {
            r.rounded(area, 16., TEXT.alpha(0.08));
            r.border(area, 16., 3., TEXT.alpha(0.85));
        }
        for (n, line) in lines.iter().take(shown).enumerate() {
            let last = n + 1 == shown && more;
            let text = if last {
                format!("{} …", line.trim_end_matches('…').trim_end())
            } else {
                line.clone()
            };
            widgets::text(
                r,
                tx,
                bio_top - off + n as f32 * LINE,
                &text,
                SMALL,
                Weight::Regular,
                TEXT.alpha(0.78),
            );
        }

        // Filter button.
        let label = self.filter.label();
        let bw = r.measure(label, BODY, Weight::Semibold) + 90.;
        let button = Rect::new(x, filter_y - off, bw, 64.);
        crate::ui::hit(button, ZONE_FILTER, 0);
        let here = self.focus == Part::Filter;
        let (fill, ink) = if here {
            (TEXT.alpha(0.92), BG)
        } else {
            (TEXT.alpha(0.12), TEXT)
        };
        r.rounded(button, BUTTON_RADIUS, fill);
        if !here {
            r.border(button, BUTTON_RADIUS, 1.5, TEXT.alpha(0.16));
        }
        widgets::text(
            r,
            button.x + 30.,
            button.y + 17.,
            label,
            BODY,
            Weight::Semibold,
            ink,
        );
        widgets::text(
            r,
            button.right() - 46.,
            button.y + 17.,
            "▾",
            BODY,
            Weight::Semibold,
            ink,
        );

        // Appearances, as a vertical grid. Only the focused row opens room for names and years.
        let shown: Vec<&Media> = p
            .appearances
            .iter()
            .filter(|m| self.filter.keeps(m))
            .collect();
        if shown.is_empty() {
            widgets::text(
                r,
                x,
                shelf_y - off + 70.,
                "Nothing to show here.",
                BODY,
                Weight::Regular,
                MUTED,
            );
            return;
        }
        widgets::text(
            r,
            x,
            shelf_y - off,
            "Appearances",
            H2,
            Weight::Semibold,
            TEXT,
        );
        let cols = self.cols;
        let rows = shown.len().div_ceil(cols);
        let focus_at = (self.focus == Part::Shelf).then(|| self.column.min(shown.len() - 1));
        let now = std::time::Instant::now();
        let dt = self
            .last
            .map_or(1. / 60., |t| now.duration_since(t).as_secs_f32());
        self.last = Some(now);
        let k = 1. - (-crate::ui::step_dt(dt) * 14.).exp();
        self.bands.resize(rows, 0.);
        self.grows.resize(shown.len(), 0.);
        for (n, band) in self.bands.iter_mut().enumerate() {
            let goal = f32::from(focus_at.is_some_and(|f| f / cols == n));
            *band += (goal - *band) * k;
            if (goal - *band).abs() < 0.003 {
                *band = goal;
            } else {
                crate::ui::busy();
            }
        }
        for (n, grow) in self.grows.iter_mut().enumerate() {
            let goal = f32::from(focus_at == Some(n));
            *grow += (goal - *grow) * k;
            if (goal - *grow).abs() < 0.003 {
                *grow = goal;
            } else {
                crate::ui::busy();
            }
        }
        let gap = ((w - cols as f32 * shelf::POSTER_W) / (cols as f32 - 1.).max(1.)).max(GAP);
        let mut row_y = shelf_y + 64. + GROW - off;
        for row in 0..rows {
            let open = self.bands[row];
            if row_y < 1100. && row_y + shelf::POSTER_H + OPEN > -40. {
                // The names show once there is room for them, as native-jelly's grid does.
                let reveal = ((open - 0.45) / 0.55).clamp(0., 1.);
                for col in 0..cols {
                    let n = row * cols + col;
                    let Some(m) = shown.get(n) else { break };
                    let plain = Rect::new(
                        x + col as f32 * (shelf::POSTER_W + gap),
                        row_y,
                        shelf::POSTER_W,
                        shelf::POSTER_H,
                    );
                    crate::ui::hit(plain, ZONE_SHELF, n);
                    let card = Poster {
                        poster: m.poster.as_deref(),
                        title: &m.title,
                        sub: format::year_rated(&m.year, &m.certification),
                        series: m.kind == MediaType::Tv,
                        badge: true,
                        status: m.status,
                    };
                    let label =
                        (focus_at == Some(n)).then_some(reveal * reveal * (3. - 2. * reveal));
                    shelf::poster_card(r, ctx, plain, &card, self.grows[n], label.or(Some(0.)));
                }
            }
            row_y += shelf::POSTER_H + PAD + OPEN * open;
        }
    }
}

impl PersonScreen {
    /// Page positions: (biography top, biography height, filter top, shelf top).
    fn layout(&self, r: &Renderer, data: Option<&PersonPage>) -> (f32, f32, f32, f32) {
        let bio_top = if data.is_some_and(|p| !p.also_known_as.is_empty()) {
            232.
        } else {
            200.
        } + 20.;
        let tw = content().x + content().w - (content().x + PHOTO + 50.);
        let max = if self.expanded { LONG } else { SHORT };
        let lines = data.map_or(0, |p| {
            widgets::wrap(r, &p.biography, SMALL, Weight::Regular, tw, max).len()
        });
        let bio_h = lines.max(1) as f32 * LINE;
        let filter_y = (bio_top + bio_h).max(110. + PHOTO) + 40.;
        (bio_top, bio_h, filter_y, filter_y + 100.)
    }
}
