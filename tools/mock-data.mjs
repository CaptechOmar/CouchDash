// Invented data for a fake SABnzbd, Radarr, Sonarr, Seerr, Pi-hole, TMDB, Trakt, TVmaze and
// AniList. Shared by tools/mock-server.mjs (desktop previews, CI screenshots) and the browser
// demo (web/). No Node imports: it must also run in a browser.
//
// All data is invented. Every API key is "mock".
const day = 86_400_000;
const now = Date.now();
const iso = (offsetDays, hour = 20) => {
  const d = new Date(now + offsetDays * day);
  d.setUTCHours(hour, 0, 0, 0);
  return d.toISOString();
};

// A tiny PNG encoder for coloured placeholder posters.
const crcTable = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});
const crc = (buf) => {
  let c = 0xffffffff;
  for (const b of buf) c = crcTable[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
};
const u32 = (n) => [(n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255];
const concat = (parts) => {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let o = 0;
  for (const p of parts) {
    out.set(p, o);
    o += p.length;
  }
  return out;
};
const ascii = (s) => Uint8Array.from(s, (c) => c.charCodeAt(0));
const chunk = (type, data) => {
  const body = concat([ascii(type), data]);
  return concat([Uint8Array.from(u32(data.length)), body, Uint8Array.from(u32(crc(body)))]);
};
// zlib stream with stored (uncompressed) blocks: no zlib needed, so this also runs in a browser.
const storedZlib = (raw) => {
  const parts = [Uint8Array.from([0x78, 0x01])];
  for (let o = 0; o < raw.length || o === 0; o += 65535) {
    const block = raw.subarray(o, o + 65535);
    const last = o + 65535 >= raw.length ? 1 : 0;
    const n = block.length;
    parts.push(Uint8Array.from([last, n & 255, n >>> 8, ~n & 255, (~n >>> 8) & 255]), block);
    if (last) break;
  }
  let a = 1;
  let b = 0;
  for (const v of raw) {
    a = (a + v) % 65521;
    b = (b + a) % 65521;
  }
  parts.push(Uint8Array.from(u32(((b << 16) | a) >>> 0)));
  return concat(parts);
};
function poster(seed) {
  const w = 200;
  const h = 300;
  const hue = (seed * 67) % 360;
  const rgb = (l) => {
    const a = 0.5 * Math.min(l, 1 - l);
    const f = (n) => {
      const k = (n + hue / 30) % 12;
      return Math.round(255 * (l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1))));
    };
    return [f(0), f(8), f(4)];
  };
  const raw = new Uint8Array((w * 3 + 1) * h);
  for (let y = 0; y < h; y++) {
    raw[y * (w * 3 + 1)] = 0;
    const [r, g, b] = rgb(0.25 + 0.35 * (1 - y / h));
    for (let x = 0; x < w; x++) {
      const o = y * (w * 3 + 1) + 1 + x * 3;
      raw[o] = r;
      raw[o + 1] = g;
      raw[o + 2] = b;
    }
  }
  const ihdr = Uint8Array.from([...u32(w), ...u32(h), 8, 2, 0, 0, 0]);
  return concat([
    Uint8Array.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', storedZlib(raw)),
    chunk('IEND', new Uint8Array(0)),
  ]);
}

const movieTitles = ['Harbor Lights', 'The Long Orbit', 'Paper Kingdoms', 'Night Ferry', 'Copper Valley', 'Small Hours', 'Atlas of Rain', 'The Quiet Engine', 'Northbound', 'Glass Garden', 'Wild Signal', 'Second Summer', 'Iron Lantern', 'Blue Meridian', 'Fable Street', 'Lowland', 'The Archivist', 'Saltwater Saints'];
const movies = movieTitles.map((title, i) => ({
  id: i + 1,
  tmdbId: 1000 + i,
  title,
  sortTitle: title.toLowerCase().replace(/^the /, ''),
  year: 2008 + (i % 17),
  monitored: i % 7 !== 3,
  hasFile: i % 4 !== 1,
  sizeOnDisk: i % 4 !== 1 ? (4 + i) * 1.1e9 : 0,
  status: i === 5 ? 'announced' : 'released',
  overview: `${title} follows an unlikely crew through one long night. An invented film for previews.`,
  runtime: 92 + i * 3,
  genres: ['Drama', 'Mystery', 'Adventure'].slice(0, 1 + (i % 3)),
  certification: 'PG-13',
  studio: 'Example Pictures',
  added: iso(-i * 3),
  inCinemas: iso(i === 5 ? 20 : -400),
  digitalRelease: iso(i === 1 ? 5 : -300),
  ratings: { imdb: { value: 6 + (i % 4) * 0.7 } },
  movieFile: i % 4 !== 1 ? { relativePath: `${title} (${2008 + (i % 17)}).mkv`, quality: { quality: { name: 'Bluray-1080p' } } } : undefined,
  images: [],
}));

const seriesTitles = ['Signal Fire', 'The Lighthouse Year', 'Common Ground', 'Northern Line', 'Small Planet', 'Paper Moons', 'Undertow', 'Kitchen Table'];
const series = seriesTitles.map((title, i) => ({
  id: i + 1,
  tvdbId: 5000 + i,
  title,
  sortTitle: title.toLowerCase().replace(/^the /, ''),
  year: 2015 + i,
  monitored: true,
  status: i % 3 === 0 ? 'ended' : 'continuing',
  network: ['Example TV', 'Streamly', 'Channel 9'][i % 3],
  overview: `${title} is an invented series used for previews.`,
  genres: ['Drama', 'Comedy'].slice(0, 1 + (i % 2)),
  certification: ['TV-14', 'TV-MA', 'TV-PG'][i % 3],
  runtime: 45,
  ratings: { value: 7 + (i % 3) * 0.5 },
  statistics: { episodeFileCount: 10 + i - (i % 3 === 1 ? 3 : 0), episodeCount: 10 + i, sizeOnDisk: (20 + i) * 1.5e9 },
  seasons: [0, 1, 2].map((n) => ({ seasonNumber: n, monitored: n > 0, statistics: { episodeCount: n ? 5 : 1, episodeFileCount: n ? 5 - (n === 2 && i % 3 === 1 ? 3 : 0) : 0, totalEpisodeCount: n ? 5 : 1, sizeOnDisk: 5e9 } })),
}));
const episodes = (seriesId) =>
  [1, 2].flatMap((season) =>
    [1, 2, 3, 4, 5].map((n) => ({
      id: seriesId * 100 + season * 10 + n,
      seriesId,
      seasonNumber: season,
      episodeNumber: n,
      title: `Chapter ${n}`,
      airDateUtc: iso((season - 2) * 60 + n * 7 - 20),
      hasFile: !(season === 2 && n > 2 && seriesId % 3 === 2),
      monitored: true,
      overview: 'An invented episode.',
      episodeFile: { quality: { quality: { name: 'WEBDL-1080p' } } },
    })),
  );

