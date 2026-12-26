# AdiLive/Teddy local TTS fallback: Windows SAPI (System.Speech).
# Bundled with the app; no ffmpeg, no network, no API key needed.
# Inputs arrive via environment variables (never interpolated into
# the script), so chat text cannot break out into PowerShell:
#   TEDDY_TTS_TEXT     text to speak
#   TEDDY_TTS_OUTPUT   .wav file to write
#   TEDDY_TTS_CULTURE  preferred voice culture, e.g. id-ID
#   TEDDY_TTS_RATE     SAPI rate -10..10 (optional)
# Stdout: name of the voice actually used. Exit 1 + stderr on error.
$ErrorActionPreference = 'Stop'
try {
    $text = $env:TEDDY_TTS_TEXT
    $output = $env:TEDDY_TTS_OUTPUT
    if ([string]::IsNullOrWhiteSpace($text)) { throw 'TEDDY_TTS_TEXT kosong' }
    if ([string]::IsNullOrWhiteSpace($output)) { throw 'TEDDY_TTS_OUTPUT kosong' }

    Add-Type -AssemblyName System.Speech
    $synth = New-Object System.Speech.Synthesis.SpeechSynthesizer
    try {
        # Prefer a voice for the requested culture (id-ID), then any
        # voice for the same language, then the Windows default.
        # A missing Indonesian voice must not mean silence: the
        # default voice still speaks, just with another accent.
        $culture = $env:TEDDY_TTS_CULTURE
        if (-not [string]::IsNullOrWhiteSpace($culture)) {
            $voices = @($synth.GetInstalledVoices() | Where-Object { $_.Enabled })
            $pick = $voices | Where-Object { $_.VoiceInfo.Culture.Name -eq $culture } | Select-Object -First 1
            if (-not $pick) {
                $lang = ($culture -split '-')[0]
                $pick = $voices | Where-Object { $_.VoiceInfo.Culture.TwoLetterISOLanguageName -eq $lang } | Select-Object -First 1
            }
            if ($pick) { $synth.SelectVoice($pick.VoiceInfo.Name) }
        }
        $rate = 0
        if ([int]::TryParse($env:TEDDY_TTS_RATE, [ref]$rate)) {
            $synth.Rate = [Math]::Max(-10, [Math]::Min(10, $rate))
        }
        $synth.Volume = 100
        $dir = Split-Path -Parent $output
        if ($dir -and -not (Test-Path -LiteralPath $dir)) {
            New-Item -ItemType Directory -Path $dir -Force | Out-Null
        }
        $synth.SetOutputToWaveFile($output)
        $synth.Speak($text)
        $synth.SetOutputToNull()
        Write-Output $synth.Voice.Name
    } finally {
        $synth.Dispose()
    }
} catch {
    [Console]::Error.WriteLine("SAPI TTS gagal: $($_.Exception.Message)")
    exit 1
}
