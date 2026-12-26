//! Capture video asli AdiLive via subprocess ffmpeg.
//!
//! Source perangkat (kamera, capture card, display, game, window) dijalankan
//! sebagai proses ffmpeg terpisah yang menulis frame mentah `rgb24`
//! 640x360 @15fps ke stdout pipe; thread pembaca menyimpan frame terakhir
//! per source untuk digambar UI. Tidak ada frame dummy/placeholder: bila
//! perangkat tidak ada, ffmpeg tidak ditemukan, atau prosesnya mati, status
//! source menjadi [`CaptureStatus::Error`] dengan pesan nyata dari ffmpeg.
//!
//! Jalur capture per platform:
//! - Windows: kamera/capture card via DirectShow (`-f dshow`), display/game
//!   via `gdigrab` desktop, window via `gdigrab` `title=<judul jendela>`.
//! - Linux: kamera/capture card via V4L2 (`-f v4l2 -i /dev/videoN`),
//!   display/game/window via `x11grab` pada `$DISPLAY` (window tidak bisa
//!   dipilih per judul di jalur ini, jadi fallback ke desktop penuh;
//!   sesi Wayland murni tidak bisa ditangkap x11grab dan akan error nyata).
//!
//! Batasan jujur: ini capture untuk preview (640x360, tanpa audio — daftar
//! audio hanya hasil enumerasi), game capture adalah tangkapan desktop
//! (bukan hook/inject ke proses game), dan display adalah layar penuh
//! (gdigrab desktop / satu screen X11), bukan pilihan per-monitor.

use crate::model::SourceKind;
use crate::recording::find_ffmpeg;
use std::collections::HashMap;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Lebar frame preview yang dihasilkan setiap source capture.
pub const FRAME_WIDTH: u32 = 640;
/// Tinggi frame preview yang dihasilkan setiap source capture.
pub const FRAME_HEIGHT: u32 = 360;
/// Frame rate preview yang dihasilkan setiap source capture.
pub const FRAME_FPS: u32 = 15;
/// Ukuran satu frame `rgb24` (640 * 360 * 3).
pub const FRAME_BYTES: usize = (FRAME_WIDTH * FRAME_HEIGHT * 3) as usize;

/// Jeda minimum sebelum source yang error dicoba start ulang oleh `sync`.
const RETRY_COOLDOWN: Duration = Duration::from_secs(5);
/// Umur maksimum cache enumerasi perangkat untuk pilihan "auto".
const DEVICE_CACHE_TTL: Duration = Duration::from_secs(10);
/// Timeout perintah enumerasi (ffmpeg -list_devices / PowerShell).
#[cfg(windows)]
const ENUM_TIMEOUT: Duration = Duration::from_secs(5);

/// Generasi frame global: unik dan naik terus lintas restart, supaya UI
/// bisa membandingkan generasi untuk tahu frame berubah.
static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);

// ------------------------------------------------------------- tipe publik

/// Hasil enumerasi perangkat yang bisa dipilih user.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceLists {
    /// Nama perangkat video: nama DirectShow (Windows) atau path
    /// `/dev/videoN` (Linux). Nilai inilah yang dimasukkan ke `device`.
    pub video: Vec<String>,
    /// Nama perangkat audio (enumerasi saja; audio belum ditangkap).
    pub audio: Vec<String>,
    /// Judul jendela yang sedang terbuka (Windows; kosong di Linux).
    pub windows: Vec<String>,
    /// Pesan kegagalan enumerasi (mis. ffmpeg tidak ditemukan), bila ada.
    /// Daftar tetap diisi sejauh yang berhasil didapat.
    pub error: Option<String>,
}

/// Status nyata satu source capture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureStatus {
    /// ffmpeg sudah dijalankan, frame pertama belum tiba.
    Starting,
    /// Frame mengalir dari perangkat.
    Running,
    /// Capture gagal/mati; isi pesan adalah sebab nyatanya.
    Error(String),
    /// Source disembunyikan/dihentikan; tidak ada proses berjalan.
    Stopped,
}

impl CaptureStatus {
    /// Label singkat siap tampil di UI (pesan error ikut disertakan).
    pub fn label(&self) -> String {
        match self {
            CaptureStatus::Starting => "Memulai capture…".to_string(),
            CaptureStatus::Running => "Capture berjalan".to_string(),
            CaptureStatus::Error(msg) => format!("Capture error: {msg}"),
            CaptureStatus::Stopped => "Capture berhenti".to_string(),
        }
    }
    pub fn is_error(&self) -> bool {
        matches!(self, CaptureStatus::Error(_))
    }
}

/// Apakah kind ini ditangani capture asli (sisanya diabaikan manager).
pub fn is_capture_kind(kind: SourceKind) -> bool {
    matches!(
        kind,
        SourceKind::DisplayCapture
            | SourceKind::Camera
            | SourceKind::GameCapture
            | SourceKind::WindowCapture
            | SourceKind::CaptureCard
            | SourceKind::Browser
    )
}

/// Satu source yang harus disinkronkan manager tiap frame UI.
/// `target` = device (kamera/jendela) atau URL (browser).
#[derive(Clone, Debug)]
pub struct SyncSource {
    pub id: u64,
    pub kind: SourceKind,
    pub target: String,
    pub visible: bool,
    pub browser_refresh_secs: u32,
}

/// Label `device` bawaan dari model yang berarti "belum dipilih user".
fn is_placeholder_device(device: &str) -> bool {
    matches!(
        device.trim(),
        "" | "Kamera bawaan"
            | "Capture card USB"
            | "Jendela aplikasi"
            | "Layar utama"
            | "Game fullscreen"
    )
}

// --------------------------------------------------------------- enumerasi

/// Enumerasi perangkat capture saat ini. Blocking (menjalankan ffmpeg /
/// PowerShell dengan timeout); panggil saat membuka pemilih perangkat,
/// bukan tiap frame UI.
pub fn enumerate_devices() -> DeviceLists {
    #[cfg(windows)]
    {
        enumerate_windows()
    }
    #[cfg(not(windows))]
    {
        enumerate_linux()
    }
}

