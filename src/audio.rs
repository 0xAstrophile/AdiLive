//! Audio engine asli AdiLive via subprocess ffmpeg.
//!
//! Jalur data (semua nyata, tanpa level simulasi):
//!
//! ```text
//! perangkat ──ffmpeg capture──▶ s16le 48 kHz stereo (pipe, per channel)
//!           ──mixer thread 10 ms──▶ gain/mute/balance, noise gate sederhana,
//!                                   compressor, limiter, master gain
//!           ├─▶ TCP 127.0.0.1:<port acak>  raw PCM s16le 48 kHz stereo
//!           │                              (untuk input audio recorder)
//!           └─▶ ffplay (opsional)          monitor ke output default OS
//! ```
//!
//! Kejujuran batasan:
//! - Windows memakai DirectShow (`-f dshow`). Audio desktop HANYA bisa
//!   ditangkap bila ada perangkat dshow seperti "Stereo Mix" atau virtual
//!   cable (mis. "CABLE Output") dan channel diarahkan ke perangkat itu
//!   (atau placeholder "Audio desktop" yang otomatis memilihnya bila ada).
//!   Ini BUKAN WASAPI loopback — ffmpeg dshow tidak menyediakan loopback,
//!   jadi tanpa Stereo Mix/virtual cable channel desktop tetap senyap dan
//!   [`AudioEngine::status`] mengatakannya apa adanya.
//! - Linux memakai PulseAudio/PipeWire (`-f pulse`, termasuk `.monitor`
//!   source untuk desktop) dengan fallback ALSA (`-f alsa`).
//! - `noise_suppression` per channel diterapkan sebagai noise gate
//!   sederhana (ambang -45 dBFS), bukan AI noise suppression.
//!   `echo_cancel` TIDAK diterapkan di jalur ffmpeg ini.
//! - Monitor ffplay selalu ke perangkat output default OS; pilihan
//!   perangkat monitor khusus tidak didukung jalur ini.
//! - Server TCP selalu mengirim PCM terus-menerus selama engine jalan
//!   (clock senyap 48 kHz bila tidak ada perangkat/channel yang bunyi),
//!   supaya recorder tidak kehilangan trek audio. Formatnya raw tanpa
//!   header: s16le, 48000 Hz, 2 channel. Recorder menyambung sebagai
//!   client TCP biasa, mis. input ffmpeg `-f s16le -ar 48000 -ac 2
//!   -i tcp://127.0.0.1:<port>` (lihat [`recorder_input_args`]).
//!
//! Contoh integrasi:
//!
//! ```ignore
//! let mut engine = audio::AudioEngine::new();
//! engine.sync_channels(state.mixer.clone());
//! engine.set_master(state.settings.master_gain_db);
//! engine.start()?;
//! let port = engine.port(); // Option<u16>, untuk recorder
//! // per frame UI: sync_channels(...) + set_master(...) murah bila tak berubah,
//! // engine.level(channel_id) untuk VU meter, engine.status() untuk teks status.
//! engine.stop(); // atau drop — subprocess ffmpeg/ffplay dibunuh.
//! ```

use crate::model::{AudioChannel, MonitorMode};
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: u32 = 2;
/// Satu blok mixer = 10 ms audio.
pub const BLOCK_FRAMES: usize = 480;
pub const BLOCK_BYTES: usize = BLOCK_FRAMES * CHANNELS as usize * 2;
/// Ambang noise gate sederhana (-45 dBFS dalam linear).
pub const GATE_THRESHOLD: f32 = 0.005_623;
/// Ambang compressor (-18 dBFS) dan rasionya.
pub const COMP_THRESHOLD: f32 = 0.125_893;
pub const COMP_RATIO: f32 = 4.0;
/// Ceiling limiter per channel (-1 dBFS) dan master (-0,3 dBFS).
pub const LIMITER_CEILING: f32 = 0.891_251;
pub const MASTER_CEILING: f32 = 0.966_051;

const MAX_QUEUED_BLOCKS: usize = 100; // 1 detik per channel, tertua dibuang
const MAX_TCP_CLIENTS: usize = 8;

// ------------------------------------------------------------------ types

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioBackend {
    /// Windows DirectShow.
    DShow,
    /// Linux PulseAudio / PipeWire-Pulse.
    Pulse,
    /// Linux ALSA.
    Alsa,
}

