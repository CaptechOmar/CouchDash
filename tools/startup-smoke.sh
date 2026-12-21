#!/bin/sh
# Starts CouchDash the way webOS does and checks that it keeps running:
# - launch data as a JSON object in the first argument,
# - no settings override, and a home folder the app cannot write to.
# Run on Linux/WSL with xvfb:  sh tools/startup-smoke.sh <binary>
set -eu
ROOT=$(dirname "$(dirname "$(realpath "$0")")")
BIN=${1:?binary}
WORK=$(mktemp -d)
trap 'chmod -R u+w "$WORK"; rm -rf "$WORK"' EXIT
mkdir -p "$WORK/home"
chmod a-w "$WORK/home"
unset BREWDASH_SETTINGS XDG_CONFIG_HOME
export HOME="$WORK/home"
export TMPDIR="$WORK"
export LIBGL_ALWAYS_SOFTWARE=1
LOG="$WORK/out.txt"
if ! xvfb-run -a -s '-screen 0 1920x1080x24' "$BIN" \
  '{"@system_native_app":true,"nid":"tv.captechomar.couchdash"}' \
  --assets "$ROOT/assets" --frames 30 >"$LOG" 2>&1; then
  echo "CouchDash exited with an error when started like the TV starts it:"
  cat "$LOG"
  exit 1
fi
grep -q "launch parameters" "$LOG" || { echo "launch data was not recognised"; cat "$LOG"; exit 1; }
echo "Started like the TV does and ran 30 frames."
