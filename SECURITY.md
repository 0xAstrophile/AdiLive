# Security Policy — AdiLive

## Supported versions

Only the latest AdiLive release receives security fixes. Please update
before reporting an issue against an older build.

## Reporting a vulnerability

Please report vulnerabilities privately via GitHub Security Advisories
on the AdiLive repository (Security tab → "Report a vulnerability"),
not in a public issue. Include the AdiLive version, Windows version,
and steps to reproduce — with any session tokens or personal data
removed.

## Scope notes

- AdiLive v1.0.0 has no TikTok login and no account system; settings
  are stored locally under `%APPDATA%\AdiLive` (or `data\` next to the
  EXE for the portable build). The LAN remote control is
  token-protected — only use it on networks you trust.
- The TikTok MediaSDK is proprietary TikTok/ByteDance software. It is
  not bundled, downloaded, or connected in this release, and is not
  part of this repository.
- AdiLive binaries are not code-signed yet. Always download from the
  official GitHub Releases page and verify the published SHA-256
  checksum before running the installer.