impl AudioBackend {
    pub fn label(self) -> &'static str {
        match self {
            AudioBackend::DShow => "DirectShow (Windows)",
            AudioBackend::Pulse => "PulseAudio/PipeWire (Linux)",
            AudioBackend::Alsa => "ALSA (Linux)",
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            AudioBackend::DShow => "dshow",
            AudioBackend::Pulse => "pulse",
            AudioBackend::Alsa => "alsa",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioDevice {
    /// Nama tampil (untuk dshow ini juga nama yang dipakai ffmpeg).
    pub name: String,
    /// Identitas yang diteruskan ke ffmpeg `-i` (nama dshow / source pulse / device alsa).
    pub id: String,
    pub backend: AudioBackend,
    /// True bila ini kandidat audio desktop: Stereo Mix, virtual cable,
    /// "What U Hear", atau `.monitor` source PulseAudio.
    pub is_desktop_candidate: bool,
}

impl AudioDevice {
    pub fn new(name: impl Into<String>, id: impl Into<String>, backend: AudioBackend) -> Self {
        let name = name.into();
        let id = id.into();
        let is_desktop_candidate = is_desktop_name(&name, &id);
        AudioDevice {
            name,
            id,
            backend,
            is_desktop_candidate,
        }
    }
}

/// Level terukur satu channel / master. `rms`/`peak` linear 0.0..=1.0,
/// `*_db` dalam dBFS dengan lantai -60.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AudioLevel {
    pub rms: f32,
    pub peak: f32,
    pub rms_db: f32,
    pub peak_db: f32,
}

impl AudioLevel {
    pub fn new(rms: f32, peak: f32) -> Self {
        let rms = rms.clamp(0.0, 1.0);
        let peak = peak.clamp(0.0, 1.0);
        AudioLevel {
            rms,
            peak,
            rms_db: linear_to_db(rms),
            peak_db: linear_to_db(peak),
        }
    }
    pub fn silent() -> Self {
        AudioLevel::new(0.0, 0.0)
    }
}

impl Default for AudioLevel {
    fn default() -> Self {
        AudioLevel::silent()
    }
}

#[derive(Clone, Debug)]
pub struct ChannelStatus {
    pub id: u64,
    pub name: String,
    /// Isi `AudioChannel.device` apa adanya (bisa placeholder).
    pub requested_device: String,
    /// Perangkat nyata yang sedang dicapture, bila ada.
    pub active_device: Option<String>,
    pub backend: Option<AudioBackend>,
    /// True hanya bila data PCM benar-benar diterima < 2 detik terakhir.
    pub capturing: bool,
    pub level: AudioLevel,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct AudioStatus {
    pub running: bool,
    pub ffmpeg: Option<PathBuf>,
    /// Port TCP PCM (127.0.0.1) selama engine jalan.
    pub port: Option<u16>,
    pub devices: Vec<AudioDevice>,
    pub channels: Vec<ChannelStatus>,
    /// Jumlah client TCP tersambung (recorder).
    pub clients: usize,
    pub monitor_enabled: bool,
    pub monitor_running: bool,
    pub master_gain_db: f32,
    pub master_level: AudioLevel,
    /// Ringkasan jujur siap tampil di UI (Indonesia).
    pub message: String,
}

// ------------------------------------------------------------- math (pure)

pub fn db_to_linear(db: f32) -> f32 {
    10f32.powf(db.clamp(-60.0, 24.0) / 20.0)
}

/// dBFS dari linear, lantai -60.
pub fn linear_to_db(x: f32) -> f32 {
    if x <= 0.000_001 {
        -60.0
    } else {
        (20.0 * x.log10()).clamp(-60.0, 0.0)
    }
}

/// Balance -1 (kiri penuh) .. 0 (tengah, kedua sisi 1.0) .. 1 (kanan penuh).
pub fn balance_gains(balance: f32) -> (f32, f32) {
    let b = balance.clamp(-1.0, 1.0);
    (1.0 - b.max(0.0), 1.0 + b.min(0.0))
}

/// Soft limiter: linear di bawah ceiling, mendekati 1.0 secara halus di
/// atasnya (tanh). Hasil tidak pernah melewati ±1.0.
pub fn soft_limit(x: f32, ceiling: f32) -> f32 {
    let ceiling = ceiling.clamp(0.1, 0.999);
    let ax = x.abs();
    if ax <= ceiling {
        x
    } else {
        let over = (ax - ceiling) / (1.0 - ceiling);
        x.signum() * (ceiling + (1.0 - ceiling) * over.tanh())
    }
}

/// Gain reduction compressor untuk envelope `env` (linear): 1.0 di bawah
/// ambang, di atasnya keluaran envelope dipetakan rasio [`COMP_RATIO`]:1.
pub fn compressor_gain(env: f32) -> f32 {
    if env <= COMP_THRESHOLD {
        1.0
    } else {
        let out = COMP_THRESHOLD + (env - COMP_THRESHOLD) / COMP_RATIO;
        (out / env).clamp(0.0, 1.0)
    }
}

/// Satu langkah noise gate per blok: attack cepat, release lambat.
pub fn gate_gain_update(current: f32, block_rms: f32, enabled: bool) -> f32 {
    if !enabled {
        return 1.0;
    }
    let target = if block_rms >= GATE_THRESHOLD { 1.0 } else { 0.0 };
    let coeff = if target > current { 0.6 } else { 0.08 };
    current + (target - current) * coeff
}

/// RMS + peak dari sampel float interleaved.
pub fn rms_peak(samples: &[f32]) -> (f32, f32) {
    if samples.is_empty() {
        return (0.0, 0.0);
    }
    let mut sum_sq = 0f64;
    let mut peak = 0f32;
    for &s in samples {
        sum_sq += (s as f64) * (s as f64);
        peak = peak.max(s.abs());
    }
    (((sum_sq / samples.len() as f64).sqrt() as f32), peak)
}

fn block_rms_i16(block: &[i16]) -> f32 {
    if block.is_empty() {
        return 0.0;
    }
    let sum_sq: f64 = block
        .iter()
        .map(|&s| {
            let f = s as f64 / 32768.0;
            f * f
        })
        .sum();
    (sum_sq / block.len() as f64).sqrt() as f32
}

#[derive(Clone, Debug)]
struct ChannelDsp {
    gate_gain: f32,
    comp_env: f32,
}

impl Default for ChannelDsp {
    fn default() -> Self {
        ChannelDsp {
            gate_gain: 1.0,
            comp_env: 0.0,
        }
    }
}

/// Proses satu blok satu channel: gate → compressor → gain → balance →
/// limiter. Mute menghasilkan senyap (level 0). Blok kosong/kurang dari
/// [`BLOCK_FRAMES`] diisi senyap. Hasil interleaved stereo float.
fn process_channel(block: &[i16], ch: &AudioChannel, dsp: &mut ChannelDsp) -> Vec<f32> {
    let mut out = vec![0f32; BLOCK_FRAMES * 2];
    if ch.muted {
        dsp.comp_env = 0.0;
        return out;
    }
    dsp.gate_gain = gate_gain_update(dsp.gate_gain, block_rms_i16(block), ch.noise_suppression);
    let gain = db_to_linear(ch.gain_db) * dsp.gate_gain;
    let (gl, gr) = balance_gains(ch.balance);
    // Release envelope compressor ~100 ms.
    const ENV_RELEASE: f32 = 0.999_79;
    for i in 0..BLOCK_FRAMES * 2 {
        let mut x = block.get(i).copied().unwrap_or(0) as f32 / 32768.0;
        if ch.compressor {
            dsp.comp_env = x.abs().max(dsp.comp_env * ENV_RELEASE);
            x *= compressor_gain(dsp.comp_env);
        }
        x *= gain * if i % 2 == 0 { gl } else { gr };
        if ch.limiter {
            x = soft_limit(x, LIMITER_CEILING);
        }
        out[i] = x;
    }
    out
}

struct MixOutput {
    program: Vec<i16>,
    monitor: Vec<i16>,
    levels: HashMap<u64, (f32, f32)>,
    master_level: (f32, f32),
}

/// Mix satu blok 10 ms dari blok tiap channel (yang tidak ada = senyap).
/// Routing monitor: Off → program saja; MonitorOnly → monitor saja;
/// MonitorAndOutput → keduanya. Master gain + soft limiter master
/// diterapkan ke program dan monitor.
fn mix_tick(
    channels: &[AudioChannel],
    blocks: &HashMap<u64, Vec<i16>>,
    master_gain_db: f32,
    dsp: &mut HashMap<u64, ChannelDsp>,
) -> MixOutput {
    let mut program = vec![0f32; BLOCK_FRAMES * 2];
    let mut monitor = vec![0f32; BLOCK_FRAMES * 2];
    let mut levels = HashMap::new();
    let empty: Vec<i16> = Vec::new();
    for ch in channels {
        let block = blocks.get(&ch.id).unwrap_or(&empty);
        let state = dsp.entry(ch.id).or_default();
        let processed = process_channel(block, ch, state);
        levels.insert(ch.id, rms_peak(&processed));
        let (to_program, to_monitor) = match ch.monitor {
            MonitorMode::Off => (true, false),
            MonitorMode::MonitorOnly => (false, true),
            MonitorMode::MonitorAndOutput => (true, true),
        };
        if to_program {
            for (dst, src) in program.iter_mut().zip(&processed) {
                *dst += src;
            }
        }
        if to_monitor {
            for (dst, src) in monitor.iter_mut().zip(&processed) {
                *dst += src;
            }
        }
    }
    let master = db_to_linear(master_gain_db.clamp(-60.0, 12.0));
    let finish = |buf: &[f32]| -> Vec<i16> {
        buf.iter()
            .map(|&x| {
                let y = soft_limit(x * master, MASTER_CEILING);
                (y.clamp(-1.0, 1.0) * 32767.0).round() as i16
            })
            .collect()
    };
    let program_i16 = finish(&program);
    let monitor_i16 = finish(&monitor);
    let master_level = rms_peak(
        &program_i16
            .iter()
            .map(|&s| s as f32 / 32768.0)
            .collect::<Vec<_>>(),
    );
    MixOutput {
        program: program_i16,
        monitor: monitor_i16,
        levels,
        master_level,
    }
}

fn pcm_bytes(samples: &[i16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() * 2);
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

// --------------------------------------------------------- device parsing

/// Apakah nama/id perangkat menandakan audio desktop (Stereo Mix,
/// virtual cable, monitor source, …).
pub fn is_desktop_name(name: &str, id: &str) -> bool {
    let hay = format!("{} {}", name.to_lowercase(), id.to_lowercase());
    [
        "stereo mix",
        "virtual cable",
        "cable output",
        "what u hear",
        "wave out mix",
        "monitor of",
        ".monitor",
        "vb-audio",
        "voicemeeter output",
    ]
    .iter()
    .any(|needle| hay.contains(needle))
}

/// Parse keluaran `ffmpeg -list_devices true -f dshow -i dummy` (stderr).
/// Mendukung format lama (section "DirectShow audio devices") dan baru
/// (sufiks `(audio)`/`(video)` per baris). Baris "Alternative name"
/// dilewati; perangkat video tidak ikut.
pub fn parse_dshow_devices(text: &str) -> Vec<AudioDevice> {
    #[derive(PartialEq)]
    enum Section {
        None,
        Video,
        Audio,
    }
    let mut section = Section::None;
    let mut out: Vec<AudioDevice> = Vec::new();
    for raw in text.lines() {
        // Buang prefix "[dshow @ 000001...] ".
        let line = match raw.find("] ") {
            Some(i) if raw.starts_with('[') => raw[i + 2..].trim(),
            _ => raw.trim(),
        };
        if line.contains("DirectShow audio devices") {
            section = Section::Audio;
            continue;
        }
        if line.contains("DirectShow video devices") {
            section = Section::Video;
            continue;
        }
        if line.starts_with("Alternative name") {
            continue;
        }
        let Some(start) = line.find('"') else { continue };
        let Some(end_rel) = line[start + 1..].find('"') else {
            continue;
        };
        let name = &line[start + 1..start + 1 + end_rel];
        if name.is_empty() {
            continue;
        }
        let suffix = &line[start + 1 + end_rel + 1..];
        let is_audio = if suffix.contains("(audio)") {
            true
        } else if suffix.contains("(video)") {
            false
        } else {
            section == Section::Audio
        };
        if is_audio && !out.iter().any(|d| d.name == name) {
            out.push(AudioDevice::new(name, name, AudioBackend::DShow));
        }
    }
    out
}

/// Parse `pactl list short sources`: kolom tab
/// `index \t name \t driver \t sample-spec \t state`.
pub fn parse_pactl_sources(text: &str) -> Vec<AudioDevice> {
    let mut out = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 2 {
            continue;
        }
        let id = fields[1].trim();
        if id.is_empty() || out.iter().any(|d: &AudioDevice| d.id == id) {
            continue;
        }
        out.push(AudioDevice::new(id, id, AudioBackend::Pulse));
    }
    out
}

/// Parse `arecord -L`: baris tak menjorok = id device, baris menjorok
/// berikutnya = deskripsi. Device `null` (buang audio) dilewati.
pub fn parse_arecord_devices(text: &str) -> Vec<AudioDevice> {
    let mut out: Vec<AudioDevice> = Vec::new();
    let mut pending: Option<String> = None;
    let flush = |pending: &mut Option<String>, desc: Option<&str>, out: &mut Vec<AudioDevice>| {
        if let Some(id) = pending.take() {
            if id != "null" && !out.iter().any(|d| d.id == id) {
                let name = desc
                    .map(|d| d.trim().to_string())
                    .filter(|d| !d.is_empty())
                    .unwrap_or_else(|| id.clone());
                out.push(AudioDevice::new(name, id, AudioBackend::Alsa));
            }
        }
    };
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if line.starts_with(|c: char| c.is_whitespace()) {
            if pending.is_some() {
                flush(&mut pending, Some(line.trim()), &mut out);
            }
        } else {
            flush(&mut pending, None, &mut out);
            pending = Some(line.trim().to_string());
        }
    }
    flush(&mut pending, None, &mut out);
    out
}

/// Parse `ffmpeg -sources pulse|alsa`. Baris data berbentuk
/// `  <id> [<deskripsi>]` atau `  <id> <deskripsi>` setelah baris header
/// "Auto-detected sources for …". Baris error dilewati.
pub fn parse_ffmpeg_sources(text: &str, backend: AudioBackend) -> Vec<AudioDevice> {
    let mut out: Vec<AudioDevice> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty()
            || line.starts_with("Auto-detected")
            || line.to_lowercase().contains("cannot list")
            || line.to_lowercase().contains("error")
        {
            continue;
        }
        let (id, desc) = match line.split_once(char::is_whitespace) {
            Some((id, rest)) => (
                id.trim().trim_matches('"').to_string(),
                rest.trim()
                    .trim_start_matches('[')
                    .trim_end_matches(']')
                    .trim()
                    .to_string(),
            ),
            None => (line.trim_matches('"').to_string(), String::new()),
        };
        if id.is_empty() || out.iter().any(|d| d.id == id) {
            continue;
        }
        let name = if desc.is_empty() { id.clone() } else { desc };
        out.push(AudioDevice::new(name, id, backend));
    }
    out
}

