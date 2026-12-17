// Collects the licences of everything that ships in the TV package: the Rust crates compiled
// into the binary (from `cargo metadata` for the TV target) and the libraries, fonts, icons and
// code listed below. Writes licenses/third-party.json (shown in the app under Settings → About
// → Open-source licences) and licenses/THIRD-PARTY-LICENSES.txt (the same, for people).
//   node tools/third-party-licenses.mjs           regenerate both files
//   node tools/third-party-licenses.mjs --check   fail if they are out of date
// Run it after changing Cargo.lock or adding a font, icon set, library or adapted code.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const target = 'armv7-unknown-linux-gnueabi';
const jsonPath = path.join(root, 'licenses', 'third-party.json');
const textPath = path.join(root, 'licenses', 'THIRD-PARTY-LICENSES.txt');
const LICENSE_FILE = /^(licen[cs]e|copying|notice|unlicense)/i;

// Material that is not a crate dependency. Paths are relative to the repository.
const extra = [
  {
    name: 'BrewDash',
    license: 'Apache-2.0',
    kind: 'This app',
    url: 'https://github.com/sodasoba1/BrewDash',
    files: ['LICENSE', 'NOTICE'],
  },
  {
    name: 'CouchDash',
    license: 'Apache-2.0',
    kind: 'Code',
    url: 'https://github.com/CaptechOmar/CouchDash',
    files: ['LICENSE'],
  },
  {
    name: 'Luma',
    license: 'MIT',
    kind: 'Code',
    url: 'https://github.com/ecklf/lg-luma',
    files: ['licenses/LUMA-MIT.txt'],
  },
  {
    name: 'SDL',
    version: '2.30.12 (webOS build)',
    license: 'Zlib',
    kind: 'Library',
    url: 'https://github.com/webosbrew/SDL-webOS',
    files: ['licenses/SDL2-zlib.txt'],
  },
  {
    name: 'Inter',
    license: 'OFL-1.1',
    kind: 'Font',
    url: 'https://github.com/rsms/inter',
    files: ['assets/fonts/OFL.txt'],
  },
  {
    name: 'Ionicons',
    license: 'MIT',
    kind: 'Icons',
    url: 'https://github.com/ionic-team/ionicons',
    files: ['assets/ui-icons/LICENSE'],
  },
];

// Published crates that carry no licence file. Each entry names where the text really comes
// from; nothing here is written by hand.
const crateFallback = {
  // Apache-2.0 with no file in the package: the standard text, as in this project's LICENSE.
  gl: () => [['LICENSE (standard Apache-2.0 text)', read(path.join(root, 'LICENSE'))]],
  // The MIT notice is the header of the crate's own source file.
  qrcodegen: (dir) => [['src/lib.rs (header)', sourceHeader(path.join(dir, 'src', 'lib.rs'))]],
  // MIT from the rust-sdl2 project (its sdl2 crate carries the file) and Zlib for the SDL headers
  // the crate bundles.
  'sdl2-sys': (dir, packages) => {
    const sdl2 = packages.find((p) => p.name === 'sdl2');
    return [
      ['LICENSE (from the sdl2 crate)', read(path.join(path.dirname(sdl2.manifest_path), 'LICENSE'))],
      ['SDL/LICENSE.txt', read(path.join(dir, 'SDL', 'LICENSE.txt'))],
    ];
  },
};

function read(file) {
  return fs
    .readFileSync(file, 'utf8')
    .replace(/\r\n?/g, '\n')
    .split('\n')
    .map((line) => line.trimEnd())
    .join('\n')
    .trim();
}

function sourceHeader(file) {
  const source = read(file);
  const end = source.indexOf('*/');
  if (!source.startsWith('/*') || end < 0) throw new Error(`no licence header in ${file}`);
  return source
    .slice(2, end)
    .split('\n')
    .map((line) => line.replace(/^\s*\* ?/, ''))
    .join('\n')
    .trim();
}

function crates() {
  const meta = JSON.parse(
    execFileSync(
      'cargo',
      ['metadata', '--locked', '--format-version', '1', '--filter-platform', target, '--features', 'webos'],
      { cwd: root, maxBuffer: 64 << 20 },
    ),
  );
  const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
  const reached = new Set();
  const stack = [meta.resolve.root];
  // Normal dependencies only: build scripts and tests do not end up in the package.
  while (stack.length) {
    for (const dep of nodes.get(stack.pop()).deps) {
      if (dep.dep_kinds.some((k) => k.kind === null) && !reached.has(dep.pkg)) {
        reached.add(dep.pkg);
        stack.push(dep.pkg);
      }
    }
  }
  return meta.packages
    .filter((p) => reached.has(p.id))
    .sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version))
    .map((p) => {
      const dir = path.dirname(p.manifest_path);
      let found = fs
        .readdirSync(dir)
        .filter((name) => LICENSE_FILE.test(name) && fs.statSync(path.join(dir, name)).isFile())
        .sort()
        .map((name) => [name, read(path.join(dir, name))]);
      if (!found.length && crateFallback[p.name]) found = crateFallback[p.name](dir, meta.packages);
      if (!found.length) throw new Error(`${p.name} ${p.version} has no licence file: add it to crateFallback`);
      return {
        name: p.name,
        version: p.version,
        license: p.license ?? 'see text',
        kind: 'Rust crate',
        url: p.repository ?? `https://crates.io/crates/${p.name}`,
        found,
      };
    });
}

const components = [
  ...extra.map((e) => ({ ...e, found: e.files.map((f) => [path.basename(f), read(path.join(root, f))]) })),
  ...crates(),
];

// Identical texts (the Apache-2.0 licence, mostly) are stored once; differences in spacing and
// line wrapping alone do not count.
const texts = [];
const index = new Map();
const out = {
  note: `Generated by tools/third-party-licenses.mjs for the TV build (${target}, feature webos). Do not edit.`,
  texts,
  components: components.map((c) => ({
    name: c.name,
    version: c.version ?? '',
    license: c.license,
    kind: c.kind,
    url: c.url,
    texts: c.found.map(([file, text]) => {
      const key = text.replace(/\s+/g, ' ');
      if (!index.has(key)) {
        index.set(key, texts.length);
        texts.push(text);
      }
      return { file, text: index.get(key) };
    }),
  })),
};

const json = `${JSON.stringify(out, null, 1)}\n`;
const lines = [
  'Third-party licences',
  '',
  'BrewDash for webOS includes the software, fonts and icons below. Each entry lists its licence',
  'and the licence files it comes with; the texts follow the list.',
  '',
];
for (const c of out.components) {
  const refs = c.texts.map((t) => `[${t.text + 1}] ${t.file}`).join(', ');
  lines.push(`${c.name}${c.version ? ` ${c.version}` : ''} (${c.kind}, ${c.license})`, `  ${c.url}`, `  ${refs}`, '');
}
texts.forEach((t, i) => lines.push('-'.repeat(78), `[${i + 1}]`, '', t, ''));
const text = `${lines.join('\n').trimEnd()}\n`;

if (process.argv.includes('--check')) {
  const same = (file, value) => fs.existsSync(file) && fs.readFileSync(file, 'utf8') === value;
  if (!same(jsonPath, json) || !same(textPath, text)) {
    console.error('licenses/ is out of date: run node tools/third-party-licenses.mjs');
    process.exit(1);
  }
  console.log(`third-party licences up to date (${out.components.length} entries)`);
} else {
  fs.writeFileSync(jsonPath, json);
  fs.writeFileSync(textPath, text);
  console.log(`${out.components.length} entries, ${texts.length} distinct texts`);
}
