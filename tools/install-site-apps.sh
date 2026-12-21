#!/bin/sh
# Read "My sites" from CouchDash's settings on the TV, build one web app per site and install
# them, so each site gets its own launcher icon and CouchDash opens it full screen.
#   BREWDASH_TV_SSH=<ssh host> sh tools/install-site-apps.sh
# The host belongs in your ~/.ssh/config or local settings, never in the repo.
set -eu
ROOT=$(dirname "$(dirname "$(realpath "$0")")")
: "${BREWDASH_TV_SSH:?Set BREWDASH_TV_SSH to the TV's SSH host}"
WORK=$ROOT/.build/site-apps
rm -rf "$WORK" && mkdir -p "$WORK"
ssh "$BREWDASH_TV_SSH" 'cat /media/developer/temp/tv.captechomar.couchdash/settings.json' > "$WORK/settings.json" \
  || { echo "Could not read CouchDash's settings from the TV (open CouchDash once first)." >&2; exit 1; }
node "$ROOT/tools/site-apps.mjs" "$WORK/settings.json" "$WORK/ipk"
for IPK in "$WORK"/ipk/*.ipk; do
  [ -f "$IPK" ] || continue
  ID=$(basename "$IPK" | sed 's/_.*//')
  scp -q -O "$IPK" "$BREWDASH_TV_SSH:/tmp/brewdash-site.ipk"
  ssh -tt "$BREWDASH_TV_SSH" "
luna-send -n 1 -w 10000 luna://com.webos.appInstallService/dev/install '{\"id\":\"$ID\",\"ipkUrl\":\"/tmp/brewdash-site.ipk\",\"subscribe\":true}' >/dev/null 2>&1
for i in \$(seq 1 60); do
  for dir in /media/developer/apps/usr/palm/applications/$ID /media/cryptofs/apps/usr/palm/applications/$ID; do
    [ -f \$dir/index.html ] && { echo \"Installed $ID after \$i s.\"; exit 0; }
  done
  sleep 1
done
exit 1
" || { echo "The TV did not install $ID within a minute." >&2; exit 1; }
done
echo "Done. Re-run after adding or renaming sites in CouchDash."
