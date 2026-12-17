//! MySpeed: the latest speed test, a history chart, averages and the recent tests, with buttons
//! to run a test now and to pause or resume the schedule.
use super::common::{not_set_up, not_set_up_key};
use super::radarr::action_row;
use super::stats;
use crate::core::config::ServiceKind;
use crate::domain::myspeed::{self, Overview};
use crate::graphics::renderer::{Rect, Renderer, Weight};
use crate::ui::{Action, Ctx, Hit, Key, Screen, format, jobs::Loader, theme::*, widgets, zone};

const KIND: ServiceKind = ServiceKind::Myspeed;

fn mbps(v: f64) -> String {
    if v >= 100. {
        format!("{v:.0} Mbps")
    } else {
        format!("{v:.1} Mbps")
    }
}

/// "08:30" in the TV's local time.
fn clock(unix: i64) -> String {
    let at = time::OffsetDateTime::from_unix_timestamp(unix)
        .map(|t| t.to_offset(format::local_offset()))
        .unwrap_or_else(|_| format::now());
    format!("{:02}:{:02}", at.hour(), at.minute())
}

#[derive(Default)]
pub struct Myspeed {
    data: Loader<Overview>,
    button: usize,
    shown_at: Option<f64>,
}

impl Myspeed {
    fn buttons(&self) -> Vec<(&'static str, String)> {
        let paused = self.data.data.as_ref().is_some_and(|o| o.paused);
        vec![
            ("speedometer-outline", "Run a test now".into()),
            if paused {
                ("play", "Resume schedule".into())
            } else {
                ("pause", "Pause schedule".into())
            },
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
        if ctx.configured(KIND) && self.data.due(ctx.jobs, ctx.time, every) {
            let c = ctx.config(KIND).clone();
            self.data
                .request(ctx.jobs, ctx.time, move |t| myspeed::overview(t, &c));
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
        let count = self.buttons().len();
        match key {
            Key::Left if self.button == 0 => return Action::FocusRail,
            Key::Left => self.button -= 1,
            Key::Right => self.button = (self.button + 1).min(count - 1),
            Key::Back => return Action::FocusRail,
            Key::Ok => {
                let c = ctx.config(KIND).clone();
                let paused = self.data.data.as_ref().is_some_and(|o| o.paused);
                match (self.button, paused) {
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
        widgets::heading(r, content().x, TOP, "MySpeed");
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

        let latest = o.latest();
        let dash = || "–".to_owned();
        stats::tiles(
            r,
            160.,
            &[
                (
                    latest.map_or_else(dash, |t| mbps(t.download)),
                    "Download",
                    BLUE,
                ),
                (
                    latest.map_or_else(dash, |t| mbps(t.upload)),
                    "Upload",
                    ACCENT,
                ),
                (
                    latest.map_or_else(dash, |t| format!("{:.0} ms", t.ping)),
                    "Ping",
                    TEXT,
                ),
                (latest.map_or_else(dash, |t| clock(t.at)), "Last test", TEXT),
            ],
        );
        let buttons = self.buttons();
        self.button = self.button.min(buttons.len() - 1);
        action_row(r, ctx, 300., &buttons, self.button);

        let card = Rect::new(content().x, 410., content().w * 0.58, 630.);
        let body = widgets::card(
            r,
            ctx.icons,
            card,
            "pulse-outline",
            "From MySpeed",
            "Recent tests",
        );
        widgets::text_right(
            r,
            card.right() - 30.,
            card.y + 40.,
            "upload",
            SMALL,
            Weight::Regular,
            ACCENT,
        );
        widgets::text_right(
            r,
            card.right() - 150.,
            card.y + 40.,
            "download",
            SMALL,
            Weight::Regular,
            BLUE,
        );
        // Oldest first, failed tests left out.
        let ok: Vec<&myspeed::Test> = o
            .tests
            .iter()
            .rev()
            .filter(|t| t.error.is_empty())
            .collect();
        let grow = stats::grow(self.shown_at.unwrap_or(ctx.time), ctx.time);
        let step = (ok.len() / 6).max(1);
        stats::grouped_bars(
            r,
            Rect::new(
                card.x + 30.,
                body + 10.,
                card.w - 60.,
                card.bottom() - body - 40.,
            ),
            &[
                (BLUE.alpha(0.8), ok.iter().map(|t| t.download).collect()),
                (ACCENT, ok.iter().map(|t| t.upload).collect()),
            ],
            grow,
            |i| {
                (i % step == 0)
                    .then(|| ok.get(i).map(|t| clock(t.at)))
                    .flatten()
            },
        );
        if ok.is_empty() {
            widgets::text(
                r,
                card.x + 30.,
                body + 10.,
                "No finished tests yet",
                BODY,
                Weight::Regular,
                MUTED,
            );
        }

        let x = card.right() + 24.;
        let w = content().right() - x;
        let avg = o.averages();
        let averages = Rect::new(x, 410., w, 300.);
        let at = widgets::card(
            r,
            ctx.icons,
            averages,
            "trending-up-outline",
            "From MySpeed",
            "Averages",
        );
        let rows = [
            (
                "Download",
                mbps(avg.download),
                format!("best {}", mbps(avg.best_download)),
            ),
            (
                "Upload",
                mbps(avg.upload),
                format!("best {}", mbps(avg.best_upload)),
            ),
            (
                "Ping",
                format!("{:.0} ms", avg.ping),
                format!("{} tests", avg.count),
            ),
        ];
        for (i, (name, value, note)) in rows.iter().enumerate() {
            let y = at - 6. + i as f32 * 62.;
            widgets::text(r, averages.x + 30., y, name, SMALL, Weight::Regular, MUTED);
            widgets::text(r, averages.x + 190., y, value, BODY, Weight::Semibold, TEXT);
            widgets::text_right(
                r,
                averages.right() - 30.,
                y + 2.,
                note,
                SMALL,
                Weight::Regular,
                FAINT,
            );
        }

        let recent = Rect::new(x, 726., w, 314.);
        let at = widgets::card(
            r,
            ctx.icons,
            recent,
            "time-outline",
            "From MySpeed",
            "Latest results",
        );
        for (i, t) in o.tests.iter().take(4).enumerate() {
            let y = at - 6. + i as f32 * 52.;
            widgets::text(
                r,
                recent.x + 30.,
                y,
                &clock(t.at),
                SMALL,
                Weight::Regular,
                MUTED,
            );
            if t.error.is_empty() {
                widgets::text(
                    r,
                    recent.x + 130.,
                    y,
                    &format!(
                        "{:.0} / {:.0} Mbps · {:.0} ms",
                        t.download, t.upload, t.ping
                    ),
                    SMALL,
                    Weight::Regular,
                    TEXT,
                );
            } else {
                widgets::fitted(
                    r,
                    recent.x + 130.,
                    y,
                    "Failed",
                    SMALL,
                    Weight::Regular,
                    RED,
                    w - 260.,
                );
            }
            if t.kind == "custom" {
                widgets::text_right(
                    r,
                    recent.right() - 30.,
                    y,
                    "manual",
                    SMALL,
                    Weight::Regular,
                    FAINT,
                );
            }
        }
    }
}
