//! Dashboard cards for AdGuard Home, MySpeed, dashdot and qBittorrent.
use super::stats;
use crate::core::config::ServiceKind;
use crate::domain::qbittorrent::{self, Phase};
use crate::domain::{adguard, dashdot, myspeed};
use crate::graphics::renderer::{Color, Rect, Renderer, Weight};
use crate::ui::{Ctx, format, jobs::Loader, theme::*, widgets};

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
        self.dashdot.poll(ctx.jobs);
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
                numbers(
                    r,
                    rect,
                    body,
                    &[
                        (pct(load.cpu), "CPU", ACCENT),
                        (pct(ram), "RAM", BLUE),
                        (
                            load.temp.map_or("-".into(), |t| format!("{t:.0}°C")),
                            "Temperature",
                            ORANGE,
                        ),
                        (uptime(info.uptime), "Uptime", TEXT),
                    ],
                );
                let gap = 40.;
                let half = (below.w - gap) / 2.;
                // Each drive on its own line.
                for (n, d) in info.drives.iter().take(4).enumerate() {
                    let used = load.drives.get(n).copied();
                    let fraction = used.and_then(|u| percent(u, d.size)).unwrap_or(0.);
                    stats::gauge_row(
                        r,
                        below.x,
                        below.y + n as f32 * 36.,
                        half,
                        &d.name,
                        fraction / 100.,
                        &used.map_or("-".into(), |_| format!("{fraction:.0}%")),
                        ORANGE,
                    );
                }
                if info.drives.is_empty() {
                    widgets::text(
                        r,
                        below.x,
                        below.y,
                        "No drive information",
                        SMALL,
                        Weight::Regular,
                        MUTED,
                    );
                }
                // Network speeds against what the link can carry.
                let scale = if info.net_capacity > 0. {
                    info.net_capacity
                } else {
                    load.down.unwrap_or(0.).max(load.up.unwrap_or(0.)).max(1e6)
                };
                let x = below.x + half + gap;
                for (n, (label, value, color)) in
                    [("Download", load.down, BLUE), ("Upload", load.up, ACCENT)]
                        .into_iter()
                        .enumerate()
                {
                    stats::gauge_row(
                        r,
                        x,
                        below.y + n as f32 * 36.,
                        half,
                        label,
                        value.unwrap_or(0.) / scale,
                        &rate(value),
                        color,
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
