# BrewDash

BrewDash is a native app for LG webOS TVs that brings your home media server to the big screen. It shows a dashboard of what is downloading, airing and new, and gives each of your apps a full screen of its own, all driven by the TV remote.

It works with:

| Service | What BrewDash does with it |
| --- | --- |
| **SABnzbd** | Download queue, history, statistics, speed limits, news servers |
| **Radarr** | Movie library, details, searches, adding movies, queue, calendar, server details |
| **Sonarr** | Series, seasons and episodes, searches, adding series, queue, calendar, server details |
| **Seerr** (Overseerr, Jellyseerr) | Discovery, search, requests, approvals, issues |
| **NZBGet** | Download speed, free space, the queue and the history (read-only) |
| **qBittorrent** | Transfer speeds, torrents downloading and completed ones; pause, resume and remove torrents, switch the alternative speed limits |
| **Prowlarr** | Indexers with their state and usage, and health warnings (read-only) |
| **Tautulli** | Who is watching now, recent watch history and library sizes (read-only) |
| **Bazarr** | Missing subtitles, subtitle providers and health issues (read-only) |
| **Transmission** | Transfer speeds, torrents downloading and completed ones (read-only) |
| **Deluge** | Transfer speeds, torrents downloading and completed ones (read-only) |
| **Uptime Kuma** | The state of every monitor, worst first, with response times and certificate expiry (read-only) |
| **dashdot** | Live processor, memory, storage and network readings for a server (read-only) |
| **AdGuard Home** | Today's DNS numbers, a 24 hour chart, top lists, and pausing or turning protection back on |
| **MySpeed** | Internet speed test history and averages; run a test now, pause or resume the schedule |
| **Pi-hole** (v5 and v6) | Today's numbers, the last 24 hours, top lists, pausing blocking |
| **TMDB, Trakt, TVmaze, AniList** | Optional "what's new" rows on the dashboard |

Everything talks to your own servers over your home network. Only the optional online lists reach the internet.

![The BrewDash dashboard](docs/screenshots/dashboard.png)

