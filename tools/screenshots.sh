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
export BREWDASH_SETTINGS=/tmp/brewdash-shot-settings.json
export LIBGL_ALWAYS_SOFTWARE=1
export BREWDASH_TMDB_URL=http://127.0.0.1:7979/tmdb/3
export BREWDASH_TRAKT_URL=http://127.0.0.1:7979/trakt
export BREWDASH_TVMAZE_URL=http://127.0.0.1:7979/tvmaze
export BREWDASH_ANILIST_URL=http://127.0.0.1:7979/anilist
shot() {
  name=$1
  keys=$2
  cp "${TMPDIR:-/tmp}/brewdash-mock-settings.json" "$BREWDASH_SETTINGS"
  xvfb-run -a -s '-screen 0 1920x1080x24' "$BIN" --assets "$ROOT/assets" --frames "${3:-260}" --keys "$keys" --screenshot "$OUT/$name.png" > /dev/null 2>&1 || echo "failed: $name"
}
shot dashboard ""
shot dashboard-scrolled "down,down,down,down"
shot dashboard-card-menu "down,down,menu" 400
shot sabnzbd "back,down,down,ok,down"
shot sabnzbd-stats "back,down,down,ok,right,right"
shot sabnzbd-options "back,down,down,ok,menu"
shot radarr-settings "back,down,down,down,ok,menu"
shot sonarr-settings "back,down,down,down,down,ok,menu"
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
shot settings "back,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,ok" 520
shot settings-service "back,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,ok,ok,down,down,down,down,down" 810
shot about "back,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,ok,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,right,ok" 1210
shot licences "back,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,ok,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,right,ok,ok" 1235
shot licence-text "back,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,ok,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,right,ok,ok,down,down,down,down,down,down,ok" 1410
shot keyboard "back,down,down,down,down,down,ok,right,right,right,ok"
shot rail "back"
shot search "ok,ok,down,down,down,right,right,right,right,ok" 520
shot calendar "back,down,ok"
shot pihole "back,down,down,down,down,down,down,ok"
shot nzbget "back,down,down,down,down,down,down,down,ok"
shot qbittorrent "back,down,down,down,down,down,down,down,down,ok"
shot qbittorrent-menu "back,down,down,down,down,down,down,down,down,ok,ok"
shot qbittorrent-options "back,down,down,down,down,down,down,down,down,ok,menu"
shot prowlarr "back,down,down,down,down,down,down,down,down,down,ok"
shot tautulli "back,down,down,down,down,down,down,down,down,down,down,ok" 400
shot bazarr "back,down,down,down,down,down,down,down,down,down,down,down,ok" 400
shot deluge "back,down,down,down,down,down,down,down,down,down,down,down,down,down,ok" 480
shot uptimekuma "back,down,down,down,down,down,down,down,down,down,down,down,down,down,down,ok" 480
shot dashdot "back,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,ok" 600
shot myspeed "back,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,ok" 420
shot adguard "back,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,ok" 520
shot transmission "back,down,down,down,down,down,down,down,down,down,down,down,down,ok" 400
shot more-services "back,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,ok,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,ok,down,down,down" 1185
shot sites "back,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,ok" 520
shot dashboard-rows "down,down,down,down,down,down,down,down" 400
shot radarr-jump "back,down,down,down,ok,down,right,right,right,right,right,right,right,down,down,down" 520
shot sonarr-jump "back,down,down,down,down,ok,down,right,right,right,right,right,right,right,down,down" 520
shot radarr-system "back,down,down,down,ok,right,right,right,right,right"
shot online-lists "back,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,ok,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,ok" 1085
shot online-lists-buttons "back,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,ok,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,ok,down,down,down,right" 1185
shot online-lists-country "back,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,ok,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,down,ok,down,down,ok" 1160
shot sabnzbd-servers "back,down,down,ok,right,right,down"
shot radarr-history "back,down,down,down,ok,down,ok,right,right,right,ok"
shot dashboard-add-movie "down,down,down,down,down,down,down,down,ok" 520
shot dashboard-add-series "down,down,down,down,down,down,down,down,down,ok" 520
