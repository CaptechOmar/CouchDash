//! Open-source licences: everything that ships in the TV package, from About BrewDash. The list
//! comes from `licenses/third-party.json`, which `tools/third-party-licenses.mjs` generates from
//! `cargo metadata` and the fonts, icons, libraries and adapted code the package carries.
use super::common::{self, LIST_ROW};
use crate::graphics::renderer::{Rect, Renderer, Weight};
use crate::ui::{Action, Ctx, Hit, Key, Screen, theme::*, widgets};
use serde::Deserialize;
use std::sync::OnceLock;

const DATA: &str = include_str!("../../../licenses/third-party.json");

#[derive(Deserialize)]
pub struct Data {
    pub texts: Vec<String>,
    pub components: Vec<Component>,
}

#[derive(Deserialize)]
pub struct Component {
    pub name: String,
    pub version: String,
    pub license: String,
    pub kind: String,
    pub url: String,
    pub texts: Vec<TextRef>,
}

#[derive(Deserialize)]
pub struct TextRef {
    pub file: String,
    pub text: usize,
}

/// The generated list, parsed once.
pub fn data() -> &'static Data {
    static DATA_CELL: OnceLock<Data> = OnceLock::new();
    DATA_CELL.get_or_init(|| serde_json::from_str(DATA).expect("licenses/third-party.json parses"))
}

/// "Inter, Ionicons, Luma, SDL and 76 Rust crates": the About page's summary line.
pub fn summary() -> String {
    let d = data();
    let crates = d
        .components
        .iter()
        .filter(|c| c.kind == "Rust crate")
        .count();
    let named: Vec<&str> = d
        .components
        .iter()
        .filter(|c| !matches!(c.kind.as_str(), "Rust crate" | "This app"))
        .map(|c| c.name.as_str())
        .collect();
    format!("{} and {crates} Rust crates", named.join(", "))
}

const AREA_TOP: f32 = 250.;

/// The list of components. OK opens one's licence text.
#[derive(Default)]
pub struct Licences {
    focus: usize,
    scroll: widgets::Scroll,
}

impl Screen for Licences {
    fn point(&mut self, hit: Hit, _ctx: &mut Ctx) -> bool {
        if hit.zone == crate::ui::zone::CONTENT {
            self.focus = hit.index.min(data().components.len().saturating_sub(1));
            return true;
        }
        false
    }

    fn key(&mut self, key: Key, _ctx: &mut Ctx) -> Action {
        let len = data().components.len();
        if let Some(f) = common::list_move(self.focus, len, key) {
            self.focus = f;
            return Action::None;
        }
        match key {
            Key::Back | Key::Left => Action::Pop,
            Key::Ok if self.focus < len => Action::Push(Box::new(LicenceText::new(self.focus))),
            _ => Action::None,
        }
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        let x = CONTENT.x;
        let w = CONTENT.w;
        widgets::heading(r, x, TOP, "Open-source licences");
        widgets::text(
            r,
            x,
            TOP + 80.,
            "BrewDash includes the software, fonts and icons below. OK shows the licence text.",
            BODY,
            Weight::Regular,
            MUTED,
        );
        widgets::text_right(
            r,
            x + w,
            TOP + 80.,
            &format!("{} / {}", self.focus + 1, data().components.len()),
            SMALL,
            Weight::Regular,
            FAINT,
        );
        let area = Rect::new(x, AREA_TOP, w, 1080. - AREA_TOP - 40.);
        let components = &data().components;
        let icons = ctx.icons;
        common::list(
            r,
            area,
            components.len(),
            Some(self.focus),
            &mut self.scroll,
            LIST_ROW,
            |r, rect, i, focused| {
                let c = &components[i];
                widgets::row(r, rect, focused);
                let title = if c.version.is_empty() {
                    c.name.clone()
                } else {
                    format!("{} {}", c.name, c.version)
                };
                widgets::fitted(
                    r,
                    rect.x + 32.,
                    rect.y + 16.,
                    &title,
                    BODY,
                    Weight::Semibold,
                    TEXT,
                    rect.w * 0.5,
                );
                widgets::fitted(
                    r,
                    rect.x + 32.,
                    rect.y + 56.,
                    &c.url,
                    SMALL,
                    Weight::Regular,
                    MUTED,
                    rect.w * 0.5,
                );
                let right = rect.right() - 80.;
                widgets::text_right(
                    r,
                    right,
                    rect.y + 16.,
                    &c.license,
                    BODY,
                    Weight::Regular,
                    TEXT,
                );
                widgets::text_right(
                    r,
                    right,
                    rect.y + 56.,
                    &c.kind,
                    SMALL,
                    Weight::Regular,
                    MUTED,
                );
                icons.draw(
                    r,
                    "chevron-forward-outline",
                    Rect::new(rect.right() - 60., rect.y + rect.h / 2. - 16., 32., 32.),
                    if focused { TEXT } else { FAINT },
                );
            },
        );
    }
}

/// One component's licence files, word-wrapped and scrolled with the D-pad.
pub struct LicenceText {
    index: usize,
    /// Wrapped lines; worked out on the first draw, when text can be measured.
    lines: Vec<(String, bool)>,
    /// The first line shown.
    top: usize,
    scroll: widgets::Scroll,
}

