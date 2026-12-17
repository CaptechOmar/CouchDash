//! Pop-up option menus and confirmations, drawn over the current screen.
use super::{Action, Ctx, Key, Screen, theme::*, widgets};
use crate::graphics::renderer::{Rect, Renderer, Weight};

type Run = Box<dyn FnOnce(&mut Ctx) -> Action>;

pub struct Item {
    pub label: String,
    pub icon: &'static str,
    pub checked: bool,
    run: Option<Run>,
}

impl Item {
    pub fn new(
        label: impl Into<String>,
        icon: &'static str,
        run: impl FnOnce(&mut Ctx) -> Action + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            icon,
            checked: false,
            run: Some(Box::new(run)),
        }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }
}

pub struct Menu {
    title: String,
    subtitle: String,
    items: Vec<Item>,
    focus: usize,
    scroll: widgets::Scroll,
}

impl Menu {
    pub fn new(title: impl Into<String>, items: Vec<Item>) -> Self {
        let focus = items.iter().position(|i| i.checked).unwrap_or(0);
        Self {
            title: title.into(),
            subtitle: String::new(),
            items,
            focus,
            scroll: widgets::Scroll::default(),
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Label, icon and checked state of each item, for showing the items as rows in a tab.
    pub fn rows(&self) -> impl Iterator<Item = (&str, &'static str, bool)> {
        self.items
            .iter()
            .map(|i| (i.label.as_str(), i.icon, i.checked))
    }

    /// Runs one item without opening the pop-up (used by Settings tabs).
    pub fn run_item(&mut self, index: usize, ctx: &mut Ctx) -> Action {
        self.items
            .get_mut(index)
            .and_then(|i| i.run.take())
            .map_or(Action::None, |run| run(ctx))
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = subtitle.into();
        self
    }

    /// "Are you sure?" with the dangerous choice second, so OK on open does nothing harmful.
    pub fn confirm(
        title: impl Into<String>,
        yes: impl Into<String>,
        run: impl FnOnce(&mut Ctx) -> Action + 'static,
    ) -> Self {
        Self::new(
            title,
            vec![
                Item::new("Cancel", "close-outline", |_| Action::None),
                Item::new(yes, "checkmark-outline", run),
            ],
        )
    }
}

const ROW: f32 = 72.;

impl Screen for Menu {
    fn point(&mut self, hit: crate::ui::Hit, _ctx: &mut Ctx) -> bool {
        if hit.zone == crate::ui::zone::MENU && hit.index < self.items.len() {
            self.focus = hit.index;
            return true;
        }
        false
    }

    fn overlay(&self) -> bool {
        true
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        match key {
            Key::Up => self.focus = self.focus.saturating_sub(1),
            Key::Down => self.focus = (self.focus + 1).min(self.items.len().saturating_sub(1)),
            Key::Back | Key::Menu => return Action::Pop,
            Key::Ok => {
                let Some(item) = self.items.get_mut(self.focus) else {
                    return Action::Pop;
                };
                let result = item.run.take().map_or(Action::None, |run| run(ctx));
                return Action::Many(vec![Action::Pop, result]);
            }
            _ => {}
        }
        Action::None
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        r.fill(Rect::new(0., 0., 1920., 1080.), BG.alpha(0.7));
        let w = 760.;
        let header = if self.subtitle.is_empty() { 100. } else { 140. };
        let list_h = (self.items.len() as f32 * ROW).min(1080. - 240. - header);
        let h = header + list_h + 40.;
        let panel = Rect::new((1920. - w) / 2., (1080. - h) / 2., w, h);
        r.rounded(panel, 24., PANEL);
        widgets::fitted(
            r,
            panel.x + 40.,
            panel.y + 36.,
            &self.title,
            H2,
            Weight::Semibold,
            TEXT,
            w - 80.,
        );
        if !self.subtitle.is_empty() {
            widgets::fitted(
                r,
                panel.x + 40.,
                panel.y + 84.,
                &self.subtitle,
                SMALL,
                Weight::Regular,
                MUTED,
                w - 80.,
            );
        }
        let list = Rect::new(panel.x + 20., panel.y + header, w - 40., list_h);
        self.scroll.follow(
            self.focus as f32 * ROW,
            (self.focus + 1) as f32 * ROW,
            list_h,
        );
        self.scroll.step();
        r.push_clip(list);
        for (i, item) in self.items.iter().enumerate() {
            let y = list.y + i as f32 * ROW - self.scroll.offset;
            if y + ROW < list.y || y > list.bottom() {
                continue;
            }
            let row = Rect::new(list.x, y + 4., list.w, ROW - 8.);
            crate::ui::hit(row, crate::ui::zone::MENU, i);
            let focused = i == self.focus;
            if focused {
                r.rounded(row, 14., PANEL_HI);
            }
            if !item.icon.is_empty() {
                ctx.icons.draw(
                    r,
                    item.icon,
                    Rect::new(row.x + 20., row.y + 16., 32., 32.),
                    if focused { TEXT } else { MUTED },
                );
            }
            widgets::fitted(
                r,
                row.x + 72.,
                row.y + 17.,
                &item.label,
                BODY,
                Weight::Semibold,
                if focused { TEXT } else { MUTED },
                row.w - 140.,
            );
            if item.checked {
                ctx.icons.draw(
                    r,
                    "checkmark-outline",
                    Rect::new(row.right() - 56., row.y + 16., 32., 32.),
                    ACCENT,
                );
            }
        }
        r.pop_clip();
    }
}
