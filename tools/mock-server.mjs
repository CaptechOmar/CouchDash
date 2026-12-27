// A fake SABnzbd, Radarr, Sonarr and Seerr behind one port, for desktop previews and
// screenshots without real servers.
//
//   node tools/mock-server.mjs [port]
//   BREWDASH_SETTINGS=/tmp/mock.json cargo run   (settings file printed at start)
//
// All data is invented. Every API key is "mock".
import http from 'node:http';
import zlib from 'node:zlib';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const port = Number(process.argv[2] || 7979);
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
const chunk = (type, data) => {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type), data]);
  const sum = Buffer.alloc(4);
  sum.writeUInt32BE(crc(body));
  return Buffer.concat([len, body, sum]);
};
function poster(seed, wide = false) {
  const w = wide ? 520 : 200;
  const h = wide ? 293 : 300;
  const hue = (seed * 67) % 360;
  const rgb = (l) => {
    const a = 0.5 * Math.min(l, 1 - l);
    const f = (n) => {
      const k = (n + hue / 30) % 12;
      return Math.round(255 * (l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1))));
    };
    return [f(0), f(8), f(4)];
  };
  const raw = Buffer.alloc((w * 3 + 1) * h);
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
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', zlib.deflateSync(raw)),
    chunk('IEND', Buffer.alloc(0)),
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
  overview: 'Invented for previews. A longer description follows so the featured card has several lines to show: one night, one crew, and a plan that never survives the first hour of the journey.',
  posterPath: `/mock-${i}.png`,
  backdropPath: `/mock-${i}.png`,
  voteAverage: 7.1,
  mediaInfo: i % 3 === 0 ? { status: i === 0 ? 3 : 5 } : undefined,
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
  const proxied = url.pathname.match(/^\/imageproxy\/tmdb\/t\/p\/(\w+)\/mock-(\d+)\.png$/);
  if (proxied) return poster(Number(proxied[2]) + 80, proxied[1] === 'w780');
  if (p === '/auth/me') return { id: 1, displayName: 'Admin' };
  if (p === '/discover/watchlist') return { page: 1, totalPages: 1, results: [{ tmdbId: 9001, mediaType: 'tv' }] };
  const rated = p.match(/^\/(movie\/\d+\/ratingscombined|tv\/\d+\/ratings)$/);
  if (rated) return { rt: { criticsScore: 94, audienceScore: 88 }, criticsScore: 94, audienceScore: 88 };
  if (p.startsWith('/discover')) {
    const type = p.includes('/tv') ? 'tv' : p.includes('movies') ? 'movie' : null;
    return { results: Array.from({ length: 12 }, (_, i) => seerrMedia(i + (p.includes('upcoming') ? 5 : 0), type || (i % 2 ? 'tv' : 'movie'))) };
  }
  if (p === '/search') return { results: Array.from({ length: 8 }, (_, i) => seerrMedia(i, i % 2 ? 'tv' : 'movie')) };
  const service = p.match(/^\/service\/(radarr|sonarr)(\/\d+)?$/);
  if (service && !service[2]) return [{ id: 1, name: 'Main', isDefault: true, is4k: false, activeProfileId: 4, activeDirectory: '/media' }];
  if (service) return { profiles: [{ id: 4, name: 'HD - 720p/1080p' }, { id: 6, name: 'Ultra-HD' }, { id: 7, name: 'Any' }], rootFolders: [{ id: 1, path: '/media' }] };
  if (/^\/collection\/\d+$/.test(p)) return { parts: Array.from({ length: 4 }, (_, i) => seerrMedia(i + 2, 'movie')) };
  const related = p.match(/^\/(movie|tv)\/\d+\/(recommendations|similar)$/);
  if (related) return { results: Array.from({ length: 10 }, (_, i) => seerrMedia(i + 3, related[1])) };
  if (/^\/person\/\d+$/.test(p)) return { id: 700, name: 'Alex Rivera', birthday: '1968-10-12', placeOfBirth: 'Harbor City, Example State, Atlantis', alsoKnownAs: ['A. Rivera', 'Alejandro Rivera', 'Lex River'], profilePath: '/mock-20.png', biography: 'Alex Rivera is an invented performer who exists only in the preview server. '.repeat(9) };
  if (/^\/person\/\d+\/combined_credits$/.test(p)) return { cast: Array.from({ length: 12 }, (_, i) => ({ ...seerrMedia(i, i % 3 ? 'movie' : 'tv'), mediaType: i % 3 ? 'movie' : 'tv', popularity: 50 - i })) };
  const detail = p.match(/^\/(movie|tv)\/(\d+)$/);
  if (detail) {
    const m = seerrMedia(Number(detail[2]) - 9000, detail[1]);
    return { ...m, id: Number(detail[2]), mediaInfo: Number(detail[2]) === 9000 ? { status: 3, requests: [{ status: 2, requestedBy: { displayName: 'Sam' } }, { status: 2, requestedBy: { displayName: 'Alex' } }, { status: 2, requestedBy: { displayName: 'Robin' } }] } : m.mediaInfo, genres: [{ name: 'Sci-Fi' }, { name: 'Drama' }], runtime: 166, episodeRunTime: [48], tagline: 'Invented for previews.', collection: detail[1] === 'movie' ? { id: 7, name: 'Harbor Collection' } : undefined, status: 'Released', revenue: 92400000, budget: 200000000, originalLanguage: 'en', spokenLanguages: [{ iso_639_1: 'en', englishName: 'English' }], productionCountries: [{ iso_3166_1: 'US', name: 'United States' }, { iso_3166_1: 'IS', name: 'Iceland' }], productionCompanies: [{ name: 'Example Pictures' }, { name: 'Sample Studios' }], networks: detail[1] === 'tv' ? [{ name: 'Example Network' }] : undefined, createdBy: detail[1] === 'tv' ? [{ name: 'Jo Writer' }] : undefined, keywords: ['space', 'desert', 'sequel', 'political conspiracy', 'based on novel or book'].map((name, id) => ({ id, name })), credits: { cast: ['Alex Rivera', 'Sam Okafor', 'Robin Lee', 'Kim Novak', 'Pat Doe', 'Lee Chan'].map((name, i) => ({ id: 700 + i, name, character: `Role ${i + 1}`, profilePath: `/mock-${i + 20}.png` })), crew: [{ name: 'Dana Director', job: 'Director' }, { name: 'Dana Director', job: 'Screenplay' }, { name: 'Brian Writer', job: 'Screenplay' }, { name: 'Joe Editor', job: 'Editor' }, { name: 'Tanya Producer', job: 'Producer' }] }, externalIds: { tvdbId: 5000 + (Number(detail[2]) % 8) }, releases: { results: [{ iso_3166_1: 'GB', release_dates: [{ certification: '12A', type: 3 }] }, { iso_3166_1: 'US', release_dates: [{ certification: 'PG-13', type: 3 }] }] }, contentRatings: { results: [{ iso_3166_1: 'GB', rating: '15' }, { iso_3166_1: 'US', rating: 'TV-MA' }] }, seasons: detail[1] === 'tv' ? [0, 1, 2, 3].map((n) => ({ seasonNumber: n, name: n ? `Season ${n}` : 'Specials', episodeCount: 8 })) : undefined };
  }
  if (p === '/settings/discover') return [4, 1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12].map((type, order) => ({ id: type, type, enabled: type !== 3, order }));
  if (p === '/genres/movie' || p === '/genres/tv') return ['Action', 'Adventure', 'Animation', 'Comedy', 'Crime', 'Drama'].map((name, i) => ({ id: 10 + i, name }));
  if (p === '/media') return { results: Array.from({ length: 6 }, (_, i) => ({ tmdbId: 9000 + i, mediaType: i % 2 ? 'tv' : 'movie', status: 5 })) };
  if (p === '/discover/genreslider/movie' || p === '/discover/genreslider/tv') return ['Action', 'Adventure', 'Animation', 'Comedy', 'Crime', 'Drama'].map((name, i) => ({ id: 10 + i, name, backdrops: [`/mock-${i + 1}.png`] }));
  if (p.startsWith('/discover/movies/genre/') || p.startsWith('/discover/movies/studio/') || p.startsWith('/discover/tv/genre/') || p.startsWith('/discover/tv/network/')) return { results: Array.from({ length: 12 }, (_, i) => seerrMedia(i, p.includes('/tv/') ? 'tv' : 'movie')), studio: { logoPath: '/mock-3.png' }, network: { logoPath: '/mock-4.png' } };
  if (p === '/request') {
    return {
      results: Array.from({ length: 5 }, (_, i) => ({
        id: 40 + i, status: [2, 2, 1, 3, 2][i], type: i % 2 ? 'tv' : 'movie', createdAt: iso(-i), requestedBy: { displayName: ['Sam', 'Alex', 'Robin'][i % 3] },
        seasons: i % 2 ? [{ seasonNumber: 1 }] : [], media: { tmdbId: 9000 + i, mediaType: i % 2 ? 'tv' : 'movie', status: [5, 3, 2, 2, 4][i], downloadStatus: i === 1 ? [{ size: 4000, sizeLeft: 1000 }] : [] },
      })),
    };
  }
  if (p === '/request/count') return { pending: 3, approved: 2, processing: 1, available: 12, total: 18 };
  if (p === '/issue') return { results: [{ id: 3, issueType: 2, status: 1, media: { tmdbId: 9001, mediaType: 'movie' }, createdBy: { displayName: 'Alex' }, comments: [{ message: 'Audio is out of sync after 20 minutes.' }], createdAt: iso(-2) }] };
  return { ok: true };
}


