//! Reusable drawing pieces: cards, posters, rows, buttons, tabs, bars and scrolling.
use super::theme::*;
use crate::graphics::renderer::{Color, Rect, Renderer, Texture, Weight};
use std::collections::HashMap;

pub struct Icons {
    map: HashMap<String, Texture>,
    /// How far each picture's visible shape sits below the middle of its square, as a share of
    /// its height (negative: above).
    drop: HashMap<String, f32>,
}

impl Icons {
    pub fn load(dir: &std::path::Path, renderer: &mut Renderer) -> Self {
        let mut map = HashMap::new();
        let mut drop = HashMap::new();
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
                    drop.insert(name.to_owned(), visible_drop(&rgba));
                }
            }
        }
        Self { map, drop }
    }

    /// Loads country flags (`xx.png`, `xx` an ISO 3166-1 code) as `flag-xx`.
    pub fn load_flags(&mut self, dir: &std::path::Path, renderer: &mut Renderer) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(code) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if path.extension().and_then(|e| e.to_str()) != Some("png") || code.len() != 2 {
                continue;
            }
            if let Ok(image) = image::open(&path) {
                let rgba = image.to_rgba8();
                let texture = renderer.upload(rgba.width(), rgba.height(), rgba.as_raw());
                self.map.insert(format!("flag-{code}"), texture);
            }
        }
    }

    pub fn get(&self, name: &str) -> Option<Texture> {
        self.map.get(name).copied()
    }

    pub fn empty() -> Self {
        Self {
            map: HashMap::new(),
            drop: HashMap::new(),
        }
    }

    /// Like [`Icons::draw`], but moved so the shape you can see, not its square, is centred on
    /// `rect` vertically: icons whose drawing sits low or high in the square then line up.
    pub fn draw_centred(&self, r: &mut Renderer, name: &str, rect: Rect, color: Color) {
        let shift = self.drop.get(name).copied().unwrap_or(0.) * rect.h;
        self.draw(
            r,
            name,
            Rect::new(rect.x, rect.y - shift, rect.w, rect.h),
            color,
        );
    }

    pub fn draw(&self, r: &mut Renderer, name: &str, rect: Rect, color: Color) {
        if let Some(texture) = self.map.get(name) {
            r.icon(*texture, rect, color);
        }
    }
}