const seerrMedia = (i, type) => ({
  id: 9000 + i,
  mediaType: type,
  title: type === 'movie' ? movieTitles[i % movieTitles.length] : undefined,
  name: type === 'tv' ? seriesTitles[i % seriesTitles.length] : undefined,
  releaseDate: '2026-05-01',
  firstAirDate: '2025-09-12',
  overview: 'Invented for previews.',
  posterPath: `/mock-${i}.png`,
  voteAverage: 7.1,
  mediaInfo: i % 3 === 0 ? { status: 5 } : undefined,
});

function arrRoutes(app, url) {
  const p = url.pathname;
  const q = url.searchParams;
  const isRadarr = app === 'radarr';
  const list = isRadarr ? movies : series;
  if (p === '/api/v3/system/status') {
    return {
      appName: isRadarr ? 'Radarr' : 'Sonarr', version: isRadarr ? '5.9.1' : '4.0.9', branch: 'main',
      startTime: iso(-3, 4), osName: 'ubuntu', osVersion: '24.04', isDocker: true,
      runtimeName: '.NET', runtimeVersion: '8.0.10', databaseType: 'sqLite', databaseVersion: '3.45.1',
    };
  }
  if (p === '/api/v5/system/status' && !isRadarr) return { appName: 'Sonarr', version: '5.0.0' };
  if (p === '/api/v3/movie' && isRadarr) return movies;
  if (p === '/api/v3/series' && !isRadarr) return series;
  const one = p.match(/^\/api\/v3\/(movie|series)\/(\d+)$/);
  if (one) return list.find((x) => x.id === Number(one[2])) || null;
  if (p === '/api/v3/episode') return episodes(Number(q.get('seriesId')));
  const byId = (q.get('term') || '').match(/^(tmdb|tvdb):(\d+)$/);
  if (p.endsWith('/lookup') && byId) {
    const n = Number(byId[2]);
    const known = list.find((x) => (isRadarr ? x.tmdbId : x.tvdbId) === n);
    if (known) return [known];
    const base = list[n % list.length];
    return [{ ...base, id: 0, [isRadarr ? 'tmdbId' : 'tvdbId']: n, title: isRadarr ? movieTitles[(n - 9000 + movieTitles.length * 10) % movieTitles.length] : base.title }];
  }
  if (p.endsWith('/lookup')) return list.slice(0, 6).map((x, i) => ({ ...x, id: i < 2 ? x.id : 0, title: i < 2 ? x.title : `${q.get('term')} ${i}` }));
  if (p === '/api/v3/queue') {
    return {
      records: list.slice(0, 3).map((x, i) => ({
        id: 70 + i,
        title: `${x.title.replace(/ /g, '.')}.1080p.WEB`,
        [isRadarr ? 'movieId' : 'seriesId']: x.id,
        [isRadarr ? 'movie' : 'series']: { title: x.title },
        episode: isRadarr ? undefined : { seasonNumber: 2, episodeNumber: 3 + i, title: `Chapter ${3 + i}` },
        size: 4e9,
        sizeleft: 4e9 * (0.2 + i * 0.3),
        timeleft: `00:${10 + i * 7}:00`,
        status: i === 2 ? 'warning' : 'downloading',
        trackedDownloadState: i === 1 ? 'importPending' : 'downloading',
        quality: { quality: { name: 'WEBDL-1080p' } },
        statusMessages: i === 2 ? [{ messages: ['No files found are eligible for import'] }] : [],
      })),
    };
  }
  if (p === '/api/v3/history/movie' || p === '/api/v3/history/series') {
    return list.slice(0, 5).map((x, i) => ({
      eventType: ['grabbed', 'downloadFolderImported', 'downloadFailed'][i % 3],
      sourceTitle: `${x.title.replace(/ /g, '.')}.1080p.WEB`,
      episode: isRadarr ? undefined : { seasonNumber: 1, episodeNumber: i + 1 },
      date: iso(-i * 3),
      quality: { quality: { name: 'WEBDL-1080p' } },
    }));
  }
  if (p === '/api/v3/history') {
    return {
      records: list.slice(0, 12).map((x, i) => ({
        eventType: ['downloadFolderImported', 'grabbed', 'downloadFailed'][i % 3],
        sourceTitle: `${x.title.replace(/ /g, '.')}.2160p.WEB-DL`,
        [isRadarr ? 'movieId' : 'seriesId']: x.id,
        [isRadarr ? 'movie' : 'series']: { title: x.title },
        episode: isRadarr ? undefined : { seasonNumber: 1, episodeNumber: (i % 5) + 1 },
        date: iso(-i * 0.4),
        quality: { quality: { name: 'WEBDL-2160p' } },
      })),
    };
  }
  if (p === '/api/v3/calendar') {
    if (isRadarr) return movies.filter((m) => m.id === 2 || m.id === 6);
    return series.slice(0, 5).map((s, i) => ({ ...episodes(s.id)[7], airDateUtc: iso(i * 1.3, 19 + i), series: { title: s.title }, seriesId: s.id }));
  }
  if (p === '/api/v3/wanted/missing') {
    return { records: isRadarr ? movies.filter((m) => m.monitored && !m.hasFile) : episodes(3).filter((e) => !e.hasFile).map((e) => ({ ...e, series: { title: series[2].title } })) };
  }
  if (p === '/api/v3/diskspace') {
    return [
      { path: '/', label: 'root', freeSpace: 337.7e9, totalSpace: 480e9 },
      { path: '/media/movies', label: 'movies', freeSpace: 2.1e12, totalSpace: 14e12 },
      { path: '/media/tv', label: 'tv', freeSpace: 1.1e12, totalSpace: 4e12 },
    ];
  }
  if (p === '/api/v3/health') return isRadarr
    ? [{ source: 'IndexerStatusCheck', type: 'warning', message: 'Indexers unavailable due to failures for more than 6 hours: Example Indexer' }, { source: 'DownloadClientCheck', type: 'error', message: 'Unable to communicate with Example Client. Connection refused' }]
    : [{ source: 'RootFolderCheck', type: 'warning', message: 'Missing root folder: /media/old-tv' }];
  if (p === '/api/v3/qualityprofile') return [{ id: 1, name: 'HD-1080p' }, { id: 4, name: 'Ultra-HD' }];
  if (p === '/api/v3/rootfolder') return isRadarr
    ? [{ path: '/media/movies', freeSpace: 2.1e12, totalSpace: 14e12 }, { path: '/media/kids', freeSpace: 2.1e12, totalSpace: 14e12 }, { path: '/media/4k', freeSpace: 0.4e12, totalSpace: 8e12 }]
    : [{ path: '/media/tv', freeSpace: 1.1e12, totalSpace: 4e12 }, { path: '/media/anime', freeSpace: 1.1e12, totalSpace: 4e12 }, { path: '/media/docs', freeSpace: 0.2e12, totalSpace: 2e12 }];
  if (p === '/api/v3/release') {
    return Array.from({ length: 8 }, (_, i) => ({
      guid: `g${i}`,
      indexerId: 1,
      indexer: 'Example Indexer',
      title: `Example.Release.${i}.1080p.WEB-DL`,
      size: (2 + i) * 1e9,
      quality: { quality: { name: i % 2 ? 'WEBDL-1080p' : 'Bluray-2160p' } },
      age: i * 3,
      protocol: 'usenet',
      rejected: i > 5,
      rejections: i > 5 ? ['Not an upgrade for existing file'] : [],
    }));
  }
  if (p.startsWith('/api/v3/mediacover/')) return poster(Number(p.split('/')[4]) + (isRadarr ? 0 : 40));
  return undefined;
}

