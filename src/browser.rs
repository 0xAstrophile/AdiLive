//! Browser source asli AdiLive: Chromium headless yang dibundel bersama
//! aplikasi (`runtime/browser/`) dijalankan sebagai proses terpisah dan
//! frame halamannya diambil lewat Chrome DevTools Protocol
//! (`Page.startScreencast`). Frame JPEG didekode dan diskalakan ke
//! 640x360 rgb24, lalu masuk pipeline yang sama dengan capture kamera:
//! tampil di kedua canvas dan ikut terkomposit ke rekaman.
//!
//! Tidak ada placeholder: bila binary browser bawaan hilang atau halaman
//! gagal dimuat, status source menjadi Error dengan sebab nyata dan
//! tombol Muat ulang / ganti URL tetap bisa dipakai untuk mencoba lagi.
//! Profil (cookie/cache) disimpan per source di folder data AdiLive.

use crate::capture::{CaptureStatus, FRAME_HEIGHT, FRAME_WIDTH};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Perintah dari UI ke sesi browser yang sedang jalan.
#[derive(Clone, Debug)]
pub enum BrowserCommand {
    Reload,
    Navigate(String),
}

/// State bersama sesi browser <-> UI (frame terakhir + status).
pub struct BrowserShared {
    pub generation: u64,
    pub frame: Option<Arc<Vec<u8>>>,
    pub status: CaptureStatus,
    pub stderr_tail: String,
}

impl BrowserShared {
    pub fn new() -> Arc<Mutex<BrowserShared>> {
        Arc::new(Mutex::new(BrowserShared {
            generation: 0,
            frame: None,
            status: CaptureStatus::Stopped,
            stderr_tail: String::new(),
        }))
    }
}

static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1_000_000);

/// Normalisasi URL dari user: `google.com` -> `https://google.com`.
/// Hanya http/https/about:blank yang diterima (bukan file:// sembarangan
/// dari scene impor).
pub fn normalize_url(raw: &str) -> Result<String, String> {
    let url = raw.trim();
    if url.is_empty() {
        return Err("URL browser kosong — isi alamat halaman di Properties".to_string());
    }
    if url == "about:blank" {
        return Ok(url.to_string());
    }
    if let Some(rest) = url.strip_prefix("http://").or_else(|| url.strip_prefix("https://")) {
        if rest.trim().is_empty() || rest.contains(char::is_whitespace) {
            return Err(format!("URL tidak valid: {url}"));
        }
        return Ok(url.to_string());
    }
    if url.contains("://") {
        return Err(format!(
            "Skema URL tidak didukung (pakai http/https): {url}"
        ));
    }
    if url.contains(char::is_whitespace) {
        return Err(format!("URL tidak valid (ada spasi): {url}"));
    }
    Ok(format!("https://{url}"))
}

