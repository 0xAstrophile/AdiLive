$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
$url = 'https://storage.googleapis.com/chrome-for-testing-public/131.0.6778.33/win64/chrome-headless-shell-win64.zip'
$sha256 = '279dbb854378d942e9cec813eca2873eeca738acfa7e556ced281e230c4f8bfc'
$tmp = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid())
New-Item -ItemType Directory $tmp | Out-Null
try {
  $zip = Join-Path $tmp 'browser.zip'
  Invoke-WebRequest $url -OutFile $zip
  if ((Get-FileHash $zip -Algorithm SHA256).Hash.ToLower() -ne $sha256) { throw 'Chromium archive SHA-256 mismatch' }
  Expand-Archive $zip $tmp
  $src = Join-Path $tmp 'chrome-headless-shell-win64'
  if (-not (Test-Path (Join-Path $src 'chrome-headless-shell.exe'))) { throw 'chrome-headless-shell.exe missing in archive' }
  if (Test-Path runtime\browser) { Remove-Item runtime\browser -Recurse -Force }
  New-Item -ItemType Directory runtime -Force | Out-Null
  Copy-Item $src runtime\browser -Recurse
  Get-ChildItem runtime\browser\locales -File -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -notin @('en-US.pak','id.pak') } | Remove-Item -Force
  Get-ChildItem runtime\browser\hyphen-data -File -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -ne 'hyph-en-us.hyb' } | Remove-Item -Force
  Remove-Item runtime\browser\PrivacySandboxAttestationsPreloaded -Recurse -Force -ErrorAction SilentlyContinue
  if (-not (Test-Path runtime\browser\chrome-headless-shell.exe)) { throw 'Bundled browser missing after fetch' }
  if (-not (Test-Path runtime\browser\LICENSE.headless_shell)) { throw 'Bundled browser license missing after fetch' }
} finally { Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue }
