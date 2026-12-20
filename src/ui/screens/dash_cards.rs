//! Dashboard cards for AdGuard Home, MySpeed, dashdot and qBittorrent.
use super::stats;
use crate::core::config::ServiceKind;
use crate::domain::qbittorrent::{self, Phase};
use crate::domain::{adguard, dashdot, myspeed};
use crate::graphics::renderer::{Color, Rect, Renderer, Weight};
use crate::ui::theme::{
    DASH_CPU as CPU, DASH_GREEN as GREEN, DASH_MEMORY as MEMORY, DASH_YELLOW as YELLOW,
};
use crate::ui::{Ctx, format, jobs::Loader, theme::*, widgets};
use std::collections::VecDeque;

/// The services that have a dashboard card of their own.
pub const SERVICES: [ServiceKind; 4] = [
    ServiceKind::Adguard,
    ServiceKind::Myspeed,
    ServiceKind::Dashdot,
    ServiceKind::Qbittorrent,
];

#[derive(Default)]
pub struct Services {
    adguard: Loader<adguard::Overview>,
    myspeed: Loader<myspeed::Overview>,
    dashdot: Loader<(dashdot::Info, dashdot::Load)>,
    qbittorrent: Loader<qbittorrent::Overview>,
    /// Recent readings, oldest first, for the usage histories.
    samples: VecDeque<Sample>,
}

/// The bars never treat less than this (bytes per second) as full, so idle noise stays small.
const NET_FLOOR: f64 = 50_000.;

/// How many readings the usage histories keep.
const HISTORY: usize = 60;
/// Width of one bar in a history chart, in logical pixels.
const SLOT: f32 = 6.;

#[derive(Clone, Copy)]
struct Sample {
    cpu: f64,
    ram: f64,
    down: f64,
    up: f64,
}

/// A rounded box with a title, the current readings, and a history of thin bars, newest on the
/// right. `series` are fractions of the full height; several series sit side by side.
fn history_box(
    r: &mut Renderer,
    rect: Rect,
    title: &str,
    readouts: &[(String, Color)],
    right: Option<(String, Color)>,
    series: &[(Color, Vec<f64>)],
) {
    r.rounded(rect, 20., PANEL_HI.alpha(0.6));
    widgets::text(
        r,
        rect.x + 16.,
        rect.y + 12.,
        title,
        SMALL,
        Weight::Regular,
        MUTED,
    );
    match readouts {
        [(value, color)] => {
            widgets::fitted(
                r,
                rect.x + 16.,
                rect.y + 42.,
                value,
                BODY,
                Weight::Semibold,
                *color,
                rect.w - 32.,
            );
        }
        [(first, a), (second, b)] if right.is_none() => {
            widgets::fitted(
                r,
                rect.x + 16.,
                rect.y + 46.,
                first,
                SMALL,
                Weight::Semibold,
                *a,
                rect.w / 2. - 20.,
            );
            let w = r
                .measure(second, SMALL, Weight::Semibold)
                .min(rect.w / 2. - 20.);
            widgets::fitted(
                r,
                rect.right() - 16. - w,
                rect.y + 46.,
                second,
                SMALL,
                Weight::Semibold,
                *b,
                w + 1.,
            );
        }
        _ => {}
    }
    if let Some((text, color)) = right {
        widgets::text_right(
            r,
            rect.right() - 16.,
            rect.y + 46.,
            &text,
            SMALL,
            Weight::Semibold,
            color,
        );
    }
    let area = Rect::new(rect.x + 16., rect.y + 88., rect.w - 32., rect.h - 88. - 16.);
    r.fill(Rect::new(area.x, area.bottom(), area.w, 1.), TRACK);
    let slot = SLOT * series.len().max(1) as f32;
    let fit = (area.w / slot) as usize;
    if graph_smooth() {
        for (color, values) in series {
            let shown = &values[values.len().saturating_sub(fit)..];
            if shown.len() > 1 {
                let w = slot * (shown.len() - 1) as f32;
                let line = Rect::new(area.right() - w, area.y, w, area.h);
                stats::smooth_line(r, line, shown, 0., *color, 1., true, false);
            }
        }
        return;
    }
    for (n, (color, values)) in series.iter().enumerate() {
        let shown = &values[values.len().saturating_sub(fit)..];
        let start = area.right() - slot * shown.len() as f32;
        for (i, v) in shown.iter().enumerate() {
            let h = (area.h * v.clamp(0., 1.) as f32).max(2.);
            r.fill(
                Rect::new(
                    start + i as f32 * slot + n as f32 * SLOT,
                    area.bottom() - h,
                    SLOT - 1.,
                    h,
                ),
                *color,
            );
        }
    }
}

/// In a half-width card the last number is left out so the rest have room.
fn cut<T>(items: &[T], half: bool) -> &[T] {
    &items[..items.len() - usize::from(half && items.len() > 3)]
}

