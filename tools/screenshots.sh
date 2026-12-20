#!/bin/sh
# Desktop screenshots against the mock servers. Run inside Linux/WSL with xvfb installed:
#   sh tools/screenshots.sh <binary> <output-dir>
set -eu
ROOT=$(dirname "$(dirname "$(realpath "$0")")")
BIN=${1:?binary}
OUT=${2:?output directory}
mkdir -p "$OUT"
node "$ROOT/tools/mock-server.mjs" 7979 > /tmp/brewdash-mock.log &
MOCK=$!
trap 'kill $MOCK' EXIT
sleep 1

export LIBGL_ALWAYS_SOFTWARE=1
export BREWDASH_TMDB_URL=http://127.0.0.1:7979/tmdb/3
export BREWDASH_TRAKT_URL=http://127.0.0.1:7979/trakt
export BREWDASH_TVMAZE_URL=http://127.0.0.1:7979/tvmaze
export BREWDASH_ANILIST_URL=http://127.0.0.1:7979/anilist
# Software GL makes each run slow, so a few run side by side. Each has its own settings file.
JOBS=${BREWDASH_SHOT_JOBS:-3}
PIDS=""
COUNT=0
launch() {
  settings=$1
  name=$2
  keys=$3
  frames=$4
  (
    export BREWDASH_SETTINGS="${TMPDIR:-/tmp}/brewdash-shot-$name.json"
    cp "$settings" "$BREWDASH_SETTINGS"
    xvfb-run -a -s '-screen 0 1920x1080x24' "$BIN" --assets "$ROOT/assets" --frames "$frames" --keys "$keys" --screenshot "$OUT/$name.png" > /dev/null 2>&1 || echo "failed: $name"
    rm -f "$BREWDASH_SETTINGS"
  ) &
  PIDS="$PIDS $!"
  COUNT=$((COUNT + 1))
  if [ $((COUNT % JOBS)) -eq 0 ]; then
    wait $PIDS
    PIDS=""
  fi
  sleep 0.3
}
shot() {
  launch "${TMPDIR:-/tmp}/brewdash-mock-settings.json" "$1" "$2" "${3:-260}"
}
# Like shot, with AdGuard Home, MySpeed, dashdot and qBittorrent switched on (13 side menu entries).
shotx() {
  launch "${TMPDIR:-/tmp}/brewdash-mock-settings-extra.json" "$1" "$2" "${3:-260}"
}
shot dashboard ""
shot dashboard-scrolled "down,down,down,down"
shot sabnzbd "back,down,down,ok,down"
shot sabnzbd-stats "back,down,down,ok,right,right"
shot sabnzbd-options "back,down,down,ok,menu"
shot radarr "back,down,down,down,ok,down"
shot radarr-detail "back,down,down,down,ok,down,ok"
shot radarr-queue "back,down,down,down,ok,right,down"
shot radarr-releases "back,down,down,down,ok,down,ok,right,ok" 420
shot sonarr "back,down,down,down,down,ok,down"
shot sonarr-series "back,down,down,down,down,ok,down,ok,down"
shot sonarr-season "back,down,down,down,down,ok,down,ok,down,ok,ok"
shot seerr "back,down,down,down,down,down,ok,down"
shot seerr-requests "back,down,down,down,down,down,ok,right,down"
shot seerr-season-picker "back,down,down,down,down,down,ok,down,right,ok,ok"
shot settings "back,down,down,down,down,down,down,down,down,ok"
shot settings-service "back,down,down,down,down,down,down,down,down,ok,ok"
shot about "back,down,down,down,down,down,down,down,down,ok,down,down,down,down,down,down,right,ok" 520
shot keyboard "back,down,down,down,down,down,ok,right,right,right,ok"
shot rail "back"
shot search "ok,ok,down,down,down,right,right,right,right,ok" 520
shot calendar "back,down,ok"
shot pihole "back,down,down,down,down,down,down,ok"
shot sites "back,down,down,down,down,down,down,down,ok"
shot dashboard-rows "down,down,down,down,down,down,down" 400
shot radarr-jump "back,down,down,down,ok,down,right,right,right,right,right,right,right,down,down,down" 520
shot sonarr-jump "back,down,down,down,down,ok,down,right,right,right,right,right,right,right,down,down" 520
shot radarr-system "back,down,down,down,ok,right,right,right,right,right"
shot online-lists "back,down,down,down,down,down,down,down,down,ok,up,up,up,up,up,up,up,down,down,down,down,down,ok" 520
shot online-lists-buttons "back,down,down,down,down,down,down,down,down,ok,up,up,up,up,up,up,up,down,down,down,down,down,ok,down,down,down,right" 600
shot online-lists-country "back,down,down,down,down,down,down,down,down,ok,up,up,up,up,up,up,up,down,down,down,down,down,ok,down,down,ok" 650
shot sabnzbd-servers "back,down,down,ok,right,right,down"
shot radarr-history "back,down,down,down,ok,down,ok,right,right,right,ok"
shot dashboard-add-movie "down,down,down,down,down,down,down,ok" 520
shot dashboard-add-series "down,down,down,down,down,down,down,down,ok" 520
shotx qbittorrent "back,down,down,down,down,down,down,ok" 420
shotx qbittorrent-menu "back,down,down,down,down,down,down,ok,down,down,down,ok" 420
shotx adguard "back,down,down,down,down,ok" 420
shotx myspeed "back,down,down,down,down,down,ok" 420
shotx dashdot "back,down,down,down,ok" 600
shotx rail-all "back,down,down" 120
shotx settings-all "back,down,down,down,down,down,down,down,down,down,down,down,down,ok,down,down,down,down,down,down,down,down,down,down" 1100
shotx dashboard-services "down,down,down,down,down" 420
shotx dashboard-customise "down,right,right,right,right,right,right,ok" 420
wait $PIDS 2>/dev/null || true
