#!/usr/bin/env bash
# Build the AdiLive portable ZIP from a cross-compiled Windows EXE.
# Usage: packaging/make-portable.sh [version] [exe-path] [out-dir]
#   version defaults to Cargo.toml, exe to the MSVC release output.
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION="${1:-}"
EXE="${2:-target/x86_64-pc-windows-msvc/release/AdiLive.exe}"
OUT_DIR="${3:-dist}"
if [ -z "$VERSION" ]; then
  VERSION="$(sed -n '/^\[package\]/,/^\[/ s/^version *= *"\([^"]*\)".*/\1/p' Cargo.toml | head -n1)"
fi
[ -n "$VERSION" ] || { echo "Could not read version from Cargo.toml" >&2; exit 1; }
[ -f runtime/ffmpeg.exe ] && [ -f runtime/ffplay.exe ] && [ -f runtime/browser/chrome-headless-shell.exe ] && [ -f runtime/browser/LICENSE.headless_shell ] || { echo "Bundled runtime missing. Run packaging/fetch-ffmpeg.sh and packaging/fetch-browser.sh first." >&2; exit 1; }
[ -f "$EXE" ] || { echo "AdiLive.exe not found: $EXE" >&2; exit 1; }

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
mkdir -p "$STAGE/AdiLive" "$OUT_DIR"
cp "$EXE" "$STAGE/AdiLive/AdiLive.exe"
for doc in README.md CHANGELOG.md LICENSE THIRD_PARTY_NOTICES.md; do
  [ -f "$doc" ] && cp "$doc" "$STAGE/AdiLive/"
done
[ -f assets/icon.ico ] && cp assets/icon.ico "$STAGE/AdiLive/AdiLive.ico"
[ -d runtime ] && cp -r runtime "$STAGE/AdiLive/"
printf 'AdiLive portable v%s - settings live in the data folder next to AdiLive.exe.\n' \
  "$VERSION" > "$STAGE/AdiLive/portable.txt"

ZIP="$OUT_DIR/AdiLive-Portable-v$VERSION.zip"
case "$ZIP" in /*) ;; *) ZIP="$PWD/$ZIP" ;; esac
rm -f "$ZIP"
(cd "$STAGE" && zip -9 -qr "$ZIP" AdiLive)
echo "Portable ZIP: $ZIP ($(du -h "$ZIP" | cut -f1))"
