# AdiLive/Teddy WAV playback without ffplay: System.Media.SoundPlayer
# plays synchronously to the default Windows output device, which is
# exactly what AdiLive's WASAPI desktop loopback captures into the
# mixer/stream. Path arrives via env var, never in the script text.
$ErrorActionPreference = 'Stop'
try {
    $file = $env:TEDDY_AUDIO_FILE
    if ([string]::IsNullOrWhiteSpace($file)) { throw 'TEDDY_AUDIO_FILE kosong' }
    $player = New-Object System.Media.SoundPlayer $file
    try {
        $player.Load()
        $player.PlaySync()
    } finally {
        $player.Dispose()
    }
} catch {
    [Console]::Error.WriteLine("Putar WAV gagal: $($_.Exception.Message)")
    exit 1
}
