//! MySpeed: the latest speed test, a history chart, averages and the recent tests, with buttons
//! to run a test now and to pause or resume the schedule.
use super::common::{ambient, soft_art};
use super::common::{not_set_up, not_set_up_key};
use super::dash_cards::frost;
use super::popular::glass_button;
use super::stats;
use crate::core::config::{ServiceKind, SpeedRange};
use crate::domain::myspeed::{self, Overview};
use crate::graphics::renderer::{Color, Rect, Renderer, Weight};
use crate::ui::{Action, Ctx, Hit, Key, Screen, format, jobs::Loader, theme::*, widgets, zone};

const KIND: ServiceKind = ServiceKind::Myspeed;

fn mbps(v: f64) -> String {
    if v >= 100. {
        format!("{v:.0} Mbps")
    } else {
        format!("{v:.1} Mbps")
    }
}

#[derive(Default)]
pub struct Myspeed {
    data: Loader<Overview>,
    button: usize,
    shown_at: Option<f64>,
    /// The range the loaded data was asked for.
    loaded_range: Option<SpeedRange>,
}

impl Myspeed {
    fn buttons(&self, range: SpeedRange) -> Vec<(&'static str, String)> {
        let paused = self.data.data.as_ref().is_some_and(|o| o.paused);
        vec![
            ("speedometer-outline", "Run a test now".into()),
            if paused {
                ("play", "Resume schedule".into())
            } else {
                ("pause", "Pause schedule".into())
            },
            ("time-outline", format!("Last {}", range.label())),
        ]
    }
}

