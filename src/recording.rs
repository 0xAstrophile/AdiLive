//! Rekaman lokal AdiLive via ffmpeg.
//!
//! Alur jujur: canvas program dirender sebagai frame RGB mentah di thread
//! latar (latar gradasi + kotak tiap source yang terlihat + indikator REC),
//! dipipe ke ffmpeg, ditambah overlay teks nama scene + timecode
//! (drawtext, bila font ditemukan) dan audio PCM campuran dari mixer
//! (TCP localhost) bila tersedia. Stop menutup pipe
//! sehingga ffmpeg memfinalisasi file MP4 (libx264/AAC) atau WebM
//! (libvpx-vp9/Opus). Log rekaman ditulis di file `.log` pendamping.
//!
//! Source capture yang framenya tersedia dikomposit dari frame asli;
//! source lain dirender sebagai kotak layout.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct RecSource {
    pub id: u64,
    pub name: String,
    pub kind_label: String,
    pub color: [u8; 3],
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub opacity: f32,
    pub visible: bool,
    /// Teks untuk source Text/Chatbox (drawtext di rekaman).
    pub text: String,
    pub font_size: f32,
}

#[derive(Clone)]
pub struct RecConfig {
    pub output_dir: PathBuf,
    pub format: String, // "mp4" | "webm"
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate_kbps: u32,
    pub scene_name: String,
    pub sources: Vec<RecSource>,
    pub filename_prefix: String,
    /// Port TCP localhost PCM s16le 48kHz stereo dari audio engine.
    pub audio_tcp_port: Option<u16>,
    pub audio_bitrate_kbps: u32,
    /// Provider frame capture asli per source id: (rgb24, w, h).
    pub frame_provider: Option<
        std::sync::Arc<dyn Fn(u64) -> Option<(std::sync::Arc<Vec<u8>>, u32, u32)> + Send + Sync>,
    >,
}

pub struct Recorder {
    child: Child,
    stop: Arc<AtomicBool>,
    writer: Option<std::thread::JoinHandle<()>>,
    pub path: PathBuf,
    pub log_path: PathBuf,
    started: Instant,
    frames_written: Arc<std::sync::atomic::AtomicU64>,
}

impl Recorder {
    pub fn start(cfg: RecConfig) -> Result<Recorder, String> {
        let ffmpeg = find_ffmpeg().ok_or_else(|| {
            "ffmpeg bawaan AdiLive tidak ditemukan (folder runtime) — pasang ulang AdiLive Setup/Portable lengkap, tidak perlu install ffmpeg sendiri."
                .to_string()
        })?;
        std::fs::create_dir_all(&cfg.output_dir).map_err(|e| {
            format!(
                "gagal membuat folder rekaman {}: {e}",
                cfg.output_dir.display()
            )
        })?;
        let ext = if cfg.format.eq_ignore_ascii_case("webm") {
            "webm"
        } else {
            "mp4"
        };
        let stamp = fmt_timestamp_utc(now_secs());
        let base = format!(
            "{}_{}",
            sanitize_filename(&cfg.filename_prefix),
            stamp
        );
        let path = cfg.output_dir.join(format!("{base}.{ext}"));
        let log_path = cfg.output_dir.join(format!("{base}.log"));
        let font = find_font();
        let args = build_args(&cfg, &path, font.as_deref());

        let mut log = String::new();
        log.push_str(&format!("AdiLive {} — log rekaman\n", crate::model::VERSION));
        log.push_str(&format!("Mulai (UTC): {}\n", stamp));
        log.push_str(&format!("Scene program: {}\n", cfg.scene_name));
        log.push_str(&format!(
            "Format: {} {}x{} @{}fps {}kbps\n",
            ext, cfg.width, cfg.height, cfg.fps, cfg.bitrate_kbps
        ));
        log.push_str("Source terlihat:\n");
        for s in cfg.sources.iter().filter(|s| s.visible) {
            log.push_str(&format!("  - {} ({})\n", s.name, s.kind_label));
        }
        log.push_str(&format!(
            "Perintah: {} {}\n",
            ffmpeg.display(),
            args.join(" ")
        ));
        log.push_str(
            if cfg.audio_tcp_port.is_some() {
                "Catatan: audio PCM campuran mixer AdiLive via TCP localhost; \
                 frame capture asli dikomposit bila tersedia.\n"
            } else {
                "Catatan: audio engine tidak tersedia, trek audio senyap.\n"
            },
        );
        std::fs::write(&log_path, &log)
            .map_err(|e| format!("gagal menulis log {}: {e}", log_path.display()))?;

        let stderr_file = std::fs::OpenOptions::new()
            .append(true)
            .open(&log_path)
            .map_err(|e| format!("gagal membuka log: {e}"))?;

        let mut child = Command::new(&ffmpeg)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::from(stderr_file))
            .spawn()
            .map_err(|e| format!("gagal menjalankan ffmpeg: {e}"))?;

        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| "pipe stdin ffmpeg tidak tersedia".to_string())?;

        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let frames_written = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let frames_counter = Arc::clone(&frames_written);
        let (w, h, fps) = (cfg.width, cfg.height, cfg.fps.max(1));
        let sources = cfg.sources.clone();
        let frame_provider = cfg.frame_provider.clone();
        let writer = std::thread::spawn(move || {
            let frame_dur = Duration::from_millis((1000 / fps.max(1)) as u64);
            let start = Instant::now();
            let mut buf = vec![0u8; (w * h * 3) as usize];
            let mut frame_idx: u64 = 0;
            while !stop_flag.load(Ordering::Relaxed) {
                let t = start.elapsed().as_secs_f32();
                render_frame(&mut buf, w, h, t, &sources);
                if let Some(provider) = &frame_provider {
                    composite_capture_frames(&mut buf, w, h, &sources, provider.as_ref());
                }
                if stdin.write_all(&buf).is_err() {
                    break; // ffmpeg mati / pipe tertutup
                }
                frame_idx += 1;
                frames_counter.store(frame_idx, Ordering::Relaxed);
                let target = start + frame_dur * (frame_idx as u32);
                let now = Instant::now();
                if target > now {
                    std::thread::sleep(target - now);
                }
            }
            // stdin drop di sini -> ffmpeg memfinalisasi file.
        });

        Ok(Recorder {
            child,
            stop,
            writer: Some(writer),
            path,
            log_path,
            started: Instant::now(),
            frames_written,
        })
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    pub fn frames(&self) -> u64 {
        self.frames_written.load(Ordering::Relaxed)
    }

    /// Stop + finalisasi. Mengembalikan path file video.
    pub fn stop(mut self) -> Result<PathBuf, String> {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
        // Tunggu ffmpeg selesai menulis moov/webm header; paksa kill bila macet.
        let deadline = Instant::now() + Duration::from_secs(20);
        let status = loop {
            match self.child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if Instant::now() > deadline {
                        let _ = self.child.kill();
                        break self
                            .child
                            .wait()
                            .map_err(|e| format!("gagal menunggu ffmpeg: {e}"))?;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => return Err(format!("gagal memeriksa ffmpeg: {e}")),
            }
        };
        let size = std::fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);
        let note = format!(
            "\nSelesai: durasi {:.1} dtk, {} frame, status ffmpeg: {}, ukuran file: {} byte\n",
            self.elapsed().as_secs_f32(),
            self.frames(),
            status,
            size
        );
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&self.log_path) {
            let _ = f.write_all(note.as_bytes());
        }
        if size == 0 {
            return Err(format!(
                "ffmpeg selesai ({status}) tapi file rekaman kosong: {}. Lihat log {}",
                self.path.display(),
                self.log_path.display()
            ));
        }
        Ok(self.path.clone())
    }
}

/// Cari tool FFmpeg yang dibundel bersama AdiLive lebih dulu, baru PATH.
/// Setup/Portable menaruhnya di `runtime/`; salinan di samping EXE juga sah.
pub fn find_tool(name: &str) -> Option<PathBuf> {
    let exe = if cfg!(windows) && !name.ends_with(".exe") {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(dir) = std::env::var("ADILIVE_FFMPEG_DIR") {
        if !dir.trim().is_empty() { roots.push(PathBuf::from(dir)); }
    }
    if let Ok(current) = std::env::current_exe() {
        if let Some(dir) = current.parent() {
            roots.push(dir.join("runtime"));
            roots.push(dir.to_path_buf());
            roots.push(dir.join("tools").join("ffmpeg").join("bin"));
            roots.push(dir.join("ffmpeg").join("bin"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd.join("runtime"));
        roots.push(cwd);
    }
    for root in roots {
        let cand = root.join(&exe);
        if cand.is_file() { return Some(cand); }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join(&exe);
            if cand.is_file() { return Some(cand); }
        }
    }
    #[cfg(windows)]
    {
        for cand in [r"C:\ffmpeg\bin", r"C:\Program Files\ffmpeg\bin"] {
            let p = PathBuf::from(cand).join(&exe);
            if p.is_file() { return Some(p); }
        }
    }
    None
}

pub fn find_ffmpeg() -> Option<PathBuf> { find_tool("ffmpeg") }
pub fn find_ffplay() -> Option<PathBuf> { find_tool("ffplay") }

fn find_font() -> Option<PathBuf> {
    let candidates: &[&str] = if cfg!(windows) {
        &[
            r"C:\Windows\Fonts\arial.ttf",
            r"C:\Windows\Fonts\segoeui.ttf",
        ]
    } else {
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/System/Library/Fonts/Supplemental/Arial.ttf",
        ]
    };
    candidates
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
}

/// Escape teks untuk filter drawtext ffmpeg.
pub fn escape_drawtext(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ':' => out.push_str("\\:"),
            '\'' => out.push_str("\\'"),
            '%' => out.push_str("\\%"),
            '[' | ']' | ',' | ';' => {
                out.push('\\');
                out.push(c);
            }
            '\n' | '\r' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

pub fn build_args(cfg: &RecConfig, out: &Path, font: Option<&Path>) -> Vec<String> {
    let webm = cfg.format.eq_ignore_ascii_case("webm");
    let mut args: Vec<String> = vec![
        "-y".into(),
        "-f".into(),
        "rawvideo".into(),
        "-pix_fmt".into(),
        "rgb24".into(),
        "-s".into(),
        format!("{}x{}", cfg.width, cfg.height),
        "-r".into(),
        cfg.fps.to_string(),
        "-i".into(),
        "pipe:0".into(),
    ];
    if let Some(port) = cfg.audio_tcp_port {
        args.extend([
            "-f".into(), "s16le".into(), "-ar".into(), "48000".into(),
            "-ac".into(), "2".into(), "-i".into(),
            format!("tcp://127.0.0.1:{port}"),
        ]);
    } else {
        args.extend([
            "-f".into(), "lavfi".into(), "-i".into(),
            "anullsrc=channel_layout=stereo:sample_rate=48000".into(),
        ]);
    }
    if let Some(font) = font {
        let font_esc = font
            .to_string_lossy()
            .replace('\\', "/")
            .replace(':', "\\:");
        let mut filters: Vec<String> = Vec::new();
        for src in cfg.sources.iter().filter(|s| s.visible && !s.text.trim().is_empty()) {
            let fontsize = (src.font_size * cfg.height as f32 / 720.0).clamp(12.0, 96.0) as u32;
            let x = (src.x.clamp(0.0, 1.0) * cfg.width as f32) as u32 + 8;
            let y = (src.y.clamp(0.0, 1.0) * cfg.height as f32) as u32 + 8;
            for (i, line) in src.text.lines().take(8).enumerate() {
                if line.trim().is_empty() { continue; }
                filters.push(format!(
                    "drawtext=fontfile='{font_esc}':text='{}':fontsize={fontsize}:fontcolor=white:box=1:boxcolor=black@0.45:boxborderw=6:x={x}:y={}",
                    escape_drawtext(line),
                    y + i as u32 * (fontsize + 8)
                ));
            }
        }
        if !filters.is_empty() {
            args.push("-vf".into());
            args.push(filters.join(","));
        }
    }
    args.extend([
        "-map".into(),
        "0:v".into(),
        "-map".into(),
        "1:a".into(),
        "-shortest".into(),
    ]);
    if webm {
        args.extend([
            "-c:v".into(),
            "libvpx-vp9".into(),
            "-b:v".into(),
            format!("{}k", cfg.bitrate_kbps),
            "-deadline".into(),
            "realtime".into(),
            "-cpu-used".into(),
            "5".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-c:a".into(),
            "libopus".into(),
            "-b:a".into(),
            format!("{}k", cfg.audio_bitrate_kbps.clamp(64, 320)),
        ]);
    } else {
        args.extend([
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            "veryfast".into(),
            "-b:v".into(),
            format!("{}k", cfg.bitrate_kbps),
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-c:a".into(),
            "aac".into(),
            "-b:a".into(),
            format!("{}k", cfg.audio_bitrate_kbps.clamp(64, 320)),
            "-movflags".into(),
            "+faststart".into(),
        ]);
    }
    args.push(out.to_string_lossy().into_owned());
    args
}

/// Render satu frame RGB24: gradasi latar + latar source terlihat.
/// Tanpa overlay paksa (REC/timecode/bar). Murni & bisa ditest.
pub fn render_frame(buf: &mut [u8], w: u32, h: u32, t: f32, sources: &[RecSource]) {
    let (w, h) = (w as usize, h as usize);
    if buf.len() < w * h * 3 || w == 0 || h == 0 {
        return;
    }
    // Latar gradasi vertikal gelap kebiruan + gelombang diagonal halus.
    for y in 0..h {
        let fy = y as f32 / h as f32;
        for x in 0..w {
            let fx = x as f32 / w as f32;
            let wave = ((fx * 6.0 + fy * 3.0 + t * 0.7).sin() * 0.5 + 0.5) * 14.0;
            let i = (y * w + x) * 3;
            buf[i] = (14.0 + fy * 10.0 + wave * 0.4) as u8;
            buf[i + 1] = (16.0 + fy * 14.0 + wave * 0.6) as u8;
            buf[i + 2] = (26.0 + fy * 26.0 + wave) as u8;
        }
    }
    // Kotak tiap source.
    for s in sources.iter().filter(|s| s.visible) {
        let x0 = (s.x.clamp(0.0, 1.0) * w as f32) as usize;
        let y0 = (s.y.clamp(0.0, 1.0) * h as f32) as usize;
        let x1 = (((s.x + s.w).clamp(0.0, 1.0)) * w as f32) as usize;
        let y1 = (((s.y + s.h).clamp(0.0, 1.0)) * h as f32) as usize;
        let a = s.opacity.clamp(0.0, 1.0);
        for y in y0..y1.min(h) {
            for x in x0..x1.min(w) {
                let i = (y * w + x) * 3;
                // Color = warna penuh; source lain = latar gelap netral
                // (frame capture/browser/image dikomposit di atasnya;
                // teks digambar drawtext). Tidak ada border/kotak warna
                // yang menyamar sebagai isi.
                let (r, g, b) = if s.kind_label == "Color" {
                    (s.color[0], s.color[1], s.color[2])
                } else {
                    (16u8, 19u8, 26u8)
                };
                buf[i] = blend(buf[i], r, a);
                buf[i + 1] = blend(buf[i + 1], g, a);
                buf[i + 2] = blend(buf[i + 2], b, a);
            }
        }
    }
    let _ = t;

}

/// Komposit frame capture asli (rgb24) ke kotak source, nearest-neighbor.
pub fn composite_capture_frames(
    buf: &mut [u8], w: u32, h: u32, sources: &[RecSource],
    provider: &dyn Fn(u64) -> Option<(std::sync::Arc<Vec<u8>>, u32, u32)>,
) {
    let (w, h) = (w as usize, h as usize);
    for s in sources.iter().filter(|s| s.visible) {
        let Some((frame, fw, fh)) = provider(s.id) else { continue };
        if fw == 0 || fh == 0 || frame.len() < (fw * fh * 3) as usize { continue; }
        let x0 = (s.x.clamp(0.0, 1.0) * w as f32) as usize;
        let y0 = (s.y.clamp(0.0, 1.0) * h as f32) as usize;
        let x1 = (((s.x + s.w).clamp(0.0, 1.0)) * w as f32) as usize;
        let y1 = (((s.y + s.h).clamp(0.0, 1.0)) * h as f32) as usize;
        if x1 <= x0 || y1 <= y0 { continue; }
        let a = s.opacity.clamp(0.0, 1.0);
        for y in y0..y1.min(h) {
            let sy = ((y - y0) * fh as usize / (y1 - y0)).min(fh as usize - 1);
            for x in x0..x1.min(w) {
                let sx = ((x - x0) * fw as usize / (x1 - x0)).min(fw as usize - 1);
                let si = (sy * fw as usize + sx) * 3;
                let di = (y * w + x) * 3;
                for c in 0..3 {
                    buf[di + c] = blend(buf[di + c], frame[si + c], a);
                }
            }
        }
    }
}

fn blend(dst: u8, src: u8, a: f32) -> u8 {
    (dst as f32 * (1.0 - a) + src as f32 * a).clamp(0.0, 255.0) as u8
}

pub fn sanitize_filename(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "AdiLive".to_string()
    } else {
        trimmed.to_string()
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Format `YYYYMMDD-HHMMSS` UTC dari epoch detik (algoritma civil date).
pub fn fmt_timestamp_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (hh, mm, ss) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // Howard Hinnant civil_from_days
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}{m:02}{d:02}-{hh:02}{mm:02}{ss:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(format: &str) -> RecConfig {
        RecConfig {
            output_dir: PathBuf::from("/tmp"),
            format: format.into(),
            width: 1280,
            height: 720,
            fps: 30,
            bitrate_kbps: 6000,
            scene_name: "LIVE: Utama 'tes'".into(),
            sources: vec![RecSource {
                id: 1,
                name: "Judul".into(),
                kind_label: "Text".into(),
                color: [0, 0, 0],
                x: 0.05,
                y: 0.05,
                w: 0.5,
                h: 0.1,
                opacity: 1.0,
                visible: true,
                text: "LIVE: Utama 'tes'".into(),
                font_size: 28.0,
            }],
            filename_prefix: "AdiLive".into(),
            audio_tcp_port: None,
            audio_bitrate_kbps: 160,
            frame_provider: None,
        }
    }

    #[test]
    fn escape_drawtext_specials() {
        assert_eq!(escape_drawtext("a:b'c%d\\e"), "a\\:b\\'c\\%d\\\\e");
        assert_eq!(escape_drawtext("baris\nbaru"), "baris baru");
    }

    #[test]
    fn args_mp4_and_webm() {
        let mp4 = build_args(&cfg("mp4"), Path::new("/tmp/x.mp4"), None);
        assert!(mp4.iter().any(|a| a == "libx264"));
        assert!(mp4.iter().any(|a| a == "aac"));
        assert_eq!(mp4.last().unwrap(), "/tmp/x.mp4");
        let webm = build_args(&cfg("webm"), Path::new("/tmp/x.webm"), None);
        assert!(webm.iter().any(|a| a == "libvpx-vp9"));
        assert!(webm.iter().any(|a| a == "libopus"));
        // dengan font -> ada drawtext berisi teks source ter-escape
        let with_font = build_args(
            &cfg("mp4"),
            Path::new("/tmp/x.mp4"),
            Some(Path::new("/usr/share/fonts/DejaVuSans.ttf")),
        );
        let vf = with_font
            .iter()
            .find(|a| a.contains("drawtext"))
            .expect("drawtext ada");
        assert!(vf.contains("LIVE\\: Utama"));
    }

    #[test]
    fn render_frame_changes_over_time() {
        let src = vec![RecSource {
            id: 7,
            name: "Bar".into(),
            kind_label: "Color".into(),
            color: [200, 30, 30],
            x: 0.1,
            y: 0.1,
            w: 0.3,
            h: 0.3,
            opacity: 1.0,
            visible: true, text: String::new(), font_size: 28.0,
        }];
        let mut a = vec![0u8; 320 * 180 * 3];
        let mut b = vec![0u8; 320 * 180 * 3];
        render_frame(&mut a, 320, 180, 0.0, &src);
        render_frame(&mut b, 320, 180, 1.5, &src);
        assert_ne!(a, b);
        // piksel di tengah kotak Color kemerahan
        let i = ((0.25 * 180.0) as usize * 320 + (0.25 * 320.0) as usize) * 3;
        assert!(a[i] > 100, "R={}", a[i]);
    }

    #[test]
    fn timestamp_known_value() {
        // 2026-12-26 01:57:09 UTC = epoch?
        assert_eq!(fmt_timestamp_utc(0), "19700101-000000");
        assert_eq!(fmt_timestamp_utc(1_700_000_000), "20231114-221320");
    }

    #[test]
    fn record_mp4_and_webm_finalize() {
        if find_ffmpeg().is_none() {
            return; // mesin tanpa ffmpeg: lewati, bukan gagal palsu
        }
        for format in ["mp4", "webm"] {
            let dir = std::env::temp_dir()
                .join(format!("adilive-rec-test-{}-{format}", std::process::id()));
            let cfg = RecConfig {
                output_dir: dir.clone(),
                format: format.into(),
                width: 320,
                height: 180,
                fps: 10,
                bitrate_kbps: 800,
                scene_name: "Scene Tes".into(),
                sources: vec![RecSource {
                    id: 7,
                    name: "Kamera".into(),
                    kind_label: "Kamera".into(),
                    color: [40, 90, 140],
                    x: 0.6,
                    y: 0.5,
                    w: 0.35,
                    h: 0.45,
                    opacity: 1.0,
                    visible: true,
                    text: String::new(),
                    font_size: 28.0,
                }],
                filename_prefix: "AdiLiveTest".into(),
                audio_tcp_port: None,
                audio_bitrate_kbps: 160,
                frame_provider: None,
            };
            let rec = Recorder::start(cfg).expect("recorder mulai");
            std::thread::sleep(Duration::from_millis(1300));
            let log_path = rec.log_path.clone();
            let path = rec.stop().expect("recorder stop/finalize");
            let size = std::fs::metadata(&path).unwrap().len();
            assert!(size > 1000, "{format} terlalu kecil: {size} byte");
            assert!(log_path.is_file(), "log rekaman harus ada");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn args_audio_tcp_and_composite() {
        let mut c = cfg("mp4");
        c.audio_tcp_port = Some(45678);
        let args = build_args(&c, Path::new("/tmp/x.mp4"), None);
        assert!(args.iter().any(|a| a == "tcp://127.0.0.1:45678"));
        assert!(!args.iter().any(|a| a.contains("anullsrc")));
        let src = vec![RecSource { id: 3, name: "Cam".into(), kind_label: "Kamera".into(),
            color: [0,0,0], x: 0.0, y: 0.0, w: 1.0, h: 1.0, opacity: 1.0, visible: true, text: String::new(), font_size: 28.0 }];
        let mut buf = vec![0u8; 4 * 4 * 3];
        let frame = std::sync::Arc::new(vec![255u8, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0]);
        composite_capture_frames(&mut buf, 4, 4, &src, &|id| {
            assert_eq!(id, 3); Some((frame.clone(), 2, 2))
        });
        assert_eq!(&buf[0..3], &[255, 0, 0]);
    }

    #[test]
    fn record_with_tcp_pcm_audio_is_not_silent() {
        if find_ffmpeg().is_none() { return; }
        use std::io::Write as _;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut phase = 0f32;
                for _ in 0..300 {
                    let mut pcm = Vec::with_capacity(480 * 4);
                    for _ in 0..480 {
                        phase += 2.0 * std::f32::consts::PI * 440.0 / 48000.0;
                        let v = (phase.sin() * 12000.0) as i16;
                        pcm.extend_from_slice(&v.to_le_bytes());
                        pcm.extend_from_slice(&v.to_le_bytes());
                    }
                    if stream.write_all(&pcm).is_err() { break; }
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        });
        let dir = std::env::temp_dir().join(format!("adilive-audio-test-{}", std::process::id()));
        let mut cfg = cfg("mp4");
        cfg.output_dir = dir.clone();
        cfg.width = 320; cfg.height = 180; cfg.fps = 10;
        cfg.audio_tcp_port = Some(port);
        let rec = Recorder::start(cfg).expect("recorder mulai");
        std::thread::sleep(Duration::from_millis(1600));
        let path = rec.stop().expect("recorder stop");
        let _ = server.join();
        let out = std::process::Command::new(find_ffmpeg().unwrap())
            .args(["-i"]).arg(&path)
            .args(["-af", "volumedetect", "-f", "null", "-"])
            .output().expect("volumedetect");
        let text = String::from_utf8_lossy(&out.stderr);
        let mean: f32 = text.lines().find(|l| l.contains("mean_volume"))
            .and_then(|l| l.split(':').last())
            .and_then(|v| v.trim().trim_end_matches(" dB").parse().ok())
            .unwrap_or(-999.0);
        assert!(mean > -60.0, "audio rekaman senyap, mean_volume={mean} dB\n{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanitize() {
        assert_eq!(sanitize_filename("Adi Live!"), "Adi_Live");
        assert_eq!(sanitize_filename("///"), "AdiLive");
    }
}