fn find_program(name: &str) -> Option<PathBuf> {
    let exe = if cfg!(windows) && !name.ends_with(".exe") {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join(&exe);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

fn no_window(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// Jalankan perintah, kembalikan stdout+stderr gabungan. None bila gagal
/// spawn atau melewati timeout (proses dibunuh).
fn run_capture(program: &PathBuf, args: &[&str], timeout: Duration) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = no_window(&mut cmd).spawn().ok()?;
    let mut out_pipe = child.stdout.take()?;
    let mut err_pipe = child.stderr.take()?;
    let out_thread = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out_pipe.read_to_string(&mut s);
        s
    });
    let err_thread = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err_pipe.read_to_string(&mut s);
        s
    });
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() > deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => break,
        }
    }
    let stdout = out_thread.join().unwrap_or_default();
    let stderr = err_thread.join().unwrap_or_default();
    Some(format!("{stdout}\n{stderr}"))
}

/// Enumerasi perangkat audio capture yang benar-benar ada.
///
/// - Windows: `ffmpeg -list_devices true -f dshow -i dummy` di-parse.
///   Err bila ffmpeg tidak ada / tidak ada perangkat audio dshow.
/// - Linux: gabungan `ffmpeg -sources pulse`, `pactl list short sources`
///   (bila ada), `ffmpeg -sources alsa`, `arecord -L` (bila ada), ditambah
///   entri `default` PulseAudio dan ALSA (nama input sah untuk ffmpeg;
///   capture-nya sendiri yang akan error jujur bila server tidak jalan).
pub fn list_devices() -> Result<Vec<AudioDevice>, String> {
    #[cfg(windows)]
    {
        let ffmpeg = crate::recording::find_ffmpeg()
            .ok_or_else(|| "ffmpeg tidak ditemukan di PATH — enumerasi dshow tidak bisa jalan.".to_string())?;
        let text = run_capture(
            &ffmpeg,
            &["-hide_banner", "-list_devices", "true", "-f", "dshow", "-i", "dummy"],
            Duration::from_secs(6),
        )
        .ok_or_else(|| "gagal menjalankan ffmpeg untuk enumerasi dshow.".to_string())?;
        let devices = parse_dshow_devices(&text);
        if devices.is_empty() {
            return Err(
                "tidak ada perangkat audio DirectShow yang terdeteksi ffmpeg.".to_string(),
            );
        }
        Ok(devices)
    }
    #[cfg(not(windows))]
    {
        let push_all = |list: Vec<AudioDevice>, devices: &mut Vec<AudioDevice>| {
            for d in list {
                if d.id != "null"
                    && !devices
                        .iter()
                        .any(|e| e.backend == d.backend && e.id == d.id)
                {
                    devices.push(d);
                }
            }
        };
        let ffmpeg = crate::recording::find_ffmpeg();
        let mut pulse: Vec<AudioDevice> = Vec::new();
        if let Some(ffmpeg) = &ffmpeg {
            if let Some(text) = run_capture(
                ffmpeg,
                &["-hide_banner", "-sources", "pulse"],
                Duration::from_secs(3),
            ) {
                push_all(parse_ffmpeg_sources(&text, AudioBackend::Pulse), &mut pulse);
            }
        }
        if let Some(pactl) = find_program("pactl") {
            if let Some(text) = run_capture(
                &pactl,
                &["list", "short", "sources"],
                Duration::from_secs(3),
            ) {
                push_all(parse_pactl_sources(&text), &mut pulse);
            }
        }
        let mut alsa: Vec<AudioDevice> = Vec::new();
        if let Some(ffmpeg) = &ffmpeg {
            if let Some(text) = run_capture(
                ffmpeg,
                &["-hide_banner", "-sources", "alsa"],
                Duration::from_secs(3),
            ) {
                push_all(parse_ffmpeg_sources(&text, AudioBackend::Alsa), &mut alsa);
            }
        }
        if let Some(arecord) = find_program("arecord") {
            if let Some(text) = run_capture(&arecord, &["-L"], Duration::from_secs(3)) {
                push_all(parse_arecord_devices(&text), &mut alsa);
            }
        }
        // "default" adalah nama input sah untuk kedua backend. Urutan
        // menentukan pilihan otomatis mikrofon: backend yang enumerasinya
        // benar-benar menghasilkan perangkat didahulukan (mesin ALSA-only
        // tidak diarahkan ke PulseAudio yang servernya tidak jalan).
        let pulse_default = AudioDevice::new(
            "Default (PulseAudio/PipeWire)",
            "default",
            AudioBackend::Pulse,
        );
        let alsa_default = AudioDevice::new("Default (ALSA)", "default", AudioBackend::Alsa);
        let mut devices: Vec<AudioDevice> = Vec::new();
        if !pulse.is_empty() {
            push_all(pulse, &mut devices);
            push_all(vec![pulse_default], &mut devices);
            push_all(alsa, &mut devices);
            push_all(vec![alsa_default], &mut devices);
        } else {
            push_all(alsa, &mut devices);
            push_all(vec![alsa_default], &mut devices);
            push_all(vec![pulse_default], &mut devices);
        }
        Ok(devices)
    }
}

// ------------------------------------------------------ device resolution

fn os_default_backend() -> AudioBackend {
    if cfg!(windows) {
        AudioBackend::DShow
    } else {
        AudioBackend::Pulse
    }
}

/// Placeholder bawaan model/UI yang bukan nama perangkat nyata.
fn is_placeholder(device: &str) -> bool {
    matches!(
        device.trim().to_lowercase().as_str(),
        ""
            | "mikrofon bawaan"
            | "mikrofon"
            | "microphone"
            | "audio desktop"
            | "desktop audio"
            | "soundboard adilive"
            | "soundboard"
            | "phone cast"
            | "perangkat audio"
            | "headphone"
    )
}

struct Resolved {
    device: AudioDevice,
    note: String,
}

fn resolve_internal(channel: &AudioChannel, devices: &[AudioDevice]) -> Result<Resolved, String> {
    let wanted = channel.device.trim();
    // 1) Cocok persis dengan perangkat terenumerasi (id atau nama).
    if !wanted.is_empty() {
        if let Some(d) = devices
            .iter()
            .find(|d| d.id.eq_ignore_ascii_case(wanted) || d.name.eq_ignore_ascii_case(wanted))
        {
            return Ok(Resolved {
                device: d.clone(),
                note: "dipilih".into(),
            });
        }
    }
    let hint = format!("{} {}", channel.name.to_lowercase(), wanted.to_lowercase());
    let wants_desktop = hint.contains("desktop")
        || hint.contains("stereo mix")
        || hint.contains("virtual cable")
        || hint.contains("monitor");
    if is_placeholder(wanted) {
        // 2) Placeholder desktop: hanya Stereo Mix / virtual cable /
        //    monitor source bila memang ada — tidak mengarang loopback.
        if wants_desktop {
            if let Some(d) = devices.iter().find(|d| d.is_desktop_candidate) {
                return Ok(Resolved {
                    device: d.clone(),
                    note: "otomatis (kandidat desktop)".into(),
                });
            }
            return Err(if cfg!(windows) {
                "tidak ada perangkat dshow Stereo Mix / virtual cable — audio desktop \
                 tidak bisa ditangkap (ini bukan WASAPI loopback). Aktifkan Stereo Mix \
                 atau pasang virtual cable, lalu pilih perangkatnya."
                    .to_string()
            } else {
                "tidak ada monitor source PulseAudio untuk audio desktop.".to_string()
            });
        }
        // 3) Placeholder soundboard / phone cast: tidak ada perangkat nyata.
        if hint.contains("soundboard") || hint.contains("phone") {
            return Err(
                "channel ini tidak punya perangkat capture nyata (soundboard/phone cast \
                 belum terhubung) — channel senyap."
                    .to_string(),
            );
        }
        // 4) Placeholder mikrofon: perangkat non-desktop pertama
        //    (di Linux ini source PulseAudio nyata atau "default").
        if let Some(d) = devices.iter().find(|d| !d.is_desktop_candidate) {
            return Ok(Resolved {
                device: d.clone(),
                note: "otomatis (mikrofon)".into(),
            });
        }
        return Err("tidak ada perangkat mikrofon yang terdeteksi.".to_string());
    }
    // 5) Nama non-placeholder yang tidak ada di enumerasi: pakai apa adanya
    //    (user mengetik nama perangkat nyata); ffmpeg yang menilai.
    Ok(Resolved {
        device: AudioDevice::new(wanted, wanted, os_default_backend()),
        note: "nama dipakai apa adanya".into(),
    })
}

/// Perangkat nyata yang akan dicapture untuk channel ini, atau alasan
/// jujur kenapa channel akan senyap.
pub fn resolve_device(
    channel: &AudioChannel,
    devices: &[AudioDevice],
) -> Result<AudioDevice, String> {
    resolve_internal(channel, devices).map(|r| r.device)
}

/// Argumen ffmpeg capture satu perangkat → s16le 48 kHz stereo ke pipe.
pub fn capture_args(device: &AudioDevice) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-thread_queue_size".into(),
        "512".into(),
    ];
    match device.backend {
        AudioBackend::DShow => args.extend([
            "-f".into(),
            "dshow".into(),
            "-audio_buffer_size".into(),
            "50".into(),
            "-i".into(),
            format!("audio={}", device.id),
        ]),
        AudioBackend::Pulse => args.extend([
            "-f".into(),
            "pulse".into(),
            "-sample_rate".into(),
            SAMPLE_RATE.to_string(),
            "-channels".into(),
            CHANNELS.to_string(),
            "-fragment_size".into(),
            BLOCK_BYTES.to_string(),
            "-i".into(),
            device.id.clone(),
        ]),
        AudioBackend::Alsa => args.extend([
            "-f".into(),
            "alsa".into(),
            "-sample_rate".into(),
            SAMPLE_RATE.to_string(),
            "-i".into(),
            device.id.clone(),
        ]),
    }
    args.extend([
        "-vn".into(),
        "-ac".into(),
        CHANNELS.to_string(),
        "-ar".into(),
        SAMPLE_RATE.to_string(),
        "-f".into(),
        "s16le".into(),
        "pipe:1".into(),
    ]);
    args
}

/// Argumen input ffmpeg recorder untuk menyambung ke server PCM engine.
pub fn recorder_input_args(port: u16) -> Vec<String> {
    vec![
        "-f".into(),
        "s16le".into(),
        "-ar".into(),
        SAMPLE_RATE.to_string(),
        "-ac".into(),
        CHANNELS.to_string(),
        "-i".into(),
        format!("tcp://127.0.0.1:{port}"),
    ]
}

/// Argumen ffplay monitor: baca raw PCM dari stdin, tanpa jendela.
pub fn monitor_args() -> Vec<String> {
    vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-nodisp".into(),
        "-autoexit".into(),
        "-f".into(),
        "s16le".into(),
        "-ar".into(),
        SAMPLE_RATE.to_string(),
        "-ac".into(),
        CHANNELS.to_string(),
        "-i".into(),
        "pipe:0".into(),
    ]
}

fn find_ffplay(ffmpeg: Option<&PathBuf>) -> Option<PathBuf> {
    if let Some(ff) = ffmpeg {
        if let Some(dir) = ff.parent() {
            let exe = if cfg!(windows) { "ffplay.exe" } else { "ffplay" };
            let cand = dir.join(exe);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    find_program("ffplay")
}

// ----------------------------------------------------------------- engine

#[derive(Clone, Copy)]
struct LevelState {
    rms: f32,
    peak: f32,
    peak_hold: f32,
    updated: Option<Instant>,
}

impl LevelState {
    fn silent() -> Self {
        LevelState {
            rms: 0.0,
            peak: 0.0,
            peak_hold: 0.0,
            updated: None,
        }
    }
    fn update(&mut self, rms: f32, peak: f32) {
        self.rms = rms;
        self.peak = peak;
        // Peak-hold meluruh ~20 dB/detik di antara blok.
        let decayed = match self.updated {
            Some(t) => self.peak_hold * 10f32.powf(-t.elapsed().as_secs_f32()),
            None => 0.0,
        };
        self.peak_hold = decayed.max(peak);
        self.updated = Some(Instant::now());
    }
    fn to_level(&self) -> AudioLevel {
        match self.updated {
            Some(t) if t.elapsed() <= Duration::from_millis(500) => {
                let hold = self.peak_hold * 10f32.powf(-t.elapsed().as_secs_f32());
                AudioLevel::new(self.rms, self.peak.max(hold))
            }
            _ => AudioLevel::silent(),
        }
    }
}

struct ActiveInfo {
    device_name: String,
    backend: AudioBackend,
    note: String,
    since: Instant,
}

struct Shared {
    channels: Vec<AudioChannel>,
    master_gain_db: f32,
    levels: HashMap<u64, LevelState>,
    master_level: LevelState,
    errors: HashMap<u64, String>,
    active: HashMap<u64, ActiveInfo>,
    last_data: HashMap<u64, Instant>,
    devices: Vec<AudioDevice>,
    ffmpeg: Option<PathBuf>,
    enum_error: Option<String>,
    monitor_enabled: bool,
    monitor_error: Option<String>,
    monitor_tx: Option<SyncSender<Vec<u8>>>,
    running: bool,
    port: Option<u16>,
}

impl Shared {
    fn new() -> Self {
        Shared {
            channels: Vec::new(),
            master_gain_db: 0.0,
            levels: HashMap::new(),
            master_level: LevelState::silent(),
            errors: HashMap::new(),
            active: HashMap::new(),
            last_data: HashMap::new(),
            devices: Vec::new(),
            ffmpeg: None,
            enum_error: None,
            monitor_enabled: false,
            monitor_error: None,
            monitor_tx: None,
            running: false,
            port: None,
        }
    }
}

type Queues = Arc<Mutex<HashMap<u64, VecDeque<Vec<i16>>>>>;
type Clients = Arc<Mutex<Vec<TcpStream>>>;

struct CaptureHandle {
    key: String,
    child: Arc<Mutex<Child>>,
    reader: Option<std::thread::JoinHandle<()>>,
    stderr_thread: Option<std::thread::JoinHandle<()>>,
}

fn kill_capture(mut handle: CaptureHandle) {
    if let Ok(mut child) = handle.child.lock() {
        let _ = child.kill();
        let _ = child.wait();
    }
    if let Some(t) = handle.reader.take() {
        let _ = t.join();
    }
    if let Some(t) = handle.stderr_thread.take() {
        let _ = t.join();
    }
}

fn channels_equal(a: &[AudioChannel], b: &[AudioChannel]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.id == y.id
                && x.name == y.name
                && x.device == y.device
                && x.gain_db == y.gain_db
                && x.muted == y.muted
                && x.monitor == y.monitor
                && x.balance == y.balance
                && x.noise_suppression == y.noise_suppression
                && x.echo_cancel == y.echo_cancel
                && x.compressor == y.compressor
                && x.limiter == y.limiter
        })
}

pub struct AudioEngine {
    shared: Arc<Mutex<Shared>>,
    queues: Queues,
    clients: Clients,
    stop: Arc<AtomicBool>,
    captures: HashMap<u64, CaptureHandle>,
    mixer_thread: Option<std::thread::JoinHandle<()>>,
    accept_thread: Option<std::thread::JoinHandle<()>>,
    monitor_child: Option<Child>,
    monitor_writer: Option<std::thread::JoinHandle<()>>,
    running: bool,
}

impl Default for AudioEngine {
    fn default() -> Self {
        AudioEngine::new()
    }
}

impl AudioEngine {
    pub fn new() -> Self {
        AudioEngine {
            shared: Arc::new(Mutex::new(Shared::new())),
            queues: Arc::new(Mutex::new(HashMap::new())),
            clients: Arc::new(Mutex::new(Vec::new())),
            stop: Arc::new(AtomicBool::new(false)),
            captures: HashMap::new(),
            mixer_thread: None,
            accept_thread: None,
            monitor_child: None,
            monitor_writer: None,
            running: false,
        }
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    /// Port TCP PCM selama jalan; None bila berhenti.
    pub fn port(&self) -> Option<u16> {
        self.shared.lock().ok().and_then(|s| s.port)
    }

    pub fn pcm_tcp_url(&self) -> Option<String> {
        self.port().map(|p| format!("tcp://127.0.0.1:{p}"))
    }

    pub fn devices(&self) -> Vec<AudioDevice> {
        self.shared
            .lock()
            .map(|s| s.devices.clone())
            .unwrap_or_default()
    }

    /// Enumerasi ulang perangkat. Bila engine jalan, capture di-respawn
    /// agar resolusi placeholder mengikuti perangkat terbaru.
    pub fn refresh_devices(&mut self) -> Result<Vec<AudioDevice>, String> {
        let devices = list_devices()?;
        if let Ok(mut s) = self.shared.lock() {
            s.devices = devices.clone();
            s.enum_error = None;
            s.ffmpeg = crate::recording::find_ffmpeg();
        }
        if self.running {
            let channels = self
                .shared
                .lock()
                .map(|s| s.channels.clone())
                .unwrap_or_default();
            for ch in &channels {
                if let Some(handle) = self.captures.remove(&ch.id) {
                    kill_capture(handle);
                }
                self.spawn_capture(ch);
            }
        }
        Ok(devices)
    }

    /// Sinkronkan daftar channel mixer (clone dari state UI). Aman
    /// dipanggil tiap frame: tanpa perubahan tidak ada kerja; perubahan
    /// gain/mute/balance/filter/monitor langsung berlaku di mixer tanpa
    /// respawn; hanya channel baru / ganti nama-perangkat yang
    /// (di)spawn capture-nya, channel terhapus capture-nya dibunuh.
    pub fn sync_channels(&mut self, channels: Vec<AudioChannel>) {
        let old: Vec<AudioChannel> = match self.shared.lock() {
            Ok(s) => s.channels.clone(),
            Err(_) => return,
        };
        if channels_equal(&old, &channels) {
            return;
        }
        if let Ok(mut s) = self.shared.lock() {
            s.channels = channels.clone();
            let ids: Vec<u64> = channels.iter().map(|c| c.id).collect();
            s.levels.retain(|id, _| ids.contains(id));
            s.errors.retain(|id, _| ids.contains(id));
            s.active.retain(|id, _| ids.contains(id));
            s.last_data.retain(|id, _| ids.contains(id));
        }
        if !self.running {
            return;
        }
        // Channel terhapus -> bunuh capture.
        let new_ids: Vec<u64> = channels.iter().map(|c| c.id).collect();
        let removed: Vec<u64> = self
            .captures
            .keys()
            .filter(|id| !new_ids.contains(id))
            .copied()
            .collect();
        for id in removed {
            if let Some(handle) = self.captures.remove(&id) {
                kill_capture(handle);
            }
            if let Ok(mut q) = self.queues.lock() {
                q.remove(&id);
            }
        }
        // Channel baru / nama+perangkat berubah -> (re)spawn capture.
        for ch in &channels {
            let key = capture_key(ch);
            let needs_spawn = match self.captures.get(&ch.id) {
                Some(handle) => handle.key != key,
                None => {
                    // Belum ada capture: spawn bila resolusi sebelumnya
                    // gagal karena perangkat (mis. baru dicolok) hanya
                    // bila nama/perangkat berubah dari sinkron terakhir.
                    !old.iter().any(|o| o.id == ch.id && capture_key(o) == key)
                }
            };
            if needs_spawn {
                if let Some(handle) = self.captures.remove(&ch.id) {
                    kill_capture(handle);
                }
                self.spawn_capture(ch);
            }
        }
    }

    pub fn set_master(&mut self, gain_db: f32) {
        if let Ok(mut s) = self.shared.lock() {
            s.master_gain_db = gain_db.clamp(-60.0, 12.0);
        }
    }

    pub fn master_gain_db(&self) -> f32 {
        self.shared.lock().map(|s| s.master_gain_db).unwrap_or(0.0)
    }

    /// Level terukur channel (post gain/mute/balance/filter, pre-master).
    /// Channel tak dikenal / belum ada data → senyap.
    pub fn level(&self, id: u64) -> AudioLevel {
        self.shared
            .lock()
            .ok()
            .and_then(|s| s.levels.get(&id).map(|l| l.to_level()))
            .unwrap_or_default()
    }

    pub fn master_level(&self) -> AudioLevel {
        self.shared
            .lock()
            .map(|s| s.master_level.to_level())
            .unwrap_or_default()
    }

    pub fn monitor_enabled(&self) -> bool {
        self.shared.lock().map(|s| s.monitor_enabled).unwrap_or(false)
    }

    /// Aktif/nonaktifkan monitor ffplay (output default OS). Bila engine
    /// belum jalan, pilihan disimpan dan diterapkan saat `start`.
    pub fn set_monitor_enabled(&mut self, enabled: bool) -> Result<(), String> {
        if let Ok(mut s) = self.shared.lock() {
            s.monitor_enabled = enabled;
            if !enabled {
                s.monitor_error = None;
            }
        }
        if !self.running {
            return Ok(());
        }
        if enabled {
            self.spawn_monitor()
        } else {
            self.stop_monitor();
            Ok(())
        }
    }

    /// Mulai engine: bind TCP PCM 127.0.0.1 port acak, enumerasi
    /// perangkat, spawn capture ffmpeg per channel, mixer clock 10 ms.
    /// Kegagalan capture per channel TIDAK menggagalkan start — channel
    /// itu senyap, alasannya di [`AudioEngine::status`], dan clock PCM
    /// tetap jalan agar recorder punya trek audio. Err hanya bila bind
    /// TCP gagal.
    pub fn start(&mut self) -> Result<(), String> {
        if self.running {
            return Ok(());
        }
        self.stop.store(false, Ordering::Relaxed);
        let ffmpeg = crate::recording::find_ffmpeg();
        let (devices, enum_error) = match list_devices() {
            Ok(d) => (d, None),
            Err(e) => (Vec::new(), Some(e)),
        };
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .map_err(|e| format!("gagal bind server PCM 127.0.0.1: {e}"))?;
        let port = listener
            .local_addr()
            .map(|a| a.port())
            .map_err(|e| format!("gagal membaca port PCM: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("gagal set nonblocking server PCM: {e}"))?;

        let channels = {
            let mut s = self
                .shared
                .lock()
                .map_err(|_| "state audio terkunci rusak".to_string())?;
            s.ffmpeg = ffmpeg;
            s.devices = devices;
            s.enum_error = enum_error;
            s.levels.clear();
            s.errors.clear();
            s.active.clear();
            s.last_data.clear();
            s.master_level = LevelState::silent();
            s.running = true;
            s.port = Some(port);
            s.channels.clone()
        };
        self.running = true;

        // Accept thread recorder.
        {
            let clients = Arc::clone(&self.clients);
            let stop = Arc::clone(&self.stop);
            self.accept_thread = Some(std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let _ = stream.set_nodelay(true);
                            let _ = stream.set_write_timeout(Some(Duration::from_millis(50)));
                            if let Ok(mut list) = clients.lock() {
                                if list.len() < MAX_TCP_CLIENTS {
                                    list.push(stream);
                                }
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(20));
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(50)),
                    }
                }
            }));
        }

        // Mixer thread (clock PCM).
        {
            let shared = Arc::clone(&self.shared);
            let queues = Arc::clone(&self.queues);
            let clients = Arc::clone(&self.clients);
            let stop = Arc::clone(&self.stop);
            self.mixer_thread = Some(std::thread::spawn(move || {
                mixer_loop(shared, queues, clients, stop);
            }));
        }

        for ch in &channels {
            self.spawn_capture(ch);
        }
        if self.monitor_enabled() {
            // Gagal monitor tidak menggagalkan engine; status mencatatnya.
            let _ = self.spawn_monitor();
        }
        Ok(())
    }

    /// Berhenti total: bunuh capture ffmpeg + ffplay, tutup TCP, join
    /// thread. Idempotent; Drop memanggil ini juga.
    pub fn stop(&mut self) {
        if !self.running
            && self.mixer_thread.is_none()
            && self.accept_thread.is_none()
            && self.captures.is_empty()
            && self.monitor_child.is_none()
        {
            return;
        }
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(mut s) = self.shared.lock() {
            s.running = false;
            s.port = None;
        }
        let captures: Vec<CaptureHandle> = self.captures.drain().map(|(_, h)| h).collect();
        for handle in captures {
            kill_capture(handle);
        }
        if let Some(t) = self.mixer_thread.take() {
            let _ = t.join();
        }
        if let Some(t) = self.accept_thread.take() {
            let _ = t.join();
        }
        if let Ok(mut list) = self.clients.lock() {
            for stream in list.drain(..) {
                let _ = stream.shutdown(Shutdown::Both);
            }
        }
        self.stop_monitor();
        if let Ok(mut s) = self.shared.lock() {
            s.active.clear();
            s.last_data.clear();
        }
        if let Ok(mut q) = self.queues.lock() {
            q.clear();
        }
        self.running = false;
    }

    pub fn status(&self) -> AudioStatus {
        let clients = self.clients.lock().map(|c| c.len()).unwrap_or(0);
        let monitor_running = self
            .shared
            .lock()
            .map(|s| s.monitor_tx.is_some())
            .unwrap_or(false);
        let s = match self.shared.lock() {
            Ok(s) => s,
            Err(_) => {
                return AudioStatus {
                    running: false,
                    ffmpeg: None,
                    port: None,
                    devices: Vec::new(),
                    channels: Vec::new(),
                    clients,
                    monitor_enabled: false,
                    monitor_running: false,
                    master_gain_db: 0.0,
                    master_level: AudioLevel::silent(),
                    message: "State audio terkunci rusak.".into(),
                }
            }
        };
        let now = Instant::now();
        let channels: Vec<ChannelStatus> = s
            .channels
            .iter()
            .map(|ch| {
                let active = s.active.get(&ch.id);
                let capturing = s.running
                    && active.is_some()
                    && s.last_data
                        .get(&ch.id)
                        .map(|t| now.duration_since(*t) <= Duration::from_secs(2))
                        .unwrap_or(false);
                let mut error = s.errors.get(&ch.id).cloned();
                if error.is_none() && s.running {
                    if let Some(info) = active {
                        if !capturing && now.duration_since(info.since) > Duration::from_secs(2) {
                            error = Some(format!(
                                "capture {} ({}) belum mengirim data — perangkat mungkin sibuk/dipakai aplikasi lain.",
                                info.device_name,
                                info.backend.as_str()
                            ));
                        }
                    }
                }
                ChannelStatus {
                    id: ch.id,
                    name: ch.name.clone(),
                    requested_device: ch.device.clone(),
                    active_device: active.map(|a| a.device_name.clone()),
                    backend: active.map(|a| a.backend),
                    capturing,
                    level: s
                        .levels
                        .get(&ch.id)
                        .map(|l| l.to_level())
                        .unwrap_or_default(),
                    error,
                }
            })
            .collect();
        let message = build_status_message(&s, &channels, clients, monitor_running);
        AudioStatus {
            running: s.running,
            ffmpeg: s.ffmpeg.clone(),
            port: s.port,
            devices: s.devices.clone(),
            channels,
            clients,
            monitor_enabled: s.monitor_enabled,
            monitor_running,
            master_gain_db: s.master_gain_db,
            master_level: s.master_level.to_level(),
            message,
        }
    }

    fn spawn_capture(&mut self, ch: &AudioChannel) {
        let (devices, ffmpeg) = match self.shared.lock() {
            Ok(s) => (s.devices.clone(), s.ffmpeg.clone()),
            Err(_) => return,
        };
        let resolved = match resolve_internal(ch, &devices) {
            Ok(r) => r,
            Err(reason) => {
                if let Ok(mut s) = self.shared.lock() {
                    s.active.remove(&ch.id);
                    s.errors.insert(ch.id, reason);
                }
                return;
            }
        };
        let Some(ffmpeg) = ffmpeg else {
            if let Ok(mut s) = self.shared.lock() {
                s.active.remove(&ch.id);
                s.errors.insert(
                    ch.id,
                    "ffmpeg tidak ditemukan di PATH — capture audio tidak bisa jalan.".into(),
                );
            }
            return;
        };
        let args = capture_args(&resolved.device);
        let mut cmd = Command::new(&ffmpeg);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = match no_window(&mut cmd).spawn() {
            Ok(c) => c,
            Err(e) => {
                if let Ok(mut s) = self.shared.lock() {
                    s.active.remove(&ch.id);
                    s.errors
                        .insert(ch.id, format!("gagal menjalankan ffmpeg capture: {e}"));
                }
                return;
            }
        };
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        if let Ok(mut q) = self.queues.lock() {
            q.insert(ch.id, VecDeque::new());
        }
        if let Ok(mut s) = self.shared.lock() {
            s.errors.remove(&ch.id);
            s.last_data.remove(&ch.id);
            s.active.insert(
                ch.id,
                ActiveInfo {
                    device_name: resolved.device.name.clone(),
                    backend: resolved.device.backend,
                    note: resolved.note.clone(),
                    since: Instant::now(),
                },
            );
        }
        let id = ch.id;
        let reader = stdout.map(|mut pipe| {
            let queues = Arc::clone(&self.queues);
            let shared = Arc::clone(&self.shared);
            std::thread::spawn(move || {
                let mut buf = vec![0u8; BLOCK_BYTES];
                loop {
                    if pipe.read_exact(&mut buf).is_err() {
                        break; // ffmpeg mati / dibunuh
                    }
                    let block: Vec<i16> = buf
                        .chunks_exact(2)
                        .map(|b| i16::from_le_bytes([b[0], b[1]]))
                        .collect();
                    if let Ok(mut q) = queues.lock() {
                        let queue = q.entry(id).or_default();
                        if queue.len() >= MAX_QUEUED_BLOCKS {
                            queue.pop_front();
                        }
                        queue.push_back(block);
                    }
                    if let Ok(mut s) = shared.lock() {
                        s.last_data.insert(id, Instant::now());
                        s.errors.remove(&id);
                    }
                }
            })
        });
        let stderr_thread = stderr.map(|pipe| {
            let shared = Arc::clone(&self.shared);
            let label = format!(
                "ffmpeg {} {}",
                resolved.device.backend.as_str(),
                resolved.device.name
            );
            std::thread::spawn(move || {
                for line in BufReader::new(pipe).lines() {
                    let Ok(line) = line else { break };
                    let line = line.trim();
                    if line.is_empty() {
                        continue;
                    }
                    let msg: String = format!("{label}: {line}").chars().take(300).collect();
                    if let Ok(mut s) = shared.lock() {
                        // Jangan timpa status "sudah ada data" dengan
                        // peringatan lama: hanya catat bila belum ada data
                        // segar dari channel ini.
                        let fresh = s
                            .last_data
                            .get(&id)
                            .map(|t| t.elapsed() <= Duration::from_secs(2))
                            .unwrap_or(false);
                        if !fresh {
                            s.errors.insert(id, msg);
                        }
                    }
                }
            })
        });
        self.captures.insert(
            ch.id,
            CaptureHandle {
                key: capture_key(ch),
                child: Arc::new(Mutex::new(child)),
                reader,
                stderr_thread,
            },
        );
    }

    fn spawn_monitor(&mut self) -> Result<(), String> {
        if let Some(child) = self.monitor_child.as_mut() {
            if matches!(child.try_wait(), Ok(None)) {
                return Ok(()); // sudah jalan
            }
        }
        self.stop_monitor();
        let ffmpeg = self.shared.lock().ok().and_then(|s| s.ffmpeg.clone());
        let Some(ffplay) = find_ffplay(ffmpeg.as_ref()) else {
            let msg = "ffplay tidak ditemukan — monitor audio tidak bisa jalan.".to_string();
            if let Ok(mut s) = self.shared.lock() {
                s.monitor_error = Some(msg.clone());
            }
            return Err(msg);
        };
        let mut cmd = Command::new(&ffplay);
        cmd.args(monitor_args())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = no_window(&mut cmd).spawn().map_err(|e| {
            let msg = format!("gagal menjalankan ffplay monitor: {e}");
            if let Ok(mut s) = self.shared.lock() {
                s.monitor_error = Some(msg.clone());
            }
            msg
        })?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| "pipe stdin ffplay tidak tersedia".to_string())?;
        let (tx, rx) = sync_channel::<Vec<u8>>(50);
        if let Ok(mut s) = self.shared.lock() {
            s.monitor_tx = Some(tx);
            s.monitor_error = None;
        }
        let shared = Arc::clone(&self.shared);
        self.monitor_writer = Some(std::thread::spawn(move || {
            while let Ok(bytes) = rx.recv() {
                if stdin.write_all(&bytes).is_err() {
                    // ffplay mati sendiri: status harus jujur, bukan
                    // tetap mengklaim monitor jalan.
                    if let Ok(mut s) = shared.lock() {
                        s.monitor_tx = None;
                        if s.monitor_enabled && s.running {
                            s.monitor_error =
                                Some("ffplay monitor berhenti (output audio tidak tersedia?)".into());
                        }
                    }
                    break;
                }
            }
        }));
        self.monitor_child = Some(child);
        Ok(())
    }

    fn stop_monitor(&mut self) {
        if let Ok(mut s) = self.shared.lock() {
            s.monitor_tx = None;
        }
        if let Some(mut child) = self.monitor_child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(t) = self.monitor_writer.take() {
            let _ = t.join();
        }
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.stop();
    }
}