/// Cari binary Chromium bawaan AdiLive lebih dulu, baru browser sistem
/// (Edge/Chrome) sebagai cadangan bila paket tidak lengkap.
pub fn find_browser() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("ADILIVE_BROWSER_BIN") {
        let p = PathBuf::from(p.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    let names: &[&str] = if cfg!(windows) {
        &["chrome-headless-shell.exe", "headless_shell.exe", "chrome.exe"]
    } else {
        &["chrome-headless-shell", "headless_shell", "chromium", "google-chrome"]
    };
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            roots.push(dir.join("runtime").join("browser"));
            roots.push(dir.join("browser"));
            roots.push(dir.join("runtime"));
            roots.push(dir.to_path_buf());
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd.join("runtime").join("browser"));
        roots.push(cwd.join("runtime"));
    }
    for root in &roots {
        for name in names {
            let cand = root.join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    #[cfg(windows)]
    {
        for cand in [
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        ] {
            let p = PathBuf::from(cand);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in names {
                let cand = dir.join(name);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    None
}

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

fn set_status(shared: &Arc<Mutex<BrowserShared>>, status: CaptureStatus) {
    if let Ok(mut s) = shared.lock() {
        s.status = status;
    }
}

/// Jalankan sesi browser untuk satu source. Mengembalikan (child, thread,
/// pengirim perintah). Thread berhenti saat `stop_flag` menyala atau
/// proses browser mati; kegagalan menjadi status Error nyata.
pub fn start_browser_session(
    source_id: u64,
    raw_url: &str,
    refresh_secs: u32,
    shared: Arc<Mutex<BrowserShared>>,
    stop_flag: Arc<AtomicBool>,
) -> Result<(Child, std::thread::JoinHandle<()>, mpsc::Sender<BrowserCommand>), String> {
    let url = normalize_url(raw_url)?;
    let bin = find_browser().ok_or_else(|| {
        "Browser bawaan AdiLive tidak ditemukan di folder runtime/browser — \
         pasang ulang Setup/Portable lengkap (tidak perlu install Chrome sendiri)"
            .to_string()
    })?;
    let profile = crate::model::default_data_dir()
        .join("browser-profiles")
        .join(format!("source-{source_id}"));
    let _ = std::fs::create_dir_all(&profile);

    let is_headless_shell = bin
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase().contains("headless"))
        .unwrap_or(false);
    let mut cmd = Command::new(&bin);
    if !is_headless_shell {
        cmd.arg("--headless=new");
    }
    cmd.args([
        "--remote-debugging-port=0",
        "--remote-allow-origins=*",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-gpu",
        "--disable-dev-shm-usage",
        "--hide-scrollbars",
        "--mute-audio",
        "--window-size=1280,720",
        "--lang=id-ID",
    ]);
    #[cfg(not(windows))]
    cmd.arg("--no-sandbox");
    cmd.arg(format!("--user-data-dir={}", profile.display()));
    // Hanya untuk jaringan uji dengan CA khusus; default verifikasi TLS penuh.
    if std::env::var("ADILIVE_BROWSER_IGNORE_CERT").is_ok() {
        cmd.arg("--ignore-certificate-errors");
    }
    // Proxy eksplisit (mis. jaringan kantor) tanpa kredensial di URL.
    if let Ok(proxy) = std::env::var("ADILIVE_BROWSER_PROXY") {
        if !proxy.trim().is_empty() {
            cmd.arg(format!("--proxy-server={}", proxy.trim()));
        }
    }
    cmd.arg("about:blank");
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    hide_console(&mut cmd);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("gagal menjalankan browser bawaan: {e}"))?;
    let stderr = child.stderr.take();
    let (tx, rx) = mpsc::channel::<BrowserCommand>();
    set_status(&shared, CaptureStatus::Starting);
    let thread = std::thread::spawn(move || {
        run_session(url, refresh_secs, shared, stop_flag, rx, stderr);
    });
    Ok((child, thread, tx))
}

fn run_session(
    url: String,
    refresh_secs: u32,
    shared: Arc<Mutex<BrowserShared>>,
    stop_flag: Arc<AtomicBool>,
    rx: mpsc::Receiver<BrowserCommand>,
    stderr: Option<std::process::ChildStderr>,
) {
    // Baca stderr sampai baris "DevTools listening on ws://..." muncul.
    let (ws_tx, ws_rx) = mpsc::channel::<String>();
    if let Some(mut stderr) = stderr {
        let shared_err = Arc::clone(&shared);
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            let mut acc = String::new();
            loop {
                match stderr.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let text = String::from_utf8_lossy(&buf[..n]).into_owned();
                        acc.push_str(&text);
                        if let Some(pos) = acc.find("DevTools listening on ") {
                            let rest = &acc[pos + "DevTools listening on ".len()..];
                            let ws: String = rest
                                .chars()
                                .take_while(|c| !c.is_whitespace())
                                .collect();
                            if ws.starts_with("ws://") {
                                let _ = ws_tx.send(ws);
                            }
                            acc.clear();
                        }
                        if acc.len() > 8192 {
                            acc.drain(..acc.len() - 8192);
                        }
                        if let Ok(mut s) = shared_err.lock() {
                            s.stderr_tail.push_str(&text);
                            if s.stderr_tail.len() > 2048 {
                                let cut = s.stderr_tail.len() - 2048;
                                s.stderr_tail.drain(..cut);
                            }
                        }
                    }
                }
            }
        });
    }

    let ws_url = match ws_rx.recv_timeout(Duration::from_secs(15)) {
        Ok(ws) => ws,
        Err(_) => {
            if !stop_flag.load(Ordering::SeqCst) {
                let tail = shared
                    .lock()
                    .map(|s| last_line(&s.stderr_tail))
                    .unwrap_or_default();
                set_status(
                    &shared,
                    CaptureStatus::Error(format!(
                        "Browser bawaan tidak siap dalam 15 detik{}",
                        if tail.is_empty() {
                            String::new()
                        } else {
                            format!(": {tail}")
                        }
                    )),
                );
            }
            return;
        }
    };

    let mut cdp = match Cdp::connect(&ws_url) {
        Ok(c) => c,
        Err(e) => {
            if !stop_flag.load(Ordering::SeqCst) {
                set_status(
                    &shared,
                    CaptureStatus::Error(format!("Koneksi DevTools browser gagal: {e}")),
                );
            }
            return;
        }
    };

    // Buat target + attach (flatten) untuk dapat sessionId halaman.
    let target_id = match cdp.call_wait(
        None,
        "Target.createTarget",
        serde_json::json!({"url": "about:blank"}),
        &shared,
        &stop_flag,
    ) {
        Ok(v) => v
            .get("targetId")
            .and_then(|t| t.as_str())
            .unwrap_or_default()
            .to_string(),
        Err(e) => {
            if !stop_flag.load(Ordering::SeqCst) {
                set_status(&shared, CaptureStatus::Error(e));
            }
            return;
        }
    };
    let session_id = match cdp.call_wait(
        None,
        "Target.attachToTarget",
        serde_json::json!({"targetId": target_id, "flatten": true}),
        &shared,
        &stop_flag,
    ) {
        Ok(v) => v
            .get("sessionId")
            .and_then(|t| t.as_str())
            .unwrap_or_default()
            .to_string(),
        Err(e) => {
            if !stop_flag.load(Ordering::SeqCst) {
                set_status(&shared, CaptureStatus::Error(e));
            }
            return;
        }
    };
    let sid = Some(session_id.as_str());
    let _ = cdp.call(sid, "Page.enable", serde_json::json!({}));
    let _ = cdp.call(
        sid,
        "Emulation.setDeviceMetricsOverride",
        serde_json::json!({"width": 1280, "height": 720, "deviceScaleFactor": 1, "mobile": false}),
    );
    let mut navigate_id = cdp
        .call(sid, "Page.navigate", serde_json::json!({"url": url}))
        .unwrap_or(0);
    let _ = cdp.call(
        sid,
        "Page.startScreencast",
        serde_json::json!({"format": "jpeg", "quality": 72, "maxWidth": 1280, "maxHeight": 720, "everyNthFrame": 2}),
    );

    let mut last_refresh = Instant::now();
    let mut got_frame = false;
    while !stop_flag.load(Ordering::SeqCst) {
        // Perintah UI (muat ulang / ganti URL) tanpa restart proses.
        while let Ok(command) = rx.try_recv() {
            match command {
                BrowserCommand::Reload => {
                    set_status(&shared, CaptureStatus::Starting);
                    let _ = cdp.call(sid, "Page.reload", serde_json::json!({"ignoreCache": false}));
                    last_refresh = Instant::now();
                }
                BrowserCommand::Navigate(new_url) => match normalize_url(&new_url) {
                    Ok(new_url) => {
                        set_status(&shared, CaptureStatus::Starting);
                        navigate_id = cdp
                            .call(sid, "Page.navigate", serde_json::json!({"url": new_url}))
                            .unwrap_or(0);
                        last_refresh = Instant::now();
                    }
                    Err(e) => set_status(&shared, CaptureStatus::Error(e)),
                },
            }
        }
        if refresh_secs > 0 && last_refresh.elapsed() >= Duration::from_secs(refresh_secs as u64) {
            let _ = cdp.call(sid, "Page.reload", serde_json::json!({"ignoreCache": false}));
            last_refresh = Instant::now();
        }
        match cdp.recv_msg() {
            Ok(Some(msg)) => {
                if std::env::var("ADILIVE_BROWSER_DEBUG").is_ok() {
                    eprintln!("[browser-cdp] method={:?} id={:?}", msg.get("method"), msg.get("id"));
                }
                if msg.get("method").and_then(|m| m.as_str()) == Some("Page.screencastFrame") {
                    if let Some(params) = msg.get("params") {
                        if let Some(frame_session) = params.get("sessionId").and_then(|s| s.as_i64()) {
                            let _ = cdp.call(
                                sid,
                                "Page.screencastFrameAck",
                                serde_json::json!({"sessionId": frame_session}),
                            );
                        }
                        if let Some(data) = params.get("data").and_then(|d| d.as_str()) {
                            if let Some(rgb) = decode_frame(data) {
                                if let Ok(mut s) = shared.lock() {
                                    s.frame = Some(Arc::new(rgb));
                                    s.generation =
                                        NEXT_GENERATION.fetch_add(1, Ordering::SeqCst);
                                    if !matches!(s.status, CaptureStatus::Error(_)) || !got_frame {
                                        s.status = CaptureStatus::Running;
                                    }
                                }
                                got_frame = true;
                            }
                        }
                    }
                } else if msg.get("id").and_then(|i| i.as_u64()) == Some(navigate_id) {
                    if let Some(err) = msg
                        .get("result")
                        .and_then(|r| r.get("errorText"))
                        .and_then(|e| e.as_str())
                    {
                        if !err.is_empty() {
                            set_status(
                                &shared,
                                CaptureStatus::Error(format!(
                                    "Halaman gagal dimuat: {err} — cek URL/koneksi lalu Muat ulang"
                                )),
                            );
                        }
                    }
                }
            }
            Ok(None) => {} // timeout baca: loop lagi (cek stop/perintah)
            Err(e) => {
                if !stop_flag.load(Ordering::SeqCst) {
                    set_status(
                        &shared,
                        CaptureStatus::Error(format!("Browser bawaan berhenti: {e}")),
                    );
                }
                break;
            }
        }
    }
    if stop_flag.load(Ordering::SeqCst) {
        set_status(&shared, CaptureStatus::Stopped);
    }
}

fn last_line(tail: &str) -> String {
    tail.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .last()
        .unwrap_or_default()
        .chars()
        .take(200)
        .collect()
}

/// Dekode frame JPEG base64 -> rgb24 640x360 letterbox.
fn decode_frame(b64: &str) -> Option<Vec<u8>> {
    let bytes = base64_decode(b64)?;
    let img = image::load_from_memory(&bytes).ok()?.to_rgb8();
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }
    let scale = (FRAME_WIDTH as f32 / w as f32).min(FRAME_HEIGHT as f32 / h as f32);
    let nw = ((w as f32 * scale).round() as u32).clamp(1, FRAME_WIDTH);
    let nh = ((h as f32 * scale).round() as u32).clamp(1, FRAME_HEIGHT);
    let resized = image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Triangle);
    let mut out = vec![0u8; (FRAME_WIDTH * FRAME_HEIGHT * 3) as usize];
    let ox = (FRAME_WIDTH - nw) / 2;
    let oy = (FRAME_HEIGHT - nh) / 2;
    for y in 0..nh {
        let src_row = (y * nw * 3) as usize;
        let dst_row = (((oy + y) * FRAME_WIDTH + ox) * 3) as usize;
        out[dst_row..dst_row + (nw * 3) as usize]
            .copy_from_slice(&resized.as_raw()[src_row..src_row + (nw * 3) as usize]);
    }
    Some(out)
}

/// Dekode base64 standar (dengan padding), tanpa dependensi tambahan.
pub fn base64_decode(input: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a' + 26) as u32),
            b'0'..=b'9' => Some((c - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let bytes: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if bytes.is_empty() || bytes.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks(4) {
        let pad = chunk.iter().filter(|&&c| c == b'=').count();
        if pad > 2 {
            return None;
        }
        let mut acc: u32 = 0;
        for (i, &c) in chunk.iter().enumerate() {
            let v = if c == b'=' { 0 } else { val(c)? };
            acc |= v << (18 - 6 * i);
        }
        out.push((acc >> 16) as u8);
        if pad < 2 {
            out.push((acc >> 8) as u8);
        }
        if pad < 1 {
            out.push(acc as u8);
        }
    }
    Some(out)
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let acc = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(TABLE[(acc >> 18) as usize & 63] as char);
        out.push(TABLE[(acc >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(acc >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[acc as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

// ------------------------------------------------------- klien CDP/WS mini

struct Cdp {
    stream: TcpStream,
    next_id: u64,
    frag: Vec<u8>,
}

impl Cdp {
    fn connect(ws_url: &str) -> Result<Cdp, String> {
        let rest = ws_url
            .strip_prefix("ws://")
            .ok_or_else(|| format!("URL DevTools tidak dikenal: {ws_url}"))?;
        let (host_port, path) = match rest.split_once('/') {
            Some((hp, p)) => (hp, format!("/{p}")),
            None => (rest, "/".to_string()),
        };
        let mut stream = TcpStream::connect(host_port)
            .map_err(|e| format!("gagal connect {host_port}: {e}"))?;
        stream
            .set_read_timeout(Some(Duration::from_millis(250)))
            .map_err(|e| e.to_string())?;
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let key_bytes: Vec<u8> = (0..16)
            .map(|i| ((nonce >> (i % 8 * 8)) & 0xff) as u8 ^ (i as u8).wrapping_mul(37))
            .collect();
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {host_port}\r\nUpgrade: websocket\r\n\
             Connection: Upgrade\r\nSec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\n\r\n",
            base64_encode(&key_bytes)
        );
        stream
            .write_all(req.as_bytes())
            .map_err(|e| format!("gagal handshake DevTools: {e}"))?;
        // Baca header respons sampai baris kosong.
        let mut header = Vec::new();
        let mut byte = [0u8; 1];
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match stream.read(&mut byte) {
                Ok(0) => return Err("DevTools menutup koneksi saat handshake".into()),
                Ok(_) => {
                    header.push(byte[0]);
                    if header.ends_with(b"\r\n\r\n") {
                        break;
                    }
                    if header.len() > 16384 {
                        return Err("header DevTools terlalu besar".into());
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    if Instant::now() >= deadline {
                        return Err("handshake DevTools timeout".into());
                    }
                }
                Err(e) => return Err(format!("handshake DevTools gagal: {e}")),
            }
        }
        let header_text = String::from_utf8_lossy(&header);
        if !header_text.contains("101") {
            return Err(format!(
                "DevTools menolak upgrade websocket: {}",
                header_text.lines().next().unwrap_or_default()
            ));
        }
        Ok(Cdp {
            stream,
            next_id: 1,
            frag: Vec::new(),
        })
    }

    fn call(
        &mut self,
        session_id: Option<&str>,
        method: &str,
        params: serde_json::Value,
    ) -> Result<u64, String> {
        let id = self.next_id;
        self.next_id += 1;
        let mut msg = serde_json::json!({"id": id, "method": method, "params": params});
        if let Some(sid) = session_id {
            msg["sessionId"] = serde_json::Value::String(sid.to_string());
        }
        self.send_text(&msg.to_string())?;
        Ok(id)
    }

    /// Panggil dan tunggu respons id yang sama (event lain diabaikan di
    /// fase setup; frame belum jalan sebelum screencast dimulai).
    fn call_wait(
        &mut self,
        session_id: Option<&str>,
        method: &str,
        params: serde_json::Value,
        _shared: &Arc<Mutex<BrowserShared>>,
        stop_flag: &Arc<AtomicBool>,
    ) -> Result<serde_json::Value, String> {
        let id = self.call(session_id, method, params)?;
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            if stop_flag.load(Ordering::SeqCst) {
                return Err("browser dihentikan".into());
            }
            match self.recv_msg()? {
                Some(msg) if msg.get("id").and_then(|i| i.as_u64()) == Some(id) => {
                    if let Some(err) = msg.get("error") {
                        return Err(format!("DevTools {method} error: {err}"));
                    }
                    return Ok(msg.get("result").cloned().unwrap_or_default());
                }
                Some(_) => continue,
                None => {
                    if Instant::now() >= deadline {
                        return Err(format!("DevTools {method} timeout"));
                    }
                }
            }
        }
    }

    fn send_text(&mut self, text: &str) -> Result<(), String> {
        self.send_frame(0x1, text.as_bytes())
    }

    fn send_frame(&mut self, opcode: u8, payload: &[u8]) -> Result<(), String> {
        let mask = [0x5au8, 0xa5, 0x3c, 0xc3];
        let mut frame = Vec::with_capacity(payload.len() + 14);
        frame.push(0x80 | opcode);
        if payload.len() < 126 {
            frame.push(0x80 | payload.len() as u8);
        } else if payload.len() <= u16::MAX as usize {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        } else {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
        }
        frame.extend_from_slice(&mask);
        for (i, b) in payload.iter().enumerate() {
            frame.push(b ^ mask[i % 4]);
        }
        self.stream
            .write_all(&frame)
            .map_err(|e| format!("gagal kirim ke DevTools: {e}"))
    }

    fn read_exact_timeout(&mut self, buf: &mut [u8]) -> Result<bool, String> {
        let mut filled = 0;
        while filled < buf.len() {
            match self.stream.read(&mut buf[filled..]) {
                Ok(0) => return Err("koneksi DevTools tertutup".into()),
                Ok(n) => filled += n,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    if filled == 0 {
                        return Ok(false);
                    }
                    // Frame sudah mulai: terus tunggu sisanya.
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => return Err(format!("baca DevTools gagal: {e}")),
            }
        }
        Ok(true)
    }

    /// Baca satu pesan JSON; Ok(None) = timeout (belum ada pesan).
    fn recv_msg(&mut self) -> Result<Option<serde_json::Value>, String> {
        loop {
            let mut head = [0u8; 2];
            if !self.read_exact_timeout(&mut head)? {
                return Ok(None);
            }
            let fin = head[0] & 0x80 != 0;
            let opcode = head[0] & 0x0f;
            let masked = head[1] & 0x80 != 0;
            let mut len = (head[1] & 0x7f) as u64;
            if len == 126 {
                let mut b = [0u8; 2];
                self.read_exact_timeout(&mut b)?;
                len = u16::from_be_bytes(b) as u64;
            } else if len == 127 {
                let mut b = [0u8; 8];
                self.read_exact_timeout(&mut b)?;
                len = u64::from_be_bytes(b);
            }
            if len > 64 * 1024 * 1024 {
                return Err("pesan DevTools terlalu besar".into());
            }
            let mut mask = [0u8; 4];
            if masked {
                self.read_exact_timeout(&mut mask)?;
            }
            let mut payload = vec![0u8; len as usize];
            if len > 0 {
                self.read_exact_timeout(&mut payload)?;
            }
            if masked {
                for (i, b) in payload.iter_mut().enumerate() {
                    *b ^= mask[i % 4];
                }
            }
            match opcode {
                0x9 => {
                    let _ = self.send_frame(0xA, &payload); // pong
                    continue;
                }
                0x8 => return Err("DevTools menutup websocket".into()),
                0x1 | 0x2 | 0x0 => {
                    self.frag.extend_from_slice(&payload);
                    if !fin {
                        continue;
                    }
                    let data = std::mem::take(&mut self.frag);
                    let text = String::from_utf8_lossy(&data);
                    return Ok(serde_json::from_str(&text).ok());
                }
                _ => continue,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_url_cases() {
        assert_eq!(normalize_url("google.com").unwrap(), "https://google.com");
        assert_eq!(
            normalize_url(" https://www.google.com/search?q=x ").unwrap(),
            "https://www.google.com/search?q=x"
        );
        assert_eq!(normalize_url("http://localhost:8765").unwrap(), "http://localhost:8765");
        assert_eq!(normalize_url("about:blank").unwrap(), "about:blank");
        assert!(normalize_url("").is_err());
        assert!(normalize_url("file:///etc/passwd").is_err());
        assert!(normalize_url("https://").is_err());
        assert!(normalize_url("dua kata.com").is_err());
    }

    #[test]
    fn base64_roundtrip() {
        assert_eq!(base64_decode("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(base64_decode("aGVsbG8gd29ybGQ=").unwrap(), b"hello world");
        assert_eq!(base64_encode(b"hello world"), "aGVsbG8gd29ybGQ=");
        assert!(base64_decode("!!!").is_none());
        assert!(base64_decode("abc").is_none());
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;

    /// Uji nyata Browser source: ADILIVE_TEST_BROWSER=1 cargo test browser_google
    /// (butuh binary browser bawaan / ADILIVE_BROWSER_BIN + internet).
    #[test]
    fn browser_google_frame() {
        if std::env::var("ADILIVE_TEST_BROWSER").is_err() {
            return;
        }
        let shared = BrowserShared::new();
        let stop = Arc::new(AtomicBool::new(false));
        let (mut child, thread, tx) = start_browser_session(
            999,
            "google.com",
            0,
            Arc::clone(&shared),
            Arc::clone(&stop),
        )
        .expect("browser session start");
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut frame = None;
        while Instant::now() < deadline {
            if let Ok(s) = shared.lock() {
                if let Some(f) = &s.frame {
                    // Halaman Google asli: mayoritas putih tapi ada piksel
                    // berwarna/gelap (logo, teks) — bukan blank polos.
                    let non_white = f
                        .chunks(3)
                        .filter(|px| px.iter().any(|&c| c < 200))
                        .count();
                    if non_white > 500 {
                        frame = Some((f.clone(), non_white));
                        break;
                    }
                    if std::env::var("ADILIVE_TEST_BROWSER_DUMP").is_ok() {
                        if let Some(img) = image::RgbImage::from_raw(FRAME_WIDTH, FRAME_HEIGHT, (**f).clone()) {
                            let _ = img.save("/tmp/browser-frame.png");
                        }
                    }
                }
                if s.status.is_error() {
                    panic!("browser error: {}", s.status.label());
                }
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        let _ = tx.send(BrowserCommand::Reload);
        std::thread::sleep(Duration::from_millis(500));
        stop.store(true, Ordering::SeqCst);
        let _ = child.kill();
        let _ = child.wait();
        let _ = thread.join();
        let (_f, non_white) = frame.expect("frame Google asli tidak tiba / blank");
        assert!(non_white > 500);
    }
}
