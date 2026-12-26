//! A vertical grid of posters with names that appear only under the focused one: every row keeps
//! a small gap, and the focused row opens room under it for the title and year, easing open as
//! focus moves (the way native-jelly's library grid does).
use super::shelf::{self, Poster};
use crate::graphics::renderer::{Rect, Renderer};
use crate::ui::{Ctx, Key};

pub const GAP: f32 = 28.;
/// Room under a row of posters while no title shows.
const PAD: f32 = 40.;
/// What the focused row adds under it for its name and year.
pub const OPEN: f32 = 74.;
const GROW: f32 = 12.;

pub struct Grid {
    pub cols: usize,
    /// How far each row's caption band is open (0 to 1), and how far each poster has grown.
    bands: Vec<f32>,
    grows: Vec<f32>,
    last: Option<std::time::Instant>,
}

impl Default for Grid {
    fn default() -> Self {
        Self {
            cols: 6,
            bands: Vec::new(),
            grows: Vec::new(),
            last: None,
        }
    }
}

impl Grid {
    /// How many posters fit across `width`.
    pub fn fit(&mut self, width: f32) {
        self.cols = (((width + GAP) / (shelf::POSTER_W + GAP)).floor() as usize).clamp(1, 12);
    }

    /// Where row `row` starts and where its open caption band ends, for a grid whose first row
    /// starts at `top` (all in page coordinates, settled as if the row were focused).
    pub fn span(top: f32, row: usize) -> (f32, f32) {
        let start = top + row as f32 * (shelf::POSTER_H + PAD);
        (start - GROW, start + shelf::POSTER_H + OPEN)
    }

    /// The poster `key` moves to, if it stays inside the grid.
    pub fn step(&self, at: usize, len: usize, key: Key) -> Option<usize> {
        let cols = self.cols;
        match key {
            Key::Up if at >= cols => Some(at - cols),
            Key::Down if at / cols < len.saturating_sub(1) / cols => Some((at + cols).min(len - 1)),
            Key::Left if !at.is_multiple_of(cols) => Some(at - 1),
            Key::Right if at + 1 < len && !(at + 1).is_multiple_of(cols) => Some(at + 1),
            _ => None,
        }
    }

    /// Draws the grid with its first row at screen y `top`. `focus` is the poster that has focus,
    /// if any. Posters answer the pointer in `zone`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        r: &mut Renderer,
        ctx: &mut Ctx,
        x: f32,
        width: f32,
        top: f32,
        cards: &[Poster],
        focus: Option<usize>,
        zone: u16,
    ) {
        let cols = self.cols;
        let rows = cards.len().div_ceil(cols);
        let now = std::time::Instant::now();
        let dt = self
            .last
            .map_or(1. / 60., |t| now.duration_since(t).as_secs_f32());
        self.last = Some(now);
        let k = 1. - (-crate::ui::step_dt(dt) * 14.).exp();
        self.bands.resize(rows, 0.);
        self.grows.resize(cards.len(), 0.);
        for (n, v) in self.bands.iter_mut().enumerate() {
            ease(v, f32::from(focus.is_some_and(|f| f / cols == n)), k);
        }
        for (n, v) in self.grows.iter_mut().enumerate() {
            ease(v, f32::from(focus == Some(n)), k);
        }
        let gap = ((width - cols as f32 * shelf::POSTER_W) / (cols as f32 - 1.).max(1.)).max(GAP);
        let mut row_y = top;
        for row in 0..rows {
            let open = self.bands[row];
            if row_y < 1100. && row_y + shelf::POSTER_H + OPEN > -40. {
                // The names show once there is room for them.
                let reveal = ((open - 0.45) / 0.55).clamp(0., 1.);
                let label = reveal * reveal * (3. - 2. * reveal);
                for col in 0..cols {
                    let n = row * cols + col;
                    let Some(card) = cards.get(n) else { break };
                    let plain = Rect::new(
                        x + col as f32 * (shelf::POSTER_W + gap),
                        row_y,
                        shelf::POSTER_W,
                        shelf::POSTER_H,
                    );
                    crate::ui::hit(plain, zone, n);
                    let shown = if focus == Some(n) { label } else { 0. };
                    shelf::poster_card(r, ctx, plain, card, self.grows[n], Some(shown));
                }
            }
            row_y += shelf::POSTER_H + PAD + OPEN * open;
        }
    }
}

fn ease(value: &mut f32, goal: f32, k: f32) {
    *value += (goal - *value) * k;
    if (goal - *value).abs() < 0.003 {
        *value = goal;
    } else {
        crate::ui::busy();
    }
}