fn percent(used: f64, total: f64) -> Option<f64> {
    (total > 0.).then(|| (used / total * 100.).clamp(0., 100.))
}

fn pct(value: Option<f64>) -> String {
    value.map_or("-".into(), |v| format!("{v:.0}%"))
}

fn rate(value: Option<f64>) -> String {
    value.map_or("-".into(), format::speed)
}

/// "3d 4h", "5h 12m" or "9m".
pub fn uptime(seconds: i64) -> String {
    let (d, h, m) = (
        seconds / 86_400,
        seconds % 86_400 / 3_600,
        seconds % 3_600 / 60,
    );
    match (d, h) {
        (0, 0) if seconds <= 0 => "-".into(),
        (0, 0) => format!("{m}m"),
        (0, _) => format!("{h}h {m}m"),
        _ => format!("{d}d {h}h"),
    }
}

fn mbps(v: f64) -> String {
    if v >= 100. {
        format!("{v:.0} Mbps")
    } else {
        format!("{v:.1} Mbps")
    }
}

/// A thin horizontal gauge, `fraction` full.
fn meter(r: &mut Renderer, rect: Rect, fraction: f64, color: Color) {
    r.rounded(rect, rect.h / 2., TEXT.alpha(0.14));
    let w = (rect.w * fraction.clamp(0., 1.) as f32).max(if fraction > 0. { rect.h } else { 0. });
    if w > 0. {
        r.rounded(Rect::new(rect.x, rect.y, w, rect.h), rect.h / 2., color);
    }
}

/// Big numbers with captions, evenly spaced across the card.
fn numbers(r: &mut Renderer, rect: Rect, y: f32, items: &[(String, &str, Color)]) -> f32 {
    let col = (rect.w - 60.) / items.len().max(1) as f32;
    for (n, (value, label, color)) in items.iter().enumerate() {
        let x = rect.x + 30. + n as f32 * col;
        widgets::fitted(r, x, y, value, H2, Weight::Semibold, *color, col - 16.);
        widgets::text(r, x, y + 44., label, SMALL, Weight::Regular, MUTED);
    }
    col
}

impl Services {
    pub fn update(&mut self, ctx: &mut Ctx, wanted: &[ServiceKind]) {
        self.adguard.poll(ctx.jobs);
        self.myspeed.poll(ctx.jobs);
        if self.dashdot.poll(ctx.jobs)
            && let Some((info, load)) = &self.dashdot.data
        {
            self.samples.push_back(Sample {
                cpu: load.cpu.unwrap_or(0.) / 100.,
                ram: load
                    .ram
                    .and_then(|u| percent(u, info.ram_total))
                    .unwrap_or(0.)
                    / 100.,
                down: load.down.unwrap_or(0.),
                up: load.up.unwrap_or(0.),
            });
            while self.samples.len() > HISTORY {
                self.samples.pop_front();
            }
        }
        self.qbittorrent.poll(ctx.jobs);
        for kind in wanted {
            if !ctx.configured(*kind) {
                continue;
            }
            let c = ctx.config(*kind).clone();
            let (jobs, now) = (&mut *ctx.jobs, ctx.time);
            match kind {
                ServiceKind::Adguard if self.adguard.due(jobs, now, 30.) => {
                    self.adguard
                        .request(jobs, now, move |t| adguard::overview(t, &c));
                }
                ServiceKind::Myspeed if self.myspeed.due(jobs, now, 60.) => {
                    self.myspeed
                        .request(jobs, now, move |t| myspeed::overview(t, &c, 24));
                }
                ServiceKind::Dashdot if self.dashdot.due(jobs, now, 5.) => {
                    self.dashdot.request(jobs, now, move |t| {
                        let info = dashdot::info(t, &c)?;
                        Ok((info, dashdot::load(t, &c)?))
                    });
                }
                ServiceKind::Qbittorrent if self.qbittorrent.due(jobs, now, 5.) => {
                    self.qbittorrent
                        .request(jobs, now, move |t| qbittorrent::overview(t, &c));
                }
                _ => {}
            }
        }
    }

    pub fn draw(&self, r: &mut Renderer, ctx: &mut Ctx, kind: ServiceKind, rect: Rect, half: bool) {
        let (icon, from, loading, error, ready) = match kind {
            ServiceKind::Adguard => (
                "shield-checkmark-outline",
                "From AdGuard Home",
                self.adguard.loading(),
                self.adguard.error.as_deref(),
                self.adguard.data.is_some(),
            ),
            ServiceKind::Myspeed => (
                "speedometer-outline",
                "From MySpeed",
                self.myspeed.loading(),
                self.myspeed.error.as_deref(),
                self.myspeed.data.is_some(),
            ),
            ServiceKind::Dashdot => (
                "server-outline",
                "From dashdot",
                self.dashdot.loading(),
                self.dashdot.error.as_deref(),
                self.dashdot.data.is_some(),
            ),
            _ => (
                "download-outline",
                "From qBittorrent",
                self.qbittorrent.loading(),
                self.qbittorrent.error.as_deref(),
                self.qbittorrent.data.is_some(),
            ),
        };
        if kind == ServiceKind::Adguard
            && let Some(o) = &self.adguard.data
        {
            adguard_card(r, ctx, rect, o);
            return;
        }
        if kind == ServiceKind::Myspeed
            && let Some(o) = &self.myspeed.data
        {
            myspeed_card(r, ctx, rect, o);
            return;
        }
        if kind == ServiceKind::Qbittorrent
            && let Some(o) = &self.qbittorrent.data
        {
            qbittorrent_card(r, ctx, rect, o);
            return;
        }
        let title = self.title(kind);
        let body = widgets::card(r, ctx.icons, rect, icon, from, &title);
        if ready {
            self.body(r, kind, rect, body, half);
        } else {
            widgets::status(r, ctx.icons, rect.x + 30., body, loading, error, false);
        }
    }

