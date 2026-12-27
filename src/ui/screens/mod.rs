//! One module per section, plus pieces they share.
pub mod about;
pub mod adguard;
pub mod appearance;
pub mod calendar;
pub mod common;
pub mod dash_cards;
pub mod dashboard;
pub mod dashdot;
pub mod discover;
pub mod grid;
pub mod myspeed;
pub mod online;
pub mod person;
pub mod pihole;
pub mod popular;
pub mod qbittorrent;
pub mod qbittorrent_detail;
pub mod radarr;
pub mod recent;
pub mod sabnzbd;
pub mod search;
pub mod seerr;
pub mod settings;
pub mod shelf;
pub mod sites;
pub mod sonarr;
pub mod stats;
pub mod title;

use super::{Screen, app::Section};

pub fn make(section: Section) -> Box<dyn Screen> {
    match section {
        Section::Dashboard => Box::new(dashboard::Dashboard::default()),
        Section::Sabnzbd => Box::new(sabnzbd::Sabnzbd::default()),
        Section::Radarr => Box::new(radarr::Radarr::default()),
        Section::Sonarr => Box::new(sonarr::Sonarr::default()),
        Section::Seerr => Box::new(seerr::Seerr::default()),
        Section::Settings => Box::new(settings::SettingsScreen::default()),
        Section::Calendar => Box::new(calendar::Calendar::default()),
        Section::Pihole => Box::new(pihole::Pihole::default()),
        Section::Sites => Box::new(sites::Sites::default()),
        Section::Adguard => Box::new(adguard::Adguard::default()),
        Section::Myspeed => Box::new(myspeed::Myspeed::default()),
        Section::Dashdot => Box::new(dashdot::Dashdot::default()),
        Section::Qbittorrent => Box::new(qbittorrent::Qbittorrent::default()),
    }
}
