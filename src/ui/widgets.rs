//! Reusable drawing pieces: cards, posters, rows, buttons, tabs, bars and scrolling.
use super::theme::*;
use crate::graphics::renderer::{Color, Rect, Renderer, Texture, Weight};
use std::cell::Cell;
use std::collections::HashMap;

pub struct Icons {
    map: HashMap<String, Texture>,
}

impl Icons {
    pub fn load(dir: &std::path::Path, renderer: &mut Renderer) -> Self {
        let mut map = HashMap::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("png") {
                    continue;
                }
                let Some(name) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                if let Ok(image) = image::open(&path) {
                    let rgba = image.to_rgba8();
                    let texture = renderer.upload(rgba.width(), rgba.height(), rgba.as_raw());
                    map.insert(name.to_owned(), texture);
                }
            }
        }
        Self { map }
    }

    pub fn empty() -> Self {
        Self {
            map: HashMap::new(),
        }
    }

    pub fn draw(&self, r: &mut Renderer, name: &str, rect: Rect, color: Color) {
        if let Some(texture) = self.map.get(name) {
            r.icon(*texture, rect, color);
        }
    }
}

pub fn focus_ring(r: &mut Renderer, rect: Rect, radius: f32) {
    r.border(
        Rect::new(rect.x - 6., rect.y - 6., rect.w + 12., rect.h + 12.),
        radius + 6.,
        4.,
        FOCUS,
    );
}

pub fn text(
    r: &mut Renderer,
    x: f32,
    y: f32,
    value: &str,
    size: f32,
    weight: Weight,
    color: Color,
) -> f32 {
    r.text(x, y, value, size, weight, color)
}

/// Text cut to `max_width` with an ellipsis.
pub fn fitted(
    r: &mut Renderer,
    x: f32,
    y: f32,
    value: &str,
    size: f32,
    weight: Weight,
    color: Color,
    max_width: f32,
) -> f32 {
    let value = r.fit(value, size, weight, max_width);
    r.text(x, y, &value, size, weight, color)
}

/// Right-aligned text ending at `right`.
pub fn text_right(
    r: &mut Renderer,
    right: f32,
    y: f32,
    value: &str,
    size: f32,
    weight: Weight,
    color: Color,
) {
    let w = r.measure(value, size, weight);
    r.text(right - w, y, value, size, weight, color);
}

/// Word-wraps `value` into at most `max_lines` lines.
pub fn wrap(
    r: &Renderer,
    value: &str,
    size: f32,
    weight: Weight,
    width: f32,
    max_lines: usize,
) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in value.split_whitespace() {
        let candidate = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if r.measure(&candidate, size, weight) <= width || line.is_empty() {
            line = candidate;
        } else {
            lines.push(std::mem::replace(&mut line, word.to_owned()));
            if lines.len() == max_lines {
                break;
            }
        }
    }
    if !line.is_empty() && lines.len() < max_lines {
        lines.push(line);
    } else if lines.len() == max_lines
        && let Some(last) = lines.last_mut()
    {
        let shortened = r.fit(&format!("{last} …"), size, weight, width);
        *last = shortened;
    }
    lines
}

/// Breaks text with no spaces (an address) into lines of at most `width`, anywhere.
pub fn wrap_chars(
    r: &Renderer,
    value: &str,
    size: f32,
    width: f32,
    max_lines: usize,
) -> Vec<String> {
    let mut lines = vec![String::new()];
    for c in value.chars() {
        let line = lines.last_mut().expect("one line");
        line.push(c);
        if r.measure(line, size, Weight::Regular) > width && line.chars().count() > 1 {
            line.pop();
            if lines.len() == max_lines {
                break;
            }
            lines.push(c.to_string());
        }
    }
    lines
}

pub fn paragraph(
    r: &mut Renderer,
    x: f32,
    y: f32,
    value: &str,
    size: f32,
    color: Color,
    width: f32,
    max_lines: usize,
) -> f32 {
    let lines = wrap(r, value, size, Weight::Regular, width, max_lines);
    let step = size * 1.4;
    for (i, line) in lines.iter().enumerate() {
        r.text(x, y + i as f32 * step, line, size, Weight::Regular, color);
    }
    lines.len() as f32 * step
}

