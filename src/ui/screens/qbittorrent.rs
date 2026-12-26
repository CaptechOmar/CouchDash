//! qBittorrent: speeds, the torrent list with per-torrent actions, and pause, resume and the
//! alternative speed limits for everything.
use super::common::{LIST_ROW, list, list_move, not_set_up, not_set_up_key};
use super::radarr::action_row;
use super::stats;
use crate::core::config::ServiceKind;
use crate::domain::qbittorrent::{self, Overview, Phase, Torrent};
use crate::graphics::renderer::{Color, Rect, Renderer, Weight};
use crate::ui::{
    Action, Ctx, Hit, Inbox, Key, Screen, format, inbox,
    jobs::Loader,
    menu::{Item, Menu},
    theme::*,
    widgets::{self, Scroll},
    zone,
};

const KIND: ServiceKind = ServiceKind::Qbittorrent;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Downloading,
    Seeding,
    Paused,
    Problems,
}

impl Filter {
    const ALL: [Self; 5] = [
        Self::All,
        Self::Downloading,
        Self::Seeding,
        Self::Paused,
        Self::Problems,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::All => "All torrents",
            Self::Downloading => "Downloading",
            Self::Seeding => "Seeding",
            Self::Paused => "Paused",
            Self::Problems => "Stalled or failed",
        }
    }

    fn keeps(self, t: &Torrent) -> bool {
        let phase = t.phase();
        match self {
            Self::All => true,
            Self::Downloading => matches!(phase, Phase::Downloading | Phase::Queued),
            Self::Seeding => phase == Phase::Seeding,
            Self::Paused => phase == Phase::Paused,
            Self::Problems => matches!(phase, Phase::Stalled | Phase::Error),
        }
    }
}

fn phase_color(phase: Phase) -> Color {
    match phase {
        Phase::Downloading => BLUE,
        Phase::Seeding => ACCENT,
        Phase::Stalled | Phase::Checking | Phase::Queued => ORANGE,
        Phase::Paused => MUTED,
        Phase::Error => RED,
    }
}

/// "45 s", "12 min", "3 h 05 min", or "∞" when qBittorrent has no estimate.
fn eta(seconds: i64) -> String {
    match seconds {
        s if !(0..8_640_000).contains(&s) => "∞".into(),
        s if s < 60 => format!("{s} s"),
        s if s < 3600 => format!("{} min", s / 60),
        s => format!("{} h {:02} min", s / 3600, s % 3600 / 60),
    }
}

fn act(
    ctx: &mut Ctx,
    done: &'static str,
    f: impl FnOnce(
        &dyn crate::core::http::Transport,
        &crate::core::config::ServiceConfig,
    ) -> Result<(), String>
    + Send
    + 'static,
) -> Action {
    let c = ctx.config(KIND).clone();
    ctx.jobs.action(done, move |t| f(t, &c));
    Action::None
}

pub struct Qbittorrent {
    data: Loader<Overview>,
    filter: Option<Filter>,
    /// The filter picked in the options menu, applied on the next update.
    chosen: Inbox<Filter>,
    /// Focus is on the buttons row when true, otherwise in the list.
    buttons: bool,
    button: usize,
    focus: usize,
    scroll: Scroll,
}

impl Default for Qbittorrent {
    fn default() -> Self {
        Self {
            data: Loader::default(),
            filter: None,
            chosen: inbox(),
            buttons: false,
            button: 0,
            focus: 0,
            scroll: Scroll::default(),
        }
    }
}

impl Qbittorrent {
    fn filter(&self) -> Filter {
        self.filter.unwrap_or(Filter::All)
    }

