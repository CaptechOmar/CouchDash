# Decisions

## Decided (2026-11-28)

1. **Seerr and lookup posters.** CouchDash first asks Seerr's image proxy (`/imageproxy/tmdb/…`, served from Seerr's own cache when it has one). If Seerr has no proxy, posters come straight from TMDB. Posters are only kept in memory: at most about 240, least recently shown dropped first. Nothing is written to the TV's storage.
2. **Adding movies and series.** CouchDash lists the quality profiles already set up in Radarr or Sonarr, best first (4K, then HD, then SD), so OK on the first one picks the best. Fixed defaults: Radarr minimum availability *Released*; Sonarr monitors *all* episodes and uses season folders.
3. **Options button.** Hold OK for about half a second. Every LG remote has OK, including Magic Remotes without colour keys. The colour keys also open options where the remote has them, and each section's options menu is also its last tab.
4. **Phone page port.** As in Luma: a fresh port from the system's high ephemeral range each time, on the TV's LAN address only, with a new token each time. It closes after 15 idle minutes.
5. **Magic Remote.** Pointing focuses whatever is under the pointer, clicking chooses it, and the wheel scrolls.
6. **No splash screen** for now.
7. **No GitHub repository or CI** for now (local checks only).
8. **Exiting.** Back from a section opens the rail; Back on the dashboard rail twice within 2.5 seconds exits.
9. **API versions.** Every server is asked for its version and the screens adapt: Sonarr v3, v4 and v5 and Radarr v3 to v5 all serve the `/api/v3` endpoints CouchDash uses (Settings shows the server version and whether Sonarr's v5 API is there). Sonarr v3 still needs a language profile when adding a series, so CouchDash sends the first one when the server has them. Seerr, Overseerr and Jellyseerr share one API; Pi-hole v5 and v6 are both supported.
10. **Trending page** (2026-11-28): recently added to Radarr, TMDB trending, popular and upcoming movies and series, and Trakt's most anticipated movies and series. Titles already in Radarr or Sonarr are left out. OK on a title adds it through Radarr or Sonarr (choosing the quality profile), or requests it through Seerr when those are not set up.
11. **Server details:** a System tab in Radarr and Sonarr with version, branch, uptime, OS, runtime, database, every disk the server sees, root folders and health.
12. **Keyless lists** (2026-11-28): "Airing tonight" from TVmaze (country set under Settings > Online lists, US when empty) and trending and this season's anime from AniList. They need no keys, ask a few times an hour at most, and identify only as `CouchDash/<version>`. Airing tonight and anime rows keep shows you already have (anime has no IDs shared with Sonarr); OK on one opens or adds it through Sonarr/Radarr.
13. **Dashboard layout** (2026-11-28): the user arranges it. Hold OK on a card to move it, hide it, show hidden cards again or reset. New cards: search bar, quick actions, coming soon, missing movies, popular and upcoming movies (TMDB).
14. **License: Apache-2.0** (2026-11-28). The project is open source and wants credit when others use it. Apache-2.0 requires anyone redistributing the code, changed or not, to keep the `NOTICE` file, which names CouchDash and the third-party parts; MIT only asks to keep a copyright line. Apache-2.0 also adds an explicit patent grant. Code adapted from Luma stays under its MIT notice (`licenses/LUMA-MIT.txt`).
15. **Calendar, own sites and Pi-hole** (2026-11-28): a combined calendar section, a "My sites" section for local pages, and Pi-hole as a fifth service with its own section and dashboard card.

## Decided while building (change if you prefer)

1. **How sites open** (updated 2026-11-28). CouchDash draws with SDL and OpenGL and cannot show web pages itself. Each site can get its own small web app (`tools/install-site-apps.sh` reads the site list from the TV, builds `app.brewdash.site.<name>` per site and installs it); CouchDash launches that app when it exists, for a full-screen view and a launcher icon per site. Sites without an app still open in LG's web browser (CouchDash keeps running behind it; Back or the app switcher returns). The apps are built on a computer, not by CouchDash itself, and have to be rebuilt after adding or renaming sites.
2. **What counts as local.** Private, loopback and link-local IPv4 addresses, IPv6 ULA and link-local addresses, and hostnames ending in `.local`, `.lan`, `.home`, `.home.arpa`, `.internal` or `.localdomain`, or with no dot at all. Public IPs and other domains are refused. Login details in the address (`user@host`) are refused too.
3. **Pi-hole login.** Pi-hole v6 uses an app password (Settings > Web interface/API); v5 uses the API token. A Pi-hole with no password at all is not supported yet.
4. **Pi-hole pause choices.** 5 minutes, 30 minutes, 1 hour, or off until turned back on.
5. **Calendar range.** Episodes for the next 31 days and movie releases (cinema, digital, physical) for the next 61 days, starting today. Hold OK filters to episodes or movies.
6. **TMDB and Trakt keys** (updated 2026-11-28). A release build can include a TMDB read access token: set `BREWDASH_TMDB_TOKEN` when building and `build.rs` XOR-masks it into the binary. That keeps it out of plain-text `strings` output, but anyone with the .ipk can still recover it. A key the user enters in Settings > Online lists or on the phone page always takes priority, and the built-in token is never shown on the phone page. Trakt still needs the user's own client ID. The dashboard's online rows are the only part that talks to the internet; posters still go through Seerr's image proxy when it has one.
7. **Keyboard keys.** The on-screen keyboard gained `:` and `/` for typing addresses.
8. **Trending merged into the dashboard** (2026-11-28). The Trending section is gone; each of its lists is a dashboard card that can be moved or hidden. With Seerr set up, trending, popular and upcoming come from Seerr's discover lists (titles Seerr marks available are left out); otherwise from TMDB. "Recently added to Radarr" was dropped because the dashboard already has "Recently downloaded". Only rows shown on the dashboard are fetched.
9. **Dashboard and Settings layout** (2026-11-28). The search bar lives in the shortcuts card (no title). SABnzbd's card shows only the two-week download chart, at half width beside Pi-hole. Disk space and the Radarr/Sonarr health checks moved from the dashboard to the right side of Settings; the phone setup button and the "typing on a remote is slow" note sit under Online lists.
10. **A–Z quick jump.** Radarr and Sonarr libraries show an A–Z column on the right when sorted by title (it is hidden for other sorts, where letters would not line up). Titles use the service's sort title, so a leading "The" is ignored; digits and symbols go under `#`.

## Decided (2026-12-16)

1. **AdGuard Home, MySpeed, dashdot and qBittorrent** are services 6 to 9. Their side menu entries appear only once the service is enabled; the older sections always show. The side menu spacing shrinks to fit when many are on.
2. **Logins.** AdGuard Home uses HTTP basic auth and qBittorrent a form login with a session cookie; both reuse the username and password fields (labelled as the service's own login). MySpeed's optional password goes in the API key field (sent as `x-password` and `password`). dashdot has no login. `ServiceKind::needs` says what each service needs to count as set up.
3. **qBittorrent 5** renamed pause and resume to stop and start; CouchDash tries the new names and falls back to the old.
4. **dashdot** only reports current readings and its response shapes differ between versions, so the readers accept several shapes and the charts are built from what the screen has seen while open.
5. **Updates.** Pushes to `main` publish a rolling `beta` prerelease (`apps.json`, `manifest.json`, the `.ipk`) with version `<major>.<minor>.<run number>`, so the Homebrew Channel sees each build as an update.

## Still open

Nothing at the moment.

## Not built yet

- Backdrop art behind detail pages (a blurred poster).
- Per-card settings (poster size, colour themes) and dashboard tabs.

- Other keyless sources, if wanted later: Jikan (MyAnimeList data, overlaps AniList), the iTunes Search API (trailer previews and store prices on detail pages), MusicBrainz and Cover Art Archive (only useful if Lidarr is added), and Wikipedia summaries on detail pages.

- Editing news server details in SABnzbd (servers can be turned on and off).
- File lists per movie or series beyond the file name and quality.

## To check on the TV

- The Homebrew Channel accepting `apps.json` from a GitHub release URL as a repository (the format follows the official repository's `apps.json`, but this has not been tried on a TV).
- dashdot, MySpeed and qBittorrent against real servers: their answers were written from the projects' source and API docs and tested against mocks only.
- Opening a site: CouchDash asks webOS to start its browser with `luna-send-pub` (then `luna-send`). Whether a Homebrew app may do that without root is untested.
- Settings are stored in `/media/developer/tv.captechomar.couchdash/settings.json`, falling back to other writable folders. Confirm they survive an app update.
- Whether the colour keys arrive as webOS scancodes 403–406, and that holding OK feels right.
- Pointer coordinates line up with the drawn targets on the TV's resolution.
- Performance with large libraries: posters load on demand, 4 at a time.
