// A fake SABnzbd, NZBGet, Radarr, Sonarr and Seerr behind one port, for desktop previews and
// screenshots without real servers. The data lives in mock-data.mjs (shared with the web demo).
//
//   node tools/mock-server.mjs [port]
//   BREWDASH_SETTINGS=/tmp/mock.json cargo run   (settings file printed at start)
//
// All data is invented. Every API key is "mock".
import http from 'node:http';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { handle, mockSettings } from './mock-data.mjs';

const port = Number(process.argv[2] || 7979);

const server = http.createServer((req, res) => {
  const chunks = [];
  req.on('data', (c) => chunks.push(c));
  req.on('end', () => {
    let rpc = null;
    const text = Buffer.concat(chunks).toString();
    try {
      rpc = String(req.headers['content-type'] || '').includes('x-www-form-urlencoded')
        ? Object.fromEntries(new URLSearchParams(text))
        : JSON.parse(text || 'null');
    } catch {}
    const { status, contentType, body, headers } = handle(req.method, req.url, req.headers, rpc);
    if (status >= 400) {
      res.writeHead(status, headers || {}).end();
      return;
    }
    res.writeHead(status, { 'Content-Type': contentType, ...(headers || {}) }).end(body);
  });
});

server.listen(port, '127.0.0.1', () => {
  const file = path.join(os.tmpdir(), 'brewdash-mock-settings.json');
  fs.writeFileSync(file, JSON.stringify(mockSettings('127.0.0.1', port), null, 2));
  console.log(`Mock servers on http://127.0.0.1:${port}\nSettings: BREWDASH_SETTINGS=${file}`);
});
