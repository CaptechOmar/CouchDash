// Starts the WebAssembly build of BrewDash and answers its requests from invented data.
import { handle, mockPoster, mockSettings } from './mock-data.mjs';

const HOST = 'demo.invalid';
const status = document.getElementById('status');
const canvas = document.getElementById('canvas');

// Called synchronously from the app (web/brewdash-lib.js).
globalThis.BrewDashMock = {
  request({ method, url, headers = {}, body = null }) {
    if (method === 'PUBLIC') {
      const png = mockPoster(url);
      return png
        ? { status: 200, contentType: 'image/png', body: png }
        : { status: 404, contentType: 'text/plain', body: new Uint8Array(0) };
    }
    const target = new URL(url);
    return handle(method, target.pathname + target.search, headers, body);
  },
};

const module = {
  canvas,
  print: (text) => console.log(text),
  printErr: (text) => console.warn(text),
  preRun: [
    () => {
      module.FS.mkdir('/demo');
      module.FS.writeFile('/demo/settings.json', JSON.stringify(mockSettings(HOST, 80)));
    },
  ],
  onRuntimeInitialized: () => {
    status.classList.add('hidden');
    canvas.focus();
  },
  setStatus: (text) => {
    if (text) status.textContent = text.replace(/\(\d+\/\d+\)/, '').trim() || 'Loading…';
  },
};

const script = document.createElement('script');
script.src = 'brewdash.js';
script.onload = () =>
  globalThis.BrewDash(module).catch((error) => {
    status.textContent = `The demo could not start: ${error}`;
  });
script.onerror = () => (status.textContent = 'The demo files are missing.');
document.body.append(script);

// On-screen remote: sends the same key events a keyboard would.
const codes = { ArrowUp: 38, ArrowDown: 40, ArrowLeft: 37, ArrowRight: 39, Enter: 13, Escape: 27, Tab: 9, PageUp: 33, PageDown: 34 };
const send = (type, key) => {
  const event = new KeyboardEvent(type, { key, code: key, bubbles: true, cancelable: true });
  for (const name of ['keyCode', 'which']) Object.defineProperty(event, name, { get: () => codes[key] });
  window.dispatchEvent(event);
};
for (const button of document.querySelectorAll('.remote button')) {
  const key = button.dataset.key;
  button.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    button.classList.add('down-now');
    send('keydown', key);
  });
  const up = () => {
    if (!button.classList.contains('down-now')) return;
    button.classList.remove('down-now');
    send('keyup', key);
  };
  button.addEventListener('pointerup', up);
  button.addEventListener('pointerleave', up);
}
