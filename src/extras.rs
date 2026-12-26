//! Perilaku aman hasil bedah referensi (clean-room, ditulis sendiri):
//! diagnostik jujur, impor profil OBS JSON, remote control lokal + QR,
//! status virtual camera, dan parsing hotkey. Tidak ada MediaSDK yang
//! dibundel dan tidak ada branding pihak lain yang dipakai.

use crate::model::{AppState, Scene, Source, SourceKind};
use std::io::{Read, Write};
use std::net::{TcpListener, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;

// ------------------------------------------------------------- diagnostik

/// Baca (idle, total) jiffies dari /proc/stat (Linux). None di OS lain /
/// bila tidak terbaca — UI menampilkan "—", bukan angka karangan.
pub fn read_cpu_times() -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/stat").ok()?;
    let line = text.lines().next()?;
    let nums: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|n| n.parse().ok())
        .collect();
    if nums.len() < 5 {
        return None;
    }
    let idle = nums[3] + nums[4]; // idle + iowait
    let total: u64 = nums.iter().sum();
    Some((idle, total))
}

pub fn cpu_percent(prev: (u64, u64), cur: (u64, u64)) -> Option<f32> {
    let total_delta = cur.1.checked_sub(prev.1)?;
    let idle_delta = cur.0.checked_sub(prev.0)?;
    if total_delta == 0 {
        return None;
    }
    Some((1.0 - idle_delta as f32 / total_delta as f32) * 100.0)
}

/// (terpakai MB, total MB) dari /proc/meminfo.
pub fn read_memory_mb() -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let get = |key: &str| -> Option<u64> {
        text.lines()
            .find(|l| l.starts_with(key))?
            .split_whitespace()
            .nth(1)?
            .parse()
            .ok()
    };
    let total_kb = get("MemTotal:")?;
    let avail_kb = get("MemAvailable:")?;
    Some(((total_kb - avail_kb) / 1024, total_kb / 1024))
}

pub fn ffmpeg_version() -> Option<String> {
    let ffmpeg = crate::recording::find_ffmpeg()?;
    let out = std::process::Command::new(ffmpeg)
        .arg("-version")
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().next().map(|l| l.trim().to_string())
}

pub fn diag_report(
    cpu: Option<f32>,
    preview_fps: f32,
    program_fps: f32,
    encoder_fps: Option<f32>,
    live: &str,
    recording: bool,
) -> String {
    let cpu_s = cpu.map(|c| format!("{c:.0}%")).unwrap_or_else(|| "—".into());
    let mem_s = read_memory_mb()
        .map(|(used, total)| format!("{used} / {total} MB"))
        .unwrap_or_else(|| "—".into());
    let enc_s = encoder_fps
        .map(|f| format!("{f:.0}"))
        .unwrap_or_else(|| "—".into());
    format!(
        "AdiLive {} — laporan diagnostik\n\
         OS: {} ({})\n\
         CPU: {} · GPU: — · RAM sistem: {}\n\
         FPS Preview: {:.0} · Program: {:.0} · Encoder: {}\n\
         Status LIVE: {} · Rekaman: {}\n\
         ffmpeg: {}\n\
         TikTok MediaSDK: belum terhubung (tidak dibundel AdiLive)\n",
        crate::model::VERSION,
        std::env::consts::OS,
        std::env::consts::ARCH,
        cpu_s,
        mem_s,
        preview_fps,
        program_fps,
        enc_s,
        live,
        if recording { "jalan" } else { "mati" },
        ffmpeg_version().unwrap_or_else(|| "tidak ditemukan".into()),
    )
}

// ------------------------------------------------------- virtual camera

#[derive(Clone, Debug)]
pub struct VirtualCamStatus {
    pub available: bool,
    pub detail: String,
}

