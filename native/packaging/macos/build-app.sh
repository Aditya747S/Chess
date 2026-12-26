#!/usr/bin/env bash
# Assembles the macOS Chess.app bundle from staged dist/ resources.
# Usage: build-app.sh --dist <dir> --app <Chess.app> --version <ver>
#   [--entitlements <plist>] [--provision-profile <file>]
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"
DIST=""
APP=""
VERSION=""
ENTITLEMENTS=""
PROVISION=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dist) DIST="$2"; shift 2 ;;
    --app) APP="$2"; shift 2 ;;
    --version) VERSION="$2"; shift 2 ;;
    --entitlements) ENTITLEMENTS="$2"; shift 2 ;;
    --provision-profile) PROVISION="$2"; shift 2 ;;
    *) echo "unknown argument: $1" >&2; exit 1 ;;
  esac
done

if [[ -z "$DIST" || -z "$APP" || -z "$VERSION" ]]; then
  echo "usage: $0 --dist <dir> --app <Chess.app> --version <ver> [--entitlements <plist>] [--provision-profile <file>]" >&2
  exit 1
fi

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

copy_dir_if_present() {
  local source="$1"
  local target="$2"
  if [[ -d "$source" ]]; then
    cp -R "$source" "$APP/Contents/Resources/$target"
  fi
}

cp "$DIST/chess" "$APP/Contents/MacOS/chess"
chmod +x "$APP/Contents/MacOS/chess"

for dir in sound public openings gaviota vision engines icons fonts; do
  copy_dir_if_present "$DIST/$dir" "$dir"
done
if [[ -f "$DIST/aixchess.duckdb_extension" ]]; then
  cp "$DIST/aixchess.duckdb_extension" "$APP/Contents/Resources/aixchess.duckdb_extension"
fi
cp "$REPO_ROOT/src-tauri/icons/icon.icns" "$APP/Contents/Resources/icon.icns"

sed "s/@VERSION@/${VERSION}/g" "$SCRIPT_DIR/Info.plist.template" > "$APP/Contents/Info.plist"
if [[ -n "$PROVISION" ]]; then
  cp "$PROVISION" "$APP/Contents/embedded.provisionprofile"
fi

# Keep the executable bit on bundled engines after copying.
if [[ -d "$APP/Contents/Resources/engines" ]]; then
  find "$APP/Contents/Resources/engines" -type f \
    \( -name lc0 -o -name stockfish -o -name fairy-stockfish -o -name reckless \) \
    -exec chmod +x {} +
fi

if [[ -n "$ENTITLEMENTS" ]]; then
  echo "bundle prepared: $APP (entitlements: $ENTITLEMENTS)"
else
  echo "bundle prepared: $APP"
fi
