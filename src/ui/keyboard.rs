//! On-screen keyboard. Text can also come from a hardware keyboard or the phone page.
use super::{Action, Ctx, Key, Screen, theme::*, widgets};
use crate::graphics::renderer::{Color, Rect, Renderer, Weight};

type Done = Box<dyn FnOnce(String, &mut Ctx) -> Action>;

const MAX: usize = 200;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Char(char),
    Shift,
    Backspace,
    /// Switches between letters and symbols.
    Layer,
    Space,
    Clear,
    Phone,
    Done,
}

/// One key: what it does and how wide it is, in key widths.
#[derive(Clone, Copy, Debug)]
struct Key_ {
    kind: Kind,
    w: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shift {
    Off,
    /// For the next letter only.
    Once,
    Caps,
}

fn chars(s: &str) -> impl Iterator<Item = Key_> + '_ {
    s.chars().map(|c| Key_ {
        kind: Kind::Char(c),
        w: 1.,
    })
}

fn key(kind: Kind, w: f32) -> Key_ {
    Key_ { kind, w }
}

/// The rows of keys; every one of the first five is ten key widths wide.
fn layout(symbols: bool) -> Vec<Vec<Key_>> {
    let mut rows = vec![chars("1234567890").collect::<Vec<_>>()];
    if symbols {
        rows.push(chars("!@#$%^&*()").collect());
        rows.push(chars("-_=+[]{}\\|").collect());
        let mut r = vec![key(Kind::Char('~'), 1.5)];
        r.extend(chars(";:\",<>?"));
        r.push(key(Kind::Backspace, 1.5));
        rows.push(r);
    } else {
        rows.push(chars("qwertyuiop").collect());
        rows.push(chars("asdfghjkl'").collect());
        let mut r = vec![key(Kind::Shift, 1.5)];
        r.extend(chars("zxcvbnm"));
        r.push(key(Kind::Backspace, 1.5));
        rows.push(r);
    }
    let mut bottom = vec![key(Kind::Layer, 1.5), key(Kind::Char('@'), 1.)];
    bottom.push(key(Kind::Space, 4.5));
    bottom.extend(chars("./-"));
    rows.push(bottom);
    rows.push(vec![
        key(Kind::Clear, 2.5),
        key(Kind::Phone, 2.5),
        key(Kind::Done, 5.),
    ]);
    rows
}

/// Where a key starts and how far it reaches, in key widths from the left.
fn spans(row: &[Key_]) -> Vec<(f32, f32)> {
    let mut x = 0.;
    row.iter()
        .map(|k| {
            let span = (x, x + k.w);
            x += k.w;
            span
        })
        .collect()
}

pub struct Keyboard {
    title: String,
    text: String,
    row: usize,
    col: usize,
    done: Option<Done>,
    shift: Shift,
    symbols: bool,
    /// Whether the blurred copy of the page behind has been taken yet.
    snapped: bool,
}