impl Screen for Myspeed {
    fn update(&mut self, ctx: &mut Ctx) {
        if self.data.poll(ctx.jobs) {
            self.shown_at.get_or_insert(ctx.time);
        }
        // A running test is checked more often, so the result appears when it finishes.
        let every = if self.data.data.as_ref().is_some_and(|o| o.running) {
            3.
        } else {
            30.
        };
        let range = ctx.settings.myspeed_range;
        let changed = self.loaded_range != Some(range);
        if ctx.configured(KIND)
            && !self.data.loading()
            && (changed || self.data.due(ctx.jobs, ctx.time, every))
        {
            let c = ctx.config(KIND).clone();
            self.loaded_range = Some(range);
            self.data.request(ctx.jobs, ctx.time, move |t| {
                myspeed::overview(t, &c, range.hours())
            });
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
        let count = self.buttons(ctx.settings.myspeed_range).len();
        match key {
            Key::Left if self.button == 0 => return Action::FocusRail,
            Key::Left => self.button -= 1,
            Key::Right => self.button = (self.button + 1).min(count - 1),
            Key::Back => return Action::FocusRail,
            Key::Ok => {
                let c = ctx.config(KIND).clone();
                let paused = self.data.data.as_ref().is_some_and(|o| o.paused);
                match (self.button, paused) {
                    (2, _) => {
                        let mut settings = ctx.settings.clone();
                        settings.myspeed_range = settings.myspeed_range.next();
                        return Action::SaveSettings(Box::new(settings));
                    }
                    (0, _) => ctx
                        .jobs
                        .action("Speed test started", move |t| myspeed::run_test(t, &c)),
                    (_, true) => ctx
                        .jobs
                        .action("Schedule resumed", move |t| myspeed::resume(t, &c)),
                    (_, false) => ctx
                        .jobs
                        .action("Schedule paused", move |t| myspeed::pause(t, &c)),
                }
            }
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        widgets::app_heading(r, ctx.icons, content().x, TOP, "nav-myspeed", "MySpeed");
        if !ctx.configured(KIND) {
            not_set_up(r, ctx, KIND, 220.);
            return;
        }
        let Some(o) = self.data.data.clone() else {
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
        let (label, color) = if o.running {
            ("Testing now", BLUE)
        } else if o.paused {
            ("Schedule paused", ORANGE)
        } else {
            ("Scheduled", ACCENT)
        };
        stats::pill(r, label, color);
        if let Some(error) = &self.data.error {
            widgets::fitted(
                r,
                content().x + 300.,
                TOP + 33.,
                error,
                SMALL,
                Weight::Regular,
                RED,
                800.,
            );
        }

        let range = ctx.settings.myspeed_range;
        let buttons = self.buttons(range);
        self.button = self.button.min(buttons.len() - 1);
        // Glass buttons, like the Popular card's, over the page's own glow.
        let screen = Rect::new(0., 0., 1920., 1080.);
        let art = soft_art(ctx, ambient().as_deref()).map(|t| (t, screen));
        let mut bx = content().x;
        for (i, (icon, label)) in buttons.iter().enumerate() {
            let w = r.measure(label, BODY, Weight::Semibold) + 40. + 40. + 40.;
            let rect = Rect::new(bx, 130., w, 72.);
            glass_button(r, ctx, rect, icon, label, i == self.button, 1., art);
            crate::ui::hit(rect, zone::BUTTONS, i);
            bx += w + 20.;
        }

        let since = format::now().unix_timestamp() - range.hours() * 3600;
        let week = o.summary(since);
        let x = content().x;
        let w = content().w;
        let gap = 18.;

        // Row 1: the week at a glance and the last test.
        let top = 226.;
        let overview = Rect::new(x, top, w * 0.58 - gap / 2., 200.);
        let at = panel(
            r,
            overview,
            &format!("Test overview of the last {}", range.label()),
        );
        let lines = [
            ("Total tests", week.total.to_string()),
            ("Failed tests", week.failed.to_string()),
            ("Average duration", format!("{:.0}s", week.duration)),
        ];
        for (i, (name, value)) in lines.iter().enumerate() {
            readout(r, overview, at + i as f32 * 42., name, value, DASH_GREEN);
        }
        let last = Rect::new(overview.right() + gap, top, w - overview.w - gap, 200.);
        let at = panel(r, last, "Last test");
        let latest = o.latest();
        let dash = || "–".to_owned();
        let lines = [
            (
                "Ping",
                latest.map_or_else(dash, |t| format!("{:.0} ms", t.ping)),
                DASH_GREEN,
            ),
            (
                "Upload",
                latest.map_or_else(dash, |t| mbps(t.upload)),
                ORANGE,
            ),
            (
                "Download",
                latest.map_or_else(dash, |t| mbps(t.download)),
                ORANGE,
            ),
        ];
        for (i, (name, value, color)) in lines.iter().enumerate() {
            readout(r, last, at + i as f32 * 42., name, value, *color);
        }

        // Row 2: the speed history first and widest, then failed and manual tests as rings.
        let top = top + 200. + gap;
        let wide = (w - 2. * gap) * 0.44;
        let narrow = (w - 2. * gap - wide) / 2.;
        let boxes = [
            Rect::new(x, top, wide, 296.),
            Rect::new(x + wide + gap, top, narrow, 296.),
            Rect::new(x + wide + narrow + 2. * gap, top, narrow, 296.),
        ];
        let finished = week.total - week.failed;
        let at = panel(r, boxes[1], "Failed tests");
        ring(
            r,
            boxes[1],
            at,
            &[
                (week.failed as f64 / week.total.max(1) as f64, RED),
                (finished as f64 / week.total.max(1) as f64, BLUE),
            ],
            &week.failed.to_string(),
        );
        let at = panel(r, boxes[2], "Manual tests");
        ring(
            r,
            boxes[2],
            at,
            &[
                (week.manual as f64 / week.total.max(1) as f64, ORANGE),
                (
                    (week.total - week.manual) as f64 / week.total.max(1) as f64,
                    DASH_GREEN,
                ),
            ],
            &week.manual.to_string(),
        );

        // Oldest first, failed tests left out.
        let ok: Vec<&myspeed::Test> = o
            .tests
            .iter()
            .rev()
            .filter(|t| t.error.is_empty() && t.at >= since)
            .collect();
        let grow = stats::grow(self.shown_at.unwrap_or(ctx.time), ctx.time);
        let at = panel(r, boxes[0], "Speed");
        let down = series(&ok, range.daily(), |t| t.download);
        let up = series(&ok, range.daily(), |t| t.upload);
        let peak = down.iter().chain(&up).copied().fold(1., f64::max);
        let area = Rect::new(
            boxes[0].x + 70.,
            at + 6.,
            boxes[0].w - 100.,
            boxes[0].h - (at - boxes[0].y) - 70.,
        );
        axis(r, boxes[0], area, peak, "Mbps");
        line(r, area, &down, peak, DASH_GREEN, grow);
        line(r, area, &up, peak, BLUE, grow);
        legend(r, boxes[0], &[("Download", DASH_GREEN), ("Upload", BLUE)]);
        if ok.is_empty() {
            widgets::text(
                r,
                boxes[0].x + 30.,
                at + 6.,
                "No finished tests yet",
                BODY,
                Weight::Regular,
                MUTED,
            );
        }

        // Row 3: how long tests take, the ping, and the speed ranges.
        let top = top + 296. + gap;
        let height = 1080. - top - 36.;
        let quarter = (w - 3. * gap) / 4.;
        let boxes: Vec<Rect> = (0..4)
            .map(|i| Rect::new(x + i as f32 * (quarter + gap), top, quarter, height))
            .collect();
        let at = panel(r, boxes[0], "Test duration");
        let secs = series(&ok, range.daily(), |t| t.duration);
        let peak = secs.iter().copied().fold(1., f64::max);
        let area = Rect::new(
            boxes[0].x + 70.,
            at + 6.,
            boxes[0].w - 100.,
            height - (at - top) - 40.,
        );
        axis(r, boxes[0], area, peak, "s");
        line(r, area, &secs, peak, DASH_CPU, grow);

        let at = panel(r, boxes[1], "Ping");
        let ping = series(&ok, range.daily(), |t| t.ping);
        let peak = ping.iter().copied().fold(1., f64::max);
        let area = Rect::new(
            boxes[1].x + 70.,
            at + 6.,
            boxes[1].w - 100.,
            height - (at - top) - 40.,
        );
        axis(r, boxes[1], area, peak, "ms");
        line(r, area, &ping, peak, DASH_GREEN, grow);

        for (rect, title, range) in [
            (boxes[2], "Download values", week.download),
            (boxes[3], "Upload values", week.upload),
        ] {
            let at = panel(r, rect, title);
            for (i, (name, v)) in [
                ("Minimum", range.min),
                ("Maximum", range.max),
                ("Average", range.avg),
            ]
            .iter()
            .enumerate()
            {
                readout(r, rect, at + i as f32 * 62., name, &mbps(*v), DASH_GREEN);
            }
        }
    }
}

/// A card with a title; returns where its content starts.
fn panel(r: &mut Renderer, rect: Rect, title: &str) -> f32 {
    frost(r, rect);
    widgets::fitted(
        r,
        rect.x + 26.,
        rect.y + 18.,
        title,
        BODY,
        Weight::Semibold,
        TEXT,
        rect.w - 52.,
    );
    rect.y + 72.
}

/// A name on the left and its value, coloured, on the right.
fn readout(r: &mut Renderer, rect: Rect, y: f32, name: &str, value: &str, color: Color) {
    widgets::text(r, rect.x + 26., y, name, BODY, Weight::Regular, TEXT);
    widgets::text_right(
        r,
        rect.right() - 26.,
        y,
        value,
        BODY,
        Weight::Semibold,
        color,
    );
}

/// A ring with a number in the middle, filling the card below its title.
fn ring(r: &mut Renderer, rect: Rect, at: f32, parts: &[(f64, Color)], centre: &str) {
    let radius = ((rect.bottom() - at - 20.) / 2.).min(rect.w / 2. - 30.);
    let c = (rect.x + rect.w / 2., at + (rect.bottom() - at) / 2.);
    stats::donut(r, c, radius, 30., TRACK, parts);
    let tw = r.measure(centre, TITLE, Weight::Semibold);
    widgets::text(
        r,
        c.0 - tw / 2.,
        c.1 - 28.,
        centre,
        TITLE,
        Weight::Semibold,
        TEXT,
    );
}

/// The top and bottom values of a chart's scale, at its left edge.
fn axis(r: &mut Renderer, card: Rect, area: Rect, peak: f64, unit: &str) {
    widgets::text(
        r,
        card.x + 26.,
        area.y - 10.,
        &format!("{peak:.0}"),
        18.,
        Weight::Regular,
        MUTED,
    );
    widgets::text(
        r,
        card.x + 26.,
        area.bottom() - 22.,
        "0",
        18.,
        Weight::Regular,
        MUTED,
    );
    widgets::text_right(
        r,
        card.right() - 26.,
        card.y + 26.,
        unit,
        SMALL,
        Weight::Regular,
        FAINT,
    );
    for f in [0., 0.5, 1.] {
        r.fill(
            Rect::new(area.x, area.bottom() - area.h * f, area.w, 1.),
            TRACK.alpha(0.6),
        );
    }
}

/// A line with a dot for each reading, scaled to `peak`.
fn line(r: &mut Renderer, area: Rect, values: &[f64], peak: f64, color: Color, grow: f32) {
    let frac: Vec<f64> = values.iter().map(|v| v / peak.max(1.)).collect();
    // Few readings read better with dots; many make the line itself the picture.
    stats::smooth_line(r, area, &frac, 8., color, grow, false, values.len() <= 14);
}

fn legend(r: &mut Renderer, card: Rect, items: &[(&str, Color)]) {
    let mut x = card.x + 26.;
    for (name, color) in items {
        r.rounded(Rect::new(x, card.bottom() - 40., 18., 18.), 9., *color);
        widgets::text(
            r,
            x + 28.,
            card.bottom() - 46.,
            name,
            SMALL,
            Weight::Regular,
            MUTED,
        );
        x += 28. + r.measure(name, SMALL, Weight::Regular) + 30.;
    }
}

/// One value per test, or for long ranges one average per day (oldest first in, oldest first out).
fn series(tests: &[&myspeed::Test], daily: bool, pick: fn(&myspeed::Test) -> f64) -> Vec<f64> {
    if !daily {
        return tests.iter().map(|t| pick(t)).collect();
    }
    let offset = i64::from(format::local_offset().whole_seconds());
    let mut days: Vec<(i64, f64, usize)> = Vec::new();
    for t in tests {
        let day = (t.at + offset).div_euclid(86_400);
        match days.last_mut() {
            Some(d) if d.0 == day => {
                d.1 += pick(t);
                d.2 += 1;
            }
            _ => days.push((day, pick(t), 1)),
        }
    }
    days.iter().map(|d| d.1 / d.2 as f64).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test(at: i64, download: f64) -> myspeed::Test {
        myspeed::Test {
            at,
            download,
            ..Default::default()
        }
    }

    #[test]
    fn long_ranges_average_each_day() {
        let day = 86_400;
        let base = 20_000 * day + 12 * 3600;
        let tests = [
            test(base, 100.),
            test(base + 60, 300.),
            test(base + day, 50.),
        ];
        let refs: Vec<&myspeed::Test> = tests.iter().collect();
        assert_eq!(series(&refs, true, |t| t.download), vec![200., 50.]);
        assert_eq!(series(&refs, false, |t| t.download), vec![100., 300., 50.]);
    }
}