    /// The dashdot row: a title, then four frosted widgets (CPU, memory, network, storage) that
    /// grow (each by its own `grows` factor, 0 to 1) while it is the focused one. False while there is no data.
    pub fn draw_dashdot(
        &self,
        r: &mut Renderer,
        ctx: &Ctx,
        rect: Rect,
        grows: [f32; 4],
        zone: u16,
    ) -> bool {
        let Some((info, load)) = &self.dashdot.data else {
            return false;
        };
        widgets::text(r, rect.x, rect.y, "Server", H2, Weight::Semibold, TEXT);
        let detail = if info.os.is_empty() {
            String::new()
        } else if info.uptime > 0 {
            format!("{} · up {}", info.os, uptime(info.uptime))
        } else {
            info.os.clone()
        };
        widgets::text_right(
            r,
            rect.right(),
            rect.y + 6.,
            &detail,
            BODY,
            Weight::Regular,
            MUTED,
        );

        let gap = 24.;
        let top = rect.y + 62.;
        let unit = (rect.w - gap * 3.) / 4.;
        let history = |f: fn(&Sample) -> f64, scale: f64| -> Vec<f64> {
            self.samples
                .iter()
                .map(|s| (f(s) / scale).clamp(0., 1.))
                .collect()
        };
        let cell = |n: usize| {
            let by = super::dashboard::GROW * grows[n];
            Rect::new(
                rect.x + n as f32 * (unit + gap) - by,
                top - by,
                unit + 2. * by,
                rect.h - 62. + 2. * by,
            )
        };
        let panel = |r: &mut Renderer, n: usize, icon: &str, name: &str| {
            let c = cell(n);
            let plain = Rect::new(rect.x + n as f32 * (unit + gap), top, unit, rect.h - 62.);
            crate::ui::hit(plain, zone, n);
            frost(r, c);
            r.border(c, RADIUS, 2., TEXT.alpha(0.34 * grows[n]));
            ctx.icons
                .draw(r, icon, Rect::new(c.x + 26., c.y + 22., 38., 38.), TEXT);
            widgets::text(r, c.x + 78., c.y + 24., name, H2, Weight::Semibold, TEXT);
            c
        };
        let key = |r: &mut Renderer, x: f32, y: f32, color: Color, label: &str| {
            r.rounded(Rect::new(x, y + 10., 16., 16.), 8., color);
            widgets::text(r, x + 28., y, label, BODY, Weight::Regular, MUTED);
        };
        let chart = |c: Rect| {
            Rect::new(
                c.x + 26.,
                c.y + 168.,
                c.w - 52.,
                (c.h - 168. - 24.).max(40.),
            )
        };

        // CPU
        let c = panel(r, 0, "mdi-cpu-64-bit", "CPU");
        if let Some(t) = load.temp {
            widgets::text_right(
                r,
                c.right() - 26.,
                c.y + 28.,
                &format!("{t:.0}°C"),
                BODY,
                Weight::Semibold,
                ORANGE,
            );
        }
        widgets::text(
            r,
            c.x + 26.,
            c.y + 80.,
            &pct(load.cpu),
            TITLE,
            Weight::Semibold,
            TEXT,
        );
        key(r, c.x + 26., c.y + 136., CPU, "Usage");
        stats::smooth_line(
            r,
            chart(c),
            &history(|s| s.cpu, 1.),
            0.,
            CPU,
            1.,
            true,
            false,
        );

        // Memory
        let ram = load.ram.and_then(|u| percent(u, info.ram_total));
        let c = panel(r, 1, "mdi-memory", "Memory");
        if let Some(used) = load.ram {
            let text = format!(
                "{} / {}",
                format::bytes(used),
                format::bytes(info.ram_total)
            );
            widgets::text_right(
                r,
                c.right() - 26.,
                c.y + 28.,
                &text,
                SMALL,
                Weight::Regular,
                MUTED,
            );
        }
        widgets::text(
            r,
            c.x + 26.,
            c.y + 80.,
            &pct(ram),
            TITLE,
            Weight::Semibold,
            TEXT,
        );
        key(r, c.x + 26., c.y + 136., MEMORY, "Used");
        stats::smooth_line(
            r,
            chart(c),
            &history(|s| s.ram, 1.),
            0.,
            MEMORY,
            1.,
            true,
            false,
        );

        // Network, measured against the busiest reading remembered so the lines adapt.
        let peak = self
            .samples
            .iter()
            .flat_map(|s| [s.down, s.up])
            .chain(load.down)
            .chain(load.up)
            .fold(NET_FLOOR, f64::max);
        let c = panel(r, 2, "mdi-lan", "Network");
        let half = (c.w - 52.) / 2.;
        for (n, (value, name, color)) in
            [(load.down, "Download", GREEN), (load.up, "Upload", YELLOW)]
                .into_iter()
                .enumerate()
        {
            let x = c.x + 26. + n as f32 * half;
            widgets::fitted(
                r,
                x,
                c.y + 84.,
                &rate(value),
                H2,
                Weight::Semibold,
                TEXT,
                half - 10.,
            );
            key(r, x, c.y + 136., color, name);
        }
        stats::smooth_line(
            r,
            chart(c),
            &history(|s| s.down, peak),
            0.,
            GREEN,
            1.,
            true,
            false,
        );
        stats::smooth_line(
            r,
            chart(c),
            &history(|s| s.up, peak),
            0.,
            YELLOW,
            1.,
            true,
            false,
        );

        // Storage, each drive on its own line.
        let c = panel(r, 3, "mdi-harddisk", "Storage");
        for (n, d) in info.drives.iter().take(4).enumerate() {
            let used = load.drives.get(n).copied();
            let fraction = used.and_then(|u| percent(u, d.size)).unwrap_or(0.);
            let y = c.y + 84. + n as f32 * 46.;
            widgets::fitted(
                r,
                c.x + 26.,
                y,
                &d.name,
                SMALL,
                Weight::Regular,
                MUTED,
                120.,
            );
            meter(
                r,
                Rect::new(c.x + 160., y + 8., (c.w - 160. - 26. - 70.).max(20.), 14.),
                fraction / 100.,
                ORANGE,
            );
            widgets::text_right(
                r,
                c.right() - 26.,
                y,
                &used.map_or("-".into(), |_| format!("{fraction:.0}%")),
                SMALL,
                Weight::Semibold,
                TEXT,
            );
        }
        if info.drives.is_empty() {
            widgets::text(
                r,
                c.x + 26.,
                c.y + 84.,
                "No drive information",
                SMALL,
                Weight::Regular,
                MUTED,
            );
        }
        true
    }

