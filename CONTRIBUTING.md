# Contributing to AdiLive

Thanks for helping improve AdiLive, the native LIVE studio for
Windows and Linux.

## Ground rules

- **Never commit** the TikTok MediaSDK, TikTok proprietary assets,
  session files, exported profiles, tokens, or anything from
  `%APPDATA%\AdiLive`. The SDK is not bundled or connected in v1.0.0
  and must never be redistributed from this repo.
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

`build.rs` needs `llvm-rc` on `PATH` (or `LLVM_RC` set) to embed the
icon; see the README's "Building from source" section.

## Pull requests

- One topic per PR; describe what changed and how you tested it
  (ideally on Windows 10/11 x64, the shipping platform).
- Update `CHANGELOG.md` under `[Unreleased]`.
- If you add a bundled third-party component, add it to
  `THIRD_PARTY_NOTICES.md` with its license.
- Packaging changes (installer, portable ZIP, workflow) should be
  tested with a manual dry run of the Release workflow.

## Issues

Include your OS version, AdiLive version, and the diagnostics panel
output with any personal data removed. Note that v1.0.0 LIVE sessions
are local only (no TikTok connection yet); account eligibility issues
belong to TikTok support.
