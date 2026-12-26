# Contributing to AdiLive

Thanks for helping improve AdiLive, the native LIVE studio for
Windows and Linux.

## Ground rules

- **Never commit** the TikTok MediaSDK, TikTok proprietary assets,
  session files, exported profiles, tokens, cookies, or anything from
  `%APPDATA%\AdiLive`. The SDK is not bundled, downloaded, or connected
  by AdiLive and must never be redistributed from this repo.
- **Media stays in git, no Git LFS.** The character videos/music in
  `packaging/adi-ai/assets` (about 4.3 MB total, largest file about
  1.1 MB) are bundled by the installer and a source checkout must work
  offline, so they are plain repo files — not LFS pointers and not
  release-only assets. LFS would add a clone/CI dependency and a
  pointer-file failure mode for no real saving at this size. Revisit
  only if the media grows by an order of magnitude or churns often.
  Keep new media files small and optimized before committing them.
- Keep the app native and light: no Electron/WebView additions.
- The product name is **AdiLive** everywhere — code identifiers,
  installer, icon metadata, docs, and repo metadata. The binary is
  `AdiLive.exe`, the crate is `adilive`.

## Building

```powershell
rustup target add x86_64-pc-windows-msvc
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --locked --target x86_64-pc-windows-msvc
python packaging\verify-icon.py target\x86_64-pc-windows-msvc\release\AdiLive.exe
```

`build.rs` embeds the icon/VERSIONINFO with `windres` when available,
otherwise the Windows SDK `rc.exe`; see the README's "Building from
source" section (Windows MSVC and Linux).

Before pushing, run what CI runs (`.github/workflows/ci.yml`):

```bash
cargo fmt --check
cargo clippy --locked --all-targets
cargo test --locked
cd packaging/adi-ai && npm ci && npm test
```

## Pull requests

- One topic per PR; describe what changed and how you tested it
  (ideally on Windows 10/11 x64, the shipping platform).
- Update `CHANGELOG.md`: add your change under the upcoming version's
  `## [X.Y.Z] - Unreleased` section at the top (create it if needed).
  Release notes are read from that section; do not add per-version
  `RELEASE-NOTES-v*.md` files.
- If you add a bundled third-party component, add it to
  `THIRD_PARTY_NOTICES.md` with its license.
- Packaging changes (installer, portable ZIP, workflow) should be
  tested with a manual dry run of the Release workflow.

## Issues

Include your OS version, AdiLive version, and the diagnostics panel
output with any personal data, cookies, and tokens removed. Account
eligibility issues belong to TikTok support; security issues go
through `SECURITY.md`, not public issues.
