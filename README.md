<div align="center">

<img src="assets/logo-mark.png" width="112" alt="AdiLive logo">

# AdiLive

**A lightweight native LIVE studio for Windows and Linux — dual-canvas
scenes, sources, an audio mixer, local live tools, and ffmpeg recording
in one small Rust app. No Electron, no WebView, no admin rights to
install.**

Built in Rust with [egui/eframe](https://github.com/emilk/egui) (glow /
OpenGL renderer). The Windows build is a single self-contained
executable with a statically linked CRT and an embedded icon.

[![License: MIT](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-native-orange.svg)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011%20x64%20%7C%20Linux-blue.svg)](#system-requirements)
[![Release](https://img.shields.io/github/v/release/0xAstrophile/AdiLive?label=release)](https://github.com/0xAstrophile/AdiLive/releases)

[Download](#installation) · [Features](#features) ·
[Honest status](#honest-status--what-v112-does-not-do-yet) ·
[Build from source](#building-from-source) · [Changelog](CHANGELOG.md) ·
[Contributing](CONTRIBUTING.md)

</div>

> **Unofficial software.** AdiLive is an independent project. It is not
> affiliated with, endorsed by, or sponsored by TikTok or ByteDance.
> "TikTok" is a trademark of its respective owner and is mentioned only
> to explain the current connection status (see below).

![AdiLive UI](docs/screenshot-ui.png)

## Honest status — what v1.1.2 does not do yet

Read this before downloading; AdiLive v1.1.2 is a working local studio,
not yet a TikTok streaming client:

- **The TikTok MediaSDK is not connected and is not bundled.** There is
  no TikTok login and no real stream to TikTok yet. **Start LIVE** runs
  a *local* LIVE session: Preview/Program, a local simulated Live Feed,
  a local Pause LIVE overlay, a local Goody Bag draw, and a session
  summary. AdiLive does not download the MediaSDK in this version.
- **FFmpeg and Chromium are bundled.** Setup and Portable include
  `ffmpeg.exe`, `ffplay.exe`, and the Chromium headless shell in
  `runtime/`; no separate install or PATH setup is needed. Camera and
  capture-card sources use DirectShow on Windows (Video4Linux2 on
  Linux); display/game capture uses gdigrab desktop (x11grab on
  Linux); Window Capture matches the stored title to a real open
  window and retries when it changes or reopens. The Browser source
  renders the real page on both canvases and in recordings. Phone
  cast is not offered (no scrcpy/AirPlay path yet), and the virtual
  camera only reports detection status.
- **Desktop audio on Windows** is captured from a DirectShow device
  such as Stereo Mix or a virtual cable when the PC exposes one;
  AdiLive does not claim WASAPI loopback. Microphone and other audio
  devices are captured, mixed, metered, and recorded for real.

Everything listed under Features below does work locally today.

## Features

### Scenes and canvas

- **Dual Canvas**: Landscape 16:9 and Portrait 9:16 at once, per-source
  portrait layout, Copy Layout Landscape → Portrait, Focus editor,
  zoom, and drag sources directly on the canvas.
- **Studio Mode**: Preview | Transition | Program with Cut / Fade /
  Slide transitions.
- **Scenes CRUD**: add, duplicate, delete, rename, reorder; click =
  Preview, double-click = Program.

### Sources

- 11 source types: Display, Camera, Game (full screen), Window
  Capture, Capture Card, Browser, Text (including scrolling), Image,
  Color, Chatbox, and Soundboard — with visibility, lock, layer
  reorder, duplicate, full Properties (name/text/URL/path/device/
  color/opacity, landscape + portrait position), and a brightness
  filter. Camera, display, game, window, and capture-card sources
  show live ffmpeg capture frames; Browser shows the real web page;
  Image shows the real image file; Soundboard pads are clickable on
  the canvas.

### Audio

- **Audio Mixer**: real device capture via ffmpeg (DirectShow on
  Windows, PulseAudio/ALSA on Linux), add/remove channels, device name,
  gain in dB, mute, balance, monitoring (Off / Monitor only / +Output
  through ffplay), noise gate / compressor / limiter in the mix, real
  PCM VU meters, and master gain.
- **Soundboard**: 6-pad launchpad with distinct locally synthesized
  sounds through the bundled ffplay.

### Local live tools

- **Live Feed** panel (always visible): clickable Viewer/Like/Coin
  counters, in-panel comments/viewer list/gifts, pin a local comment,
  post as host, manual gifts, local feed simulation.
- **Local Goody Bag**: local-points draw with chat entrants, unique
  winners, copy name, and history. Points exist only inside AdiLive.
- **Local Pause LIVE**: pause screen on Program with elapsed indicator
  and a Resume button; session summary after LIVE ends.
- **Controls**: Start LIVE + local broadcast setup (title, target
  bitrate, local host name), Start recording, Segment Clip, Clip LIVE,
  Studio Mode, Settings, Refresh, and Account status.

### Recording (ffmpeg)

- MP4 (libx264/AAC) or WebM (libvpx-vp9/Opus), 16:9 1280×720 or 9:16
  720×1280, live capture frames composited into the canvas, mixed
  device audio (not silent), companion `.log` file, and stop finalizes
  the file. Segment Clip finalizes the current segment and starts a
  new one; Clip LIVE without an active segment records 10 seconds.
  FFmpeg is bundled in `runtime/` for Setup and Portable.

### App

- Menu bar (File/Edit/View/Scenes/Sources/Tools/Help/Camera &
  Devices/Audio), Welcome modal (Indonesian UI, UI scale 100–150%,
  Ctrl+0 reset).
- **Nine-tab settings**: General, Broadcast, Output, Audio, Video,
  Adaptive, Shortcuts, Updates, About. Only settings that affect the
  local studio are shown; Eco Mode pauses preview capture while LIVE
  (recording still captures), and Game Performance Mode lowers the
  preview refresh rate.
- **GitHub updater**: checks `releases/latest` of
  `0xAstrophile/AdiLive`, popup only when a newer version exists,
  skip-version option, deferred during LIVE/recording, never installs
  anything silently.
- **Honest diagnostics**: CPU/RAM from `/proc` (Linux), one UI FPS
  value plus encoder FPS when recording, unavailable metrics shown as
  `—`, copy report, writes `adilive_diag.log`.
- **Remote control + QR**: token-protected local HTTP server; scan the
  QR from a phone on the same network (LIVE/Record/Pause/Scene/
  Transition/Clip).
- **In-app hotkeys** (rebindable in Settings → Shortcuts), Ctrl+S save,
  Ctrl+1..9 select scene, Ctrl+0 resets UI scale.
- **OBS JSON import** (scene collections are added, never overwrite
  your profile), AdiLive profile backup/restore as JSON.
- **Local JSON persistence** (`adilive.json` in the data folder, atomic
  write via temp file + rename, corrupt files backed up as `.bak`).
- **Screenshot**: in-app PNG screenshot, or CLI mode
  `--screenshot <file.png>` (render, save, exit).

Your scenes and settings live on your machine. AdiLive has no account
system of its own, no ads, and no telemetry.

## Installation

Download the latest build from
[GitHub Releases](https://github.com/0xAstrophile/AdiLive/releases):

| File | What it is |
| --- | --- |
| `AdiLive-Setup.exe` | Installer (per-user, no admin). Installs to `%LOCALAPPDATA%\Programs\AdiLive`, adds Desktop + Start Menu shortcuts, registers an uninstaller in Settings > Apps. |
| `AdiLive-Portable-v1.1.2.zip` | Portable build. Unzip anywhere and run `AdiLive\AdiLive.exe`; settings and recordings live in the `data\` folder next to the EXE (the `portable.txt` marker enables this). |
| `*.sha256` / `*.md5` | Checksums for every download above. |

> **SmartScreen note:** AdiLive binaries are not code-signed yet, so
> Windows may show "Windows protected your PC / unknown publisher" on
> first run. Verify the SHA-256 checksum from the release page, then
> choose **More info → Run anyway** if it matches.

**Uninstall:** Settings > Apps > AdiLive > Uninstall (or the Start Menu
shortcut). Your scenes/settings in `%APPDATA%\AdiLive` are kept so a
reinstall restores your studio; delete that folder manually for a
completely clean removal.

**First run:** pick the UI scale in the Welcome modal, create a scene,
add sources, arrange the dual canvas, check the mixer, and try a local
LIVE session or an ffmpeg recording. There is no login in v1.1.2.

## System requirements

- Windows 10 or 11, 64-bit (installer/portable), or Linux x86_64
  (build from source).
- A GPU/driver with OpenGL support (any reasonably recent integrated
  GPU is fine for the UI).
- FFmpeg/ffplay and the Chromium headless shell are bundled in
  `runtime/` for capture, microphone, monitor playback, recording,
  and the Browser source.
- Internet is needed for web pages in the Browser source and the
  optional GitHub update check; the local studio works offline.

## Data folders

- Installed / standalone (Windows): `%APPDATA%\AdiLive`
- Portable (Windows): `data\` next to `AdiLive.exe`
- Linux: `$XDG_DATA_HOME/adilive` or `~/.local/share/adilive`
- Override anywhere: `--data-dir <folder>` or the `ADILIVE_DATA_DIR`
  environment variable. Recordings default to `<data>/recordings`.

## Building from source

You need a stable Rust toolchain. On Windows (MSVC target):

```powershell
rustup target add x86_64-pc-windows-msvc
$env:RUSTFLAGS = "-C target-feature=+crt-static"   # single EXE, no VC++ redist
cargo build --release --locked --target x86_64-pc-windows-msvc
```

On Linux:

```bash
cargo build --release
./target/release/AdiLive
./target/release/AdiLive --help
./target/release/AdiLive --data-dir /path/to/data --screenshot ui.png
cargo test
```

Cross-compiling the Windows build from Linux works with
[cargo-xwin](https://github.com/rust-cross/cargo-xwin):

```bash
RUSTFLAGS="-C target-feature=+crt-static" \
  cargo xwin build --release --locked --target x86_64-pc-windows-msvc
```

The application icon and version metadata are embedded by `build.rs`,
which compiles `assets/icon.rc` with **llvm-rc** (the same approach as
AdiPlay: `embed-resource` alone produces a `.lib`-named resource that
lld-link drops, leaving a generic icon). Set `LLVM_RC` if llvm-rc is
not on your `PATH`; on a native Windows toolchain with `rc.exe`,
`build.rs` falls back to `embed-resource`. Always verify the icon in
the final EXE, not the build log:

```powershell
python packaging\verify-icon.py target\x86_64-pc-windows-msvc\release\AdiLive.exe
```

Regenerate the icon (gradient "A" + live dot) after editing the design:

```powershell
pip install Pillow
python assets\generate_icon.py   # writes icon.png/.ico, logo-mark.png, icons\
```

### Packaging a release

```powershell
# Bundled runtimes (checksum-verified)
.\packaging\fetch-ffmpeg.ps1
.\packaging\fetch-browser.ps1

# Installer (requires NSIS 3: winget install NSIS.NSIS)
.\packaging\build-installer.ps1        # -> dist\AdiLive-Setup.exe

# Portable ZIP
.\packaging\make-portable.ps1          # -> dist\AdiLive-Portable-vX.Y.Z.zip
# or on Linux: packaging/make-portable.sh
```

Both scripts read the version from `Cargo.toml`. Pushing a `vX.Y.Z`
tag runs [`.github/workflows/release.yml`](.github/workflows/release.yml),
which builds the MSVC executable on a Windows runner, packages the
installer and portable ZIP, writes SHA-256/MD5 checksums, and publishes
a GitHub Release with notes from [CHANGELOG.md](CHANGELOG.md). The
workflow can also be run manually as a dry run (artifacts only,
nothing published). See [docs/RELEASING.md](docs/RELEASING.md).

## Privacy and security

- No AdiLive account, no ads, no telemetry, no analytics.
- No TikTok login and no MediaSDK in v1.1.2; nothing is downloaded at
  runtime except the optional update check against GitHub Releases.
- The LAN remote control is token-protected; only use it on networks
  you trust.
- Never share exported profiles if they contain personal scene data.
- Report vulnerabilities privately; see [SECURITY.md](SECURITY.md).

## Troubleshooting

- **Generic icon / no icon in Explorer** — you are running an old or
  hand-built EXE whose resource section was dropped. Rebuild with
  llvm-rc available and check with `packaging\verify-icon.py`.
- **Recording or Browser fails** — reinstall the complete AdiLive
  Setup/Portable package so `runtime/ffmpeg.exe` and
  `runtime/browser/chrome-headless-shell.exe` are present; the
  recording `.log` file next to the output says what ffmpeg reported.
- **Window Capture cannot find a window** — open the target app, then
  pick its current title in Properties. AdiLive retries automatically
  when the title changes or the window reopens.
- **SmartScreen blocks the installer** — expected for unsigned builds;
  verify the checksum, then More info → Run anyway.
- **"Start LIVE" does not stream to TikTok** — correct for v1.1.2: LIVE
  is local only until the MediaSDK integration lands (see
  [Honest status](#honest-status--what-v112-does-not-do-yet)).

## Project structure

- `src/main.rs` — egui UI and app orchestration
- `src/model.rs` — scenes/sources/mixer/settings model + JSON persistence
- `src/capture.rs` — ffmpeg device/window capture
- `src/browser.rs` — bundled Chromium Browser source (CDP screencast)
- `src/audio.rs` — ffmpeg device audio mixer
- `src/recording.rs` — ffmpeg recorder (canvas frames → MP4/WebM + log)
- `src/updater.rs` — GitHub release check via the system curl
- `src/extras.rs` — diagnostics, OBS import, remote QR, virtual camera
  status, hotkey parsing
- `assets/` — icon + logo (`generate_icon.py` regenerates them)
- `packaging/` — installer/portable scripts and `verify-icon.py`
- `installer.nsi` — NSIS per-user installer

## Contributing

Issues and pull requests are welcome — see
[CONTRIBUTING.md](CONTRIBUTING.md). Please do not commit the TikTok
MediaSDK, session files, or any TikTok proprietary assets; they do not
belong in this repository.

## License

AdiLive is released under the [MIT License](LICENSE).
Copyright (c) 2026 Adi Abdilah.

The MIT license covers AdiLive's own code only. The TikTok MediaSDK is
proprietary TikTok/ByteDance software; it is **not** bundled, not
downloaded, and not covered by this license. Third-party components
keep their own licenses — see
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