    fn title(&self, kind: ServiceKind) -> String {
        match kind {
            ServiceKind::Adguard => self
                .adguard
                .data
                .as_ref()
                .map_or("Loading…".into(), |o| super::adguard::status_label(o).0),
            ServiceKind::Myspeed => match &self.myspeed.data {
                Some(o) if o.running => "Testing now".into(),
                Some(o) if o.paused => "Schedule paused".into(),
                Some(_) => "Latest test".into(),
                None => "Loading…".into(),
            },
            ServiceKind::Dashdot => match &self.dashdot.data {
                Some((info, _)) if !info.os.is_empty() && info.uptime > 0 => {
                    format!("{} · up {}", info.os, uptime(info.uptime))
                }
                Some((info, _)) if !info.os.is_empty() => info.os.clone(),
                Some(_) => "Server load".into(),
                None => "Loading…".into(),
            },
            _ => match &self.qbittorrent.data {
                Some(o) => match o.connection.as_str() {
                    "connected" => "Connected".into(),
                    "firewalled" => "Firewalled".into(),
                    _ => "Disconnected".into(),
                },
                None => "Loading…".into(),
            },
        }
    }

    fn body(&self, r: &mut Renderer, kind: ServiceKind, rect: Rect, body: f32, half: bool) {
        let below = Rect::new(
            rect.x + 30.,
            body + 96.,
            rect.w - 60.,
            (rect.bottom() - body - 120.).max(40.),
        );
        match kind {
            ServiceKind::Adguard => {
                let Some(o) = &self.adguard.data else { return };
                let s = &o.summary;
                numbers(
                    r,
                    rect,
                    body,
                    cut(
                        &[
                            (s.queries.to_string(), "Queries", TEXT),
                            (s.blocked.to_string(), "Blocked", RED),
                            (format!("{:.1}%", s.percent), "Blocked share", TEXT),
                            (format!("{:.0} ms", s.avg_ms), "Average answer", TEXT),
                        ],
                        half,
                    ),
                );
                let queries: Vec<f64> = o.history.iter().map(|h| h.0 as f64).collect();
                let blocked: Vec<f64> = o.history.iter().map(|h| h.1 as f64).collect();
                let max = queries.iter().copied().fold(1., f64::max);
                stats::area_chart(r, below, &queries, Some(max), ACCENT);
                stats::area_chart(r, below, &blocked, Some(max), RED);
            }
            ServiceKind::Myspeed => {
                let Some(o) = &self.myspeed.data else { return };
                let latest = o.latest();
                numbers(
                    r,
                    rect,
                    body,
                    cut(
                        &[
                            (
                                latest.map_or("-".into(), |t| mbps(t.download)),
                                "Download",
                                BLUE,
                            ),
                            (
                                latest.map_or("-".into(), |t| mbps(t.upload)),
                                "Upload",
                                ACCENT,
                            ),
                            (
                                latest.map_or("-".into(), |t| format!("{:.0} ms", t.ping)),
                                "Ping",
                                TEXT,
                            ),
                            (mbps(o.averages().download), "Average", TEXT),
                        ],
                        half,
                    ),
                );
                let history: Vec<f64> = o
                    .tests
                    .iter()
                    .filter(|t| t.error.is_empty())
                    .take(48)
                    .map(|t| t.download)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect();
                stats::area_chart(r, below, &history, None, BLUE);
            }
            ServiceKind::Dashdot => {
                let Some((info, load)) = &self.dashdot.data else {
                    return;
                };
                let ram = load.ram.and_then(|u| percent(u, info.ram_total));
                let area = Rect::new(
                    rect.x + 30.,
                    body - 6.,
                    rect.w - 60.,
                    rect.bottom() - body - 20.,
                );
                let gap = 16.;
                // Four boxes of the same width: CPU, memory, network and storage.
                let unit = (area.w - gap * 3.) / 4.;
                let history = |f: fn(&Sample) -> f64, scale: f64| -> Vec<f64> {
                    self.samples.iter().map(|s| f(s) / scale).collect()
                };
                let cpu = Rect::new(area.x, area.y, unit, area.h);
                let temp = load.temp.map(|t| (format!("{t:.0}°C"), ORANGE));
                history_box(
                    r,
                    cpu,
                    "CPU",
                    &[(pct(load.cpu), CPU)],
                    temp,
                    &[(CPU, history(|s| s.cpu, 1.))],
                );
                let memory = Rect::new(cpu.right() + gap, area.y, unit, area.h);
                history_box(
                    r,
                    memory,
                    "Memory",
                    &[(pct(ram), MEMORY)],
                    None,
                    &[(MEMORY, history(|s| s.ram, 1.))],
                );
                // The network bars are measured against the busiest reading remembered, so they
                // adapt as traffic changes.
                let peak = self
                    .samples
                    .iter()
                    .flat_map(|s| [s.down, s.up])
                    .chain(load.down)
                    .chain(load.up)
                    .fold(NET_FLOOR, f64::max);
                let network = Rect::new(memory.right() + gap, area.y, unit, area.h);
                history_box(
                    r,
                    network,
                    "Network",
                    &[
                        (format!("↓ {}", rate(load.down)), GREEN),
                        (format!("↑ {}", rate(load.up)), YELLOW),
                    ],
                    None,
                    &[
                        (GREEN, history(|s| s.down, peak)),
                        (YELLOW, history(|s| s.up, peak)),
                    ],
                );
                // Storage, each drive on its own line.
                let storage = Rect::new(network.right() + gap, area.y, unit, area.h);
                r.rounded(storage, 20., PANEL_HI.alpha(0.6));
                widgets::text(
                    r,
                    storage.x + 16.,
                    storage.y + 12.,
                    "Storage",
                    SMALL,
                    Weight::Regular,
                    MUTED,
                );
                for (n, d) in info.drives.iter().take(5).enumerate() {
                    let used = load.drives.get(n).copied();
                    let fraction = used.and_then(|u| percent(u, d.size)).unwrap_or(0.);
                    stats::gauge_row_sized(
                        r,
                        storage.x + 16.,
                        storage.y + 52. + n as f32 * 42.,
                        storage.w - 32.,
                        (150., 56.),
                        &d.name,
                        fraction / 100.,
                        &used.map_or("-".into(), |_| format!("{fraction:.0}%")),
                        ORANGE,
                    );
                }
                if info.drives.is_empty() {
                    widgets::text(
                        r,
                        storage.x + 16.,
                        storage.y + 52.,
                        "No drive information",
                        SMALL,
                        Weight::Regular,
                        MUTED,
                    );
                }
            }
            _ => {
                let Some(o) = &self.qbittorrent.data else {
                    return;
                };
                let active: Vec<&qbittorrent::Torrent> = o
                    .torrents
                    .iter()
                    .filter(|t| t.phase() == Phase::Downloading)
                    .collect();
                let seeding = o
                    .torrents
                    .iter()
                    .filter(|t| t.phase() == Phase::Seeding)
                    .count();
                numbers(
                    r,
                    rect,
                    body,
                    &[
                        (format::speed(o.down as f64), "Download speed", BLUE),
                        (format::speed(o.up as f64), "Upload speed", ACCENT),
                        (active.len().to_string(), "Downloading", TEXT),
                        (seeding.to_string(), "Seeding", TEXT),
                    ],
                );
                if active.is_empty() {
                    widgets::text(
                        r,
                        below.x,
                        below.y + 6.,
                        "Nothing downloading right now",
                        BODY,
                        Weight::Regular,
                        MUTED,
                    );
                }
                for (n, t) in active.iter().take(2).enumerate() {
                    let y = below.y + n as f32 * 44.;
                    let name_w = below.w * 0.55;
                    widgets::fitted(r, below.x, y, &t.name, BODY, Weight::Regular, TEXT, name_w);
                    meter(
                        r,
                        Rect::new(
                            below.x + name_w + 24.,
                            y + 12.,
                            below.w - name_w - 120.,
                            14.,
                        ),
                        t.progress,
                        BLUE,
                    );
                    widgets::text_right(
                        r,
                        below.right(),
                        y,
                        &format!("{:.0}%", t.progress * 100.),
                        BODY,
                        Weight::Semibold,
                        TEXT,
                    );
                }
            }
        }
    }
}

