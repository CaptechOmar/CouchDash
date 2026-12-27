//! One torrent's details, drawn in the right two thirds of the qBittorrent page so the numbers
//! on the left stay in view: an overview of its state and totals, and its files with a check box
//! for each one to choose what gets downloaded.
use super::common::{list, list_move};
use super::qbittorrent::phase_color;
use crate::core::config::ServiceKind;
use crate::domain::qbittorrent::{self, File, Properties, Torrent};
use crate::graphics::renderer::{Color, Rect, Renderer, Weight};
use crate::ui::{
    Ctx, Hit, Key, format,
    jobs::Loader,
    theme::*,
    widgets::{self, Scroll},
    zone,
};

const KIND: ServiceKind = ServiceKind::Qbittorrent;
const ROW: f32 = 104.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Overview,
    Content,
}

/// What the page does with a key: keep going, or give the right side back to the list.
#[derive(PartialEq, Eq, Debug)]
pub enum Out {
    Stay,
    Close,
}

pub struct Detail {
    pub hash: String,
    tab: Tab,
    props: Loader<Properties>,
    files: Loader<Vec<File>>,
    /// The focused file, or the buttons above the files when `buttons` is set.
    focus: usize,
    buttons: bool,
    button: usize,
    scroll: Scroll,
}

impl Detail {
    pub fn new(hash: String, tab: Tab) -> Self {
        Self {
            hash,
            tab,
            props: Loader::default(),
            files: Loader::default(),
            focus: 0,
            buttons: false,
            button: 0,
            scroll: Scroll::default(),
        }
    }

    pub fn update(&mut self, ctx: &mut Ctx) {
        self.props.poll(ctx.jobs);
        self.files.poll(ctx.jobs);
        if !ctx.configured(KIND) {
            return;
        }
        // The overview shows how many files are selected, so it reads the files too.
        if self.tab == Tab::Overview && self.props.due(ctx.jobs, ctx.time, 3.) {
            let (c, hash) = (ctx.config(KIND).clone(), self.hash.clone());
            self.props.request(ctx.jobs, ctx.time, move |t| {
                qbittorrent::properties(t, &c, &hash)
            });
        }
        if self.files.due(ctx.jobs, ctx.time, 4.) {
            let (c, hash) = (ctx.config(KIND).clone(), self.hash.clone());
            self.files.request(ctx.jobs, ctx.time, move |t| {
                qbittorrent::files(t, &c, &hash)
            });
        }
    }

    fn select(&mut self, ctx: &mut Ctx, ids: Vec<i64>, wanted: bool) {
        if ids.is_empty() {
            return;
        }
        // Show the change at once; the next read from the server confirms it.
        if let Some(files) = self.files.data.as_mut() {
            for f in files.iter_mut().filter(|f| ids.contains(&f.index)) {
                f.wanted = wanted;
            }
        }
        let (c, hash) = (ctx.config(KIND).clone(), self.hash.clone());
        ctx.jobs
            .action(if wanted { "Selected" } else { "Deselected" }, move |t| {
                qbittorrent::set_wanted(t, &c, &hash, &ids, wanted)
            });
    }

    pub fn key(&mut self, key: Key, ctx: &mut Ctx) -> Out {
        if self.tab == Tab::Overview {
            return match key {
                Key::Back | Key::Left => Out::Close,
                _ => Out::Stay,
            };
        }
        let len = self.files.data.as_ref().map_or(0, Vec::len);
        if self.buttons || len == 0 {
            match key {
                Key::Back => return Out::Close,
                Key::Left if self.button == 0 => return Out::Close,
                Key::Left => self.button -= 1,
                Key::Right => self.button = (self.button + 1).min(1),
                Key::Down if len > 0 => self.buttons = false,
                Key::Ok => {
                    let ids = self
                        .files
                        .data
                        .iter()
                        .flatten()
                        .filter(|f| f.wanted == (self.button == 1))
                        .map(|f| f.index)
                        .collect();
                    self.select(ctx, ids, self.button == 0);
                }
                _ => {}
            }
            return Out::Stay;
        }
        self.focus = self.focus.min(len - 1);
        match key {
            Key::Up if self.focus == 0 => self.buttons = true,
            Key::Left | Key::Back => return Out::Close,
            Key::Ok => {
                if let Some(f) = self.files.data.as_ref().map(|v| v[self.focus].clone()) {
                    self.select(ctx, vec![f.index], !f.wanted);
                }
            }
            other => {
                if let Some(next) = list_move(self.focus, len, other) {
                    self.focus = next;
                }
            }
        }
        Out::Stay
    }

    pub fn point(&mut self, hit: Hit) -> bool {
        match hit.zone {
            zone::BUTTONS if self.tab == Tab::Content => {
                self.buttons = true;
                self.button = hit.index;
                true
            }
            zone::CONTENT if self.tab == Tab::Content => {
                self.buttons = false;
                self.focus = hit.index;
                true
            }
            _ => false,
        }
    }

