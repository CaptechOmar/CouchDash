//! About BrewDash: version, licence, and credits for the online data sources (TMDB requires its
//! logo and notice in an About section). Its one row opens the open-source licences.
use crate::graphics::renderer::{Rect, Renderer, Weight};
use crate::ui::{Action, Ctx, Hit, Key, Screen, theme::*, widgets};

/// TMDB's required notice, word for word.
pub const TMDB_NOTICE: &str =
    "This product uses the TMDB API but is not endorsed or certified by TMDB.";

/// The official TMDB logo (primary short, blue) is 273.42 × 35.52.
const TMDB_LOGO_ASPECT: f32 = 273.42 / 35.52;

const SOURCES: [(&str, &str); 4] = [
    (
        "TVmaze",
        "Airing tonight. Data from tvmaze.com, licensed CC BY-SA 4.0.",
    ),
    (
        "AniList",
        "Trending and this season's anime. Data from anilist.co.",
    ),
    (
        "Trakt",
        "Most anticipated movies and series. Data from trakt.tv.",
    ),
    (
        "Your servers",
        "Everything else comes from the apps on your own network that you set up in Settings.",
    ),
];

#[derive(Default)]
pub struct About;

impl Screen for About {
    fn key(&mut self, key: Key, _ctx: &mut Ctx) -> Action {
        match key {
            Key::Back | Key::Left => Action::Pop,
            Key::Ok => Action::Push(Box::new(super::licences::Licences::default())),
            _ => Action::None,
        }
    }

    fn point(&mut self, hit: Hit, _ctx: &mut Ctx) -> bool {
        hit.zone == crate::ui::zone::CONTENT
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        let x = CONTENT.x;
        let w = CONTENT.w;
        widgets::heading(r, x, TOP, "About BrewDash");

        // The app's own mark comes first and is larger than any third-party logo.
        let top = 190.;
        ctx.icons
            .draw(r, "app", Rect::new(x, top, 112., 112.), TEXT);
        widgets::text(
            r,
            x + 140.,
            top + 8.,
            "BrewDash",
            TITLE,
            Weight::Semibold,
            TEXT,
        );
        widgets::text(
            r,
            x + 140.,
            top + 68.,
            &format!("Version {} · Apache License 2.0", env!("CARGO_PKG_VERSION")),
            BODY,
            Weight::Regular,
            MUTED,
        );

        let mut y = top + 170.;
        widgets::text(r, x, y, "Data sources", H2, Weight::Semibold, TEXT);
        y += 60.;
        let panel = Rect::new(x, y, w, 150.);
        r.rounded(panel, RADIUS, PANEL);
        let logo_h = 34.;
        ctx.icons.draw(
            r,
            "tmdb",
            Rect::new(
                panel.x + 36.,
                panel.y + 36.,
                logo_h * TMDB_LOGO_ASPECT,
                logo_h,
            ),
            TEXT,
        );
        widgets::text(
            r,
            panel.x + 36.,
            panel.y + 90.,
            TMDB_NOTICE,
            BODY,
            Weight::Regular,
            TEXT,
        );
        widgets::text_right(
            r,
            panel.right() - 36.,
            panel.y + 36.,
            "Trending, popular and upcoming rows, age ratings",
            SMALL,
            Weight::Regular,
            MUTED,
        );
        y = panel.bottom() + 30.;
        for (name, line) in SOURCES {
            widgets::text(r, x, y, name, BODY, Weight::Semibold, TEXT);
            widgets::fitted(r, x + 230., y, line, BODY, Weight::Regular, MUTED, w - 230.);
            y += 48.;
        }

        y += 30.;
        widgets::text(r, x, y, "Open source", H2, Weight::Semibold, TEXT);
        y += 56.;
        // The only focusable thing on the page, so it is always focused.
        let row = Rect::new(x, y - 8., w, 76.);
        widgets::row(r, row, true);
        crate::ui::hit(row, crate::ui::zone::CONTENT, 0);
        ctx.icons.draw(
            r,
            "ribbon-outline",
            Rect::new(row.x + 28., row.y + 22., 32., 32.),
            TEXT,
        );
        widgets::text(
            r,
            row.x + 80.,
            row.y + 20.,
            "Open-source licences",
            BODY,
            Weight::Semibold,
            TEXT,
        );
        let label_end = row.x + 80. + r.measure("Open-source licences", BODY, Weight::Semibold);
        let summary = super::licences::summary();
        let room = row.right() - 80. - label_end - 40.;
        let summary = r.fit(&summary, SMALL, Weight::Regular, room);
        widgets::text_right(
            r,
            row.right() - 80.,
            row.y + 24.,
            &summary,
            SMALL,
            Weight::Regular,
            MUTED,
        );
        ctx.icons.draw(
            r,
            "chevron-forward-outline",
            Rect::new(row.right() - 60., row.y + 22., 32., 32.),
            TEXT,
        );
        widgets::paragraph(
            r,
            x,
            1080. - 100.,
            "Not affiliated with SABnzbd, NZBGet, qBittorrent, Transmission, Deluge, Radarr, Sonarr, Prowlarr, Bazarr, Seerr, Tautulli, Uptime Kuma, dashdot, MySpeed, AdGuard Home, Pi-hole, TMDB, Trakt, TVmaze, AniList or LG; their names belong to their owners. OK opens the licences, Back closes this page.",
            SMALL,
            FAINT,
            w,
            2,
        );
    }
}