// AdGuard Home: basic auth with any username and password.
function adguard(url, method, headers) {
  if (!String(headers.authorization || '').startsWith('Basic ')) return null;
  const p = url.pathname;
  if (p === '/control/status') return { running: true, protection_enabled: true, protection_disabled_duration: 0, version: 'v0.107.52', dns_port: 53 };
  if (p === '/control/stats') {
    const hours = Array.from({ length: 24 }, (_, i) => Math.round(900 + 700 * Math.sin(i / 3.5) ** 2 + (i % 5) * 60));
    return {
      time_units: 'hours',
      num_dns_queries: hours.reduce((a, b) => a + b, 0),
      num_blocked_filtering: Math.round(hours.reduce((a, b) => a + b, 0) * 0.23),
      avg_processing_time: 0.0124,
      dns_queries: hours,
      blocked_filtering: hours.map((h) => Math.round(h * 0.23)),
      top_queried_domains: [{ 'api.example.com': 1820 }, { 'cdn.example.net': 1304 }, { 'time.example.org': 902 }],
      top_blocked_domains: [{ 'ads.tracker.example': 960 }, { 'telemetry.example.com': 611 }, { 'metrics.example.net': 402 }, { 'events.example.org': 250 }],
      top_clients: [{ '192.168.1.40': 5210 }, { '192.168.1.52': 3340 }, { '192.168.1.77': 1210 }, { '192.168.1.20': 640 }],
      top_upstreams_responses: [{ '192.0.2.53:53': 5100 }, { '198.51.100.53:53': 3200 }, { '203.0.113.53:53': 900 }],
      top_upstreams_avg_time: [{ '192.0.2.53:53': 0.204 }, { '198.51.100.53:53': 0.158 }, { '203.0.113.53:53': 0.09 }],
      num_replaced_safebrowsing: 0,
      num_replaced_parental: 11,
      num_replaced_safesearch: 3,
      replaced_safebrowsing: hours.map(() => 0),
      replaced_parental: hours.map((h, i) => (i % 7 === 0 ? 2 : 0)),
    };
  }
  if (p === '/control/protection' && method === 'POST') return {};
  return undefined;
}

