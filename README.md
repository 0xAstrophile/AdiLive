# AdiLive

Lightweight native Rust live studio for Windows, built with egui/eframe.
Dual 16:9 and 9:16 canvas, scenes and sources, camera/display/window/game
capture, browser source via system Edge, audio mixer, recording, virtual
camera, phone cast, TikTok LIVE via RTMP, a live chat/gift feed, and an
AI Host that talks to your viewers in Indonesian.

AdiLive is derived from AdiStudio and stays in sync with it as AdiStudio
continues to be developed. It is unofficial and not affiliated with
TikTok or ByteDance.

![AdiLive main window](docs/screenshots/screenshot-ui.png)

![AI Host comparison](docs/screenshots/ai-host-banding-v143.png)

## Features

- **Dual canvas** — compose 16:9 (landscape) and 9:16 (portrait) at the
  same time, with scenes, sources, and aspect-fit (no stretched sources).
- **Capture** — camera, display, window, and game capture on Windows,
  plus phone cast (Android via scrcpy, iPhone over USB).
- **Browser source** — rendered with the system Microsoft Edge; no
  bundled Chromium and no bundled FFmpeg.
- **Audio mixer** — microphone and desktop-audio (WASAPI loopback)
  channels with per-source levels.
- **Recording and virtual camera** — record locally and feed other apps
  through the virtual camera.
- **TikTok LIVE** — log in through an isolated AdiLive login window (or
  paste a cookie manually) and stream with an RTMP stream key. AdiLive
  does not scan your main browser profile's cookies, and the session is
  stored locally, protected with Windows DPAPI. See `SECURITY.md`.
- **Live Feed** — chat, gifts, follows, joins, shares, likes, and viewer
  milestones from your broadcast, via the bundled AI Host engine.
- **AI Host** — an animated avatar/hologram host with Indonesian
  lip-sync that greets joiners, reads and answers comments, celebrates
  gifts, and talks when the room is quiet. Personas include Penyayang,
  Sarjana, Peramal, Komedian, Motivator, and Teddy Disco. Voice is Edge
  TTS first with an automatic local Windows SAPI fallback; replies use
  your own free Gemini API key, stored locally with DPAPI.
- **Character scenes** — bundled vertical character videos and music
  (dance loop, gift celebration, talking, share toast, welcome,
  moonwalk) that react to live events.
- **Web remote** — optional LAN remote control, off by default, guarded
  by a random 128-bit token.
- **Verified updates** — update downloads are checked with SHA-256 and
  a minisign signature against the embedded public key before install.
- **Bilingual UI** — Bahasa Indonesia by default, English available in
  Settings.

## Install

Download **AdiLive-Setup.exe** (per-user installer, no admin rights
needed) or the portable ZIP from the
[Releases](https://github.com/0xAstrophile/AdiLive/releases) page and
run it. No separate FFmpeg, Chromium, or Node.js install is needed —
the AI Host engine's Node runtime is bundled in the installer.

AdiLive binaries are not code-signed yet, so Windows SmartScreen may
warn on first run. Download only from the official Releases page and
verify the published SHA-256 checksum before running the installer.

### System requirements

- Windows 10/11, 64-bit (the shipping platform; Linux builds from
  source, see below, but capture features are Windows-first).
- A GPU is recommended for the AI Host avatar at 60 FPS; it still runs
  at reduced quality on weaker hardware.
- Microsoft Edge (preinstalled on Windows) for browser sources.
- Internet connection for TikTok LIVE, Edge TTS voice, and the optional
  Gemini replies. The SAPI voice fallback and character scenes work
  offline.
- Camera/microphone as needed for your scenes.

## The AI Host engine (`packaging/adi-ai`)

`packaging/adi-ai` contains the internal AI Host engine: a Node.js
service (based on the MIT-licensed Teddy Travolta Live) that AdiLive
starts and stops for you. You do not need to run it by hand.

- `src/` — event connector (chat/gifts/joins via
  `tiktok-live-connector`), reaction queue, TTS, and scene logic.
- `overlay/` — the browser overlay AdiLive adds as a source
  (`http://localhost:3000`), including `overlay/ai-host/` with the
  avatar/hologram runtime and models.
- `assets/videos/` and `assets/musica/` — the bundled character scene
  videos and music. This media is original to AdiLive and stays in the
  repository because the installer bundles it (see "Repository media"
  below). Replace the files to use your own character.
- `node_modules/` and `node.exe` are **not** in git; they are fetched/
  bundled at packaging time. `.env` (local config, may hold secrets) is
  git-ignored and must never be committed.
- It has its own `README.md`, `LICENSE` (MIT), and
  `THIRD_PARTY_NOTICES.md`; dependency licenses there apply to that
  component.

## Building from source

### Windows (MSVC)

Requirements: Rust stable via [rustup](https://rustup.rs), Visual
Studio Build Tools with the C++ workload and Windows SDK.

```powershell
rustup target add x86_64-pc-windows-msvc
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --locked --target x86_64-pc-windows-msvc
python packaging\verify-icon.py target\x86_64-pc-windows-msvc\release\AdiLive.exe
```

The static CRT flag produces one EXE with no Visual C++ redistributable
DLLs next to it. `build.rs` embeds the icon/VERSIONINFO with `windres`
when available, otherwise the Windows SDK `rc.exe`.

### Linux

Linux is a build-from-source target (X11/Wayland via eframe); not every
Windows capture feature has a Linux equivalent yet.

```bash
sudo apt-get install -y build-essential pkg-config cmake nasm \
  libasound2-dev libx11-dev libxkbcommon-dev libwayland-dev \
  libgl1-mesa-dev libegl1-mesa-dev libudev-dev libv4l-dev
cargo build --release --locked
cargo test --locked
```

### AI Host engine tests

Node.js 22+ is required (`engines` in `packaging/adi-ai/package.json`):

```bash
cd packaging/adi-ai
npm ci
npm test
```

CI (`.github/workflows/ci.yml`) runs `cargo fmt --check`,
`cargo clippy`, `cargo test --locked`, and the engine's `npm test` on
every push and pull request.

## Repository media

The character videos/music in `packaging/adi-ai/assets` (about 4.3 MB
total; the largest file is about 1.1 MB) are kept as plain files in
git, deliberately **not** Git LFS and not release-only assets: the
installer bundles them, a source checkout must build and run offline,
and LFS would add a clone/CI dependency (and pointer-file failure
mode) for no real saving at this size. Revisit this only if the media
grows by an order of magnitude or starts churning frequently.

## Security

See `SECURITY.md` for the login/session model, web-remote defaults,
verified updates, and how to report a vulnerability. The TikTok
MediaSDK is proprietary TikTok/ByteDance software and is not bundled,
downloaded, or connected by AdiLive.

## Changelog

See `CHANGELOG.md` (newest first). Release notes are read from the
matching version section there.

## Contributing

See `CONTRIBUTING.md`.

## License

MIT. See `LICENSE`. Bundled third-party components keep their own
licenses — see `THIRD_PARTY_NOTICES.md` and
`packaging/adi-ai/THIRD_PARTY_NOTICES.md`.
