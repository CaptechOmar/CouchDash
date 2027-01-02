//! About CouchDash: version, licence, and credits for the online data sources (TMDB requires its
//! logo and notice in an About section).
use crate::graphics::renderer::{Rect, Renderer, Weight};
use crate::ui::{Action, Ctx, Key, Screen, theme::*, widgets};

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
        "Everything else comes from your own SABnzbd, Radarr, Sonarr, Seerr and Pi-hole.",
    ),
];

#[derive(Default)]
pub struct About;

impl Screen for About {
    fn key(&mut self, key: Key, _ctx: &mut Ctx) -> Action {
        match key {
            Key::Back | Key::Left | Key::Ok => Action::Pop,
            _ => Action::None,
        }
    }

    fn draw(&mut self, r: &mut Renderer, ctx: &mut Ctx) {
        let x = content().x;
        let w = content().w;
        widgets::heading(r, x, TOP, "About CouchDash");

        // The app's own mark comes first and is larger than any third-party logo.
        let top = 190.;
        ctx.icons
            .draw(r, "app", Rect::new(x, top, 112., 112.), TEXT);
        widgets::text(
            r,
            x + 140.,
            top + 8.,
            "CouchDash",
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
        widgets::paragraph(
            r,
            x,
            y,
            "Alexandria font (SIL Open Font License 1.1), Ionicons (MIT) and build scripts adapted from Luma (MIT). The full notices are in the NOTICE file that comes with the source.",
            BODY,
            MUTED,
            w,
            2,
        );
        widgets::text(
            r,
            x,
            1080. - 70.,
            "CouchDash is not affiliated with SABnzbd, Radarr, Sonarr, Seerr, Pi-hole, TMDB, Trakt, TVmaze, AniList or LG. Back closes this page.",
            SMALL,
            Weight::Regular,
            FAINT,
        );
    }
}