/// The dashboard card: teal gradient, icon, small accent "from" label and a title.
/// Returns the y where the body starts.
pub fn card(
    r: &mut Renderer,
    icons: &Icons,
    rect: Rect,
    icon: &str,
    from: &str,
    title: &str,
) -> f32 {
    r.gradient(rect, RADIUS, CARD_TOP, CARD_BOTTOM);
    icons.draw(
        r,
        icon,
        Rect::new(rect.x + 30., rect.y + 22., 36., 36.),
        TEXT,
    );
    // One line: "From Seerr • Trending movies this week", source in the accent colour.
    let x = rect.x + 84.;
    let right = rect.right() - 30.;
    let mut tx = x;
    if !from.is_empty() {
        let from_w = r
            .measure(from, CARD_TITLE, Weight::Regular)
            .min((right - x) * 0.45);
        fitted(
            r,
            x,
            rect.y + 22.,
            from,
            CARD_TITLE,
            Weight::Regular,
            ACCENT,
            from_w,
        );
        r.rounded(Rect::new(x + from_w + 14., rect.y + 38., 6., 6.), 3., FAINT);
        tx = x + from_w + 34.;
    }
    fitted(
        r,
        tx,
        rect.y + 22.,
        title,
        CARD_TITLE,
        Weight::Semibold,
        TEXT,
        (right - tx).max(80.),
    );
    rect.y + 78.
}

/// A section heading with the short accent bar above it.
pub fn heading(r: &mut Renderer, x: f32, y: f32, title: &str) {
    text(r, x, y + 16., title, TITLE, Weight::Semibold, TEXT);
}

/// A list area that reaches the bottom of the screen also takes the room `LIFT` frees there.
pub fn to_bottom(area: Rect) -> Rect {
    if area.bottom() >= 1000. {
        Rect::new(area.x, area.y, area.w, area.h + LIFT)
    } else {
        area
    }
}

