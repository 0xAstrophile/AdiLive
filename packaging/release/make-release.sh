#!/usr/bin/env bash
# Build AdiLive release assets: portable zip + SHA256SUMS + provenance.
# Expects the MSVC build and installer to already exist:
#   target/x86_64-pc-windows-msvc/release/AdiLive.exe (+ VstHost)
#   AdiLive-Setup.exe (NSIS)
# Usage: packaging/release/make-release.sh [version]
set -euo pipefail
cd "$(dirname "$0")/../.."
VERSION="${1:-$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)}"
EXE="target/x86_64-pc-windows-msvc/release/AdiLive.exe"
VST="target/x86_64-pc-windows-msvc/release/AdiLive-VstHost.exe"
VCAM="vcam/target/x86_64-pc-windows-msvc/release/adilive_vcam.dll"
SETUP="AdiLive-Setup.exe"
for f in "$EXE" "$SETUP"; do
  [ -f "$f" ] || { echo "missing $f - build MSVC + installer first" >&2; exit 1; }
done
OUT="release-$VERSION"
rm -rf "$OUT" && mkdir -p "$OUT/AdiLive"
cp "$EXE" "$OUT/AdiLive/"
[ -f "$VST" ] && cp "$VST" "$OUT/AdiLive/"
[ -f "$VCAM" ] && cp "$VCAM" "$OUT/AdiLive/"
cp -r packaging/scrcpy "$OUT/AdiLive/scrcpy"
cp -r packaging/adi-ai "$OUT/AdiLive/adi-ai"
cp LICENSE THIRD_PARTY_NOTICES.md README.md "$OUT/AdiLive/"
cp packaging/windows/adilive.ico "$OUT/AdiLive/" 2>/dev/null || true
cat > "$OUT/PROVENANCE.md" <<EOF
# AdiLive $VERSION provenance

- Source: https://github.com/0xAstrophile/AdiLive (tag v$VERSION)
- Built from the tagged source with Rust (MSVC target
  x86_64-pc-windows-msvc, static CRT) on the maintainer build server.
- Installer: NSIS per-user, unsigned (SmartScreen may warn).
- Update verification: the in-app updater only launches a downloaded
  installer after its SHA256 matches this release's SHA256SUMS.txt
  and the minisign signature SHA256SUMS.txt.minisig verifies
  against the public key embedded in the app (minisign.pub).
- Third-party components and licenses: THIRD_PARTY_NOTICES.md and
  scrcpy/NOTICE-AdiLive.txt inside the portable zip.
- Clean-room: no code/assets/bridge/MediaSDK from any reference
  binary are included; reference was observed for features only.
EOF
cp "$OUT/PROVENANCE.md" "$OUT/AdiLive/"
( cd "$OUT" && zip -qr "AdiLive-Portable.zip" AdiLive )
cp "$SETUP" "$OUT/AdiLive-Setup.exe"
( cd "$OUT" && sha256sum AdiLive-Setup.exe AdiLive-Portable.zip > SHA256SUMS.txt && cat SHA256SUMS.txt )
python3 packaging/sign-release.py sign "$OUT/SHA256SUMS.txt"
echo "release assets in $OUT/"
