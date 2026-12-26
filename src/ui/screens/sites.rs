//! The user's own local web pages (for example a Pi-hole or router dashboard). They open in their
//! own TV app when one is installed, else in the TV's browser; only addresses on the local network are accepted.
use super::common::{list, list_move};
use crate::adapters::browser;
use crate::core::config::{MAX_SITES, Site, local_url};
use crate::graphics::renderer::{Rect, Renderer, Weight};
use crate::ui::{
    Action, Ctx, Hit, Key, Screen,
    keyboard::Keyboard,
    menu::{Item, Menu},
    theme::*,
    widgets::{self, Scroll},
    zone,
};

#[derive(Default)]
pub struct Sites {
    /// Opened from Settings, so Back returns there rather than to the side menu.
    from_settings: bool,
    focus: usize,
    scroll: Scroll,
}

impl Sites {
    /// The page as Settings opens it: Back returns to Settings.
    pub fn from_settings() -> Self {
        Self {
            from_settings: true,
            ..Self::default()
        }
    }
}

fn save(ctx: &Ctx, change: impl FnOnce(&mut Vec<Site>)) -> Action {
    let mut settings = ctx.settings.clone();
    change(&mut settings.sites);
    Action::SaveSettings(Box::new(settings))
}

fn open(ctx: &mut Ctx, site: &Site) -> Action {
    let (name, url) = (site.name.clone(), site.url.clone());
    ctx.jobs.action(format!("Opening {name}"), move |_| {
        browser::open_site(&name, &url)
    });
    Action::None
}

/// Asks for a name, then the address, then saves (replacing `index` when editing).
pub fn site_editor(index: Option<usize>, name: &str, url: &str) -> Action {
    let url = if url.is_empty() {
        "http://".to_owned()
    } else {
        url.to_owned()
    };
    Action::Push(Box::new(Keyboard::new(
        "Site name",
        name,
        move |name, _| {
            let name = if name.trim().is_empty() {
                "My site".to_owned()
            } else {
                name
            };
            Action::Push(Box::new(Keyboard::new(
                format!("Address for {name} (local network only)"),
                &url,
                move |address, ctx| match local_url(&address) {
                    Ok(url) => {
                        let site = Site {
                            name: name.clone(),
                            url,
                        };
                        Action::Many(vec![
                            save(ctx, |sites| match index {
                                Some(i) if i < sites.len() => sites[i] = site,
                                _ => sites.push(site),
                            }),
                            Action::Toast(format!("{name} saved")),
                        ])
                    }
                    Err(error) => Action::Toast(error.into()),
                },
            )))
        },
    )))
}

impl Screen for Sites {
    fn point(&mut self, hit: Hit, _ctx: &mut Ctx) -> bool {
        if hit.zone == zone::CONTENT {
            self.focus = hit.index;
            return true;
        }
        false
    }

    fn key(&mut self, key: Key, ctx: &mut Ctx) -> Action {
        let len = ctx.settings.sites.len() + 1;
        if let Some(next) = list_move(self.focus, len, key) {
            self.focus = next;
            return Action::None;
        }
        let index = self.focus;
        let site = ctx.settings.sites.get(index).cloned();
        match (key, site) {
            (Key::Back, _) if self.from_settings => Action::Pop,
            (Key::Left | Key::Back, _) => Action::FocusRail,
            (Key::Ok | Key::Menu, None) => {
                if ctx.settings.sites.len() >= MAX_SITES {
                    Action::Toast(format!("Up to {MAX_SITES} sites"))
                } else {
                    site_editor(None, "", "")
                }
            }
            (Key::Ok, Some(site)) => open(ctx, &site),
            (Key::Menu, Some(site)) => {
                let count = ctx.settings.sites.len();
                let (s1, s2) = (site.clone(), site.clone());
                let mut items = vec![
                    Item::new("Open", "open-outline", move |ctx| open(ctx, &s1)),
                    Item::new("Edit", "create-outline", move |_| {
                        site_editor(Some(index), &s2.name, &s2.url)
                    }),
                ];
                if index > 0 {
                    items.push(Item::new("Move up", "arrow-up-outline", move |ctx| {
                        save(ctx, |s| s.swap(index, index - 1))
                    }));
                }
                if index + 1 < count {
                    items.push(Item::new("Move down", "arrow-down-outline", move |ctx| {
                        save(ctx, |s| s.swap(index, index + 1))
                    }));
                }
                let name = site.name.clone();
                items.push(Item::new("Remove", "trash-outline", move |_| {
                    Action::Push(Box::new(Menu::confirm(
                        format!("Remove {name}?"),
                        "Remove",
                        move |ctx| {
                            save(ctx, |s| {
                                if index < s.len() {
                                    s.remove(index);
                                }
                            })
                        },
                    )))
                }));
                Action::Push(Box::new(
                    Menu::new(site.name.clone(), items).subtitle(site.url.clone()),
                ))
            }
            _ => Action::None,
        }
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        widgets::app_heading(r, ctx.icons, content().x, TOP, "globe-outline", "My sites");
        widgets::text(
            r,
            content().x,
            TOP + 86.,
            "Your own pages on the local network. They open in their own TV app when installed, else in the browser; hold OK to edit.",
            BODY,
            Weight::Regular,
            MUTED,
        );
        let sites = &ctx.settings.sites;
        let area = Rect::new(content().x, 220., 1200., 1080. - 250.);
        let len = sites.len() + 1;
        self.focus = self.focus.min(len - 1);
        let icons = ctx.icons;
        list(
            r,
            area,
            len,
            Some(self.focus),
            &mut self.scroll,
            112.,
            |r, rect, i, focused| {
                widgets::row(r, rect, focused);
                match sites.get(i) {
                    Some(site) => {
                        icons.draw(
                            r,
                            "globe-outline",
                            Rect::new(rect.x + 28., rect.y + 25., 44., 44.),
                            ACCENT,
                        );
                        widgets::fitted(
                            r,
                            rect.x + 96.,
                            rect.y + 14.,
                            &site.name,
                            BODY,
                            Weight::Semibold,
                            TEXT,
                            rect.w - 200.,
                        );
                        widgets::fitted(
                            r,
                            rect.x + 96.,
                            rect.y + 52.,
                            &site.url,
                            SMALL,
                            Weight::Regular,
                            MUTED,
                            rect.w - 200.,
                        );
                        icons.draw(
                            r,
                            "open-outline",
                            Rect::new(rect.right() - 70., rect.y + 31., 32., 32.),
                            if focused { TEXT } else { FAINT },
                        );
                    }
                    None => {
                        icons.draw(
                            r,
                            "add-circle-outline",
                            Rect::new(rect.x + 28., rect.y + 25., 44., 44.),
                            TEXT,
                        );
                        widgets::text(
                            r,
                            rect.x + 96.,
                            rect.y + 30.,
                            "Add a site",
                            BODY,
                            Weight::Semibold,
                            TEXT,
                        );
                    }
                }
            },
        );
        let side = Rect::new(
            content().x + 1260.,
            220.,
            content().right() - content().x - 1260.,
            380.,
        );
        crate::ui::widgets::frost(r, side);
        widgets::paragraph(
            r,
            side.x + 30.,
            side.y + 30.,
            "Add pages such as your Pi-hole admin or router page. Addresses must be on your network: a private IP, or a name like nas.local. Adding them from your phone (Settings > Set up with your phone) is quicker.",
            SMALL,
            MUTED,
            side.w - 60.,
            10,
        );
    }
}
