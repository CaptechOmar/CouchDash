//! One torrent's details, drawn in the right two thirds of the qBittorrent page so the numbers
//! on the left stay in view: an overview of its state and totals, and its files with a check box
//! for each one to choose what gets downloaded.
use std::collections::{HashMap, HashSet};

use super::common::{list, list_move};
use super::qbittorrent::tone;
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
    /// Folders folded shut, by their path inside the torrent ("" is the root).
    collapsed: HashSet<String>,
    /// A click landed on a folder's arrow: the OK that follows folds it instead of ticking it.
    arrow_click: bool,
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
            collapsed: HashSet::new(),
            arrow_click: false,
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
        let rows = self.rows();
        let len = rows.len();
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
        let row = &rows[self.focus];
        match key {
            Key::Up if self.focus == 0 => self.buttons = true,
            Key::Right if row.folder => {
                self.collapsed.remove(&row.path);
            }
            Key::Left if row.folder && row.open => {
                self.collapsed.insert(row.path.clone());
            }
            Key::Left | Key::Back => return Out::Close,
            Key::Ok if self.arrow_click && row.folder => {
                self.arrow_click = false;
                if !self.collapsed.remove(&row.path) {
                    self.collapsed.insert(row.path.clone());
                }
            }
            Key::Ok => {
                // A folder ticks or unticks everything inside it.
                let (ids, wanted) = (row.ids.clone(), row.wanted < row.total);
                self.select(ctx, ids, wanted);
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
            zone::CONTENT | zone::ROWS if self.tab == Tab::Content => {
                self.buttons = false;
                self.focus = hit.index;
                self.arrow_click = hit.zone == zone::ROWS;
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
        let color = tone(t);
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
            ("State", t.label().to_owned(), color),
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
        let rows = tree(&files, &self.collapsed);
        self.focus = self.focus.min(rows.len().saturating_sub(1));
        let list_area = Rect::new(area.x, top + 100., area.w, 1040. - (top + 100.));
        let focused = (!self.buttons).then_some(self.focus);
        // The folders' arrows, registered after the rows so a click on one lands on it.
        let mut arrows: Vec<(Rect, usize)> = Vec::new();
        list(
            r,
            list_area,
            rows.len(),
            focused,
            &mut self.scroll,
            ROW,
            |r, rect, i, focused| {
                let row = &rows[i];
                widgets::row(r, rect, focused);
                let indent = row.depth as f32 * 36.;
                if row.folder {
                    let arrow =
                        Rect::new(rect.x + 10. + indent, rect.y + rect.h / 2. - 24., 48., 48.);
                    let icon = if row.open {
                        "arrow-down-outline"
                    } else {
                        "chevron-forward-outline"
                    };
                    ctx.icons.draw(
                        r,
                        icon,
                        Rect::new(arrow.x + 9., arrow.y + 9., 30., 30.),
                        TEXT,
                    );
                    arrows.push((arrow, i));
                }
                let box_rect =
                    Rect::new(rect.x + 62. + indent, rect.y + rect.h / 2. - 22., 44., 44.);
                if row.wanted == row.total {
                    r.rounded(box_rect, 10., ACCENT);
                    ctx.icons.draw(r, "checkmark-outline", box_rect, BG);
                } else if row.wanted > 0 {
                    // Some of what is inside: a filled box with a bar, not a tick.
                    r.rounded(box_rect, 10., ACCENT);
                    r.rounded(
                        Rect::new(box_rect.x + 11., box_rect.y + 19., 22., 6.),
                        3.,
                        BG,
                    );
                } else {
                    r.border(box_rect, 10., 3., MUTED);
                }
                let tint = if row.wanted > 0 { TEXT } else { MUTED };
                let text_x = rect.x + 124. + indent;
                let room = rect.w - 160. - indent;
                widgets::fitted(
                    r,
                    text_x,
                    rect.y + 10.,
                    &row.name,
                    BODY,
                    Weight::Semibold,
                    tint,
                    room,
                );
                widgets::fitted(
                    r,
                    text_x,
                    rect.y + 46.,
                    &row.detail(),
                    SMALL,
                    Weight::Regular,
                    MUTED,
                    room - 140.,
                );
                widgets::text_right(
                    r,
                    rect.right() - 28.,
                    rect.y + 46.,
                    &if row.wanted > 0 {
                        format!("{:.0} %", row.progress * 100.)
                    } else {
                        "Skipped".into()
                    },
                    SMALL,
                    Weight::Regular,
                    MUTED,
                );
                if row.wanted > 0 {
                    widgets::progress(
                        r,
                        Rect::new(text_x, rect.bottom() - 16., rect.right() - 28. - text_x, 8.),
                        row.progress,
                        if row.progress >= 1. { ACCENT } else { BLUE },
                    );
                }
            },
        );
        for (rect, i) in arrows {
            crate::ui::hit(rect, zone::ROWS, i);
        }
    }

    fn rows(&self) -> Vec<Row> {
        self.files
            .data
            .as_ref()
            .map_or_else(Vec::new, |f| tree(f, &self.collapsed))
    }
}

/// One line of the files list: a folder or a file.
#[derive(Debug, PartialEq)]
struct Row {
    depth: usize,
    name: String,
    /// The folder's path inside the torrent ("" for the root); empty for files.
    path: String,
    folder: bool,
    open: bool,
    size: i64,
    /// 0 to 1, over the selected files.
    progress: f64,
    wanted: usize,
    total: usize,
    /// The ids of the files in it (just its own for a file).
    ids: Vec<i64>,
    folders: usize,
}

impl Row {
    fn detail(&self) -> String {
        let size = format::bytes(self.size as f64);
        if !self.folder {
            return size;
        }
        let plural = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
        let mut parts = Vec::new();
        if self.folders > 0 {
            parts.push(plural(self.folders, "folder"));
        }
        parts.push(plural(self.total, "file"));
        format!("{size} · {}", parts.join(", "))
    }
}

#[derive(Default)]
struct Agg {
    ids: Vec<i64>,
    size: i64,
    size_wanted: i64,
    done: f64,
    wanted: usize,
    folders: usize,
}

/// The files as the folders they sit in, in order, leaving out whatever is inside a folded one.
/// With any folder at all, a "(root)" row holds everything, as in the web interface.
fn tree(files: &[File], collapsed: &HashSet<String>) -> Vec<Row> {
    let mut order: Vec<&File> = files.iter().collect();
    order.sort_by(|a, b| a.name.cmp(&b.name));
    let nested = order.iter().any(|f| f.name.contains('/'));
    // The folder paths above each file: the root, then each folder down to its own.
    let above = |name: &str| -> Vec<String> {
        let mut paths = Vec::new();
        if nested {
            paths.push(String::new());
        }
        let mut path = String::new();
        let parts: Vec<&str> = name.split('/').collect();
        for part in &parts[..parts.len() - 1] {
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(part);
            paths.push(path.clone());
        }
        paths
    };
    let mut aggs: HashMap<String, Agg> = HashMap::new();
    for f in &order {
        let paths = above(&f.name);
        for (n, path) in paths.iter().enumerate() {
            if !aggs.contains_key(path) {
                // A new folder: each folder above it gains one.
                for parent in &paths[..n] {
                    if let Some(a) = aggs.get_mut(parent) {
                        a.folders += 1;
                    }
                }
            }
            let a = aggs.entry(path.clone()).or_default();
            a.ids.push(f.index);
            a.size += f.size;
            if f.wanted {
                a.wanted += 1;
                a.size_wanted += f.size;
                a.done += f.progress * f.size as f64;
            }
        }
    }
    let mut rows = Vec::new();
    let mut emitted: HashSet<String> = HashSet::new();
    for f in &order {
        let paths = above(&f.name);
        let hidden = |upto: usize| paths[..upto].iter().any(|p| collapsed.contains(p));
        for (n, path) in paths.iter().enumerate() {
            if !emitted.insert(path.clone()) || hidden(n) {
                continue;
            }
            let a = &aggs[path];
            rows.push(Row {
                depth: n,
                name: if path.is_empty() {
                    "(root)".into()
                } else {
                    path.rsplit('/').next().unwrap_or(path).to_owned()
                },
                path: path.clone(),
                folder: true,
                open: !collapsed.contains(path),
                size: a.size,
                progress: if a.size_wanted > 0 {
                    a.done / a.size_wanted as f64
                } else {
                    0.
                },
                wanted: a.wanted,
                total: a.ids.len(),
                ids: a.ids.clone(),
                folders: a.folders,
            });
        }
        if !hidden(paths.len()) {
            rows.push(Row {
                depth: paths.len(),
                name: f.name.rsplit('/').next().unwrap_or(&f.name).to_owned(),
                path: String::new(),
                folder: false,
                open: false,
                size: f.size,
                progress: f.progress,
                wanted: usize::from(f.wanted),
                total: 1,
                ids: vec![f.index],
                folders: 0,
            });
        }
    }
    rows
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

    fn file(index: i64, name: &str, wanted: bool) -> File {
        File {
            index,
            name: name.into(),
            size: 10,
            progress: 0.5,
            wanted,
        }
    }

    #[test]
    fn folders_nest_and_fold() {
        let files = [
            file(0, "Movie/a.mkv", true),
            file(1, "Movie/Subs/en.srt", true),
            file(2, "Movie/Subs/fr.srt", false),
        ];
        let rows = tree(&files, &HashSet::new());
        let names: Vec<_> = rows.iter().map(|r| (r.depth, r.name.as_str())).collect();
        assert_eq!(
            names,
            [
                (0, "(root)"),
                (1, "Movie"),
                (2, "Subs"),
                (3, "en.srt"),
                (3, "fr.srt"),
                (2, "a.mkv")
            ]
            .map(|(d, n)| (d, n))
        );
        let subs = &rows[2];
        assert_eq!((subs.wanted, subs.total), (1, 2), "one of two is ticked");
        assert_eq!(rows[0].folders, 2);
        assert_eq!(rows[0].detail(), "30 B · 2 folders, 3 files");

        let folded: HashSet<String> = ["Movie/Subs".to_owned()].into();
        assert_eq!(tree(&files, &folded).len(), 4, "its files are hidden");
        let all: HashSet<String> = [String::new()].into();
        assert_eq!(tree(&files, &all).len(), 1, "only the root is left");
    }

    #[test]
    fn a_flat_torrent_has_no_root() {
        let rows = tree(&[file(0, "a.iso", true)], &HashSet::new());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].depth, 0);
    }

    #[test]
    fn a_missing_date_is_a_dash() {
        assert_eq!(day(-1), "—");
        assert!(day(1_700_000_000).contains("2023"));
    }
}
