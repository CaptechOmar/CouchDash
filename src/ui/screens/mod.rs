//! One module per section, plus pieces they share.
pub mod about;
pub mod adguard;
pub mod bazarr;
pub mod calendar;
pub mod common;
pub mod dashboard;
pub mod dashdot;
pub mod deluge;
pub mod licences;
pub mod myspeed;
pub mod nzbget;
pub mod online;
pub mod pihole;
pub mod prowlarr;
pub mod qbittorrent;
pub mod radarr;
pub mod sabnzbd;
pub mod search;
pub mod seerr;
pub mod settings;
pub mod sites;
pub mod sonarr;
pub mod stats;
pub mod tautulli;
pub mod transmission;
pub mod uptimekuma;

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
        Section::Nzbget => Box::new(nzbget::Nzbget::default()),
        Section::Qbittorrent => Box::new(qbittorrent::Qbittorrent::default()),
        Section::Prowlarr => Box::new(prowlarr::Prowlarr::default()),
        Section::Tautulli => Box::new(tautulli::Tautulli::default()),
        Section::Bazarr => Box::new(bazarr::Bazarr::default()),
        Section::Transmission => Box::new(transmission::Transmission::default()),
        Section::Deluge => Box::new(deluge::Deluge::default()),
        Section::UptimeKuma => Box::new(uptimekuma::UptimeKuma::default()),
        Section::Dashdot => Box::new(dashdot::Dashdot::default()),
        Section::Myspeed => Box::new(myspeed::Myspeed::default()),
        Section::Adguard => Box::new(adguard::Adguard::default()),
        Section::Sites => Box::new(sites::Sites::default()),
    }
}
