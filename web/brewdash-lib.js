// Emscripten JS library for the browser demo: answers the app's HTTP requests from the
// invented data in mock-data.mjs (loaded by the page as globalThis.BrewDashMock).
addToLibrary({
  brewdash_mock__deps: ['malloc', '$UTF8ToString'],
  brewdash_mock: function (ptr, len, outLen) {
    let status = 599;
    let type = 'text/plain';
    let body = new Uint8Array(0);
    try {
      const req = JSON.parse(UTF8ToString(ptr, len));
      const res = globalThis.BrewDashMock.request(req);
      status = res.status;
      type = res.contentType;
      body = res.body;
    } catch (e) {
      console.error('BrewDash demo:', e);
    }
    const typeBytes = new TextEncoder().encode(type);
    const n = 8 + typeBytes.length + body.length;
    const out = _malloc(n);
    const view = new DataView(HEAPU8.buffer, out, 8);
    view.setUint32(0, status, true);
    view.setUint32(4, typeBytes.length, true);
    HEAPU8.set(typeBytes, out + 8);
    HEAPU8.set(body, out + 8 + typeBytes.length);
    HEAPU32[outLen >> 2] = n;
    return out;
  },
});