/// How far below the middle of the picture the middle of its visible pixels is, as a share of its
/// height.
fn visible_drop(rgba: &image::RgbaImage) -> f32 {
    let h = rgba.height().max(1);
    let (mut top, mut bottom) = (h, 0);
    for (_, y, px) in rgba.enumerate_pixels() {
        if px[3] > 40 {
            top = top.min(y);
            bottom = bottom.max(y);
        }
    }
    if bottom < top {
        return 0.;
    }
    ((top + bottom) as f32 / 2. + 0.5 - h as f32 / 2.) / h as f32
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
/// The frosted-glass panel every card shares: the page's glow shows through it.
pub fn frost(r: &mut Renderer, rect: Rect) {
    glass(r, rect, RADIUS, 0.42, 0.1, 0.03);
    r.border(rect, RADIUS, 2., TEXT.alpha(0.16));
}

/// A dark tint with a light gradient over it, drawn as one quad instead of two. The result is
/// the same as drawing the tint and then the gradient, but costs the TV half the fill work.
pub fn glass(r: &mut Renderer, rect: Rect, radius: f32, tint: f32, top: f32, bottom: f32) {
    let merged = |light: f32| {
        let alpha = light + tint * (1. - light);
        let mix = |under: f32, over: f32| (over * light + under * tint * (1. - light)) / alpha;
        Color(
            mix(BG.0, TEXT.0),
            mix(BG.1, TEXT.1),
            mix(BG.2, TEXT.2),
            alpha,
        )
    };
    r.gradient(rect, radius, merged(top), merged(bottom));
}

pub fn card(
    r: &mut Renderer,
    icons: &Icons,
    rect: Rect,
    icon: &str,
    from: &str,
    title: &str,
) -> f32 {
    frost(r, rect);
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
    r.rounded(Rect::new(x, y, 80., 5.), 2.5, ACCENT);
    text(r, x, y + 16., title, TITLE, Weight::Semibold, TEXT);
}

/// A page heading with the app's sidebar icon before the title.
pub fn app_heading(r: &mut Renderer, icons: &Icons, x: f32, y: f32, icon: &str, title: &str) {
    r.rounded(Rect::new(x, y, 80., 5.), 2.5, ACCENT);
    icons.draw(r, icon, Rect::new(x, y + 16., 50., 50.), TEXT);
    text(r, x + 68., y + 16., title, TITLE, Weight::Semibold, TEXT);
}

/// The dashboard's heading: the app logo, large, and its name, with no accent bar.
pub fn brand_heading(r: &mut Renderer, icons: &Icons, x: f32, y: f32, icon: &str, title: &str) {
    icons.draw(r, icon, Rect::new(x, y - 14., 92., 92.), TEXT);
    text(r, x + 86., y + 14., title, TITLE, Weight::Semibold, TEXT);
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
    poster_with(
        r, icons, rect, texture, title, subtitle, focused, badge, true,
    );
}

/// Like `poster`, but the caller can draw the focus border itself (`ring` false), for example to
/// animate it from one poster to the next.
#[allow(clippy::too_many_arguments)]
pub fn poster_with(
    r: &mut Renderer,
    icons: &Icons,
    rect: Rect,
    texture: Option<Texture>,
    title: &str,
    subtitle: &str,
    focused: bool,
    badge: Option<(&str, Color)>,
    ring: bool,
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
    if focused && ring {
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

/// A list row background: frosted glass like the cards; a focused row is lighter with a
/// brighter edge.
pub fn row(r: &mut Renderer, rect: Rect, focused: bool) {
    let radius = RADIUS.min(rect.h / 2.);
    let (top, bottom, edge) = if focused {
        (0.2, 0.1, 0.55)
    } else {
        (0.1, 0.03, 0.16)
    };
    glass(r, rect, radius, 0.42, top, bottom);
    r.border(rect, radius, 2., TEXT.alpha(edge));
}

pub fn button(r: &mut Renderer, icons: &Icons, rect: Rect, icon: &str, label: &str, focused: bool) {
    // Glass: a see-through tint and a soft edge, solid light when focused.
    let fg = if focused { BG } else { TEXT };
    let radius = BUTTON_RADIUS.min(rect.h / 2.);
    if focused {
        r.rounded(rect, radius, TEXT.alpha(0.92));
    } else {
        r.rounded(rect, radius, BG.alpha(0.35));
        r.rounded(rect, radius, TEXT.alpha(0.12));
        r.border(rect, radius, 1.5, TEXT.alpha(0.16));
    }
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

/// Smooth vertical (or horizontal) scrolling that keeps the focused item in view.
#[derive(Default, Clone, Copy)]
pub struct Scroll {
    pub offset: f32,
    target: f32,
    /// How fast the view is moving, so a new target bends the motion instead of restarting it.
    velocity: f32,
    last: Option<std::time::Instant>,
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

    /// Moves the view to `y` (clamped to zero), easing there.
    pub fn to(&mut self, y: f32) {
        self.target = y.max(0.);
    }

    pub fn reset(&mut self) {
        self.offset = 0.;
        self.target = 0.;
        self.velocity = 0.;
        self.last = None;
    }

    /// Glides towards the target like a critically damped spring: it speeds up gently, slows
    /// into place without overshooting, and keeps its speed when the target changes (key
    /// repeats flow together). The exact solution, so any frame rate gives the same motion.
    pub fn step(&mut self) {
        let now = std::time::Instant::now();
        let dt = self
            .last
            .map_or(1. / 60., |t| now.duration_since(t).as_secs_f32());
        self.last = Some(now);
        let dt = super::step_dt(dt);
        let w = SCROLL_STIFFNESS.sqrt();
        let e = (-w * dt).exp();
        let x = self.offset - self.target;
        let b = self.velocity + w * x;
        self.offset = self.target + (x + b * dt) * e;
        self.velocity = (self.velocity - w * b * dt) * e;
        if (self.target - self.offset).abs() < 0.25 && (self.velocity * dt).abs() < 0.25 {
            self.offset = self.target;
            self.velocity = 0.;
        } else {
            super::busy();
        }
    }
}

/// The spring stiffness of page scrolling (settles in about half a second).
const SCROLL_STIFFNESS: f32 = 170.;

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
    fn grid_navigation_stays_inside_the_grid() {
        assert_eq!(grid_move(0, 10, 4, Key::Left), None);
        assert_eq!(grid_move(3, 10, 4, Key::Right), None);
        assert_eq!(grid_move(5, 10, 4, Key::Down), Some(9));
        assert_eq!(grid_move(6, 10, 4, Key::Down), Some(9), "partial last row");
        assert_eq!(grid_move(9, 10, 4, Key::Down), None);
        assert_eq!(grid_move(4, 10, 4, Key::Up), Some(0));
    }
}
