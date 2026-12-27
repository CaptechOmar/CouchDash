//! dashdot: live CPU, memory, storage and network cards. dashdot only reports the current
//! reading, so the charts are built from what this screen has seen while it was open.
use super::common::{not_set_up, not_set_up_key};
use super::stats;
use crate::core::config::ServiceKind;
use crate::domain::dashdot::{self, Info, Load};
use crate::graphics::renderer::{Rect, Renderer, Weight};
use crate::ui::{Action, Ctx, Key, Screen, format, jobs::Loader, theme::*, widgets};

const KIND: ServiceKind = ServiceKind::Dashdot;
/// Readings kept per chart (one every few seconds).
const KEEP: usize = 90;

fn push(history: &mut Vec<f64>, value: Option<f64>) {
    if let Some(v) = value {
        history.push(v);
        if history.len() > KEEP {
            history.remove(0);
        }
    }
}

fn percent(used: f64, total: f64) -> Option<f64> {
    (total > 0.).then(|| (used / total * 100.).clamp(0., 100.))
}

#[derive(Default)]
pub struct Dashdot {
    info: Loader<Info>,
    load: Loader<Load>,
    cpu: Vec<f64>,
    ram: Vec<f64>,
    down: Vec<f64>,
    up: Vec<f64>,
}

impl Screen for Dashdot {
    fn update(&mut self, ctx: &mut Ctx) {
        self.info.poll(ctx.jobs);
        if self.load.poll(ctx.jobs)
            && let Some(l) = &self.load.data
        {
            let total = self.info.data.as_ref().map_or(0., |i| i.ram_total);
            let first = self.cpu.is_empty();
            if first {
                // dashdot keeps its own recent memory and network readings: start the charts from
                // them, so the page opens on a drawn line rather than a single wide bar.
                for u in l.ram_history.iter().rev().skip(1).rev() {
                    push(&mut self.ram, percent(*u, total));
                }
                for (up, down) in l.net_history.iter().rev().skip(1).rev() {
                    push(&mut self.down, Some(*down));
                    push(&mut self.up, Some(*up));
                }
            }
            push(&mut self.cpu, l.cpu);
            push(&mut self.ram, l.ram.and_then(|u| percent(u, total)));
            push(&mut self.down, l.down);
            push(&mut self.up, l.up);
            if first {
                // A line needs two points: repeat the first reading where there is no history.
                for h in [&mut self.cpu, &mut self.ram, &mut self.down, &mut self.up] {
                    if h.len() == 1 {
                        h.push(h[0]);
                    }
                }
            }
        }
        if !ctx.configured(KIND) {
            return;
        }
        if self.info.due(ctx.jobs, ctx.time, 60.) {
            let c = ctx.config(KIND).clone();
            self.info
                .request(ctx.jobs, ctx.time, move |t| dashdot::info(t, &c));
        }
        // Read quickly while the charts fill, then settle to one reading every few seconds.
        let pace = if self.cpu.len() < 12 { 1. } else { 3. };
        if self.load.due(ctx.jobs, ctx.time, pace) {
            let c = ctx.config(KIND).clone();
            self.load
                .request(ctx.jobs, ctx.time, move |t| dashdot::load(t, &c));
        }
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        if !ctx.configured(KIND) {
            return not_set_up_key(key);
        }
        match key {
            Key::Left | Key::Back => Action::FocusRail,
            _ => Action::None,
        }
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        widgets::app_heading(r, ctx.icons, content().x, TOP, "nav-dashdot", "dashdot");
        if !ctx.configured(KIND) {
            not_set_up(r, ctx, KIND, 220.);
            return;
        }
        let Some(load) = self.load.data.clone() else {
            widgets::status(
                r,
                ctx.icons,
                content().x,
                200.,
                true,
                self.load.error.as_deref(),
                false,
            );
            return;
        };
        let info = self.info.data.clone().unwrap_or_default();
        let (label, color) = match &self.load.error {
            Some(_) => ("Not reachable", RED),
            None => ("Live", ACCENT),
        };
        stats::pill(r, label, color);

        let gap = 24.;
        let h = (1040. - 170. - gap) / 2.;
        // Three columns above (the system card, processor and memory), two halves below
        // (storage and network).
        let cell = |col: f32, row: f32, cols: f32| {
            let w = (content().w - (cols - 1.) * gap) / cols;
            Rect::new(content().x + col * (w + gap), 170. + row * (h + gap), w, h)
        };
        let chart = |rect: Rect, body: f32| {
            Rect::new(
                rect.x + 30.,
                body + 56.,
                rect.w - 60.,
                rect.bottom() - body - 90.,
            )
        };
        let weight = Weight::Regular;

        self.system(r, ctx, cell(0., 0., 3.), &info);

        // CPU
        let rect = cell(1., 0., 3.);
        let body = widgets::card(r, ctx.icons, rect, "mdi-cpu-64-bit", "", "Processor");
        Self::title_note(r, rect, "Processor", &info.cpu);
        let value = load.cpu.map_or("–".into(), |v| format!("{v:.0}%"));
        // One line: the usage, the temperature and the cores sit on the same baseline.
        let line = body - 4.;
        let on_line = |size: f32| line + 0.75 * (H2 - size);
        widgets::text(
            r,
            rect.x + 30.,
            line,
            &value,
            H2,
            Weight::Semibold,
            DASH_CPU,
        );
        if let Some(temp) = load.temp {
            let x = rect.x + 30. + r.measure(&value, H2, Weight::Semibold) + 30.;
            widgets::text(
                r,
                x,
                on_line(BODY),
                &format!("{temp:.0}°C"),
                BODY,
                Weight::Semibold,
                ORANGE,
            );
        }
        let cores = if info.threads > 0 {
            format!("{} cores · {} threads", info.cores, info.threads)
        } else {
            String::new()
        };
        widgets::text_right(
            r,
            rect.right() - 30.,
            on_line(SMALL),
            &cores,
            SMALL,
            weight,
            MUTED,
        );
        stats::area_chart(r, chart(rect, body), &self.cpu, Some(100.), DASH_CPU);

        // Memory
        let rect = cell(2., 0., 3.);
        let body = widgets::card(r, ctx.icons, rect, "mdi-memory", "", "Memory");
        let modules = [info.ram_brand.as_str(), info.ram_type.as_str()]
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        Self::title_note(r, rect, "Memory", &modules);
        let used = load.ram.map_or("–".into(), format::bytes);
        widgets::text(
            r,
            rect.x + 30.,
            body - 4.,
            &used,
            H2,
            Weight::Semibold,
            DASH_MEMORY,
        );
        if info.ram_total > 0. {
            let of = format!("of {}", format::bytes(info.ram_total));
            widgets::text_right(r, rect.right() - 30., body + 2., &of, SMALL, weight, MUTED);
        }
        stats::area_chart(r, chart(rect, body), &self.ram, Some(100.), DASH_MEMORY);

        // Storage: no history, a gauge per the total.
        let rect = cell(0., 1., 2.);
        let body = widgets::card(r, ctx.icons, rect, "mdi-harddisk", "", "Storage");
        let used = load.storage.map_or("–".into(), format::bytes);
        widgets::text(
            r,
            rect.x + 30.,
            body - 4.,
            &used,
            H2,
            Weight::Semibold,
            ORANGE,
        );
        if info.storage_total > 0. {
            let of = format!("of {}", format::bytes(info.storage_total));
            widgets::text_right(r, rect.right() - 30., body + 2., &of, SMALL, weight, MUTED);
        }
        // Every drive on its own line.
        let drive_area = Rect::new(
            rect.x + 30.,
            body + 70.,
            rect.w - 60.,
            rect.bottom() - body - 90.,
        );
        let rows = ((drive_area.h / 44.) as usize).max(1);
        for (n, d) in info.drives.iter().take(rows).enumerate() {
            let used = load.drives.get(n).copied();
            let fraction = used.map_or(0., |u| (u / d.size.max(1.)).clamp(0., 1.));
            let value = used.map_or("–".into(), |u| {
                format!("{:.0}%  ·  {}", fraction * 100., format::bytes(u))
            });
            stats::gauge_row(
                r,
                drive_area.x,
                drive_area.y + n as f32 * 44.,
                drive_area.w,
                &d.name,
                fraction,
                &value,
                ORANGE,
            );
        }

        // Network
        let rect = cell(1., 1., 2.);
        let body = widgets::card(r, ctx.icons, rect, "mdi-lan", "", "Network");
        let speed = |label: &str, v: f64| (v > 0.).then(|| format!("{label} {}", format::speed(v)));
        let link = [
            Some(info.net_type.clone()).filter(|t| !t.is_empty()),
            speed("up", info.net_up),
            speed("down", info.net_down),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        Self::title_note(r, rect, "Network", &link);
        let down = load.down.map_or("–".into(), format::speed);
        let up = load.up.map_or("–".into(), format::speed);
        widgets::text(
            r,
            rect.x + 30.,
            body - 4.,
            &format!("↓ {down}"),
            BODY,
            Weight::Semibold,
            DASH_GREEN,
        );
        widgets::text_right(
            r,
            rect.right() - 30.,
            body - 4.,
            &format!("↑ {up}"),
            BODY,
            Weight::Semibold,
            DASH_YELLOW,
        );
        let area = chart(rect, body);
        let peak = self.down.iter().chain(&self.up).copied().fold(1., f64::max);
        stats::area_chart(r, area, &self.down, Some(peak), DASH_GREEN);
        stats::area_chart(r, area, &self.up, Some(peak), DASH_YELLOW);
    }
}

impl Dashdot {
    /// Grey detail at the right of a card's title line, in the size of the "of 16 GB" text. It
    /// shrinks to what the title leaves free.
    fn title_note(r: &mut Renderer, rect: Rect, title: &str, note: &str) {
        if note.is_empty() {
            return;
        }
        let free = rect.w - 84. - 30. - r.measure(title, CARD_TITLE, Weight::Regular) - 40.;
        let w = r.measure(note, SMALL, Weight::Regular).min(free.max(0.));
        let y = rect.y + 22. + 0.75 * (CARD_TITLE - SMALL);
        widgets::fitted(
            r,
            rect.right() - 30. - w,
            y,
            note,
            SMALL,
            Weight::Regular,
            MUTED,
            w,
        );
    }