function sabnzbd(url) {
  const mode = url.searchParams.get('mode');
  if (url.searchParams.get('apikey') !== 'mock' && mode !== 'version') return { status: false, error: 'API Key Incorrect' };
  if (mode === 'version') return { version: '4.4.1' };
  if (mode === 'queue') {
    return {
      queue: {
        paused: false, status: 'Downloading', kbpersec: '38211.4', sizeleft: '6.2 GB', timeleft: '0:02:47',
        diskspace1: '337.7', diskspacetotal1: '480.0', speedlimit: '100', noofslots_total: 4,
        slots: movies.slice(0, 4).map((m, i) => ({
          nzo_id: `SABnzbd_nzo_${i}`, filename: `${m.title.replace(/ /g, '.')}.2160p.UHD.BluRay`, status: i === 3 ? 'Paused' : i ? 'Queued' : 'Downloading',
          percentage: String([63, 12, 0, 41][i]), mb: '18000', mbleft: '6600', timeleft: ['0:02:47', '0:09:10', '0:20:00', '0:00:00'][i], priority: ['Force', 'Normal', 'Normal', 'Low'][i], cat: i % 2 ? 'tv' : 'movies',
        })),
      },
    };
  }
  if (mode === 'history') {
    return {
      history: {
        slots: movies.slice(4, 14).map((m, i) => ({
          nzo_id: `SABnzbd_nzo_h${i}`, name: `${m.title.replace(/ /g, '.')}.1080p.WEB`, status: i === 2 ? 'Failed' : 'Completed', bytes: (3 + i) * 1e9,
          completed: Math.floor(now / 1000) - i * 5400, category: i % 2 ? 'tv' : 'movies', fail_message: i === 2 ? 'Unpacking failed, archive requires a password' : '',
        })),
      },
    };
  }
  if (mode === 'get_config' && url.searchParams.get('section') === 'servers') {
    return { config: { servers: [
      { name: 'news.example.com', displayname: 'Example News', host: 'news.example.com', enable: 1 },
      { name: 'backup.example.net', displayname: 'Backup block', host: 'backup.example.net', enable: 0 },
    ] } };
  }
  if (mode === 'server_stats') {
    const daily = {};
    for (let i = 0; i < 14; i++) {
      const d = new Date(now - i * day).toISOString().slice(0, 10);
      daily[d] = [0, 2e9, 0, 23e9, 0, 0, 6e9, 1e9, 0, 4e9, 0, 3e9, 0, 7e9][i];
    }
    return { day: 2e9, week: 34e9, month: 92e9, total: 4.1e12, servers: { 'news.example.com': { total: 3.9e12, daily }, 'backup.example.net': { total: 0.2e12, daily: {} } } };
  }
  return { status: true };
}

// NZBGet's JSON-RPC: positional parameters, Lo/Hi pairs next to the MB fields.
function nzbget(rpc) {
  const mb = (n) => Math.round(n);
  const lohi = (n) => ({ Lo: n % 2 ** 32, Hi: Math.floor(n / 2 ** 32) });
  const reply = (result) => ({ version: '1.1', result });
  switch (rpc && rpc.method) {
    case 'version': return reply('26.1');
    case 'status': {
      const left = 6200;
      return reply({
        RemainingSizeMB: left, ...Object.fromEntries(Object.entries(lohi(left * 1048576)).map(([k, v]) => [`RemainingSize${k}`, v])),
        DownloadRate: 0, DownloadRateLo: 38211400 % 2 ** 32, DownloadRateHi: 0, DownloadLimit: 0,
        DownloadPaused: false, PostPaused: false, ScanPaused: false, QuotaReached: false,
        FreeDiskSpaceMB: 345800, UpTimeSec: 3 * 86400 + 7 * 3600, PostJobCount: 1, UrlCount: 0,
        NewsServers: [{ ID: 1, Active: true }, { ID: 2, Active: false }],
      });
    }
    case 'listgroups':
      return reply(movies.slice(0, 5).map((m, i) => ({
        NZBID: 100 + i, NZBName: `${m.title.replace(/ /g, '.')}.2160p.UHD.BluRay`, Category: i % 2 ? 'tv' : 'movies',
        Status: ['DOWNLOADING', 'QUEUED', 'QUEUED', 'PAUSED', 'UNPACKING'][i],
        FileSizeMB: 18000, RemainingSizeMB: [6600, 15800, 18000, 10600, 0][i], PausedSizeMB: 0, Health: i === 1 ? 940 : 1000, CriticalHealth: 900,
        PostInfoText: i === 4 ? 'Unpacking' : '', PostStageProgress: 0,
      })));
    case 'history':
      return reply(movies.slice(4, 14).map((m, i) => ({
        NZBID: 200 + i, Name: `${m.title.replace(/ /g, '.')}.1080p.WEB`, Category: i % 2 ? 'tv' : 'movies', Kind: 'NZB',
        Status: i === 2 ? 'FAILURE/PAR' : i === 5 ? 'WARNING/HEALTH' : 'SUCCESS/ALL', HistoryTime: Math.floor(now / 1000) - i * 5400,
        FileSizeMB: mb((3 + i) * 1000), DownloadTimeSec: 600,
      })));
    default: return { version: '1.1', error: { name: 'JSONRPCError', code: 1, message: 'Invalid procedure' } };
  }
}

// Prowlarr's v1 API: indexers, their status and statistics, and health.
function prowlarr(url) {
  const names = [
    ['NZB Example', 'usenet', 'private', 25], ['Example Tracker', 'torrent', 'private', 25],
    ['Open Index', 'torrent', 'public', 30], ['Usenet Example', 'usenet', 'semiPrivate', 25],
    ['Mirror Search', 'torrent', 'public', 40], ['Archive Example', 'usenet', 'private', 25],
    ['Demo Tracker', 'torrent', 'semiPrivate', 35], ['Sample Index', 'usenet', 'public', 50],
  ];
  const till = new Date(now + 5 * 3600 * 1000).toISOString();
  switch (url.pathname) {
    case '/api/v1/system/status': return { appName: 'Prowlarr', instanceName: 'Prowlarr', version: '3.2.0', urlBase: '' };
    case '/api/v1/indexer':
      return names.map(([name, protocol, privacy, priority], i) => ({
        id: i + 1, name, protocol, privacy, priority, enable: i !== 6, implementation: 'Example',
        status: i === 2 ? { id: 1, indexerId: 3, disabledTill: till, mostRecentFailure: till } : undefined,
      }));
    case '/api/v1/indexerstatus': return [{ id: 1, indexerId: 3, disabledTill: till, mostRecentFailure: till }];
    case '/api/v1/indexerstats':
      return {
        id: 0,
        indexers: names.map(([name], i) => ({
          indexerId: i + 1, indexerName: name, averageResponseTime: 240 + i * 90, averageGrabResponseTime: 300,
          numberOfQueries: 1800 - i * 190, numberOfGrabs: 120 - i * 11, numberOfRssQueries: 400,
          numberOfFailedQueries: i === 2 ? 64 : i, numberOfFailedGrabs: i === 2 ? 3 : 0,
        })),
      };
    case '/api/v1/health':
      return [
        { id: 1, source: 'IndexerStatusCheck', type: 'warning', message: 'Indexers unavailable due to failures: Open Index' },
        { id: 2, source: 'UpdateCheck', type: 'notice', message: 'A new version is available' },
      ];
    default: return undefined;
  }
}

