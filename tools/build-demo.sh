#!/bin/sh
# Builds the browser demo (WebAssembly) into dist/demo/. Needs an activated emsdk
# (emcc on PATH) and: rustup target add wasm32-unknown-emscripten
#
#   sh tools/build-demo.sh
#
# The demo runs the real app against the invented data in tools/mock-data.mjs.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT="$ROOT/dist/demo"
cd "$ROOT"
# A demo must never carry a real key.
unset BREWDASH_TMDB_TOKEN || true
# RUSTFLAGS (set by some CI Rust setups) would replace the link flags below.
unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS || true
export CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_RUSTFLAGS="\
-C link-arg=-sUSE_SDL=2 \
-C link-arg=-sMAX_WEBGL_VERSION=1 \
-C link-arg=-sGL_ENABLE_GET_PROC_ADDRESS=1 \
-C link-arg=-sALLOW_MEMORY_GROWTH=1 \
-C link-arg=-sSTACK_SIZE=4MB \
-C link-arg=-sEXPORTED_FUNCTIONS=_main,_malloc,_free \
-C link-arg=-sEXPORTED_RUNTIME_METHODS=FS \
-C link-arg=-sMODULARIZE=1 \
-C link-arg=-sEXPORT_NAME=BrewDash \
-C link-arg=--js-library=$ROOT/web/brewdash-lib.js \
-C link-arg=--preload-file=$ROOT/assets/fonts@/assets/fonts \
-C link-arg=--preload-file=$ROOT/assets/ui-icons@/assets/ui-icons \
-C link-arg=--preload-file=$ROOT/assets/icons@/assets/icons"
cargo build --release --target wasm32-unknown-emscripten --bin brewdash
rm -rf "$OUT"
mkdir -p "$OUT"
T=target/wasm32-unknown-emscripten/release
cp "$T/brewdash.js" "$T/brewdash.wasm" "$T/deps/brewdash.data" "$OUT/"
cp web/index.html web/demo.css web/demo.js web/_headers "$OUT/"
cp tools/mock-data.mjs "$OUT/"
cp assets/icons/app-mark.png "$OUT/favicon.png"
ls -la "$OUT"
