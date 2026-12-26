# Security Policy — AdiLive

## Supported versions

Only the latest AdiLive release receives security fixes. Please update
before reporting an issue against an older build.

## Reporting a vulnerability

Please report vulnerabilities privately via GitHub Security Advisories
on the AdiLive repository (Security tab → "Report a vulnerability"),
not in a public issue. Include the AdiLive version, Windows version,
and steps to reproduce — with any session tokens, cookies, or personal
data removed. Never paste a TikTok cookie, stream key, or API key into
an issue, advisory, or chat.

## How AdiLive handles your account and session

- **TikTok login** happens in an isolated login window owned by
  AdiLive, or by manually pasting a cookie you copied yourself.
  AdiLive does **not** scan, read, or decrypt the cookie store of your
  main browser profile (that behaviour was removed in v1.4.5).
- The resulting session is stored **locally only**, protected with
  Windows DPAPI (tied to your Windows user account), under
  `%APPDATA%\AdiLive` (or `data\` next to the EXE for the portable
  build). It is never sent anywhere except to TikTok's own hosts, and
  never to a third-party signing service.
- Treat the session like a password: anyone with your unlocked Windows
  account can use it. Log out in AdiLive to delete it.

## Web remote control

- The LAN web remote is **off by default**. Nothing listens on the
  network until you explicitly turn it on.
- When enabled, it binds to your LAN interface only and requires a
  random **128-bit token** generated per install/session. Requests
  without the token are rejected.
- Only enable it on networks you trust, and never port-forward it to
  the internet.

## Updates

- The built-in updater verifies every download with **SHA-256** and a
  **minisign signature** checked against the public key embedded in
  AdiLive. An update whose hash or signature does not match is
  rejected and not installed.
- AdiLive binaries are **not code-signed** yet, so Windows SmartScreen
  may warn on first run. Always download from the official GitHub
  Releases page and verify the published SHA-256 checksum before
  running the installer.

## Scope notes

- The TikTok MediaSDK is proprietary TikTok/ByteDance software. It is
  **not bundled**, downloaded, or connected by AdiLive, and is not part
  of this repository.
- The AI Host engine in `packaging/adi-ai` serves its overlay on
  `127.0.0.1` by default; keep it that way unless you understand the
  token settings documented in its README.
- AdiLive is unofficial and not affiliated with TikTok or ByteDance.
  Use it only with your own account and follow TikTok's terms.

## License

AdiLive is MIT-licensed (see `LICENSE`). Bundled third-party
components keep their own licenses; see `THIRD_PARTY_NOTICES.md` and
`packaging/adi-ai/THIRD_PARTY_NOTICES.md`.
