# Changelog

All notable changes to AdiLive are documented here.
The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.1.2] - 2026-12-26

### Added
- Real Browser source: the bundled Chromium headless shell renders the
  actual page (for example `google.com`) on both canvases and in
  recordings, with editable URL, manual reload, auto-refresh, and
  open-in-system-browser. Chromium is bundled in Setup and Portable;
  no separate browser install is required.

### Fixed
- Window Capture now enumerates real visible Windows windows, matches
  a stored title to the current title when a tab/document changes,
  retries automatically, and shows a clear error instead of an ffmpeg
  I/O error for a stale title. Microphone detection is unchanged.
- Removed placeholder/dummy controls and stored-only settings: dead
  broadcast fields (including the unused stream-key field), dead
  audio/video/adaptive settings, redundant menus, Boost/DAW/extension
  placeholders, the Phone Cast source, silent default mixer channels,
  and the partial English language option. Remaining unavailable
  features state their limit honestly (TikTok LIVE/login, phone cast,
  virtual-camera output, global hotkeys, WASAPI loopback).
- Image sources decode the real file, Soundboard pads are clickable
  on the canvas with distinct synthesized sounds, locked sources
  cannot be edited/moved/deleted until unlocked, canvas zoom can pan,
  Eco Mode pauses preview capture while LIVE, and Goody Bag uses
  clearly local points with a user-controlled top-up.
- Package size optimization without removing required dependencies:
  NSIS LZMA with a 16 MB dictionary and Portable ZIP deflate
  level 9. FFmpeg, ffplay, and Chromium remain bundled.

## [1.1.1] - 2026-12-26

### Fixed
- Bundle FFmpeg 9.1 `ffmpeg.exe` and `ffplay.exe` in `runtime/` for
  both Setup and Portable; users no longer install FFmpeg or edit PATH.
- Find bundled tools next to AdiLive before PATH, enumerate cameras,
  microphones, and windows at startup, and parse current DirectShow
  `(video)` / `(audio)` device listings.
- Window Capture defaults to the first real non-AdiLive window and
  capture errors are shown on the canvas instead of a green placeholder.

## [1.1.0] - 2026-12-26

### Added
- Real video capture through ffmpeg: camera and capture card via
  DirectShow on Windows (Video4Linux2 on Linux), display/game capture
  via gdigrab desktop (x11grab on Linux), and window capture by title.
  Live frames render on both canvases and composite into recordings.
- Real audio device capture and mixing through ffmpeg (DirectShow on
  Windows, PulseAudio/ALSA on Linux): per-channel device, gain, mute,
  balance, noise gate, compressor, limiter, monitor output, master
  gain, and PCM VU meters.
- Device picker listing detected cameras, audio devices, and windows;
  clicking a device adds a capture source bound to it.
- Recordings now carry the mixed device audio instead of a silent
  track, at the configured audio bitrate.

### Honest limits
- Capture and audio required ffmpeg on PATH in v1.1.0; without it the app still
  runs and reports the missing tool.
- Windows desktop audio needs a DirectShow source such as Stereo Mix
  or a virtual cable; WASAPI loopback is not claimed.
- Phone cast, TikTok login/LIVE, and virtual-camera output remain
  not connected.

## [1.0.0] - 2026-12-26

First public release of AdiLive, a lightweight native LIVE studio
written from scratch (clean-room) in Rust with egui/eframe (glow).

### Added

- **Dual Canvas** Landscape 16:9 + Portrait 9:16 with per-source
  portrait layout, Copy Layout Landscape → Portrait, Focus editor,
  zoom, drag-on-canvas editing, and Studio Mode
  (Preview | Transition | Program, Cut/Fade/Slide).
- **Scenes** CRUD (add, duplicate, delete, rename, reorder;
  click = Preview, double-click = Program) and **12 source types**
  (Display, Camera, Game Capture, Window Capture, Capture Card,
  Browser, Text incl. scrolling, Image, Color, Chatbox, Soundboard,
  Phone Cast) with visibility, lock, layer reorder, duplicate, full
  Properties, and Filters (blur/sharpen/brightness). Device capture
  sources are layout placeholders in this release.
- **Audio Mixer** with channels, gain (dB), mute, monitoring modes,
  Noise Suppression / Echo Cancel / Compressor / Limiter toggles,
  animated VU meters, master gain and ducking; **Soundboard** with
  6 pads.
- **Local LIVE session**: simulated Live Feed (counters, comments,
  gifts, pinned comment, host posting), local Goody Bag draw, local
  Pause LIVE overlay, and a session summary. The TikTok MediaSDK is
  not connected or bundled in v1.0.0, so LIVE does not stream to
  TikTok yet.
- **ffmpeg recording** of the AdiLive canvas: MP4 (libx264/AAC) or
  WebM (libvpx-vp9/Opus), 1280×720 or 720×1280, scene-name + timecode
  overlay, companion `.log`, Replay Buffer and Clip LIVE.
- **Nine-tab settings**, Welcome modal (Indonesian/English UI, UI
  scale 100–150%), rebindable in-app hotkeys, honest diagnostics,
  token-protected LAN remote control with QR, OBS JSON scene import,
  profile backup/restore, atomic local JSON persistence, and a
  `--screenshot` CLI mode.
- **GitHub updater** against `0xAstrophile/AdiLive` releases (popup
  only for newer versions, skip-version, deferred during
  LIVE/recording, never installs silently).
- **AdiLive branding** — gradient "A" studio icon with a live dot
  (`assets/icon.png`, multi-resolution `assets/icon.ico`, README logo),
  generated reproducibly by `assets/generate_icon.py`; the same icon
  is the in-app window icon.
- **Windows resource embedding** — `build.rs` compiles
  `assets/icon.rc` with llvm-rc (AdiPlay approach) so the shipped EXE
  really carries the icon and AdiLive 1.0.0 version metadata;
  `packaging/verify-icon.py` checks the final EXE's `.rsrc` section.
- **Per-user NSIS installer** — `AdiLive-Setup.exe` installs to
  `%LOCALAPPDATA%\Programs\AdiLive` without admin rights, creates
  Desktop and Start Menu shortcuts, and registers an uninstaller in
  Settings > Apps. User data in `%APPDATA%\AdiLive` survives uninstall.
- **Portable ZIP** — `AdiLive-Portable-v1.0.0.zip` (unzip and run; the
  `portable.txt` marker keeps settings/recordings in `data\` next to
  the EXE).
- **GitHub release workflow** — pushing a `v*` tag builds the Windows
  MSVC executable (static CRT), packages Setup + Portable, writes
  SHA-256/MD5 checksums, and publishes a GitHub Release; manual runs
  are dry runs.
- **Documentation** — full English README with an explicit honest
  status section (MediaSDK not connected/bundled, placeholder device
  sources, canvas recording), MIT LICENSE, and third-party notices
  matching the components that actually ship.