/// Status jujur: AdiLive belum punya driver virtual camera sendiri.
/// Di Linux dicek keberadaan v4l2loopback + /dev/video*; di OS lain
/// dilaporkan belum terhubung, bukan diklaim jalan.
pub fn virtual_cam_status() -> VirtualCamStatus {
    #[cfg(target_os = "linux")]
    {
        let loopback = std::path::Path::new("/sys/module/v4l2loopback").exists();
        let mut devices: Vec<String> = Vec::new();
        if let Ok(entries) = std::fs::read_dir("/dev") {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with("video") {
                    devices.push(format!("/dev/{name}"));
                }
            }
        }
        devices.sort();
        if loopback {
            VirtualCamStatus {
                available: true,
                detail: format!(
                    "v4l2loopback terdeteksi ({}). Output AdiLive ke virtual camera belum dihubungkan.",
                    if devices.is_empty() {
                        "belum ada /dev/video*".to_string()
                    } else {
                        devices.join(", ")
                    }
                ),
            }
        } else {
            VirtualCamStatus {
                available: false,
                detail: format!(
                    "Belum tersedia: modul v4l2loopback tidak terdeteksi{}. Pasang v4l2loopback untuk virtual camera di Linux.",
                    if devices.is_empty() {
                        String::new()
                    } else {
                        format!(" (perangkat video ada: {})", devices.join(", "))
                    }
                ),
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        VirtualCamStatus {
            available: false,
            detail: "Belum terhubung: AdiLive belum memasang driver virtual camera di OS ini."
                .to_string(),
        }
    }
}

// ------------------------------------------------------------ impor OBS

#[derive(Clone, Debug, Default)]
pub struct ObsImportReport {
    pub scenes: usize,
    pub sources: usize,
    pub skipped: usize,
    pub collection_name: String,
}

fn obs_kind(id: &str) -> Option<SourceKind> {
    let id = id.to_ascii_lowercase();
    if id.contains("dshow") || id.contains("v4l2") || id.contains("av_capture") || id == "camera" {
        Some(SourceKind::Camera)
    } else if id.contains("game_capture") {
        Some(SourceKind::GameCapture)
    } else if id.contains("window_capture") {
        Some(SourceKind::WindowCapture)
    } else if id.contains("monitor_capture") || id.contains("display") || id.contains("xcomposite") {
        Some(SourceKind::DisplayCapture)
    } else if id.contains("browser") {
        Some(SourceKind::Browser)
    } else if id.contains("text") {
        Some(SourceKind::Text)
    } else if id.contains("image") || id.contains("slideshow") {
        Some(SourceKind::Image)
    } else if id.contains("color") {
        Some(SourceKind::Color)
    } else if id.contains("ffmpeg") || id.contains("media") {
        Some(SourceKind::CaptureCard)
    } else {
        None
    }
}

/// Impor scene collection OBS (JSON) ke state AdiLive. Scene hasil impor
/// DITAMBAHKAN (profil lama tidak ditimpa). Transform OBS (pos/scale pada
/// canvas 1920x1080) dipetakan kasar ke koordinat ternormalisasi.
pub fn import_obs_collection(
    json: &str,
    state: &mut AppState,
) -> Result<ObsImportReport, String> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("JSON OBS tidak valid: {e}"))?;
    let sources_arr = v
        .get("sources")
        .and_then(|s| s.as_array())
        .ok_or("file ini tidak punya daftar 'sources' khas scene collection OBS")?;
    let mut report = ObsImportReport {
        collection_name: v
            .get("name")
            .and_then(|n| n.as_str())
            .unwrap_or("(tanpa nama)")
            .to_string(),
        ..Default::default()
    };
    // Peta nama source OBS -> definisinya.
    let mut defs: std::collections::HashMap<String, &serde_json::Value> =
        std::collections::HashMap::new();
    for s in sources_arr {
        if let Some(name) = s.get("name").and_then(|n| n.as_str()) {
            defs.insert(name.to_string(), s);
        }
    }
    let mut first_imported: Option<u64> = None;
    for s in sources_arr {
        let id = s.get("id").and_then(|i| i.as_str()).unwrap_or("");
        if id != "scene" {
            continue;
        }
        let scene_name = s
            .get("name")
            .and_then(|n| n.as_str())
            .unwrap_or("Scene OBS")
            .to_string();
        let scene_id = state.alloc_id();
        let mut scene = Scene {
            id: scene_id,
            name: format!("{scene_name} (OBS)"),
            sources: Vec::new(),
        };
        let items = s
            .pointer("/settings/items")
            .and_then(|i| i.as_array())
            .cloned()
            .unwrap_or_default();
        // OBS menyimpan item dari bawah ke atas; AdiLive menggambar urut
        // daftar, jadi urutan dipertahankan apa adanya.
        for item in &items {
            let item_name = item.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let Some(def) = defs.get(item_name) else {
                report.skipped += 1;
                continue;
            };
            let def_id = def
                .get("versioned_id")
                .or_else(|| def.get("id"))
                .and_then(|i| i.as_str())
                .unwrap_or("");
            let Some(kind) = obs_kind(def_id) else {
                report.skipped += 1;
                continue;
            };
            let src_id = state.alloc_id();
            let mut src = Source::new(kind, src_id, scene.sources.len());
            src.name = item_name.to_string();
            src.visible = item.get("visible").and_then(|b| b.as_bool()).unwrap_or(true);
            src.locked = item.get("locked").and_then(|b| b.as_bool()).unwrap_or(false);
            if let Some(pos) = item.get("pos") {
                if let Some(x) = pos.get("x").and_then(|n| n.as_f64()) {
                    src.x = (x as f32 / 1920.0).clamp(0.0, 0.98);
                }
                if let Some(y) = pos.get("y").and_then(|n| n.as_f64()) {
                    src.y = (y as f32 / 1080.0).clamp(0.0, 0.98);
                }
            }
            if let Some(scale) = item.get("scale") {
                if let Some(sx) = scale.get("x").and_then(|n| n.as_f64()) {
                    src.w = (0.35 * sx as f32).clamp(0.05, 1.0);
                }
                if let Some(sy) = scale.get("y").and_then(|n| n.as_f64()) {
                    src.h = (0.35 * sy as f32).clamp(0.05, 1.0);
                }
            }
            if let Some(settings) = def.get("settings") {
                if let Some(t) = settings.get("text").and_then(|t| t.as_str()) {
                    src.text = t.to_string();
                }
                if let Some(u) = settings.get("url").and_then(|u| u.as_str()) {
                    src.url = u.to_string();
                }
                if let Some(f) = settings
                    .get("file")
                    .or_else(|| settings.get("local_file"))
                    .and_then(|f| f.as_str())
                {
                    src.path = f.to_string();
                }
            }
            scene.sources.push(src);
            report.sources += 1;
        }
        state.scenes.push(scene);
        report.scenes += 1;
        if first_imported.is_none() {
            first_imported = Some(scene_id);
        }
    }
    if report.scenes == 0 {
        return Err("tidak ada scene yang bisa diimpor dari file OBS ini".to_string());
    }
    if let Some(id) = first_imported {
        state.preview_scene_id = id;
    }
    state.ensure_valid();
    Ok(report)
}