    /// The system card: dashdot's own name, what it runs on, and the system's logo faded behind.
    fn system(&self, r: &mut Renderer, ctx: &mut Ctx, rect: Rect, info: &dashdot::Info) {
        widgets::frost(r, rect);
        // Centred behind the text at a few percent, like dashdot's own card.
        let size = (rect.h - 40.).min(rect.w - 40.).min(272.);
        ctx.icons.draw(
            r,
            os_icon(&info.platform, &info.distro),
            Rect::new(
                rect.x + (rect.w - size) / 2.,
                rect.y + (rect.h - size) / 2.,
                size,
                size,
            ),
            TEXT.alpha(0.06),
        );
        let x = rect.x + 30.;
        widgets::text(r, x, rect.y + 28., "dash.", H2, Weight::Semibold, TEXT);
        let word = r.measure("dash", H2, Weight::Semibold);
        r.rounded(Rect::new(x, rect.y + 28. + H2 + 6., word, 4.), 2., DASH_CPU);
        let up = if info.uptime > 0 {
            let (d, h, m) = (
                info.uptime / 86_400,
                info.uptime % 86_400 / 3_600,
                info.uptime % 3_600 / 60,
            );
            match (d, h) {
                (0, 0) => format!("{m} minutes"),
                (0, _) => format!("{h} hours {m} minutes"),
                _ => format!("{d} days {h} hours {m} minutes"),
            }
        } else {
            String::new()
        };
        let mut y = rect.y + 120.;
        for (label, value) in [
            ("OS", info.os.as_str()),
            ("Arch", info.arch.as_str()),
            ("Up since", up.as_str()),
            ("Dash version", info.dash_version.as_str()),
        ] {
            if value.is_empty() {
                continue;
            }
            widgets::text(r, x, y + 4., label, SMALL, Weight::Regular, MUTED);
            widgets::fitted(
                r,
                x + 170.,
                y,
                value,
                BODY,
                Weight::Semibold,
                TEXT,
                rect.w - 170. - 60.,
            );
            y += 52.;
        }
    }
}

/// The logo for what dashdot runs on, chosen the way dashdot's own page does it: by looking for a
/// name in the distribution and platform, in this order, with a server for anything else.
fn os_icon(platform: &str, distro: &str) -> &'static str {
    let os = format!("{distro}{platform}").to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| os.contains(w));
    if has(&["ubuntu"]) {
        "os-ubuntu"
    } else if has(&["debian"]) {
        "os-debian"
    } else if has(&["suse"]) {
        "os-suse"
    } else if has(&["redhat"]) {
        "os-redhat"
    } else if has(&["fedora"]) {
        "os-fedora"
    } else if has(&["centos"]) {
        "os-centos"
    } else if has(&["linux"]) {
        "os-linux"
    } else if has(&["mac", "osx", "darwin", "apple"]) {
        "os-apple"
    } else if has(&["win"]) {
        "os-windows"
    } else {
        "os-server"
    }
}

#[cfg(test)]
mod tests {
    use super::os_icon;

    #[test]
    fn picks_a_logo_for_the_system() {
        assert_eq!(os_icon("linux", "Ubuntu"), "os-ubuntu");
        assert_eq!(os_icon("linux", "Bazzite"), "os-linux");
        assert_eq!(os_icon("linux", "Alpine Linux"), "os-linux");
        assert_eq!(os_icon("win32", ""), "os-windows");
        assert_eq!(os_icon("darwin", ""), "os-apple");
        assert_eq!(os_icon("freebsd", "FreeBSD"), "os-server");
    }
}
