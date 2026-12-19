// Writes the Homebrew Channel repository files for a built .ipk:
//   manifest.json  one app release (id, version, ipkUrl, ipkHash.sha256, ipkSize)
//   apps.json      the package list to add as a repository in the Homebrew Channel
// Usage: node tools/gen-repo.mjs <ipk> <out-dir> <download-base-url> <icon-url> <source-url>
import fs from 'node:fs/promises';
import path from 'node:path';
import { createHash } from 'node:crypto';

const [ipkPath, outDir, base, iconUri, sourceUrl] = process.argv.slice(2);
if (!ipkPath || !outDir || !base || !iconUri || !sourceUrl) {
  console.error('Usage: node tools/gen-repo.mjs <ipk> <out-dir> <download-base-url> <icon-url> <source-url>');
  process.exit(2);
}
const root = path.resolve(import.meta.dirname, '..');
const info = JSON.parse(await fs.readFile(path.join(root, 'appinfo.json'), 'utf8'));
const bytes = await fs.readFile(ipkPath);
const file = path.basename(ipkPath);
const version = /_(\d+\.\d+\.\d+)_arm\.ipk$/.exec(file)?.[1];
if (!version) throw new Error(`Cannot read the version from ${file}`);
const trim = base.replace(/\/+$/, '');

const manifest = {
  id: info.id,
  version,
  type: info.type,
  title: info.title,
  appDescription: info.appDescription,
  iconUri,
  sourceUrl,
  rootRequired: false,
  ipkUrl: `${trim}/${file}`,
  ipkHash: { sha256: createHash('sha256').update(bytes).digest('hex') },
  ipkSize: bytes.length,
};
const apps = {
  paging: { page: 1, count: 1, itemsTotal: 1, prevUrl: null, nextUrl: null },
  packages: [
    {
      id: info.id,
      title: info.title,
      iconUri,
      manifestUrl: `${trim}/manifest.json`,
      manifest,
      pool: 'main',
      category: 'utility',
      shortDescription: 'Home server dashboard for your TV',
      requirements: { webosRelease: '>=4.0' },
    },
  ],
};
await fs.mkdir(outDir, { recursive: true });
await fs.writeFile(path.join(outDir, 'manifest.json'), `${JSON.stringify(manifest, null, 2)}\n`);
await fs.writeFile(path.join(outDir, 'apps.json'), `${JSON.stringify(apps, null, 2)}\n`);
console.log(`Repository files for ${info.id} ${version} written to ${outDir}`);
