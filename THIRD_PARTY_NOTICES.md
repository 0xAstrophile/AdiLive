# Third-Party Notices — AdiLive

AdiLive's own code is MIT-licensed (see [LICENSE](LICENSE)). The
components below keep their own licenses. This file ships with the
installer and the portable ZIP; keep it in sync when dependencies
change.

## TikTok MediaSDK (not bundled, not connected)

- **Owner:** TikTok / ByteDance. **License:** proprietary.
- AdiLive does **not** bundle, download, redistribute, or
  connect to the MediaSDK, and has no TikTok login. LIVE sessions in
  this release run locally only.
- AdiLive is unofficial software and is not affiliated with or
  endorsed by TikTok or ByteDance.

## Linked Rust crates (versions in Cargo.lock)

| Component | Version | Used for | License |
| --- | --- | --- | --- |
| egui / eframe | 0.32.3 | Native UI (glow/OpenGL) | MIT OR Apache-2.0 |
| serde | 1.0.230 | Settings/profile serialization | MIT OR Apache-2.0 |
| serde_json | 1.0.157 | JSON persistence, OBS import | MIT OR Apache-2.0 |
| image | 0.25.10 | Image source, icon, and screenshot handling | MIT OR Apache-2.0 |
| qrcode | 0.14.1 | Remote-control QR code | MIT OR Apache-2.0 |
| embed-resource | 3.x (build only) | Windows resource fallback at build time | MIT OR Apache-2.0 |

Transitive dependencies of the crates above keep their own licenses
(mostly MIT OR Apache-2.0); see `Cargo.lock` for the exact set.

## Bundled runtime tools

| Component | Used for | License |
| --- | --- | --- |
| FFmpeg 9.1 essentials (`ffmpeg.exe`, `ffplay.exe`) | DirectShow/gdigrab capture, microphone/audio capture, monitor playback, recording | GPL v3 |
| Chromium headless shell 131.0.6778.33 (`runtime/browser/`) | Browser source page rendering via CDP screencast | BSD-style Chromium licenses; see bundled `LICENSE.headless_shell` |
| curl | GitHub update check (system curl / curl.exe) | curl license (MIT/X11-style) |

The Windows Setup and Portable packages bundle FFmpeg, ffplay, and the
Chromium headless shell in `runtime/`; users do not need to install
FFmpeg or a browser, or add anything to PATH.
Build: `9.1-essentials_build-www.gyan.dev` from
https://www.gyan.dev/ffmpeg/builds/ (archive SHA-256
`b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd`).
Corresponding FFmpeg source:
https://github.com/FFmpeg/FFmpeg/commit/74e4393595
The bundled `runtime/FFMPEG-LICENSE.txt` and
`runtime/FFMPEG-README.txt` are copied from that build. FFmpeg runs as
a separate process; AdiLive's own code remains MIT-licensed.

Chromium headless shell build: Chrome for Testing
`131.0.6778.33` win64 from
https://storage.googleapis.com/chrome-for-testing-public/131.0.6778.33/win64/chrome-headless-shell-win64.zip
(archive SHA-256
`279dbb854378d942e9cec813eca2873eeca738acfa7e556ced281e230c4f8bfc`).
Only the English and Indonesian locale packs are shipped. The bundled
`runtime/browser/LICENSE.headless_shell` and `runtime/browser/ABOUT`
files are retained. Chromium runs as a separate process; AdiLive's own
code remains MIT-licensed.
