//! dashdot: live CPU, memory, storage and network cards. dashdot only reports the current
//! reading, so the charts are built from what this screen has seen while it was open.
use super::common::{not_set_up, not_set_up_key};
use super::stats;
use crate::core::config::ServiceKind;
use crate::domain::dashdot::{self, Info, Load};
use crate::graphics::renderer::{Color, Rect, Renderer, Weight};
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
            push(&mut self.cpu, l.cpu);
            push(&mut self.ram, l.ram.and_then(|u| percent(u, total)));
            push(&mut self.down, l.down);
            push(&mut self.up, l.up);
        }
        if !ctx.configured(KIND) {
            return;
        }
        if self.info.due(ctx.jobs, ctx.time, 60.) {
            let c = ctx.config(KIND).clone();
            self.info
                .request(ctx.jobs, ctx.time, move |t| dashdot::info(t, &c));
        }
        if self.load.due(ctx.jobs, ctx.time, 3.) {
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
        widgets::heading(r, CONTENT.x, TOP, "dashdot");
        if !ctx.configured(KIND) {
            not_set_up(r, ctx, KIND, 220.);
            return;
        }
        let Some(load) = self.load.data.clone() else {
            widgets::status(
                r,
                ctx.icons,
                CONTENT.x,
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
        let left = stats::pill(r, label, color);
        let up =
            (info.uptime > 0).then(|| format!("up {}", super::dash_cards::uptime(info.uptime)));
        let about = [
            info.os.as_str(),
            info.cpu.as_str(),
            up.as_deref().unwrap_or(""),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
        widgets::fitted(
            r,
            CONTENT.x + 300.,
            TOP + 33.,
            &about,
            SMALL,
            Weight::Regular,
            FAINT,
            (left - CONTENT.x - 340.).max(200.),
        );

        let gap = 24.;
        let w = (CONTENT.w - gap) / 2.;
        let h = (1040. - 170. - gap) / 2.;
        let cell = |col: f32, row: f32| {
            Rect::new(CONTENT.x + col * (w + gap), 170. + row * (h + gap), w, h)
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

        // CPU
        let rect = cell(0., 0.);
        let body = widgets::card(
            r,
            ctx.icons,
            rect,
            "pulse-outline",
            "From dashdot",
            "Processor",
        );
        let value = load.cpu.map_or("–".into(), |v| format!("{v:.0}%"));
        widgets::text(
            r,
            rect.x + 30.,
            body - 4.,
            &value,
            H2,
            Weight::Semibold,
            BLUE,
        );
        if let Some(temp) = load.temp {
            let x = rect.x + 30. + r.measure(&value, H2, Weight::Semibold) + 30.;
            widgets::text(
                r,
                x,
                body + 6.,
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
            body + 2.,
            &cores,
            SMALL,
            weight,
            MUTED,
        );
        stats::area_chart(r, chart(rect, body), &self.cpu, Some(100.), BLUE);

        // Memory
        let rect = cell(1., 0.);
        let body = widgets::card(
            r,
            ctx.icons,
            rect,
            "layers-outline",
            "From dashdot",
            "Memory",
        );
        let used = load.ram.map_or("–".into(), format::bytes);
        widgets::text(
            r,
            rect.x + 30.,
            body - 4.,
            &used,
            H2,
            Weight::Semibold,
            ACCENT,
        );
        if info.ram_total > 0. {
            let of = format!("of {}", format::bytes(info.ram_total));
            widgets::text_right(r, rect.right() - 30., body + 2., &of, SMALL, weight, MUTED);
        }
        stats::area_chart(r, chart(rect, body), &self.ram, Some(100.), ACCENT);

        // Storage: no history, a gauge per the total.
        let rect = cell(0., 1.);
        let body = widgets::card(
            r,
            ctx.icons,
            rect,
            "server-outline",
            "From dashdot",
            "Storage",
        );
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
        let rect = cell(1., 1.);
        let body = widgets::card(
            r,
            ctx.icons,
            rect,
            "swap-vertical-outline",
            "From dashdot",
            "Network",
        );
        let down = load.down.map_or("–".into(), format::speed);
        let up = load.up.map_or("–".into(), format::speed);
        widgets::text(
            r,
            rect.x + 30.,
            body - 4.,
            &format!("↓ {down}"),
            BODY,
            Weight::Semibold,
            BLUE,
        );
        widgets::text_right(
            r,
            rect.right() - 30.,
            body - 4.,
            &format!("↑ {up}"),
            BODY,
            Weight::Semibold,
            ACCENT,
        );
        let area = Rect::new(
            rect.x + 30.,
            body + 56.,
            rect.w - 60.,
            (rect.bottom() - body - 56. - 150.).max(40.),
        );
        // Speeds against what the link can carry, under the history.
        let scale = if info.net_capacity > 0. {
            info.net_capacity
        } else {
            load.down.unwrap_or(0.).max(load.up.unwrap_or(0.)).max(1e6)
        };
        for (n, (label, value, color)) in
            [("Download", load.down, BLUE), ("Upload", load.up, ACCENT)]
                .into_iter()
                .enumerate()
        {
            stats::gauge_row(
                r,
                area.x,
                rect.bottom() - 110. + n as f32 * 44.,
                area.w,
                label,
                value.unwrap_or(0.) / scale,
                &value.map_or("–".into(), format::speed),
                color,
            );
        }
        let peak = self.down.iter().chain(&self.up).copied().fold(1., f64::max);
        stats::area_chart(r, area, &self.down, Some(peak), BLUE as Color);
        stats::area_chart(r, area, &self.up, Some(peak), ACCENT);
    }
}