#[cfg(windows)]
fn enumerate_windows() -> DeviceLists {
    let mut lists = DeviceLists::default();
    let mut errors: Vec<String> = Vec::new();

    match find_ffmpeg() {
        Some(ffmpeg) => {
            let mut cmd = Command::new(&ffmpeg);
            cmd.args([
                "-hide_banner",
                "-list_devices",
                "true",
                "-f",
                "dshow",
                "-i",
                "dummy",
            ]);
            // Exit code memang non-nol ("Immediate exit requested");
            // daftar perangkat ditulis ffmpeg ke stderr.
            match run_capture(cmd, ENUM_TIMEOUT) {
                Ok((_stdout, stderr)) => {
                    let (video, audio) = parse_dshow_devices(&stderr);
                    lists.video = video;
                    lists.audio = audio;
                }
                Err(e) => errors.push(format!("enumerasi DirectShow gagal: {e}")),
            }
        }
        None => errors.push(
            "ffmpeg bawaan AdiLive tidak ditemukan di folder runtime — pasang ulang Setup/Portable lengkap"
                .to_string(),
        ),
    }

    let mut ps = Command::new("powershell");
    ps.args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; \
         Add-Type -TypeDefinition 'using System; using System.Text; using System.Runtime.InteropServices; \
         public class AdiLiveWin { \
           public delegate bool EnumProc(IntPtr h, IntPtr l); \
           [DllImport(\"user32.dll\")] public static extern bool EnumWindows(EnumProc cb, IntPtr l); \
           [DllImport(\"user32.dll\")] public static extern bool IsWindowVisible(IntPtr h); \
           [DllImport(\"user32.dll\", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n); \
           [DllImport(\"user32.dll\")] public static extern int GetWindowTextLength(IntPtr h); \
         }'; \
         $titles = New-Object System.Collections.Generic.List[string]; \
         $cb = [AdiLiveWin+EnumProc]{ param($h,$l) \
           if ([AdiLiveWin]::IsWindowVisible($h)) { \
             $len = [AdiLiveWin]::GetWindowTextLength($h); \
             if ($len -gt 0) { $sb = New-Object System.Text.StringBuilder ($len+1); \
               [void][AdiLiveWin]::GetWindowText($h, $sb, $sb.Capacity); \
               $t = $sb.ToString().Trim(); \
               if ($t -and $t -ne 'Program Manager' -and -not $titles.Contains($t)) { $titles.Add($t) } } } \
           return $true }; \
         [void][AdiLiveWin]::EnumWindows($cb, [IntPtr]::Zero); \
         $titles | ForEach-Object { $_ }",
    ]);
    match run_capture(ps, ENUM_TIMEOUT) {
        Ok((stdout, _stderr)) => lists.windows = parse_window_titles(&stdout),
        Err(e) => errors.push(format!("daftar jendela gagal diambil: {e}")),
    }

    if !errors.is_empty() {
        lists.error = Some(errors.join("; "));
    }
    lists
}

#[cfg(not(windows))]
fn enumerate_linux() -> DeviceLists {
    let mut lists = DeviceLists::default();
    lists.video = list_v4l2_devices();
    if let Ok(cards) = std::fs::read_to_string("/proc/asound/cards") {
        lists.audio = parse_asound_cards(&cards);
    }
    // Judul jendela tidak dienumerasi di Linux: window capture fallback
    // ke desktop x11grab (lihat build_capture_args).
    if find_ffmpeg().is_none() {
        lists.error = Some(
            "ffmpeg bawaan AdiLive tidak ditemukan di folder runtime — pasang ulang Setup/Portable lengkap".to_string(),
        );
    }
    lists
}

/// Path `/dev/videoN` yang ada, urut nomor.
#[cfg(not(windows))]
fn list_v4l2_devices() -> Vec<String> {
    let mut found: Vec<(u32, String)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/dev") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(num) = name
                .strip_prefix("video")
                .and_then(|rest| rest.parse::<u32>().ok())
            {
                found.push((num, format!("/dev/{name}")));
            }
        }
    }
    found.sort();
    found.into_iter().map(|(_, path)| path).collect()
}

/// Parse output `ffmpeg -list_devices true -f dshow -i dummy` (stderr)
/// menjadi (perangkat video, perangkat audio). Baris `Alternative name`
/// dilewati; nama duplikat dalam satu seksi digabung.
pub fn parse_dshow_devices(stderr: &str) -> (Vec<String>, Vec<String>) {
    #[derive(PartialEq)]
    enum Section {
        None,
        Video,
        Audio,
    }
    let mut section = Section::None;
    let mut video: Vec<String> = Vec::new();
    let mut audio: Vec<String> = Vec::new();
    for line in stderr.lines() {
        if line.contains("DirectShow video devices") {
            section = Section::Video;
            continue;
        }
        if line.contains("DirectShow audio devices") {
            section = Section::Audio;
            continue;
        }
        if line.contains("Alternative name") {
            continue;
        }
        // Baris perangkat: [dshow @ 0x...]  "Nama Perangkat"
        let Some(rest) = line.split_once(']').map(|(_, rest)| rest.trim()) else {
            continue;
        };
        if !rest.starts_with('"') {
            continue;
        }
        let Some(end_rel) = rest[1..].find('"') else { continue };
        let end = end_rel + 1;
        let name = rest[1..end].trim().to_string();
        if name.is_empty() {
            continue;
        }
        let suffix = &rest[end + 1..];
        if section == Section::None && !suffix.contains("(video)") && !suffix.contains("(audio)") {
            continue;
        }
        let list = if suffix.contains("(video)") {
            &mut video
        } else if suffix.contains("(audio)") {
            &mut audio
        } else if section == Section::Video {
            &mut video
        } else {
            &mut audio
        };
        if !list.contains(&name) {
            list.push(name);
        }
    }
    (video, audio)
}

/// Parse daftar judul jendela (satu per baris) dari PowerShell.
#[cfg(any(windows, test))]
fn parse_window_titles(stdout: &str) -> Vec<String> {
    let mut titles: Vec<String> = Vec::new();
    for line in stdout.lines() {
        let title = line.trim().trim_start_matches('\u{feff}').trim();
        if !title.is_empty() && !titles.iter().any(|t| t == title) {
            titles.push(title.to_string());
        }
    }
    titles
}

/// Parse `/proc/asound/cards` menjadi nama kartu audio.
#[cfg(any(not(windows), test))]
fn parse_asound_cards(text: &str) -> Vec<String> {
    let mut cards = Vec::new();
    for line in text.lines() {
        // Contoh: " 0 [PCH            ]: HDA-Intel - HDA Intel PCH"
        let trimmed = line.trim_start();
        let starts_with_index = trimmed
            .split_whitespace()
            .next()
            .is_some_and(|tok| tok.parse::<u32>().is_ok());
        if !starts_with_index {
            continue;
        }
        if let Some((_, rest)) = line.split_once("]: ") {
            let name = rest.trim().to_string();
            if !name.is_empty() && !cards.contains(&name) {
                cards.push(name);
            }
        }
    }
    cards
}

