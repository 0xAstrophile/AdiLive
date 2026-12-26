## AdiLive v1.1.2

![AdiLive v1.1.2 with a real Google Browser source](https://raw.githubusercontent.com/0xAstrophile/AdiLive/main/docs/screenshot-ui.png)

### Added

- **Real Browser source.** The bundled Chromium headless shell renders the actual page (for example `google.com`) on both the landscape and portrait canvases and in recordings. The URL is editable in Properties, with manual reload, auto-refresh, and open-in-system-browser.
- **Everything required is bundled.** Setup and Portable include FFmpeg, ffplay, and Chromium in `runtime/`; no separate FFmpeg/browser install or PATH setup is needed.

### Fixed

- **Window Capture** enumerates real visible Windows windows, matches a stored title to the current title when a tab/document changes, retries automatically, and shows a clear error instead of an ffmpeg I/O error for a stale title. Microphone detection is unchanged.
- **No placeholder/dummy controls.** Removed dead broadcast fields (including the unused stream-key field), stored-only audio/video/adaptive settings, redundant menus, Boost/DAW/extension placeholders, the Phone Cast source, silent default mixer channels, and the partial English language option.
- Image sources decode the real file; Soundboard pads are clickable on the canvas with distinct synthesized sounds; locked sources cannot be edited, moved, or deleted until unlocked; canvas zoom can pan; Eco Mode pauses preview capture while LIVE; Goody Bag uses clearly local points with a user-controlled top-up.

### Package size

Adding the bundled Chromium browser makes this release larger than v1.1.1, even after compression optimization (NSIS LZMA with a 16 MB dictionary and Portable ZIP deflate level 9). No required dependency was removed.

| Package | v1.1.1 | v1.1.2 |
| --- | ---: | ---: |
| `AdiLive-Setup.exe` | 62,199,485 bytes | 131,499,005 bytes |
| Portable ZIP | 84,424,543 bytes | 179,609,409 bytes |

### Downloads

- **AdiLive-Setup.exe** — per-user installer, no admin rights needed.
- **AdiLive-Portable-v1.1.2.zip** — unzip and run `AdiLive\AdiLive.exe`.

### Honest limits

TikTok login/LIVE streaming, phone cast, virtual-camera output, global OS hotkeys, and WASAPI loopback are not connected in this release. LIVE sessions run locally. AdiLive is unofficial and not affiliated with TikTok or ByteDance.

### Checksums

SHA-256:

```text
7662433c0f23d8b734da6d8a2ee34d22b586ec6b4c543908cbc776151f37976a  AdiLive-Setup.exe
2442ae52e53e01dc06b61b6936d4e05f50d52187b53abff541c029078fb832af  AdiLive-Portable-v1.1.2.zip
```

MD5:

```text
f68cef224538b452e3c8d6ec8ca4829c  AdiLive-Setup.exe
975aad5508c70e1ab4271629ebd89945  AdiLive-Portable-v1.1.2.zip
```