// MySpeed: no password set in the mock.
function myspeed(url, method) {
  const p = url.pathname;
  if (p === '/api/info/version') return { local: '1.0.9', remote: '1.0.9' };
  if (p === '/api/speedtests/status') return { paused: false, running: false };
  if (p === '/api/speedtests' && method === 'GET') {
    const hours = Number(url.searchParams.get('hours') || 24);
    return Array.from({ length: hours }, (_, i) => ({
      id: 100 - i,
      ping: 11 + (i % 4),
      jitter: 1.2,
      download: Math.round((410 + 45 * Math.sin(i / 2.2)) * 100) / 100,
      upload: Math.round((88 + 9 * Math.cos(i / 3)) * 100) / 100,
      time: 8 + (i % 5) * 3,
      type: i % 29 === 3 ? 'custom' : 'auto',
      ...(i === 6 ? { error: 'Timeout', download: 0, upload: 0 } : {}),
      created: new Date(Date.now() - (i * 3600e3 + 600e3)).toISOString(),
    }));
  }
  if (method === 'POST') return { message: 'ok' };
  return undefined;
}

// dashdot: current readings only.
function dashdot(url) {
  const p = url.pathname;
  const wave = (a, b) => a + b * Math.sin(Date.now() / 4000);
  if (p === '/info') {
    return {
      os: { distro: 'Ubuntu', release: '24.04', platform: 'linux', arch: 'x64', dash_version: '6.3.4', uptime: 7 * 86400 + 8 * 3600 + 1500 },
      cpu: { brand: 'Intel', model: 'Core i5-10500', cores: 6, threads: 12 },
      ram: { size: 16e9, layout: [{ brand: 'Corsair', type: 'DDR4', frequency: 2666 }] },
      network: { type: 'Wired', interfaceSpeed: 1000, speedUp: 4_800_000, speedDown: 35_200_000 },
      storage: [
        { size: 4e12, disks: [{ device: 'sda', brand: 'WDC WD40EFRX', type: 'HD' }] },
        { size: 8e12, disks: [{ device: 'sdb', brand: 'Seagate IronWolf', type: 'HD' }] },
        { size: 5e11, disks: [{ device: 'nvme0n1', brand: 'Samsung 970 EVO', type: 'NVMe' }] },
      ],
      network: { interfaceSpeed: 1000 },
    };
  }
  if (p === '/load/cpu') return [0, 1, 2, 3, 4, 5].map((core) => ({ core, load: Math.max(2, wave(24, 18) + core * 3), temp: 44 + core }));
  if (p === '/load/ram') return wave(6.2e9, 0.4e9);
  if (p === '/load/storage') return [2.6e12, 5.1e12, 3.3e11];
  if (p === '/load/network') return { up: Math.max(0, wave(1.2e6, 1e6)), down: Math.max(0, wave(14e6, 11e6)) };
  return undefined;
}

