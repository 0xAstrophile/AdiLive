<#
.SYNOPSIS
  Build the AdiLive portable ZIP (unzip and run, no installation).

.EXAMPLE
  .\packaging\make-portable.ps1
  .\packaging\make-portable.ps1 -Version 1.0.0 -ExePath target\x86_64-pc-windows-msvc\release\AdiLive.exe
  .\packaging\make-portable.ps1 -ExtraPath runtime

.NOTES
  Produces dist\AdiLive-Portable-v<Version>.zip containing a single
  AdiLive\ folder with AdiLive.exe, README, CHANGELOG, LICENSE,
  THIRD_PARTY_NOTICES, the icon, and any -ExtraPath items.
  Version defaults to the version in Cargo.toml.
#>
[CmdletBinding()]
param(
    [string]$Version,
    [string]$ExePath = "target\x86_64-pc-windows-msvc\release\AdiLive.exe",
    [string]$OutDir = "dist",
    [string[]]$ExtraPath = @()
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

$stage = Join-Path $env:TEMP "AdiLive-portable-$Version"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
$appDir = Join-Path $stage "AdiLive"
New-Item -ItemType Directory -Force $appDir | Out-Null

Copy-Item $ExePath (Join-Path $appDir "AdiLive.exe")
foreach ($doc in @("README.md", "CHANGELOG.md", "LICENSE", "THIRD_PARTY_NOTICES.md")) {
    if (Test-Path $doc) { Copy-Item $doc $appDir }
}
if (Test-Path "assets\icon.ico") { Copy-Item "assets\icon.ico" (Join-Path $appDir "AdiLive.ico") }
if (Test-Path "runtime") { Copy-Item "runtime" $appDir -Recurse }
foreach ($extra in $ExtraPath) {
    if (-not (Test-Path $extra)) { throw "ExtraPath not found: $extra" }
    Copy-Item $extra $appDir -Recurse
}
# Marker so the app can tell portable mode from an installed copy.
Set-Content (Join-Path $appDir "portable.txt") "AdiLive portable v$Version - settings live in the data folder next to AdiLive.exe." -Encoding ascii

New-Item -ItemType Directory -Force $OutDir | Out-Null
$zip = Join-Path $OutDir "AdiLive-Portable-v$Version.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path $appDir -DestinationPath $zip -CompressionLevel Optimal
Remove-Item $stage -Recurse -Force
Write-Host "Portable ZIP: $zip ($([math]::Round((Get-Item $zip).Length / 1MB, 2)) MB)"
