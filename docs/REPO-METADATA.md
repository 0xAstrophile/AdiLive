# AdiLive — GitHub repository metadata

Apply these values when creating/configuring the public repository.
Everything user-visible uses the name **AdiLive**.

| Field | Value |
| --- | --- |
| Repository name | `AdiLive` |
| Owner | `0xAstrophile` |
| URL | https://github.com/0xAstrophile/AdiLive |
| Description | `AdiLive — a lightweight native LIVE studio for Windows and Linux: dual-canvas scenes, sources, audio mixer, local live tools, and ffmpeg recording in one Rust app. No Electron, no WebView.` |
| Website / homepage | https://github.com/0xAstrophile/AdiLive |
| Topics | `live-streaming`, `streaming-studio`, `broadcast`, `rust`, `egui`, `windows`, `linux`, `native-app`, `ffmpeg` |
| License | MIT (detected from `LICENSE`) |
| Social preview image | `assets/logo-mark.png` (512×512) — upload under Settings → General → Social preview |
| Releases | Enabled; assets `AdiLive-Setup.exe`, `AdiLive-Portable-vX.Y.Z.zip`, `AdiLive.exe` + checksums |
| Issues | Enabled |
| Discussions / Wiki / Projects | Optional; disable Wiki (docs live in the repo) |

Cargo package metadata mirroring the same identity lives in
`Cargo.toml.snippet` (`name = "adilive"`, `[[bin]] name = "AdiLive"`,
description, keywords, categories, repository/homepage URLs).

Rename checklist (must all read AdiLive, nothing else):

- [ ] Repo name, description, topics, social preview
- [ ] README title, badges, download table
- [ ] `assets/icon.rc` ProductName / FileDescription / OriginalFilename
- [ ] `installer.nsi` APP_NAME, shortcuts, uninstall key, version keys
- [ ] Portable ZIP name and inner folder (`AdiLive\AdiLive.exe`)
- [ ] Release workflow artifact/release names
- [ ] In-app window title, About dialog, update-check repo slug
      (`0xAstrophile/AdiLive`), data folder (`%APPDATA%\AdiLive`)