// ---------------------------------------------------------------- hotkey

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: egui::Key,
}

/// Parse "Ctrl+Shift+L" / "F9" / "Alt+R". None bila tidak dikenal.
pub fn parse_hotkey(s: &str) -> Option<Hotkey> {
    let mut hk = Hotkey {
        ctrl: false,
        shift: false,
        alt: false,
        key: egui::Key::L,
    };
    let mut found_key = false;
    for part in s.split('+') {
        let p = part.trim().to_ascii_lowercase();
        match p.as_str() {
            "ctrl" | "control" => hk.ctrl = true,
            "shift" => hk.shift = true,
            "alt" => hk.alt = true,
            "cmd" | "command" | "meta" | "super" => hk.ctrl = true,
            "" => return None,
            other => {
                hk.key = key_from_name(other)?;
                found_key = true;
            }
        }
    }
    if found_key {
        Some(hk)
    } else {
        None
    }
}

fn key_from_name(name: &str) -> Option<egui::Key> {
    use egui::Key::*;
    Some(match name {
        "a" => A, "b" => B, "c" => C, "d" => D, "e" => E, "f" => F, "g" => G,
        "h" => H, "i" => I, "j" => J, "k" => K, "l" => L, "m" => M, "n" => N,
        "o" => O, "p" => P, "q" => Q, "r" => R, "s" => S, "t" => T, "u" => U,
        "v" => V, "w" => W, "x" => X, "y" => Y, "z" => Z,
        "0" => Num0, "1" => Num1, "2" => Num2, "3" => Num3, "4" => Num4,
        "5" => Num5, "6" => Num6, "7" => Num7, "8" => Num8, "9" => Num9,
        "f1" => F1, "f2" => F2, "f3" => F3, "f4" => F4, "f5" => F5, "f6" => F6,
        "f7" => F7, "f8" => F8, "f9" => F9, "f10" => F10, "f11" => F11, "f12" => F12,
        "space" => Space,
        "enter" => Enter,
        "esc" | "escape" => Escape,
        _ => return None,
    })
}

impl Hotkey {
    pub fn pressed(&self, ctx: &egui::Context) -> bool {
        ctx.input(|i| {
            i.modifiers.ctrl == self.ctrl
                && i.modifiers.shift == self.shift
                && i.modifiers.alt == self.alt
                && i.key_pressed(self.key)
        })
    }
}