/// What pressing a key asks of the screen beyond editing the text.
#[derive(PartialEq, Eq, Debug)]
enum Press {
    Nothing,
    Submit,
    Phone,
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
            row: 1,
            col: 0,
            done: Some(Box::new(done)),
            shift: Shift::Off,
            symbols: false,
            snapped: false,
        }
    }

    fn rows(&self) -> Vec<Vec<Key_>> {
        layout(self.symbols)
    }

    fn push(&mut self, c: char) {
        if self.text.chars().count() < MAX {
            self.text.push(c);
        }
    }

    fn submit(&mut self, ctx: &mut Ctx) -> Action {
        let text = self.text.trim().to_owned();
        let result = self
            .done
            .take()
            .map_or(Action::None, |done| done(text, ctx));
        Action::Many(vec![Action::Pop, result])
    }

    /// Moves to the key above or below whose middle is nearest to this one's.
    fn vertical(&mut self, to: usize) {
        let rows = self.rows();
        let mid = |row: usize, col: usize| {
            let (a, b) = spans(&rows[row])[col];
            (a + b) / 2.
        };
        let here = mid(self.row, self.col);
        self.col = (0..rows[to].len())
            .min_by(|a, b| {
                (mid(to, *a) - here)
                    .abs()
                    .total_cmp(&(mid(to, *b) - here).abs())
            })
            .unwrap_or(0);
        self.row = to;
    }

    fn step(&mut self, key: Key) {
        let rows = self.rows();
        match key {
            Key::Up if self.row > 0 => self.vertical(self.row - 1),
            Key::Down if self.row + 1 < rows.len() => self.vertical(self.row + 1),
            Key::Left => self.col = self.col.saturating_sub(1),
            Key::Right => self.col = (self.col + 1).min(rows[self.row].len() - 1),
            _ => {}
        }
        self.col = self.col.min(rows[self.row].len() - 1);
    }

    fn press(&mut self) -> Press {
        let rows = self.rows();
        let Some(k) = rows.get(self.row).and_then(|r| r.get(self.col)) else {
            return Press::Nothing;
        };
        match k.kind {
            Kind::Char(c) => {
                let c = if self.shift != Shift::Off && !self.symbols {
                    c.to_uppercase().next().unwrap_or(c)
                } else {
                    c
                };
                self.push(c);
                if self.shift == Shift::Once {
                    self.shift = Shift::Off;
                }
            }
            Kind::Shift => {
                self.shift = match self.shift {
                    Shift::Off => Shift::Once,
                    Shift::Once => Shift::Caps,
                    Shift::Caps => Shift::Off,
                };
            }
            Kind::Backspace => {
                self.text.pop();
            }
            Kind::Layer => {
                self.symbols = !self.symbols;
                self.shift = Shift::Off;
                // The same place on the other layer, as near as there is a key.
                let to = self.row;
                self.col = self.col.min(self.rows()[to].len() - 1);
            }
            Kind::Space => self.push(' '),
            Kind::Clear => self.text.clear(),
            Kind::Phone => return Press::Phone,
            Kind::Done => return Press::Submit,
        }
        Press::Nothing
    }
}

impl Screen for Keyboard {
    fn point(&mut self, hit: crate::ui::Hit, _ctx: &mut Ctx) -> bool {
        if hit.zone != crate::ui::zone::KEYS {
            return false;
        }
        self.row = hit.index / 20;
        self.col = hit.index % 20;
        true
    }

    fn overlay(&self) -> bool {
        true
    }