// Bazarr's REST API: status, counters, wanted lists, providers and health. Most answers are
// wrapped in `data`; the counters are not.
function bazarr(url) {
  const english = { name: 'English', code2: 'en', code3: 'eng', forced: false, hi: false };
  const french = { name: 'French', code2: 'fr', code3: 'fra', forced: false, hi: false };
  const forced = { ...english, forced: true };
  switch (url.pathname) {
    case '/api/system/status':
      return { data: { bazarr_version: '1.5.3', sonarr_version: '4.0.14', radarr_version: '5.21.1', operating_system: 'Linux', python_version: '3.12.8' } };
    case '/api/badges':
      return { episodes: 14, movies: 5, providers: 1, status: 1, announcements: 1, sonarr_signalr: 'LIVE', radarr_signalr: 'LIVE' };
    case '/api/episodes/wanted':
      return {
        total: 14,
        data: [
          { seriesTitle: 'Example Show', episode_number: '2x05', episodeTitle: 'The Demo Episode', missing_subtitles: [english, french], sonarrSeriesId: 1, sonarrEpisodeId: 11 },
          { seriesTitle: 'Example Show', episode_number: '2x06', episodeTitle: 'Another Sample', missing_subtitles: [english], sonarrSeriesId: 1, sonarrEpisodeId: 12 },
          { seriesTitle: 'Sample Series', episode_number: '1x01', episodeTitle: 'Pilot', missing_subtitles: [french], sonarrSeriesId: 2, sonarrEpisodeId: 21 },
          { seriesTitle: 'Demo Drama', episode_number: '3x10', episodeTitle: 'Finale', missing_subtitles: [forced], sonarrSeriesId: 3, sonarrEpisodeId: 31 },
        ],
      };
    case '/api/movies/wanted':
      return {
        total: 5,
        data: [
          { title: 'Example Movie', missing_subtitles: [english], radarrId: 1 },
          { title: 'Sample Film', missing_subtitles: [english, french], radarrId: 2 },
          { title: 'Demo Feature', missing_subtitles: [french], radarrId: 3 },
        ],
      };
    case '/api/providers':
      return {
        data: [
          { name: 'Example Subs', status: 'Good', retry: '-' },
          { name: 'Sample Provider', status: 'Throttled', retry: 'in 25 minutes' },
          { name: 'Demo Subtitles', status: 'Good', retry: '-' },
          { name: 'Open Example', status: 'Good', retry: '-' },
        ],
      };
    case '/api/system/health':
      return { data: [{ object: 'Radarr', issue: 'Connection to the server is slow' }] };
    default: return undefined;
  }
}

// Tautulli's v2 API: every command is `/api/v2?apikey=…&cmd=…` and answers the
// `{ response: { result, data } }` envelope. The key is a query parameter.
function tautulli(url) {
  const ok = (data) => ({ response: { result: 'success', message: null, data } });
  const at = (minutesAgo) => Math.floor((now - minutesAgo * 60000) / 1000);
  switch (url.searchParams.get('cmd')) {
    case 'get_activity':
      return ok({
        stream_count: '2', stream_count_direct_play: 1, stream_count_direct_stream: 0, stream_count_transcode: 1,
        total_bandwidth: 11200, wan_bandwidth: 4200, lan_bandwidth: 7000,
        sessions: [
          { friendly_name: 'Alex', user: 'alex', full_title: 'Example Show - S02E04 - The Long Way', state: 'playing', progress_percent: '42', transcode_decision: 'direct play', player: 'Living room TV', bandwidth: '7000' },
          { friendly_name: 'Sam', user: 'sam', full_title: 'Sample Film', state: 'paused', progress_percent: '77', transcode_decision: 'transcode', player: 'Phone', bandwidth: '4200' },
        ],
      });
    case 'get_history': {
      const rows = [
        ['Alex', 'Example Show - S02E03 - Crossroads', 'episode', 1440, 100, 1],
        ['Sam', 'Demo Film', 'movie', 300, 96, 1],
        ['Alex', 'Another Show - S01E08 - Finale', 'episode', 190, 100, 1],
        ['Guest', 'Sample Documentary', 'movie', 90, 18, 0],
        ['Sam', 'Another Show - S01E07 - Echoes', 'episode', 60, 100, 1],
      ];
      return ok({
        recordsTotal: rows.length, recordsFiltered: rows.length,
        data: rows.map(([friendly_name, full_title, media_type, ago, percent_complete, watched_status], i) => ({
          row_id: i + 1, started: at(ago), friendly_name, user: friendly_name.toLowerCase(), full_title, media_type, percent_complete, watched_status,
        })),
      });
    }
    case 'get_libraries':
      return ok([
        { section_id: '1', section_name: 'Films', section_type: 'movie', count: '1204', parent_count: '0', child_count: '0' },
        { section_id: '2', section_name: 'TV Shows', section_type: 'show', count: '86', parent_count: '312', child_count: '4710' },
        { section_id: '3', section_name: 'Music', section_type: 'artist', count: '140', parent_count: '420', child_count: '5200' },
      ]);
    case 'get_tautulli_info': return ok({ tautulli_version: '2.17.1', tautulli_branch: 'master', tautulli_install_type: 'docker' });
    default: return undefined;
  }
}