/// 1 234 567 as "1.2M", 31 800 as "31.8K", 640 as "640".
fn short(n: i64) -> String {
    match n {
        1_000_000.. => format!("{:.1}M", n as f64 / 1e6),
        10_000.. => format!("{:.1}K", n as f64 / 1e3),
        1_000.. => format!("{:.2}K", n as f64 / 1e3),
        _ => n.to_string(),
    }
}

/// The AdGuard Home card: frosted glass over the page, the status badge, the two counts with
/// their colour keys, the blocked share as a ring, and a smooth history of queries and blocks.
fn adguard_card(r: &mut Renderer, ctx: &Ctx, rect: Rect, o: &adguard::Overview) {
    let s = &o.summary;
    frost(r, rect);

    // Header: icon, name and the badge on the right.
    ctx.icons.draw(
        r,
        "shield-checkmark-outline",
        Rect::new(rect.x + 30., rect.y + 24., 40., 40.),
        TEXT,
    );
    widgets::text(
        r,
        rect.x + 86.,
        rect.y + 28.,
        "AdGuard Home",
        H2,
        Weight::Semibold,
        TEXT,
    );
    let (label, color) = match (s.enabled, s.resume_in) {
        (true, _) => ("PROTECTED", ACCENT),
        (false, Some(_)) => ("PAUSED", ORANGE),
        (false, None) => ("OFF", RED),
    };
    let tw = r.measure(label, SMALL, Weight::Semibold);
    let badge = Rect::new(rect.right() - 30. - tw - 74., rect.y + 22., tw + 74., 48.);
    r.rounded(badge, 14., color.alpha(0.16));
    ctx.icons.draw(
        r,
        "shield-checkmark-outline",
        Rect::new(badge.x + 14., badge.y + 10., 28., 28.),
        color,
    );
    widgets::text(
        r,
        badge.x + 52.,
        badge.y + 11.,
        label,
        SMALL,
        Weight::Semibold,
        color,
    );

    // The counts, each with the colour of its line below, and the share as a ring.
    let y = rect.y + 98.;
    let col = ((rect.w - 60.) * 0.3).min(260.);
    for (n, (value, name, key)) in [
        (short(s.queries), "Queries", DASH_GREEN),
        (short(s.blocked), "Blocked", DASH_MEMORY),
    ]
    .iter()
    .enumerate()
    {
        let x = rect.x + 30. + n as f32 * col;
        widgets::text(r, x, y, value, TITLE, Weight::Semibold, TEXT);
        r.rounded(Rect::new(x, y + 66., 16., 16.), 8., *key);
        widgets::text(r, x + 28., y + 56., name, BODY, Weight::Regular, MUTED);
    }
    let centre = (rect.right() - 30. - 52., y + 48.);
    // A dark ring with the blocked share filled in red.
    stats::donut(
        r,
        centre,
        48.,
        10.,
        TEXT.alpha(0.2),
        &[(s.percent / 100., DASH_MEMORY)],
    );
    let pct = format!("{:.1}%", s.percent);
    let pw = r.measure(&pct, SMALL, Weight::Semibold);
    widgets::text(
        r,
        centre.0 - pw / 2.,
        centre.1 - 14.,
        &pct,
        SMALL,
        Weight::Semibold,
        TEXT,
    );

    // History, smooth and without grid lines; the hours (or days) run along the bottom.
    let chart = Rect::new(
        rect.x + 30.,
        y + 112.,
        rect.w - 60.,
        (rect.bottom() - y - 112. - 66.).max(60.),
    );
    let top = o.history.iter().map(|h| h.0).max().unwrap_or(1).max(1) as f64;
    let queries: Vec<f64> = o.history.iter().map(|h| h.0 as f64 / top).collect();
    let blocked: Vec<f64> = o.history.iter().map(|h| h.1 as f64 / top).collect();
    stats::smooth_line(r, chart, &queries, 0., DASH_GREEN, 1., true, false);
    stats::smooth_line(r, chart, &blocked, 0., DASH_MEMORY, 1., true, false);
    let n = o.history.len();
    if n > 1 {
        let hour = i64::from(format::now().hour());
        for k in 0..4 {
            let at = k * (n - 1) / 3;
            let text = if o.hourly {
                format!("{:02}:00", (hour - (n - 1 - at) as i64).rem_euclid(24))
            } else if at == n - 1 {
                "Today".to_owned()
            } else {
                format!("{}d ago", n - 1 - at)
            };
            let w = r.measure(&text, SMALL, Weight::Regular);
            let x = chart.x + chart.w * at as f32 / (n - 1) as f32;
            let x = (x - w / 2.).clamp(chart.x, chart.right() - w);
            widgets::text(
                r,
                x,
                chart.bottom() + 14.,
                &text,
                SMALL,
                Weight::Regular,
                MUTED,
            );
        }
    }
}