    fn typed(&mut self, text: &str, ctx: &mut Ctx) -> Action {
        self.text = text.chars().take(MAX).collect();
        self.submit(ctx)
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        match key {
            Key::Back => return Action::Pop,
            Key::Char(c) if !c.is_control() => self.push(c),
            Key::Backspace => {
                self.text.pop();
            }
            Key::Play => return self.submit(ctx),
            Key::Ok => match self.press() {
                Press::Submit => return self.submit(ctx),
                Press::Phone => return Action::StartPhone,
                Press::Nothing => {}
            },
            other => self.step(other),
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        // Frosted glass: the page behind, blurred once when the keyboard opens and darkened.
        // Without it (it should always be there) a plain tint does the job.
        if !self.snapped {
            r.snapshot_backdrop();
            self.snapped = true;
        }
        if r.draw_backdrop(0.55) {
            r.fill(Rect::new(0., 0., 1920., 1080.), BG.alpha(0.25));
        } else {
            r.fill(Rect::new(0., 0., 1920., 1080.), BG.alpha(0.72));
        }
        let panel = Rect::new(260., 130., 1400., 800.);
        widgets::frost(r, panel);
        widgets::text(
            r,
            panel.x + 50.,
            panel.y + 36.,
            &self.title,
            H2,
            Weight::Semibold,
            TEXT,
        );
        let field = Rect::new(panel.x + 50., panel.y + 100., panel.w - 100., 76.);
        r.rounded(field, 20., BG.alpha(0.55));
        r.border(field, 20., 1.5, TEXT.alpha(0.16));
        let shown = format!("{}|", self.text);
        let w = r.measure(&shown, H2, Weight::Regular);
        let x = field.x + 24. - (w - (field.w - 48.)).max(0.);
        r.push_clip(field.inset(8.));
        widgets::text(r, x, field.y + 18., &shown, H2, Weight::Regular, TEXT);
        r.pop_clip();

        let (gap, key_h) = (8., 76.);
        let inner = panel.w - 100.;
        let unit = (inner - 9. * gap) / 10.;
        let rows = self.rows();
        for (ri, row) in rows.iter().enumerate() {
            let y = panel.y + 200. + ri as f32 * (key_h + gap);
            for (ci, (k, (from, to))) in row.iter().zip(spans(row)).enumerate() {
                let rect = Rect::new(
                    panel.x + 50. + from * (unit + gap),
                    y,
                    (to - from) * (unit + gap) - gap,
                    key_h,
                );
                let focused = ri == self.row && ci == self.col;
                crate::ui::hit(rect, crate::ui::zone::KEYS, ri * 20 + ci);
                self.draw_key(r, ctx, rect, k.kind, focused);
            }
        }
        let hint = match ctx.phone {
            Some(url) => format!("Or type on your phone: open {url}"),
            None => "Choose Phone to type on your phone instead. Play submits.".into(),
        };
        widgets::fitted(
            r,
            panel.x + 50.,
            panel.y + 200. + rows.len() as f32 * (key_h + gap) + 14.,
            &hint,
            SMALL,
            Weight::Regular,
            MUTED,
            panel.w - 100.,
        );
    }
}

impl Keyboard {
    fn draw_key(&self, r: &mut Renderer, ctx: &Ctx, rect: Rect, kind: Kind, focused: bool) {
        // The actions at the bottom are the same glass buttons as the rest of the app.
        let action = match kind {
            Kind::Clear => Some(("close-outline", "Clear")),
            Kind::Phone => Some(("phone-portrait-outline", "Phone")),
            Kind::Done => Some(("checkmark-outline", "Done")),
            _ => None,
        };
        if let Some((icon, label)) = action {
            widgets::button(r, ctx.icons, rect, icon, label, focused);
            return;
        }
        let radius = 18.;
        if focused {
            r.rounded(rect, radius, TEXT.alpha(0.92));
        } else {
            r.rounded(rect, radius, BG.alpha(0.35));
            // Letters are a touch lighter than the keys that do something else.
            let letter = matches!(kind, Kind::Char(_));
            r.rounded(rect, radius, TEXT.alpha(if letter { 0.14 } else { 0.08 }));
            r.border(rect, radius, 1.5, TEXT.alpha(0.16));
        }
        let fg = if focused { BG } else { TEXT };
        let icon = |r: &mut Renderer, name: &str, tint: Color| {
            ctx.icons.draw(
                r,
                name,
                Rect::new(
                    rect.x + rect.w / 2. - 17.,
                    rect.y + rect.h / 2. - 17.,
                    34.,
                    34.,
                ),
                tint,
            );
        };
        let label = |r: &mut Renderer, text: &str, tint: Color| {
            let w = r.measure(text, H2, Weight::Semibold);
            widgets::text(
                r,
                rect.x + (rect.w - w) / 2.,
                rect.y + (rect.h - H2) / 2.,
                text,
                H2,
                Weight::Semibold,
                tint,
            );
        };
        match kind {
            Kind::Char(c) => {
                let c = if self.shift != Shift::Off && !self.symbols {
                    c.to_uppercase().next().unwrap_or(c)
                } else {
                    c
                };
                label(r, &c.to_string(), fg);
            }
            Kind::Shift => {
                let tint = if focused || self.shift == Shift::Off {
                    fg
                } else {
                    ACCENT
                };
                icon(r, "arrow-up-outline", tint);
                if self.shift == Shift::Caps {
                    // Caps lock: a bar under the arrow.
                    r.rounded(
                        Rect::new(rect.x + rect.w / 2. - 16., rect.bottom() - 16., 32., 5.),
                        2.5,
                        tint,
                    );
                }
            }
            Kind::Backspace => icon(r, "chevron-back-outline", fg),
            Kind::Layer => {
                let text = if self.symbols { "ABC" } else { "?123" };
                let w = r.measure(text, BODY, Weight::Semibold);
                widgets::text(
                    r,
                    rect.x + (rect.w - w) / 2.,
                    rect.y + (rect.h - BODY) / 2.,
                    text,
                    BODY,
                    Weight::Semibold,
                    fg,
                );
            }
            Kind::Space => {
                // A long thin bar, as on a phone keyboard.
                let tint = if focused { BG } else { TEXT.alpha(0.5) };
                r.rounded(
                    Rect::new(
                        rect.x + rect.w / 2. - 70.,
                        rect.y + rect.h / 2. - 3.,
                        140.,
                        6.,
                    ),
                    3.,
                    tint,
                );
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> Keyboard {
        Keyboard::new("Test", "", |_, _| Action::None)
    }

    fn at(k: &mut Keyboard, row: usize, kind: Kind) {
        k.row = row;
        k.col = k.rows()[row]
            .iter()
            .position(|x| x.kind == kind)
            .expect("key");
    }

    #[test]
    fn the_rows_are_ten_keys_wide() {
        for symbols in [false, true] {
            for (n, row) in layout(symbols).iter().take(5).enumerate() {
                let width: f32 = row.iter().map(|k| k.w).sum();
                assert_eq!(width, 10., "row {n}, symbols {symbols}");
            }
        }
    }

    #[test]
    fn typing_shifts_one_letter_then_caps() {
        let mut k = board();
        at(&mut k, 3, Kind::Shift);
        k.press();
        at(&mut k, 1, Kind::Char('q'));
        k.press();
        k.press();
        assert_eq!(k.text, "Qq", "shift is for one letter");
        at(&mut k, 3, Kind::Shift);
        k.press();
        k.press();
        assert_eq!(k.shift, Shift::Caps);
        at(&mut k, 1, Kind::Char('w'));
        k.press();
        k.press();
        assert_eq!(k.text, "QqWW");
    }

    #[test]
    fn symbols_come_from_their_own_layer() {
        let mut k = board();
        at(&mut k, 4, Kind::Layer);
        k.press();
        assert!(k.symbols);
        at(&mut k, 1, Kind::Char('#'));
        k.press();
        at(&mut k, 2, Kind::Char('{'));
        k.press();
        assert_eq!(k.text, "#{");
    }

    #[test]
    fn up_and_down_keep_the_column() {
        let mut k = board();
        at(&mut k, 1, Kind::Char('p'));
        k.step(Key::Down);
        assert_eq!(
            k.rows()[k.row][k.col].kind,
            Kind::Char('\''),
            "the last key of the row below"
        );
        k.step(Key::Down);
        assert_eq!(k.rows()[k.row][k.col].kind, Kind::Backspace);
        k.step(Key::Down);
        k.step(Key::Down);
        assert_eq!(k.rows()[k.row][k.col].kind, Kind::Done);
        k.step(Key::Up);
        assert_eq!(k.rows()[k.row][k.col].kind, Kind::Char('.'));
    }

    #[test]
    fn the_bottom_keys_act() {
        let mut k = board();
        at(&mut k, 4, Kind::Space);
        k.press();
        at(&mut k, 4, Kind::Char('@'));
        k.press();
        assert_eq!(k.text, " @");
        at(&mut k, 5, Kind::Phone);
        assert_eq!(k.press(), Press::Phone);
        at(&mut k, 5, Kind::Clear);
        k.press();
        assert!(k.text.is_empty());
        at(&mut k, 5, Kind::Done);
        assert_eq!(k.press(), Press::Submit);
    }
}