> BrewDash runs on rooted LG TVs with the [Homebrew Channel](https://github.com/webosbrew/webos-homebrew-channel). It is not available in the LG Content Store.

## Contents

- [Features](#features)
- [Installing](#installing)
- [First start: connecting your services](#first-start-connecting-your-services)
- [Service setup guides](#service-setup-guides)
- [Using the remote](#using-the-remote)
- [Screens](#screens): [Side menu](#side-menu), [Dashboard](#dashboard), [Search](#search), [Calendar](#calendar), [SABnzbd](#sabnzbd-1), [Radarr](#radarr-1), [Sonarr](#sonarr-1), [Seerr](#seerr), [Pi-hole](#pi-hole-1), [NZBGet](#nzbget-1), [qBittorrent](#qbittorrent-1), [Prowlarr](#prowlarr-1), [Tautulli](#tautulli-1), [Bazarr](#bazarr-1), [Transmission](#transmission-1), [Deluge](#deluge-1), [Dashdot](#dashdot-1), [MySpeed](#myspeed-1), [AdGuard Home](#adguard-home-1), [Uptime Kuma](#uptime-kuma-1), [My sites](#my-sites), [Settings](#settings)
- [Online lists](#online-lists)
- [Troubleshooting](#troubleshooting)
- [Privacy and security](#privacy-and-security)
- [Building from source](#building-from-source)
- [Contributing](#contributing)
- [Credits](#credits)
- [License](#license)

## Features

- **Dashboard:** search and shortcuts, SABnzbd's two-week download chart, NZBGet's queue, Pi-hole, what is airing next, recently downloaded, pending requests, movies coming soon, missing movies, and "what's new" rows: trending, popular and upcoming movies and series (from Seerr when it is set up), the most anticipated titles, tonight's TV schedule and anime. Titles you already have are left out. Cards can be moved, hidden, and set to full or half width.
- **Search:** one search across your Radarr and Sonarr libraries, plus new titles to add or request.
- **Calendar:** upcoming episodes and movie releases (cinema, digital, physical) in one list, by day.
- **SABnzbd:** pause and resume everything or single downloads, reorder, change priority, delete; retry or delete history; pause for a set time; limit speed; add an NZB by address; turn news servers on and off.
- **Radarr:** library grid with filters, sorting and an A–Z quick jump, movie details with monitoring, automatic and interactive searches, history and deletion, queue, calendar, missing movies, adding movies with your own quality profiles, and server details.
- **Sonarr:** the same for series (A–Z quick jump included), plus seasons and episodes with per-season and per-episode searches and monitoring.
- **Seerr:** discovery rows, search, requests with a season picker, approving, declining and deleting requests, and replying to or resolving issues.
- **Pi-hole:** queries and blocks today, a 24-hour chart, top blocked domains and top clients, and pausing blocking for 5 minutes, 30 minutes or an hour.
- **NZBGet:** speed, what is left, free disk space, the download queue with progress and the history, read-only. It has its own screen in the menu once you enable it under **Settings** → **More services**.
- **qBittorrent:** download and upload speed, the torrents still downloading (progress, speed, time left) and the completed ones (ratio, size). **OK** on a torrent pauses, resumes or removes it; holding **OK** pauses or resumes everything and switches the alternative speed limits. Same place: **Settings** → **More services**.
- **Prowlarr:** your indexers (Usenet and torrent) with whether each works, is blocked after failures or is switched off, how many searches and grabs each has had and its response time, plus Prowlarr's own health warnings, read-only. Same place: **Settings** → **More services**.
- **Tautulli:** who is watching right now (title, progress, direct play or transcode, player, bandwidth), the recent watch history and the size of each library, read-only. Same place: **Settings** → **More services**.
- **Bazarr:** how many episodes and movies still miss a subtitle and in which languages, whether each subtitle provider works or is paused, and Bazarr's own health issues, read-only. Same place: **Settings** → **More services**.
- **Transmission:** download and upload speed, the torrents still downloading (progress, speed, time left) and the completed ones (ratio, size), read-only. Works with Transmission 3 and 4, including the newer JSON-RPC protocol of 4.1. Same place: **Settings** → **More services**.
- **Deluge:** download and upload speed, the torrents still downloading (progress, speed, time left) and the completed ones (ratio, size), read-only. Works with Deluge 2 through its Web UI. Same place: **Settings** → **More services**.
- **Uptime Kuma:** every monitor with its state (down first), response time and certificate expiry, read-only. Needs an API key. Same place: **Settings** → **More services**.
- **dashdot:** live processor load and temperature, memory, every drive's use and network speed, with charts that fill in while the screen is open. Read-only. No login needed. Same place: **Settings** → **More services**.
- **MySpeed:** the latest result, a chart of recent speed tests, averages and the newest results, with buttons to run a test now and to pause or resume the schedule. No login needed unless you set a password in MySpeed. Same place: **Settings** → **More services**.
- **AdGuard Home:** today's queries, blocked share and response time, a chart of the last 24 hours, the top queried and blocked domains and the busiest devices, with buttons to pause protection for a while or turn it off and on. Needs your AdGuard Home username and password. Same place: **Settings** → **More services**.
- **My sites:** your own pages on the local network (a router, a NAS, a custom dashboard), opened in the TV's browser. Off until you switch it on under **Settings** → **More services**.
- **Settings:** each service with its connection state (the extra apps you enable join the list), free space on Radarr's and Sonarr's root folders, the online list keys, the age-rating country, **More services** for the extra apps, and an About page with the data-source credits and every open-source licence.
- **Phone setup:** scan a QR code to type addresses, keys and search text on your phone instead of the remote.
- **Magic Remote:** point, click and scroll, as well as the arrow keys.

## Installing

1. Make sure your TV is rooted and has the Homebrew Channel installed.
2. Download `app.brewdash.soda_<version>_arm.ipk` from the releases page (or build it yourself, see [Building from source](#building-from-source)).
3. Install it in one of these ways:
   - **Homebrew Channel:** copy the `.ipk` to a USB stick or a web server on your network and install it from the Homebrew Channel.
   - **SSH:** copy it to the TV and install it with `luna-send`:
     ```sh
     scp -O app.brewdash.soda_<version>_arm.ipk root@<tv-address>:/tmp/brewdash.ipk
     ssh root@<tv-address> "luna-send -i luna://com.webos.appInstallService/dev/install '{\"id\":\"app.brewdash.soda\",\"ipkUrl\":\"/tmp/brewdash.ipk\",\"subscribe\":true}'"
     ```
4. Open **BrewDash** from the TV's app list.

BrewDash needs webOS 4 or later.

## First start: connecting your services

On first start BrewDash opens **Settings**. Each service has its own row with its connection state.

The quickest way to fill everything in is with your phone:

1. Choose **Set up with your phone**. A QR code appears.
2. Scan it with a phone on the same network. A private page opens, served by the TV.
3. Fill in each service and press **Save and test**. The result shows on the phone and the TV.

The page uses a new address and a one-time key each time, and closes after 15 idle minutes. Saved API keys and passwords are never sent back to the phone; they are shown masked (`••••••••a1b2`).

You can also edit every field on the TV: choose a service and use the on-screen keyboard.

### The fields

| Field | What to enter |
| --- | --- |
| **Enabled** | Turn the service on or off without losing its settings. |
| **IP address or hostname** | The address of the computer running the service, for example `192.168.1.20` or `nas.local`. Not `localhost` or `127.0.0.1`: those mean the TV itself. You can also paste a full address such as `http://192.168.1.20:8989/sonarr`; BrewDash splits it up. |
| **Port** | The port the service listens on. Leave it empty if you reach the service through a reverse proxy on port 80 or 443. |
| **Base URL** | The path prefix if the service is not at the root, for example `/sonarr` behind a reverse proxy. Usually empty. |
| **HTTPS** | Turn on if the service uses `https://`. |
| **API key** | The service's API key (Pi-hole: app password or API token). |
| **Proxy username and password** | Only if a reverse proxy in front of the service asks for a login. |
| **Username and password** | NZBGet, qBittorrent, Transmission and Deluge only: the app's own login instead of an API key (Transmission: leave empty if it has no login; Deluge has a password only, leave the username empty). |

## Service setup guides

### SABnzbd

1. **Address:** open SABnzbd in a browser on your computer and look at the address bar. Use your computer's local IP address, not `localhost`. The default port is **8080**.
2. **API key:** in SABnzbd open **Config** (the gear) → **General** → **Security** and copy the **API Key**.
3. **Listening address:** on the same page, check that SABnzbd listens on `0.0.0.0` (all addresses), not `localhost`, or other devices cannot reach it.
4. **Test:** press **Save and test**. "Connected" shows the SABnzbd version.

### Radarr

1. **Address:** the address of the computer running Radarr. The default port is **7878**.
2. **API key:** in Radarr open **Settings** → **General** → **Security** and copy the **API Key**. The key works even when Radarr asks for a login in the browser, so no username or password is needed.
3. **Test:** press **Save and test**. "Connected" shows the Radarr version.

### Sonarr

1. **Address:** the address of the computer running Sonarr. The default port is **8989**.
2. **API key:** in Sonarr open **Settings** → **General** → **Security** and copy the **API Key**.
3. **Test:** press **Save and test**. "Connected" shows the Sonarr version and whether the newer v5 API is available. Sonarr v3, v4 and v5 all work.

### Seerr, Overseerr or Jellyseerr

1. **Address:** the address of the computer running Seerr. The default port is **5055**. If Seerr is served at the root of a reverse proxy, leave the port and base URL empty.
2. **API key:** in Seerr open **Settings** → **General** and copy the **API Key**.
3. **Test:** press **Save and test**.

If Seerr's image caching is on, posters come from Seerr itself.

### Pi-hole

1. **Address:** the address of your Pi-hole, usually on port **80** with an empty base URL.
2. **Password:**
   - **Pi-hole v6:** in the Pi-hole web interface open **Settings** → **Web interface / API**, create an **app password** and use it here.
   - **Pi-hole v5:** open **Settings** → **API** → **Show API token** and use the token.
   - **No password:** if your Pi-hole has no password set, leave the field empty.
3. **Test:** press **Save and test**. BrewDash detects v5 or v6 by itself.

### NZBGet

1. **Address:** the address of the computer running NZBGet. The default port is **6789**.
2. **Login:** NZBGet signs in with a username and password, not an API key. In NZBGet open **Settings** → **Security** and use the **ControlUsername** and **ControlPassword** (the defaults are `nzbget` and `tegbzn6789`; change them). The *Restricted* login also works. The *Add* login does not: it can only add downloads, and BrewDash says so. If NZBGet's **ControlPassword** is empty, NZBGet has no login: leave both fields empty.
3. **Where:** NZBGet is under **Settings** → **More services** on the TV, or in the phone page's list.
4. **Test:** press **Save and test**. "Connected" shows the NZBGet version.

NZBGet is read-only in BrewDash for now. It works with the NZBGet 26 line (`nzbgetcom`) and earlier versions.

### qBittorrent

1. **Address:** the address of the computer running qBittorrent. The default port is **8080**.
2. **Web UI:** in qBittorrent open **Tools** → **Options** → **Web UI** and switch **Web User Interface (Remote control)** on.
3. **Login:** use the Web UI username and password (not an API key). If qBittorrent lets the TV in without a login (**Web UI** → **Bypass authentication for clients in whitelisted IP subnets**, with the TV's network listed), leave both fields empty: BrewDash then skips the login and says so if qBittorrent asks for one after all.
4. **Where:** qBittorrent is under **Settings** → **More services**, or in the phone page's list.
5. **Test:** press **Save and test**. "Connected" shows the qBittorrent version and its Web API version.

Pausing, resuming and removing act at once; removing always asks first, with a choice of keeping or deleting the downloaded files. BrewDash signs in once and keeps the session in memory only; if the session expires it signs in again. Too many wrong passwords get the TV's address banned by qBittorrent for a while: BrewDash says so and does not retry.

### Prowlarr

1. **Address:** the address of the computer running Prowlarr. The default port is **9696**.
2. **API key:** in Prowlarr open **Settings** → **General** → **Security** and copy the **API key**.
3. **Where:** Prowlarr is under **Settings** → **More services**, or in the phone page's list.
4. **Test:** press **Save and test**. "Connected" shows the Prowlarr version and API version.

Prowlarr is read-only in BrewDash for now. It uses Prowlarr's v1 API (Prowlarr 1.x to 3.x).

### Tautulli

1. **Address:** the address of the computer running Tautulli. The default port is **8181**.
2. **API key:** in Tautulli open **Settings** → **Web Interface** → **API**, make sure the API is enabled and copy the **API key**.
3. **Where:** Tautulli is under **Settings** → **More services**, or in the phone page's list.
4. **Test:** press **Save and test**. "Connected" shows the Tautulli version.

Tautulli is read-only in BrewDash for now. The key is sent in the address of each request, which every Tautulli version accepts; BrewDash never shows it in an error message or the log.

### Transmission

1. **Address:** the address of the computer running Transmission. The default port is **9091**.
2. **Remote access:** in Transmission switch **Allow remote access** on (Preferences → Remote, or `rpc-enabled` in `settings.json`). If it only accepts some addresses, add the TV's address to the allowed list.
3. **Login:** Transmission has no login unless you set one. Leave the username and password empty if it has none; otherwise use the same login as its web interface.
4. **Where:** Transmission is under **Settings** → **More services**, or in the phone page's list.
5. **Test:** press **Save and test**. "Connected" shows the Transmission version and its RPC version.

Transmission is read-only in BrewDash for now. Transmission asks every client for a session id and refuses a request without it: BrewDash gets the id from that first answer, keeps it in memory only and fetches a new one when it expires. Transmission 4.1 and later speak a newer protocol (JSON-RPC 2.0) next to the older one; BrewDash uses whichever the server announces. The address of the RPC endpoint is `/transmission/rpc` under the base URL.

### Deluge

1. **Address:** the address of the computer running Deluge's **Web UI** (`deluge-web`, or the Web UI plugin). The default port is **8112**.
2. **Password:** the Web UI password (the default is `deluge`, which you should change). Deluge has no username: leave it empty.
3. **Daemon:** open the Web UI once and pick a daemon in the Connection Manager. BrewDash never changes that choice and says so when the Web UI is not connected.
4. **Where:** Deluge is under **Settings** → **More services**, or in the phone page's list.
5. **Test:** press **Save and test**. "Connected" shows the Deluge version.

Deluge is read-only in BrewDash for now. BrewDash signs in through `/json` under the base URL, keeps the session cookie in memory only and signs in again when it expires. The password is sent in the request body, never in an address, and never shown in an error message or the log. Written against the Deluge 2 Web UI API; Deluge 1.3 is not tested.

### Uptime Kuma

1. **Address:** the address of Uptime Kuma. The default port is **3001**.
2. **API key:** in Uptime Kuma open **Settings** → **API Keys**, add a key and paste it into BrewDash's **API key** field. Once a key exists, Uptime Kuma accepts only keys on its metrics page. If **Disable Auth** is on in Uptime Kuma, leave the field empty.
3. **Where:** Uptime Kuma is under **Settings** → **More services**, or in the phone page's list.
4. **Test:** press **Save and test**. "Connected" shows the Uptime Kuma version.

### dashdot

1. **Address:** the address of the computer running dashdot. The default port is **3001**.
2. dashdot has no login, so there is nothing else to fill in. The username and password fields are only for a reverse proxy that protects it.
3. **Where:** dashdot is under **Settings** → **More services**, or in the phone page's list.
4. **Test:** press **Save and test**. "Connected" shows the operating system dashdot reports.

dashdot is read-only in BrewDash. It only reports the current reading, so the charts are built from what the screen has seen since it was opened. A reading that dashdot has switched off shows a dash; the others still show.

### MySpeed

1. **Address:** the address of the computer running MySpeed. The default port is **5216**.
2. **Password:** MySpeed has no API key. Leave the field empty unless you set a password in MySpeed, then enter that password.
3. **Where:** MySpeed is under **Settings** → **More services**, or in the phone page's list.
4. **Test:** press **Save and test**. "Connected" shows the MySpeed version. A wrong password is reported as such.

**Run a test now** starts a speed test on the MySpeed server and **Pause schedule** stops the scheduled tests until you resume them. Both act at once, with no confirmation, and change only MySpeed's schedule.

### AdGuard Home

1. **Address:** the address of the computer running AdGuard Home. The default port is **3000**; the web page may be on port 80 if you finished setup with the default.
2. **Username and password:** the account you sign in to AdGuard Home with. They are sent as a normal login to that address only. If your AdGuard Home has no users (some routers run it that way), leave both empty.
3. **Where:** AdGuard Home is under **Settings** → **More services**, or in the phone page's list.
4. **Test:** press **Save and test**. "Connected" shows the AdGuard Home version; a wrong login is reported as such.

The buttons pause protection for 5 minutes, 30 minutes or 1 hour, or turn it off until you turn it back on. They act at once, with no confirmation, and change only AdGuard Home's filtering.

Uptime Kuma is read-only in BrewDash for now. Its own API is Socket.IO, which BrewDash does not use; it reads the Prometheus page at `/metrics`, which lists every monitor. The key is sent in the `Authorization` header (HTTP Basic with an empty username), never in an address. A monitor that has never been checked shows no response time.

### Bazarr

1. **Address:** the address of the computer running Bazarr. The default port is **6767**.
2. **API key:** in Bazarr open **Settings** → **General** → **Security** and copy the **API key**.
3. **Where:** Bazarr is under **Settings** → **More services**, or in the phone page's list.
4. **Test:** press **Save and test**. "Connected" shows the Bazarr version.

Bazarr is read-only in BrewDash for now. The key is sent in the `X-API-KEY` header.

### Behind a reverse proxy

If all your apps share one address on port 80 or 443 and are told apart by path:

| App | Port | Base URL |
| --- | --- | --- |
| SABnzbd | empty | `/sabnzbd` |
| Sonarr | empty | `/sonarr` |
| Radarr | empty | `/radarr` |
| Seerr | empty | empty |
| NZBGet | empty | `/nzbget` |
| qBittorrent | empty | `/qbittorrent` |
| Prowlarr | empty | `/prowlarr` |
| Tautulli | empty | `/tautulli` |
| Bazarr | empty | `/bazarr` |
| Transmission | empty | `/transmission` |
| Deluge | empty | `/deluge` |
| Uptime Kuma | empty | `/uptimekuma` |
| dashdot | empty | `/dashdot` |
| MySpeed | empty | `/myspeed` |
| AdGuard Home | empty | `/adguard` |

Each app must also have its own **URL Base** set to the same path in its settings. If the proxy asks for a login, fill in the proxy username and password.

Apps that sign in with their own username and password (and Uptime Kuma, which sends its key in the same header) cannot also be put behind a proxy login in this version, because both logins would need the same `Authorization` header. NZBGet is the exception: it also reads its login from `X-Authorization`, so BrewDash sends the proxy login in `Authorization` and NZBGet's login in `X-Authorization`; fill in the proxy fields on NZBGet's screen. Whether your proxy passes `X-Authorization` through is up to it.

## Using the remote

| Key | What it does |
| --- | --- |
| **Arrows** | Move between items |
| **OK** | Open or choose |
| **Hold OK** (half a second) | Options for the screen or item: filters, sorting, moving or hiding dashboard cards, pausing |
| **Back** | Go back. From a section, Back opens the side menu; pressing Back twice on the Dashboard closes the app |
| **Play/Pause** | Pause or resume SABnzbd (on the dashboard and the SABnzbd screen) |
| **Colour keys** | Same as holding OK, on remotes that have them |
| **Magic Remote** | Point to select, click to open, scroll with the wheel |

The side menu holds Dashboard, Calendar, Settings and a screen for every app in use. A fresh install shows SABnzbd, Radarr, Sonarr, Seerr and Pi-hole. An app from **More services** (NZBGet, qBittorrent, Prowlarr, Tautulli, Bazarr, Transmission, Deluge, Uptime Kuma, dashdot, MySpeed, AdGuard Home) joins the menu once it is enabled, and a main app you switch off leaves it; so does one of the main five you never set up once you enable another app (someone who uses NZBGet instead of SABnzbd, for example). **My sites** appears once switched on.

SABnzbd, Radarr and Sonarr have a **Settings** tab as their last tab. It is a full window inside the app, with one row per action; **Hold OK** anywhere in the app jumps to it.

## Screens

Every screenshot below is taken by `tools/screenshots.sh` against the mock servers in `tools/mock-server.mjs`, so the titles, numbers and addresses in them are made up.

### Side menu

![The side menu](docs/screenshots/rail.png)

Press **Back** or **Left** at the left edge of any section to open the side menu. **Up** and **Down** pick a section, **OK** or **Right** opens it. **Back** in the side menu returns to the Dashboard; on the Dashboard, pressing **Back** twice closes the app.

### Dashboard

![The dashboard](docs/screenshots/dashboard.png)

BrewDash opens on the dashboard, a column of cards. A card is full width or half width: two half-width cards next to each other share a line, and a half-width card with no half-width neighbour stretches to the full width. **Up** and **Down** move between lines, **Left** and **Right** move inside a card and then to the card beside it, and **OK** opens what is focused. Cards for services you have not set up do not appear; instead a card at the bottom offers to set them up (**OK** goes to Settings).

Each card's header is one line: where the data comes from, then what the card shows ("From Seerr • Trending movies this week"). Under each poster is the title (up to two lines) and the year with the age rating, for example "2024 · 12A".

| Card | What it shows | OK |
| --- | --- | --- |
| **Search and shortcuts** | The search bar, then buttons: pause or resume downloads, search for missing movies, search for missing episodes, phone setup, My sites (while switched on). Buttons for services you have not set up are left out. **Down** moves from the search bar to the buttons. | The search bar opens the keyboard and then [Search](#search); a button does its job. |
| **SABnzbd** | Downloads per day for the last two weeks. **Play/Pause** pauses or resumes SABnzbd. Half width by default. | Opens SABnzbd. |
| **NZBGet** | Speed, what is left and the first downloads in the queue. Half width by default. | Opens NZBGet. |
| **Pi-hole** | Today's queries, blocks and blocked share, and a 24-hour chart. Half width by default. | Opens Pi-hole. |
| **Airing next** | Sonarr episodes airing in the next two weeks. | Opens the series. |
| **Recently downloaded** | The latest imports from Radarr and Sonarr. | Opens the movie or series. |
| **Pending requests** | Seerr requests waiting for approval. | Approve, decline or delete. |
| **Coming soon** | Radarr movies with a cinema, digital or disc release in the next 90 days. | Opens the movie. |
| **Online rows** | Trending, popular and upcoming movies and series, the most anticipated titles, tonight's TV and anime (see [Online lists](#online-lists)). Titles you already have are left out. | Opens a detail page (below). |
| **Missing movies** | Monitored Radarr movies without a file. | Opens the movie. |

![Online rows on the dashboard](docs/screenshots/dashboard-rows.png)

**Adding from a row.** For a title you do not have, **OK** opens a detail page with the poster, year, age rating, runtime, genres and overview, and one button: **Add to Radarr…** or **Add to Sonarr…**, which asks for the quality profile and root folder. A title you already have shows **Open in library** instead. Without Radarr or Sonarr, the title opens in Seerr to request it.

![Adding a movie from a dashboard row](docs/screenshots/dashboard-add-movie.png)

**Arranging the dashboard.** **Hold OK** on a card:

- **Move** picks the card up: it is outlined and a bar at the bottom says what to do. **Left** and **Right** move it one place, **Up** and **Down** a whole line, and the other cards (and half-width pairs) re-arrange around it as it goes. **OK** puts it down there; **Back** puts everything back as it was.
- **Use the full width / Use half the width** sets the card's width. A half-width card shares its line with the half-width card next to it; when it has none (the next card is full width, or its partner is hidden) it stretches to the full width, and the menu title says "half width (full while alone)".
- **Hide this card** removes it. **Show hidden cards** brings cards back.
- **Reset the dashboard layout** returns to the original order and widths.

On the SABnzbd and Pi-hole cards the same menu also holds their options (pausing downloads or blocking). The search card is always full width.

![A dashboard card's options](docs/screenshots/dashboard-card-menu.png)

**Age ratings.** Online rows take their rating from TMDB in the country chosen in **Settings** → **Online lists** → **Age ratings** (UK or US; unset follows the TV schedule country). Radarr's own cards show Radarr's rating, which follows Radarr's certification country setting; Sonarr's metadata only has US TV ratings.

### Search

![Search results](docs/screenshots/search.png)

Choose the search bar on the dashboard and type with the on-screen keyboard (or on your phone). Results come in rows:

- **In Radarr** and **In Sonarr:** titles in your libraries whose name matches. **OK** opens the movie or series.
- **Add or request** (with Seerr): new titles from Seerr. **OK** opens the Seerr detail page to request it.
- **Add a movie or series** (without Seerr): new titles found by Radarr and Sonarr. **OK** opens the add page.

**Up** and **Down** move between rows, **Left** and **Right** along a row, **Back** returns to the dashboard.

**The on-screen keyboard.** Arrows move over the letters, **OK** types one. The bottom row has **Space**, **Delete**, **Clear**, **Phone** and **Done**. **Play/Pause** also submits, **Back** cancels. **Phone** shows a QR code beside the keys for a page on your phone with one text box: what you send there is typed in and submitted, so a search runs straight away. That page has its own address and token, separate from the setup page, can only type, and closes with the keyboard.

![The on-screen keyboard](docs/screenshots/keyboard.png)

### Calendar

![The calendar](docs/screenshots/calendar.png)

Upcoming episodes (from Sonarr, the next month) and movie releases (from Radarr, the next two months) in one list, grouped by day: Today, Tomorrow, then weekday and date. Each line says what it is: an episode with its air time or **Downloaded**, or a movie **In cinemas**, **Digital release** or **Physical release**.

- **Up** and **Down** scroll, **OK** opens the series or movie.
- **Hold OK** chooses what to show: **Everything**, **Episodes only** or **Movies only**.

### SABnzbd

![The SABnzbd queue](docs/screenshots/sabnzbd.png)

The top row shows the speed, what is left, the time left and free space. The tabs are **Queue**, **History**, **Statistics** and **Settings**; **Up** from a list goes to the tabs, **Left** and **Right** switch tabs. **Play/Pause** pauses or resumes all downloads anywhere on this screen.

- **Queue:** each download with its category, priority, size, progress and time left. **OK** offers **Pause** or **Resume**, **Move up**, **Move down**, **Move to top**, **Move to bottom**, **Priority** and **Delete** (removes the download with its files, after asking).
- **History:** finished and failed downloads. **OK** offers **Retry** (failed downloads only) and **Delete from history**.
- **Statistics:** downloaded today, this week, this month and in total, a chart of the last two weeks, and your news servers. **OK** on a server turns it on or off.
- **Settings** (or **hold OK** anywhere): pause or resume all downloads, pause for 30 minutes, 1 hour or 3 hours, limit the speed to 75 %, 50 % or 25 % (or no limit), and **Add NZB by URL**.

![SABnzbd statistics and news servers](docs/screenshots/sabnzbd-stats.png)

![SABnzbd settings](docs/screenshots/sabnzbd-options.png)

### Radarr

![The Radarr library](docs/screenshots/radarr.png)

The header shows how many movies you have, how many are downloaded and missing, and the size on disk. The tabs are **Library**, **Queue**, **Calendar**, **History**, **Missing**, **System** and **Settings**.

- **Library:** a poster grid. Posters are marked **Missing**, **Unmonitored** or not yet released. Arrows move, **OK** opens the movie, **Up** from the top row goes to the tabs.
- **Queue:** what Radarr is downloading, with progress and warnings. **OK** offers **Remove from queue** or **Remove and blocklist**.
- **Calendar:** movies with a release in the next 90 days. **OK** opens the movie.
- **History:** recent grabs, imports and failures.
- **Missing:** monitored movies without a file. **OK** opens the movie.
- **System:** Radarr's version, branch, uptime, operating system, runtime and database, disk space, root folders and health checks.
- **Settings** (or **hold OK** anywhere): **Add a movie**, **Filter** (all, downloaded, missing, monitored, unmonitored), **Sort** (title, recently added, year, size on disk, rating), **Update library** and **Search all missing movies**.

![Radarr settings](docs/screenshots/radarr-settings.png)

**A–Z jump.** When the library is sorted by title, an A–Z column runs down the right edge. Press **Right** at the end of a row to enter it, then **Up** and **Down** jump the grid to the first title with that letter (letters with no titles are skipped). **OK** or **Left** goes back to the grid. With the Magic Remote, point at a letter to jump.

![The A–Z jump](docs/screenshots/radarr-jump.png)

**Movie page.** Poster, year, age rating, runtime, rating, studio, quality, size, genres, overview and file name, with the buttons **Search** (automatic search), **Interactive search**, **Monitored**/**Not monitored** (OK toggles it), **History** and **Delete** (**Remove from Radarr, keep files** or **Remove and delete files**). **Left** and **Right** move between buttons, **Back** returns.

![A movie in Radarr](docs/screenshots/radarr-detail.png)

**Interactive search** asks every indexer (this can take a minute) and lists the releases with quality, size, indexer and age; rejected releases say why. **OK** on a release offers **Download this release**.

![Interactive search](docs/screenshots/radarr-releases.png)

**Adding a movie.** **Settings** → **Add a movie**, type a title, pick a result (titles you already have are marked **In library**), then choose the quality profile and root folder, and **Add and search now** or **Add without searching**.

### Sonarr

![The Sonarr library](docs/screenshots/sonarr.png)

Sonarr works like Radarr, with the same tabs (Library, Queue, Calendar, History, Missing, System, Settings) and the same A–Z jump. The header shows series, episodes downloaded and the size on disk. Posters show how many episodes are missing. The calendar covers the next 30 days, and **Missing** lists missing episodes.

**Settings** (or **hold OK**): **Add a series**, **Filter** (all series, missing episodes, continuing, ended), **Sort** (title, year, size on disk), **Update all series** and **Search all missing episodes**.

**Series page.** Poster, year, age rating, network, rating, status, episode count, size, genres and overview, the buttons **Search all**, **Monitored**, **History** and **Delete**, and below them one line per season with its progress and monitoring. **Down** moves from the buttons to the seasons. **OK** on a season offers **Show episodes**, **Search this season** and **Monitor season**/**Stop monitoring**.

![A series in Sonarr](docs/screenshots/sonarr-series.png)

**Season page.** Every episode with its number, title, quality, air date and state. **OK** on an episode offers **Search now**, **Interactive search** and **Monitor**/**Stop monitoring**.

![A season's episodes](docs/screenshots/sonarr-season.png)

### Seerr

![Seerr discovery](docs/screenshots/seerr.png)

The tabs are **Discover**, **Requests**, **Issues** and **Search**.

- **Discover:** rows of trending, popular and upcoming movies and series. Posters say **Available** or **Requested** when they are. **OK** opens the title's page: a movie asks to confirm the request, a series opens a season picker (**OK** ticks seasons, then **Request N season(s)**).
- **Requests:** every request with who asked and its state. **Hold OK** switches between all requests and pending only. **OK** offers **Approve** and **Decline** (pending requests) and **Delete request**.
- **Issues:** open issues. **OK** offers **Reply** (type a comment) and **Mark as resolved**.
- **Search:** opens the keyboard and shows matching movies and series.

![Seerr requests](docs/screenshots/seerr-requests.png)

![Requesting seasons](docs/screenshots/seerr-season-picker.png)

### Pi-hole

![Pi-hole](docs/screenshots/pihole.png)

Queries and blocks today, the share blocked, domains on blocklists and active clients, a chart of the last 24 hours (blocked against all queries), the top blocked domains and the top clients. The corner shows the API version and whether blocking is on.

The buttons pause blocking for **5 minutes**, **30 minutes** or **1 hour**, or **Turn off** blocking; while it is paused or off, one button turns it back on. **Left** and **Right** move between buttons, **OK** chooses. Works with Pi-hole v5 and v6.

### NZBGet

![NZBGet](docs/screenshots/nzbget.png)

Speed, what is left to download, free disk space, how many items are queued and the speed limit, with a line for paused post-processing, news servers and uptime. The corner shows whether it is downloading, paused or idle. Below, the **queue** (name, status, category, size and progress; a repairing or unpacking item says so) and the **history** (completed, warning or failed, with the reason). **Up** and **Down** scroll the list in focus, **Right** moves to the history and **Left** back to the queue (and from the queue to the menu).

On the dashboard NZBGet shares the downloads card with SABnzbd and Pi-hole.

### qBittorrent

![qBittorrent](docs/screenshots/qbittorrent.png)

Download and upload speed, how many torrents are downloading, how many are completed, how many have errors, and the speed limits. The corner shows whether it is downloading, seeding or idle. Below, the torrents **still downloading** (name, state, speed, time left, category, size and progress) and the **completed** ones (state, upload speed, ratio, size). **Up** and **Down** scroll the list in focus and the outlined torrent at its top is the one **OK** acts on: **OK** opens its menu (**Pause** or **Resume**, **Remove, keep files**, **Remove and delete files**; both removals ask to confirm). Holding **OK** (or the menu key) opens the options for all torrents: **Pause all**, **Resume all** and **Alternative speed limits** (ticked while on). **Right** moves to the completed list and **Left** back (and from the first list to the menu).

### Prowlarr

![Prowlarr](docs/screenshots/prowlarr.png)

How many indexers are on, how many are blocked, the searches and grabs Prowlarr has counted and the average response time. The corner says whether everything is healthy, indexers are blocked or Prowlarr reports warnings. Below, the **indexers** (name, working, blocked or off, protocol, privacy, searches, grabs, failures and response time; a blocked one says until when) with the problem ones first, and **health** (the warnings and errors Prowlarr shows). **Up** and **Down** scroll the list in focus, **Right** moves to health and **Left** back to the indexers (and from the indexers to the menu).

### Tautulli

![Tautulli](docs/screenshots/tautulli.png)

How many streams are running, how many are direct and how many are transcoding, and the bandwidth Tautulli reports. The corner says who is watching. Below, **now playing** (title, play state, viewer, progress, direct play or transcode, player and bandwidth), **recently watched** (title, when, viewer and how much was watched) and **libraries** (how many movies, shows with episodes, artists with tracks). It refreshes every 10 seconds. **Up** and **Down** scroll the list in focus, **Right** moves on to the next list and **Left** back (and from the first list to the menu).

### Transmission

![Transmission](docs/screenshots/transmission.png)

Download and upload speed, how many torrents are downloading, how many are completed, how many have errors, and the speed limit that applies now (the alternative limits when they are on). The corner shows whether it is downloading, seeding or idle. Below, the torrents **still downloading** (name, state, speed, time left, label, size and progress) and the **completed** ones (state, upload speed, ratio, size). A torrent with an error shows Transmission's own message in red. **Up** and **Down** scroll the list in focus, **Right** moves to the completed list and **Left** back (and from the first list to the menu).

### Deluge

![Deluge](docs/screenshots/deluge.png)

Download and upload speed, how many torrents are downloading, how many are completed, how many have errors, and the speed limits that apply. The corner shows whether it is downloading, seeding or idle. Below, the torrents **still downloading** (name, state, speed, time left, size and progress) and the **completed** ones (state, upload speed, ratio, size). A torrent in the error state shows Deluge's own message in red. **Up** and **Down** scroll the list in focus, **Right** moves to the completed list and **Left** back (and from the first list to the menu). It refreshes every 5 seconds.

### Uptime Kuma

![Uptime Kuma](docs/screenshots/uptimekuma.png)

How many monitors are up, down, pending and under maintenance, and the average response time. The corner says whether everything is up. Below, every monitor with a coloured dot, its type and address, its state and the response time of the last check; monitors that are down come first, and a certificate that expires within 14 days is shown in orange.

### dashdot

![dashdot](docs/screenshots/dashdot.png)

Four cards for the server dashdot runs on: the processor (load, temperature when dashdot reports it, cores and threads), memory in use, storage with a gauge for every drive, and the network speed in each direction. The corner says whether the server answers, and the header names the operating system, the processor and how long the server has been up. The processor, memory and network charts grow while the screen is open. **Left** or **Back** returns to the side menu. **Up** and **Down** scroll the list and **Left** goes back to the menu. It refreshes every 15 seconds.

### MySpeed

![MySpeed](docs/screenshots/myspeed.png)

The latest download and upload speed, ping and the time of the last test, then two buttons: **Run a test now** and **Pause schedule** (it reads **Resume schedule** while paused). Below are a chart of recent tests (download and upload side by side), the averages with the best result and the number of tests counted, and the newest results; tests started by hand are marked "manual" and failed tests are left out of the numbers. The corner says whether tests are scheduled, paused or running. **Left** and **Right** move between the buttons, **OK** presses one, and **Left** or **Back** returns to the side menu. It refreshes every 30 seconds, and every 3 seconds while a test runs.

### AdGuard Home

![AdGuard Home](docs/screenshots/adguard.png)

Today's DNS queries, how many were blocked, the blocked share and the average response time, then the protection buttons: pause for **5 minutes**, **30 minutes** or **1 hour**, or **Turn off**. While protection is paused or off the first button turns it back on, and the corner shows the time left. Below are a chart of the last 24 hours (all queries and the blocked part) and the top queried domains, top blocked domains and busiest devices. **Left** and **Right** move between the buttons, **OK** presses one, and **Left** or **Back** returns to the side menu. It refreshes every 10 seconds.

### Bazarr

![Bazarr](docs/screenshots/bazarr.png)

How many episodes and movies are still missing a subtitle, how many subtitle providers work, how many health issues Bazarr reports and how many announcements are waiting. The corner says whether there are health issues, paused providers or missing subtitles. Below, the **missing subtitles** (the first 30 episodes and 30 movies, with the languages that are missing; forced and hearing-impaired ones say so) and **providers and health** (Bazarr's health issues, then each provider: working, or paused with when it tries again). **Up** and **Down** scroll the list in focus, **Right** moves to providers and health and **Left** back (and from the first list to the menu).

### My sites

![My sites](docs/screenshots/sites.png)

Your own pages on the local network, such as a router page, a NAS or a custom dashboard (up to 24). **OK** opens a site; BrewDash keeps running behind it. **Hold OK** on a site offers **Open**, **Edit**, **Move up**, **Move down** and **Remove**. **Add a site** at the end asks for a name and an address. Sites can also be added on the phone page.

Only addresses on your local network are accepted: private IP addresses (`10.x`, `172.16–31.x`, `192.168.x`), and local names such as `nas.local`, `router.lan` or a name without dots. Public addresses are refused.

**Each site as its own TV app (optional).** Sites open in the TV's web browser. For a full-screen view without the browser's address bar, and a launcher icon per site, build and install a small web app for every site:

```sh
BREWDASH_TV_SSH=<ssh-host> sh tools/install-site-apps.sh
```

The script reads the site list from BrewDash's settings on the TV, builds one app per site (`app.brewdash.site.<name>`, made by `tools/site-apps.mjs`) and installs them. From then on BrewDash opens a site through its app, and falls back to the browser for sites without one. Run it again after adding or renaming sites. To build the apps without a TV, run `node tools/site-apps.mjs sites.json`, where `sites.json` is a list such as `[{"name": "NAS", "url": "http://nas.local:5000"}]`.

### Settings

![Settings](docs/screenshots/settings.png)

The left side lists each service in use with its address, connection state and version (the same apps as the side menu; the others wait under **More services**). Six rows show at a time; with more, the list scrolls with **Up** and **Down**. Below it, always in place, come **Online lists**, **More services**, **Set up with your phone** and **About BrewDash** (**Right** from the phone button). The right side shows free space on each root folder Radarr and Sonarr store media in (each folder once, with its free and total space; when the server does not report a folder's size, the size of the drive it is on), using the full height of the screen. The header adds up the free and total space, counting each drive once. Without Radarr or Sonarr to ask, it explains the highlighted row instead: what the app is and what BrewDash shows of it. When there are more folders than fit, **Right** moves into the list, **Up** and **Down** scroll it and **Left** goes back. Radarr's and Sonarr's health checks are on the **System** tab of each app. While the phone page is open, the right side shows its QR code instead.

**A service.** **OK** on a service opens its fields (see [The fields](#the-fields)). **OK** on a field edits it with the keyboard or toggles it; **hold OK** on the API key or proxy password clears it. **Save and test** saves and shows the result. The box on the right explains the field in focus for that app: for example where in the app to find its API key, its default port, or which login it wants.

![Editing a service](docs/screenshots/settings-service.png)

**Online lists.** The TMDB key, the Trakt client ID, the TV schedule country and the age-rating country (picked from lists), with **Clear keys** and **Save**. See [Online lists](#online-lists).

![Online lists settings](docs/screenshots/online-lists.png)

**More services.** Every app that is not in use yet: the extra apps (NZBGet, qBittorrent, Prowlarr, Tautulli, Bazarr, Transmission, Deluge, Uptime Kuma, dashdot, MySpeed and AdGuard Home) and any of the main five you have switched off, plus the **My sites** switch at the end. The list scrolls; the panel on the right says what the highlighted app is, what BrewDash shows of it, whether it is enabled and its default port. **OK** opens its fields; **OK** on My sites switches it on or off. Once an app is enabled it moves to the Settings list and gets its own screen in the menu.

![More services](docs/screenshots/more-services.png)

**About BrewDash.** The version and licence, the TMDB notice and logo, credits for the other data sources, and the **Open-source licences** row. **OK** opens the licences, **Back** closes the page.

![About BrewDash](docs/screenshots/about.png)

**Open-source licences.** Everything that ships in the TV package: BrewDash itself, code from CouchDash and Luma, the SDL library, the Inter font, Ionicons and every Rust crate compiled into the app, each with its licence. **Up**/**Down** move through the list and **OK** opens an entry's licence text in full; there **Up**/**Down** scroll, **OK** or **Page Down** goes down a page and **Back** returns to the list.

![Open-source licences](docs/screenshots/licences.png)

![A licence text](docs/screenshots/licence-text.png)

## Online lists

Dashboard rows can show lists from the internet. When Seerr is set up, the trending, popular and upcoming rows come from Seerr instead, so no TMDB key is needed:

| Source | Needs | Shows |
| --- | --- | --- |
| TVmaze | nothing | Tonight's TV schedule for your country |
| AniList | nothing | Trending and this season's anime |
| TMDB | built in on release builds, or your own free API key or read access token | Trending, popular and upcoming movies and series |
| Trakt | your own free client ID | The most anticipated movies and series |

Add keys in **Settings** → **Online lists**, or on the phone page. The TV schedule country and the age-rating country (UK or US) are picked from lists there.

- **TMDB:** release builds can include a built-in key (see Building). To use your own, create a free account at themoviedb.org, then open **Settings** → **API** and copy the API key or the read access token.
- **Trakt:** create a free account at trakt.tv, open **Settings** → **Your API Apps** → **New Application**, and copy the **Client ID**. The redirect URI can be `urn:ietf:wg:oauth:2.0:oob`.

## Troubleshooting

| Message | What to check |
| --- | --- |
| **Could not connect** | The IP address and port. Is the service running? Is the TV on the same network? On Windows, allow the app through the firewall. |
| **Host not found** | The hostname. Try the IP address instead. |
| **API key rejected** | Copy the key again from the service's settings; it must match exactly. |
| **The server redirects to HTTPS** | Turn on HTTPS. |
| **Not found here: check the base URL** | The base URL. Behind a reverse proxy it must match the app's own URL Base setting. |
| **Got a web page instead of the API** | Usually a wrong base URL, or a proxy login page. |
| **The proxy wants a login** | Fill in the proxy username and password. |
| **Login rejected** (NZBGet, qBittorrent, Transmission, Deluge) | The username or password. NZBGet: use the Control or Restricted login, not the Add one. qBittorrent: the Web UI login. Transmission: the login of its web interface. Deluge: the Web UI password only. |
| **Not connected to a daemon** (Deluge) | Open Deluge's Web UI and pick a daemon in the Connection Manager. |
| **API key rejected** (Uptime Kuma) | Create a key under Settings → API Keys in Uptime Kuma and paste it again. |
| **"Username or password rejected"** (AdGuard Home) | Enter the account you sign in to AdGuard Home with. |
| **"Password rejected"** (MySpeed) | Enter the password set in MySpeed, or clear the field if MySpeed has none. |
| **"This address does not look like dashdot"** | Check the address, port and base URL: dashdot's own page, not another app, must answer on it. |
| **Transmission refused this address** | Transmission's RPC whitelist or host whitelist does not include the TV. Add the TV's address in Transmission's remote-access settings. |
| **Banned this address** (qBittorrent) | Too many failed logins. Wait, or clear the ban in qBittorrent, then try again. |
| **This address is Radarr, not Sonarr** | The address points at the wrong app. |

Other tips:

- `localhost` and `127.0.0.1` never work from the TV. Use the server's local IP address.
- If the phone page does not open, check that the phone is on the same network as the TV (not on mobile data or a guest network).
- Interactive searches ask every indexer and can take a minute.

## Privacy and security

- BrewDash only talks to the addresses you enter, plus the online lists you turn on.
- API keys and passwords are stored on the TV in a file only the app can read, shown masked, and never sent back to the phone page.
- The phone page uses a random one-time key, listens only on your local network, and closes after 15 idle minutes.
- BrewDash never follows redirects with your API key, so a key cannot be sent to another address by mistake.
- Online lists send a generic app name, never anything about you.

## Building from source

BrewDash is written in Rust with SDL2 and OpenGL ES 2.

### Desktop preview

On Linux (or WSL on Windows) with Rust and SDL2 development files (`libsdl2-dev`):

```sh
cargo run
```

To try every screen without servers, start the mock servers and point BrewDash at the settings file they write:

```sh
node tools/mock-server.mjs
BREWDASH_SETTINGS=/tmp/brewdash-mock-settings.json cargo run
```

Keyboard: arrows, Enter (hold for options), Escape for Back, Tab or F1 for options. The mouse works like the Magic Remote pointer.

### Browser demo

The same app compiled to WebAssembly, for trying BrewDash without a TV. It runs on the invented data in `tools/mock-data.mjs` (the same data as the mock servers and the README screenshots) and never makes a network request. Phone setup and opening local sites only show a note there.

Needs [Emscripten](https://emscripten.org/docs/getting_started/downloads.html) (`emcc` on the path):

```sh
rustup target add wasm32-unknown-emscripten
sh tools/build-demo.sh       # static site in dist/demo/
cd dist/demo && python3 -m http.server 8000
```

The published demo is at <https://sodasoba1.github.io/BrewDash/demo/>. To update it, commit the contents of `dist/demo/` to the public repository's `demo` branch; that republishes the site. The output is plain static files, so any static host works.

### TV package

The webOS toolchain runs on Linux (including WSL) and macOS.

```sh
npm install                  # webOS CLI tools for packaging
node tools/setup-webos-sdk.mjs
sh tools/build-webos.sh      # ARM build
node tools/package.mjs       # .ipk in dist/
BREWDASH_TV_SSH=<ssh-host> sh tools/install-tv.sh
```

Optional built-in TMDB key: set `BREWDASH_TMDB_TOKEN` to a TMDB read access token before `tools/build-webos.sh`. The token is XOR-masked into the binary, which hides it from casual inspection but not from someone who unpacks the .ipk, so only build it into packages you keep to yourself. A key entered in Settings always takes priority.

`WEBOS_NDK`, `CARGO_TARGET_DIR` and `ARES_PACKAGE` can point at existing copies of the toolchain, build folder and packager.

### Checks

```sh
cargo fmt --all -- --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --all-targets --features webos -- -D warnings
node tools/third-party-licenses.mjs --check   # the licence list matches Cargo.lock
sh tools/screenshots.sh target/debug/brewdash /tmp/brewdash-shots
sh tools/readme-shots.sh /tmp/brewdash-shots   # refresh the README screenshots
```

Tests never contact real servers: every network call goes through one interface that tests replace with canned answers.

### Project layout

```
src/
  main.rs         window, OpenGL ES context and event loop
  core/           settings and the HTTP client
  domain/         one module per service API, with tests
  graphics/       batched OpenGL ES renderer and text
  ui/             sections, screens, menus, keyboard, background jobs, posters
  adapters/       settings storage, phone page server, browser launch
assets/           fonts, icons, the TMDB logo, the phone page
tools/            webOS build and packaging, TV install, mock servers, screenshots
docs/             API map, design decisions and the README screenshots
```

## Contributing

Issues and pull requests are welcome.

- Use [Conventional Commits](https://www.conventionalcommits.org/) for commit messages.
- Run the checks above before opening a pull request, and include screenshots for screen changes.
- Never put real addresses, keys or other personal details in code, tests or issues. Tests use addresses like `192.168.1.20`.
- Third-party material needs a license that allows it, and an entry in `NOTICE`. After changing dependencies, fonts, icons or bundled libraries, run `node tools/third-party-licenses.mjs` to refresh `licenses/`.

## Credits

<img src="assets/tmdb-logo.svg" alt="TMDB" height="20">

This product uses the TMDB API but is not endorsed or certified by TMDB. The TMDB logo is TMDB's official logo, used unchanged for this attribution.

- [TMDB](https://www.themoviedb.org): trending, popular and upcoming rows and age ratings.
- [TVmaze](https://www.tvmaze.com): tonight's TV schedule, licensed [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
- [AniList](https://anilist.co): trending and this season's anime.
- [Trakt](https://trakt.tv): the most anticipated movies and series.

The app shows the same credits, with the TMDB logo, under **Settings** → **About BrewDash**.

## License

BrewDash is licensed under the [Apache License 2.0](LICENSE).

You may use, change and share it, including in your own projects, as long as you keep the [NOTICE](NOTICE) file and credit the BrewDash project. See `NOTICE` for the third-party parts:

- Build scripts and webOS integration adapted from [Luma](https://github.com/ecklf/lg-luma) (MIT).
- [Inter](https://rsms.me/inter/) font (SIL Open Font License 1.1).
- [Ionicons](https://ionic.io/ionicons) (MIT).
- The [SDL](https://www.libsdl.org) library in the TV package (zlib license).
- The TMDB logo, which is TMDB's trademark and not covered by this license.

[`licenses/THIRD-PARTY-LICENSES.txt`](licenses/THIRD-PARTY-LICENSES.txt) has the full licence text of everything in the TV package, including every Rust crate. The app shows the same list under **Settings** → **About BrewDash** → **Open-source licences**.

BrewDash is not affiliated with SABnzbd, NZBGet, qBittorrent, Transmission, Deluge, Radarr, Sonarr, Prowlarr, Bazarr, Seerr, Tautulli, Uptime Kuma, dashdot, MySpeed, AdGuard Home, Pi-hole, TMDB, Trakt, TVmaze, AniList or LG. All names and trademarks belong to their owners and are used only to say which apps BrewDash connects to.