/// The frosted-glass panel of the AdGuard and MySpeed cards: the page shows through it.
pub(super) fn frost(r: &mut Renderer, rect: Rect) {
    r.rounded(rect, RADIUS, BG.alpha(0.42));
    r.gradient(rect, RADIUS, TEXT.alpha(0.1), TEXT.alpha(0.03));
    r.border(rect, RADIUS, 2., TEXT.alpha(0.16));
}

/// The MySpeed card, like the AdGuard one: frosted glass, colour-keyed speeds and smooth
/// download (green) and upload (yellow) lines over the recent tests, with no grid lines.
fn myspeed_card(r: &mut Renderer, ctx: &Ctx, rect: Rect, o: &myspeed::Overview) {
    frost(r, rect);
    ctx.icons.draw(
        r,
        "speedometer-outline",
        Rect::new(rect.x + 30., rect.y + 24., 40., 40.),
        TEXT,
    );
    widgets::text(
        r,
        rect.x + 86.,
        rect.y + 28.,
        "MySpeed",
        H2,
        Weight::Semibold,
        TEXT,
    );
    let (label, color) = if o.running {
        ("TESTING NOW", ACCENT)
    } else if o.paused {
        ("PAUSED", ORANGE)
    } else {
        ("LATEST TEST", ACCENT)
    };
    let tw = r.measure(label, SMALL, Weight::Semibold);
    let badge = Rect::new(rect.right() - 30. - tw - 74., rect.y + 22., tw + 74., 48.);
    r.rounded(badge, 14., color.alpha(0.16));
    ctx.icons.draw(
        r,
        "speedometer-outline",
        Rect::new(badge.x + 14., badge.y + 10., 28., 28.),
        color,
    );
    widgets::text(
        r,
        badge.x + 52.,
        badge.y + 11.,
        label,
        SMALL,
        Weight::Semibold,
        color,
    );

    let latest = o.latest();
    let y = rect.y + 98.;
    let col = (rect.w - 60.) / 4.;
    let speed = |v: f64| {
        if v >= 100. {
            format!("{v:.0}")
        } else {
            format!("{v:.1}")
        }
    };
    let stats = [
        (
            latest.map_or("-".into(), |t| speed(t.download)),
            "Mbps",
            "Download",
            Some(DASH_GREEN),
        ),
        (
            latest.map_or("-".into(), |t| speed(t.upload)),
            "Mbps",
            "Upload",
            Some(DASH_YELLOW),
        ),
        (
            latest.map_or("-".into(), |t| format!("{:.0}", t.ping)),
            "ms",
            "Ping",
            None,
        ),
        (speed(o.averages().download), "Mbps", "Average", None),
    ];
    for (n, (value, unit, name, key)) in stats.iter().enumerate() {
        let x = rect.x + 30. + n as f32 * col;
        widgets::text(r, x, y, value, TITLE, Weight::Semibold, TEXT);
        let vw = r.measure(value, TITLE, Weight::Semibold);
        widgets::text(r, x + vw + 8., y + 20., unit, SMALL, Weight::Regular, MUTED);
        let mut nx = x;
        if let Some(key) = key {
            r.rounded(Rect::new(x, y + 66., 16., 16.), 8., *key);
            nx += 28.;
        }
        widgets::text(r, nx, y + 56., name, BODY, Weight::Regular, MUTED);
    }

    // Recent tests, oldest on the left.
    let tests: Vec<&myspeed::Test> = o
        .tests
        .iter()
        .filter(|t| t.error.is_empty())
        .take(48)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let chart = Rect::new(
        rect.x + 30.,
        y + 112.,
        rect.w - 60.,
        (rect.bottom() - y - 112. - 66.).max(60.),
    );
    let top = tests
        .iter()
        .map(|t| t.download.max(t.upload))
        .fold(1., f64::max);
    let down: Vec<f64> = tests.iter().map(|t| t.download / top).collect();
    let up: Vec<f64> = tests.iter().map(|t| t.upload / top).collect();
    stats::smooth_line(r, chart, &down, 0., DASH_GREEN, 1., true, false);
    stats::smooth_line(r, chart, &up, 0., DASH_YELLOW, 1., true, false);
    let n = tests.len();
    if n > 1 {
        for k in 0..4 {
            let at = k * (n - 1) / 3;
            let Ok(time) = time::OffsetDateTime::from_unix_timestamp(tests[at].at) else {
                continue;
            };
            let time = time.to_offset(format::local_offset());
            let text = format!("{:02}:{:02}", time.hour(), time.minute());
            let w = r.measure(&text, SMALL, Weight::Regular);
            let x = chart.x + chart.w * at as f32 / (n - 1) as f32;
            let x = (x - w / 2.).clamp(chart.x, chart.right() - w);
            widgets::text(
                r,
                x,
                chart.bottom() + 14.,
                &text,
                SMALL,
                Weight::Regular,
                MUTED,
            );
        }
    }
}