// qBittorrent's Web API: form login with a session cookie (204, as in 5.2 and later), plain-text
// version routes, JSON lists. The browser demo cannot carry a cookie, so a request with no cookie
// is allowed; one with a wrong cookie gets 403, as a real expired session does.
function qbittorrent(url, method, headers, form) {
  const p = url.pathname;
  const text = (s) => ({ __raw: true, contentType: 'text/plain', body: new TextEncoder().encode(s) });
  if (p === '/api/v2/auth/login') {
    if (method !== 'POST' || !form || form.username !== 'admin' || form.password !== 'mock') return null;
    return { __raw: true, status: 204, contentType: 'text/plain', body: new Uint8Array(0), headers: { 'Set-Cookie': 'SID=mockcookie; HttpOnly; path=/' } };
  }
  if (headers.cookie && !headers.cookie.includes('SID=mockcookie')) return { __raw: true, status: 403, contentType: 'text/plain', body: new Uint8Array(0) };
  if (p === '/api/v2/app/version') return text('v5.3.0');
  if (p === '/api/v2/app/webapiVersion') return text('2.12.0');
  if (p === '/api/v2/transfer/speedLimitsMode') return text('0');
  if (method === 'POST' && /^\/api\/v2\/(torrents\/(stop|start|pause|resume|delete)|transfer\/toggleSpeedLimitsMode)$/.test(p)) return text('');
  if (p === '/api/v2/transfer/info') return { dl_info_speed: 18_400_000, up_info_speed: 2_150_000, dl_rate_limit: 0, up_rate_limit: 5_000_000, connection_status: 'connected' };
  if (p === '/api/v2/torrents/info') {
    const states = ['downloading', 'downloading', 'stalledDL', 'queuedDL', 'metaDL', 'uploading', 'stalledUP', 'stoppedUP', 'uploading', 'error', 'stalledUP', 'stoppedUP'];
    return movies.slice(0, states.length).map((m, i) => {
      const state = states[i];
      const done = i >= 5 && state !== 'error' ? 1 : [0.62, 0.18, 0.4, 0, 0.02][i] ?? 0.9;
      const size = (2 + (i % 5)) * 1_500_000_000;
      return {
        hash: `${(i + 1).toString(16).padStart(40, '0')}`, name: `${m.title.replace(/ /g, '.')}.2160p.WEB-DL`, state,
        category: i % 3 === 0 ? 'movies' : i % 3 === 1 ? 'tv' : '', size, progress: done, amount_left: Math.round(size * (1 - done)),
        dlspeed: state === 'downloading' ? [14_200_000, 4_200_000][i] : 0, upspeed: state === 'uploading' ? 900_000 + i * 90_000 : 0,
        eta: state === 'downloading' ? [412, 2890][i] : 8_640_000, ratio: done === 1 ? 0.4 + i * 0.35 : 0,
        num_seeds: 12, num_leechs: 3, added_on: Math.floor(now / 1000) - i * 7200,
      };
    });
  }
  return undefined;
}

// Transmission's RPC (classic dialect). A request without the session id gets 409 and the id in
// a header; the server has no login (Transmission's default).
function transmission(headers, rpc) {
  if (headers['x-transmission-session-id'] !== 'mock-sid') {
    return { __raw: true, status: 409, contentType: 'text/html', body: new TextEncoder().encode('<h1>409: Conflict</h1>'), headers: { 'X-Transmission-Session-Id': 'mock-sid' } };
  }
  const result = (args) => ({ result: 'success', arguments: args });
  switch (rpc && rpc.method) {
    case 'session-get':
      return result({ version: '4.0.6 (38c164933e)', 'rpc-version': 17, 'alt-speed-enabled': false, 'speed-limit-down-enabled': false, 'speed-limit-down': 100, 'speed-limit-up-enabled': true, 'speed-limit-up': 5000 });
    case 'session-stats':
      return result({ downloadSpeed: 11_300_000, uploadSpeed: 1_450_000, torrentCount: 12, activeTorrentCount: 6, pausedTorrentCount: 2 });
    case 'torrent-get': {
      const status = [4, 4, 3, 2, 4, 6, 6, 0, 6, 4, 6, 0];
      return result({
        torrents: movies.slice(0, status.length).map((m, i) => {
          const done = i >= 5 && i !== 9 ? 1 : [0.55, 0.12, 0.3, 0.05, 0.8][i] ?? 0.4;
          const size = (2 + (i % 5)) * 1_500_000_000;
          const downloading = status[i] === 4 && i !== 9;
          return {
            id: i + 1, name: `${m.title.replace(/ /g, '.')}.2160p.WEB-DL`, status: status[i], percentDone: done, totalSize: size,
            rateDownload: downloading ? [9_600_000, 1_700_000, 0, 0, 0][i] ?? 0 : 0, rateUpload: status[i] === 6 ? 700_000 + i * 60_000 : 0,
            eta: downloading ? [390, 3100][i] ?? -1 : -1, addedDate: Math.floor(now / 1000) - i * 7200, uploadRatio: done === 1 ? 0.5 + i * 0.3 : 0,
            error: i === 9 ? 3 : 0, errorString: i === 9 ? 'No space left on device' : '', peersSendingToUs: 9, peersGettingFromUs: 2,
            labels: i % 3 === 0 ? ['movies'] : i % 3 === 1 ? ['tv'] : [],
          };
        }),
      });
    }
    default: return { result: 'no method name' };
  }
}

// Deluge's Web UI JSON-RPC: `auth.login` takes the password and sets `_session_id`. The browser
// demo carries no cookie, so a request without one is allowed; a wrong one is "Not authenticated".
function deluge(headers, rpc) {
  const reply = (result, error = null) => ({ id: 1, result, error });
  if (!rpc || typeof rpc.method !== 'string') return reply(null, { message: 'Invalid request', code: 2 });
  if (rpc.method === 'auth.login') {
    if (!rpc.params || rpc.params[0] !== 'mock') return reply(false);
    return { __raw: true, status: 200, contentType: 'application/json', headers: { 'Set-Cookie': '_session_id=mockcookie; Path=/json; HttpOnly' }, body: new TextEncoder().encode(JSON.stringify(reply(true))) };
  }
  if (headers.cookie && !headers.cookie.includes('_session_id=mockcookie')) return reply(null, { message: 'Not authenticated', code: 1 });
  switch (rpc.method) {
    case 'web.connected': return reply(true);
    case 'daemon.get_version': return reply('2.1.1');
    case 'web.update_ui': {
      const states = ['Downloading', 'Downloading', 'Queued', 'Checking', 'Seeding', 'Seeding', 'Paused', 'Seeding', 'Error', 'Seeding'];
      const torrents = {};
      movies.slice(0, states.length).forEach((m, i) => {
        const state = states[i];
        const done = i >= 4 && state !== 'Error' ? 100 : [58, 21, 0, 7][i] ?? 0;
        const downloading = state === 'Downloading';
        torrents[(i + 1).toString(16).padStart(40, '0')] = {
          name: `${m.title.replace(/ /g, '.')}.2160p.WEB-DL`, state, progress: state === 'Error' ? 0 : done,
          eta: downloading ? [335, 2480][i] : 0, download_payload_rate: downloading ? [12_800_000, 3_100_000][i] : 0,
          upload_payload_rate: state === 'Seeding' ? 600_000 + i * 70_000 : 0, total_wanted: (2 + (i % 5)) * 1_500_000_000,
          ratio: done === 100 ? 0.6 + i * 0.25 : -1, time_added: Math.floor(now / 1000) - i * 7200, num_seeds: 9,
          message: state === 'Error' ? 'No space left on device' : 'OK',
        };
      });
      return reply({ connected: true, torrents, filters: {}, stats: { download_rate: 15_900_000, upload_rate: 2_240_000, max_download: -1, max_upload: 5000, num_connections: 87 } });
    }
    default: return reply(null, { message: `Unknown method ${rpc.method}`, code: 2 });
  }
}

