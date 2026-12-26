#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
URL="https://www.gyan.dev/ffmpeg/builds/packages/ffmpeg-9.1-essentials_build.zip"
SHA256="b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
curl -fL --retry 3 -o "$TMP/ffmpeg.zip" "$URL"
echo "$SHA256  $TMP/ffmpeg.zip" | sha256sum -c -
unzip -q "$TMP/ffmpeg.zip" -d "$TMP"
mkdir -p runtime
cp "$TMP"/ffmpeg-9.1-essentials_build/bin/ffmpeg.exe runtime/
cp "$TMP"/ffmpeg-9.1-essentials_build/bin/ffplay.exe runtime/
cp "$TMP"/ffmpeg-9.1-essentials_build/LICENSE runtime/FFMPEG-LICENSE.txt
cp "$TMP"/ffmpeg-9.1-essentials_build/README.txt runtime/FFMPEG-README.txt
ls -lh runtime
