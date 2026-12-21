// Stage the ARM binary, SDL-webOS runtime and assets, then build the .ipk with ares-package.
// Adapted from Luma (https://github.com/ecklf/lg-luma, MIT).
import fs from 'node:fs/promises';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { prepareWebosRuntime, verifyWebosSdl } from './webos-runtime.mjs';

const root = path.resolve(import.meta.dirname, '..');
const manifest = JSON.parse(await fs.readFile(path.join(root, 'appinfo.json'), 'utf8'));
// CI beta builds stamp a rising build number so the Homebrew Channel offers each one as an update.
const buildVersion = process.env.BREWDASH_BUILD_VERSION;
if (buildVersion && !/^\d+\.\d+\.\d+$/.test(buildVersion)) {
  throw new Error('BREWDASH_BUILD_VERSION must look like 1.2.3.');
}
const project = JSON.parse(await fs.readFile(path.join(root, 'package.json'), 'utf8'));
const cargo = await fs.readFile(path.join(root, 'Cargo.toml'), 'utf8');
const cargoVersion = /^version\s*=\s*"([^"]+)"/m.exec(cargo)?.[1];
if (
  manifest.version !== project.version ||
  manifest.version !== cargoVersion ||
  manifest.type !== 'native' ||
  manifest.main !== 'brewdash'
) {
  throw new Error('appinfo.json, package.json and Cargo.toml versions must match; main must be brewdash.');
}

function isArmSoftFloatElf(bytes) {
  return (
    bytes.length >= 52 &&
    bytes.subarray(0, 4).toString('hex') === '7f454c46' &&
    bytes[4] === 1 &&
    bytes[5] === 1 &&
    bytes.readUInt16LE(18) === 40 &&
    (bytes.readUInt32LE(36) & 0x400) === 0
  );
}

const targetDir = process.env.CARGO_TARGET_DIR ? path.resolve(process.env.CARGO_TARGET_DIR) : path.join(root, 'target');
const binary = path.join(targetDir, 'armv7-unknown-linux-gnueabi/release/brewdash');
if (!isArmSoftFloatElf(await fs.readFile(binary))) {
  throw new Error('Packaging needs the 32-bit ARM soft-float ELF from tools/build-webos.sh.');
}

const out = path.join(root, '.build');
const stage = path.join(out, 'package');
const dist = path.join(root, 'dist');
await fs.rm(stage, { recursive: true, force: true });
await fs.mkdir(path.join(stage, 'lib'), { recursive: true });
await fs.mkdir(dist, { recursive: true });

await fs.copyFile(binary, path.join(stage, manifest.main));
await fs.chmod(path.join(stage, manifest.main), 0o755);
await fs.cp(path.join(root, 'assets'), path.join(stage, 'assets'), {
  recursive: true,
  filter: (source) => path.basename(source) !== '.DS_Store',
});
for (const icon of [manifest.icon, manifest.largeIcon, manifest.splashBackground]) await fs.access(path.join(stage, icon));
await fs.copyFile(path.join(root, 'LICENSE'), path.join(stage, 'LICENSE'));
await fs.copyFile(path.join(root, 'NOTICE'), path.join(stage, 'NOTICE'));
await fs.cp(path.join(root, 'licenses'), path.join(stage, 'licenses'), { recursive: true });

const runtime = await prepareWebosRuntime();
const sdlName = 'libSDL2-2.0.so.0';
const sdl = await fs.readFile(path.join(runtime, 'lib', sdlName));
verifyWebosSdl(sdl);
await fs.writeFile(path.join(stage, 'lib', sdlName), sdl);
const packaged = { ...manifest, version: buildVersion || manifest.version };
await fs.writeFile(path.join(stage, 'appinfo.json'), `${JSON.stringify(packaged, null, 2)}\n`);

const state = path.join(out, 'cli-state');
await fs.mkdir(state, { recursive: true });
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

const filename = `${manifest.id}_${packaged.version}_arm.ipk`;
const hash = createHash('sha256')
  .update(await fs.readFile(path.join(dist, filename)))
  .digest('hex');
await fs.writeFile(path.join(dist, 'sha256sums'), `${hash}  ${filename}\n`);
console.log(`Ready to install: dist/${filename}\nSHA-256: ${hash}`);