// AdGuard Home: HTTP basic auth with any username and password.
function adguard(url, method, headers) {
  if (!String(headers.authorization || '').startsWith('Basic ')) return null;
  const p = url.pathname;
  if (p === '/control/status') return { running: true, protection_enabled: true, protection_disabled_duration: 0, version: 'v0.107.52', dns_port: 53 };
  if (p === '/control/stats') {
    const hours = Array.from({ length: 24 }, (_, i) => Math.round(900 + 700 * Math.sin(i / 3.5) ** 2 + (i % 5) * 60));
    const total = hours.reduce((a, b) => a + b, 0);
    return {
      time_units: 'hours',
      num_dns_queries: total,
      num_blocked_filtering: Math.round(total * 0.23),
      avg_processing_time: 0.0124,
      dns_queries: hours,
      blocked_filtering: hours.map((h) => Math.round(h * 0.23)),
      top_queried_domains: [{ 'api.example.com': 1820 }, { 'cdn.example.net': 1304 }, { 'time.example.org': 902 }],
      top_blocked_domains: [{ 'ads.tracker.example': 960 }, { 'telemetry.example.com': 611 }, { 'metrics.example.net': 402 }],
      top_clients: [{ '192.168.1.40': 5210 }, { '192.168.1.52': 3340 }, { '192.168.1.77': 1210 }],
    };
  }
  if (p === '/control/protection' && method === 'POST') return {};
  return undefined;
}

// MySpeed with no password set. Times are fixed so screenshots come out the same each time.
function myspeed(url, method) {
  const p = url.pathname;
  if (p === '/api/info/version') return { local: '1.0.9', remote: '1.0.9' };
  if (p === '/api/speedtests/status') return { paused: false, running: false };
  if (p === '/api/speedtests' && method === 'GET') {
    const newest = Date.UTC(2026, 11, 16, 12, 0, 0);
    return Array.from({ length: 24 }, (_, i) => ({
      id: 100 - i,
      ping: 11 + (i % 4),
      jitter: 1.2,
      download: Math.round((410 + 45 * Math.sin(i / 2.2)) * 100) / 100,
      upload: Math.round((88 + 9 * Math.cos(i / 3)) * 100) / 100,
      time: 31,
      type: i === 3 ? 'custom' : 'auto',
      created: new Date(newest - i * 2 * 3600e3).toISOString(),
    }));
  }
  if (method === 'POST') return { message: 'ok' };
  return undefined;
}

// dashdot has no login and reports current readings only. The numbers move with each call, but
// deterministically, so screenshots come out the same each time.
let dashdotTick = 0;
function dashdot(url) {
  const p = url.pathname;
  if (p === '/info') {
    return {
      os: { distro: 'Ubuntu', release: '24.04', uptime: 7 * 86400 + 8 * 3600 + 1500 },
      cpu: { brand: 'Intel', model: 'Core i5-10500', cores: 6, threads: 12 },
      ram: { size: 16e9 },
      storage: [
        { size: 4e12, disks: [{ device: 'sda', brand: 'WDC WD40EFRX', type: 'HD' }] },
        { size: 8e12, disks: [{ device: 'sdb', brand: 'Seagate IronWolf', type: 'HD' }] },
        { size: 5e11, disks: [{ device: 'nvme0n1', brand: 'Samsung 970 EVO', type: 'NVMe' }] },
      ],
      network: { interfaceSpeed: 1000 },
    };
  }
  if (p === '/load/cpu') {
    dashdotTick += 1;
    const base = 24 + 18 * Math.sin(dashdotTick / 3);
    return [0, 1, 2, 3, 4, 5].map((core) => ({ core, load: Math.max(2, base + core * 3), temp: 44 + core }));
  }
  const wave = (a, b) => a + b * Math.sin(dashdotTick / 3);
  if (p === '/load/ram') return wave(6.2e9, 0.4e9);
  if (p === '/load/storage') return [2.6e12, 5.1e12, 3.3e11];
  if (p === '/load/network') return { up: Math.max(0, wave(1.2e6, 1e6)), down: Math.max(0, wave(14e6, 11e6)) };
  return undefined;
}

// Uptime Kuma's Prometheus page: HTTP Basic with an empty user name and the API key as password.
function uptimekuma(headers) {
  if (headers.authorization !== `Basic ${btoa(':mock')}`) return null;
  const line = (metric, name, type, url, host, port, value) =>
    `${metric}{monitor_name="${name}",monitor_type="${type}",monitor_url="${url}",monitor_hostname="${host}",monitor_port="${port}"} ${value}`;
  const monitors = [
    ['Router', 'ping', 'null', '192.168.1.1', 'null', 1, 3],
    ['Media server', 'http', 'https://media.example.lan/', 'null', 'null', 1, 48, 71],
    ['NAS web', 'http', 'https://nas.example.lan/', 'null', 'null', 1, 95, 9],
    ['DNS (Pi-hole)', 'port', 'null', '192.168.1.20', '53', 1, 6],
    ['Download client', 'http', 'http://downloads.example.lan:8080/', 'null', 'null', 1, 31],
    ['Photo backup', 'port', 'null', 'nas.example.lan', '873', 0, -1],
    ['Remote site', 'ping', 'null', 'remote.example.net', 'null', 2, -1],
    ['Printer', 'ping', 'null', '192.168.1.40', 'null', 3, -1],
  ];
  const lines = ['# HELP monitor_status Monitor Status (1 = UP, 0= DOWN, 2= PENDING, 3= MAINTENANCE)', '# TYPE monitor_status gauge', 'app_version{version="2.0.2",major="2",minor="0",patch="2"} 1'];
  for (const [name, type, url, host, port, status, ms, cert] of monitors) {
    lines.push(line('monitor_status', name, type, url, host, port, status));
    lines.push(line('monitor_response_time', name, type, url, host, port, ms));
    if (cert !== undefined) {
      lines.push(line('monitor_cert_days_remaining', name, type, url, host, port, cert));
      lines.push(line('monitor_cert_is_valid', name, type, url, host, port, 1));
    }
  }
  return { __raw: true, contentType: 'text/plain; version=0.0.4', body: new TextEncoder().encode(lines.join('\n') + '\n') };
}