// qBittorrent: form login that sets a SID cookie, plain-text answers for a few calls.
function qbittorrent(url, method, headers) {
  const p = url.pathname;
  if (p === '/api/v2/auth/login') return { __raw: 'Ok.', headers: { 'Set-Cookie': 'SID=mock; HttpOnly; path=/' } };
  if (!String(headers.cookie || '').includes('SID=mock')) return { __raw: 'Forbidden', status: 403 };
  if (p === '/api/v2/app/version') return { __raw: 'v5.0.2' };
  if (p === '/api/v2/transfer/speedLimitsMode') return { __raw: '0' };
  if (p === '/api/v2/sync/maindata') return { server_state: { alltime_dl: 18.2e12, alltime_ul: 31.5e12, global_ratio: '1.73', free_space_on_disk: 640e9 } };
  if (p === '/api/v2/transfer/info') return { dl_info_speed: 18_400_000, up_info_speed: 2_300_000, dl_info_data: 912e9, up_info_data: 1.4e12, connection_status: 'connected' };
  if (p === '/api/v2/torrents/info') {
    const t = (hash, name, state, progress, dl, up, size, eta, category, ratio, seeds, peers) => ({ hash, name, state, progress, dlspeed: dl, upspeed: up, size, total_size: size, eta, category, ratio, num_seeds: seeds, num_leechs: peers, tags: '', tracker: 'udp://tracker.example.org:6969/announce', save_path: '/data', content_path: '/data/' + name, downloaded: Math.round(size * progress), uploaded: Math.round(size * ratio) });
    return [
      t('a1', 'Example.Linux.Distro.24.04.iso', 'downloading', 0.62, 12_400_000, 300_000, 5.8e9, 410, 'iso', 0.12, 38, 6),
      t('a2', 'Open.Movie.Project.2160p.mkv', 'downloading', 0.18, 6_000_000, 120_000, 23e9, 2900, 'movies', 0.01, 14, 3),
      t('a3', 'Public.Domain.Audiobook.Collection', 'stalledDL', 0.91, 0, 0, 1.2e9, 8640000, 'audio', 0.0, 0, 0),
      t('a4', 'Conference.Talks.2025.1080p', 'stalledUP', 1, 0, 1_900_000, 9.4e9, 8640000, 'video', 2.31, 22, 1),
      t('a5', 'Sample.Dataset.Archive.tar.zst', 'stoppedUP', 1, 0, 0, 3.1e9, 8640000, '', 1.05, 0, 0),
    ];
  }
  if (p === '/api/v2/torrents/properties') return { pieces_have: 365, pieces_num: 1025, piece_size: 1048576, dl_speed_avg: 2_910_000, up_speed_avg: 1000, addition_date: 1_766_000_000, completion_date: -1 };
  if (p === '/api/v2/torrents/files') {
    const f = (index, name, size, progress, priority) => ({ index, name, size, progress, priority });
    return [
      f(0, 'Example.Movie.2026/Example.Movie.2026.1080p.mkv', 1.8e9, 0.4, 1),
      f(1, 'Example.Movie.2026/Subs/English.srt', 76e3, 1, 1),
      f(2, 'Example.Movie.2026/Subs/French.srt', 86e3, 1, 0),
      f(3, 'Example.Movie.2026/poster.jpg', 120e3, 1, 1),
    ];
  }
  if (method === 'POST') return { __raw: '' };
  return undefined;
}