pub fn progress(r: &mut Renderer, rect: Rect, fraction: f64, color: Color) {
    r.rounded(rect, rect.h / 2., TRACK);
    let w = (rect.w * fraction.clamp(0., 1.) as f32).max(if fraction > 0. { rect.h } else { 0. });
    if w > 0. {
        r.rounded(Rect::new(rect.x, rect.y, w, rect.h), rect.h / 2., color);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn poster(
    r: &mut Renderer,
    icons: &Icons,
    rect: Rect,
    texture: Option<Texture>,
    title: &str,
    subtitle: &str,
    focused: bool,
    badge: Option<(&str, Color)>,
) {
    let art = Rect::new(rect.x, rect.y, rect.w, rect.w * 1.5);
    match texture {
        Some(t) => r.image(t, art, 12., TEXT),
        None => {
            r.rounded(art, 12., PANEL_HI);
            icons.draw(
                r,
                "film-outline",
                Rect::new(art.x + art.w / 2. - 32., art.y + art.h / 2. - 32., 64., 64.),
                FAINT,
            );
            let lines = wrap(r, title, SMALL, Weight::Semibold, art.w - 24., 3);
            for (i, line) in lines.iter().enumerate() {
                text(
                    r,
                    art.x + 12.,
                    art.y + (if badge.is_some() { 52. } else { 14. }) + i as f32 * 28.,
                    line,
                    SMALL,
                    Weight::Semibold,
                    MUTED,
                );
            }
        }
    }
    if let Some((label, color)) = badge {
        let w = r.measure(label, 18., Weight::Semibold) + 20.;
        let b = Rect::new(art.right() - w - 8., art.y + 8., w, 30.);
        r.rounded(b, 15., color.alpha(0.92));
        text(r, b.x + 10., b.y + 4., label, 18., Weight::Semibold, BG);
    }
    if focused {
        focus_ring(r, art, 12.);
    }
    let color = if focused { TEXT } else { MUTED };
    // Two lines for the title when the slot is tall enough, so bold titles are not cut short.
    let max_lines = if rect.h >= art.h + 100. { 2 } else { 1 };
    let lines = wrap(r, title, SMALL, Weight::Semibold, rect.w, max_lines);
    let mut y = art.bottom() + 10.;
    for line in &lines {
        fitted(r, rect.x, y, line, SMALL, Weight::Semibold, color, rect.w);
        y += 27.;
    }
    if !subtitle.is_empty() {
        fitted(
            r,
            rect.x,
            y + 2.,
            subtitle,
            19.,
            Weight::Regular,
            MUTED,
            rect.w,
        );
    }
}

/// A list row background; focused rows are lighter and ringed.
pub fn row(r: &mut Renderer, rect: Rect, focused: bool) {
    r.rounded(rect, 14., if focused { PANEL_HI } else { PANEL });
    if focused {
        focus_ring(r, rect, 14.);
    }
}

pub fn button(r: &mut Renderer, icons: &Icons, rect: Rect, icon: &str, label: &str, focused: bool) {
    let bg = if focused { TEXT } else { PANEL_HI };
    let fg = if focused { BG } else { TEXT };
    r.rounded(rect, rect.h / 2., bg);
    let tw = r.measure(label, BODY, Weight::Semibold);
    let icon_w = if icon.is_empty() { 0. } else { 40. };
    let x = rect.x + (rect.w - tw - icon_w) / 2.;
    if !icon.is_empty() {
        icons.draw(
            r,
            icon,
            Rect::new(x, rect.y + rect.h / 2. - 15., 30., 30.),
            fg,
        );
    }
    text(
        r,
        x + icon_w,
        rect.y + rect.h / 2. - 16.,
        label,
        BODY,
        Weight::Semibold,
        fg,
    );
}

/// Width a button needs for `label`.
pub fn button_width(r: &Renderer, icon: &str, label: &str) -> f32 {
    r.measure(label, BODY, Weight::Semibold) + if icon.is_empty() { 60. } else { 100. }
}

/// A row of pill tabs. Returns the total width.
pub fn tabs(
    r: &mut Renderer,
    x: f32,
    y: f32,
    labels: &[&str],
    selected: usize,
    focused: bool,
) -> f32 {
    let mut cx = x;
    for (i, label) in labels.iter().enumerate() {
        let w = r.measure(label, BODY, Weight::Semibold) + 48.;
        let rect = Rect::new(cx, y, w, 56.);
        super::hit(rect, super::zone::TABS, i);
        if i == selected {
            r.rounded(rect, 28., if focused { TEXT } else { PANEL_HI });
            text(
                r,
                cx + 24.,
                y + 13.,
                label,
                BODY,
                Weight::Semibold,
                if focused { BG } else { TEXT },
            );
        } else {
            text(r, cx + 24., y + 13., label, BODY, Weight::Semibold, MUTED);
        }
        cx += w + 12.;
    }
    cx - x
}

/// "Loading…", an error, or nothing. Returns true when something was drawn.
pub fn status(
    r: &mut Renderer,
    icons: &Icons,
    x: f32,
    y: f32,
    loading: bool,
    error: Option<&str>,
    has_data: bool,
) -> bool {
    if let Some(error) = error {
        icons.draw(r, "alert-circle-outline", Rect::new(x, y, 32., 32.), RED);
        fitted(r, x + 44., y + 2., error, BODY, Weight::Regular, RED, 1400.);
        return true;
    }
    if loading && !has_data {
        text(r, x, y + 2., "Loading…", BODY, Weight::Regular, MUTED);
        return true;
    }
    false
}

pub fn empty(r: &mut Renderer, icons: &Icons, x: f32, y: f32, icon: &str, message: &str) {
    icons.draw(r, icon, Rect::new(x, y, 40., 40.), FAINT);
    text(r, x + 56., y + 6., message, BODY, Weight::Regular, MUTED);
}

/// `-ln(0.7) * 60`: the per-second rate that gives 0.3 of the distance per frame at 60 fps.
const SCROLL_RATE: f32 = 21.4;

thread_local! {
    static FRAME_DT: Cell<f32> = const { Cell::new(1. / 60.) };
}

/// Seconds the current frame took, used by `Scroll::step`.
pub fn set_frame_dt(seconds: f32) {
    FRAME_DT.with(|dt| dt.set(seconds));
}

/// Smooth vertical (or horizontal) scrolling that keeps the focused item in view.
#[derive(Default, Clone, Copy)]
pub struct Scroll {
    pub offset: f32,
    target: f32,
}

impl Scroll {
    /// Keeps `[start, end)` inside a view of `size`, with a little context around it.
    pub fn follow(&mut self, start: f32, end: f32, size: f32) {
        let pad = 60f32.min(size / 4.);
        if start - pad < self.target {
            self.target = (start - pad).max(0.);
        } else if end + pad > self.target + size {
            self.target = end + pad - size;
        }
    }

    /// Scrolls to `target` (eased by `step`), for views that scroll by line rather than focus.
    pub fn to(&mut self, target: f32) {
        self.target = target.max(0.);
    }

    pub fn reset(&mut self) {
        self.offset = 0.;
        self.target = 0.;
    }

    /// Eases towards the target at the same speed whatever the frame rate. The main loop sets the
    /// frame time with `set_frame_dt`; without it a frame is taken as 1/60 s.
    pub fn step(&mut self) {
        // 0.3 per frame at 60 fps, expressed as a rate so slow frames catch up.
        let k = 1. - (-FRAME_DT.with(Cell::get).clamp(0., 0.1) * SCROLL_RATE).exp();
        self.offset += (self.target - self.offset) * k;
        if (self.target - self.offset).abs() < 0.5 {
            self.offset = self.target;
        }
    }
}

/// Grid navigation helper: moves `index` by arrow keys in a grid of `columns`.
pub fn grid_move(index: usize, len: usize, columns: usize, key: super::Key) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let columns = columns.max(1);
    match key {
        super::Key::Left if !index.is_multiple_of(columns) => Some(index - 1),
        super::Key::Right if index % columns + 1 < columns && index + 1 < len => Some(index + 1),
        super::Key::Up if index >= columns => Some(index - columns),
        super::Key::Down if index + columns < len => Some(index + columns),
        // Down from a partial last row lands on the last item.
        super::Key::Down if index / columns < (len - 1) / columns => Some(len - 1),
        super::Key::PageDown => Some((index + columns * 3).min(len - 1)),
        super::Key::PageUp => Some(index.saturating_sub(columns * 3)),
        _ => None,
    }
}

/// A QR code for `value`, drawn as dark modules on a white square with a quiet zone.
pub fn qr(r: &mut Renderer, rect: Rect, value: &str) {
    use qrcodegen::{QrCode, QrCodeEcc};
    let Ok(code) = QrCode::encode_text(value, QrCodeEcc::Medium) else {
        return;
    };
    let size = code.size();
    let quiet = 3;
    let cells = (size + quiet * 2) as f32;
    let cell = (rect.w.min(rect.h) / cells).floor().max(1.);
    let side = cell * cells;
    let origin_x = rect.x + (rect.w - side) / 2.;
    let origin_y = rect.y + (rect.h - side) / 2.;
    r.rounded(Rect::new(origin_x, origin_y, side, side), 12., TEXT);
    for y in 0..size {
        let mut x = 0;
        while x < size {
            if code.get_module(x, y) {
                // Merge horizontal runs into one quad.
                let start = x;
                while x < size && code.get_module(x, y) {
                    x += 1;
                }
                r.fill(
                    Rect::new(
                        origin_x + (start + quiet) as f32 * cell,
                        origin_y + (y + quiet) as f32 * cell,
                        (x - start) as f32 * cell,
                        cell,
                    ),
                    BG,
                );
            } else {
                x += 1;
            }
        }
    }
}

impl Icons {
    /// Registers `name` for a texture loaded under `source` in another set.
    pub fn alias(&mut self, name: &str, other: &Icons, source: &str) {
        if let Some(texture) = other.map.get(source) {
            self.map.insert(name.to_owned(), *texture);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::Key;

    #[test]
    fn scroll_easing_does_not_depend_on_the_frame_rate() {
        let run = |fps: f32| {
            set_frame_dt(1. / fps);
            let mut scroll = Scroll::default();
            scroll.follow(1000., 1100., 400.);
            for _ in 0..(fps / 10.) as usize {
                scroll.step();
            }
            set_frame_dt(1. / 60.);
            scroll.offset
        };
        // A tenth of a second at 30, 60 and 120 fps lands in the same place.
        let (a, b, c) = (run(30.), run(60.), run(120.));
        assert!((a - b).abs() < 1.5 && (c - b).abs() < 1.5, "{a} {b} {c}");
        // One 60 fps frame still moves 30% of the way.
        let mut scroll = Scroll::default();
        scroll.follow(1000., 1100., 400.);
        let target = scroll.target;
        scroll.step();
        assert!((scroll.offset - target * 0.3).abs() < 0.01 * target);
    }

    #[test]
    fn grid_navigation_stays_inside_the_grid() {
        assert_eq!(grid_move(0, 10, 4, Key::Left), None);
        assert_eq!(grid_move(3, 10, 4, Key::Right), None);
        assert_eq!(grid_move(5, 10, 4, Key::Down), Some(9));
        assert_eq!(grid_move(6, 10, 4, Key::Down), Some(9), "partial last row");
        assert_eq!(grid_move(9, 10, 4, Key::Down), None);
        assert_eq!(grid_move(4, 10, 4, Key::Up), Some(0));
    }
}
