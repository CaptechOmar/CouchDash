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
        [(first, a), (second, b)] => {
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
    r.rounded(rect, rect.h / 2., TRACK);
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
                        .request(jobs, now, move |t| myspeed::overview(t, &c));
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
        let title = self.title(kind);
        let body = widgets::card(r, ctx.icons, rect, icon, from, &title);
        if ready {
            self.body(r, kind, rect, body, half);
        } else {
            widgets::status(r, ctx.icons, rect.x + 30., body, loading, error, false);
        }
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
                            (mbps(o.averages().download), "Average download", TEXT),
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
                let (storage_w, side_w) = (500., 230.);
                // What is left goes to the three history boxes: CPU, memory, and network (wider,
                // as it holds two series).
                let boxes = (area.w - storage_w - side_w - gap * 5.).max(300.);
                let unit = boxes / 3.6;
                let history = |f: fn(&Sample) -> f64, scale: f64| -> Vec<f64> {
                    self.samples.iter().map(|s| f(s) / scale).collect()
                };
                let cpu = Rect::new(area.x, area.y, unit, area.h);
                history_box(
                    r,
                    cpu,
                    "CPU",
                    &[(pct(load.cpu), CPU)],
                    &[(CPU, history(|s| s.cpu, 1.))],
                );
                let memory = Rect::new(cpu.right() + gap, area.y, unit, area.h);
                history_box(
                    r,
                    memory,
                    "Memory",
                    &[(pct(ram), MEMORY)],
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
                let network = Rect::new(memory.right() + gap, area.y, unit * 1.6, area.h);
                history_box(
                    r,
                    network,
                    "Network",
                    &[
                        (format!("↓ {}", rate(load.down)), GREEN),
                        (format!("↑ {}", rate(load.up)), YELLOW),
                    ],
                    &[
                        (GREEN, history(|s| s.down, peak)),
                        (YELLOW, history(|s| s.up, peak)),
                    ],
                );
                // Temperature and uptime, one above the other.
                let side_x = area.right() - side_w;
                let half_h = (area.h - gap) / 2.;
                for (n, (label, value, color)) in [
                    (
                        "Temperature",
                        load.temp.map_or("-".into(), |t| format!("{t:.0}°C")),
                        ORANGE,
                    ),
                    ("Uptime", uptime(info.uptime), TEXT),
                ]
                .into_iter()
                .enumerate()
                {
                    let b = Rect::new(side_x, area.y + n as f32 * (half_h + gap), side_w, half_h);
                    r.rounded(b, 20., PANEL_HI.alpha(0.6));
                    widgets::text(
                        r,
                        b.x + 20.,
                        b.y + 14.,
                        label,
                        SMALL,
                        Weight::Regular,
                        MUTED,
                    );
                    widgets::fitted(
                        r,
                        b.x + 20.,
                        b.y + 48.,
                        &value,
                        H2,
                        Weight::Semibold,
                        color,
                        side_w - 40.,
                    );
                }
                // Storage, each drive on its own line, snug between the boxes and the side cards.
                let storage = Rect::new(network.right() + gap * 2., area.y, storage_w, area.h);
                widgets::text(
                    r,
                    storage.x,
                    storage.y + 10.,
                    "Storage",
                    SMALL,
                    Weight::Regular,
                    MUTED,
                );
                for (n, d) in info.drives.iter().take(4).enumerate() {
                    let used = load.drives.get(n).copied();
                    let fraction = used.and_then(|u| percent(u, d.size)).unwrap_or(0.);
                    stats::gauge_row_sized(
                        r,
                        storage.x,
                        storage.y + 52. + n as f32 * 42.,
                        storage.w,
                        (210., 56.),
                        &d.name,
                        fraction / 100.,
                        &used.map_or("-".into(), |_| format!("{fraction:.0}%")),
                        ORANGE,
                    );
                }
                if info.drives.is_empty() {
                    widgets::text(
                        r,
                        storage.x,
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