/// Jalankan perintah, kumpulkan (stdout, stderr) sebagai teks, bunuh
/// prosesnya bila melewati timeout. Exit code non-nol bukan error di sini
/// (enumerasi dshow memang keluar non-nol); yang error hanya gagal spawn
/// atau timeout.
#[cfg(windows)]
fn run_capture(mut cmd: Command, timeout: Duration) -> Result<(String, String), String> {
    hide_console(&mut cmd);
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("gagal menjalankan perintah: {e}"))?;

    fn drain<R: Read + Send + 'static>(mut pipe: R) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    }
    let out_thread = child.stdout.take().map(drain);
    let err_thread = child.stderr.take().map(drain);

    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "perintah tidak selesai dalam {} detik",
                        timeout.as_secs()
                    ));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(format!("gagal menunggu perintah: {e}")),
        }
    }
    let stdout = out_thread
        .and_then(|t| t.join().ok())
        .unwrap_or_default();
    let stderr = err_thread
        .and_then(|t| t.join().ok())
        .unwrap_or_default();
    Ok((
        String::from_utf8_lossy(&stdout).into_owned(),
        String::from_utf8_lossy(&stderr).into_owned(),
    ))
}

/// Di Windows jangan sampai jendela konsol ffmpeg/PowerShell berkedip
/// muncul di depan user.
fn hide_console(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

// ------------------------------------------------------------ args ffmpeg

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Platform {
    Windows,
    Linux,
}

fn current_platform() -> Platform {
    if cfg!(windows) {
        Platform::Windows
    } else {
        Platform::Linux
    }
}

/// Tentukan target capture nyata dari `device` pilihan user:
/// - kamera/capture card belum dipilih (kosong/label bawaan) -> perangkat
///   video pertama hasil enumerasi; tidak ada perangkat -> Err nyata.
/// - window Windows belum dipilih -> Err (user harus memilih judul).
/// - display/game (dan window di Linux) -> desktop, `device` diabaikan.
/// Hasilnya adalah string target yang diteruskan ke [`build_capture_args`].
fn resolve_target(
    platform: Platform,
    kind: SourceKind,
    device: &str,
    lists: &DeviceLists,
) -> Result<String, String> {
    match kind {
        SourceKind::Camera | SourceKind::CaptureCard => {
            if is_placeholder_device(device) {
                // Kamera = perangkat video pertama; Capture Card = perangkat
                // kedua bila ada, supaya tidak menduplikasi kamera yang sama.
                let pick = if kind == SourceKind::CaptureCard && lists.video.len() > 1 {
                    lists.video.get(1)
                } else {
                    lists.video.first()
                };
                pick.cloned().ok_or_else(|| {
                    if platform == Platform::Windows {
                        "Tidak ada kamera/capture card DirectShow terdeteksi".to_string()
                    } else {
                        "Tidak ada perangkat kamera /dev/video* terdeteksi".to_string()
                    }
                })
            } else {
                Ok(device.trim().to_string())
            }
        }
        SourceKind::WindowCapture => match platform {
            Platform::Windows => {
                if is_placeholder_device(device) {
                    lists.windows.iter().find(|t| !t.to_lowercase().contains("adilive")).cloned().ok_or_else(|| {
                        "Tidak ada jendela aplikasi lain terdeteksi — buka aplikasi target, capture dicoba lagi otomatis".to_string()
                    })
                } else if lists.windows.is_empty() {
                    // Enumerasi gagal/kosong: tetap coba judul tersimpan.
                    Ok(device.trim().to_string())
                } else {
                    // Judul jendela sering berubah (tab/dokumen berganti)
                    // dan gdigrab title= menuntut judul persis; cocokkan
                    // ke jendela nyata yang sedang terbuka.
                    match_window_title(device.trim(), &lists.windows).ok_or_else(|| {
                        format!(
                            "Jendela '{}' tidak ditemukan (mungkin sudah ditutup / judul berubah) — pilih jendela di Properties, capture dicoba lagi otomatis",
                            device.trim()
                        )
                    })
                }
            }
            // Linux: judul tidak dipakai, fallback desktop x11grab.
            Platform::Linux => Ok(String::new()),
        },
        SourceKind::DisplayCapture | SourceKind::GameCapture => Ok(String::new()),
        _ => Err(format!(
            "{} bukan source capture perangkat",
            kind.label()
        )),
    }
}

/// Cocokkan judul tersimpan ke judul jendela nyata: persis > sama tanpa
/// huruf besar/kecil > inti judul sebelum " - " sama > saling mengandung
/// > tumpang-tindih kata terbanyak (minimal separuh kata inti).
pub fn match_window_title(wanted: &str, windows: &[String]) -> Option<String> {
    let wanted = wanted.trim();
    if wanted.is_empty() {
        return None;
    }
    if let Some(t) = windows.iter().find(|t| t.trim() == wanted) {
        return Some(t.clone());
    }
    let norm = |s: &str| -> String {
        s.to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { ' ' })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let core = |s: &str| -> String {
        let head = s.split(" - ").next().unwrap_or(s);
        norm(head)
    };
    let wn = norm(wanted);
    let wc = core(wanted);
    let mut best: Option<(i32, String)> = None;
    for title in windows {
        if title.to_lowercase().contains("adilive") && !wn.contains("adilive") {
            continue;
        }
        let tn = norm(title);
        let tc = core(title);
        let mut score = 0i32;
        if tn == wn {
            score = 100;
        } else if tc == wc && !wc.is_empty() {
            score = 90;
        } else if tn.contains(&wn) || wn.contains(&tn) {
            score = 80;
        } else if !wc.is_empty() && (tc.contains(&wc) || wc.contains(&tc)) {
            score = 70;
        } else if wanted.rsplit(" - ").next().map(norm).filter(|a| !a.is_empty())
            == title.rsplit(" - ").next().map(norm).filter(|a| !a.is_empty())
            && wanted.contains(" - ")
        {
            // Aplikasi sama, tab/dokumen berganti judul.
            score = 60;
        } else {
            let w_words: Vec<&str> = wc.split_whitespace().collect();
            if !w_words.is_empty() {
                let hit = w_words.iter().filter(|w| tc.split_whitespace().any(|t| t == **w)).count();
                if hit * 2 >= w_words.len() {
                    score = 40 + (hit * 10 / w_words.len()) as i32;
                }
            }
        }
        if score > 0 && best.as_ref().map(|(b, _)| score > *b).unwrap_or(true) {
            best = Some((score, title.clone()));
        }
    }
    best.map(|(_, t)| t)
}

/// Bangun argumen ffmpeg (tanpa nama program) untuk capture satu source
/// menjadi frame `rgb24` 640x360 @15fps di stdout pipe.
///
/// `device` adalah target yang sudah ter-resolve (nama DirectShow, path
/// `/dev/videoN`, atau judul jendela untuk window Windows); untuk
/// display/game nilainya diabaikan. Untuk pilihan "auto" gunakan
/// [`CaptureManager`], yang me-resolve perangkat pertama lebih dulu.
pub fn build_capture_args(kind: SourceKind, device: &str) -> Result<Vec<String>, String> {
    let display = std::env::var("DISPLAY").ok();
    build_args_for(current_platform(), kind, device, display.as_deref())
}

fn build_args_for(
    platform: Platform,
    kind: SourceKind,
    device: &str,
    display: Option<&str>,
) -> Result<Vec<String>, String> {
    if !is_capture_kind(kind) {
        return Err(format!("{} bukan source capture perangkat", kind.label()));
    }
    let mut args: Vec<String> = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
    ];
    match (platform, kind) {
        (Platform::Windows, SourceKind::Camera | SourceKind::CaptureCard) => {
            if device.trim().is_empty() {
                return Err("Nama perangkat DirectShow kosong".to_string());
            }
            args.extend([
                "-f".into(),
                "dshow".into(),
                "-i".into(),
                format!("video={}", device.trim()),
            ]);
        }
        (Platform::Windows, SourceKind::WindowCapture) => {
            if device.trim().is_empty() {
                return Err("Judul jendela kosong".to_string());
            }
            args.extend([
                "-f".into(),
                "gdigrab".into(),
                "-framerate".into(),
                FRAME_FPS.to_string(),
                "-i".into(),
                format!("title={}", device.trim()),
            ]);
        }
        (Platform::Windows, _) => {
            // DisplayCapture & GameCapture: desktop penuh.
            args.extend([
                "-f".into(),
                "gdigrab".into(),
                "-framerate".into(),
                FRAME_FPS.to_string(),
                "-i".into(),
                "desktop".into(),
            ]);
        }
        (Platform::Linux, SourceKind::Camera | SourceKind::CaptureCard) => {
            if device.trim().is_empty() {
                return Err("Path perangkat V4L2 kosong".to_string());
            }
            // Tanpa -video_size/-framerate paksa: banyak capture card
            // menolak mode 640x360; penskalaan dilakukan filter output.
            args.extend(["-f".into(), "v4l2".into(), "-i".into(), device.trim().into()]);
        }
        (Platform::Linux, _) => {
            // DisplayCapture, GameCapture, dan WindowCapture (fallback
            // desktop) semuanya x11grab pada $DISPLAY.
            let display = display.map(str::trim).filter(|d| !d.is_empty()).ok_or_else(|| {
                "DISPLAY tidak diatur — x11grab butuh sesi X11 (Wayland murni tidak didukung)"
                    .to_string()
            })?;
            args.extend([
                "-f".into(),
                "x11grab".into(),
                "-framerate".into(),
                FRAME_FPS.to_string(),
                "-i".into(),
                display.to_string(),
            ]);
        }
    }
    // Output: letterbox ke 640x360 persis (pad), rgb24 mentah ke pipe.
    args.extend([
        "-an".into(),
        "-vf".into(),
        format!(
            "fps={FRAME_FPS},scale={FRAME_WIDTH}:{FRAME_HEIGHT}:\
             force_original_aspect_ratio=decrease,\
             pad={FRAME_WIDTH}:{FRAME_HEIGHT}:(ow-iw)/2:(oh-ih)/2,format=rgb24"
        ),
        "-f".into(),
        "rawvideo".into(),
        "pipe:1".into(),
    ]);
    Ok(args)
}