// -------------------------------------------------------- remote control

pub struct RemoteServer {
    pub url: String,
    pub token: String,
    stop: Arc<AtomicBool>,
    pub actions: Receiver<String>,
}

impl RemoteServer {
    /// Server HTTP lokal sederhana (std TcpListener) untuk remote dari HP
    /// di jaringan yang sama. Dilindungi token acak di URL (QR).
    pub fn start(port: u32) -> Result<RemoteServer, String> {
        let listener = TcpListener::bind(("0.0.0.0", port as u16))
            .map_err(|e| format!("gagal membuka port remote {port}: {e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("gagal set nonblocking: {e}"))?;
        let token = make_token();
        let ip = lan_ip().unwrap_or_else(|| "127.0.0.1".to_string());
        let url = format!("http://{ip}:{port}/?token={token}");
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let (tx, rx): (Sender<String>, Receiver<String>) = std::sync::mpsc::channel();
        let token_thread = token.clone();
        std::thread::spawn(move || {
            while !stop_flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(3)));
                        let mut buf = [0u8; 4096];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                        let first = req.lines().next().unwrap_or("");
                        let path = first.split_whitespace().nth(1).unwrap_or("/");
                        let (status, body) = handle_remote_path(path, &token_thread, &tx);
                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(resp.as_bytes());
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(80));
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(RemoteServer {
            url,
            token,
            stop,
            actions: rx,
        })
    }
}

impl Drop for RemoteServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn handle_remote_path(path: &str, token: &str, tx: &Sender<String>) -> (&'static str, String) {
    let (route, query) = match path.split_once('?') {
        Some((r, q)) => (r, q),
        None => (path, ""),
    };
    let token_ok = query
        .split('&')
        .any(|kv| kv.strip_prefix("token=") == Some(token));
    if !token_ok {
        return (
            "403 Forbidden",
            "<h1>403</h1><p>Token remote salah. Pindai QR dari AdiLive.</p>".to_string(),
        );
    }
    let action = match route {
        "/" => None,
        "/api/live" => Some("live"),
        "/api/record" => Some("record"),
        "/api/pause" => Some("pause"),
        "/api/scene-next" => Some("scene-next"),
        "/api/transition" => Some("transition"),
        "/api/replay" => Some("replay"),
        _ => {
            return (
                "404 Not Found",
                "<h1>404</h1><p>Halaman tidak ada.</p>".to_string(),
            )
        }
    };
    if let Some(a) = action {
        let _ = tx.send(a.to_string());
    }
    let page = format!(
        "<!doctype html><html lang=\"id\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>Remote AdiLive</title><body style=\"font-family:sans-serif;background:#07090c;color:#eee;text-align:center;padding:24px\">\
         <h2>Remote AdiLive</h2>{}\
         <p><a style=\"display:block;margin:10px;padding:16px;background:#5d1c23;color:#fff;border-radius:10px;text-decoration:none\" href=\"/api/live?token={token}\">Mulai / Akhiri LIVE lokal</a></p>\
         <p><a style=\"display:block;margin:10px;padding:16px;background:#122148;color:#fff;border-radius:10px;text-decoration:none\" href=\"/api/record?token={token}\">Rekam / Stop</a></p>\
         <p><a style=\"display:block;margin:10px;padding:16px;background:#122148;color:#fff;border-radius:10px;text-decoration:none\" href=\"/api/pause?token={token}\">Pause / Lanjutkan LIVE</a></p>\
         <p><a style=\"display:block;margin:10px;padding:16px;background:#122148;color:#fff;border-radius:10px;text-decoration:none\" href=\"/api/scene-next?token={token}\">Scene berikutnya</a></p>\
         <p><a style=\"display:block;margin:10px;padding:16px;background:#122148;color:#fff;border-radius:10px;text-decoration:none\" href=\"/api/transition?token={token}\">Transition</a></p>\
         <p><a style=\"display:block;margin:10px;padding:16px;background:#122148;color:#fff;border-radius:10px;text-decoration:none\" href=\"/api/replay?token={token}\">Simpan klip replay</a></p>\
         </body></html>",
        if action.is_some() {
            "<p style=\"color:#7ee2a8\">Perintah terkirim ke AdiLive.</p>"
        } else {
            ""
        }
    );
    ("200 OK", page)
}

fn make_token() -> String {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
        ^ (std::process::id() as u64).wrapping_mul(0x9E37_79B9);
    format!("{:08x}", (seed ^ (seed >> 32)) as u32)
}

/// IP LAN utama (trik socket UDP, tidak benar-benar mengirim paket).
pub fn lan_ip() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    Some(socket.local_addr().ok()?.ip().to_string())
}