    fn visible(&self) -> Vec<Torrent> {
        self.data
            .data
            .as_ref()
            .map(|o| {
                o.torrents
                    .iter()
                    .filter(|t| self.filter().keeps(t))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    fn button_labels(&self) -> Vec<(&'static str, String)> {
        let alt = self.data.data.as_ref().is_some_and(|o| o.alt_speeds);
        vec![
            ("pause", "Pause all".into()),
            ("play", "Resume all".into()),
            (
                "flash-outline",
                format!("Alternative speeds: {}", if alt { "on" } else { "off" }),
            ),
        ]
    }

    fn options(&self) -> Menu {
        let current = self.filter();
        let items = Filter::ALL
            .into_iter()
            .map(|f| {
                let chosen = self.chosen.clone();
                Item::new(f.label(), "list-outline", move |_| {
                    *chosen.borrow_mut() = Some(f);
                    Action::None
                })
                .checked(f == current)
            })
            .collect();
        Menu::new("qBittorrent", items).subtitle("Show")
    }

    fn torrent_menu(&self, t: &Torrent) -> Menu {
        let paused = t.phase() == Phase::Paused;
        let hash = t.hash.clone();
        let mut items = vec![if paused {
            let hash = hash.clone();
            Item::new("Resume", "play", move |ctx| {
                act(ctx, "Resumed", move |tr, c| {
                    qbittorrent::resume(tr, c, Some(&hash))
                })
            })
        } else {
            let hash = hash.clone();
            Item::new("Pause", "pause", move |ctx| {
                act(ctx, "Paused", move |tr, c| {
                    qbittorrent::pause(tr, c, Some(&hash))
                })
            })
        }];
        for (label, files) in [
            ("Remove, keep files", false),
            ("Remove and delete files", true),
        ] {
            let (hash, name) = (hash.clone(), t.name.clone());
            items.push(Item::new(label, "trash-outline", move |_| {
                let hash = hash.clone();
                Action::Push(Box::new(Menu::confirm(
                    format!("Remove {name}?"),
                    if files {
                        "Remove and delete files"
                    } else {
                        "Remove"
                    },
                    move |ctx| {
                        act(ctx, "Removed", move |tr, c| {
                            qbittorrent::delete(tr, c, &hash, files)
                        })
                    },
                )))
            }));
        }
        Menu::new(t.name.clone(), items).subtitle(format!(
            "{} · {}",
            t.phase().label(),
            format::bytes(t.size as f64)
        ))
    }
}

impl Screen for Qbittorrent {
    fn update(&mut self, ctx: &mut Ctx) {
        self.data.poll(ctx.jobs);
        let chosen = self.chosen.borrow_mut().take();
        if let Some(f) = chosen {
            self.filter = Some(f);
            self.focus = 0;
            self.scroll.reset();
        }
        if ctx.configured(KIND) && self.data.due(ctx.jobs, ctx.time, 3.) {
            let c = ctx.config(KIND).clone();
            self.data
                .request(ctx.jobs, ctx.time, move |t| qbittorrent::overview(t, &c));
        }
    }

    fn point(&mut self, hit: Hit, ctx: &mut Ctx) -> bool {
        if !ctx.configured(KIND) {
            return hit.zone == zone::BUTTONS;
        }
        match hit.zone {
            zone::BUTTONS => {
                self.buttons = true;
                self.button = hit.index;
                true
            }
            zone::CONTENT => {
                self.buttons = false;
                self.focus = hit.index;
                true
            }
            _ => false,
        }
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        if !ctx.configured(KIND) {
            return not_set_up_key(key);
        }
        let visible = self.visible();
        if key == Key::Menu {
            return Action::Push(Box::new(self.options()));
        }
        if self.buttons || visible.is_empty() {
            match key {
                Key::Left if self.button == 0 => return Action::FocusRail,
                Key::Left => self.button -= 1,
                Key::Right => self.button = (self.button + 1).min(2),
                Key::Down if !visible.is_empty() => self.buttons = false,
                Key::Back => return Action::FocusRail,
                Key::Ok => {
                    return match self.button {
                        0 => act(ctx, "Paused all", |t, c| qbittorrent::pause(t, c, None)),
                        1 => act(ctx, "Resumed all", |t, c| qbittorrent::resume(t, c, None)),
                        _ => act(ctx, "Speed limits switched", |t, c| {
                            qbittorrent::toggle_alt_speeds(t, c)
                        }),
                    };
                }
                _ => {}
            }
            return Action::None;
        }
        self.focus = self.focus.min(visible.len() - 1);
        match key {
            Key::Up if self.focus == 0 => self.buttons = true,
            Key::Left | Key::Back => return Action::FocusRail,
            Key::Ok => return Action::Push(Box::new(self.torrent_menu(&visible[self.focus]))),
            other => {
                if let Some(f) = list_move(self.focus, visible.len(), other) {
                    self.focus = f;
                }
            }
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        widgets::app_heading(
            r,
            ctx.icons,
            content().x,
            TOP,
            "download-outline",
            "qBittorrent",
        );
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
        let (label, color) = match (self.data.error.is_some(), o.connection.as_str()) {
            (true, _) => ("Not reachable", RED),
            (_, "connected") => ("Connected", ACCENT),
            (_, "firewalled") => ("Firewalled", ORANGE),
            _ => ("Disconnected", RED),
        };
        let left = stats::pill(r, label, color);
        if !o.version.is_empty() {
            stats::caption(r, left, &format!("v{}", o.version));
        }
        let active = o
            .torrents
            .iter()
            .filter(|t| t.phase() == Phase::Downloading)
            .count();
        stats::tiles(
            r,
            160.,
            &[
                (format::speed(o.down as f64), "Download speed", BLUE),
                (format::speed(o.up as f64), "Upload speed", ACCENT),
                (active.to_string(), "Downloading now", TEXT),
                (o.torrents.len().to_string(), "Torrents", TEXT),
            ],
        );
        let labels = self.button_labels();
        let focus = if self.buttons {
            self.button
        } else {
            usize::MAX
        };
        action_row(r, ctx, 300., &labels, focus);
        // Right of the buttons, level with them.
        widgets::text_right(
            r,
            content().right(),
            322.,
            self.filter().label(),
            SMALL,
            Weight::Regular,
            MUTED,
        );

        let visible = self.visible();
        let area = Rect::new(content().x, 400., content().w, 640.);
        if visible.is_empty() {
            widgets::empty(
                r,
                ctx.icons,
                area.x,
                area.y + 20.,
                "download-outline",
                "No torrents to show",
            );
            return;
        }
        self.focus = self.focus.min(visible.len() - 1);
        let focused = (!self.buttons).then_some(self.focus);
        list(
            r,
            area,
            visible.len(),
            focused,
            &mut self.scroll,
            LIST_ROW,
            |r, rect, i, focused| {
                let t = &visible[i];
                widgets::row(r, rect, focused);
                let phase = t.phase();
                widgets::fitted(
                    r,
                    rect.x + 28.,
                    rect.y + 12.,
                    &t.name,
                    BODY,
                    Weight::Semibold,
                    TEXT,
                    rect.w - 560.,
                );
                let detail = format!(
                    "{} · {}{}",
                    format::bytes(t.size as f64),
                    if t.ratio > 0. {
                        format!("ratio {:.2}", t.ratio)
                    } else {
                        "no uploads yet".into()
                    },
                    if t.category.is_empty() {
                        String::new()
                    } else {
                        format!(" · {}", t.category)
                    },
                );
                widgets::fitted(
                    r,
                    rect.x + 28.,
                    rect.y + 50.,
                    &detail,
                    SMALL,
                    Weight::Regular,
                    MUTED,
                    rect.w - 560.,
                );
                widgets::text_right(
                    r,
                    rect.right() - 28.,
                    rect.y + 12.,
                    phase.label(),
                    SMALL,
                    Weight::Semibold,
                    phase_color(phase),
                );
                let speeds = if t.down > 0 || t.up > 0 {
                    format!(
                        "↓ {}  ↑ {}",
                        format::speed(t.down as f64),
                        format::speed(t.up as f64)
                    )
                } else {
                    String::new()
                };
                widgets::text_right(
                    r,
                    rect.right() - 28.,
                    rect.y + 50.,
                    &speeds,
                    SMALL,
                    Weight::Regular,
                    TEXT,
                );
                if phase == Phase::Downloading {
                    widgets::text_right(
                        r,
                        rect.right() - 300.,
                        rect.y + 12.,
                        &eta(t.eta),
                        SMALL,
                        Weight::Regular,
                        MUTED,
                    );
                }
                widgets::progress(
                    r,
                    Rect::new(rect.x + 28., rect.bottom() - 18., rect.w - 56., 8.),
                    t.progress,
                    phase_color(phase),
                );
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eta_reads_naturally() {
        assert_eq!(eta(45), "45 s");
        assert_eq!(eta(720), "12 min");
        assert_eq!(eta(3 * 3600 + 300), "3 h 05 min");
        assert_eq!(eta(8_640_000), "∞");
    }

    #[test]
    fn filters_pick_the_right_torrents() {
        let t = |state: &str| Torrent {
            state: state.into(),
            ..Default::default()
        };
        assert!(Filter::Downloading.keeps(&t("forcedDL")));
        assert!(Filter::Downloading.keeps(&t("queuedDL")));
        assert!(Filter::Seeding.keeps(&t("stalledUP")));
        assert!(Filter::Paused.keeps(&t("stoppedDL")));
        assert!(Filter::Problems.keeps(&t("missingFiles")));
        assert!(!Filter::Paused.keeps(&t("downloading")));
        assert!(Filter::All.keeps(&t("anything")));
    }
}