// ----------------------------------------------------------------- session

struct Shared {
    generation: u64,
    frame: Option<Arc<Vec<u8>>>,
    status: CaptureStatus,
    stderr_tail: String,
}

struct Session {
    id: u64,
    kind: SourceKind,
    device: String,
    browser_refresh_secs: u32,
    visible: bool,
    child: Option<Child>,
    shared: Arc<Mutex<Shared>>,
    browser_shared: Option<Arc<Mutex<crate::browser::BrowserShared>>>,
    browser_tx: Option<std::sync::mpsc::Sender<crate::browser::BrowserCommand>>,
    stop_flag: Arc<AtomicBool>,
    reader: Option<std::thread::JoinHandle<()>>,
    stderr_thread: Option<std::thread::JoinHandle<()>>,
    last_attempt: Instant,
}

impl Session {
    fn new(id: u64, kind: SourceKind, device: String) -> Session {
        Session {
            id,
            kind,
            device,
            browser_refresh_secs: 0,
            browser_shared: None,
            browser_tx: None,
            // Selalu mulai berhenti: sync yang menaikkan visible akan
            // memicu start pertama lewat jalur became_visible.
            visible: false,
            child: None,
            shared: Arc::new(Mutex::new(Shared {
                generation: 0,
                frame: None,
                status: CaptureStatus::Stopped,
                stderr_tail: String::new(),
            })),
            stop_flag: Arc::new(AtomicBool::new(false)),
            reader: None,
            stderr_thread: None,
            last_attempt: Instant::now()
                .checked_sub(RETRY_COOLDOWN)
                .unwrap_or_else(Instant::now),
        }
    }

    fn set_status(&self, status: CaptureStatus) {
        if let Ok(mut shared) = self.shared.lock() {
            shared.status = status;
        }
    }

    fn status(&self) -> CaptureStatus {
        if let Some(browser) = &self.browser_shared {
            return browser
                .lock()
                .map(|s| s.status.clone())
                .unwrap_or(CaptureStatus::Stopped);
        }
        self.shared
            .lock()
            .map(|s| s.status.clone())
            .unwrap_or(CaptureStatus::Stopped)
    }

    /// Jalankan ffmpeg untuk konfigurasi saat ini. Kegagalan apa pun
    /// menjadi status Error nyata, bukan panic/dummy.
    fn start(&mut self, lists: &DeviceLists) {
        self.shutdown();
        self.last_attempt = Instant::now();
        self.stop_flag.store(false, Ordering::SeqCst);
        if let Ok(mut shared) = self.shared.lock() {
            shared.frame = None;
            shared.stderr_tail.clear();
            shared.status = CaptureStatus::Starting;
        }

        if self.kind == SourceKind::Browser {
            let browser_shared = crate::browser::BrowserShared::new();
            match crate::browser::start_browser_session(
                self.id,
                &self.device,
                self.browser_refresh_secs,
                Arc::clone(&browser_shared),
                Arc::clone(&self.stop_flag),
            ) {
                Ok((child, thread, tx)) => {
                    self.child = Some(child);
                    self.reader = Some(thread);
                    self.browser_shared = Some(browser_shared);
                    self.browser_tx = Some(tx);
                }
                Err(msg) => {
                    self.set_status(CaptureStatus::Error(msg));
                }
            }
            return;
        }
        let target = match resolve_target(current_platform(), self.kind, &self.device, lists) {
            Ok(target) => target,
            Err(msg) => {
                self.set_status(CaptureStatus::Error(msg));
                return;
            }
        };
        let args = match build_capture_args(self.kind, &target) {
            Ok(args) => args,
            Err(msg) => {
                self.set_status(CaptureStatus::Error(msg));
                return;
            }
        };
        let Some(ffmpeg) = find_ffmpeg() else {
            self.set_status(CaptureStatus::Error(
                "ffmpeg bawaan AdiLive tidak ditemukan di folder runtime — pasang ulang Setup/Portable lengkap".to_string(),
            ));
            return;
        };

        let mut cmd = Command::new(&ffmpeg);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        hide_console(&mut cmd);
        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(e) => {
                self.set_status(CaptureStatus::Error(format!(
                    "gagal menjalankan ffmpeg: {e}"
                )));
                return;
            }
        };
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        self.child = Some(child);

        if let Some(mut stderr) = stderr {
            let shared = Arc::clone(&self.shared);
            let stop_flag = Arc::clone(&self.stop_flag);
            self.stderr_thread = Some(std::thread::spawn(move || {
                let mut buf = [0u8; 1024];
                loop {
                    match stderr.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let text = String::from_utf8_lossy(&buf[..n]);
                            if let Ok(mut shared) = shared.lock() {
                                shared.stderr_tail.push_str(&text);
                                // Simpan ekornya saja; pesan error ada di akhir.
                                if shared.stderr_tail.len() > 2048 {
                                    let cut = shared.stderr_tail.len() - 2048;
                                    shared.stderr_tail.drain(..cut);
                                }
                            }
                        }
                    }
                }
                // stderr tertutup = proses berakhir. Bila bukan stop
                // sengaja, pertegas status error dengan baris terakhir
                // dari ffmpeg (lebih informatif daripada pesan generik).
                if !stop_flag.load(Ordering::SeqCst) {
                    if let Ok(mut shared) = shared.lock() {
                        if matches!(
                            shared.status,
                            CaptureStatus::Starting | CaptureStatus::Error(_)
                        ) {
                            if let Some(line) = last_error_line(&shared.stderr_tail) {
                                shared.status =
                                    CaptureStatus::Error(format!("ffmpeg: {line}"));
                            }
                        }
                    }
                }
            }));
        }

        if let Some(mut stdout) = stdout {
            let shared = Arc::clone(&self.shared);
            let stop_flag = Arc::clone(&self.stop_flag);
            self.reader = Some(std::thread::spawn(move || {
                let mut buf = vec![0u8; FRAME_BYTES];
                loop {
                    match read_exact(&mut stdout, &mut buf) {
                        Ok(true) => {
                            if let Ok(mut shared) = shared.lock() {
                                shared.frame = Some(Arc::new(buf.clone()));
                                shared.generation =
                                    NEXT_GENERATION.fetch_add(1, Ordering::SeqCst);
                                if !stop_flag.load(Ordering::SeqCst) {
                                    shared.status = CaptureStatus::Running;
                                }
                            }
                        }
                        // EOF (proses mati/dibunuh) atau error baca.
                        Ok(false) | Err(_) => break,
                    }
                }
                if let Ok(mut shared) = shared.lock() {
                    if stop_flag.load(Ordering::SeqCst) {
                        shared.status = CaptureStatus::Stopped;
                    } else if !matches!(shared.status, CaptureStatus::Error(_)) {
                        // Frame terakhir tetap disimpan; status menjelaskan
                        // kenapa aliran berhenti. Detail stderr menyusul
                        // dari thread stderr bila ada.
                        shared.status = match last_error_line(&shared.stderr_tail) {
                            Some(line) => CaptureStatus::Error(format!("ffmpeg: {line}")),
                            None => CaptureStatus::Error(
                                "ffmpeg berhenti tanpa mengirim frame (perangkat \
                                 mungkin dipakai aplikasi lain atau tidak ada)"
                                    .to_string(),
                            ),
                        };
                    }
                }
            }));
        }
    }

    /// Hentikan proses (kill) dan tunggu thread pembaca selesai.
    /// Frame terakhir dibuang supaya UI tidak menampilkan gambar basi
    /// sebagai capture hidup.
    fn shutdown(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
        if let Some(thread) = self.stderr_thread.take() {
            let _ = thread.join();
        }
        if let Ok(mut shared) = self.shared.lock() {
            shared.frame = None;
            shared.status = CaptureStatus::Stopped;
        }
        self.browser_shared = None;
        self.browser_tx = None;
    }

    /// Reap proses yang sudah mati sendiri supaya status/kegagalan dan
    /// percobaan ulang berikutnya akurat.
    fn poll(&mut self) {
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(Some(_exit)) => {
                    self.child = None;
                    // Thread pembaca akan EOF dan menetapkan Error;
                    // gabung di sini agar tidak ada thread menggantung.
                    if let Some(reader) = self.reader.take() {
                        let _ = reader.join();
                    }
                    if let Some(thread) = self.stderr_thread.take() {
                        let _ = thread.join();
                    }
                    if self.visible && !self.status().is_error() && self.browser_shared.is_none() {
                        self.set_status(CaptureStatus::Error(
                            "ffmpeg berhenti (perangkat mungkin terputus)".to_string(),
                        ));
                    }
                }
                Ok(None) => {}
                Err(_) => self.child = None,
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Jangan pernah tinggalkan ffmpeg yatim.
        self.shutdown();
    }
}

/// Baca tepat satu frame; Ok(false) bila EOF sebelum frame penuh.
fn read_exact<R: Read>(reader: &mut R, buf: &mut [u8]) -> std::io::Result<bool> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => return Ok(false),
            Ok(n) => filled += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(true)
}

/// Baris terakhir yang berarti dari stderr ffmpeg, dipotong seperlunya.
fn last_error_line(tail: &str) -> Option<String> {
    tail.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .last()
        .map(|line| {
            if line.chars().count() > 200 {
                format!("{}…", line.chars().take(200).collect::<String>())
            } else {
                line.to_string()
            }
        })
}

// ----------------------------------------------------------------- manager

/// Pengelola semua sesi capture. Panggil [`CaptureManager::sync`] tiap
/// frame UI dengan daftar source scene aktif; manager yang memutuskan
/// start/stop/restart berdasarkan perubahan.
#[derive(Default)]
pub struct CaptureManager {
    sessions: HashMap<u64, Session>,
    device_cache: Option<(Instant, DeviceLists)>,
}

impl CaptureManager {
    pub fn new() -> CaptureManager {
        CaptureManager::default()
    }

    /// Samakan sesi capture dengan daftar source saat ini:
    /// `(id, kind, device, visible)` per source.
    ///
    /// - Source capture terlihat yang baru -> start.
    /// - `kind`/`device` berubah -> restart dengan target baru.
    /// - `visible` menjadi false -> stop (proses dibunuh).
    /// - Source hilang dari daftar / berubah jadi non-capture -> stop
    ///   dan sesi dibuang.
    /// - Sesi error dicoba lagi paling cepat tiap 5 detik (mis. kamera
    ///   baru dicolok), bukan tiap panggilan sync.
    pub fn sync(&mut self, sources: &[SyncSource]) {
        // Buang sesi yang tidak lagi ada sebagai source capture/browser.
        let wanted: Vec<u64> = sources
            .iter()
            .filter(|src| is_capture_kind(src.kind))
            .map(|src| src.id)
            .collect();
        self.sessions.retain(|id, _| wanted.contains(id));

        for src in sources {
            if !is_capture_kind(src.kind) {
                continue;
            }
            let (id, kind, device, visible) = (src.id, src.kind, &src.target, src.visible);
            // Window capture selalu butuh daftar jendela nyata untuk
            // validasi/pencocokan judul; kamera hanya saat "auto".
            let needs_lists = visible
                && (kind == SourceKind::WindowCapture
                    || (matches!(kind, SourceKind::Camera | SourceKind::CaptureCard)
                        && is_placeholder_device(device)));
            // Sesi window yang error: enumerasi ulang segar saat retry
            // (jendela mungkin baru dibuka / judulnya berubah).
            let window_retry = kind == SourceKind::WindowCapture
                && self
                    .sessions
                    .get(&id)
                    .map(|s| s.status().is_error() && s.last_attempt.elapsed() >= Duration::from_secs(2))
                    .unwrap_or(false);
            if window_retry {
                self.device_cache = None;
            }
            let lists = if needs_lists {
                self.cached_devices()
            } else {
                DeviceLists::default()
            };

            let session = self
                .sessions
                .entry(id)
                .or_insert_with(|| Session::new(id, kind, device.clone()));
            session.poll();

            // Browser: ganti URL / interval auto-refresh tanpa restart
            // proses bila sesi hidup; restart hanya bila belum jalan.
            if kind == SourceKind::Browser
                && session.kind == SourceKind::Browser
                && session.browser_tx.is_some()
                && session.child.is_some()
            {
                if session.device != *device {
                    session.device = device.clone();
                    if let Some(tx) = &session.browser_tx {
                        let _ = tx.send(crate::browser::BrowserCommand::Navigate(device.clone()));
                    }
                }
                if session.browser_refresh_secs != src.browser_refresh_secs {
                    session.browser_refresh_secs = src.browser_refresh_secs;
                    // Interval baru berlaku penuh setelah restart ringan
                    // hanya bila user mengubahnya; navigate tidak perlu.
                    if visible {
                        session.start(&lists);
                    }
                }
                session.visible = visible;
                if !visible && session.child.is_some() {
                    session.shutdown();
                }
                continue;
            }

            let config_changed = session.kind != kind
                || session.device != *device
                || (kind == SourceKind::Browser
                    && session.browser_refresh_secs != src.browser_refresh_secs);
            if config_changed {
                session.kind = kind;
                session.device = device.clone();
                session.browser_refresh_secs = src.browser_refresh_secs;
            }
            if !visible {
                if session.visible || session.child.is_some() {
                    session.visible = false;
                    session.shutdown();
                }
                continue;
            }
            let became_visible = !session.visible;
            session.visible = true;
            let cooldown = if kind == SourceKind::WindowCapture {
                Duration::from_secs(2)
            } else {
                RETRY_COOLDOWN
            };
            let retry_due = session.child.is_none()
                && session.status().is_error()
                && session.last_attempt.elapsed() >= cooldown;
            if config_changed || became_visible || retry_due {
                session.start(&lists);
            }
        }
    }

    /// Muat ulang halaman browser source `id` sekarang (tombol UI).
    /// Bila sesi belum jalan, sync berikutnya yang akan memulainya.
    pub fn refresh_browser(&mut self, id: u64) {
        if let Some(session) = self.sessions.get_mut(&id) {
            if let Some(tx) = &session.browser_tx {
                let _ = tx.send(crate::browser::BrowserCommand::Reload);
                session.last_attempt = Instant::now();
            } else if session.visible {
                session.start(&DeviceLists::default());
            }
        }
    }

    /// Frame terakhir source `id`:
    /// `(generation, rgb24, width, height, status)`.
    /// `None` bila belum ada frame (belum start / masih Starting / error
    /// sebelum frame pertama / berhenti) — cek [`CaptureManager::status`]
    /// untuk sebabnya. Bandingkan `generation` untuk tahu frame baru.
    pub fn frame(
        &self,
        id: u64,
    ) -> Option<(u64, Arc<Vec<u8>>, u32, u32, CaptureStatus)> {
        let session = self.sessions.get(&id)?;
        if let Some(browser) = &session.browser_shared {
            let shared = browser.lock().ok()?;
            let frame = shared.frame.as_ref()?.clone();
            return Some((
                shared.generation,
                frame,
                FRAME_WIDTH,
                FRAME_HEIGHT,
                shared.status.clone(),
            ));
        }
        let shared = session.shared.lock().ok()?;
        let frame = shared.frame.as_ref()?.clone();
        Some((
            shared.generation,
            frame,
            FRAME_WIDTH,
            FRAME_HEIGHT,
            shared.status.clone(),
        ))
    }

    /// Status source `id`; `None` bila id tidak punya sesi capture
    /// (bukan source capture / belum pernah di-sync).
    pub fn status(&self, id: u64) -> Option<CaptureStatus> {
        self.sessions.get(&id).map(|session| session.status())
    }

    /// Hentikan semua sesi capture (proses ffmpeg dibunuh).
    pub fn stop_all(&mut self) {
        for session in self.sessions.values_mut() {
            session.visible = false;
            session.shutdown();
        }
    }

    /// Enumerasi perangkat dengan cache singkat, hanya untuk resolve
    /// pilihan "auto" saat start (bukan tiap sync).
    fn cached_devices(&mut self) -> DeviceLists {
        if let Some((at, lists)) = &self.device_cache {
            if at.elapsed() < DEVICE_CACHE_TTL {
                return lists.clone();
            }
        }
        let lists = enumerate_devices();
        self.device_cache = Some((Instant::now(), lists.clone()));
        lists
    }
}

impl Drop for CaptureManager {
    fn drop(&mut self) {
        self.stop_all();
    }
}

// ------------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    const DSHOW_SAMPLE: &str = "\
[dshow @ 000001f2a3b4c5d0] DirectShow video devices (some may be both video and audio devices)\n\
[dshow @ 000001f2a3b4c5d0]  \"Integrated Camera\"\n\
[dshow @ 000001f2a3b4c5d0]     Alternative name \"@device_pnp_\\\\?\\usb#vid_04f2&pid_b67c\"\n\
[dshow @ 000001f2a3b4c5d0]  \"USB Capture Card\"\n\
[dshow @ 000001f2a3b4c5d0]     Alternative name \"@device_pnp_\\\\?\\usb#vid_534d&pid_2109\"\n\
[dshow @ 000001f2a3b4c5d0] DirectShow audio devices\n\
[dshow @ 000001f2a3b4c5d0]  \"Microphone (Realtek(R) Audio)\"\n\
[dshow @ 000001f2a3b4c5d0]     Alternative name \"@device_cm_{33D9A762-90C8-11D0-BD43-00A0C911CE86}\"\n\
[dshow @ 000001f2a3b4c5d0]  \"Stereo Mix (Realtek(R) Audio)\"\n\
dummy: Immediate exit requested\n";

    #[test]
    fn parse_dshow_modern() {
        let (video, audio) = parse_dshow_devices(DSHOW_SAMPLE);
        assert_eq!(video, ["Integrated Camera", "USB Capture Card"]);
        assert_eq!(
            audio,
            [
                "Microphone (Realtek(R) Audio)",
                "Stereo Mix (Realtek(R) Audio)"
            ]
        );
    }

    #[test]
    fn parse_dshow_old_format_and_dedupe() {
        let text = "\
[dshow @ 0x1] DirectShow video devices\n\
[dshow @ 0x1]  \"USB2.0 HD UVC WebCam\"\n\
[dshow @ 0x1]  \"USB2.0 HD UVC WebCam\"\n\
[dshow @ 0x1] DirectShow audio devices\n\
[dshow @ 0x1]  \"Microphone (USB2.0 HD UVC WebCam)\"\n";
        let (video, audio) = parse_dshow_devices(text);
        assert_eq!(video, ["USB2.0 HD UVC WebCam"]);
        assert_eq!(audio, ["Microphone (USB2.0 HD UVC WebCam)"]);
    }

    #[test]
    fn parse_dshow_suffix_format() {
        let (video, audio) = parse_dshow_devices(
            "[dshow @ 0x1] \"Integrated Camera\" (video)\n[dshow @ 0x1] \"Microphone (Realtek(R) Audio)\" (audio)\n",
        );
        assert_eq!(video, vec!["Integrated Camera"]);
        assert_eq!(audio, vec!["Microphone (Realtek(R) Audio)"]);
    }

    #[test]
    fn parse_dshow_no_devices() {
        let (video, audio) = parse_dshow_devices(
            "[dshow @ 0x1] Could not enumerate video devices (or none found).\n\
             dummy: Immediate exit requested\n",
        );
        assert!(video.is_empty() && audio.is_empty());
        assert_eq!(parse_dshow_devices(""), (vec![], vec![]));
    }

    #[test]
    fn parse_windows_and_asound() {
        assert_eq!(
            parse_window_titles("Notepad\r\nAdiLive\r\nNotepad\r\n\r\n"),
            ["Notepad", "AdiLive"]
        );
        let cards = " 0 [PCH            ]: HDA-Intel - HDA Intel PCH\n\
                     \x20   HDA Intel PCH at 0xf7f34000 irq 31\n\
                     1 [Device         ]: USB-Audio - USB Audio Device\n";
        assert_eq!(
            parse_asound_cards(cards),
            ["HDA-Intel - HDA Intel PCH", "USB-Audio - USB Audio Device"]
        );
    }

    fn joined(args: &[String]) -> String {
        args.join(" ")
    }

    #[test]
    fn args_windows_camera_and_card_dshow() {
        for kind in [SourceKind::Camera, SourceKind::CaptureCard] {
            let args =
                build_args_for(Platform::Windows, kind, "Integrated Camera", None).unwrap();
            assert!(joined(&args).contains("-f dshow -i video=Integrated Camera"));
        }
        assert!(build_args_for(Platform::Windows, SourceKind::Camera, "", None).is_err());
    }

    #[test]
    fn args_windows_display_game_window_gdigrab() {
        for kind in [SourceKind::DisplayCapture, SourceKind::GameCapture] {
            let args = build_args_for(Platform::Windows, kind, "Layar utama", None).unwrap();
            assert!(joined(&args).contains("-f gdigrab -framerate 15 -i desktop"));
        }
        let args = build_args_for(
            Platform::Windows,
            SourceKind::WindowCapture,
            "OBS Studio",
            None,
        )
        .unwrap();
        assert!(joined(&args).contains("-f gdigrab -framerate 15 -i title=OBS Studio"));
        assert!(build_args_for(Platform::Windows, SourceKind::WindowCapture, "", None).is_err());
    }

    #[test]
    fn args_linux_v4l2_and_x11grab() {
        let args =
            build_args_for(Platform::Linux, SourceKind::Camera, "/dev/video0", None).unwrap();
        assert!(joined(&args).contains("-f v4l2 -i /dev/video0"));
        assert!(build_args_for(Platform::Linux, SourceKind::CaptureCard, "", None).is_err());

        for kind in [
            SourceKind::DisplayCapture,
            SourceKind::GameCapture,
            SourceKind::WindowCapture, // fallback desktop
        ] {
            let args = build_args_for(Platform::Linux, kind, "Judul Apa Pun", Some(":0"))
                .unwrap();
            assert!(joined(&args).contains("-f x11grab -framerate 15 -i :0"));
        }
        // Tanpa DISPLAY harus error nyata, bukan diam-diam menebak.
        assert!(build_args_for(Platform::Linux, SourceKind::DisplayCapture, "", None).is_err());
        assert!(
            build_args_for(Platform::Linux, SourceKind::DisplayCapture, "", Some("  "))
                .is_err()
        );
    }

    #[test]
    fn args_output_rawvideo_letterbox() {
        let args =
            build_args_for(Platform::Linux, SourceKind::Camera, "/dev/video2", None).unwrap();
        let text = joined(&args);
        assert!(text.starts_with("-hide_banner -loglevel error"));
        assert!(text.contains("-an -vf fps=15,scale=640:360:force_original_aspect_ratio=decrease,pad=640:360:(ow-iw)/2:(oh-ih)/2,format=rgb24"));
        assert!(text.ends_with("-f rawvideo pipe:1"));
        assert_eq!(FRAME_BYTES, 640 * 360 * 3);
        // Kind non-capture ditolak.
        assert!(build_args_for(Platform::Linux, SourceKind::Text, "", None).is_err());
        assert!(is_capture_kind(SourceKind::Browser));
        assert!(is_capture_kind(SourceKind::CaptureCard));
    }

    #[test]
    fn resolve_auto_first_device() {
        let lists = DeviceLists {
            video: vec!["Cam A".into(), "Cam B".into()],
            ..Default::default()
        };
        // Placeholder/kosong -> perangkat pertama.
        for device in ["", "Kamera bawaan", "Capture card USB"] {
            assert_eq!(
                resolve_target(Platform::Windows, SourceKind::Camera, device, &lists)
                    .unwrap(),
                "Cam A"
            );
        }
        // Pilihan eksplisit diteruskan apa adanya.
        assert_eq!(
            resolve_target(Platform::Windows, SourceKind::Camera, "Cam B", &lists).unwrap(),
            "Cam B"
        );
        // Tidak ada perangkat -> error nyata.
        assert!(resolve_target(
            Platform::Linux,
            SourceKind::Camera,
            "",
            &DeviceLists::default()
        )
        .is_err());
    }

    #[test]
    fn resolve_window_and_desktop() {
        let lists = DeviceLists::default();
        // Window Windows belum dipilih -> error; sudah dipilih -> judulnya.
        assert!(resolve_target(
            Platform::Windows,
            SourceKind::WindowCapture,
            "Jendela aplikasi",
            &lists
        )
        .is_err());
        assert_eq!(
            resolve_target(
                Platform::Windows,
                SourceKind::WindowCapture,
                "Notepad",
                &lists
            )
            .unwrap(),
            "Notepad"
        );
        // Window Linux fallback desktop (target kosong, args pakai DISPLAY).
        assert_eq!(
            resolve_target(
                Platform::Linux,
                SourceKind::WindowCapture,
                "Jendela aplikasi",
                &lists
            )
            .unwrap(),
            ""
        );
        for kind in [SourceKind::DisplayCapture, SourceKind::GameCapture] {
            assert_eq!(
                resolve_target(Platform::Windows, kind, "apa pun", &lists).unwrap(),
                ""
            );
        }
        assert!(resolve_target(Platform::Linux, SourceKind::Text, "", &lists).is_err());
    }

    #[test]
    fn match_window_title_fuzzy() {
        let windows = vec![
            "AdiLive v1.1.2".to_string(),
            "Dokumen baru - Notepad".to_string(),
            "YouTube - Google Chrome".to_string(),
        ];
        assert_eq!(match_window_title("Dokumen baru - Notepad", &windows).unwrap(), "Dokumen baru - Notepad");
        // Judul berubah (tab berganti) tetap ketemu lewat inti/aplikasi.
        assert_eq!(match_window_title("Tab lama - Google Chrome", &windows).unwrap(), "YouTube - Google Chrome");
        assert_eq!(match_window_title("notepad", &windows).unwrap(), "Dokumen baru - Notepad");
        assert!(match_window_title("Aplikasi Yang Sudah Tutup", &windows).is_none());
        // AdiLive sendiri tidak dipilih untuk target lain.
        assert!(match_window_title("AdiLive", &windows).is_some());
    }

    #[test]
    fn manager_ignores_non_capture_and_hidden() {
        let mut manager = CaptureManager::new();
        manager.sync(&[
            SyncSource { id: 1, kind: SourceKind::Text, target: String::new(), visible: true, browser_refresh_secs: 0 },
            SyncSource { id: 2, kind: SourceKind::Camera, target: "Kamera bawaan".into(), visible: false, browser_refresh_secs: 0 },
        ]);
        // Non-capture tidak punya sesi; capture tersembunyi berhenti
        // tanpa menjalankan ffmpeg.
        assert_eq!(manager.status(1), None);
        assert_eq!(manager.status(2), Some(CaptureStatus::Stopped));
        assert!(manager.frame(2).is_none());
        // Source hilang dari daftar -> sesi dibuang.
        manager.sync(&[]);
        assert_eq!(manager.status(2), None);
        manager.stop_all();
    }

    #[test]
    fn manager_visible_source_actually_starts() {
        // Regresi: sesi baru yang langsung terlihat harus benar-benar
        // start (Starting/Error), bukan diam di Stopped.
        let mut manager = CaptureManager::new();
        manager.sync(&[SyncSource {
            id: 7,
            kind: SourceKind::Camera,
            target: "/dev/video99-tidak-ada".into(),
            visible: true,
            browser_refresh_secs: 0,
        }]);
        assert_ne!(manager.status(7), Some(CaptureStatus::Stopped));
        assert_ne!(manager.status(7), None);
        manager.stop_all();
        assert_eq!(manager.status(7), Some(CaptureStatus::Stopped));
    }
}