/// Matriks QR (true = modul gelap) untuk digambar di UI.
pub fn qr_modules(text: &str) -> Option<Vec<Vec<bool>>> {
    let code = qrcode::QrCode::new(text.as_bytes()).ok()?;
    let width = code.width();
    let colors = code.to_colors();
    let mut rows = Vec::with_capacity(width);
    for y in 0..width {
        let mut row = Vec::with_capacity(width);
        for x in 0..width {
            row.push(colors[y * width + x] == qrcode::Color::Dark);
        }
        rows.push(row);
    }
    Some(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_percent_calc() {
        // idle naik 50 dari total 100 -> 50% sibuk
        assert_eq!(cpu_percent((100, 200), (150, 300)), Some(50.0));
        assert_eq!(cpu_percent((0, 0), (0, 0)), None);
    }

    #[test]
    fn hotkey_parse() {
        let hk = parse_hotkey("Ctrl+Shift+L").unwrap();
        assert!(hk.ctrl && hk.shift && !hk.alt);
        assert_eq!(hk.key, egui::Key::L);
        assert_eq!(parse_hotkey("F9").unwrap().key, egui::Key::F9);
        assert!(parse_hotkey("Ctrl+").is_none());
        assert!(parse_hotkey("bukan-tombol").is_none());
    }

    #[test]
    fn obs_import_maps_scenes() {
        let json = r#"{
          "name": "Koleksi Tes",
          "sources": [
            {"name":"Scene 1","id":"scene","settings":{"items":[
              {"name":"Webcam","visible":true,"locked":false,"pos":{"x":960,"y":540},"scale":{"x":1.0,"y":1.0}},
              {"name":"Judul","visible":true,"pos":{"x":0,"y":0},"scale":{"x":2.0,"y":1.0}},
              {"name":"Audio Aneh","visible":true}
            ]}},
            {"name":"Webcam","id":"dshow_input","versioned_id":"dshow_input","settings":{}},
            {"name":"Judul","id":"text_gdiplus","versioned_id":"text_gdiplus_v2","settings":{"text":"Halo"}},
            {"name":"Audio Aneh","id":"wasapi_input_capture","settings":{}}
          ]
        }"#;
        let mut st = AppState::new_default();
        let before = st.scenes.len();
        let report = import_obs_collection(json, &mut st).unwrap();
        assert_eq!(report.scenes, 1);
        assert_eq!(report.sources, 2);
        assert_eq!(report.skipped, 1);
        assert_eq!(st.scenes.len(), before + 1);
        let imported = st.scenes.last().unwrap();
        assert_eq!(imported.name, "Scene 1 (OBS)");
        assert_eq!(imported.sources[0].kind, SourceKind::Camera);
        assert!((imported.sources[0].x - 0.5).abs() < 0.01);
        assert_eq!(imported.sources[1].text, "Halo");
        assert!(import_obs_collection("{}", &mut st).is_err());
        assert!(import_obs_collection("bukan json", &mut st).is_err());
    }

    #[test]
    fn qr_modules_square() {
        let m = qr_modules("http://192.168.1.2:8765/?token=abcd1234").unwrap();
        assert!(m.len() >= 21);
        assert_eq!(m.len(), m[0].len());
        // finder pattern pojok kiri-atas gelap
        assert!(m[0][0] && m[0][6] && m[6][0]);
    }

    #[test]
    fn remote_token_guard() {
        let (tx, rx) = std::sync::mpsc::channel();
        let (status, _) = handle_remote_path("/api/live?token=salah", "benar", &tx);
        assert!(status.starts_with("403"));
        assert!(rx.try_recv().is_err());
        let (status, _) = handle_remote_path("/api/live?token=benar", "benar", &tx);
        assert!(status.starts_with("200"));
        assert_eq!(rx.try_recv().unwrap(), "live");
    }

    #[test]
    fn diag_report_honest_dashes() {
        let r = diag_report(None, 60.0, 60.0, None, "Offline", false);
        assert!(r.contains("GPU: —"));
        assert!(r.contains("Encoder: —"));
        assert!(r.contains("belum terhubung"));
    }
}