    pub fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx, area: Rect, torrent: Option<&Torrent>) {
        let Some(t) = torrent else {
            widgets::text(
                r,
                area.x,
                area.y + 20.,
                "This torrent is gone",
                BODY,
                Weight::Regular,
                MUTED,
            );
            return;
        };
        let label = if self.tab == Tab::Overview {
            "Overview"
        } else {
            "Content"
        };
        widgets::text_right(
            r,
            area.right(),
            area.y + 4.,
            label,
            SMALL,
            Weight::Regular,
            MUTED,
        );
        widgets::fitted(
            r,
            area.x,
            area.y,
            &t.name,
            BODY + 4.,
            Weight::Semibold,
            TEXT,
            area.w - 200.,
        );
        match self.tab {
            Tab::Overview => self.overview(r, area, t),
            Tab::Content => self.content(r, ctx, area, t),
        }
    }

    fn overview(&mut self, r: &mut Renderer, area: Rect, t: &Torrent) {
        let props = self.props.data.clone().unwrap_or_default();
        let have_props = self.props.data.is_some();
        widgets::fitted(
            r,
            area.x,
            area.y + 46.,
            &t.hash,
            SMALL,
            Weight::Regular,
            MUTED,
            area.w,
        );

        // The progress card: the percentage, the speeds, the bar and the pieces.
        let card = Rect::new(area.x, area.y + 100., area.w, 124.);
        widgets::frost(r, card);
        let color = phase_color(t.phase());
        widgets::text(
            r,
            card.x + 24.,
            card.y + 12.,
            &format!("{:.1} %", t.progress * 100.),
            H2,
            Weight::Semibold,
            color,
        );
        widgets::text_right(
            r,
            card.right() - 24.,
            card.y + 16.,
            &format!(
                "↓ {}    ↑ {}",
                format::speed(t.down as f64),
                format::speed(t.up as f64)
            ),
            BODY,
            Weight::Regular,
            TEXT,
        );
        widgets::progress(
            r,
            Rect::new(card.x + 24., card.y + 68., card.w - 48., 10.),
            t.progress,
            color,
        );
        let pieces = if have_props && props.pieces_num > 0 {
            format!(
                "{} / {} pieces ({})",
                props.pieces_have,
                props.pieces_num,
                format::bytes(props.piece_size as f64)
            )
        } else {
            "Pieces …".into()
        };
        widgets::text(
            r,
            card.x + 24.,
            card.y + 88.,
            &pieces,
            SMALL,
            Weight::Regular,
            MUTED,
        );

        let files = self.files.data.as_ref();
        let selected = files.map_or("…".to_owned(), |f| {
            format!("{} / {}", f.iter().filter(|f| f.wanted).count(), f.len())
        });
        let dash = |v: String| if v.is_empty() { "—".to_owned() } else { v };
        let after_props = |v: String| if have_props { v } else { "…".into() };
        let cells: [(&str, String, Color); 12] = [
            ("State", t.phase().label().to_owned(), color),
            (
                "Category",
                if t.category.is_empty() {
                    "(Uncategorized)".into()
                } else {
                    t.category.clone()
                },
                TEXT,
            ),
            ("Tracker", dash(tracker_host(&t.tracker)), TEXT),
            (
                "Tags",
                if t.tags.is_empty() {
                    "(Untagged)".into()
                } else {
                    t.tags.clone()
                },
                TEXT,
            ),
            ("Selected files", selected, TEXT),
            (
                "Selected size",
                format!(
                    "{} / {}",
                    format::bytes(t.size as f64),
                    format::bytes(t.total_size.max(t.size) as f64)
                ),
                TEXT,
            ),
            ("Ratio", format!("{:.2}", t.ratio.max(0.)), TEXT),
            ("Downloaded", format::bytes(t.downloaded as f64), BLUE),
            ("Uploaded", format::bytes(t.uploaded as f64), ACCENT),
            (
                "Download speed average",
                after_props(format::speed(props.avg_down as f64)),
                TEXT,
            ),
            (
                "Upload speed average",
                after_props(format::speed(props.avg_up as f64)),
                TEXT,
            ),
            ("Added", after_props(day(props.added)), TEXT),
        ];
        let gap = 14.;
        let w = (area.w - 2. * gap) / 3.;
        let top = card.bottom() + 20.;
        for (n, (label, value, color)) in cells.iter().enumerate() {
            let rect = Rect::new(
                area.x + (n % 3) as f32 * (w + gap),
                top + (n / 3) as f32 * (88. + gap),
                w,
                88.,
            );
            cell(r, rect, label, value, *color);
        }
        let mut y = top + 4. * (88. + gap);
        for (label, value) in [
            ("Save path", &t.save_path),
            ("Content path", &t.content_path),
        ] {
            cell(
                r,
                Rect::new(area.x, y, area.w, 88.),
                label,
                &dash(value.clone()),
                TEXT,
            );
            y += 88. + gap;
        }
    }

    fn content(&mut self, r: &mut Renderer, ctx: &mut Ctx, area: Rect, t: &Torrent) {
        let _ = t;
        let top = area.y + 56.;
        let focus = if self.buttons {
            self.button
        } else {
            usize::MAX
        };
        let mut x = area.x;
        for (n, (icon, label)) in [
            ("checkmark-outline", "Select all"),
            ("close-outline", "Deselect all"),
        ]
        .into_iter()
        .enumerate()
        {
            let w = widgets::button_width(r, icon, label);
            let rect = Rect::new(x, top, w, 72.);
            widgets::button(r, ctx.icons, rect, icon, label, n == focus);
            crate::ui::hit(rect, zone::BUTTONS, n);
            x += w + 20.;
        }
        let Some(files) = self.files.data.clone() else {
            widgets::status(
                r,
                ctx.icons,
                area.x,
                top + 100.,
                true,
                self.files.error.as_deref(),
                false,
            );
            return;
        };
        let (on, total) = (files.iter().filter(|f| f.wanted).count(), files.len());
        let size: i64 = files.iter().filter(|f| f.wanted).map(|f| f.size).sum();
        widgets::text_right(
            r,
            area.right(),
            top + 22.,
            &format!("{on} of {total} selected · {}", format::bytes(size as f64)),
            SMALL,
            Weight::Regular,
            MUTED,
        );
        if files.is_empty() {
            widgets::text(
                r,
                area.x,
                top + 110.,
                "No files yet",
                BODY,
                Weight::Regular,
                MUTED,
            );
            return;
        }
        self.focus = self.focus.min(files.len() - 1);
        let list_area = Rect::new(area.x, top + 100., area.w, 1040. - (top + 100.));
        let focused = (!self.buttons).then_some(self.focus);
        list(
            r,
            list_area,
            files.len(),
            focused,
            &mut self.scroll,
            ROW,
            |r, rect, i, focused| {
                let f = &files[i];
                widgets::row(r, rect, focused);
                let box_rect = Rect::new(rect.x + 26., rect.y + rect.h / 2. - 22., 44., 44.);
                if f.wanted {
                    r.rounded(box_rect, 10., ACCENT);
                    ctx.icons.draw(r, "checkmark-outline", box_rect, BG);
                } else {
                    r.border(box_rect, 10., 3., MUTED);
                }
                let (folder, name) = f.name.rsplit_once('/').unwrap_or(("", &f.name));
                let tint = if f.wanted { TEXT } else { MUTED };
                widgets::fitted(
                    r,
                    rect.x + 94.,
                    rect.y + 10.,
                    name,
                    BODY,
                    Weight::Semibold,
                    tint,
                    rect.w - 130.,
                );
                let detail = if folder.is_empty() {
                    format::bytes(f.size as f64)
                } else {
                    format!("{} · {folder}", format::bytes(f.size as f64))
                };
                widgets::fitted(
                    r,
                    rect.x + 94.,
                    rect.y + 46.,
                    &detail,
                    SMALL,
                    Weight::Regular,
                    MUTED,
                    rect.w - 270.,
                );
                widgets::text_right(
                    r,
                    rect.right() - 28.,
                    rect.y + 46.,
                    &if f.wanted {
                        format!("{:.0} %", f.progress * 100.)
                    } else {
                        "Skipped".into()
                    },
                    SMALL,
                    Weight::Regular,
                    MUTED,
                );
                if f.wanted {
                    widgets::progress(
                        r,
                        Rect::new(rect.x + 94., rect.bottom() - 16., rect.w - 122., 8.),
                        f.progress,
                        if f.progress >= 1. { ACCENT } else { BLUE },
                    );
                }
            },
        );
    }
}

