# AdiLive v1.1.1

## Fixed

- Bundle FFmpeg 9.1 `ffmpeg.exe` and `ffplay.exe` in `runtime/` for both Setup and Portable. No separate FFmpeg install or PATH setup is needed.
- Find bundled tools next to AdiLive before PATH.
- Enumerate cameras, microphones, and windows at startup.
- Parse current DirectShow `(video)` / `(audio)` device listings, so microphones are detected with current FFmpeg builds.
- Window Capture defaults to the first real non-AdiLive window.
- Capture errors are shown clearly on the canvas instead of a green placeholder.

## Downloads

- **AdiLive-Setup.exe** — per-user installer with bundled runtime.
- **AdiLive-Portable-v1.1.1.zip** — portable package with bundled runtime.

FFmpeg is GPL v3; its license and build README are included in `runtime/`. Corresponding source: https://github.com/FFmpeg/FFmpeg/commit/74e4393595

Honest status: TikTok LIVE/login is not connected yet; LIVE sessions remain local. Camera, microphone, and window capture use the bundled FFmpeg DirectShow/gdigrab paths on Windows.
