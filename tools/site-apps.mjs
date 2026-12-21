// Build one small web app per site in "My sites", so each site can sit in the TV's launcher
// and open full screen without the browser's address bar. CouchDash opens a site through its
// app when that app is installed, and in the TV's browser otherwise.
//   node tools/site-apps.mjs <settings.json or sites.json> [outdir]
// The input is CouchDash's settings file (it has a "sites" list) or a plain list of
// {"name", "url"} objects. Output: <outdir>/app.brewdash.site.<slug>_1.0.0_all.ipk
import fs from 'node:fs/promises';
import path from 'node:path';
import { spawnSync } from 'node:child_process';

const root = path.resolve(import.meta.dirname, '..');
const [input, outArg] = process.argv.slice(2);
if (!input) {
  console.error('Usage: node tools/site-apps.mjs <settings.json or sites.json> [outdir]');
  process.exit(2);
}
const data = JSON.parse(await fs.readFile(input, 'utf8'));
const sites = Array.isArray(data) ? data : (data.sites ?? []);
const dist = path.resolve(outArg ?? path.join(root, 'dist', 'sites'));

// Must match site_app_id() in src/core/config.rs.
export function siteAppId(name) {
  const slug = name
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 24)
    .replace(/-+$/, '');
  return `app.brewdash.site.${slug || 'site'}`;
}

const escapeHtml = (s) => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);

await fs.rm(dist, { recursive: true, force: true });
await fs.mkdir(dist, { recursive: true });
const state = path.join(root, '.build', 'cli-state');
await fs.mkdir(state, { recursive: true });
const seen = new Set();
for (const { name = '', url = '' } of sites) {
  let parsed;
  try {
    parsed = new URL(url);
  } catch {
    console.warn(`Skipped "${name}": not an address`);
    continue;
  }
  if (!/^https?:$/.test(parsed.protocol) || parsed.username || parsed.password) {
    console.warn(`Skipped "${name}": only http(s) addresses without login details`);
    continue;
  }
  const id = siteAppId(name);
  if (seen.has(id)) {
    console.warn(`Skipped "${name}": another site already uses ${id}`);
    continue;
  }
  seen.add(id);
  const stage = path.join(root, '.build', 'sites', id);
  await fs.rm(stage, { recursive: true, force: true });
  await fs.mkdir(stage, { recursive: true });
  await fs.copyFile(path.join(root, 'assets/icons/icon.png'), path.join(stage, 'icon.png'));
  await fs.copyFile(path.join(root, 'assets/icons/icon-large.png'), path.join(stage, 'icon-large.png'));
  const manifest = {
    id,
    version: '1.0.0',
    vendor: 'CouchDash',
    type: 'web',
    main: 'index.html',
    title: name.trim() || 'Site',
    icon: 'icon.png',
    largeIcon: 'icon-large.png',
    appDescription: 'A site from CouchDash\'s "My sites".',
    resolution: '1920x1080',
    iconColor: '#14161b',
    bgColor: '#0f1115',
  };
  await fs.writeFile(path.join(stage, 'appinfo.json'), `${JSON.stringify(manifest, null, 2)}\n`);
  await fs.writeFile(
    path.join(stage, 'index.html'),
    `<!doctype html>
<html><head><meta charset="utf-8"><title>${escapeHtml(manifest.title)}</title>
<style>html,body{margin:0;height:100%;background:#0f1115}</style></head>
<body><script>location.replace(${JSON.stringify(parsed.href)});</script></body></html>
`,
  );
  const result = spawnSync(
    process.execPath,
    [
      process.env.ARES_PACKAGE || path.join(root, 'node_modules/@webos-tools/cli/bin/ares-package.js'),
      '--no-minify',
      '--outdir',
      dist,
      stage,
    ],
    { cwd: root, env: { ...process.env, APPDATA: state }, stdio: 'inherit', timeout: 120000 },
  );
  if (result.error) throw result.error;
  if (result.status !== 0) process.exit(result.status ?? 1);
  console.log(`Built ${id} for "${manifest.title}"`);
}
if (seen.size === 0) console.log('No sites to build.');
