//! AdGuard Home: today's numbers, the query history, top lists and pausing protection.
use super::common::{ambient, soft_art};
use super::common::{not_set_up, not_set_up_key};
use super::popular::glass_button;
use super::stats;
use crate::core::config::ServiceKind;
use crate::domain::adguard::{self, Overview};
use crate::graphics::renderer::{Color, Rect, Renderer, Weight};
use crate::ui::menu::{Item, Menu};
use crate::ui::{Action, Ctx, Hit, Key, Screen, format, jobs::Loader, theme::*, widgets, zone};

const KIND: ServiceKind = ServiceKind::Adguard;

pub fn set_protection(ctx: &mut Ctx, enable: bool, seconds: Option<u32>) {
    let c = ctx.config(KIND).clone();
    let message = if enable {
        "Protection is on"
    } else {
        "Protection paused"
    };
    ctx.jobs.action(message, move |t| {
        adguard::set_protection(t, &c, enable, seconds)
    });
}

/// "Protection on", "Paused · 4 min left" or "Protection off".
pub fn status_label(o: &Overview) -> (String, Color) {
    match (o.summary.enabled, o.summary.resume_in) {
        (true, _) => ("Protection on".into(), ACCENT),
        (false, Some(ms)) => (
            format!("Paused · {} min left", (ms as f64 / 60_000.).ceil() as i64),
            ORANGE,
        ),
        (false, None) => ("Protection off".into(), RED),
    }
}

/// "Last 24 hours": from AdGuard's own setting, or from the buckets it sent.
fn period_label(o: &Overview) -> String {
    if let Some(ms) = o.interval_ms
        && let Some((label, _)) = adguard::PERIODS.iter().find(|(_, p)| *p == ms)
    {
        return (*label).to_owned();
    }
    if o.hourly {
        "Last 24 hours".to_owned()
    } else {
        format!("Last {} days", o.history.len())
    }
}

/// How long each pause choice lasts, and its label.
const PAUSES: [(&str, u32); 4] = [
    ("Pause for 30 seconds", 30),
    ("Pause for 1 minute", 60),
    ("Pause for 10 minutes", 600),
    ("Pause for 1 hour", 3600),
];

/// A header tile: value, share, caption, colour and history.
type Tile<'a> = (String, Option<String>, &'a str, Color, &'a Vec<i64>);

/// The size of the Protection label: as tall as the switch beside it.
const PROTECTION: f32 = 46.;

const PURPLE: Color = Color::rgb(0xb07cf0);

#[derive(Default)]
pub struct Adguard {
    data: Loader<Overview>,
    /// 0 the protection switch, 1 refresh, 2 the statistics period.
    button: usize,
    shown_at: Option<f64>,
    /// Until this time the statistics are read every couple of seconds.
    fast_until: f64,
    scroll: widgets::Scroll,
    /// Where the page is scrolled to, and the most it can be.
    view: f32,
    max_view: f32,
}

impl Adguard {
    /// The pop-up the protection switch opens.
    fn pause_menu(&self) -> Menu {
        let enabled = self.data.data.as_ref().is_none_or(|o| o.summary.enabled);
        let mut items = Vec::new();
        if !enabled {
            items.push(Item::new("Turn protection on", "play", |ctx| {
                set_protection(ctx, true, None);
                Action::None
            }));
        }
        for (label, seconds) in PAUSES {
            items.push(Item::new(label, "pause", move |ctx| {
                set_protection(ctx, false, Some(seconds));
                Action::None
            }));
        }
        let now = format::now();
        items.push(Item::new(
            format!(
                "Pause until tomorrow, {:02}:{:02}",
                now.hour(),
                now.minute()
            ),
            "time-outline",
            |ctx| {
                set_protection(ctx, false, Some(86_400));
                Action::None
            },
        ));
        if enabled {
            items.push(Item::new(
                "Turn off until I turn it on",
                "close-circle-outline",
                |ctx| {
                    set_protection(ctx, false, None);
                    Action::None
                },
            ));
        }
        Menu::new("Protection", items)
    }

    /// The pop-up the period button opens.
    fn period_menu(&self) -> Menu {
        let now = self.data.data.as_ref().and_then(|o| o.interval_ms);
        let items = adguard::PERIODS
            .iter()
            .map(|(label, ms)| {
                let ms = *ms;
                let icon = if now == Some(ms) {
                    "checkmark-outline"
                } else {
                    "time-outline"
                };
                Item::new(*label, icon, move |ctx| {
                    let c = ctx.config(KIND).clone();
                    ctx.jobs.action("Statistics period changed", move |t| {
                        adguard::set_period(t, &c, ms)
                    });
                    Action::None
                })
            })
            .collect();
        Menu::new("Statistics period", items)
    }

    fn refresh(&mut self, ctx: &mut Ctx) {
        if ctx.configured(KIND) && !self.data.loading() {
            let c = ctx.config(KIND).clone();
            self.data
                .request(ctx.jobs, ctx.time, move |t| adguard::overview(t, &c));
        }
    }
}

impl Screen for Adguard {
    fn update(&mut self, ctx: &mut Ctx) {
        if self.data.poll(ctx.jobs) {
            self.shown_at.get_or_insert(ctx.time);
        }
        if ctx.configured(KIND)
            && self.data.due(
                ctx.jobs,
                ctx.time,
                if ctx.time < self.fast_until { 2. } else { 10. },
            )
        {
            let c = ctx.config(KIND).clone();
            self.data
                .request(ctx.jobs, ctx.time, move |t| adguard::overview(t, &c));
        }
    }

    fn point(&mut self, hit: Hit, ctx: &mut Ctx) -> bool {
        if !ctx.configured(KIND) {
            return hit.zone == zone::BUTTONS;
        }
        if hit.zone == zone::BUTTONS {
            self.button = hit.index;
            return true;
        }
        false
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        if !ctx.configured(KIND) {
            return not_set_up_key(key);
        }
        match key {
            Key::Left if self.button == 0 => return Action::FocusRail,
            Key::Left => self.button -= 1,
            Key::Right => self.button = (self.button + 1).min(2),
            Key::Down => self.view = (self.view + 260.).min(self.max_view),
            Key::Up => self.view = (self.view - 260.).max(0.),
            Key::Back => return Action::FocusRail,
            Key::Ok if self.button == 0 => return Action::Push(Box::new(self.pause_menu())),
            Key::Ok if self.button == 2 => {
                // The new period is read back quickly, once it has been chosen.
                self.fast_until = ctx.time + 30.;
                return Action::Push(Box::new(self.period_menu()));
            }
            Key::Ok => self.refresh(ctx),
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        if !ctx.configured(KIND) {
            widgets::app_heading(
                r,
                ctx.icons,
                content().x,
                TOP,
                "shield-checkmark-outline",
                "AdGuard Home",
            );
            not_set_up(r, ctx, KIND, 220.);
            return;
        }
        let Some(o) = self.data.data.clone() else {
            widgets::app_heading(
                r,
                ctx.icons,
                content().x,
                TOP,
                "shield-checkmark-outline",
                "AdGuard Home",
            );
            widgets::status(
                r,
                ctx.icons,
                content().x,
                200.,
                true,
                self.data.error.as_deref(),
                false,
            );
            return;
        };
        self.scroll.to(self.view);
        self.scroll.step();
        let off = self.scroll.offset;
        let (x, w) = (content().x, content().w);
        r.push_clip(Rect::new(x - 20., 0., w + 40., 1080.));

        // Header: the title, and under it the protection switch with refresh and the period.
        widgets::app_heading(
            r,
            ctx.icons,
            x,
            TOP - off,
            "shield-checkmark-outline",
            "AdGuard Home",
        );
        let row = TOP + 124. - off;
        let enabled = o.summary.enabled;
        widgets::text(
            r,
            x,
            row + 32. - PROTECTION * 0.62,
            "Protection",
            PROTECTION,
            Weight::Semibold,
            TEXT,
        );
        let lw = r.measure("Protection", PROTECTION, Weight::Semibold);
        let switch = Rect::new(x + lw + 14., row + 12., 94., 40.);
        crate::ui::hit(switch, zone::BUTTONS, 0);
        let focus = self.button == 0;
        r.rounded(
            switch,
            20.,
            if enabled {
                DASH_GREEN.alpha(0.85)
            } else {
                TEXT.alpha(0.22)
            },
        );
        let knob = if enabled {
            switch.right() - 36.
        } else {
            switch.x + 4.
        };
        r.rounded(Rect::new(knob, switch.y + 4., 32., 32.), 16., TEXT);
        if focus {
            r.border(
                Rect::new(switch.x - 5., switch.y - 5., switch.w + 10., switch.h + 10.),
                25.,
                3.,
                TEXT.alpha(0.9),
            );
        }
        if !enabled {
            let (label, color) = status_label(&o);
            widgets::text(
                r,
                switch.right() + 24.,
                switch.y + 10.,
                &label,
                BODY,
                Weight::Semibold,
                color,
            );
        }
        let period = period_label(&o);
        let screen = Rect::new(0., 0., 1920., 1080.);
        let art = soft_art(ctx, ambient().as_deref()).map(|t| (t, screen));
        let pw = r.measure(&period, BODY, Weight::Semibold) + 120.;
        let chooser = Rect::new(content().right() - pw, row, pw, 64.);
        glass_button(
            r,
            ctx,
            chooser,
            "time-outline",
            &period,
            self.button == 2,
            1.,
            art,
        );
        crate::ui::hit(chooser, zone::BUTTONS, 2);
        let label = "Refresh statistics";
        let bw = r.measure(label, BODY, Weight::Semibold) + 120.;
        let button = Rect::new(chooser.x - 20. - bw, row, bw, 64.);
        glass_button(
            r,
            ctx,
            button,
            "refresh-outline",
            label,
            self.button == 1,
            1.,
            art,
        );
        crate::ui::hit(button, zone::BUTTONS, 1);
        if let Some(error) = &self.data.error {
            widgets::fitted(
                r,
                x,
                TOP + 170. - off,
                error,
                SMALL,
                Weight::Regular,
                RED,
                w,
            );
        }

        let s = &o.summary;
        let grow = stats::grow(self.shown_at.unwrap_or(ctx.time), ctx.time);
        let total = s.queries.max(1) as f64;
        let ads = (s.blocked - o.threats - o.adult).max(0);
        let pct = |n: i64| format!("{:.1}%", n as f64 * 100. / total);

        // The four tiles, each with a smooth history, and its caption beneath.
        let gap = 24.;
        let tile_w = (w - 3. * gap) / 4.;
        let top = 276. - off;
        let blocked_history: Vec<i64> = o.history.iter().map(|h| h.1).collect();
        let query_history: Vec<i64> = o.history.iter().map(|h| h.0).collect();
        let tiles: [Tile; 4] = [
            (
                short(s.queries),
                None,
                "DNS queries",
                DASH_GREEN,
                &query_history,
            ),
            (
                short(ads),
                Some(pct(ads)),
                "Blocked ads",
                DASH_MEMORY,
                &blocked_history,
            ),
            (
                short(o.threats),
                Some(pct(o.threats)),
                "Blocked threats",
                ORANGE,
                &o.threat_history,
            ),
            (
                short(o.adult),
                Some(pct(o.adult)),
                "Blocked adult websites",
                PURPLE,
                &o.adult_history,
            ),
        ];
        for (n, (value, share, caption, color, history)) in tiles.iter().enumerate() {
            let tile = Rect::new(x + n as f32 * (tile_w + gap), top, tile_w, 168.);
            widgets::frost(r, tile);
            widgets::text(
                r,
                tile.x + 26.,
                tile.y + 18.,
                value,
                TITLE,
                Weight::Semibold,
                TEXT,
            );
            if let Some(share) = share {
                widgets::text_right(
                    r,
                    tile.right() - 26.,
                    tile.y + 24.,
                    share,
                    BODY,
                    Weight::Regular,
                    *color,
                );
            }
            let peak = history.iter().copied().max().unwrap_or(1).max(1) as f64;
            let line: Vec<f64> = history.iter().map(|v| *v as f64 / peak).collect();
            stats::smooth_line(
                r,
                Rect::new(tile.x + 26., tile.y + 92., tile.w - 52., 56.),
                &line,
                0.,
                *color,
                grow,
                false,
                false,
            );
            widgets::text(
                r,
                tile.x + 4.,
                tile.bottom() + 12.,
                caption,
                BODY,
                Weight::Regular,
                *color,
            );
        }

        // General statistics and the top clients.
        let half = (w - gap) / 2.;
        let row = 5;
        let card_h = 100. + row as f32 * 60. + 30.;
        let y = top + 168. + 80.;
        let general = Rect::new(x, y, half, card_h + 70.);
        card_title(r, general, "General statistics", None);
        let lines: [(&str, &str, String, i64, Color); 5] = [
            (
                "swap-vertical-outline",
                "DNS queries",
                format!("{} (Total)", short(s.queries)),
                s.queries,
                TEXT,
            ),
            (
                "shield-outline",
                "Blocked ads",
                format!("{} ({})", short(ads), pct(ads)),
                ads,
                DASH_MEMORY,
            ),
            (
                "warning-outline",
                "Threats blocked",
                short(o.threats),
                o.threats,
                ORANGE,
            ),
            (
                "eye-off-outline",
                "Adult websites blocked",
                format!("{} ({})", short(o.adult), pct(o.adult)),
                o.adult,
                PURPLE,
            ),
            (
                "search-outline",
                "Safe search used",
                short(o.safe_search),
                o.safe_search,
                DASH_GREEN,
            ),
        ];
        for (n, (icon, name, value, count, color)) in lines.iter().enumerate() {
            let ly = general.y + 92. + n as f32 * 60.;
            ctx.icons
                .draw(r, icon, Rect::new(general.x + 30., ly, 34., 34.), *color);
            widgets::fitted(
                r,
                general.x + 82.,
                ly + 2.,
                name,
                BODY,
                Weight::Regular,
                TEXT,
                280.,
            );
            widgets::text_right(
                r,
                general.x + 570.,
                ly + 2.,
                value,
                BODY,
                Weight::Regular,
                *color,
            );
            bar(
                r,
                Rect::new(general.x + 600., ly + 14., general.w - 630., 8.),
                *count as f64 / total,
                *color,
            );
        }
        let ay = general.y + 92. + 5. * 60. + 8.;
        r.fill(
            Rect::new(general.x + 30., ay, general.w - 60., 1.5),
            TEXT.alpha(0.14),
        );
        ctx.icons.draw(
            r,
            "time-outline",
            Rect::new(general.x + 30., ay + 24., 34., 34.),
            MUTED,
        );
        widgets::text(
            r,
            general.x + 82.,
            ay + 26.,
            "Average processing time",
            BODY,
            Weight::Regular,
            TEXT,
        );
        widgets::text_right(
            r,
            general.right() - 30.,
            ay + 26.,
            &format!("{:.0} ms", s.avg_ms),
            BODY,
            Weight::Regular,
            TEXT,
        );

        let clients = Rect::new(x + half + gap, y, half, general.h);
        list_card(
            r,
            clients,
            "Top clients",
            None,
            "Client",
            "Queries",
            &o.top_clients,
            total,
            TEXT,
            |n| n.to_owned(),
        );

        // Domains.
        let y2 = y + general.h + gap;
        let h2 = 100. + 5. * 56. + 40.;
        let queried = Rect::new(x, y2, half, h2);
        list_card(
            r,
            queried,
            "Top queried domains",
            None,
            "Domain",
            "Queries",
            &o.top_queried,
            total,
            TEXT,
            |n| n.to_owned(),
        );
        let blocked = Rect::new(x + half + gap, y2, half, h2);
        list_card(
            r,
            blocked,
            "Top blocked domains",
            Some(short(s.blocked)),
            "Domain",
            "Blocked queries",
            &o.top_blocked,
            s.blocked.max(1) as f64,
            DASH_MEMORY,
            |n| n.to_owned(),
        );

        // Upstreams.
        let y3 = y2 + h2 + gap;
        let upstreams = Rect::new(x, y3, half, h2);
        let answered: i64 = o.top_upstreams.iter().map(|u| u.1).sum();
        list_card(
            r,
            upstreams,
            "Top upstreams",
            None,
            "Upstream",
            "Queries",
            &o.top_upstreams,
            answered.max(1) as f64,
            TEXT,
            |n| n.to_owned(),
        );
        let times = Rect::new(x + half + gap, y3, half, h2);
        card_title(
            r,
            times,
            "Average upstream response time",
            Some(format!("{:.0} ms", s.avg_ms)),
        );
        widgets::text(
            r,
            times.x + 30.,
            times.y + 96.,
            "Upstream",
            BODY,
            Weight::Semibold,
            TEXT,
        );
        widgets::text_right(
            r,
            times.right() - 30.,
            times.y + 96.,
            "Response time",
            BODY,
            Weight::Semibold,
            TEXT,
        );
        for (n, (name, ms)) in o.upstream_ms.iter().take(5).enumerate() {
            let ly = times.y + 144. + n as f32 * 56.;
            widgets::fitted(
                r,
                times.x + 30.,
                ly,
                name,
                BODY,
                Weight::Regular,
                TEXT,
                times.w - 260.,
            );
            widgets::text_right(
                r,
                times.right() - 30.,
                ly,
                &format!("{ms:.0} ms"),
                BODY,
                Weight::Regular,
                TEXT,
            );
        }
        r.pop_clip();
        self.max_view = (y3 + h2 + 40. + off - 1080.).max(0.);
    }
}

fn card_title(r: &mut Renderer, rect: Rect, title: &str, right: Option<String>) {
    widgets::frost(r, rect);
    widgets::fitted(
        r,
        rect.x + 30.,
        rect.y + 26.,
        title,
        H2,
        Weight::Semibold,
        TEXT,
        rect.w - 200.,
    );
    if let Some(right) = right {
        widgets::text_right(
            r,
            rect.right() - 30.,
            rect.y + 34.,
            &right,
            BODY,
            Weight::Regular,
            MUTED,
        );
    }
}

/// A thin see-through bar, `fraction` full.
fn bar(r: &mut Renderer, rect: Rect, fraction: f64, color: Color) {
    r.rounded(rect, rect.h / 2., TEXT.alpha(0.16));
    let w = (rect.w * fraction.clamp(0., 1.) as f32).max(if fraction > 0. { rect.h } else { 0. });
    if w > 0. {
        r.rounded(Rect::new(rect.x, rect.y, w, rect.h), rect.h / 2., color);
    }
}

/// A card with a column heading line and up to five rows: name, count with share, and a bar.
#[allow(clippy::too_many_arguments)]
fn list_card(
    r: &mut Renderer,
    rect: Rect,
    title: &str,
    right: Option<String>,
    first: &str,
    last: &str,
    items: &[(String, i64)],
    total: f64,
    color: Color,
    name: impl Fn(&str) -> String,
) {
    card_title(r, rect, title, right);
    widgets::text(
        r,
        rect.x + 30.,
        rect.y + 96.,
        first,
        BODY,
        Weight::Semibold,
        TEXT,
    );
    widgets::text_right(
        r,
        rect.right() - 30.,
        rect.y + 96.,
        last,
        BODY,
        Weight::Semibold,
        TEXT,
    );
    for (n, (label, count)) in items.iter().take(5).enumerate() {
        let ly = rect.y + 144. + n as f32 * 56.;
        let share = *count as f64 / total;
        widgets::fitted(
            r,
            rect.x + 30.,
            ly,
            &name(label),
            BODY,
            Weight::Regular,
            TEXT,
            rect.w * 0.4,
        );
        widgets::text_right(
            r,
            rect.x + 570.,
            ly,
            &format!("{} ({:.1}%)", short(*count), share * 100.),
            BODY,
            Weight::Regular,
            color,
        );
        bar(
            r,
            Rect::new(rect.x + 600., ly + 12., rect.w - 630., 8.),
            share,
            color,
        );
    }
}

/// 28 446 as "28.4K", 640 as "640".
fn short(n: i64) -> String {
    match n {
        1_000_000.. => format!("{:.1}M", n as f64 / 1_000_000.),
        10_000.. => format!("{:.1}K", n as f64 / 1_000.),
        1_000.. => format!("{:.2}K", n as f64 / 1_000.),
        _ => n.to_string(),
    }
}