fn capture_key(ch: &AudioChannel) -> String {
    format!("{}\n{}", ch.name, ch.device)
}

fn mixer_loop(shared: Arc<Mutex<Shared>>, queues: Queues, clients: Clients, stop: Arc<AtomicBool>) {
    let mut dsp: HashMap<u64, ChannelDsp> = HashMap::new();
    let block_dur = Duration::from_millis(10);
    let mut next_tick = Instant::now() + block_dur;
    while !stop.load(Ordering::Relaxed) {
        // Snapshot konfigurasi.
        let (channels, master_gain_db, monitor_tx) = match shared.lock() {
            Ok(s) => (s.channels.clone(), s.master_gain_db, s.monitor_tx.clone()),
            Err(_) => break,
        };
        // Ambil satu blok per channel (yang kosong = senyap).
        let mut blocks: HashMap<u64, Vec<i16>> = HashMap::new();
        if let Ok(mut q) = queues.lock() {
            let ids: Vec<u64> = channels.iter().map(|c| c.id).collect();
            q.retain(|id, _| ids.contains(id));
            for ch in &channels {
                if let Some(queue) = q.get_mut(&ch.id) {
                    if let Some(block) = queue.pop_front() {
                        blocks.insert(ch.id, block);
                    }
                }
            }
        }
        dsp.retain(|id, _| channels.iter().any(|c| c.id == *id));
        let out = mix_tick(&channels, &blocks, master_gain_db, &mut dsp);

        if let Ok(mut s) = shared.lock() {
            for (id, (rms, peak)) in &out.levels {
                s.levels.entry(*id).or_insert_with(LevelState::silent).update(*rms, *peak);
            }
            s.master_level.update(out.master_level.0, out.master_level.1);
        }

        // Kirim program PCM ke recorder (client TCP). Client lambat/mati
        // dibuang agar mixer tidak tersendat (write timeout 50 ms).
        let bytes = pcm_bytes(&out.program);
        if let Ok(mut list) = clients.lock() {
            list.retain_mut(|stream| stream.write_all(&bytes).is_ok());
        }
        // Monitor: buang blok bila ffplay tertinggal (jangan menumpuk).
        if let Some(tx) = monitor_tx {
            let _ = tx.try_send(pcm_bytes(&out.monitor));
        }

        let now = Instant::now();
        if next_tick > now {
            std::thread::sleep(next_tick - now);
            next_tick += block_dur;
        } else {
            // Tertinggal jauh: reset clock, jangan burst mengejar.
            next_tick = now + block_dur;
        }
    }
}

fn build_status_message(
    s: &Shared,
    channels: &[ChannelStatus],
    clients: usize,
    monitor_running: bool,
) -> String {
    if !s.running {
        let mut msg = "Audio belum jalan — capture dan PCM TCP belum aktif.".to_string();
        if let Some(e) = &s.enum_error {
            msg.push_str(&format!(" Enumerasi terakhir: {e}"));
        }
        return msg;
    }
    let capturing: Vec<&ChannelStatus> = channels.iter().filter(|c| c.capturing).collect();
    let mut parts: Vec<String> = Vec::new();
    if capturing.is_empty() {
        parts.push(format!(
            "Audio jalan tapi belum ada channel yang mengirim data (0/{} capture)",
            channels.len()
        ));
    } else {
        let names: Vec<String> = capturing
            .iter()
            .map(|c| {
                format!(
                    "{} ← {} ({})",
                    c.name,
                    c.active_device.as_deref().unwrap_or("?"),
                    c.backend.map(|b| b.as_str()).unwrap_or("?")
                )
            })
            .collect();
        parts.push(format!(
            "Audio jalan: {}/{} channel capture [{}]",
            capturing.len(),
            channels.len(),
            names.join(", ")
        ));
    }
    if let Some(port) = s.port {
        parts.push(format!(
            "PCM s16le 48 kHz stereo di 127.0.0.1:{port} ({clients} recorder tersambung)"
        ));
    }
    if s.ffmpeg.is_none() {
        parts.push("ffmpeg tidak ditemukan di PATH — semua channel senyap, clock PCM tetap jalan".into());
    }
    if let Some(e) = &s.enum_error {
        parts.push(format!("enumerasi perangkat gagal: {e}"));
    }
    for c in channels {
        if let Some(e) = &c.error {
            parts.push(format!("{}: {e}", c.name));
        }
    }
    if s.monitor_enabled {
        if monitor_running {
            parts.push("monitor ffplay jalan (output default OS)".into());
        } else if let Some(e) = &s.monitor_error {
            parts.push(format!("monitor: {e}"));
        } else {
            parts.push("monitor diminta tapi ffplay belum jalan".into());
        }
    }
    if s.channels.iter().any(|c| c.noise_suppression) {
        parts.push("noise suppression = noise gate sederhana (-45 dBFS)".into());
    }
    if s.channels.iter().any(|c| c.echo_cancel) {
        parts.push("echo cancel tidak diterapkan di jalur ffmpeg ini".into());
    }
    if cfg!(windows)
        && s.channels
            .iter()
            .any(|c| c.name.to_lowercase().contains("desktop") || c.device.to_lowercase().contains("desktop"))
    {
        parts.push(
            "audio desktop Windows hanya dari Stereo Mix/virtual cable dshow bila ada — bukan WASAPI loopback"
                .into(),
        );
    }
    // Catatan resolusi otomatis, agar user tahu perangkat pilihannya.
    let auto_notes: Vec<String> = s
        .channels
        .iter()
        .filter_map(|c| {
            s.active.get(&c.id).and_then(|a| {
                if a.note.starts_with("otomatis") {
                    Some(format!("{} {}", c.name, a.note))
                } else {
                    None
                }
            })
        })
        .collect();
    if !auto_notes.is_empty() {
        parts.push(auto_notes.join(", "));
    }
    parts.join("; ") + "."
}

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_dshow_old_format_audio_section_only() {
        let text = "\
[dshow @ 000001] DirectShow video devices (some may be both video and audio devices)\n\
[dshow @ 000001]  \"Integrated Camera\"\n\
[dshow @ 000001]     Alternative name \"@device_pnp_\\\\?\\usb#vid_04f2\"\n\
[dshow @ 000001] DirectShow audio devices\n\
[dshow @ 000001]  \"Microphone (Realtek(R) Audio)\"\n\
[dshow @ 000001]     Alternative name \"@device_cm_{33D9A762}\"\n\
[dshow @ 000001]  \"Stereo Mix (Realtek(R) Audio)\"\n\
[dshow @ 000001]     Alternative name \"@device_cm_{33D9A762}2\"\n\
[dshow @ 000001]  \"CABLE Output (VB-Audio Virtual Cable)\"\n";
        let devices = parse_dshow_devices(text);
        assert_eq!(devices.len(), 3);
        assert_eq!(devices[0].name, "Microphone (Realtek(R) Audio)");
        assert!(!devices[0].is_desktop_candidate);
        assert_eq!(devices[1].name, "Stereo Mix (Realtek(R) Audio)");
        assert!(devices[1].is_desktop_candidate);
        assert!(devices[2].is_desktop_candidate);
        assert!(devices.iter().all(|d| d.backend == AudioBackend::DShow));
    }

    #[test]
    fn parse_dshow_new_format_suffix() {
        let text = "\
[dshow @ 000002] \"USB Camera\" (video)\n\
[dshow @ 000002] \"Headset Microphone\" (audio)\n";
        let devices = parse_dshow_devices(text);
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].name, "Headset Microphone");
    }

    #[test]
    fn parse_pactl_and_arecord_and_ffmpeg_sources() {
        let pactl = "1\talsa_output.pci.analog-stereo.monitor\tmodule-alsa-card.c\ts16le 2ch 48000Hz\tRUNNING\n\
                     2\talsa_input.pci.analog-stereo\tmodule-alsa-card.c\ts16le 2ch 48000Hz\tSUSPENDED\n";
        let devices = parse_pactl_sources(pactl);
        assert_eq!(devices.len(), 2);
        assert!(devices[0].is_desktop_candidate); // .monitor
        assert!(!devices[1].is_desktop_candidate);

        let arecord = "null\n    Discard all samples (playback) or generate zero samples (capture)\n\
                       default\n    Default Audio Device\n\
                       hw:CARD=PCH,DEV=0\n    HDA Intel PCH, ALC257 Analog\n    Direct hardware device without any conversions\n";
        let devices = parse_arecord_devices(arecord);
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].id, "default");
        assert_eq!(devices[1].id, "hw:CARD=PCH,DEV=0");
        assert_eq!(devices[1].name, "HDA Intel PCH, ALC257 Analog");

        let sources = "Auto-detected sources for pulse:\n\
                         alsa_input.usb-mic [USB Microphone]\n\
                         alsa_output.hdmi.monitor [Monitor of HDMI]\n";
        let devices = parse_ffmpeg_sources(sources, AudioBackend::Pulse);
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].name, "USB Microphone");
        assert!(devices[1].is_desktop_candidate);
        assert!(parse_ffmpeg_sources(
            "Auto-detected sources for pulse:\nCannot list sources: Generic error",
            AudioBackend::Pulse
        )
        .is_empty());
    }

    #[test]
    fn resolve_placeholder_mic_desktop_and_verbatim() {
        let mic_only = vec![AudioDevice::new("Mic USB", "Mic USB", AudioBackend::DShow)];
        let mut ch = AudioChannel::new(1, "Mikrofon", "Mikrofon bawaan");
        assert_eq!(resolve_device(&ch, &mic_only).unwrap().name, "Mic USB");

        // Desktop tanpa Stereo Mix/virtual cable: jujur gagal, bukan loopback.
        ch = AudioChannel::new(2, "Audio Desktop", "Audio desktop");
        assert!(resolve_device(&ch, &mic_only).is_err());
        let with_mix = vec![
            AudioDevice::new("Mic USB", "Mic USB", AudioBackend::DShow),
            AudioDevice::new("Stereo Mix", "Stereo Mix", AudioBackend::DShow),
        ];
        assert_eq!(resolve_device(&ch, &with_mix).unwrap().name, "Stereo Mix");

        // Soundboard placeholder tidak mengarang perangkat.
        ch = AudioChannel::new(3, "Musik / Soundboard", "Soundboard AdiLive");
        assert!(resolve_device(&ch, &with_mix).is_err());

        // Nama nyata pilihan user dipakai apa adanya walau tak terenumerasi.
        ch = AudioChannel::new(4, "Mikrofon", "Headset Khusus Saya");
        let d = resolve_device(&ch, &mic_only).unwrap();
        assert_eq!(d.id, "Headset Khusus Saya");

        // Cocok persis mengalahkan heuristik placeholder.
        ch = AudioChannel::new(5, "Audio Desktop", "Stereo Mix");
        assert_eq!(resolve_device(&ch, &with_mix).unwrap().name, "Stereo Mix");
    }

    #[test]
    fn capture_args_per_backend() {
        let dshow = capture_args(&AudioDevice::new(
            "Stereo Mix (Realtek)",
            "Stereo Mix (Realtek)",
            AudioBackend::DShow,
        ));
        assert!(dshow.iter().any(|a| a == "audio=Stereo Mix (Realtek)"));
        assert!(dshow.iter().any(|a| a == "s16le"));
        let pulse = capture_args(&AudioDevice::new("default", "default", AudioBackend::Pulse));
        assert!(pulse.windows(2).any(|w| w == ["-f", "pulse"]));
        assert_eq!(pulse.last().unwrap(), "pipe:1");
        let rec = recorder_input_args(54321);
        assert_eq!(rec.last().unwrap(), "tcp://127.0.0.1:54321");
    }

    #[test]
    fn mix_gain_mute_balance_and_monitor_routing() {
        let mut a = AudioChannel::new(1, "Mic", "dev");
        a.noise_suppression = false;
        a.limiter = false;
        let mut b = AudioChannel::new(2, "Muted", "dev");
        b.muted = true;
        b.noise_suppression = false;
        let mut c = AudioChannel::new(3, "MonitorOnly", "dev");
        c.monitor = MonitorMode::MonitorOnly;
        c.noise_suppression = false;
        c.limiter = false;
        let channels = vec![a, b, c];
        let loud = vec![16384i16; BLOCK_FRAMES * 2]; // 0.5 linear
        let mut blocks = HashMap::new();
        blocks.insert(1u64, loud.clone());
        blocks.insert(2u64, loud.clone());
        blocks.insert(3u64, loud);
        let mut dsp = HashMap::new();
        let out = mix_tick(&channels, &blocks, 0.0, &mut dsp);
        // Program: hanya channel 1 (0.5). Monitor: hanya channel 3 (0.5).
        assert!((out.program[0] as f32 / 32767.0 - 0.5).abs() < 0.01);
        assert!((out.monitor[0] as f32 / 32767.0 - 0.5).abs() < 0.01);
        assert!(out.levels[&2].1 < 0.001, "muted harus level 0");
        assert!((out.levels[&1].0 - 0.5).abs() < 0.01, "rms 0.5");

        // Balance kiri penuh: kanan senyap. Master -6 dB ≈ separuh.
        let mut left = AudioChannel::new(1, "Mic", "dev");
        left.balance = -1.0;
        left.noise_suppression = false;
        left.limiter = false;
        let out = mix_tick(&[left], &blocks, -6.0, &mut dsp);
        assert!(out.program[0] > 7000, "kiri bunyi: {}", out.program[0]);
        assert_eq!(out.program[1], 0, "kanan senyap saat balance -1");
    }

    #[test]
    fn gate_compressor_limiter_math() {
        // Gate: sinyal sangat pelan menutup, sinyal normal membuka.
        let mut g = 1.0;
        for _ in 0..50 {
            g = gate_gain_update(g, 0.001, true);
        }
        assert!(g < 0.05, "gate harus menutup untuk rms 0.001: {g}");
        for _ in 0..20 {
            g = gate_gain_update(g, 0.2, true);
        }
        assert!(g > 0.95, "gate harus membuka untuk rms 0.2: {g}");
        assert_eq!(gate_gain_update(0.0, 0.0, false), 1.0);

        // Compressor: envelope 0.8 -> keluaran ~0.126+(0.8-0.126)/4 = 0.294.
        let gain = compressor_gain(0.8);
        assert!((0.8 * gain - 0.294).abs() < 0.01);
        assert_eq!(compressor_gain(0.05), 1.0);

        // Limiter tidak pernah melewati 1.0, linear di bawah ceiling.
        assert_eq!(soft_limit(0.5, LIMITER_CEILING), 0.5);
        assert!(soft_limit(4.0, LIMITER_CEILING) <= 1.0);
        assert!(soft_limit(-4.0, MASTER_CEILING) >= -1.0);

        assert!((db_to_linear(0.0) - 1.0).abs() < 0.001);
        assert!((db_to_linear(-6.0) - 0.501).abs() < 0.01);
        assert_eq!(linear_to_db(0.0), -60.0);
        assert_eq!(balance_gains(0.0), (1.0, 1.0));
        assert_eq!(balance_gains(1.0), (0.0, 1.0));
    }

    #[test]
    fn silence_clock_tcp_and_status() {
        let mut engine = AudioEngine::new();
        engine.sync_channels(Vec::new());
        engine.set_master(-3.0);
        assert_eq!(engine.master_gain_db(), -3.0);
        assert_eq!(engine.level(999), AudioLevel::silent());
        engine.start().expect("engine start");
        assert!(engine.is_running());
        let port = engine.port().expect("port PCM ada saat jalan");
        assert_eq!(engine.pcm_tcp_url().unwrap(), format!("tcp://127.0.0.1:{port}"));
        // Recorder menyambung: harus menerima PCM senyap terus (clock 48k),
        // bukan koneksi diam/mati, walau tidak ada perangkat/channel.
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect PCM");
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut buf = vec![0u8; BLOCK_BYTES * 5];
        stream.read_exact(&mut buf).expect("PCM mengalir");
        assert!(buf.iter().all(|&b| b == 0), "tanpa channel = senyap");
        let status = engine.status();
        assert!(status.running);
        assert_eq!(status.port, Some(port));
        assert!(status.message.contains("PCM s16le 48 kHz"));
        drop(stream);
        engine.stop();
        assert!(!engine.is_running());
        assert_eq!(engine.port(), None);
        engine.stop(); // idempotent
    }
}
