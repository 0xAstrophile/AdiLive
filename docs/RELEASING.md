# Releasing AdiLive

## Version bump checklist

Bump the version in **all** of these, in one commit:

1. `Cargo.toml` — `[package] version`
2. `assets/icon.rc` — `FILEVERSION`, `PRODUCTVERSION`, `FileVersion`,
   `ProductVersion`
3. `installer.nsi` — default `APP_VERSION` (CI overrides it, but keep
   the default honest for local builds)
4. `CHANGELOG.md` — move `[Unreleased]` notes into a dated
   `## [X.Y.Z] - YYYY-MM-DD` section
5. `THIRD_PARTY_NOTICES.md` — confirm bundled components/versions

Fetch the bundled runtimes before local packaging (CI does this too):

```powershell
.\packaging\fetch-ffmpeg.ps1
.\packaging\fetch-browser.ps1
```

## Dry run first

Actions → **Release** → Run workflow (leave the tag empty to build the
`Cargo.toml` version). This builds `AdiLive.exe`, `AdiLive-Setup.exe`,
and `AdiLive-Portable-vX.Y.Z.zip` on a Windows runner and keeps them as
artifacts for 30 days, publishing nothing. Download the artifacts and
check on a real Windows PC:

- Setup installs per-user without admin, shortcuts show the gradient
  "A" icon, Settings → Apps lists **AdiLive** with the right version.
- Uninstall removes the app/shortcuts and keeps `%APPDATA%\AdiLive`.
- Portable ZIP unzips to `AdiLive\AdiLive.exe` and launches.
- `python packaging\verify-icon.py AdiLive.exe` passes.

## Publish

```powershell
git tag -a v1.0.0 -m "AdiLive v1.0.0"
git push origin v1.0.0
```

The tag triggers `.github/workflows/release.yml`, which verifies the
tag matches `Cargo.toml`, builds with the MSVC target and static CRT,
verifies the embedded icon in the final EXE, packages Setup + Portable,
writes SHA-256/MD5 checksums, and publishes the GitHub Release with
notes from the matching `CHANGELOG.md` section.

## Never ship

- The TikTok MediaSDK or any TikTok proprietary asset (not bundled,
  downloaded, or connected — see README).
- Session files, exported profiles, tokens, or `%APPDATA%\AdiLive`
  contents.
- An EXE whose icon was not verified in the final binary.
