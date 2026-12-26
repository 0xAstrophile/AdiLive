<#
.SYNOPSIS
  Build AdiLive-Setup.exe with NSIS (per-user installer).

.EXAMPLE
  .\packaging\build-installer.ps1
  .\packaging\build-installer.ps1 -Version 1.0.0

.NOTES
  Requires NSIS 3 (makensis.exe on PATH, or the default install folder).
  Version defaults to Cargo.toml and is passed to installer.nsi as
  /DAPP_VERSION, so the installer, uninstall entry, and file metadata
  always match the app version.
#>
[CmdletBinding()]
param(
    [string]$Version,
    [string]$ExePath = "target\x86_64-pc-windows-msvc\release\AdiLive.exe",
    [string]$OutFile = "dist\AdiLive-Setup.exe"
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
if (-not (Test-Path runtime\ffmpeg.exe) -or -not (Test-Path runtime\ffplay.exe) -or -not (Test-Path runtime\browser\chrome-headless-shell.exe) -or -not (Test-Path runtime\browser\LICENSE.headless_shell)) { throw 'Bundled runtime missing. Run packaging\fetch-ffmpeg.ps1 and packaging\fetch-browser.ps1 first.' }

if (-not $Version) {
    $cargo = Get-Content "Cargo.toml" -Raw
    if ($cargo -notmatch '(?ms)^\[package\].*?^version\s*=\s*"([^"]+)"') {
        throw "Could not read version from Cargo.toml; pass -Version explicitly."
    }
    $Version = $Matches[1]
}
if (-not (Test-Path $ExePath)) {
    throw "AdiLive.exe not found: $ExePath (build first: cargo build --release --target x86_64-pc-windows-msvc)"
}

$makensis = (Get-Command makensis -ErrorAction SilentlyContinue).Source
if (-not $makensis) {
    foreach ($candidate in @(
        "C:\Program Files (x86)\NSIS\makensis.exe",
        "C:\Program Files\NSIS\makensis.exe"
    )) {
        if (Test-Path $candidate) { $makensis = $candidate; break }
    }
}
if (-not $makensis) { throw "makensis.exe not found. Install NSIS 3: winget install NSIS.NSIS" }

New-Item -ItemType Directory -Force (Split-Path -Parent $OutFile) | Out-Null
& $makensis "/DAPP_VERSION=$Version" "/DSOURCE_EXE=$ExePath" "/DOUT_FILE=$OutFile" installer.nsi
if ($LASTEXITCODE -ne 0) { throw "makensis failed with exit code $LASTEXITCODE." }
if (-not (Test-Path $OutFile)) { throw "NSIS did not produce $OutFile." }
Write-Host "Installer: $OutFile (AdiLive $Version, per-user)"
