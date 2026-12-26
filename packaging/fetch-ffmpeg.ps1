$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
$url = 'https://www.gyan.dev/ffmpeg/builds/packages/ffmpeg-9.1-essentials_build.zip'
$sha256 = 'b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd'
$tmp = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid())
New-Item -ItemType Directory $tmp | Out-Null
try {
  $zip = Join-Path $tmp 'ffmpeg.zip'
  Invoke-WebRequest $url -OutFile $zip
  if ((Get-FileHash $zip -Algorithm SHA256).Hash.ToLower() -ne $sha256) { throw 'FFmpeg archive SHA-256 mismatch' }
  Expand-Archive $zip $tmp
  New-Item -ItemType Directory runtime -Force | Out-Null
  Copy-Item "$tmp\ffmpeg-9.1-essentials_build\bin\ffmpeg.exe" runtime\
  Copy-Item "$tmp\ffmpeg-9.1-essentials_build\bin\ffplay.exe" runtime\
  Copy-Item "$tmp\ffmpeg-9.1-essentials_build\LICENSE" runtime\FFMPEG-LICENSE.txt
  Copy-Item "$tmp\ffmpeg-9.1-essentials_build\README.txt" runtime\FFMPEG-README.txt
} finally { Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue }
