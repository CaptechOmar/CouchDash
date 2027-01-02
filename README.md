# CouchDash

CouchDash is a native app for LG webOS TVs that brings your home media server to the big screen. It shows a dashboard of what is downloading, airing and new, and gives each of your apps a full screen of its own, all driven by the TV remote.

It works with:

| Service | What CouchDash does with it |
| --- | --- |
| **SABnzbd** | Download queue, history, statistics, speed limits, news servers |
| **Radarr** | Movie library, details, searches, adding movies, queue, calendar, server details |
| **Sonarr** | Series, seasons and episodes, searches, adding series, queue, calendar, server details |
| **Seerr** (Overseerr, Jellyseerr) | Discovery with genres, studios and networks, your watchlist, title and artist pages, search, requests, approvals, issues |
| **Pi-hole** (v5 and v6) | Today's numbers, the last 24 hours, top lists, pausing blocking |
| **AdGuard Home** | Query statistics for 6 hours to 30 days, top queried, blocked and clients, turning protection off or pausing it |
| **MySpeed** | Latest speed test, history chart, averages, running a test now, pausing the schedule |
| **dashdot** | Live CPU, memory, storage and network cards and a system card for your server |
| **qBittorrent** (v4 and v5) | Torrent list with speeds and progress, a page of details and one to choose which files download, pause, resume and remove, alternative speed limits, session and all-time totals |
| **TMDB, Trakt, TVmaze, AniList** | Optional "what's new" rows on the dashboard |

Everything talks to your own servers over your home network. Only the optional online lists reach the internet.

![The CouchDash dashboard](docs/screenshots/tv-dashboard.jpg)