/// A labelled value in a glass card.
fn cell(r: &mut Renderer, rect: Rect, label: &str, value: &str, color: Color) {
    widgets::frost(r, rect);
    widgets::text(
        r,
        rect.x + 22.,
        rect.y + 10.,
        label,
        SMALL,
        Weight::Regular,
        MUTED,
    );
    widgets::fitted(
        r,
        rect.x + 22.,
        rect.y + 44.,
        value,
        BODY,
        Weight::Semibold,
        color,
        rect.w - 44.,
    );
}

/// "tracker.example.org:6969" out of "udp://tracker.example.org:6969/announce".
fn tracker_host(url: &str) -> String {
    let rest = url.split_once("//").map_or(url, |(_, rest)| rest);
    rest.split('/').next().unwrap_or_default().to_owned()
}

/// "5 Mar 2026" from Unix seconds; a dash when there is no date.
fn day(seconds: i64) -> String {
    if seconds <= 0 {
        return "—".into();
    }
    time::OffsetDateTime::from_unix_timestamp(seconds)
        .map(|d| d.to_offset(format::local_offset()).date())
        .map_or("—".into(), |d| {
            format!("{} {}", format::short_date(d), d.year())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tracker_is_shown_by_its_host() {
        assert_eq!(
            tracker_host("udp://tracker.example.org:6969/announce"),
            "tracker.example.org:6969"
        );
        assert_eq!(tracker_host(""), "");
    }

    #[test]
    fn a_missing_date_is_a_dash() {
        assert_eq!(day(-1), "—");
        assert!(day(1_700_000_000).contains("2023"));
    }
}