function pihole(url, method) {
  const p = url.pathname;
  if (p === '/api/auth') return method === 'POST' ? { session: { valid: true, sid: 'mock-sid', validity: 1800 } } : { session: { valid: false } };
  if (url.searchParams.get('sid') !== 'mock-sid') return null;
  if (p === '/api/info/version') return { version: { core: { local: { version: 'v6.1' } } } };
  if (p === '/api/stats/summary') return { queries: { total: 48211, blocked: 7342, percent_blocked: 15.2 }, clients: { active: 14 }, gravity: { domains_being_blocked: 162345 } };
  if (p === '/api/dns/blocking') return { blocking: 'enabled', timer: null };
  if (p === '/api/history') {
    const start = Math.floor(now / 1000) - 86400;
    return { history: Array.from({ length: 144 }, (_, i) => ({ timestamp: start + i * 600, total: 200 + Math.round(180 * Math.sin(i / 12) ** 2), blocked: 30 + (i % 7) * 4 })) };
  }
  if (p === '/api/stats/top_domains') return { domains: ['ads.example.net', 'tracker.example.com', 'telemetry.example.org', 'pixel.example.io'].map((domain, i) => ({ domain, count: 900 - i * 170 })) };
  if (p === '/api/stats/top_clients') return { clients: [['living-room-tv', '192.168.1.41'], ['phone', '192.168.1.52'], ['', '192.168.1.60'], ['laptop', '192.168.1.33']].map(([name, ip], i) => ({ name, ip, count: 12000 - i * 2500 })) };
  return { ok: true };
}

function tmdb(url) {
  if (url.searchParams.get('api_key') !== 'mock') return null;
  const p = url.pathname;
  const movie = p.includes('movie');
  const offset = p.includes('popular') ? 3 : p.includes('upcoming') ? 6 : 0;
  if (/^\/(movie|tv)\/\d+$/.test(p)) return { poster_path: null };
  const uk = ['U', 'PG', '12A', '15', '18'];
  const us = ['G', 'PG', 'PG-13', 'R', 'R'];
  const rated = p.match(/^\/movie\/(\d+)\/release_dates$/);
  if (rated) {
    const n = Number(rated[1]) % 5;
    return { results: [
      { iso_3166_1: 'GB', release_dates: [{ certification: uk[n], type: 3 }] },
      { iso_3166_1: 'US', release_dates: [{ certification: us[n], type: 3 }] },
    ] };
  }
  const ext = p.match(/^\/tv\/(\d+)\/external_ids$/);
  if (ext) return { tvdb_id: 5000 + (Number(ext[1]) % 8) };
  const tvRated = p.match(/^\/tv\/(\d+)\/content_ratings$/);
  if (tvRated) {
    const n = Number(tvRated[1]) % 3;
    return { results: [{ iso_3166_1: 'GB', rating: ['12', '15', 'PG'][n] }, { iso_3166_1: 'US', rating: ['TV-14', 'TV-MA', 'TV-PG'][n] }] };
  }
  // Two of each list are already in the mock Radarr library, to show filtering.
  const ids = movie ? [1000, 1001] : [];
  return {
    results: Array.from({ length: 12 }, (_, i) => ({
      id: i < 2 && movie ? ids[i] : 7000 + offset * 10 + i,
      title: movie ? `${['Silver', 'Hollow', 'Bright', 'Far'][i % 4]} ${['Coast', 'Signal', 'River', 'Hours'][(i + offset) % 4]} ${i + 1}` : undefined,
      name: movie ? undefined : `${['Open', 'Night', 'Glass'][i % 3]} ${['Season', 'Line', 'House'][(i + offset) % 3]} ${i + 1}`,
      release_date: '2026-12-1' + (i % 9),
      first_air_date: '2026-10-0' + (i % 9 + 1),
      poster_path: null,
      vote_average: 6.5,
    })),
  };
}

function trakt(url, headers) {
  if (headers['trakt-api-key'] !== 'mock') return null;
  const movie = url.pathname.startsWith('/movies');
  return Array.from({ length: 10 }, (_, i) => ({
    list_count: 900 - i * 50,
    [movie ? 'movie' : 'show']: {
      title: `${movie ? 'Awaited Film' : 'Awaited Show'} ${i + 1}`,
      year: 2027,
      released: movie ? '2027-0' + (i % 9 + 1) + '-01' : undefined,
      ids: { tmdb: 8000 + i, tvdb: movie ? undefined : 9100 + i },
    },
  }));
}

function tvmaze(url) {
  if (url.pathname !== '/schedule') return undefined;
  return Array.from({ length: 10 }, (_, i) => ({
    airtime: `${18 + (i % 5)}:${i % 2 ? '30' : '00'}`,
    season: 1 + (i % 3),
    number: 2 + i,
    show: { id: 300 + i, name: `${['Evening', 'Late', 'Prime'][i % 3]} ${['Report', 'Mysteries', 'Kitchen', 'Courtroom'][i % 4]} ${i + 1}`, externals: { thetvdb: i === 0 ? 5000 : 6000 + i }, image: null, rating: { average: 7 } },
  }));
}

function anilist() {
  return { data: { Page: { media: Array.from({ length: 10 }, (_, i) => ({
    format: i === 4 ? 'MOVIE' : 'TV', seasonYear: 2026, averageScore: 70 + i,
    title: { english: i % 3 ? `Starlit Academy ${i + 1}` : null, romaji: `Hoshi no Gakuen ${i + 1}` },
    coverImage: { large: null }, nextAiringEpisode: i % 2 ? { episode: 5 + i } : null,
  })) } } };
}

function seerr(url) {
  const p = url.pathname.replace(/^\/api\/v1/, '');
  if (p === '/status') return { version: '2.1.0' };
  const proxied = url.pathname.match(/^\/imageproxy\/tmdb\/t\/p\/\w+\/mock-(\d+)\.png$/);
  if (proxied) return poster(Number(proxied[1]) + 80);
  if (p === '/auth/me') return { id: 1, displayName: 'Admin' };
  if (p.startsWith('/discover')) {
    const type = p.includes('/tv') ? 'tv' : p.includes('movies') ? 'movie' : null;
    return { results: Array.from({ length: 12 }, (_, i) => seerrMedia(i + (p.includes('upcoming') ? 5 : 0), type || (i % 2 ? 'tv' : 'movie'))) };
  }
  if (p === '/search') return { results: Array.from({ length: 8 }, (_, i) => seerrMedia(i, i % 2 ? 'tv' : 'movie')) };
  const detail = p.match(/^\/(movie|tv)\/(\d+)$/);
  if (detail) {
    const m = seerrMedia(Number(detail[2]) - 9000, detail[1]);
    return { ...m, id: Number(detail[2]), genres: [{ name: 'Drama' }], runtime: 104, tagline: 'Invented for previews.', externalIds: { tvdbId: 5000 + (Number(detail[2]) % 8) }, releases: { results: [{ iso_3166_1: 'GB', release_dates: [{ certification: '12A', type: 3 }] }, { iso_3166_1: 'US', release_dates: [{ certification: 'PG-13', type: 3 }] }] }, contentRatings: { results: [{ iso_3166_1: 'GB', rating: '15' }, { iso_3166_1: 'US', rating: 'TV-MA' }] }, seasons: detail[1] === 'tv' ? [0, 1, 2, 3].map((n) => ({ seasonNumber: n, name: n ? `Season ${n}` : 'Specials', episodeCount: 8 })) : undefined };
  }
  if (p === '/request') {
    return {
      results: Array.from({ length: 5 }, (_, i) => ({
        id: 40 + i, status: i < 3 ? 1 : 2, type: i % 2 ? 'tv' : 'movie', createdAt: iso(-i), requestedBy: { displayName: ['Sam', 'Alex', 'Robin'][i % 3] },
        seasons: i % 2 ? [{ seasonNumber: 1 }] : [], media: { tmdbId: 9000 + i, mediaType: i % 2 ? 'tv' : 'movie', status: 2 },
      })),
    };
  }
  if (p === '/request/count') return { pending: 3, approved: 2, processing: 1, available: 12, total: 18 };
  if (p === '/issue') return { results: [{ id: 3, issueType: 2, status: 1, media: { tmdbId: 9001, mediaType: 'movie' }, createdBy: { displayName: 'Alex' }, comments: [{ message: 'Audio is out of sync after 20 minutes.' }], createdAt: iso(-2) }] };
  return { ok: true };
}

