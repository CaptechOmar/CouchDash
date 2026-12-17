//! On-screen keyboard. Text can also come from a hardware keyboard, the setup page, or the
//! keyboard's own typing page (Phone shows its QR code beside the keys).
use super::{Action, Ctx, Key, Screen, theme::*, widgets};
use crate::graphics::renderer::{Rect, Renderer, Weight};

type Done = Box<dyn FnOnce(String, &mut Ctx) -> Action>;

const ROWS: [&str; 3] = ["abcdefghijklm", "nopqrstuvwxyz", "1234567890-.:/'"];
const ACTIONS: [&str; 5] = ["Space", "Delete", "Clear", "Phone", "Done"];

pub struct Keyboard {
    title: String,
    text: String,
    row: usize,
    col: usize,
    done: Option<Done>,
    shift: bool,
}

impl Keyboard {
    pub fn new(
        title: impl Into<String>,
        initial: &str,
        done: impl FnOnce(String, &mut Ctx) -> Action + 'static,
    ) -> Self {
        Self {
            title: title.into(),
            text: initial.to_owned(),
            row: 0,
            col: 0,
            done: Some(Box::new(done)),
            shift: false,
        }
    }

    fn row_len(&self, row: usize) -> usize {
        ROWS.get(row).map_or(ACTIONS.len(), |r| r.chars().count())
    }

    fn submit(&mut self, ctx: &mut Ctx) -> Action {
        let text = self.text.trim().to_owned();
        let result = self
            .done
            .take()
            .map_or(Action::None, |done| done(text, ctx));
        Action::Many(vec![Action::Pop, Action::StopTyping, result])
    }
}

impl Screen for Keyboard {
    fn point(&mut self, hit: crate::ui::Hit, _ctx: &mut Ctx) -> bool {
        if hit.zone != crate::ui::zone::KEYS {
            return false;
        }
        if hit.index >= 100 {
            self.row = ROWS.len();
            self.col = hit.index - 100;
        } else {
            self.row = hit.index / 20;
            self.col = hit.index % 20;
        }
        true
    }

    fn overlay(&self) -> bool {
        true
    }

    fn typed(&mut self, text: &str, ctx: &mut Ctx) -> Action {
        self.text = text.chars().take(200).collect();
        self.submit(ctx)
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        match key {
            Key::Back => return Action::Many(vec![Action::Pop, Action::StopTyping]),
            Key::Up => self.row = self.row.saturating_sub(1),
            Key::Down => self.row = (self.row + 1).min(ROWS.len()),
            Key::Left => self.col = self.col.saturating_sub(1),
            Key::Right => self.col += 1,
            Key::Char(c) if !c.is_control() && self.text.chars().count() < 200 => self.text.push(c),
            Key::Backspace => {
                self.text.pop();
            }
            Key::Play => return self.submit(ctx),
            Key::Ok => {
                if self.row < ROWS.len() {
                    let c = ROWS[self.row].chars().nth(self.col).unwrap_or(' ');
                    let c = if self.shift {
                        c.to_ascii_uppercase()
                    } else {
                        c
                    };
                    self.shift = false;
                    if self.text.chars().count() < 200 {
                        self.text.push(c);
                    }
                } else {
                    match ACTIONS[self.col.min(ACTIONS.len() - 1)] {
                        "Space" => self.text.push(' '),
                        "Delete" => {
                            self.text.pop();
                        }
                        "Clear" => self.text.clear(),
                        "Phone" => return Action::StartTyping,
                        _ => return self.submit(ctx),
                    }
                }
            }
            _ => {}
        }
        self.col = self.col.min(self.row_len(self.row) - 1);
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        r.fill(Rect::new(0., 0., 1920., 1080.), BG.alpha(0.8));
        // With the phone page open the panel widens to hold its QR code beside the keys.
        let panel = if ctx.typing.is_some() {
            Rect::new(60., 170., 1800., 740.)
        } else {
            Rect::new(260., 170., 1400., 740.)
        };
        r.rounded(panel, 24., PANEL);
        widgets::text(
            r,
            panel.x + 50.,
            panel.y + 40.,
            &self.title,
            H2,
            Weight::Semibold,
            TEXT,
        );
        let qr_w = if ctx.typing.is_some() { 370. } else { 0. };
        let field = Rect::new(panel.x + 50., panel.y + 100., panel.w - 100. - qr_w, 76.);
        r.rounded(field, 14., BG);
        let shown = format!("{}|", self.text);
        let w = r.measure(&shown, H2, Weight::Regular);
        let x = field.x + 24. - (w - (field.w - 48.)).max(0.);
        r.push_clip(field.inset(8.));
        widgets::text(r, x, field.y + 18., &shown, H2, Weight::Regular, TEXT);
        r.pop_clip();

        let key_w = 84.;
        let gap = 6.;
        for (ri, row) in ROWS.iter().enumerate() {
            for (ci, c) in row.chars().enumerate() {
                let rect = Rect::new(
                    panel.x + 50. + ci as f32 * (key_w + gap),
                    panel.y + 210. + ri as f32 * (key_w + gap),
                    key_w,
                    key_w,
                );
                let focused = ri == self.row && ci == self.col;
                crate::ui::hit(rect, crate::ui::zone::KEYS, ri * 20 + ci);
                r.rounded(rect, 14., if focused { TEXT } else { PANEL_HI });
                let label = c.to_string();
                let lw = r.measure(&label, H2, Weight::Semibold);
                widgets::text(
                    r,
                    rect.x + (key_w - lw) / 2.,
                    rect.y + 26.,
                    &label,
                    H2,
                    Weight::Semibold,
                    if focused { BG } else { TEXT },
                );
            }
        }
        let mut x = panel.x + 50.;
        for (ci, label) in ACTIONS.iter().enumerate() {
            let w = if *label == "Done" { 300. } else { 220. };
            let rect = Rect::new(x, panel.y + 520., w, 80.);
            let focused = self.row == ROWS.len() && self.col == ci;
            crate::ui::hit(rect, crate::ui::zone::KEYS, 100 + ci);
            let icon = match *label {
                "Delete" => "chevron-back-outline",
                "Phone" => "phone-portrait-outline",
                "Done" => "checkmark-outline",
                _ => "",
            };
            widgets::button(r, ctx.icons, rect, icon, label, focused);
            x += w + 16.;
        }
        let hint = match ctx.typing {
            Some(url) => format!(
                "Scan the code or open {url} on your phone: what you send is used straight away."
            ),
            None => "Choose Phone to type on your phone instead. Play submits.".into(),
        };
        if let Some(url) = ctx.typing {
            let side = Rect::new(panel.right() - 330., panel.y + 100., 290., 420.);
            r.rounded(side, 18., BG);
            widgets::text(
                r,
                side.x + 24.,
                side.y + 20.,
                "Type on your phone",
                BODY,
                Weight::Semibold,
                TEXT,
            );
            widgets::qr(
                r,
                Rect::new(side.x + 24., side.y + 70., side.w - 48., side.w - 48.),
                url,
            );
            widgets::paragraph(
                r,
                side.x + 24.,
                side.y + 340.,
                "This page only types. It closes with the keyboard.",
                16.,
                FAINT,
                side.w - 48.,
                3,
            );
        }
        widgets::fitted(
            r,
            panel.x + 50.,
            panel.y + 640.,
            &hint,
            SMALL,
            Weight::Regular,
            MUTED,
            panel.w - 100.,
        );
    }
}