/// The qBittorrent card, like the AdGuard one: frosted glass, the connection badge, speeds with
/// colour keys, counts, and the running downloads with a see-through progress bar.
fn qbittorrent_card(r: &mut Renderer, ctx: &Ctx, rect: Rect, o: &qbittorrent::Overview) {
    frost(r, rect);
    ctx.icons.draw(
        r,
        "download-outline",
        Rect::new(rect.x + 30., rect.y + 24., 40., 40.),
        TEXT,
    );
    widgets::text(
        r,
        rect.x + 86.,
        rect.y + 28.,
        "qBittorrent",
        H2,
        Weight::Semibold,
        TEXT,
    );
    let (label, color) = match o.connection.as_str() {
        "connected" => ("CONNECTED", ACCENT),
        "firewalled" => ("FIREWALLED", ORANGE),
        _ => ("DISCONNECTED", RED),
    };
    let tw = r.measure(label, SMALL, Weight::Semibold);
    let badge = Rect::new(rect.right() - 30. - tw - 74., rect.y + 22., tw + 74., 48.);
    r.rounded(badge, 14., color.alpha(0.16));
    ctx.icons.draw(
        r,
        "download-outline",
        Rect::new(badge.x + 14., badge.y + 10., 28., 28.),
        color,
    );
    widgets::text(
        r,
        badge.x + 52.,
        badge.y + 11.,
        label,
        SMALL,
        Weight::Semibold,
        color,
    );

    let active: Vec<&qbittorrent::Torrent> = o
        .torrents
        .iter()
        .filter(|t| t.phase() == Phase::Downloading)
        .collect();
    let seeding = o
        .torrents
        .iter()
        .filter(|t| t.phase() == Phase::Seeding)
        .count();
    let y = rect.y + 98.;
    let col = (rect.w - 60.) / 4.;
    let stats = [
        (format::speed(o.down as f64), "Download", Some(DASH_GREEN)),
        (format::speed(o.up as f64), "Upload", Some(DASH_YELLOW)),
        (active.len().to_string(), "Downloading", None),
        (seeding.to_string(), "Seeding", None),
    ];
    for (n, (value, name, key)) in stats.iter().enumerate() {
        let x = rect.x + 30. + n as f32 * col;
        widgets::fitted(r, x, y, value, TITLE, Weight::Semibold, TEXT, col - 16.);
        let mut nx = x;
        if let Some(key) = key {
            r.rounded(Rect::new(x, y + 66., 16., 16.), 8., *key);
            nx += 28.;
        }
        widgets::text(r, nx, y + 56., name, BODY, Weight::Regular, MUTED);
    }

    let below = Rect::new(
        rect.x + 30.,
        y + 112.,
        rect.w - 60.,
        (rect.bottom() - y - 112. - 20.).max(40.),
    );
    if active.is_empty() {
        widgets::text(
            r,
            below.x,
            below.y + 6.,
            "Nothing downloading right now",
            BODY,
            Weight::Regular,
            MUTED,
        );
    }
    for (n, t) in active.iter().take(2).enumerate() {
        let ty = below.y + n as f32 * 44.;
        let name_w = below.w * 0.55;
        widgets::fitted(r, below.x, ty, &t.name, BODY, Weight::Regular, TEXT, name_w);
        meter(
            r,
            Rect::new(
                below.x + name_w + 24.,
                ty + 12.,
                below.w - name_w - 120.,
                14.,
            ),
            t.progress,
            DASH_GREEN,
        );
        widgets::text_right(
            r,
            below.right(),
            ty,
            &format!("{:.0}%", t.progress * 100.),
            BODY,
            Weight::Semibold,
            TEXT,
        );
    }
}

#[cfg(test)]
mod short_tests {
    use super::short;

    #[test]
    fn counts_are_shortened() {
        assert_eq!(short(640), "640");
        assert_eq!(short(1_234), "1.23K");
        assert_eq!(short(31_800), "31.8K");
        assert_eq!(short(2_500_000), "2.5M");
    }
}