> CouchDash runs on rooted LG TVs with the [Homebrew Channel](https://github.com/webosbrew/webos-homebrew-channel). It is not available in the LG Content Store.

## Contents

- [Features](#features)
- [Screens](#screens): [Dashboard](#dashboard), [Seerr](#seerr), [dashdot](#dashdot), [AdGuard Home](#adguard-home), [MySpeed](#myspeed), [qBittorrent](#qbittorrent), [Radarr](#radarr), [Sonarr](#sonarr), [Search](#search), [Calendar](#calendar), [SABnzbd](#sabnzbd), [Pi-hole](#pi-hole), [My sites](#my-sites), [Settings](#settings)
- [Installing](#installing)
- [First start: connecting your services](#first-start-connecting-your-services)
- [Service setup guides](#service-setup-guides)
- [Using the remote](#using-the-remote)
- [Online lists](#online-lists)
- [Troubleshooting](#troubleshooting)
- [Privacy and security](#privacy-and-security)
- [Building from source](#building-from-source)
- [Contributing](#contributing)
- [Credits](#credits)
- [License](#license)

## Features

- **Dashboard:** a featured popular title you can request or add to your watchlist, a server row with your CPU, memory, network and storage, cards for AdGuard Home, MySpeed and qBittorrent, recent Seerr requests, SABnzbd's two-week download chart beside Pi-hole, what is airing next, recently downloaded, movies coming soon, missing movies, and "what's new" rows: trending, popular and upcoming movies and series (from Seerr when it is set up), the most anticipated titles, tonight's TV schedule and anime. Titles you already have are left out. Cards can be moved and hidden.
- **Search:** one search across your Radarr and Sonarr libraries, plus new titles to add or request.
- **Calendar:** upcoming episodes and movie releases (cinema, digital, physical) in one list, by day.
- **SABnzbd:** pause and resume everything or single downloads, reorder, change priority, delete; retry or delete history; pause for a set time; limit speed; add an NZB by address; turn news servers on and off.
- **Radarr:** library grid with filters, sorting and an A–Z quick jump, movie details with monitoring, automatic and interactive searches, history and deletion, queue, calendar, missing movies, adding movies with your own quality profiles, and server details.
- **Sonarr:** the same for series (A–Z quick jump included), plus seasons and episodes with per-season and per-episode searches and monitoring.
- **Seerr:** discovery rows with your watchlist, genres, studios and networks, a **See more** card that opens the whole list, title pages with cast, recommendations and scores, artist pages with their films and series, search, requests with a season picker, approving, declining and deleting requests, and replying to or resolving issues.
- **Pi-hole:** queries and blocks today, a 24-hour chart, top blocked domains and top clients, and pausing blocking for 5 minutes, 30 minutes or an hour.
- **AdGuard Home:** queries, blocked ads, threats and adult websites, the average processing time, top clients, top queried and blocked domains, statistics for the last 6 hours, 24 hours, 7 days or 30 days, and turning protection off or pausing it for 30 seconds, a minute, 10 minutes or an hour.
- **MySpeed:** the latest download, upload and ping, a chart of recent tests, averages, **Run a test now** and pausing or resuming the schedule.
- **dashdot:** a system card (operating system, uptime, version, with its logo), processor, memory, storage and network at a glance, with live charts that fill in while the screen is open.
- **qBittorrent:** speeds, session and all-time totals, ratio and free space beside every torrent with its state, progress and speed; **OK** opens a torrent's **Overview** (state, tracker, ratio, pieces, paths) or **Content** (its folders and files, each with a check box to choose what downloads), or pauses, resumes or removes it (with or without its files); pause or resume all; switch the alternative speed limits; filter by state.
- **My sites:** your own pages on the local network (a router, a NAS, a custom dashboard), opened in the TV's browser.
- **Settings:** each service with its connection state, free space on Radarr's and Sonarr's root folders, server health checks, the online list keys, the age-rating country, and an About page with the data-source credits.
- **On-screen keyboard:** QWERTY with a number row, Shift and caps lock, and a symbols page, over a frosted blur of the screen behind it.
- **Phone setup:** scan a QR code to type addresses, keys and search text on your phone instead of the remote.
- **Magic Remote:** point, click and scroll, as well as the arrow keys.

## Screens

The screenshots named `tv-*` were taken on a TV against real servers; the client addresses in the AdGuard Home one are blurred. The others come from `tools/screenshots.sh`, which runs the app against the mock servers in `tools/mock-server.mjs`, so the titles, numbers and addresses in those are made up.

### Dashboard

![The dashboard](docs/screenshots/tv-dashboard.jpg)

![The server row, AdGuard Home and MySpeed on the dashboard](docs/screenshots/tv-dashboard-server.jpg)

![Recent requests and qBittorrent on the dashboard](docs/screenshots/tv-dashboard-requests.jpg)

![Online rows on the dashboard](docs/screenshots/dashboard-rows.png)

CouchDash opens on the dashboard, a column of cards. **Up** and **Down** move between cards, **Left** and **Right** move inside a card, and **OK** opens what is focused. Cards for services you have not set up do not appear; instead a card at the bottom offers to set them up (**OK** goes to Settings).

Each card has a heading. Under each poster is the title (up to two lines) and the year with the age rating, for example "2024 · 12A".

| Card | What it shows | OK |
| --- | --- | --- |
| **Search and shortcuts** | The search bar, then buttons: pause or resume downloads, search for missing movies, search for missing episodes, phone setup, My sites. Buttons for services you have not set up are left out. **Down** moves from the search bar to the buttons. | The search bar opens the keyboard and then [Search](#search); a button does its job. |
| **Downloads and Pi-hole** | SABnzbd's downloads per day for the last two weeks on the left, Pi-hole's numbers and 24-hour chart on the right. With only one of them set up, it fills the card. **Play/Pause** pauses or resumes SABnzbd. | Opens SABnzbd or Pi-hole, whichever side is focused. |
| **Airing next** | Sonarr episodes airing in the next two weeks. | Opens the series. |
| **Recently downloaded** | The latest imports from Radarr and Sonarr. | Opens the movie or series. |
| **Pending requests** | Seerr requests waiting for approval. | Approve, decline or delete. |
| **Coming soon** | Radarr movies with a cinema, digital or disc release in the next 90 days. | Opens the movie. |
| **Server** | dashdot's CPU (with temperature), memory, network and storage, with the operating system and uptime beside the heading. | Opens dashdot. |
| **AdGuard Home, MySpeed, qBittorrent** | A summary card for each: queries and blocked share with a chart, the latest speed test, or the current speeds with what is downloading and seeding. | Opens the service. |
| **Online rows** | Trending, popular and upcoming movies and series, the most anticipated titles, tonight's TV and anime (see [Online lists](#online-lists)). Titles you already have are left out. | Opens a detail page (below). |
| **Missing movies** | Monitored Radarr movies without a file. | Opens the movie. |

**Adding from a row.** For a title you do not have, **OK** opens a detail page with the poster, year, age rating, runtime, genres and overview, and one button: **Add to Radarr…** or **Add to Sonarr…**, which asks for the quality profile and root folder. A title you already have shows **Open in library** instead. Without Radarr or Sonarr, the title opens in Seerr to request it.

**Arranging the dashboard.** **Hold OK** on a card:

- **Move up / Move down** changes its place.
- **Hide this card** removes it. **Show hidden cards** brings cards back.
- **Reset the dashboard layout** returns to the original order.

On the Downloads and Pi-hole card the same menu also holds SABnzbd's and Pi-hole's options (pausing downloads or blocking).

**Age ratings.** Online rows take their rating from TMDB in the country chosen in **Settings** → **Online lists** → **Age ratings** (UK or US; unset follows the TV schedule country). Radarr's own cards show Radarr's rating, which follows Radarr's certification country setting; Sonarr's metadata only has US TV ratings.

### Seerr

![Seerr discovery](docs/screenshots/tv-seerr.jpg)

The tabs are **Discover**, **Requests**, **Issues** and **Search**.

- **Discover:** rows of recently added titles, recent requests, your watchlist, trending, popular and upcoming movies and series, then genres, studios and networks. Posters say **Available** or **Requested** when they are. The last card of a row, **See more**, opens the whole list as a grid that keeps loading as you scroll; genres, studios and networks open the same kind of grid. **OK** on a poster opens the title's page.
- **Requests:** every request with who asked and its state. A request that is being processed shows its download progress in the **Processing** label. **Hold OK** switches between all requests and pending only. **OK** offers **Approve** and **Decline** (pending requests) and **Delete request**.
- **Issues:** open issues. **OK** offers **Reply** (type a comment) and **Mark as resolved**.
- **Search:** opens the keyboard and shows matching movies and series.

![Your watchlist and trending in Seerr](docs/screenshots/tv-seerr-watchlist.jpg)

![Upcoming movies and studios](docs/screenshots/tv-seerr-studios.jpg)

**Title page.** Poster, rating, runtime, genres, status, tagline and overview, buttons to add the title to your **Watchlist** and to request it (a movie asks you to confirm; a series opens a season picker where **OK** ticks seasons, then **Request N season(s)**), the crew, keywords, scores from IMDb, TMDB and Rotten Tomatoes, release details, then the cast, recommendations and similar titles. If you pick a Jellyfin app in the Seerr settings, titles that are in your Jellyfin library get a **Play** button that opens that app on the TV (see [Play in Jellyfin](#play-in-jellyfin)).

![A movie in Seerr](docs/screenshots/tv-seerr-movie.jpg)

![A series in Seerr](docs/screenshots/tv-seerr-series.jpg)

**Cast and artists.** **OK** on a cast member opens their page: photo, birth date and place, other names, an expandable biography and everything they appeared in as a grid you can filter by **All**, **Movies** or **Series**. Under the focused poster it says the year and the role ("2006 as Jack Sparrow").

![The cast of a movie](docs/screenshots/tv-seerr-cast.jpg)

![Seerr requests](docs/screenshots/seerr-requests.png)

![Requesting seasons](docs/screenshots/seerr-season-picker.png)

### dashdot

![dashdot](docs/screenshots/tv-dashdot.jpg)

dashdot's own system card (operating system, architecture, uptime and dashdot's version) with the logo of the system it runs on faded behind it, then processor (usage, temperature, cores and threads), memory (brand and type), storage with each drive, and network (type, the last speed test and live up and down charts). The charts fill in while the screen is open.

### AdGuard Home

![AdGuard Home](docs/screenshots/tv-adguard.jpg)

The **Protection** switch turns protection on or off: **OK** on it opens a menu to turn it on, or to pause it for 30 seconds, a minute, 10 minutes or an hour. **Refresh statistics** reloads the numbers, and the period button (**Last 30 days** in the picture) opens a menu of **6 hours**, **24 hours**, **7 days** and **30 days**. Changing the period changes how long AdGuard Home keeps its statistics, so shortening it can discard older numbers.

Below are four cards with a small chart each (DNS queries, blocked ads, blocked threats and blocked adult websites), the general statistics with the average processing time, and the top clients, top queried domains, top blocked domains and top upstreams further down.

### MySpeed

![MySpeed](docs/screenshots/tv-myspeed.jpg)

**Run a test now** starts a speed test, **Pause schedule** (or **Resume schedule**) stops and restarts the scheduled tests, and the period button picks how far back the statistics go. Below are an overview of the period and the last test, charts of speed, test duration and ping, rings for failed and manual tests, and the minimum, maximum and average download and upload speeds.

### qBittorrent

![qBittorrent](docs/screenshots/tv-qbittorrent.jpg)

The left third shows the download and upload speeds, torrents downloading now and in total, what has been downloaded and uploaded this session and over all time, the global ratio and the free space on the default save path. The right two thirds hold **Pause all**, **Resume all**, **Alternative speeds** and the torrent list, which stays beside those numbers on every page. The corner shows qBittorrent's version and the connection.

**Hold OK** (or the options key) picks a filter: **All torrents**, **Downloading**, **Seeding**, **Paused** or **Stalled or failed**. The focused torrent grows a little. A stopped torrent that has finished says **Done** instead of **Paused**.

**OK** on a torrent opens its menu: **Overview**, **Content**, **Pause** or **Resume**, and **Remove, keep files** or **Remove and delete files**.

**Overview** shows the name and hash, the progress bar with the speeds and pieces, then the state, category, tracker, tags, selected files and size, ratio, downloaded and uploaded, average speeds, date added and the save and content paths. **Back** or **Left** returns to the list.

![A torrent's overview](docs/screenshots/tv-qbittorrent-overview.jpg)

**Content** shows the torrent's folders and files like qBittorrent's web page. **Right** opens a folder and **Left** folds it away. **OK** ticks or unticks a file; on a folder it ticks or unticks everything inside, and a box with a bar in it means only some of it is ticked. Unticked files are skipped. **Select all** and **Deselect all** are above the list.

![A torrent's files](docs/screenshots/tv-qbittorrent-content.jpg)

### Radarr

![The Radarr library](docs/screenshots/tv-radarr.jpg)

The header shows how many movies you have, how many are downloaded and missing, and the size on disk. The tabs are **Library**, **Queue**, **Calendar**, **History**, **Missing**, **System** and **Options**.

- **Library:** a poster grid. Posters are marked **Missing**, **Unmonitored** or not yet released. Arrows move, **OK** opens the movie, **Up** from the top row goes to the tabs.
- **Queue:** what Radarr is downloading, with progress and warnings. **OK** offers **Remove from queue** or **Remove and blocklist**.
- **Calendar:** movies with a release in the next 90 days. **OK** opens the movie.
- **History:** recent grabs, imports and failures.
- **Missing:** monitored movies without a file. **OK** opens the movie.
- **System:** Radarr's version, branch, uptime, operating system, runtime and database, disk space, root folders and health checks.

  ![Radarr's System tab](docs/screenshots/tv-radarr-system.jpg)

- **Options** (or **hold OK** anywhere): **Add a movie**, **Filter** (all, downloaded, missing, monitored, unmonitored), **Sort** (title, recently added, year, size on disk, rating), **Update library** and **Search all missing movies**.

**A–Z jump.** When the library is sorted by title, an A–Z column runs down the right edge. Press **Right** at the end of a row to enter it, then **Up** and **Down** jump the grid to the first title with that letter (letters with no titles are skipped). **OK** or **Left** goes back to the grid. With the Magic Remote, point at a letter to jump.

![The A–Z jump](docs/screenshots/radarr-jump.png)

**Movie page.** Poster, year, age rating, runtime, rating, studio, quality, size, genres, overview and file name, with the buttons **Search** (automatic search), **Interactive search**, **Monitored**/**Not monitored** (OK toggles it), **History** and **Delete** (**Remove from Radarr, keep files** or **Remove and delete files**). **Left** and **Right** move between buttons, **Back** returns.

![A movie in Radarr](docs/screenshots/radarr-detail.png)

**Interactive search** asks every indexer (this can take a minute) and lists the releases with quality, size, indexer and age; rejected releases say why. **OK** on a release offers **Download this release**.

![Interactive search](docs/screenshots/radarr-releases.png)

**Adding a movie.** **Options** → **Add a movie**, type a title, pick a result (titles you already have are marked **In library**), then choose the quality profile and root folder, and **Add and search now** or **Add without searching**.

### Sonarr

![The Sonarr library](docs/screenshots/tv-sonarr.jpg)

Sonarr works like Radarr, with the same tabs (Library, Queue, Calendar, History, Missing, System, Options) and the same A–Z jump. The header shows series, episodes downloaded and the size on disk. Posters show how many episodes are missing. The calendar covers the next 30 days, and **Missing** lists missing episodes.

**Options** (or **hold OK**): **Add a series**, **Filter** (all series, missing episodes, continuing, ended), **Sort** (title, year, size on disk), **Update all series** and **Search all missing episodes**.

**Series page.** Poster, year, age rating, network, rating, status, episode count, size, genres and overview, the buttons **Search all**, **Monitored**, **History** and **Delete**, and below them one line per season with its progress and monitoring. **Down** moves from the buttons to the seasons. **OK** on a season offers **Show episodes**, **Search this season** and **Monitor season**/**Stop monitoring**.

![A series in Sonarr](docs/screenshots/sonarr-series.png)

**Season page.** Every episode with its number, title, quality, air date and state. **OK** on an episode offers **Search now**, **Interactive search** and **Monitor**/**Stop monitoring**.

![A season's episodes](docs/screenshots/sonarr-season.png)

### Search

![Search results](docs/screenshots/search.png)

Choose the search bar on the dashboard and type with the on-screen keyboard (or on your phone). Results come in rows:

- **In Radarr** and **In Sonarr:** titles in your libraries whose name matches. **OK** opens the movie or series.
- **Add or request** (with Seerr): new titles from Seerr. **OK** opens the Seerr detail page to request it.
- **Add a movie or series** (without Seerr): new titles found by Radarr and Sonarr. **OK** opens the add page.

**Up** and **Down** move between rows, **Left** and **Right** along a row, **Back** returns to the dashboard.

**The on-screen keyboard.** A QWERTY keyboard with a number row. Arrows move over the keys, **OK** types one. **Shift** capitalises the next letter; press it twice for caps lock and a third time to turn it off. **?123** switches to a page of symbols (`! @ # $ % ^ & * ( ) - _ = + [ ] { } \ | ~ ; : " , < > ?`) and **ABC** switches back. The bottom rows have **Space**, `@ . / -`, **Clear**, **Phone** (type on your phone instead) and **Done**. **Play/Pause** also submits, **Back** cancels. The page behind is blurred while it is open.

### Calendar

![The calendar](docs/screenshots/calendar.png)

Upcoming episodes (from Sonarr, the next month) and movie releases (from Radarr, the next two months) in one list, grouped by day: Today, Tomorrow, then weekday and date. Each line says what it is: an episode with its air time or **Downloaded**, or a movie **In cinemas**, **Digital release** or **Physical release**.

- **Up** and **Down** scroll, **OK** opens the series or movie.
- **Hold OK** chooses what to show: **Everything**, **Episodes only** or **Movies only**.

### SABnzbd

![The SABnzbd queue](docs/screenshots/sabnzbd.png)

The top row shows the speed, what is left, the time left and free space. The tabs are **Queue**, **History**, **Statistics** and **Options**; **Up** from a list goes to the tabs, **Left** and **Right** switch tabs. **Play/Pause** pauses or resumes all downloads anywhere on this screen.

- **Queue:** each download with its category, priority, size, progress and time left. **OK** offers **Pause** or **Resume**, **Move up**, **Move down**, **Move to top**, **Move to bottom**, **Priority** and **Delete** (removes the download with its files, after asking).
- **History:** finished and failed downloads. **OK** offers **Retry** (failed downloads only) and **Delete from history**.
- **Statistics:** downloaded today, this week, this month and in total, a chart of the last two weeks, and your news servers. **OK** on a server turns it on or off.
- **Options** (or **hold OK** anywhere): pause or resume all downloads, pause for 30 minutes, 1 hour or 3 hours, limit the speed to 75 %, 50 % or 25 % (or no limit), and **Add NZB by URL**.

![SABnzbd statistics and news servers](docs/screenshots/sabnzbd-stats.png)

![SABnzbd options](docs/screenshots/sabnzbd-options.png)

### Pi-hole

![Pi-hole](docs/screenshots/pihole.png)

Queries and blocks today, the share blocked, domains on blocklists and active clients, a chart of the last 24 hours (blocked against all queries), the top blocked domains and the top clients. The corner shows the API version and whether blocking is on.

The buttons pause blocking for **5 minutes**, **30 minutes** or **1 hour**, or **Turn off** blocking; while it is paused or off, one button turns it back on. **Left** and **Right** move between buttons, **OK** chooses. Works with Pi-hole v5 and v6.

### Play in Jellyfin

In **Settings**, **Seerr**, the **Jellyfin app** row switches between Off, **Litefin**, **Native Jelly** and **Native Jelly Nightly**. With one chosen, a movie or series that Seerr says is in your Jellyfin library gets a button next to **Request**:

- **Litefin** (`org.litefin.app`): the button plays the title at once (a series plays its next episode).
- **Native Jelly** (`com.sostk.nativejelly`): the button opens the title's page in Native Jelly, where you press play. Native Jelly never starts playback from outside. The nightly build (`com.sostk.nativejelly.nightly`) is its own choice. On some TVs (not webOS 25 at the time of writing) Native Jelly does not receive the title and only opens.

It needs a Jellyfin server connected to Seerr and the chosen app installed on the TV, and it only works on the TV.

### My sites

![My sites](docs/screenshots/sites.png)

Your own pages on the local network, such as a router page, a NAS or a custom dashboard (up to 24). **OK** opens a site; CouchDash keeps running behind it. **Hold OK** on a site offers **Open**, **Edit**, **Move up**, **Move down** and **Remove**. **Add a site** at the end asks for a name and an address. Sites can also be added on the phone page.

Only addresses on your local network are accepted: private IP addresses (`10.x`, `172.16–31.x`, `192.168.x`), and local names such as `nas.local`, `router.lan` or a name without dots. Public addresses are refused.

**Each site as its own TV app (optional).** Sites open in the TV's web browser. For a full-screen view without the browser's address bar, and a launcher icon per site, build and install a small web app for every site:

```sh
BREWDASH_TV_SSH=<ssh-host> sh tools/install-site-apps.sh
```

The script reads the site list from CouchDash's settings on the TV, builds one app per site (`app.brewdash.site.<name>`, made by `tools/site-apps.mjs`) and installs them. From then on CouchDash opens a site through its app, and falls back to the browser for sites without one. Run it again after adding or renaming sites. To build the apps without a TV, run `node tools/site-apps.mjs sites.json`, where `sites.json` is a list such as `[{"name": "NAS", "url": "http://nas.local:5000"}]`.

### Settings

![Settings](docs/screenshots/settings.png)

The left side lists each service with its address, connection state and version, then **Online lists**, **Set up with your phone** and **About CouchDash** (**Right** from the phone button). The right side shows free space on each root folder Radarr and Sonarr store media in (each folder once; when the server does not report a folder's size, the size of the drive it is on), above **Server health**: the problems Radarr and Sonarr report, each up to two lines. When there are more than fit, the last line says how many more. While the phone page is open, the right side shows its QR code instead.

**A service.** **OK** on a service opens its fields (see [The fields](#the-fields)). **OK** on a field edits it with the keyboard or toggles it; **hold OK** on the API key or proxy password clears it. **Save and test** saves and shows the result.

![Editing a service](docs/screenshots/settings-service.png)

**Online lists.** The TMDB key, the Trakt client ID, the TV schedule country and the age-rating country (picked from lists), with **Clear keys** and **Save**. See [Online lists](#online-lists).

![Online lists settings](docs/screenshots/online-lists.png)

**About CouchDash.** The version and licence, the TMDB notice and logo, and credits for the other data sources and open-source parts. **Back** closes it.

![About CouchDash](docs/screenshots/about.png)

## Installing

1. Make sure your TV is rooted and has the Homebrew Channel installed.
2. Download `tv.captechomar.couchdash_<version>_arm.ipk` from the releases page (or build it yourself, see [Building from source](#building-from-source)).
3. Install it in one of these ways:
   - **Homebrew Channel:** copy the `.ipk` to a USB stick or a web server on your network and install it from the Homebrew Channel.
   - **SSH:** copy it to the TV and install it with `luna-send`:
     ```sh
     scp -O tv.captechomar.couchdash_<version>_arm.ipk root@<tv-address>:/tmp/brewdash.ipk
     ssh root@<tv-address> "luna-send -i luna://com.webos.appInstallService/dev/install '{\"id\":\"tv.captechomar.couchdash\",\"ipkUrl\":\"/tmp/brewdash.ipk\",\"subscribe\":true}'"
     ```
4. Open **CouchDash** from the TV's app list.

### Getting updates in the Homebrew Channel

Every push to `main` builds a new beta and publishes it to the rolling [`beta` release](../../releases/tag/beta), together with a repository file the Homebrew Channel can read. To get updates on the TV:

1. In the Homebrew Channel open **Settings → Repositories → Add repository** (or **Add**).
2. Enter `https://github.com/CaptechOmar/CouchDash/releases/download/beta/apps.json`.
3. Open the new repository's app list, choose **CouchDash** and install. Later builds show up as updates.

Beta versions look like `0.2.<build number>`; the number rises with every build. Stable releases are published from version tags (`v*`).

CouchDash needs webOS 4 or later.

### On a computer (Linux and Windows)

Every push to `main` also builds desktop versions, published on the same rolling [`beta` release](../../releases/tag/beta) as the TV package:

- **Linux AppImage:** `CouchDash-x86_64.AppImage`. Make it executable (`chmod +x`) and run it.
- **Linux Flatpak:** `CouchDash-x86_64.flatpak`. Install it with `flatpak install --user CouchDash-x86_64.flatpak`.
- **Windows:** `CouchDash-windows-x64.zip`. Unzip it anywhere and run `CouchDash.exe`. It carries the ANGLE libraries (OpenGL ES for Windows).

The desktop app opens in a resizable window. Keyboard, mouse and game controllers work: D-pad or left stick moves, A is OK (hold for options), B goes back, X is play/pause, Y or Start opens options, and the shoulder buttons page up and down.

## First start: connecting your services

On first start CouchDash opens **Settings**. Each service has its own row with its connection state.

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
| **IP address or hostname** | The address of the computer running the service, for example `192.168.1.20` or `nas.local`. Not `localhost` or `127.0.0.1`: those mean the TV itself. You can also paste a full address such as `http://192.168.1.20:8989/sonarr`; CouchDash splits it up. |
| **Port** | The port the service listens on. Leave it empty if you reach the service through a reverse proxy on port 80 or 443. |
| **Base URL** | The path prefix if the service is not at the root, for example `/sonarr` behind a reverse proxy. Usually empty. |
| **HTTPS** | Turn on if the service uses `https://`. |
| **API key** | The service's API key (Pi-hole: app password or API token). |
| **Proxy username and password** | Only if a reverse proxy in front of the service asks for a login. |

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
3. **Test:** press **Save and test**. CouchDash detects v5 or v6 by itself.

### AdGuard Home

1. **Address:** the address of the computer running AdGuard Home. The web interface port is usually **3000** (or **80** after setup).
2. **Username and password:** the account you sign in to AdGuard Home with. These are the service's own login, not a proxy's.
3. **Test:** press **Save and test**. "Connected" shows the AdGuard Home version.

### MySpeed

1. **Address:** the computer running MySpeed. The default port is **5216**.
2. **Password:** leave empty unless you set one in MySpeed's settings.
3. **Test:** press **Save and test**.

### dashdot

1. **Address:** the computer running dashdot. The default port is **3001**.
2. dashdot has no login, so there is nothing else to fill in.
3. **Test:** press **Save and test**. "Connected" shows the server's operating system.

### qBittorrent

1. **Address:** the computer running qBittorrent. The Web UI port is usually **8080**. Turn the Web UI on in qBittorrent's **Tools → Options → Web UI**.
2. **Username and password:** the Web UI login. If you let this network in without a login (**Bypass authentication for clients in whitelisted IP subnets**), leave them empty.
3. **Test:** press **Save and test**. "Connected" shows the qBittorrent version. After too many wrong passwords qBittorrent bans the TV's address for a while.

### Behind a reverse proxy

If all your apps share one address on port 80 or 443 and are told apart by path:

| App | Port | Base URL |
| --- | --- | --- |
| SABnzbd | empty | `/sabnzbd` |
| Sonarr | empty | `/sonarr` |
| Radarr | empty | `/radarr` |
| Seerr | empty | empty |

Each app must also have its own **URL Base** set to the same path in its settings. If the proxy asks for a login, fill in the proxy username and password.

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

The side menu holds every section: Dashboard, Calendar, SABnzbd, Radarr, Sonarr, Seerr, Pi-hole, My sites and Settings. AdGuard Home, MySpeed, dashdot and qBittorrent appear in it once you switch them on in Settings.

Sections with tabs (SABnzbd, Radarr, Sonarr, Seerr) keep their options as the last tab as well.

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
| **This address is Radarr, not Sonarr** | The address points at the wrong app. |

Other tips:

- `localhost` and `127.0.0.1` never work from the TV. Use the server's local IP address.
- If the phone page does not open, check that the phone is on the same network as the TV (not on mobile data or a guest network).
- Interactive searches ask every indexer and can take a minute.

## Privacy and security

- CouchDash only talks to the addresses you enter, plus the online lists you turn on.
- API keys and passwords are stored on the TV in a file only the app can read, shown masked, and never sent back to the phone page.
- The phone page uses a random one-time key, listens only on your local network, and closes after 15 idle minutes.
- CouchDash never follows redirects with your API key, so a key cannot be sent to another address by mistake.
- Online lists send a generic app name, never anything about you.

## Building from source

CouchDash is written in Rust with SDL2 and OpenGL ES 2.

### Desktop preview

On Linux (or WSL on Windows) with Rust and SDL2 development files (`libsdl2-dev`):

```sh
cargo run
```

To try every screen without servers, start the mock servers and point CouchDash at the settings file they write:

```sh
node tools/mock-server.mjs
BREWDASH_SETTINGS=/tmp/brewdash-mock-settings.json cargo run
```

Keyboard: arrows, Enter (hold for options), Escape for Back, Tab or F1 for options. The mouse works like the Magic Remote pointer.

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
- Third-party material needs a license that allows it, and an entry in `NOTICE`.

## Credits

<img src="assets/tmdb-logo.svg" alt="TMDB" height="20">

This product uses the TMDB API but is not endorsed or certified by TMDB. The TMDB logo is TMDB's official logo, used unchanged for this attribution.

- [TMDB](https://www.themoviedb.org): trending, popular and upcoming rows and age ratings.
- [TVmaze](https://www.tvmaze.com): tonight's TV schedule, licensed [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
- [AniList](https://anilist.co): trending and this season's anime.
- [Trakt](https://trakt.tv): the most anticipated movies and series.

The app shows the same credits, with the TMDB logo, under **Settings** → **About CouchDash**.

## License

CouchDash is licensed under the [Apache License 2.0](LICENSE).

You may use, change and share it, including in your own projects, as long as you keep the [NOTICE](NOTICE) file and credit the CouchDash project. See `NOTICE` for the third-party parts:

- Build scripts and webOS integration adapted from [Luma](https://github.com/ecklf/lg-luma) (MIT).
- [Alexandria](https://fonts.google.com/specimen/Alexandria) font (SIL Open Font License 1.1).
- [Ionicons](https://ionic.io/ionicons) (MIT).
- [Font Awesome Free](https://fontawesome.com/license/free) icons (CC BY 4.0): the system logos on the dashdot page.
- "Download Package" icon by [Dazzle UI](https://dazzleui.gumroad.com/l/dazzleiconsfree) ([Dazzle Line Icons on SVG Repo](https://www.svgrepo.com), [CC Attribution](https://www.svgrepo.com/page/licensing/#CC%20Attribution)), recoloured: the qBittorrent entry icon.
- [Material Design Icons](https://pictogrammers.com/library/mdi/) (Apache-2.0): the processor, memory, disk and network icons.
- Flag images from [Noto Color Emoji](https://github.com/googlefonts/noto-emoji) (Apache-2.0).
- The TMDB, Rotten Tomatoes, Fandango and IMDb logos, which are their owners' trademarks and are not covered by this license.

CouchDash is not affiliated with SABnzbd, Radarr, Sonarr, Seerr, Pi-hole, AdGuard Home, MySpeed, dashdot, qBittorrent, TMDB, Trakt, TVmaze, AniList or LG.