/// One request against the fake servers. `headers` uses lower-case names.
/// Returns { status, contentType, body: Uint8Array }.
export function handle(method, target, headers = {}, rpc = null) {
  const url = new URL(target, 'http://localhost');
  let body;
  if (url.pathname.startsWith('/sabnzbd/api')) body = sabnzbd(url);
  else if (url.pathname.startsWith('/tvmaze/')) {
    url.pathname = url.pathname.slice(7);
    body = tvmaze(url);
  } else if (url.pathname.startsWith('/anilist')) {
    body = anilist();
  } else if (url.pathname.startsWith('/tmdb/3/')) {
    url.pathname = url.pathname.slice(7);
    body = tmdb(url);
  } else if (url.pathname.startsWith('/trakt/')) {
    url.pathname = url.pathname.slice(6);
    body = trakt(url, headers);
  } else if (url.pathname.startsWith('/pihole/')) {
    url.pathname = url.pathname.slice(7);
    body = pihole(url, method);
  }
  else if (url.pathname.startsWith('/nzbget/jsonrpc')) {
    // The real server needs the login; the browser demo sends none, so only a wrong one is refused.
    const auth = headers.authorization;
    body = auth && auth !== `Basic ${btoa('nzbget:mock')}` ? null : nzbget(rpc);
  }
  else if (url.pathname.startsWith('/qbittorrent/')) {
    url.pathname = url.pathname.slice(12);
    body = qbittorrent(url, method, headers, rpc);
  }
  else if (url.pathname.startsWith('/transmission/')) {
    url.pathname = url.pathname.slice(13);
    body = url.pathname === '/transmission/rpc' && method === 'POST' ? transmission(headers, rpc) : undefined;
  }
  else if (url.pathname.startsWith('/deluge/')) {
    url.pathname = url.pathname.slice(7);
    body = url.pathname === '/json' && method === 'POST' ? deluge(headers, rpc) : undefined;
  }
  else if (url.pathname.startsWith('/adguard/')) {
    url.pathname = url.pathname.slice(8);
    body = adguard(url, method, headers);
  }
  else if (url.pathname.startsWith('/myspeed/')) {
    url.pathname = url.pathname.slice(8);
    body = myspeed(url, method);
  }
  else if (url.pathname.startsWith('/dashdot/')) {
    url.pathname = url.pathname.slice(8);
    body = dashdot(url);
  }
  else if (url.pathname.startsWith('/uptimekuma/')) {
    url.pathname = url.pathname.slice(11);
    body = url.pathname === '/metrics' ? uptimekuma(headers) : undefined;
  }
  else if (url.pathname.startsWith('/prowlarr/')) {
    url.pathname = url.pathname.slice(9);
    body = headers['x-api-key'] === 'mock' ? prowlarr(url) : null;
  }
  else if (url.pathname.startsWith('/bazarr/')) {
    url.pathname = url.pathname.slice(7);
    body = headers['x-api-key'] === 'mock' ? bazarr(url) : null;
  }
  else if (url.pathname.startsWith('/tautulli/')) {
    url.pathname = url.pathname.slice(9);
    body = url.searchParams.get('apikey') === 'mock' ? tautulli(url) : null;
  }
  else if (url.pathname.startsWith('/radarr/')) {
    url.pathname = url.pathname.slice(7);
    body = headers['x-api-key'] === 'mock' ? arrRoutes('radarr', url) : null;
  } else if (url.pathname.startsWith('/sonarr/')) {
    url.pathname = url.pathname.slice(7);
    body = headers['x-api-key'] === 'mock' ? arrRoutes('sonarr', url) : null;
  } else if (url.pathname.startsWith('/api/v1/') || url.pathname.startsWith('/imageproxy/')) body = seerr(url);
  if (body === null) return { status: 401, contentType: 'text/plain', body: new Uint8Array(0) };
  if (body === undefined) return { status: 404, contentType: 'text/plain', body: new Uint8Array(0) };
  if (body && body.__raw) return { status: body.status || 200, contentType: body.contentType, body: body.body, headers: body.headers };
  if (body instanceof Uint8Array) return { status: 200, contentType: 'image/png', body };
  return { status: method === 'POST' ? 201 : 200, contentType: 'application/json', body: new TextEncoder().encode(JSON.stringify(body)) };
}

/// Mock poster for a public image URL whose file name is `mock-<n>.png`.
export function mockPoster(target) {
  const m = /mock-(\d+)\.png$/.exec(target);
  return m ? poster(Number(m[1])) : null;
}

/// The settings file that points every service at the fake servers.
export function mockSettings(host, port, https = false) {
  const service = (base) => ({ enabled: true, https, host, port, base_url: base, api_key: 'mock', username: '', password: '' });
  return {
    version: 1,
    sabnzbd: service('/sabnzbd'),
    radarr: service('/radarr'),
    sonarr: service('/sonarr'),
    seerr: service(''),
    pihole: service('/pihole'),
    nzbget: { ...service('/nzbget'), api_key: '', username: 'nzbget', password: 'mock' },
    qbittorrent: { ...service('/qbittorrent'), api_key: '', username: 'admin', password: 'mock' },
    prowlarr: service('/prowlarr'),
    tautulli: service('/tautulli'),
    bazarr: service('/bazarr'),
    transmission: { ...service('/transmission'), api_key: '', username: '', password: '' },
    deluge: { ...service('/deluge'), api_key: '', username: '', password: 'mock' },
    uptimekuma: service('/uptimekuma'),
    dashdot: { ...service('/dashdot'), api_key: '', username: '', password: '' },
    myspeed: { ...service('/myspeed'), api_key: '' },
    adguard: { ...service('/adguard'), api_key: '', username: 'mock', password: 'mock' },
    tmdb_key: 'mock',
    trakt_client_id: 'mock',
    sites_enabled: true,
    sites: [
      { name: 'Router', url: 'http://192.168.1.1/' },
      { name: 'Pi-hole admin', url: 'http://192.168.1.20/admin/' },
    ],
  };
}
