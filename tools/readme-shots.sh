#!/bin/sh
# Copies the screenshots the README uses from a tools/screenshots.sh run into docs/screenshots/.
# The mock-server screenshots (.png) are refreshed from a CI run. The tv-*.jpg ones were captured
# on a TV against real servers; this script leaves them alone, and any address in them must be blurred.
#   sh tools/readme-shots.sh <screenshot-dir>
set -eu
ROOT=$(dirname "$(dirname "$(realpath "$0")")")
SRC=${1:?screenshot directory from tools/screenshots.sh}
DEST="$ROOT/docs/screenshots"
mkdir -p "$DEST"
missing=0
for name in $(grep -o 'docs/screenshots/[a-z0-9-]*\.png' "$ROOT/README.md" | sort -u | sed 's|docs/screenshots/||'); do
  if [ -f "$SRC/$name" ]; then
    cp "$SRC/$name" "$DEST/$name"
  else
    echo "missing: $name" >&2
    missing=1
  fi
done
# Drop shots the README no longer uses.
for file in "$DEST"/*.png; do
  [ -e "$file" ] || continue
  grep -q "docs/screenshots/$(basename "$file")" "$ROOT/README.md" || rm "$file"
done
exit $missing
