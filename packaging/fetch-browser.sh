#!/usr/bin/env bash
# Fetch the pinned Chromium headless shell used by the Browser source.
# Chrome for Testing 131.0.6778.33 (win64), checksum-verified, stripped to
# English/Indonesian locales to keep the bundle smaller.
set -euo pipefail
cd "$(dirname "$0")/.."
URL="https://storage.googleapis.com/chrome-for-testing-public/131.0.6778.33/win64/chrome-headless-shell-win64.zip"
SHA256="279dbb854378d942e9cec813eca2873eeca738acfa7e556ced281e230c4f8bfc"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
curl -fL --retry 3 -o "$TMP/browser.zip" "$URL"
echo "$SHA256  $TMP/browser.zip" | sha256sum -c -
unzip -q "$TMP/browser.zip" -d "$TMP"
SRC="$TMP/chrome-headless-shell-win64"
[ -f "$SRC/chrome-headless-shell.exe" ] || { echo "chrome-headless-shell.exe missing in archive" >&2; exit 1; }
rm -rf runtime/browser
mkdir -p runtime
cp -r "$SRC" runtime/browser
# Strip locales/hyphenation we do not ship; keep en-US + id (app lang id-ID).
if [ -d runtime/browser/locales ]; then
  find runtime/browser/locales -type f ! -name 'en-US.pak' ! -name 'id.pak' -delete
fi
if [ -d runtime/browser/hyphen-data ]; then
  find runtime/browser/hyphen-data -type f ! -name 'hyph-en-us.hyb' -delete
fi
rm -rf runtime/browser/PrivacySandboxAttestationsPreloaded
[ -f runtime/browser/chrome-headless-shell.exe ]
[ -f runtime/browser/LICENSE.headless_shell ]
du -sh runtime/browser
