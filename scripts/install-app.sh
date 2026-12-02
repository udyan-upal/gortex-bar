#!/usr/bin/env bash
set -euo pipefail

# Copies dist/gortex-bar.app into /Applications so it survives terminal sessions
# and works cleanly with "Start menu bar at login".
#
#   ./scripts/bundle-app.sh && ./scripts/install-app.sh [--open]

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BUILT="$ROOT/dist/gortex-bar.app"
TARGET="/Applications/gortex-bar.app"

if [[ ! -d "$BUILT" ]]; then
  echo "  ✗ No dist/gortex-bar.app found. Run ./scripts/bundle-app.sh first." >&2
  exit 1
fi

# Quit a running copy first so the bundle is not replaced under it.
pkill -f "${TARGET}/Contents/MacOS/gortex-bar" 2>/dev/null || true

rm -rf "$TARGET"
ditto "$BUILT" "$TARGET"

echo ""
echo "  ✓ Installed $TARGET"
echo ""

for arg in "$@"; do
  if [[ "$arg" == "--open" ]]; then
    open "$TARGET"
    echo "  Opened. Look for the gortex mark in the menu bar."
    echo ""
  fi
done