const LINE: f32 = SMALL * 1.45;
const TEXT_TOP: f32 = 230.;
const TEXT_BOTTOM: f32 = 1080. - 90.;

impl LicenceText {
    pub fn new(index: usize) -> Self {
        Self {
            index,
            lines: Vec::new(),
            top: 0,
            scroll: widgets::Scroll::default(),
        }
    }

    fn page(&self) -> usize {
        (((TEXT_BOTTOM - TEXT_TOP) / LINE).floor() as usize).max(1)
    }

    fn last_top(&self) -> usize {
        self.lines.len().saturating_sub(self.page())
    }

    /// Splits the texts into screen lines. Paragraphs and blank lines are kept; long lines wrap.
    /// The flag marks file headings.
    fn layout(r: &Renderer, c: &Component, width: f32) -> Vec<(String, bool)> {
        let mut lines = Vec::new();
        for (n, t) in c.texts.iter().enumerate() {
            if n > 0 {
                lines.push((String::new(), false));
            }
            lines.push((t.file.clone(), true));
            lines.push((String::new(), false));
            let Some(text) = data().texts.get(t.text) else {
                continue;
            };
            for source in text.lines() {
                if source.trim().is_empty() {
                    lines.push((String::new(), false));
                } else {
                    lines.extend(
                        widgets::wrap(r, source, SMALL, Weight::Regular, width, usize::MAX)
                            .into_iter()
                            .map(|l| (l, false)),
                    );
                }
            }
        }
        lines
    }
}

impl Screen for LicenceText {
    fn key(&mut self, key: Key, _ctx: &mut Ctx) -> Action {
        let last = self.last_top();
        let page = self.page().saturating_sub(2).max(1);
        match key {
            Key::Back | Key::Left => return Action::Pop,
            Key::Up => self.top = self.top.saturating_sub(3),
            Key::Down => self.top = (self.top + 3).min(last),
            Key::PageUp => self.top = self.top.saturating_sub(page),
            Key::PageDown | Key::Ok => self.top = (self.top + page).min(last),
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, _ctx: &mut Ctx) {
        let c = &data().components[self.index];
        let x = CONTENT.x;
        let w = CONTENT.w;
        let text_w = w - 60.;
        if self.lines.is_empty() {
            self.lines = Self::layout(r, c, text_w);
        }
        let title = if c.version.is_empty() {
            c.name.clone()
        } else {
            format!("{} {}", c.name, c.version)
        };
        widgets::heading(r, x, TOP, &title);
        widgets::fitted(
            r,
            x,
            TOP + 80.,
            &format!("{} · {} · {}", c.kind, c.license, c.url),
            BODY,
            Weight::Regular,
            MUTED,
            w,
        );

        self.scroll.to(self.top as f32 * LINE);
        self.scroll.step();
        let view = TEXT_BOTTOM - TEXT_TOP;
        let area = Rect::new(x, TEXT_TOP, w, view);
        r.rounded(area.inset(-20.), RADIUS, PANEL);
        r.push_clip(area);
        let first = (self.scroll.offset / LINE).floor().max(0.) as usize;
        for (i, (line, heading)) in self.lines.iter().enumerate().skip(first) {
            let y = TEXT_TOP + i as f32 * LINE - self.scroll.offset;
            if y > TEXT_BOTTOM {
                break;
            }
            let (weight, color) = if *heading {
                (Weight::Semibold, TEXT)
            } else {
                (Weight::Regular, MUTED.mix(TEXT, 0.5))
            };
            widgets::text(r, x, y, line, SMALL, weight, color);
        }
        r.pop_clip();

        // Where we are in the text.
        let total = self.lines.len() as f32 * LINE;
        if total > view {
            let track = Rect::new(x + w - 8., TEXT_TOP, 6., view);
            r.rounded(track, 3., TRACK);
            let h = (view / total * view).max(40.);
            let y = TEXT_TOP + self.scroll.offset / (total - view).max(1.) * (view - h);
            r.rounded(Rect::new(track.x, y.min(TEXT_BOTTOM - h), 6., h), 3., TEXT);
        }
        widgets::text(
            r,
            x,
            1080. - 56.,
            "Up and Down scroll, OK pages down, Back returns to the list.",
            SMALL,
            Weight::Regular,
            FAINT,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_generated_list_parses_and_every_entry_has_its_text() {
        let d = data();
        assert!(d.components.len() > 10);
        for c in &d.components {
            assert!(!c.texts.is_empty(), "{} has no licence text", c.name);
            for t in &c.texts {
                let text = d.texts.get(t.text).expect("text index in range");
                assert!(!text.trim().is_empty(), "{} {} is empty", c.name, t.file);
            }
        }
        for name in ["BrewDash", "Luma", "SDL", "Inter", "Ionicons", "CouchDash"] {
            assert!(
                d.components.iter().any(|c| c.name == name),
                "{name} missing from the licence list"
            );
        }
    }

    #[test]
    fn the_about_summary_names_the_bundled_material() {
        let s = summary();
        assert!(
            s.starts_with("CouchDash, Luma, SDL, Inter, Ionicons and "),
            "{s}"
        );
        assert!(s.ends_with(" Rust crates"), "{s}");
    }
}