const server = http.createServer((req, res) => {
  const url = new URL(req.url, 'http://localhost');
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
    body = trakt(url, req.headers);
  } else if (url.pathname.startsWith('/pihole/')) {
    url.pathname = url.pathname.slice(7);
    body = pihole(url, req.method);
  }
  else if (url.pathname.startsWith('/adguard/')) {
    url.pathname = url.pathname.slice(8);
    body = adguard(url, req.method, req.headers);
  } else if (url.pathname.startsWith('/myspeed/')) {
    url.pathname = url.pathname.slice(8);
    body = myspeed(url, req.method);
  } else if (url.pathname.startsWith('/dashdot/')) {
    url.pathname = url.pathname.slice(8);
    body = dashdot(url);
  } else if (url.pathname.startsWith('/qbittorrent/')) {
    url.pathname = url.pathname.slice(12);
    body = qbittorrent(url, req.method, req.headers);
  } else if (url.pathname.startsWith('/radarr/')) {
    url.pathname = url.pathname.slice(7);
    body = req.headers['x-api-key'] === 'mock' ? arrRoutes('radarr', url) : null;
  } else if (url.pathname.startsWith('/sonarr/')) {
    url.pathname = url.pathname.slice(7);
    body = req.headers['x-api-key'] === 'mock' ? arrRoutes('sonarr', url) : null;
  } else if (url.pathname.startsWith('/api/v1/') || url.pathname.startsWith('/imageproxy/')) body = seerr(url);
  if (body === null) {
    res.writeHead(401).end();
    return;
  }
  if (body === undefined) {
    res.writeHead(404).end();
    return;
  }
  if (body && body.__raw !== undefined) {
    res.writeHead(body.status ?? 200, { 'Content-Type': 'text/plain', ...body.headers }).end(body.__raw);
    return;
  }
  if (Buffer.isBuffer(body)) {
    res.writeHead(200, { 'Content-Type': 'image/png' }).end(body);
    return;
  }
  res.writeHead(req.method === 'POST' ? 201 : 200, { 'Content-Type': 'application/json' }).end(JSON.stringify(body));
});

server.listen(port, '127.0.0.1', () => {
  const service = (base) => ({ enabled: true, https: false, host: '127.0.0.1', port, base_url: base, api_key: 'mock', username: '', password: '' });
  const settings = {
    version: 1,
    sabnzbd: service('/sabnzbd'),
    radarr: service('/radarr'),
    sonarr: service('/sonarr'),
    seerr: service(''),
    pihole: service('/pihole'),
    tmdb_key: 'mock',
    trakt_client_id: 'mock',
    sites: [
      { name: 'Router', url: 'http://192.168.1.1/' },
      { name: 'Pi-hole admin', url: 'http://192.168.1.20/admin/' },
    ],
  };
  const file = path.join(os.tmpdir(), 'brewdash-mock-settings.json');
  // The newer services stay off here so the side menu keeps its original order; the "extra"
  // file turns them on for the screenshots of their own screens.
  const extra = {
    adguard: { ...service('/adguard'), api_key: '', username: 'mock', password: 'mock' },
    myspeed: { ...service('/myspeed'), api_key: '' },
    dashdot: { ...service('/dashdot'), api_key: '' },
    qbittorrent: { ...service('/qbittorrent'), api_key: '', username: 'mock', password: 'mock' },
  };
  fs.writeFileSync(file, JSON.stringify({ ...settings, ...Object.fromEntries(Object.entries(extra).map(([k, v]) => [k, { ...v, enabled: false }])) }, null, 2));
  fs.writeFileSync(path.join(os.tmpdir(), 'brewdash-mock-settings-extra.json'), JSON.stringify({ ...settings, ...extra }, null, 2));
  console.log(`Mock servers on http://127.0.0.1:${port}\nSettings: BREWDASH_SETTINGS=${file}`);
});
