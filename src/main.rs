#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! AdiLive v1.1.2 — studio LIVE desktop Rust egui/eframe (glow).
//!
//! Layout mengikuti struktur aplikasi studio OBS-like: menu bar, bar Dual
//! Canvas (16:9 + 9:16) + Live Feed kanan, dock Scenes/Sources/Audio
//! Mixer/Controls, status bar. Semua tombol punya handler lokal nyata.
//!
//! Kejujuran status: TikTok MediaSDK BELUM terhubung dan tidak dibundel,
//! belum ada login TikTok, jadi "Mulai LIVE" menjalankan LIVE lokal
//! (preview + feed simulasi lokal) dan tidak mengirim apa pun ke TikTok.
//! AdiLive tidak berafiliasi dengan TikTok/ByteDance.

mod audio;
mod browser;
mod capture;
mod extras;
mod model;
mod recording;
mod updater;

use eframe::egui;
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use model::{
    AppState, AudioChannel, FeedEntry, FeedKind, GoodyBag, Scene, Source,
    SourceKind, SETTINGS_TABS,
};
use recording::{RecConfig, RecSource, Recorder};
use std::cmp::Ordering;
use std::path::PathBuf;
use std::collections::HashMap;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// Palet UI (tema gelap navy-hitam).
const BG: Color32 = Color32::from_rgb(0x05, 0x06, 0x08);
const PANEL: Color32 = Color32::from_rgb(0x07, 0x09, 0x0C);
const CARD: Color32 = Color32::from_rgb(0x12, 0x17, 0x1F);
const BORDER: Color32 = Color32::from_rgb(0x26, 0x2D, 0x3E);
const SELECTED: Color32 = Color32::from_rgb(0x12, 0x21, 0x48);
const PRIMARY: Color32 = Color32::from_rgb(0x2F, 0x54, 0xB8);
const LIVE_RED: Color32 = Color32::from_rgb(0xE1, 0x1D, 0x48);
const LIVE_MUTED: Color32 = Color32::from_rgb(0x5D, 0x1C, 0x23);
const CANVAS_BG: Color32 = Color32::from_rgb(0x03, 0x03, 0x04);
const TEXT: Color32 = Color32::from_rgb(0xED, 0xF1, 0xF7);
const MUTED: Color32 = Color32::from_rgb(0x8B, 0x97, 0xAC);
const GREEN: Color32 = Color32::from_rgb(0x2E, 0xC4, 0x7E);
const AMBER: Color32 = Color32::from_rgb(0xF5, 0xB5, 0x44);

#[derive(Clone, Copy, PartialEq, Eq)]
enum LiveState {
    Offline,
    LiveLocal,
    Paused,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FeedTab {
    Chat,
    Viewers,
    Gifts,
    Goody,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RecKind {
    Normal,
    ReplayBuffer,
    Clip,
}

struct SessionStats {
    peak_viewers: u32,
    total_likes: u64,
    total_coins: u32,
    new_followers: u32,
    shares: u32,
    duration_secs: u64,
    top_gifters: Vec<(String, u32)>,
}

struct AdiLiveApp {
    state: AppState,
    data_dir: PathBuf,
    config_path: PathBuf,
    dirty: bool,
    last_save: Instant,
    started: Instant,
    status: String,
    log: Vec<String>,

    live: LiveState,
    live_started: Option<Instant>,
    live_accum: Duration,
    pause_started: Option<Instant>,
    viewers: u32,
    likes: u64,
    session_coins: u32,
    session_followers: u32,
    session_shares: u32,
    peak_viewers: u32,
    gift_totals: Vec<(String, u32)>,
    summary: Option<SessionStats>,
    show_summary: bool,

    feed: Vec<FeedEntry>,
    feed_tab: FeedTab,
    chat_input: String,
    last_sim: Instant,
    sim_counter: u64,
    gift_banner: Option<(String, Instant)>,
    known_viewers: Vec<String>,

    goody: GoodyBag,
    goody_started: Option<Instant>,
    goody_coins_input: u32,
    goody_winners_input: u32,
    goody_minutes_input: u32,

    recorder: Option<Recorder>,
    rec_kind: RecKind,
    clip_until: Option<Instant>,
    last_recording: Option<PathBuf>,

    // UI state
    active_portrait: bool,
    focus_editor: bool,
    canvas_zoom: f32,
    canvas_pan: Vec2,
    settings_open: bool,
    settings_tab: usize,
    broadcast_open: bool,
    account_open: bool,
    properties_open: bool,
    filters_open: bool,
    add_source_open: bool,
    add_source_search: String,
    soundboard_open: bool,
    remote_open: bool,
    diagnostics_open: bool,
    tutorial_open: bool,
    import_open: bool,
    import_path: String,
    export_path: String,
    devices_open: bool,
    device_status: String,
    welcome_open: bool,
    scene_rename: String,
    renaming_scene: Option<u64>,
    pad_flash: Vec<Option<Instant>>,

    capture: capture::CaptureManager,
    capture_textures: HashMap<u64, (u64, egui::TextureHandle)>,
    capture_statuses: HashMap<u64, capture::CaptureStatus>,
        capture_frames: Arc<Mutex<HashMap<u64, (Arc<Vec<u8>>, u32, u32)>>>,
    browser_refresh_request: Option<u64>,
    image_cache: HashMap<u64, (String, Option<(Arc<Vec<u8>>, u32, u32)>, Option<String>)>,
    audio_engine: audio::AudioEngine,
    device_lists: capture::DeviceLists,
    remote: Option<extras::RemoteServer>,
    vcam: extras::VirtualCamStatus,

    update_rx: Option<Receiver<Result<updater::ReleaseInfo, String>>>,
    update_status: String,
    update_popup: Option<updater::ReleaseInfo>,

    cpu_prev: Option<(u64, u64)>,
    cpu_percent: Option<f32>,
    last_cpu_check: Instant,
    fps_ema: f32,
    last_frame: Instant,

    screenshot_cli: Option<PathBuf>,
    screenshot_wait: Duration,
    pending_screenshot: Option<PathBuf>,
    frame_count: u64,
    screenshot_done: bool,
    transition_started: Option<Instant>,
}

impl AdiLiveApp {
    fn new(data_dir: PathBuf, screenshot_cli: Option<PathBuf>) -> Self {
        let config_path = model::config_path(&data_dir);
        let mut load_note = String::new();
        let mut state = match model::load_state(&config_path) {
            Ok(Some(s)) => s,
            Ok(None) => AppState::new_default(),
            Err(e) => {
                // Backup file rusak, mulai dari default — jangan ditimpa diam-diam.
                let bak = config_path.with_extension("json.bak");
                let _ = std::fs::rename(&config_path, &bak);
                load_note = format!("{e} — file lama dibackup ke {}, mulai dari profil bawaan.", bak.display());
                AppState::new_default()
            }
        };
        if state.settings.output_dir.trim().is_empty() {
            state.settings.output_dir = data_dir
                .join("recordings")
                .to_string_lossy()
                .into_owned();
        }
        if state.settings.start_studio_mode {
            state.studio_mode = true;
        }
        let welcome_open = !state.welcomed && screenshot_cli.is_none();
        let mut app = AdiLiveApp {
            state,
            data_dir,
            config_path,
            dirty: false,
            last_save: Instant::now(),
            started: Instant::now(),
            status: "Siap. TikTok MediaSDK belum terhubung — LIVE berjalan lokal.".into(),
            log: Vec::new(),
            live: LiveState::Offline,
            live_started: None,
            live_accum: Duration::ZERO,
            pause_started: None,
            viewers: 0,
            likes: 0,
            session_coins: 0,
            session_followers: 0,
            session_shares: 0,
            peak_viewers: 0,
            gift_totals: Vec::new(),
            summary: None,
            show_summary: false,
            feed: Vec::new(),
            feed_tab: FeedTab::Chat,
            chat_input: String::new(),
            last_sim: Instant::now(),
            sim_counter: 0,
            gift_banner: None,
            known_viewers: Vec::new(),
            goody: GoodyBag::default(),
            goody_started: None,
            goody_coins_input: 100,
            goody_winners_input: 3,
            goody_minutes_input: 2,
            recorder: None,
            rec_kind: RecKind::Normal,
            clip_until: None,
            last_recording: None,
            active_portrait: false,
            focus_editor: false,
            canvas_zoom: 1.0,
            canvas_pan: Vec2::ZERO,
            settings_open: false,
            settings_tab: 0,
            broadcast_open: false,
            account_open: false,
            properties_open: false,
            filters_open: false,
            add_source_open: false,
            add_source_search: String::new(),
            soundboard_open: false,
            remote_open: false,
            diagnostics_open: false,
            tutorial_open: false,
            import_open: false,
            import_path: String::new(),
            export_path: String::new(),
            devices_open: false,
            device_status: String::new(),
            welcome_open,
            scene_rename: String::new(),
            renaming_scene: None,
            pad_flash: vec![None; 6],
            capture: capture::CaptureManager::new(),
            capture_textures: HashMap::new(),
            capture_statuses: HashMap::new(),
            capture_frames: Arc::new(Mutex::new(HashMap::new())),
            browser_refresh_request: None,
            image_cache: HashMap::new(),
            audio_engine: audio::AudioEngine::new(),
            device_lists: capture::DeviceLists::default(),
            remote: None,
            vcam: extras::virtual_cam_status(),
            update_rx: None,
            update_status: "Belum dicek.".into(),
            update_popup: None,
            cpu_prev: extras::read_cpu_times(),
            cpu_percent: None,
            last_cpu_check: Instant::now(),
            fps_ema: 0.0,
            last_frame: Instant::now(),
            screenshot_cli,
            screenshot_wait: std::env::var("ADILIVE_SCREENSHOT_WAIT_SECS")
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
                .map(Duration::from_secs)
                .unwrap_or(Duration::ZERO),
            pending_screenshot: None,
            frame_count: 0,
            screenshot_done: false,
            transition_started: None,
        };
        if !load_note.is_empty() {
            app.log(load_note);
        }
        app.add_feed(
            FeedKind::System,
            "AdiLive",
            "Feed lokal siap. Komentar/gift di sini simulasi lokal sampai TikTok terhubung.",
            "",
            0,
        );
        if app.state.settings.auto_check_update && app.screenshot_cli.is_none() {
            app.check_update();
        }
        app.refresh_devices();
        if !app.config_path.exists() {
            app.dirty = true;
            app.save_now();
        }
        app
    }

    fn en(&self) -> bool {
        self.state.settings.language.starts_with("English")
    }
    /// Dwibahasa: tr("Mulai LIVE", "Start Streaming").
    fn tr<'a>(&self, id: &'a str, en: &'a str) -> &'a str {
        if self.en() {
            en
        } else {
            id
        }
    }

    fn log(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        let t = fmt_duration(self.started.elapsed().as_secs());
        self.log.push(format!("[{t}] {msg}"));
        if self.log.len() > 200 {
            self.log.drain(..50);
        }
        self.status = msg;
    }

    fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    fn save_now(&mut self) {
        match model::save_state(&self.state, &self.config_path) {
            Ok(()) => {
                self.dirty = false;
                self.last_save = Instant::now();
            }
            Err(e) => self.log(format!("Gagal menyimpan profil: {e}")),
        }
    }

    fn live_elapsed(&self) -> Duration {
        match (self.live, self.live_started) {
            (LiveState::LiveLocal, Some(t)) => self.live_accum + t.elapsed(),
            _ => self.live_accum,
        }
    }

    // ------------------------------------------------------------ aksi LIVE

    fn start_live_local(&mut self) {
        if self.live != LiveState::Offline {
            return;
        }
        self.live = LiveState::LiveLocal;
        self.live_started = Some(Instant::now());
        self.live_accum = Duration::ZERO;
        self.viewers = 0;
        self.likes = 0;
        self.session_coins = 0;
        self.session_followers = 0;
        self.session_shares = 0;
        self.peak_viewers = 0;
        self.gift_totals.clear();
        self.broadcast_open = false;
        self.add_feed(
            FeedKind::System,
            "AdiLive",
            &format!(
                "LIVE lokal dimulai: \"{}\" (belum terkirim ke TikTok — MediaSDK belum terhubung).",
                self.state.settings.stream_title
            ),
            "",
            0,
        );
        self.log("LIVE lokal dimulai (preview + feed lokal). Belum terkirim ke TikTok.");
    }

    fn end_live(&mut self) {
        if self.live == LiveState::Offline {
            return;
        }
        let dur = self.live_elapsed();
        let mut top = self.gift_totals.clone();
        top.sort_by(|a, b| b.1.cmp(&a.1));
        top.truncate(5);
        self.summary = Some(SessionStats {
            peak_viewers: self.peak_viewers,
            total_likes: self.likes,
            total_coins: self.session_coins,
            new_followers: self.session_followers,
            shares: self.session_shares,
            duration_secs: dur.as_secs(),
            top_gifters: top,
        });
        self.show_summary = true;
        self.live = LiveState::Offline;
        self.live_started = None;
        self.pause_started = None;
        self.viewers = 0;
        self.add_feed(FeedKind::System, "AdiLive", "LIVE lokal diakhiri.", "", 0);
        self.log("LIVE lokal diakhiri. Ringkasan sesi ditampilkan.");
    }

    fn toggle_pause(&mut self) {
        match self.live {
            LiveState::LiveLocal => {
                self.live_accum = self.live_elapsed();
                self.live = LiveState::Paused;
                self.pause_started = Some(Instant::now());
                self.log("LIVE dijeda lokal: layar jeda tampil, audio program dimute.");
            }
            LiveState::Paused => {
                self.live = LiveState::LiveLocal;
                self.live_started = Some(Instant::now());
                self.pause_started = None;
                self.log("LIVE dilanjutkan.");
            }
            LiveState::Offline => {
                self.log("Pause hanya bisa saat LIVE lokal aktif. Mulai LIVE dulu.");
            }
        }
    }

    fn do_transition(&mut self) {
        if self.state.preview_scene_id == self.state.program_scene_id {
            self.log("Preview dan Program scene-nya sama — tidak ada yang ditransisikan.");
            return;
        }
        self.state.program_scene_id = self.state.preview_scene_id;
        self.transition_started = Some(Instant::now());
        self.mark_dirty();
        let name = self
            .state
            .program_scene()
            .map(|s| s.name.clone())
            .unwrap_or_default();
        self.log(format!(
            "Transition {} ke scene \"{name}\" (Program).",
            self.state.transition_kind
        ));
    }

    // ---------------------------------------------------------- rekaman

    fn rec_config(&mut self, prefix: &str) -> RecConfig {
        let portrait = self.state.settings.rec_orientation == "9:16";
        let (w, h) = if portrait { (720, 1280) } else { (1280, 720) };
        let scene = self.state.program_scene().cloned();
        let chat_text = self
            .feed
            .iter()
            .filter(|e| e.kind == FeedKind::Chat)
            .rev()
            .take(6)
            .map(|e| format!("{}: {}", e.user, e.text))
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n");
        let sources = scene
            .as_ref()
            .map(|sc| {
                sc.sources
                    .iter()
                    .map(|s| {
                        let (x, y, sw, sh) = if portrait {
                            portrait_map(s)
                        } else {
                            (s.x, s.y, s.w, s.h)
                        };
                        RecSource {
                            id: s.id,
                            name: s.name.clone(),
                            kind_label: s.kind.label().to_string(),
                            color: s.color,
                            x,
                            y,
                            w: sw,
                            h: sh,
                            opacity: s.opacity,
                            visible: s.visible,
                            text: match s.kind {
                                SourceKind::Text => s.text.clone(),
                                SourceKind::Chatbox => chat_text.clone(),
                                _ => String::new(),
                            },
                            font_size: s.font_size,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        RecConfig {
            output_dir: PathBuf::from(&self.state.settings.output_dir),
            format: self.state.settings.rec_format.clone(),
            width: w,
            height: h,
            fps: self.state.settings.rec_fps.clamp(5, 60),
            bitrate_kbps: self.state.settings.rec_bitrate_kbps,
            scene_name: scene.map(|s| s.name).unwrap_or_else(|| "Scene".into()),
            sources,
            filename_prefix: prefix.to_string(),
            audio_tcp_port: self.audio_engine.port(),
            audio_bitrate_kbps: self.state.settings.rec_audio_bitrate_kbps,
            frame_provider: {
                let frames = Arc::clone(&self.capture_frames);
                Some(Arc::new(move |id| {
                    frames.lock().ok().and_then(|m| m.get(&id).cloned())
                }))
            },
        }
    }

    /// Sinkron capture video + audio engine dengan state UI. Dipanggil
    /// tiap frame; manager/engine sendiri yang memutuskan start/stop.
    fn sync_capture_audio(&mut self, ctx: &egui::Context) {
        let eco_paused = self.state.settings.eco_mode
            && self.live != LiveState::Offline
            && self.recorder.is_none();
        let mut wanted: Vec<capture::SyncSource> = Vec::new();
        for scene_id in [self.state.preview_scene_id, self.state.program_scene_id] {
            if let Some(scene) = self.state.scene(scene_id) {
                for src in &scene.sources {
                    if capture::is_capture_kind(src.kind)
                        && !wanted.iter().any(|w| w.id == src.id)
                    {
                        wanted.push(capture::SyncSource {
                            id: src.id,
                            kind: src.kind,
                            target: if src.kind == SourceKind::Browser {
                                src.url.clone()
                            } else {
                                src.device.clone()
                            },
                            visible: src.visible,
                            browser_refresh_secs: src.browser_refresh_secs,
                        });
                    }
                }
            }
        }
        if !eco_paused {
            self.capture.sync(&wanted);
        }
        if let Some(id) = self.browser_refresh_request.take() {
            self.capture.refresh_browser(id);
        }
        self.capture_statuses = wanted.iter().filter_map(|w| self.capture.status(w.id).map(|st| (w.id, st))).collect();
        // Perbarui texture + snapshot frame untuk recorder.
        let mut snapshot: HashMap<u64, (Arc<Vec<u8>>, u32, u32)> = HashMap::new();
        for w in if eco_paused { &[][..] } else { &wanted[..] } {
            let (id, visible) = (&w.id, &w.visible);
            if !visible { continue; }
            if self.capture_statuses.get(id).is_some_and(|st| st.is_error()) {
                self.capture_textures.remove(id);
            } else if let Some((generation, frame, w, h, _status)) = self.capture.frame(*id) {
                snapshot.insert(*id, (Arc::clone(&frame), w, h));
                let stale = self.capture_textures.get(id).map(|(g, _)| *g != generation).unwrap_or(true);
                if stale {
                    let image = egui::ColorImage::from_rgb([w as usize, h as usize], &frame);
                    let tex = ctx.load_texture(
                        format!("adilive-capture-{id}"),
                        image,
                        egui::TextureOptions::LINEAR,
                    );
                    self.capture_textures.insert(*id, (generation, tex));
                }
            }
        }
        // Image source asli: decode file, texture kanvas + frame rekaman.
        let mut image_sources: Vec<(u64, String, bool)> = Vec::new();
        for scene_id in [self.state.preview_scene_id, self.state.program_scene_id] {
            if let Some(scene) = self.state.scene(scene_id) {
                for src in &scene.sources {
                    if src.kind == SourceKind::Image
                        && !image_sources.iter().any(|(id, _, _)| *id == src.id)
                    {
                        image_sources.push((src.id, src.path.clone(), src.visible));
                    }
                }
            }
        }
        for (id, path, visible) in if eco_paused { Vec::new() } else { image_sources } {
            if !visible {
                continue;
            }
            let sig = std::fs::metadata(&path)
                .map(|m| format!("{}:{}:{:?}", path, m.len(), m.modified().ok()))
                .unwrap_or_else(|_| format!("{path}:missing"));
            let stale = self.image_cache.get(&id).map(|(s, _, _)| s != &sig).unwrap_or(true);
            if stale {
                let loaded = if path.trim().is_empty() {
                    Err("Path gambar kosong — isi di Properties".to_string())
                } else {
                    image::open(&path)
                        .map(|img| {
                            let rgb = img.to_rgb8();
                            let (w, h) = (rgb.width(), rgb.height());
                            let scale = (640.0 / w as f32).min(360.0 / h as f32);
                            let nw = ((w as f32 * scale).round() as u32).clamp(1, 640);
                            let nh = ((h as f32 * scale).round() as u32).clamp(1, 360);
                            let resized = image::imageops::resize(&rgb, nw, nh, image::imageops::FilterType::Triangle);
                            let mut out = vec![0u8; 640 * 360 * 3];
                            let ox = (640 - nw) / 2;
                            let oy = (360 - nh) / 2;
                            for y in 0..nh {
                                let src_row = (y * nw * 3) as usize;
                                let dst_row = (((oy + y) * 640 + ox) * 3) as usize;
                                out[dst_row..dst_row + (nw * 3) as usize]
                                    .copy_from_slice(&resized.as_raw()[src_row..src_row + (nw * 3) as usize]);
                            }
                            (Arc::new(out), 640, 360)
                        })
                        .map_err(|e| format!("Gambar gagal dimuat: {e}"))
                };
                match loaded {
                    Ok(frame) => {
                        self.image_cache.insert(id, (sig, Some(frame), None));
                    }
                    Err(e) => {
                        self.image_cache.insert(id, (sig, None, Some(e)));
                    }
                }
            }
            if let Some((_, frame, err)) = self.image_cache.get(&id).cloned() {
                match (frame, err) {
                    (Some((rgb, w, h)), _) => {
                        snapshot.insert(id, (Arc::clone(&rgb), w, h));
                        let gen = rgb.len() as u64 ^ (id << 8) ^ (w as u64) << 32;
                        let tex_stale = self.capture_textures.get(&id).map(|(g, _)| *g != gen).unwrap_or(true);
                        if tex_stale {
                            let image = egui::ColorImage::from_rgb([w as usize, h as usize], &rgb);
                            let tex = ctx.load_texture(format!("adilive-image-{id}"), image, egui::TextureOptions::LINEAR);
                            self.capture_textures.insert(id, (gen, tex));
                        }
                        self.capture_statuses.insert(id, capture::CaptureStatus::Running);
                    }
                    (None, Some(e)) => {
                        self.capture_textures.remove(&id);
                        self.capture_statuses.insert(id, capture::CaptureStatus::Error(e));
                    }
                    _ => {}
                }
            }
        }
        if let Ok(mut frames) = self.capture_frames.lock() {
            *frames = snapshot;
        }
        // Audio: engine selalu jalan agar mixer/rekaman punya PCM nyata.
        if !self.audio_engine.is_running() {
            if let Err(e) = self.audio_engine.start() {
                self.log(format!("Audio engine gagal mulai: {e}"));
            }
        }
        self.audio_engine.sync_channels(self.state.mixer.clone());
        self.audio_engine.set_master(if self.live == LiveState::Paused {
            -60.0
        } else {
            self.state.settings.master_gain_db
        });
        let monitor = self.state.mixer.iter().any(|c| c.monitor != model::MonitorMode::Off);
        if monitor != self.audio_engine.monitor_enabled() {
            if let Err(e) = self.audio_engine.set_monitor_enabled(monitor) {
                self.log(format!("Monitor audio gagal: {e}"));
            }
        }
    }

    fn start_recording(&mut self, kind: RecKind) {
        if self.recorder.is_some() {
            self.log("Rekaman/klip segmen sudah jalan. Stop dulu sebelum mulai lagi.");
            return;
        }
        let prefix = match kind {
            RecKind::Normal => self.state.settings.filename_prefix.clone(),
            RecKind::ReplayBuffer => format!("{}-klip-segmen", self.state.settings.filename_prefix),
            RecKind::Clip => format!("{}-clip", self.state.settings.filename_prefix),
        };
        match Recorder::start(self.rec_config(&prefix)) {
            Ok(rec) => {
                let path = rec.path.display().to_string();
                self.recorder = Some(rec);
                self.rec_kind = kind;
                self.log(match kind {
                    RecKind::Normal => format!("Merekam ke {path} (canvas + capture asli + audio mixer via ffmpeg)."),
                    RecKind::ReplayBuffer => {
                        format!("Klip segmen jalan ({path}). Simpan klip untuk memfinalisasi segmen ini.")
                    }
                    RecKind::Clip => format!("Merekam klip 10 detik ke {path}."),
                });
            }
            Err(e) => self.log(format!("Rekaman gagal: {e}")),
        }
    }

    fn stop_recording(&mut self) -> Option<PathBuf> {
        let rec = self.recorder.take()?;
        self.clip_until = None;
        match rec.stop() {
            Ok(path) => {
                self.log(format!("Rekaman selesai: {}", path.display()));
                self.last_recording = Some(path.clone());
                Some(path)
            }
            Err(e) => {
                self.log(format!("Rekaman bermasalah: {e}"));
                None
            }
        }
    }

    fn toggle_record(&mut self) {
        if self.recorder.is_some() && self.rec_kind == RecKind::Normal {
            self.stop_recording();
        } else if self.recorder.is_some() {
            self.log("Klip segmen sedang jalan — stop dari tombolnya sendiri.");
        } else {
            self.start_recording(RecKind::Normal);
        }
    }

    fn save_replay_clip(&mut self) {
        if self.recorder.is_some() && self.rec_kind == RecKind::ReplayBuffer {
            if let Some(path) = self.stop_recording() {
                self.log(format!("Klip segmen tersimpan: {}. Segmen baru dimulai lagi.", path.display()));
            }
            self.start_recording(RecKind::ReplayBuffer);
        } else if self.recorder.is_none() {
            // Clip LIVE tanpa segmen aktif: rekam 10 detik.
            self.start_recording(RecKind::Clip);
            if self.recorder.is_some() {
                self.clip_until = Some(Instant::now() + Duration::from_secs(10));
            }
        } else {
            self.log("Sedang merekam biasa — klip segmen butuh mode segmen aktif.");
        }
    }

    // ------------------------------------------------------------- feed

    fn add_feed(&mut self, kind: FeedKind, user: &str, text: &str, gift: &str, coins: u32) {
        let id = self.state.alloc_id();
        if kind == FeedKind::Gift && coins > 0 {
            self.session_coins += coins;
            if let Some(e) = self.gift_totals.iter_mut().find(|(u, _)| u == user) {
                e.1 += coins;
            } else {
                self.gift_totals.push((user.to_string(), coins));
            }
            if self.state.settings.show_gift_banner {
                self.gift_banner = Some((
                    format!("{user} mengirim {gift} ({coins} koin)"),
                    Instant::now(),
                ));
            }
        }
        if !user.is_empty()
            && user != "AdiLive"
            && !self.known_viewers.iter().any(|u| u == user)
            && self.known_viewers.len() < 200
        {
            self.known_viewers.push(user.to_string());
        }
        self.feed.push(FeedEntry {
            id,
            kind,
            user: user.to_string(),
            text: text.to_string(),
            gift_name: gift.to_string(),
            coins,
            pinned: false,
        });
        if self.feed.len() > 300 {
            self.feed.drain(..100);
        }
    }

    fn sim_tick(&mut self) {
        if self.live != LiveState::LiveLocal || !self.state.settings.sim_feed_enabled {
            return;
        }
        if self.last_sim.elapsed() < Duration::from_millis(2200) {
            return;
        }
        self.last_sim = Instant::now();
        self.sim_counter += 1;
        // LCG sederhana agar urutan simulasi bervariasi tapi stabil.
        let mut s = self
            .sim_counter
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let mut rnd = move |n: u64| {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((s >> 33) % n) as usize
        };
        const NAMES: [&str; 12] = [
            "rina_live", "budi.santoso", "sari_dewi", "agus99", "putri.ayu",
            "dimaspratama", "nina.k", "fajar_ramadhan", "lia.rahma", "eko_p",
            "maya.sari", "rizky.f",
        ];
        const CHATS: [&str; 10] = [
            "halo kak, baru join",
            "suaranya jernih banget",
            "semangat LIVE-nya!",
            "itu pakai aplikasi apa kak?",
            "salam dari Cirebon",
            "gambarnya mulus ya",
            "request lagu dong",
            "udah follow ya kak",
            "keren dual canvas-nya",
            "mantap, lanjut terus",
        ];
        const GIFTS: [(&str, u32); 5] = [
            ("Rose", 1),
            ("TikTok", 1),
            ("Finger Heart", 5),
            ("Perfume", 20),
            ("Doughnut", 30),
        ];
        let user = NAMES[rnd(NAMES.len() as u64)];
        match rnd(10) {
            0..=4 => {
                let text = CHATS[rnd(CHATS.len() as u64)];
                self.add_feed(FeedKind::Chat, user, text, "", 0);
                if self.goody.active && rnd(3) == 0 && !self.goody.entries.iter().any(|e| e == user) {
                    self.goody.entries.push(user.to_string());
                }
            }
            5..=6 => {
                let (gift, coins) = GIFTS[rnd(GIFTS.len() as u64)];
                self.add_feed(FeedKind::Gift, user, "", gift, coins);
            }
            7 => {
                self.session_followers += 1;
                self.add_feed(FeedKind::Follow, user, "mulai mengikuti", "", 0);
            }
            8 => {
                self.session_shares += 1;
                self.add_feed(FeedKind::Share, user, "membagikan LIVE", "", 0);
            }
            _ => {
                self.add_feed(FeedKind::Join, user, "bergabung", "", 0);
            }
        }
        let drift = rnd(9) as i32 - 3;
        self.viewers = (self.viewers as i32 + drift + 2).clamp(1, 9999) as u32;
        self.peak_viewers = self.peak_viewers.max(self.viewers);
        self.likes += 3 + rnd(40) as u64;
    }

    // ------------------------------------------------------------ goody

    fn create_goody(&mut self) {
        if self.goody.active {
            self.log("Goody Bag masih aktif. Undi/selesaikan dulu.");
            return;
        }
        if self.goody_coins_input > self.state.coin_balance {
            self.log(format!(
                "Poin lokal tidak cukup: butuh {}, saldo {}.",
                self.goody_coins_input, self.state.coin_balance
            ));
            return;
        }
        self.state.coin_balance -= self.goody_coins_input;
        self.goody = GoodyBag {
            active: true,
            coins: self.goody_coins_input,
            winners_count: self.goody_winners_input.max(1),
            duration_secs: self.goody_minutes_input.max(1) * 60,
            entries: Vec::new(),
            winners: Vec::new(),
        };
        self.goody_started = Some(Instant::now());
        self.mark_dirty();
        self.add_feed(
            FeedKind::System,
            "AdiLive",
            &format!(
                "Goody Bag lokal dibuka: {} poin lokal untuk {} pemenang. Peserta dari chat lokal.",
                self.goody.coins, self.goody.winners_count
            ),
            "",
            0,
        );
        self.log("Goody Bag lokal dibuat (poin lokal, tanpa API TikTok).");
    }

    fn draw_goody(&mut self) {
        if !self.goody.active {
            return;
        }
        if self.goody.entries.is_empty() {
            self.log("Belum ada peserta Goody Bag — undian dibatalkan, poin lokal dikembalikan.");
            self.state.coin_balance += self.goody.coins;
            self.goody.active = false;
            self.mark_dirty();
            return;
        }
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(42);
        let winners = self.goody.draw(seed);
        let per = self.goody.coins_per_winner();
        let line = format!(
            "Goody Bag {} poin lokal — pemenang: {} ({} poin/orang)",
            self.goody.coins,
            winners.join(", "),
            per
        );
        self.state.goody_history.push(line.clone());
        if self.state.goody_history.len() > 30 {
            self.state.goody_history.drain(..10);
        }
        self.mark_dirty();
        self.add_feed(FeedKind::System, "AdiLive", &line, "", 0);
        self.log(line);
    }

    // ----------------------------------------------------------- updater

    fn check_update(&mut self) {
        if self.update_rx.is_some() {
            return;
        }
        let repo = self.state.settings.repo.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(updater::check_latest(&repo));
        });
        self.update_rx = Some(rx);
        self.update_status = format!(
            "Mengecek rilis terbaru {} di GitHub…",
            self.state.settings.repo
        );
    }

    fn poll_update(&mut self) {
        let Some(rx) = &self.update_rx else { return };
        match rx.try_recv() {
            Ok(Ok(info)) => {
                self.update_rx = None;
                match updater::compare_versions(&info.tag, model::VERSION) {
                    Ordering::Greater => {
                        self.update_status = format!(
                            "Versi baru tersedia: {} (kamu v{}).",
                            info.tag,
                            model::VERSION
                        );
                        let skipped = self.state.settings.skipped_update_version == info.tag;
                        let busy = self.live != LiveState::Offline || self.recorder.is_some();
                        if skipped {
                            self.update_status
                                .push_str(" Versi ini kamu lewati sebelumnya.");
                        } else if busy {
                            self.update_status
                                .push_str(" Popup ditunda selama LIVE/rekaman.");
                        } else {
                            self.update_popup = Some(info);
                        }
                    }
                    _ => {
                        self.update_status = format!(
                            "Sudah versi terbaru (rilis terakhir {}, kamu v{}).",
                            info.tag,
                            model::VERSION
                        );
                    }
                }
            }
            Ok(Err(e)) => {
                self.update_rx = None;
                self.update_status = e;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.update_rx = None;
                self.update_status = "Cek pembaruan terputus.".into();
            }
        }
    }

    // --------------------------------------------------------- screenshot

    fn request_screenshot(&mut self, ctx: &egui::Context, path: PathBuf) {
        self.pending_screenshot = Some(path);
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
    }

    fn handle_screenshot_event(&mut self, ctx: &egui::Context) {
        let events = ctx.input(|i| i.events.clone());
        for ev in events {
            if let egui::Event::Screenshot { image, .. } = ev {
                if let Some(path) = self.pending_screenshot.take() {
                    let [w, h] = image.size;
                    let mut rgba = Vec::with_capacity(w * h * 4);
                    for px in &image.pixels {
                        rgba.extend_from_slice(&[px.r(), px.g(), px.b(), px.a()]);
                    }
                    let result = image::RgbaImage::from_raw(w as u32, h as u32, rgba)
                        .ok_or_else(|| "buffer screenshot tidak valid".to_string())
                        .and_then(|img| {
                            if let Some(parent) = path.parent() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                            img.save(&path)
                                .map_err(|e| format!("gagal menyimpan PNG: {e}"))
                        });
                    match result {
                        Ok(()) => self.log(format!("Screenshot tersimpan: {}", path.display())),
                        Err(e) => self.log(e),
                    }
                    if self.screenshot_cli.is_some() {
                        self.screenshot_done = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
        }
    }

    // --------------------------------------------------------- soundboard

    fn play_pad(&mut self, idx: usize) {
        const PADS: [&str; 6] = ["GG!", "Tepuk Tangan", "Horn", "Wow!", "Boom", "Rimshot"];
        let idx = idx.min(5);
        let name = PADS[idx];
        self.pad_flash[idx] = Some(Instant::now());
        match play_pad_sound(idx, &self.data_dir) {
            Ok(player) => self.log(format!("Soundboard \"{name}\" diputar via {player}.")),
            Err(e) => self.log(format!("Soundboard \"{name}\": {e}")),
        }
    }

    fn refresh_devices(&mut self) {
        self.vcam = extras::virtual_cam_status();
        self.device_lists = capture::enumerate_devices();
        let _ = self.audio_engine.refresh_devices();
        let ffmpeg = crate::recording::find_ffmpeg()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "tidak ditemukan".into());
        let audio = self.audio_engine.status();
        self.device_status = format!(
            "ffmpeg: {ffmpeg}\nKamera/capture: {}\nAudio: {}\nJendela: {}\nVirtual camera: {}\n{}{}",
            if self.device_lists.video.is_empty() { "tidak ditemukan".into() } else { self.device_lists.video.join(", ") },
            if self.device_lists.audio.is_empty() { "tidak ditemukan".into() } else { self.device_lists.audio.join(", ") },
            if self.device_lists.windows.is_empty() { "tidak ditemukan".into() } else { self.device_lists.windows.join(", ") },
            self.vcam.detail,
            self.device_lists.error.clone().unwrap_or_default(),
            audio.message,
        );
        self.log("Perangkat dicek ulang (kamera/audio/jendela via ffmpeg).");
    }
}

/// Sintesis bunyi soundboard yang berbeda per pad, tulis WAV, lalu
/// mainkan dengan ffplay bawaan (fallback paplay/aplay di Linux).
fn play_pad_sound(idx: usize, data_dir: &std::path::Path) -> Result<String, String> {
    let sample_rate = 44100u32;
    let dur = [0.55f32, 0.8, 0.7, 0.65, 0.9, 0.55][idx.min(5)];
    let n = (sample_rate as f32 * dur) as usize;
    let mut wav: Vec<u8> = Vec::with_capacity(44 + n * 2);
    let data_len = (n * 2) as u32;
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    let mut seed = 0x1234_5678u32 ^ (idx as u32 * 0x9e37_79b9);
    let mut noise = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed as f32 / u32::MAX as f32) * 2.0 - 1.0
    };
    let mut phase = 0.0f32;
    for i in 0..n {
        let t = i as f32 / sample_rate as f32;
        let v = match idx {
            0 => { // GG: dua nada naik
                let f = if t < 0.22 { 880.0 } else { 1318.5 };
                phase += 2.0 * std::f32::consts::PI * f / sample_rate as f32;
                phase.sin() * (1.0 - t / dur) * 0.55
            }
            1 => { // tepuk: burst noise berulang
                let burst = ((t * 9.0).fract() < 0.28) as u8 as f32;
                noise() * burst * (-t * 3.0).exp() * 0.65
            }
            2 => { // horn: square-ish harmonik
                phase += 2.0 * std::f32::consts::PI * 392.0 / sample_rate as f32;
                (phase.sin() + 0.45 * (2.0 * phase).sin() + 0.2 * (3.0 * phase).sin())
                    * (1.0 - (t / dur) * 0.55) * 0.38
            }
            3 => { // wow: sweep turun
                let f = 900.0 - 520.0 * (t / dur);
                phase += 2.0 * std::f32::consts::PI * f / sample_rate as f32;
                phase.sin() * (1.0 - t / dur) * 0.55
            }
            4 => { // boom: sine rendah decay + noise awal
                phase += 2.0 * std::f32::consts::PI * (92.0 - 38.0 * (t / dur)) / sample_rate as f32;
                (phase.sin() * 0.85 + noise() * (-t * 18.0).exp() * 0.25) * (-t * 4.2).exp()
            }
            _ => { // rimshot: noise tajam + ping
                phase += 2.0 * std::f32::consts::PI * 1760.0 / sample_rate as f32;
                (noise() * (-t * 28.0).exp() * 0.7 + phase.sin() * (-t * 16.0).exp() * 0.35)
            }
        };
        wav.extend_from_slice(&((v.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).to_le_bytes());
    }
    let path = data_dir.join(format!("soundboard-pad-{idx}.wav"));
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    std::fs::write(&path, wav).map_err(|e| format!("gagal menulis WAV: {e}"))?;
    let bundled = crate::recording::find_ffplay();
    let mut players: Vec<(String, Vec<&str>)> = Vec::new();
    if let Some(path) = bundled { players.push((path.display().to_string(), vec!["-nodisp", "-autoexit", "-loglevel", "quiet"])); }
    players.push(("paplay".into(), vec![]));
    players.push(("aplay".into(), vec!["-q"]));
    for (player, args) in players {
        let mut cmd = std::process::Command::new(&player);
        cmd.args(&args).arg(&path);
        cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        if cmd.spawn().is_ok() {
            return Ok(player.to_string());
        }
    }
    Err("ffplay bawaan AdiLive tidak ditemukan di folder runtime — pasang ulang Setup/Portable lengkap".into())
}

fn fmt_duration(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

// ============================================================ UI helpers

fn fill_btn(ui: &mut egui::Ui, label: &str, fill: Color32) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).color(TEXT))
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, BORDER)),
    )
    .clicked()
}

fn small_btn(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(
        egui::Button::new(RichText::new(label).size(12.0).color(TEXT))
            .fill(CARD)
            .stroke(Stroke::new(1.0_f32, BORDER)),
    )
    .clicked()
}

fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).strong().size(13.0).color(TEXT));
}

fn panel_frame() -> egui::Frame {
    egui::Frame::default()
        .fill(PANEL)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .inner_margin(egui::Margin::same(6))
}

impl AdiLiveApp {
    // ---------------------------------------------------------- menu bar

    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        {
            let widgets = &mut ui.style_mut().visuals.widgets;
            for w in [
                &mut widgets.inactive,
                &mut widgets.hovered,
                &mut widgets.active,
                &mut widgets.open,
            ] {
                w.bg_fill = Color32::TRANSPARENT;
                w.weak_bg_fill = Color32::TRANSPARENT;
                w.bg_stroke = Stroke::NONE;
            }
        }
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("AdiLive v{}", model::VERSION))
                    .strong()
                    .color(TEXT),
            );
            ui.separator();
            let menus: Vec<(&str, Vec<(&str, &str)>)> = vec![
                (
                    "File",
                    vec![
                        ("Simpan profil (Ctrl+S)", "save"),
                        ("Impor OBS / Backup profil…", "import"),
                        ("Buka folder data", "datafolder"),
                        ("Screenshot PNG", "shot"),
                        ("Keluar", "quit"),
                    ],
                ),
                (
                    "Edit",
                    vec![
                        ("Duplikat scene", "dupscene"),
                        ("Duplikat source terpilih", "dupsource"),
                        ("Hapus source terpilih", "delsource"),
                    ],
                ),
                (
                    "View",
                    vec![
                        ("Mode Studio on/off", "studio"),
                        ("Focus editor on/off", "focus"),
                        ("Eco Mode on/off", "eco"),
                        ("Diagnostik…", "diag"),
                    ],
                ),
                (
                    "Scenes",
                    vec![
                        ("Scene baru", "newscene"),
                        ("Transition ke Program", "transition"),
                    ],
                ),
                (
                    "Sources",
                    vec![
                        ("Tambah source…", "addsource"),
                        ("Properties source…", "props"),
                        ("Filters source…", "filters"),
                    ],
                ),
                (
                    "Tools",
                    vec![
                        ("Remote control + QR…", "remote"),
                        ("Klip segmen on/off", "replay"),
                        ("Simpan klip segmen / Clip LIVE", "clip"),
                        ("Status virtual camera", "vcam"),
                        ("Goody Bag", "goody"),
                        ("Tambah Chatbox ke scene", "addchatbox"),
                        ("Cek pembaruan", "update"),
                    ],
                ),
                (
                    self.tr("Bantuan", "Help"),
                    vec![
                        ("Tutorial…", "tutorial"),
                        ("Tentang AdiLive…", "about"),
                    ],
                ),
                (
                    "Kamera & Perangkat",
                    vec![("Perangkat kamera & audio…", "devices")],
                ),
                (
                    "Audio",
                    vec![
                        ("Pengaturan Audio…", "audiosettings"),
                        ("Soundboard…", "soundboard"),
                    ],
                ),
            ];
            for (title, items) in menus {
                ui.menu_button(RichText::new(title).size(12.5).color(MUTED), |ui| {
                    for (label, action) in items {
                        if ui.button(label).clicked() {
                            self.menu_action(action, ui.ctx());
                            ui.close_menu();
                        }
                    }
                });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let scene_name = self
                    .state
                    .program_scene()
                    .map(|s| s.name.clone())
                    .unwrap_or_default();
                ui.label(RichText::new(scene_name).size(12.5).color(MUTED));
                if self.live != LiveState::Offline {
                    ui.label(
                        RichText::new(format!(
                            "• LIVE {}",
                            fmt_duration(self.live_elapsed().as_secs())
                        ))
                        .color(LIVE_RED)
                        .strong(),
                    );
                }
            });
        });
    }

    fn menu_action(&mut self, action: &str, ctx: &egui::Context) {
        match action {
            "save" => {
                self.save_now();
                self.log("Profil disimpan ke JSON lokal.");
            }
            "import" => self.import_open = true,
            "datafolder" => {
                let _ = std::fs::create_dir_all(&self.data_dir);
                match updater::open_folder(&self.data_dir) {
                    Ok(()) => self.log(format!("Folder data dibuka: {}", self.data_dir.display())),
                    Err(e) => self.log(e),
                }
            }
            "shot" => {
                let path = PathBuf::from(&self.state.settings.output_dir)
                    .join("adilive-screenshot.png");
                self.request_screenshot(ctx, path);
            }
            "quit" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            "dupscene" => {
                let id = self.state.preview_scene_id;
                if self.state.duplicate_scene(id).is_some() {
                    self.mark_dirty();
                    self.log("Scene diduplikat.");
                }
            }
            "dupsource" => {
                if self.selected_source_locked() {
                    self.log("Source terkunci — buka kunci dulu untuk menduplikat.");
                } else if let Some(sel) = self.state.selected_source_id {
                    let sid = self.state.preview_scene_id;
                    if self.state.duplicate_source(sid, sel).is_some() {
                        self.mark_dirty();
                        self.log("Source diduplikat.");
                    }
                } else {
                    self.log("Tidak ada source terpilih.");
                }
            }
            "delsource" => {
                if self.selected_source_locked() {
                    self.log("Source terkunci — buka kunci dulu untuk menghapus.");
                } else if let Some(sel) = self.state.selected_source_id {
                    let sid = self.state.preview_scene_id;
                    if self.state.delete_source(sid, sel) {
                        self.mark_dirty();
                        self.log("Source dihapus.");
                    }
                } else {
                    self.log("Tidak ada source terpilih.");
                }
            }
            "studio" => {
                self.state.studio_mode = !self.state.studio_mode;
                self.mark_dirty();
                self.log(if self.state.studio_mode {
                    "Mode Studio aktif: Preview | Transition | Program."
                } else {
                    "Mode Studio mati: Dual Canvas 16:9 + 9:16."
                });
            }
            "focus" => {
                self.focus_editor = !self.focus_editor;
                self.log(if self.focus_editor {
                    "Focus editor: satu kanvas diperbesar."
                } else {
                    "Focus editor mati."
                });
            }
            "eco" => {
                self.state.settings.eco_mode = !self.state.settings.eco_mode;
                self.mark_dirty();
                self.log(if self.state.settings.eco_mode {
                    "Eco Mode aktif: preview dijeda saat LIVE untuk hemat CPU."
                } else {
                    "Eco Mode mati."
                });
            }
            "diag" => self.diagnostics_open = true,
            "feedchat" => self.feed_tab = FeedTab::Chat,
            "feedgift" => self.feed_tab = FeedTab::Gifts,
            "goody" => self.feed_tab = FeedTab::Goody,
            "soundboard" => self.soundboard_open = true,
            "newscene" => {
                self.state.add_scene();
                self.mark_dirty();
                self.log("Scene baru dibuat (Preview).");
            }
            "transition" => self.do_transition(),
            "addsource" => self.add_source_open = true,
            "props" => self.properties_open = true,
            "filters" => self.filters_open = true,
            "remote" => self.remote_open = true,
            "replay" => {
                if self.recorder.is_some() && self.rec_kind == RecKind::ReplayBuffer {
                    self.stop_recording();
                } else {
                    self.start_recording(RecKind::ReplayBuffer);
                }
            }
            "clip" => self.save_replay_clip(),
            "vcam" => {
                self.vcam = extras::virtual_cam_status();
                self.log(format!("Virtual camera: {}", self.vcam.detail));
            }
            "update" => self.check_update(),
            "tutorial" => self.tutorial_open = true,
            "about" => {
                self.settings_open = true;
                self.settings_tab = 8;
            }
            "devices" => {
                self.devices_open = true;
                self.refresh_devices();
            }
            "audiosettings" => {
                self.settings_open = true;
                self.settings_tab = 3;
            }
            "addchatbox" => {
                let sid = self.state.preview_scene_id;
                self.state.add_source(sid, SourceKind::Chatbox);
                self.mark_dirty();
                self.log("Chatbox ditambahkan ke scene Preview.");
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ canvas

    fn dual_canvas_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Dual Canvas").strong().color(TEXT));
            let land = !self.active_portrait;
            if ui
                .add(
                    egui::Button::new("Landscape (16:9)")
                        .fill(if land { SELECTED } else { CARD })
                        .stroke(Stroke::new(1.0_f32, BORDER)),
                )
                .clicked()
            {
                self.active_portrait = false;
            }
            if ui
                .add(
                    egui::Button::new("Portrait (9:16)")
                        .fill(if !land { SELECTED } else { CARD })
                        .stroke(Stroke::new(1.0_f32, BORDER)),
                )
                .clicked()
            {
                self.active_portrait = true;
            }
            if small_btn(ui, self.tr("Focus editor", "Focus editor")) {
                self.focus_editor = !self.focus_editor;
            }
            if small_btn(ui, "Copy Layout: Landscape -> Portrait") {
                let sid = self.state.preview_scene_id;
                if let Some(scene) = self.state.scene_mut(sid) {
                    for s in &mut scene.sources {
                        s.px = s.x;
                        s.py = s.y;
                        s.pw = s.w;
                        s.ph = s.h;
                    }
                    self.mark_dirty();
                    self.log("Layout landscape disalin ke portrait untuk scene Preview.");
                }
            }
            if self.state.studio_mode {
                ui.separator();
                ui.label(RichText::new("Mode Studio").color(AMBER).strong());
                if fill_btn(ui, "Transition", PRIMARY) {
                    self.do_transition();
                }
                egui::ComboBox::from_id_salt("transition-kind")
                    .selected_text(self.state.transition_kind.clone())
                    .show_ui(ui, |ui| {
                        for k in ["Cut", "Fade", "Slide"] {
                            if ui
                                .selectable_value(&mut self.state.transition_kind, k.to_string(), k)
                                .clicked()
                            {
                                self.mark_dirty();
                            }
                        }
                    });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(self.tr(
                        "TikTok belum terhubung (MediaSDK tidak dibundel)",
                        "TikTok not connected (MediaSDK not bundled)",
                    ))
                    .size(11.5)
                    .color(AMBER),
                );
            });
        });
    }

    fn canvas_area(&mut self, ui: &mut egui::Ui) {
        let avail = ui.available_rect_before_wrap();
        // Baris bawah: zoom + source terpilih.
        let bottom_h = 30.0;
        let area = Rect::from_min_max(
            avail.min,
            Pos2::new(avail.max.x, (avail.max.y - bottom_h).max(avail.min.y + 80.0)),
        );
        let eco_paused = self.state.settings.eco_mode && self.live != LiveState::Offline;
        if self.state.studio_mode {
            // Preview kiri, Program kanan (orientasi mengikuti tab aktif).
            let gap = 10.0;
            let w = (area.width() - gap) / 2.0;
            let left = Rect::from_min_size(area.min, Vec2::new(w, area.height()));
            let right = Rect::from_min_size(
                Pos2::new(area.min.x + w + gap, area.min.y),
                Vec2::new(w, area.height()),
            );
            let preview = self.state.preview_scene().cloned();
            let program = self.state.program_scene().cloned();
            self.draw_canvas_slot(
                ui,
                left,
                preview,
                self.tr("Preview", "Preview"),
                self.active_portrait,
                false,
                true,
                eco_paused,
            );
            self.draw_canvas_slot(
                ui,
                right,
                program,
                self.tr("Program", "Program"),
                self.active_portrait,
                true,
                false,
                eco_paused,
            );
        } else if self.focus_editor {
            let program = self.state.program_scene().cloned();
            let label = if self.active_portrait {
                "Portrait (9:16)"
            } else {
                "Landscape (16:9)"
            };
            self.draw_canvas_slot(
                ui,
                area,
                program,
                label,
                self.active_portrait,
                true,
                true,
                eco_paused,
            );
        } else {
            // Dual: Landscape kiri lebar, Portrait kanan sempit.
            let gap = 10.0;
            let label_h = 20.0;
            let h = area.height() - label_h;
            let portrait_w = (h * 9.0 / 16.0).min(area.width() * 0.34);
            let landscape_w = area.width() - portrait_w - gap;
            let left = Rect::from_min_size(area.min, Vec2::new(landscape_w, area.height()));
            let right = Rect::from_min_size(
                Pos2::new(area.min.x + landscape_w + gap, area.min.y),
                Vec2::new(portrait_w, area.height()),
            );
            let program = self.state.program_scene().cloned();
            self.draw_canvas_slot(
                ui,
                left,
                program.clone(),
                "Landscape (16:9)",
                false,
                true,
                !self.active_portrait,
                eco_paused,
            );
            self.draw_canvas_slot(
                ui,
                right,
                program,
                "Portrait (9:16)",
                true,
                true,
                self.active_portrait,
                eco_paused,
            );
        }
        // Baris kontrol bawah kanvas.
        let bottom = Rect::from_min_max(
            Pos2::new(avail.min.x, avail.max.y - bottom_h),
            avail.max,
        );
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bottom));
        child.horizontal(|ui| {
            if small_btn(ui, "−") {
                self.canvas_zoom = (self.canvas_zoom - 0.1).clamp(0.25, 2.0);
            }
            ui.label(format!("{:.0}%", self.canvas_zoom * 100.0));
            if small_btn(ui, "+") {
                self.canvas_zoom = (self.canvas_zoom + 0.1).clamp(0.25, 2.0);
            }
            if small_btn(ui, "Scale to Window") {
                self.canvas_zoom = 1.0;
                self.canvas_pan = Vec2::ZERO;
            }
            if self.canvas_zoom > 1.0 {
                if small_btn(ui, "←") { self.canvas_pan.x += 40.0; }
                if small_btn(ui, "→") { self.canvas_pan.x -= 40.0; }
                if small_btn(ui, "↑") { self.canvas_pan.y += 40.0; }
                if small_btn(ui, "↓") { self.canvas_pan.y -= 40.0; }
            }
            ui.separator();
            let sel_name = self
                .state
                .selected_source(self.state.preview_scene_id)
                .or_else(|| self.state.selected_source(self.state.program_scene_id))
                .map(|s| s.name.clone());
            match sel_name {
                Some(name) => ui.label(
                    RichText::new(format!("{}: {name}", self.tr("Source terpilih", "Selected")))
                        .color(TEXT),
                ),
                None => ui.label(
                    RichText::new(self.tr("Tidak ada source terpilih", "No source selected"))
                        .color(MUTED),
                ),
            };
            if small_btn(ui, "Properties") {
                self.properties_open = true;
            }
            if small_btn(ui, "Filters") {
                self.filters_open = true;
            }
            if small_btn(ui, self.tr("Tambah source", "Add source")) {
                self.add_source_open = true;
            }
        });
        ui.allocate_rect(avail, Sense::hover());
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_canvas_slot(
        &mut self,
        ui: &mut egui::Ui,
        slot: Rect,
        scene: Option<Scene>,
        label: &str,
        portrait: bool,
        is_program: bool,
        interactive: bool,
        eco_paused: bool,
    ) {
        let label_rect = Rect::from_min_size(slot.min, Vec2::new(slot.width(), 18.0));
        let painter = ui.painter().clone();
        let border_color = if is_program { LIVE_RED } else { GREEN };
        painter.text(
            label_rect.min + Vec2::new(2.0, 2.0),
            Align2::LEFT_TOP,
            label,
            FontId::proportional(12.5),
            if interactive { TEXT } else { MUTED },
        );
        if let Some(sc) = &scene {
            painter.text(
                Pos2::new(label_rect.max.x - 2.0, label_rect.min.y + 2.0),
                Align2::RIGHT_TOP,
                truncate(&sc.name, 28),
                FontId::proportional(12.0),
                MUTED,
            );
        }
        let body = Rect::from_min_max(
            Pos2::new(slot.min.x, slot.min.y + 20.0),
            slot.max,
        );
        // Fit aspect di dalam body, terapkan zoom.
        let aspect = if portrait { 9.0 / 16.0 } else { 16.0 / 9.0 };
        let mut w = body.width();
        let mut h = w / aspect;
        if h > body.height() {
            h = body.height();
            w = h * aspect;
        }
        w *= self.canvas_zoom;
        h *= self.canvas_zoom;
        let pan = if self.canvas_zoom > 1.0 { self.canvas_pan } else { Vec2::ZERO };
        let canvas = Rect::from_center_size(body.center() + pan, Vec2::new(w, h));
        let Some(scene) = scene else { return };
        let scene_id = scene.id;
        let drag = draw_canvas(
            ui,
            canvas,
            &scene,
            portrait,
            is_program,
            interactive,
            self.state.selected_source_id,
            &self.capture_textures,
            &self.capture_statuses,
            body,
            CanvasOverlay {
                live: self.live,
                viewers: self.viewers,
                show_viewers: self.state.settings.show_viewer_count,
                watermark: self.state.settings.watermark_text.clone(),
                gift_banner: self
                    .gift_banner
                    .as_ref()
                    .filter(|(_, t)| t.elapsed() < Duration::from_secs(4))
                    .map(|(txt, _)| txt.clone()),
                pause_secs: self.pause_started.map(|t| t.elapsed().as_secs()),
                eco_paused,
                chat_lines: self
                    .feed
                    .iter()
                    .filter(|e| e.kind == FeedKind::Chat)
                    .rev()
                    .take(6)
                    .map(|e| format!("{}: {}", e.user, e.text))
                    .collect(),
                transition_alpha: if self.state.transition_kind == "Fade" {
                    self.transition_started.and_then(|t| {
                        let dur = (self.state.transition_ms.max(1)) as f32 / 1000.0;
                        let p = t.elapsed().as_secs_f32() / dur;
                        if p < 1.0 { Some(1.0 - p) } else { None }
                    })
                } else {
                    None
                },
                transition_slide: if self.state.transition_kind == "Slide" {
                    self.transition_started.and_then(|t| {
                        let dur = (self.state.transition_ms.max(1)) as f32 / 1000.0;
                        let p = t.elapsed().as_secs_f32() / dur;
                        if p < 1.0 { Some(p) } else { None }
                    })
                } else {
                    None
                },
                chat_font_size: self.state.settings.chatbox_font_size,
                time_secs: self.started.elapsed().as_secs_f32(),
            },
        );
        painter.rect_stroke(
            canvas,
            egui::CornerRadius::same(2),
            Stroke::new(if interactive { 1.6 } else { 1.0 }, border_color),
            egui::StrokeKind::Outside,
        );
        if let Some((source_id, delta_norm, clicked, pad)) = drag {
            if clicked {
                self.state.selected_source_id = Some(source_id);
            }
            if let Some(pad) = pad {
                self.play_pad(pad);
            }
            if delta_norm != Vec2::ZERO {
                if let Some(sc) = self.state.scene_mut(scene_id) {
                    if let Some(src) = sc.sources.iter_mut().find(|s| s.id == source_id) {
                        if !src.locked {
                            if portrait && src.pw > 0.0 {
                                src.px = (src.px + delta_norm.x).clamp(-0.2, 1.0);
                                src.py = (src.py + delta_norm.y).clamp(-0.2, 1.0);
                            } else if portrait {
                                // Pertama kali digeser di portrait: materialisasi layout portrait.
                                let (mx, my, mw, mh) = portrait_map(src);
                                src.px = (mx + delta_norm.x).clamp(-0.2, 1.0);
                                src.py = (my + delta_norm.y).clamp(-0.2, 1.0);
                                src.pw = mw;
                                src.ph = mh;
                            } else {
                                src.x = (src.x + delta_norm.x).clamp(-0.2, 1.0);
                                src.y = (src.y + delta_norm.y).clamp(-0.2, 1.0);
                            }
                            self.mark_dirty();
                        }
                    }
                }
            }
        }
        // Kanvas kosong: tombol tambah source cepat.
        if scene.sources.is_empty() && interactive {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(canvas.shrink(16.0)));
            child.vertical_centered(|ui| {
                ui.add_space(canvas.height() * 0.30);
                ui.label(
                    RichText::new(self.tr("Tambah source", "Add a source"))
                        .size(16.0)
                        .color(MUTED),
                );
                ui.horizontal_wrapped(|ui| {
                    for kind in [
                        SourceKind::DisplayCapture,
                        SourceKind::WindowCapture,
                        SourceKind::GameCapture,
                        SourceKind::Camera,
                        SourceKind::Browser,
                        SourceKind::Text,
                    ] {
                        if small_btn(ui, kind.label()) {
                            self.state.add_source(scene_id, kind);
                            self.mark_dirty();
                        }
                    }
                });
            });
        }
    }
}

struct CanvasOverlay {
    live: LiveState,
    viewers: u32,
    show_viewers: bool,
    watermark: String,
    gift_banner: Option<String>,
    pause_secs: Option<u64>,
    eco_paused: bool,
    chat_lines: Vec<String>,
    transition_alpha: Option<f32>,
    transition_slide: Option<f32>,
    chat_font_size: f32,
    time_secs: f32,
}

fn portrait_map(src: &Source) -> (f32, f32, f32, f32) {
    if src.pw > 0.0 {
        return (src.px, src.py, src.pw, src.ph);
    }
    // Pemetaan crop-tengah landscape -> portrait.
    let scale = 1.15;
    let cx = src.x + src.w / 2.0;
    let w = (src.w * scale).min(1.0);
    let x = (0.5 + (cx - 0.5) * scale - w / 2.0).clamp(0.0, (1.0 - w).max(0.0));
    (x, src.y, w, src.h)
}

/// Gambar satu kanvas; mengembalikan (source_id, delta ternormalisasi, clicked)
/// untuk interaksi drag/klik bila interactive.
fn draw_canvas(
    ui: &mut egui::Ui,
    canvas: Rect,
    scene: &Scene,
    portrait: bool,
    is_program: bool,
    interactive: bool,
    selected: Option<u64>,
    textures: &HashMap<u64, (u64, egui::TextureHandle)>,
    statuses: &HashMap<u64, capture::CaptureStatus>,
    clip: Rect,
    ov: CanvasOverlay,
) -> Option<(u64, Vec2, bool, Option<usize>)> {
    let mut painter = ui.painter_at(canvas);
    painter.set_clip_rect(clip.intersect(canvas));
    painter.rect_filled(canvas, egui::CornerRadius::same(2), CANVAS_BG);
    // Gradasi halus + grid.
    let bands = 24;
    for i in 0..bands {
        let f = i as f32 / bands as f32;
        let y0 = canvas.min.y + canvas.height() * f;
        let y1 = canvas.min.y + canvas.height() * (i + 1) as f32 / bands as f32;
        let c = Color32::from_rgb(
            (5.0 + f * 8.0) as u8,
            (7.0 + f * 10.0) as u8,
            (14.0 + f * 20.0) as u8,
        );
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(canvas.min.x, y0), Pos2::new(canvas.max.x, y1)),
            egui::CornerRadius::ZERO,
            c,
        );
    }
    let grid = Color32::from_rgba_unmultiplied(0x26, 0x2D, 0x3E, 90);
    for i in 1..4 {
        let x = canvas.min.x + canvas.width() * i as f32 / 4.0;
        painter.line_segment(
            [Pos2::new(x, canvas.min.y), Pos2::new(x, canvas.max.y)],
            Stroke::new(0.6_f32, grid),
        );
        let y = canvas.min.y + canvas.height() * i as f32 / 4.0;
        painter.line_segment(
            [Pos2::new(canvas.min.x, y), Pos2::new(canvas.max.x, y)],
            Stroke::new(0.6_f32, grid),
        );
    }
    // Safe area.
    painter.rect_stroke(
        canvas.shrink(canvas.width().min(canvas.height()) * 0.04),
        egui::CornerRadius::same(2),
        Stroke::new(0.7_f32, Color32::from_rgba_unmultiplied(0x8B, 0x97, 0xAC, 70)),
        egui::StrokeKind::Inside,
    );

    let mut result: Option<(u64, Vec2, bool, Option<usize>)> = None;
    for src in scene.sources.iter().filter(|s| s.visible) {
        let (nx, ny, nw, nh) = if portrait {
            portrait_map(src)
        } else {
            (src.x, src.y, src.w, src.h)
        };
        let slide_dx = if is_program {
            ov.transition_slide.map(|p| (1.0 - p) * canvas.width()).unwrap_or(0.0)
        } else {
            0.0
        };
        let rect = Rect::from_min_size(
            Pos2::new(
                canvas.min.x + nx * canvas.width() + slide_dx,
                canvas.min.y + ny * canvas.height(),
            ),
            Vec2::new(nw * canvas.width(), nh * canvas.height()),
        );
        let alpha = (src.opacity.clamp(0.0, 1.0) * 255.0) as u8;
        let bright = 1.0 + src.filter_brightness.clamp(-0.5, 0.5);
        let base = Color32::from_rgba_unmultiplied(
            (src.color[0] as f32 * bright).min(255.0) as u8,
            (src.color[1] as f32 * bright).min(255.0) as u8,
            (src.color[2] as f32 * bright).min(255.0) as u8,
            alpha,
        );
        let capture_status = statuses.get(&src.id);
        let fill = if (capture::is_capture_kind(src.kind) || src.kind == SourceKind::Image) && !textures.contains_key(&src.id) {
            Color32::from_rgba_unmultiplied(18, 22, 30, alpha)
        } else { base };
        painter.rect_filled(rect, egui::CornerRadius::same(4), fill);
        if let Some((_, tex)) = textures.get(&src.id) {
            painter.image(
                tex.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::from_rgba_unmultiplied(
                    (255.0 * bright).min(255.0) as u8,
                    (255.0 * bright).min(255.0) as u8,
                    (255.0 * bright).min(255.0) as u8,
                    alpha,
                ),
            );
        } else if capture::is_capture_kind(src.kind) || src.kind == SourceKind::Image {
            let msg = capture_status.map(|st| st.label()).unwrap_or_else(|| "Memulai capture…".into());
            let max_chars = ((rect.width() / 7.0) as usize).clamp(18, 72);
            let mut lines: Vec<String> = Vec::new();
            let mut line = String::new();
            for word in msg.split_whitespace() {
                if line.chars().count() + word.chars().count() + 1 > max_chars && !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                    if lines.len() >= 5 { break; }
                }
                if !line.is_empty() { line.push(' '); }
                line.push_str(word);
            }
            if lines.len() < 6 && !line.is_empty() { lines.push(line); }
            let start_y = rect.center().y - (lines.len() as f32 * 16.0) / 2.0;
            for (i, text) in lines.iter().enumerate() {
                painter.text(Pos2::new(rect.center().x, start_y + i as f32 * 16.0), Align2::CENTER_CENTER, text, FontId::proportional(12.5), if capture_status.is_some_and(|st| st.is_error()) { AMBER } else { MUTED });
            }
        } else {
            draw_source_glyph(&painter, rect, src, &ov);
        }
        // Badge + nama.
        let badge = src.kind.badge();
        let badge_rect = Rect::from_min_size(rect.min + Vec2::new(4.0, 4.0), Vec2::new(44.0, 15.0));
        painter.rect_filled(
            badge_rect,
            egui::CornerRadius::same(3),
            Color32::from_rgba_unmultiplied(0, 0, 0, 150),
        );
        painter.text(
            badge_rect.center(),
            Align2::CENTER_CENTER,
            badge,
            FontId::proportional(9.5),
            TEXT,
        );
        if src.kind != SourceKind::Text && rect.height() > 34.0 {
            painter.text(
                Pos2::new(rect.min.x + 6.0, rect.max.y - 5.0),
                Align2::LEFT_BOTTOM,
                truncate(&src.name, 30),
                FontId::proportional(11.5),
                TEXT,
            );
        }
        if src.locked {
            painter.text(
                Pos2::new(rect.max.x - 6.0, rect.min.y + 5.0),
                Align2::RIGHT_TOP,
                "LOCK",
                FontId::proportional(9.5),
                LIVE_RED,
            );
        }
        let is_sel = selected == Some(src.id);
        painter.rect_stroke(
            rect,
            egui::CornerRadius::same(4),
            Stroke::new(
                if is_sel { 2.0 } else { 0.8 },
                if is_sel {
                    if src.locked { LIVE_RED } else { PRIMARY }
                } else {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 60)
                },
            ),
            egui::StrokeKind::Inside,
        );
        if interactive {
            let resp = ui.interact(
                rect,
                egui::Id::new(("adilive-src", scene.id, src.id, portrait)),
                Sense::click_and_drag(),
            );
            if resp.clicked() || resp.dragged() {
                let delta = if resp.dragged() {
                    Vec2::new(
                        resp.drag_delta().x / canvas.width().max(1.0),
                        resp.drag_delta().y / canvas.height().max(1.0),
                    )
                } else {
                    Vec2::ZERO
                };
                let pad = if src.kind == SourceKind::Soundboard && resp.clicked() {
                    resp.interact_pointer_pos().and_then(|pos| {
                        let cols = 3;
                        let rows = 2;
                        let pad_w = (rect.width() - 24.0) / cols as f32;
                        let pad_h = (rect.height() - 40.0) / rows as f32;
                        let mut found = None;
                        for i in 0..6 {
                            let x = rect.min.x + 8.0 + (i % cols) as f32 * (pad_w + 4.0);
                            let y = rect.min.y + 26.0 + (i / cols) as f32 * (pad_h + 4.0);
                            if Rect::from_min_size(Pos2::new(x, y), Vec2::new(pad_w, pad_h)).contains(pos) {
                                found = Some(i);
                            }
                        }
                        found
                    })
                } else {
                    None
                };
                result = Some((src.id, delta, resp.clicked(), pad));
            }
        }
    }

    if ov.eco_paused && is_program {
        painter.rect_filled(
            canvas,
            egui::CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(3, 3, 4, 215),
        );
        painter.text(
            canvas.center() - Vec2::new(0.0, 14.0),
            Align2::CENTER_CENTER,
            "Eco Mode",
            FontId::proportional(26.0),
            GREEN,
        );
        painter.text(
            canvas.center() + Vec2::new(0.0, 16.0),
            Align2::CENTER_CENTER,
            "Preview dijeda untuk hemat CPU — LIVE tetap jalan",
            FontId::proportional(13.0),
            MUTED,
        );
    }

    if is_program && ov.live != LiveState::Offline {
        let badge = Rect::from_min_size(canvas.min + Vec2::new(10.0, 10.0), Vec2::new(58.0, 22.0));
        painter.rect_filled(badge, egui::CornerRadius::same(4), LIVE_RED);
        painter.text(
            badge.center(),
            Align2::CENTER_CENTER,
            "• LIVE",
            FontId::proportional(12.5),
            Color32::WHITE,
        );
        if ov.show_viewers {
            painter.text(
                Pos2::new(badge.max.x + 8.0, badge.center().y),
                Align2::LEFT_CENTER,
                format!("{} penonton (lokal)", ov.viewers),
                FontId::proportional(12.0),
                TEXT,
            );
        }
    }
    if is_program && ov.live == LiveState::Paused {
        painter.rect_filled(
            canvas,
            egui::CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(3, 3, 4, 205),
        );
        painter.text(
            canvas.center() - Vec2::new(0.0, 26.0),
            Align2::CENTER_CENTER,
            "LIVE SEDANG DIJEDA",
            FontId::proportional(if portrait { 24.0 } else { 34.0 }),
            TEXT,
        );
        painter.text(
            canvas.center() + Vec2::new(0.0, 8.0),
            Align2::CENTER_CENTER,
            "Sebentar ya, host lagi jeda. Jangan ke mana-mana!",
            FontId::proportional(14.0),
            MUTED,
        );
        if let Some(secs) = ov.pause_secs {
            painter.text(
                canvas.center() + Vec2::new(0.0, 34.0),
                Align2::CENTER_CENTER,
                format!("Jeda {}", fmt_duration(secs)),
                FontId::proportional(13.0),
                AMBER,
            );
        }
    }
    if is_program {
        if let Some(banner) = &ov.gift_banner {
            let w = (banner.chars().count() as f32 * 7.5 + 28.0).min(canvas.width() - 20.0);
            let rect = Rect::from_center_size(
                Pos2::new(canvas.center().x, canvas.max.y - 34.0),
                Vec2::new(w, 30.0),
            );
            painter.rect_filled(
                rect,
                egui::CornerRadius::same(15),
                Color32::from_rgba_unmultiplied(0x5D, 0x1C, 0x23, 230),
            );
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                truncate(banner, 52),
                FontId::proportional(13.0),
                TEXT,
            );
        }
        if !ov.watermark.trim().is_empty() {
            painter.text(
                canvas.max - Vec2::new(10.0, 8.0),
                Align2::RIGHT_BOTTOM,
                &ov.watermark,
                FontId::proportional(12.0),
                Color32::from_rgba_unmultiplied(255, 255, 255, 140),
            );
        }
        if let Some(alpha) = ov.transition_alpha {
            painter.rect_filled(
                canvas,
                egui::CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(0, 0, 0, (alpha.clamp(0.0, 1.0) * 220.0) as u8),
            );
        }
    }
    result
}

fn draw_source_glyph(painter: &egui::Painter, rect: Rect, src: &Source, ov: &CanvasOverlay) {
    let c = rect.center();
    let dim = Color32::from_rgba_unmultiplied(255, 255, 255, 170);
    match src.kind {
        SourceKind::Camera | SourceKind::PhoneCast => {
            let r = (rect.height() * 0.20).min(rect.width() * 0.20).max(8.0);
            painter.circle_filled(Pos2::new(c.x, c.y - r * 0.7), r, dim);
            painter.circle_filled(Pos2::new(c.x, c.y + r * 1.5), r * 1.7, dim);
            if src.kind == SourceKind::PhoneCast {
                painter.rect_stroke(
                    rect.shrink(rect.width() * 0.18),
                    egui::CornerRadius::same(10),
                    Stroke::new(2.0_f32, dim),
                    egui::StrokeKind::Inside,
                );
                painter.text(
                    Pos2::new(c.x, rect.max.y - 22.0),
                    Align2::CENTER_BOTTOM,
                    "Phone Cast belum terhubung",
                    FontId::proportional(11.0),
                    TEXT,
                );
            }
        }
        SourceKind::GameCapture => {
            let r = rect.height().min(rect.width()) * 0.16;
            painter.circle_stroke(c, r, Stroke::new(1.6_f32, dim));
            painter.line_segment(
                [Pos2::new(c.x - r * 1.6, c.y), Pos2::new(c.x + r * 1.6, c.y)],
                Stroke::new(1.2_f32, dim),
            );
            painter.line_segment(
                [Pos2::new(c.x, c.y - r * 1.6), Pos2::new(c.x, c.y + r * 1.6)],
                Stroke::new(1.2_f32, dim),
            );
        }
        SourceKind::WindowCapture | SourceKind::DisplayCapture | SourceKind::Browser => {
            let bar = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 20.0));
            painter.rect_filled(
                bar,
                egui::CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(0, 0, 0, 120),
            );
            for i in 0..3 {
                painter.circle_filled(
                    Pos2::new(rect.min.x + 34.0 + i as f32 * 14.0, rect.min.y + 10.0),
                    4.0,
                    [LIVE_RED, AMBER, GREEN][i],
                );
            }
            let label = if src.kind == SourceKind::Browser {
                truncate(&src.url, 44)
            } else {
                truncate(&src.device, 44)
            };
            painter.text(
                Pos2::new(rect.min.x + 82.0, rect.min.y + 10.0),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(11.0),
                TEXT,
            );
        }
        SourceKind::Text => {
            let size = (src.font_size * rect.height() / 140.0).clamp(11.0, 38.0);
            let mut text = src.text.clone();
            if src.scrolling_text && !text.is_empty() {
                let shift = (ov.time_secs * 4.0) as usize % text.chars().count().max(1);
                let chars: Vec<char> = text.chars().collect();
                text = chars[shift..]
                    .iter()
                    .chain(chars[..shift].iter())
                    .collect();
            }
            painter.text(
                c,
                Align2::CENTER_CENTER,
                truncate(&text, 60),
                FontId::proportional(size),
                TEXT,
            );
        }
        SourceKind::Image => {
            let base = rect.max.y - rect.height() * 0.18;
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(rect.min.x + rect.width() * 0.12, base),
                    Pos2::new(rect.min.x + rect.width() * 0.42, rect.min.y + rect.height() * 0.30),
                    Pos2::new(rect.min.x + rect.width() * 0.62, base),
                ],
                dim,
                Stroke::NONE,
            ));
            painter.circle_filled(
                Pos2::new(rect.min.x + rect.width() * 0.78, rect.min.y + rect.height() * 0.28),
                rect.height() * 0.09,
                AMBER,
            );
            if !src.path.is_empty() {
                painter.text(
                    Pos2::new(c.x, rect.max.y - 20.0),
                    Align2::CENTER_BOTTOM,
                    truncate(&src.path, 34),
                    FontId::proportional(10.5),
                    TEXT,
                );
            }
        }
        SourceKind::Chatbox => {
            if !src.text.trim().is_empty() {
                painter.text(
                    Pos2::new(rect.min.x + 8.0, rect.min.y + 8.0),
                    Align2::LEFT_TOP,
                    truncate(&src.text, 32),
                    FontId::proportional((src.font_size * 0.55).clamp(10.0, 22.0)),
                    TEXT,
                );
            }
            let font = ov.chat_font_size.clamp(9.0, 30.0);
            let mut y = rect.min.y + 26.0;
            for line in ov.chat_lines.iter().rev() {
                if y > rect.max.y - 14.0 {
                    break;
                }
                painter.text(
                    Pos2::new(rect.min.x + 8.0, y),
                    Align2::LEFT_TOP,
                    truncate(line, ((rect.width() / (font * 0.55)) as usize).clamp(8, 48)),
                    FontId::proportional(font),
                    TEXT,
                );
                y += font + 5.0;
            }
            if ov.chat_lines.is_empty() {
                painter.text(
                    c,
                    Align2::CENTER_CENTER,
                    truncate("Chat akan tampil di sini", ((rect.width() / 6.5) as usize).clamp(8, 30)).as_str(),
                    FontId::proportional(12.0),
                    MUTED,
                );
            }
        }
        SourceKind::Soundboard => {
            let cols = 3;
            let rows = 2;
            let pad_w = (rect.width() - 24.0) / cols as f32;
            let pad_h = (rect.height() - 40.0) / rows as f32;
            let colors = [PRIMARY, LIVE_RED, GREEN, AMBER, Color32::from_rgb(0x7C, 0x3A, 0xED), Color32::from_rgb(0x0E, 0xA5, 0xB7)];
            for i in 0..6 {
                let x = rect.min.x + 8.0 + (i % cols) as f32 * (pad_w + 4.0);
                let y = rect.min.y + 26.0 + (i / cols) as f32 * (pad_h + 4.0);
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(x, y), Vec2::new(pad_w, pad_h)),
                    egui::CornerRadius::same(5),
                    colors[i],
                );
            }
        }
        SourceKind::CaptureCard => {
            painter.text(
                c,
                Align2::CENTER_CENTER,
                format!("HDMI · {}", truncate(&src.device, 30)),
                FontId::proportional(14.0),
                TEXT,
            );
        }
        SourceKind::Color => {}
    }
}

impl AdiLiveApp {
    // --------------------------------------------------------- live feed

    fn live_feed_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            section_title(ui, "Live Feed");
            if self.live != LiveState::Offline {
                ui.label(
                    RichText::new(format!(
                        "• {}",
                        fmt_duration(self.live_elapsed().as_secs())
                    ))
                    .color(LIVE_RED)
                    .strong()
                    .size(12.0),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if small_btn(ui, "Pengaturan") {
                    self.settings_open = true;
                    self.settings_tab = 0;
                }
                if small_btn(ui, "Goody") {
                    self.feed_tab = FeedTab::Goody;
                }
            });
        });
        // Counter bisa diklik mengganti isi kolom (in-panel).
        ui.horizontal(|ui| {
            let counters = [
                (FeedTab::Viewers, format!("Penonton {}", self.viewers)),
                (FeedTab::Chat, format!("Like {}", self.likes)),
                (FeedTab::Gifts, format!("Koin {}", self.session_coins)),
                (FeedTab::Goody, "Goody".to_string()),
            ];
            for (tab, label) in counters {
                if ui
                    .add(
                        egui::Button::new(RichText::new(label).size(12.5).color(TEXT))
                            .fill(if self.feed_tab == tab { SELECTED } else { CARD })
                            .stroke(Stroke::new(1.0_f32, BORDER)),
                    )
                    .clicked()
                {
                    self.feed_tab = tab;
                }
            }
        });
        ui.label(
            RichText::new(self.tr(
                "Feed lokal (simulasi) — belum dari TikTok",
                "Local feed (simulated) — not from TikTok yet",
            ))
            .size(11.0)
            .color(AMBER),
        );
        // Pin comment lokal berlatar amber.
        if !self.state.pinned_text.trim().is_empty() {
            egui::Frame::default()
                .fill(Color32::from_rgb(0x3A, 0x2A, 0x08))
                .stroke(Stroke::new(1.0_f32, AMBER))
                .inner_margin(egui::Margin::same(6))
                .corner_radius(egui::CornerRadius::same(5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Pin: {}", self.state.pinned_text))
                                .size(12.0)
                                .color(TEXT),
                        );
                        if small_btn(ui, "Lepas") {
                            self.state.pinned_text.clear();
                            for e in &mut self.feed {
                                e.pinned = false;
                            }
                            self.mark_dirty();
                        }
                    });
                });
        }
        let input_h = 64.0;
        let list_h = (ui.available_height() - input_h).max(80.0);
        let feed_top = ui.cursor().min.y;
        egui::ScrollArea::vertical()
            .id_salt("live-feed-scroll")
            .max_height(list_h)
            .stick_to_bottom(true)
            .show(ui, |ui| match self.feed_tab {
                FeedTab::Chat | FeedTab::Gifts => {
                    let mut pin_id: Option<u64> = None;
                    for entry in &self.feed {
                        if self.feed_tab == FeedTab::Gifts && entry.kind != FeedKind::Gift {
                            continue;
                        }
                        ui.horizontal_wrapped(|ui| {
                            let (tag, color) = match entry.kind {
                                FeedKind::Chat => ("", TEXT),
                                FeedKind::Gift => ("[Gift] ", AMBER),
                                FeedKind::Follow => ("+ ", GREEN),
                                FeedKind::Share => ("↗ ", PRIMARY),
                                FeedKind::Join => ("→ ", MUTED),
                                FeedKind::System => ("• ", AMBER),
                            };
                            let body = if entry.kind == FeedKind::Gift {
                                format!(
                                    "{tag}{} mengirim {} ({} koin)",
                                    entry.user, entry.gift_name, entry.coins
                                )
                            } else if entry.text.is_empty() {
                                format!("{tag}{}", entry.user)
                            } else {
                                format!("{tag}{}: {}", entry.user, entry.text)
                            };
                            ui.label(RichText::new(body).size(12.5).color(color));
                            if entry.kind == FeedKind::Chat && small_btn(ui, "Pin") {
                                pin_id = Some(entry.id);
                            }
                        });
                    }
                    if self.feed.is_empty() {
                        ui.label(
                            RichText::new(
                                "Komentar, follow, gift, dan share akan tampil di sini.",
                            )
                            .color(MUTED),
                        );
                    }
                    if let Some(id) = pin_id {
                        for e in &mut self.feed {
                            e.pinned = e.id == id;
                            if e.pinned {
                                self.state.pinned_text =
                                    format!("{}: {}", e.user, e.text);
                            }
                        }
                        self.mark_dirty();
                        self.log("Komentar dipin (lokal).");
                    }
                }
                FeedTab::Viewers => {
                    ui.label(
                        RichText::new(format!(
                            "Penonton terdeteksi lokal (maks tampil 20): {}",
                            self.known_viewers.len()
                        ))
                        .size(12.0)
                        .color(MUTED),
                    );
                    let mut copy_name: Option<String> = None;
                    for name in self.known_viewers.iter().take(20) {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(name).size(12.5).color(TEXT));
                            if small_btn(ui, "Salin") {
                                copy_name = Some(name.clone());
                            }
                        });
                    }
                    if let Some(name) = copy_name {
                        ui.ctx().copy_text(name.clone());
                        self.log(format!("Nama penonton disalin: {name}"));
                    }
                    if self.known_viewers.is_empty() {
                        ui.label(RichText::new("Belum ada penonton (LIVE lokal belum jalan).").color(MUTED));
                    }
                }
                FeedTab::Goody => self.goody_panel(ui),
            });
        let used = ui.cursor().min.y - feed_top;
        if used < list_h {
            ui.add_space(list_h - used);
        }
        ui.separator();
        ui.horizontal(|ui| {
            let hint = self.tr("Tulis komentar sebagai host…", "Comment as host…");
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.chat_input)
                    .hint_text(hint)
                    .desired_width(ui.available_width() - 64.0),
            );
            let send = fill_btn(ui, "Send", PRIMARY)
                || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
            if send && !self.chat_input.trim().is_empty() {
                let text = self.chat_input.trim().to_string();
                self.chat_input.clear();
                let host = if self.state.settings.tiktok_username.trim().is_empty() {
                    "Host".to_string()
                } else {
                    self.state.settings.tiktok_username.clone()
                };
                // Peserta Goody: host tidak ikut undian sendiri.
                self.add_feed(FeedKind::Chat, &host, &text, "", 0);
            }
        });
        ui.horizontal_wrapped(|ui| {
            if small_btn(ui, "Tes gift Rose (lokal)") {
                self.add_feed(FeedKind::Gift, "penonton_lokal", "", "Rose", 1);
            }
            if small_btn(ui, "Tes gift Perfume (lokal)") {
                self.add_feed(FeedKind::Gift, "penonton_lokal", "", "Perfume", 20);
            }
            let mut sim = self.state.settings.sim_feed_enabled;
            if ui.checkbox(&mut sim, "Simulasi feed").changed() {
                self.state.settings.sim_feed_enabled = sim;
                self.mark_dirty();
            }
            if small_btn(ui, "Bersihkan") {
                self.feed.clear();
                self.log("Feed lokal dibersihkan.");
            }
        });
    }

    fn goody_panel(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Goody Bag (lokal)");
        ui.label(
            RichText::new(format!(
                "Saldo poin lokal: {} · undian dari peserta chat lokal, tanpa API TikTok",
                self.state.coin_balance
            ))
            .size(11.5)
            .color(MUTED),
        );
        if small_btn(ui, "Tambah 100 poin lokal") {
            self.state.coin_balance = self.state.coin_balance.saturating_add(100);
            self.mark_dirty();
            self.log("100 poin lokal ditambahkan (poin ini hanya di AdiLive, bukan koin TikTok).");
        }
        if self.goody.active {
            let elapsed = self.goody_started.map(|t| t.elapsed().as_secs()).unwrap_or(0);
            let remain = (self.goody.duration_secs as u64).saturating_sub(elapsed);
            ui.label(
                RichText::new(format!(
                    "Aktif: {} poin · {} pemenang · peserta {} · sisa {}",
                    self.goody.coins,
                    self.goody.winners_count,
                    self.goody.entries.len(),
                    fmt_duration(remain)
                ))
                .color(GREEN),
            );
            ui.horizontal_wrapped(|ui| {
                if fill_btn(ui, "Undi Pemenang", PRIMARY) {
                    self.draw_goody();
                }
                if small_btn(ui, "Batalkan (refund)") {
                    self.state.coin_balance += self.goody.coins;
                    self.goody.active = false;
                    self.mark_dirty();
                    self.log("Goody Bag dibatalkan, poin lokal dikembalikan.");
                }
            });
            for e in self.goody.entries.iter().take(20) {
                ui.label(RichText::new(format!("• {e}")).size(12.0).color(TEXT));
            }
        } else {
            ui.horizontal(|ui| {
                ui.label("Poin");
                ui.add(egui::DragValue::new(&mut self.goody_coins_input).range(1..=100000));
                ui.label("Pemenang");
                ui.add(egui::DragValue::new(&mut self.goody_winners_input).range(1..=50));
                ui.label("Menit");
                ui.add(egui::DragValue::new(&mut self.goody_minutes_input).range(1..=60));
            });
            if fill_btn(ui, "Buat Goody Bag", PRIMARY) {
                self.create_goody();
            }
            if !self.goody.winners.is_empty() {
                egui::Frame::default()
                    .fill(Color32::from_rgb(0x0C, 0x2B, 0x1A))
                    .stroke(Stroke::new(1.0_f32, GREEN))
                    .inner_margin(egui::Margin::same(6))
                    .corner_radius(egui::CornerRadius::same(5))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!(
                                "Pemenang: {} ({} poin/orang)",
                                self.goody.winners.join(", "),
                                self.goody.coins_per_winner()
                            ))
                            .color(TEXT),
                        );
                        if small_btn(ui, "Salin Nama") {
                            ui.ctx().copy_text(self.goody.winners.join(", "));
                            self.log("Nama pemenang Goody Bag disalin.");
                        }
                    });
            }
        }
        if !self.state.goody_history.is_empty() {
            ui.separator();
            ui.label(RichText::new("Riwayat").size(12.0).color(MUTED));
            for h in self.state.goody_history.iter().rev().take(5) {
                ui.label(RichText::new(h).size(11.5).color(MUTED));
            }
        }
    }

    // -------------------------------------------------------------- dock

    fn dock(&mut self, ui: &mut egui::Ui) {
        let total_w = ui.available_width();
        let scenes_w = (total_w * 0.17).clamp(170.0, 250.0);
        let sources_w = (total_w * 0.24).clamp(220.0, 340.0);
        let controls_w = (total_w * 0.20).clamp(200.0, 300.0);
        let mixer_w = (total_w - scenes_w - sources_w - controls_w - 24.0).max(240.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(scenes_w, ui.available_height()),
                egui::Layout::top_down(egui::Align::Min),
                |ui| panel_frame().show(ui, |ui| self.scenes_dock(ui)),
            );
            ui.allocate_ui_with_layout(
                Vec2::new(sources_w, ui.available_height()),
                egui::Layout::top_down(egui::Align::Min),
                |ui| panel_frame().show(ui, |ui| self.sources_dock(ui)),
            );
            ui.allocate_ui_with_layout(
                Vec2::new(mixer_w, ui.available_height()),
                egui::Layout::top_down(egui::Align::Min),
                |ui| panel_frame().show(ui, |ui| self.mixer_dock(ui)),
            );
            ui.allocate_ui_with_layout(
                Vec2::new(controls_w, ui.available_height()),
                egui::Layout::top_down(egui::Align::Min),
                |ui| panel_frame().show(ui, |ui| self.controls_dock(ui)),
            );
        });
    }

    fn scenes_dock(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Scenes");
        ui.horizontal(|ui| {
            if ui
                .add(
                    egui::Button::new("16:9")
                        .fill(if !self.active_portrait { SELECTED } else { CARD })
                        .stroke(Stroke::new(1.0_f32, BORDER)),
                )
                .clicked()
            {
                self.active_portrait = false;
            }
            if ui
                .add(
                    egui::Button::new("9:16")
                        .fill(if self.active_portrait { SELECTED } else { CARD })
                        .stroke(Stroke::new(1.0_f32, BORDER)),
                )
                .clicked()
            {
                self.active_portrait = true;
            }
            let mut dual = !self.state.studio_mode && !self.focus_editor;
            if ui.checkbox(&mut dual, "Dual Canvas").changed() {
                if dual {
                    self.state.studio_mode = false;
                    self.focus_editor = false;
                } else {
                    self.focus_editor = true;
                }
                self.mark_dirty();
            }
        });
        let list_h = (ui.available_height() - 34.0).max(40.0);
        egui::ScrollArea::vertical()
            .id_salt("scenes-scroll")
            .max_height(list_h)
            .show(ui, |ui| {
                let scenes: Vec<(u64, String)> = self
                    .state
                    .scenes
                    .iter()
                    .map(|s| (s.id, s.name.clone()))
                    .collect();
                for (id, name) in scenes {
                    let is_preview = id == self.state.preview_scene_id;
                    let is_program = id == self.state.program_scene_id;
                    ui.horizontal(|ui| {
                        let tag = if is_program {
                            "• "
                        } else if is_preview {
                            "◑ "
                        } else {
                            "  "
                        };
                        let resp = ui.add(
                            egui::Button::new(
                                RichText::new(format!("{tag}{}", truncate(&name, 24)))
                                    .size(12.5)
                                    .color(TEXT),
                            )
                            .fill(if is_preview { SELECTED } else { PANEL })
                            .stroke(Stroke::new(
                                1.0,
                                if is_program { LIVE_RED } else { BORDER },
                            )),
                        );
                        if resp.clicked() {
                            self.state.preview_scene_id = id;
                            if !self.state.studio_mode {
                                self.state.program_scene_id = id;
                            }
                            self.mark_dirty();
                        }
                        if resp.double_clicked() {
                            self.state.program_scene_id = id;
                            self.mark_dirty();
                            self.log(format!("Scene \"{name}\" langsung ke Program."));
                        }
                    });
                }
            });
        // Rename inline untuk scene Preview.
        if let Some(editing) = self.renaming_scene {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.scene_rename)
                        .desired_width(ui.available_width() - 92.0),
                );
                if small_btn(ui, "OK") {
                    let new_name = self.scene_rename.trim().to_string();
                    if !new_name.is_empty() {
                        if let Some(sc) = self.state.scene_mut(editing) {
                            sc.name = new_name;
                        }
                        self.mark_dirty();
                    }
                    self.renaming_scene = None;
                }
                if small_btn(ui, "Batal") {
                    self.renaming_scene = None;
                }
            });
        }
        ui.horizontal(|ui| {
            if small_btn(ui, "+") {
                self.state.add_scene();
                self.mark_dirty();
            }
            if small_btn(ui, "Hapus") {
                let id = self.state.preview_scene_id;
                if self.state.delete_scene(id) {
                    self.mark_dirty();
                    self.log("Scene dihapus.");
                } else {
                    self.log("Scene terakhir tidak bisa dihapus.");
                }
            }
            if small_btn(ui, "Naik") {
                let id = self.state.preview_scene_id;
                if self.state.move_scene(id, -1) {
                    self.mark_dirty();
                }
            }
            if small_btn(ui, "Turun") {
                let id = self.state.preview_scene_id;
                if self.state.move_scene(id, 1) {
                    self.mark_dirty();
                }
            }
            if small_btn(ui, "Edit") {
                self.renaming_scene = Some(self.state.preview_scene_id);
                self.scene_rename = self
                    .state
                    .preview_scene()
                    .map(|s| s.name.clone())
                    .unwrap_or_default();
            }
            if small_btn(ui, "Duplikat") {
                let id = self.state.preview_scene_id;
                if self.state.duplicate_scene(id).is_some() {
                    self.mark_dirty();
                }
            }
        });
    }

    fn sources_dock(&mut self, ui: &mut egui::Ui) {
        let scene_id = if self.state.studio_mode {
            self.state.preview_scene_id
        } else {
            self.state.program_scene_id
        };
        let scene_name = self
            .state
            .scene(scene_id)
            .map(|s| s.name.clone())
            .unwrap_or_default();
        section_title(
            ui,
            &format!("Sources — {}", truncate(&scene_name, 22)),
        );
        let list_h = (ui.available_height() - 34.0).max(40.0);
        egui::ScrollArea::vertical()
            .id_salt("sources-scroll")
            .max_height(list_h)
            .show(ui, |ui| {
                let sources: Vec<Source> = self
                    .state
                    .scene(scene_id)
                    .map(|s| s.sources.clone())
                    .unwrap_or_default();
                if sources.is_empty() {
                    ui.label(RichText::new(self.tr("Tidak ada source", "No sources")).color(MUTED));
                }
                // Urutan tampil: paling atas = layer teratas (terakhir digambar).
                for src in sources.iter().rev() {
                    let selected = self.state.selected_source_id == Some(src.id);
                    ui.horizontal(|ui| {
                        if small_btn(ui, if src.visible { "Lihat" } else { "Sembunyi" }) {
                            if src.locked {
                                self.log("Source terkunci — buka kunci dulu untuk mengubahnya.");
                            } else if let Some(sc) = self.state.scene_mut(scene_id) {
                                if let Some(s) =
                                    sc.sources.iter_mut().find(|s| s.id == src.id)
                                {
                                    s.visible = !s.visible;
                                }
                            }
                            self.mark_dirty();
                        }
                        if small_btn(ui, if src.locked { "Terkunci" } else { "Kunci" }) {
                            if let Some(sc) = self.state.scene_mut(scene_id) {
                                if let Some(s) =
                                    sc.sources.iter_mut().find(|s| s.id == src.id)
                                {
                                    s.locked = !s.locked;
                                }
                            }
                            self.mark_dirty();
                        }
                        let resp = ui.add(
                            egui::Button::new(
                                RichText::new(format!(
                                    "[{}] {}",
                                    src.kind.badge(),
                                    truncate(&src.name, 26)
                                ))
                                .size(12.5)
                                .color(if src.visible { TEXT } else { MUTED }),
                            )
                            .fill(if selected { SELECTED } else { PANEL })
                            .stroke(Stroke::new(1.0_f32, BORDER)),
                        );
                        if resp.clicked() {
                            self.state.selected_source_id = Some(src.id);
                        }
                        if resp.double_clicked() {
                            self.state.selected_source_id = Some(src.id);
                            self.properties_open = true;
                        }
                    });
                }
            });
        ui.horizontal(|ui| {
            if small_btn(ui, "+") {
                self.add_source_open = true;
            }
            if small_btn(ui, "Hapus") {
                if self.selected_source_locked() {
                    self.log("Source terkunci — buka kunci dulu untuk menghapus.");
                } else if let Some(sel) = self.state.selected_source_id {
                    if self.state.delete_source(scene_id, sel) {
                        self.mark_dirty();
                        self.log("Source dihapus.");
                    }
                }
            }
            if small_btn(ui, "Set") {
                self.properties_open = true;
            }
            if small_btn(ui, "Naik") {
                if self.selected_source_locked() {
                    self.log("Source terkunci — buka kunci dulu untuk mengubah urutan.");
                } else if let Some(sel) = self.state.selected_source_id {
                    // Naik layer = geser ke akhir daftar gambar.
                    if self.state.move_source(scene_id, sel, 1) {
                        self.mark_dirty();
                    }
                }
            }
            if small_btn(ui, "Turun") {
                if self.selected_source_locked() {
                    self.log("Source terkunci — buka kunci dulu untuk mengubah urutan.");
                } else if let Some(sel) = self.state.selected_source_id {
                    if self.state.move_source(scene_id, sel, -1) {
                        self.mark_dirty();
                    }
                }
            }
            if small_btn(ui, "Duplikat") {
                if self.selected_source_locked() {
                    self.log("Source terkunci — buka kunci dulu untuk menduplikat.");
                } else if let Some(sel) = self.state.selected_source_id {
                    if self.state.duplicate_source(scene_id, sel).is_some() {
                        self.mark_dirty();
                    }
                }
            }
        });
    }

    fn mixer_dock(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            section_title(ui, "Audio Mixer");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if small_btn(ui, "Set") {
                    self.settings_open = true;
                    self.settings_tab = 3;
                }
                if small_btn(ui, "+") {
                    let id = self.state.alloc_id();
                    let n = self.state.mixer.len() + 1;
                    self.state
                        .mixer
                        .push(AudioChannel::new(id, &format!("Channel {n}"), "Perangkat audio"));
                    self.mark_dirty();
                }
            });
        });
        let audio_status = self.audio_engine.status();
        let levels: HashMap<u64, f32> = audio_status.channels.iter()
            .map(|c| (c.id, c.level.peak.max(c.level.rms * 1.4).clamp(0.0, 1.0))).collect();
        let channel_info: HashMap<u64, String> = audio_status.channels.iter().map(|c| {
            let txt = if c.capturing {
                format!("● {}", c.active_device.clone().unwrap_or_else(|| c.requested_device.clone()))
            } else if let Some(e) = &c.error {
                format!("○ {}", truncate(e, 52))
            } else {
                format!("○ {}", c.requested_device)
            };
            (c.id, txt)
        }).collect();
        let audio_devices: Vec<String> = self.audio_engine.devices().iter().map(|d| d.name.clone()).collect();
        let mixer_len = self.state.mixer.len();
        let mut mixer_log: Option<String> = None;
        let list_h = (ui.available_height() - 6.0).max(40.0);
        egui::ScrollArea::vertical()
            .id_salt("mixer-scroll")
            .max_height(list_h)
            .show(ui, |ui| {
                let mut remove_id: Option<u64> = None;
                for ch in self.state.mixer.iter_mut() {
                    ui.horizontal(|ui| {
                        if ui.add(egui::TextEdit::singleline(&mut ch.name).desired_width(120.0)).changed() { self.dirty = true; }
                        // VU meter dari level PCM perangkat asli.
                        let level = if ch.muted { 0.0 } else { levels.get(&ch.id).copied().unwrap_or(0.0) };
                        let (rect, _) = ui.allocate_exact_size(
                            Vec2::new(110.0, 10.0),
                            Sense::hover(),
                        );
                        let painter = ui.painter_at(rect);
                        painter.rect_filled(rect, egui::CornerRadius::same(2), CARD);
                        let segs = 18;
                        for i in 0..segs {
                            let f = i as f32 / segs as f32;
                            if f > level {
                                break;
                            }
                            let x = rect.min.x + rect.width() * f;
                            let w = rect.width() / segs as f32 - 1.5;
                            let color = if f < 0.65 {
                                GREEN
                            } else if f < 0.85 {
                                AMBER
                            } else {
                                LIVE_RED
                            };
                            painter.rect_filled(
                                Rect::from_min_size(
                                    Pos2::new(x, rect.min.y + 1.0),
                                    Vec2::new(w, rect.height() - 2.0),
                                ),
                                egui::CornerRadius::ZERO,
                                color,
                            );
                        }
                        ui.label(
                            RichText::new(if ch.muted {
                                "mute".to_string()
                            } else {
                                format!("{:.1} dB", ch.gain_db)
                            })
                            .size(11.0)
                            .color(MUTED),
                        );
                    });
                    ui.label(RichText::new(channel_info.get(&ch.id).cloned().unwrap_or_else(|| ch.device.clone())).size(10.5).color(MUTED));
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Balance").size(10.5).color(MUTED));
                        if ui.add(egui::Slider::new(&mut ch.balance, -1.0..=1.0).show_value(false)).changed() { self.dirty = true; }
                        egui::ComboBox::from_id_salt(("mixer-device", ch.id))
                            .selected_text(truncate(&ch.device, 26))
                            .width(170.0)
                            .show_ui(ui, |ui| {
                                for dev in &audio_devices {
                                    if ui.selectable_value(&mut ch.device, dev.clone(), dev).clicked() {
                                        self.dirty = true;
                                    }
                                }
                                if audio_devices.is_empty() {
                                    ui.label("Tidak ada perangkat terdeteksi — Refresh");
                                }
                            });
                    });
                    ui.horizontal(|ui| {
                        let slider = ui.add(
                            egui::Slider::new(&mut ch.gain_db, -60.0..=18.0)
                                .show_value(false)
                                .trailing_fill(true),
                        );
                        if slider.changed() {
                            self.dirty = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(if ch.muted { "Mute" } else { "Suara" })
                                    .fill(if ch.muted { LIVE_MUTED } else { CARD })
                                    .stroke(Stroke::new(1.0_f32, BORDER)),
                            )
                            .clicked()
                        {
                            ch.muted = !ch.muted;
                            self.dirty = true;
                        }
                        if small_btn(ui, ch.monitor.label()) {
                            ch.monitor = ch.monitor.next();
                            self.dirty = true;
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        for (label, field) in [
                            ("Noise Suppr.", &mut ch.noise_suppression),
                            ("Compressor", &mut ch.compressor),
                            ("Limiter", &mut ch.limiter),
                        ] {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(label).size(10.5).color(
                                        if *field { TEXT } else { MUTED },
                                    ))
                                    .fill(if *field { SELECTED } else { PANEL })
                                    .stroke(Stroke::new(1.0_f32, BORDER)),
                                )
                                .clicked()
                            {
                                *field = !*field;
                                self.dirty = true;
                            }
                        }
                        if small_btn(ui, "Hapus") {
                            remove_id = Some(ch.id);
                        }
                    });
                    ui.add_space(4.0);
                }
                if let Some(id) = remove_id {
                    if mixer_len > 1 {
                        self.state.mixer.retain(|c| c.id != id);
                        self.dirty = true;
                    } else {
                        mixer_log = Some("Channel terakhir tidak bisa dihapus — mixer butuh minimal 1 channel.".into());
                    }
                }
            });
        if let Some(msg) = mixer_log {
            self.log(msg);
        }
    }

    fn controls_dock(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "Controls");
        let w = ui.available_width();
        ui.horizontal(|ui| {
            let (label, fill) = if self.live == LiveState::Offline {
                (self.tr("Mulai LIVE", "Start Streaming"), LIVE_MUTED)
            } else {
                (self.tr("Akhiri LIVE", "End Streaming"), LIVE_RED)
            };
            if ui
                .add_sized(
                    Vec2::new(w * 0.58, 30.0),
                    egui::Button::new(RichText::new(label).strong().color(TEXT))
                        .fill(fill)
                        .stroke(Stroke::new(1.0_f32, BORDER)),
                )
                .clicked()
            {
                if self.live == LiveState::Offline {
                    self.broadcast_open = true;
                } else {
                    self.end_live();
                }
            }
            if ui
                .add_sized(
                    Vec2::new(w * 0.38, 30.0),
                    egui::Button::new(RichText::new(self.tr("Atur siaran", "Manage Broadcast")).size(12.0).color(TEXT))
                        .fill(CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER)),
                )
                .clicked()
            {
                self.broadcast_open = true;
            }
        });
        if self.live != LiveState::Offline {
            let (label, fill) = if self.live == LiveState::Paused {
                (self.tr("Lanjutkan LIVE", "Resume LIVE"), GREEN)
            } else {
                (self.tr("Pause LIVE", "Pause LIVE"), CARD)
            };
            if ui
                .add_sized(
                    Vec2::new(w, 28.0),
                    egui::Button::new(RichText::new(label).strong().color(TEXT))
                        .fill(fill)
                        .stroke(Stroke::new(1.0_f32, BORDER)),
                )
                .clicked()
            {
                self.toggle_pause();
            }
        }
        let rec_label = if self.recorder.is_some() && self.rec_kind == RecKind::Normal {
            format!(
                "Stop rekam {}",
                fmt_duration(
                    self.recorder
                        .as_ref()
                        .map(|r| r.elapsed().as_secs())
                        .unwrap_or(0)
                )
            )
        } else {
            self.tr("Mulai rekam", "Start Recording").to_string()
        };
        if ui
            .add_sized(
                Vec2::new(w, 28.0),
                egui::Button::new(RichText::new(rec_label).color(TEXT))
                    .fill(if self.recorder.is_some() && self.rec_kind == RecKind::Normal {
                        LIVE_MUTED
                    } else {
                        CARD
                    })
                    .stroke(Stroke::new(1.0_f32, BORDER)),
            )
            .clicked()
        {
            self.toggle_record();
        }
        ui.horizontal(|ui| {
            let replay_on =
                self.recorder.is_some() && self.rec_kind == RecKind::ReplayBuffer;
            if ui
                .add_sized(
                    Vec2::new(w * 0.49, 26.0),
                    egui::Button::new(
                        RichText::new(if replay_on {
                            "Segmen: ON"
                        } else {
                            "Klip Segmen"
                        })
                        .size(12.0)
                        .color(TEXT),
                    )
                    .fill(if replay_on { SELECTED } else { CARD })
                    .stroke(Stroke::new(1.0_f32, BORDER)),
                )
                .clicked()
            {
                if replay_on {
                    self.stop_recording();
                } else {
                    self.start_recording(RecKind::ReplayBuffer);
                }
            }
            if ui
                .add_sized(
                    Vec2::new(w * 0.49, 26.0),
                    egui::Button::new(RichText::new("Clip LIVE").size(12.0).color(TEXT))
                        .fill(CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER)),
                )
                .clicked()
            {
                self.save_replay_clip();
            }
        });
        if ui
            .add_sized(
                Vec2::new(w, 28.0),
                egui::Button::new(
                    RichText::new(self.tr("Mode Studio", "Studio Mode")).color(TEXT),
                )
                .fill(if self.state.studio_mode { SELECTED } else { CARD })
                .stroke(Stroke::new(1.0_f32, BORDER)),
            )
            .clicked()
        {
            self.state.studio_mode = !self.state.studio_mode;
            self.mark_dirty();
        }
        if ui
            .add_sized(
                Vec2::new(w, 28.0),
                egui::Button::new(
                    RichText::new(self.tr("Pengaturan", "Settings")).color(TEXT),
                )
                .fill(CARD)
                .stroke(Stroke::new(1.0_f32, BORDER)),
            )
            .clicked()
        {
            self.settings_open = true;
        }
        ui.horizontal(|ui| {
            let bw = (w - 4.0) / 2.0;
            if ui
                .add_sized(
                    Vec2::new(bw, 26.0),
                    egui::Button::new(RichText::new("Refresh").size(12.0).color(TEXT))
                        .fill(CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER)),
                )
                .clicked()
            {
                self.refresh_devices();
            }
            if ui
                .add_sized(
                    Vec2::new(bw, 26.0),
                    egui::Button::new(RichText::new("Account").size(12.0).color(TEXT))
                        .fill(CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER)),
                )
                .clicked()
            {
                self.account_open = true;
            }
        });
        ui.label(
            RichText::new(format!(
                "Virtual camera: {}",
                if self.vcam.available {
                    "terdeteksi"
                } else {
                    "belum tersedia"
                }
            ))
            .size(11.0)
            .color(MUTED),
        );
    }

    // --------------------------------------------------------- status bar

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let (pill, color) = match self.live {
                LiveState::Offline => (self.tr("• Luring", "• Offline"), LIVE_RED),
                LiveState::LiveLocal => ("• LIVE lokal", GREEN),
                LiveState::Paused => ("• LIVE dijeda", AMBER),
            };
            ui.label(RichText::new(pill).color(color).strong().size(12.5));
            if self.recorder.is_some() {
                ui.label(
                    RichText::new(format!(
                        "• REC {}",
                        fmt_duration(
                            self.recorder
                                .as_ref()
                                .map(|r| r.elapsed().as_secs())
                                .unwrap_or(0)
                        )
                    ))
                    .color(LIVE_RED)
                    .size(12.0),
                );
            }
            ui.label(
                RichText::new(truncate(&self.status, 90))
                    .size(11.5)
                    .color(MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if small_btn(ui, "Set") {
                    self.settings_open = true;
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(self.tr("Masuk", "Sign In"))
                                .size(12.0)
                                .color(TEXT),
                        )
                        .fill(LIVE_MUTED)
                        .stroke(Stroke::new(1.0_f32, BORDER)),
                    )
                    .clicked()
                {
                    self.account_open = true;
                }
                let cpu = self
                    .cpu_percent
                    .map(|c| format!("{c:.0}%"))
                    .unwrap_or_else(|| "—".into());
                let enc_fps = self.recorder.as_ref().and_then(|r| {
                    let e = r.elapsed().as_secs_f32();
                    if e > 0.5 {
                        Some(format!("{:.0}", r.frames() as f32 / e))
                    } else {
                        None
                    }
                });
                ui.label(
                    RichText::new(format!(
                        "Target {} kbps · {} FPS | Sent — kbps · Encoder {} FPS · Preview {:.0} FPS · Drops — · CPU {} · GPU —",
                        self.state.settings.bitrate_kbps,
                        self.state.settings.rec_fps,
                        enc_fps.as_deref().unwrap_or("—"),
                        self.fps_ema,
                        cpu
                    ))
                    .size(11.0)
                    .color(MUTED),
                );
            });
        });
    }
}

// ================================================================ windows

fn combo(ui: &mut egui::Ui, id: &str, current: &mut String, options: &[&str]) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id)
        .selected_text(current.clone())
        .show_ui(ui, |ui| {
            for opt in options {
                if ui
                    .selectable_value(current, opt.to_string(), *opt)
                    .clicked()
                {
                    changed = true;
                }
            }
        });
    changed
}

fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.add_sized(
            Vec2::new(190.0, 20.0),
            egui::Label::new(RichText::new(label).size(12.5).color(MUTED)),
        );
        add(ui);
    });
    ui.add_space(2.0);
}

impl AdiLiveApp {
    fn windows(&mut self, ctx: &egui::Context) {
        self.welcome_window(ctx);
        self.broadcast_window(ctx);
        self.account_window(ctx);
        self.settings_window(ctx);
        self.properties_window(ctx);
        self.filters_window(ctx);
        self.add_source_window(ctx);
        self.soundboard_window(ctx);
        self.remote_window(ctx);
        self.diagnostics_window(ctx);
        self.tutorial_window(ctx);
        self.import_window(ctx);
        self.devices_window(ctx);
        self.summary_window(ctx);
        self.update_popup_window(ctx);
    }

    fn welcome_window(&mut self, ctx: &egui::Context) {
        if !self.welcome_open {
            return;
        }
        let mut open = true;
        egui::Window::new("Selamat datang")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(520.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .frame(
                egui::Frame::default()
                    .fill(CARD)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(egui::Margin::same(18))
                    .corner_radius(egui::CornerRadius::same(12)),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("  Selamat datang  ")
                        .size(11.5)
                        .color(TEXT)
                        .background_color(SELECTED),
                );
                ui.label(
                    RichText::new(format!("Selamat datang di AdiLive v{}", model::VERSION))
                        .size(22.0)
                        .strong()
                        .color(TEXT),
                );
                ui.label(
                    RichText::new(
                        "Studio LIVE desktop ringan: Dual Canvas 16:9 + 9:16, scenes/sources, \
                         audio mixer, Live Feed, Goody Bag, Pause LIVE, dan rekaman lokal via ffmpeg.",
                    )
                    .color(MUTED),
                );
                ui.add_space(8.0);
                row(ui, "Bahasa / Language", |ui| {
                    for lang in ["Bahasa Indonesia"] {
                        let sel = self.state.settings.language == lang;
                        if ui
                            .add(
                                egui::Button::new(lang)
                                    .fill(if sel { PRIMARY } else { PANEL })
                                    .stroke(Stroke::new(1.0_f32, BORDER)),
                            )
                            .clicked()
                        {
                            self.state.settings.language = lang.to_string();
                            self.mark_dirty();
                        }
                    }
                });
                row(ui, "Skala UI", |ui| {
                    let mut scale_pct = (self.state.settings.ui_scale * 100.0).round() as i32;
                    egui::ComboBox::from_id_salt("welcome-scale")
                        .selected_text(format!("{scale_pct}%"))
                        .show_ui(ui, |ui| {
                            for p in [100, 125, 150] {
                                if ui.selectable_value(&mut scale_pct, p, format!("{p}%")).clicked() {
                                    self.state.settings.ui_scale = p as f32 / 100.0;
                                    ctx.set_zoom_factor(self.state.settings.ui_scale);
                                    self.mark_dirty();
                                }
                            }
                        });
                    if small_btn(ui, "Kembalikan ke 100%") {
                        self.state.settings.ui_scale = 1.0;
                        ctx.set_zoom_factor(1.0);
                        self.mark_dirty();
                    }
                });
                ui.label(
                    RichText::new(
                        "Perbesar teks dan kontrol aplikasi. Ctrl+0 mengembalikan skala ke 100%.",
                    )
                    .size(11.5)
                    .color(MUTED),
                );
                ui.add_space(6.0);
                egui::Frame::default()
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(egui::Margin::same(10))
                    .corner_radius(egui::CornerRadius::same(8))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("Status koneksi TikTok")
                                .strong()
                                .color(TEXT),
                        );
                        ui.label(
                            RichText::new(
                                "TikTok MediaSDK belum terhubung dan tidak dibundel AdiLive, \
                                 jadi belum ada login/stream asli ke TikTok. Semua fitur lokal \
                                 (canvas, mixer, rekaman, feed simulasi) bisa dipakai sekarang.",
                            )
                            .size(12.0)
                            .color(MUTED),
                        );
                    });
                ui.add_space(10.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_sized(
                            Vec2::new(130.0, 34.0),
                            egui::Button::new(
                                RichText::new(self.tr("Mulai", "Get Started"))
                                    .strong()
                                    .color(TEXT),
                            )
                            .fill(PRIMARY),
                        )
                        .clicked()
                    {
                        self.state.welcomed = true;
                        self.welcome_open = false;
                        self.mark_dirty();
                        self.save_now();
                    }
                });
            });
        if !open {
            self.state.welcomed = true;
            self.welcome_open = false;
            self.mark_dirty();
        }
    }

    fn broadcast_window(&mut self, ctx: &egui::Context) {
        if !self.broadcast_open {
            return;
        }
        let mut open = self.broadcast_open;
        egui::Window::new(self.tr("Atur siaran", "Manage Broadcast"))
            .open(&mut open)
            .collapsible(false)
            .default_width(560.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(
                        "TikTok MediaSDK belum terhubung — tombol di bawah memulai LIVE lokal \
                         (preview + feed lokal), bukan stream ke TikTok.",
                    )
                    .color(AMBER)
                    .size(12.0),
                );
                ui.add_space(6.0);
                panel_frame().show(ui, |ui| {
                    section_title(ui, "LIVE lokal");
                    row(ui, "Judul LIVE", |ui| {
                        if ui.add(egui::TextEdit::singleline(&mut self.state.settings.stream_title).desired_width(320.0)).changed() { self.mark_dirty(); }
                    });
                    row(ui, "Target bitrate (kbps)", |ui| {
                        if ui.add(egui::Slider::new(&mut self.state.settings.bitrate_kbps, 1500..=10000).trailing_fill(true)).changed() { self.mark_dirty(); }
                        ui.label(RichText::new("status lokal").size(11.0).color(MUTED));
                    });
                    row(ui, "Username (host lokal)", |ui| {
                        if ui.add(egui::TextEdit::singleline(&mut self.state.settings.tiktok_username).desired_width(240.0)).changed() { self.mark_dirty(); }
                    });
                    ui.label(RichText::new("Tidak ada pilihan encoder/kategori/delay di sini karena stream ke TikTok belum terhubung.").size(11.0).color(MUTED));
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if self.live == LiveState::Offline {
                        if ui
                            .add_sized(
                                Vec2::new(220.0, 36.0),
                                egui::Button::new(
                                    RichText::new(self.tr("Mulai LIVE lokal", "Start local LIVE"))
                                        .strong()
                                        .color(TEXT),
                                )
                                .fill(LIVE_RED),
                            )
                            .clicked()
                        {
                            self.start_live_local();
                        }
                    } else if ui
                        .add_sized(
                            Vec2::new(220.0, 36.0),
                            egui::Button::new(
                                RichText::new(self.tr("Akhiri LIVE", "End LIVE"))
                                    .strong()
                                    .color(TEXT),
                            )
                            .fill(LIVE_MUTED),
                        )
                        .clicked()
                    {
                        self.end_live();
                        self.broadcast_open = false;
                    }
                    if small_btn(ui, self.tr("Tutup", "Close")) {
                        self.broadcast_open = false;
                    }
                });
            });
        self.broadcast_open = open && self.broadcast_open;
    }

    fn account_window(&mut self, ctx: &egui::Context) {
        if !self.account_open {
            return;
        }
        let mut open = self.account_open;
        egui::Window::new(self.tr("Akun TikTok", "TikTok Account"))
            .open(&mut open)
            .collapsible(false)
            .default_width(480.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("Status: belum terhubung / belum login")
                        .strong()
                        .color(AMBER),
                );
                ui.label(
                    RichText::new(
                        "AdiLive tidak membundel TikTok MediaSDK dan belum punya jalur login \
                         resmi. Username di bawah hanya dipakai sebagai nama host lokal.",
                    )
                    .color(MUTED)
                    .size(12.0),
                );
                ui.add_space(6.0);
                row(ui, "Username TikTok", |ui| {
                    if ui
                        .add(
                            egui::TextEdit::singleline(
                                &mut self.state.settings.tiktok_username,
                            )
                            .hint_text("@username")
                            .desired_width(240.0),
                        )
                        .changed()
                    {
                        self.mark_dirty();
                    }
                });
            });
        self.account_open = open;
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let mut open = self.settings_open;
        egui::Window::new(self.tr("Pengaturan", "Settings"))
            .open(&mut open)
            .collapsible(false)
            .default_size(Vec2::new(780.0, 540.0))
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(150.0);
                        let tabs_en = [
                            "General", "Broadcast", "Output", "Audio", "Video",
                            "Adaptive", "Hotkeys", "Updates", "About",
                        ];
                        for (i, tab) in SETTINGS_TABS.iter().enumerate() {
                            let label = if self.en() { tabs_en[i] } else { tab };
                            if ui
                                .add_sized(
                                    Vec2::new(146.0, 28.0),
                                    egui::Button::new(
                                        RichText::new(label).size(12.5).color(TEXT),
                                    )
                                    .fill(if self.settings_tab == i {
                                        PRIMARY
                                    } else {
                                        PANEL
                                    })
                                    .stroke(Stroke::new(1.0_f32, BORDER)),
                                )
                                .clicked()
                            {
                                self.settings_tab = i;
                            }
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("settings-scroll")
                            .max_height(440.0)
                            .show(ui, |ui| self.settings_tab_content(ui, ctx));
                    });
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if fill_btn(ui, self.tr("Simpan sekarang", "Save now"), PRIMARY) {
                        self.save_now();
                        self.log(format!(
                            "Pengaturan disimpan ke {}",
                            self.config_path.display()
                        ));
                    }
                    if small_btn(ui, self.tr("Reset ke bawaan", "Reset to defaults")) {
                        let output_dir = self.state.settings.output_dir.clone();
                        self.state.settings = model::Settings::default();
                        self.state.settings.output_dir = output_dir;
                        ctx.set_zoom_factor(1.0);
                        self.mark_dirty();
                        self.log("Pengaturan direset ke bawaan (scenes/sources tidak diubah).");
                    }
                    if small_btn(ui, self.tr("Buka folder data", "Open data folder")) {
                        let _ = updater::open_folder(&self.data_dir);
                    }
                    ui.label(
                        RichText::new(format!("Profil: {}", self.config_path.display()))
                            .size(11.0)
                            .color(MUTED),
                    );
                });
            });
        self.settings_open = open;
    }

    fn settings_tab_content(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut deferred: Vec<String> = Vec::new();
        {
        let s = &mut self.state.settings;
        match self.settings_tab {
            0 => {
                section_title(ui, "Umum");
                row(ui, "Bahasa antarmuka", |ui| {
                    for lang in ["Bahasa Indonesia"] {
                        let sel = s.language == lang;
                        if ui
                            .add(
                                egui::Button::new(lang)
                                    .fill(if sel { PRIMARY } else { PANEL })
                                    .stroke(Stroke::new(1.0_f32, BORDER)),
                            )
                            .clicked()
                        {
                            s.language = lang.to_string();
                            self.dirty = true;
                        }
                    }
                });
                row(ui, "Skala UI", |ui| {
                    let mut pct = (s.ui_scale * 100.0).round() as i32;
                    egui::ComboBox::from_id_salt("set-scale")
                        .selected_text(format!("{pct}%"))
                        .show_ui(ui, |ui| {
                            for p in [100, 125, 150] {
                                if ui.selectable_value(&mut pct, p, format!("{p}%")).clicked() {
                                    s.ui_scale = p as f32 / 100.0;
                                    ctx.set_zoom_factor(s.ui_scale);
                                    self.dirty = true;
                                }
                            }
                        });
                    ui.label(RichText::new("Ctrl+0 = 100%").size(11.0).color(MUTED));
                });
                if ui.checkbox(&mut s.auto_save, "Simpan profil otomatis (JSON lokal)").changed() {
                    self.dirty = true;
                }
                if ui.checkbox(&mut s.start_studio_mode, "Mulai dengan Mode Studio").changed() {
                    self.dirty = true;
                }
                ui.separator();
                section_title(ui, "Overlay / Chat");
                row(ui, "Ukuran font chatbox", |ui| {
                    if ui.add(egui::Slider::new(&mut s.chatbox_font_size, 10.0..=28.0)).changed() {
                        self.dirty = true;
                    }
                });
                if ui.checkbox(&mut s.show_gift_banner, "Tampilkan banner gift di Program").changed() {
                    self.dirty = true;
                }
                if ui.checkbox(&mut s.show_viewer_count, "Tampilkan jumlah penonton di Program").changed() {
                    self.dirty = true;
                }
                if ui.checkbox(&mut s.sim_feed_enabled, "Simulasi feed lokal saat LIVE lokal").changed() {
                    self.dirty = true;
                }
                row(ui, "Watermark", |ui| {
                    if ui.add(egui::TextEdit::singleline(&mut s.watermark_text).desired_width(200.0)).changed() {
                        self.dirty = true;
                    }
                });
                ui.separator();
                if small_btn(ui, "Impor OBS / Backup profil…") {
                    self.import_open = true;
                }
            }
            1 => {
                section_title(ui, "Siaran");
                ui.label(RichText::new("Stream asli ke TikTok belum terhubung (MediaSDK tidak dibundel, tidak ada login). LIVE berjalan lokal; judul dan target bitrate di bawah dipakai tampilan/status LIVE lokal.").size(11.5).color(AMBER));
                row(ui, "Judul LIVE", |ui| {
                    if ui.add(egui::TextEdit::singleline(&mut s.stream_title).desired_width(320.0)).changed() { self.dirty = true; }
                });
                row(ui, "Target bitrate (kbps)", |ui| {
                    if ui.add(egui::Slider::new(&mut s.bitrate_kbps, 1500..=10000).trailing_fill(true)).changed() { self.dirty = true; }
                });
                row(ui, "Username TikTok (nama host lokal)", |ui| {
                    if ui.add(egui::TextEdit::singleline(&mut s.tiktok_username).desired_width(240.0)).changed() { self.dirty = true; }
                });
            }
            2 => {
                section_title(ui, "Keluaran / Rekaman");
                row(ui, "Folder rekaman", |ui| {
                    if ui.add(egui::TextEdit::singleline(&mut s.output_dir).desired_width(380.0)).changed() { self.dirty = true; }
                });
                row(ui, "Format", |ui| {
                    if combo(ui, "set-recfmt", &mut s.rec_format, &["mp4", "webm"]) { self.dirty = true; }
                    ui.label(RichText::new("MP4 = H.264/AAC · WebM = VP9/Opus (ffmpeg)").size(11.0).color(MUTED));
                });
                row(ui, "Orientasi rekaman", |ui| {
                    if combo(ui, "set-recori", &mut s.rec_orientation, &["16:9", "9:16"]) { self.dirty = true; }
                });
                row(ui, "Bitrate rekaman (kbps)", |ui| {
                    if ui.add(egui::Slider::new(&mut s.rec_bitrate_kbps, 1000..=20000).trailing_fill(true)).changed() { self.dirty = true; }
                });
                row(ui, "FPS rekaman", |ui| {
                    if ui.add(egui::Slider::new(&mut s.rec_fps, 5..=60)).changed() { self.dirty = true; }
                });
                row(ui, "Bitrate audio (kbps)", |ui| {
                    if ui.add(egui::Slider::new(&mut s.rec_audio_bitrate_kbps, 64..=320)).changed() { self.dirty = true; }
                });
                row(ui, "Awalan nama file", |ui| {
                    if ui.add(egui::TextEdit::singleline(&mut s.filename_prefix).desired_width(200.0)).changed() { self.dirty = true; }
                });
                ui.horizontal(|ui| {
                    if small_btn(ui, "Buka folder rekaman") {
                        let dir = PathBuf::from(&s.output_dir);
                        let _ = std::fs::create_dir_all(&dir);
                        let _ = updater::open_folder(&dir);
                    }
                    if let Some(last) = &self.last_recording {
                        ui.label(RichText::new(format!("Terakhir: {}", last.display())).size(11.0).color(MUTED));
                    }
                });
                ui.label(RichText::new("Rekaman = canvas AdiLive + frame capture asli + audio campuran mixer via ffmpeg.").size(11.0).color(MUTED));
            }
            3 => {
                section_title(ui, "Audio");
                row(ui, "Gain master (dB)", |ui| {
                    if ui.add(egui::Slider::new(&mut s.master_gain_db, -30.0..=12.0)).changed() { self.dirty = true; }
                });
                if small_btn(ui, "Tes suara (nada 660 Hz)") {
                    match play_pad_sound(3, &self.data_dir) {
                        Ok(p) => deferred.push(format!("Nada tes diputar via {p}.")),
                        Err(e) => self.log(e),
                    }
                }
                ui.label(RichText::new("Perangkat dipilih per channel di Audio Mixer (dropdown perangkat nyata). Audio via ffmpeg bawaan: gain/mute/balance/filter/monitor diterapkan ke mix rekaman. Desktop Windows butuh Stereo Mix/virtual cable bila tersedia.").size(11.0).color(MUTED));
            }
            4 => {
                section_title(ui, "Video");
                ui.label(RichText::new("Kanvas: Landscape 1280×720 dan Portrait 720×1280 (Dual Canvas). Rekaman mengikuti orientasi di tab Keluaran.").size(12.0).color(MUTED));
                ui.separator();
                section_title(ui, "Virtual Camera");
                ui.label(RichText::new(&self.vcam.detail).size(12.0).color(MUTED));
                ui.label(RichText::new("Output virtual camera belum dihubungkan — status di atas hanya deteksi, bukan kamera yang bisa dipilih aplikasi lain.").size(11.0).color(AMBER));
                if small_btn(ui, "Cek ulang virtual camera") {
                    self.vcam = extras::virtual_cam_status();
                }
            }
            5 => {
                section_title(ui, "Adaptif & Performa");
                if ui.checkbox(&mut s.eco_mode, "Eco Mode (jeda preview saat LIVE)").changed() { self.dirty = true; }
                if ui.checkbox(&mut s.game_perf_mode, "Game Performance Mode (preview ±10 FPS)").changed() { self.dirty = true; }
                row(ui, "Port remote control", |ui| {
                    if ui.add(egui::DragValue::new(&mut s.remote_port).range(1024..=65535)).changed() { self.dirty = true; }
                });
            }
            6 => {
                section_title(ui, "Pintasan (di dalam aplikasi)");
                ui.label(RichText::new("Hotkey global OS belum dihubungkan; pintasan ini aktif saat jendela AdiLive fokus. Format: Ctrl+Shift+L, F9, Alt+R.").size(11.5).color(MUTED));
                for (label, field) in [
                    ("Mulai/Akhiri LIVE", &mut s.hotkey_live),
                    ("Rekam/Stop", &mut s.hotkey_record),
                    ("Pause/Lanjutkan", &mut s.hotkey_pause),
                    ("Transition", &mut s.hotkey_transition),
                ] {
                    row(ui, label, |ui| {
                        if ui.add(egui::TextEdit::singleline(field).desired_width(160.0)).changed() {
                            self.dirty = true;
                        }
                        let ok = extras::parse_hotkey(field).is_some();
                        ui.label(RichText::new(if ok { "valid" } else { "tidak dikenal" }).size(11.0).color(if ok { GREEN } else { LIVE_RED }));
                    });
                }
                ui.label(RichText::new("Tetap: Ctrl+S simpan · Ctrl+0 skala 100% · Ctrl+1..9 pilih scene Preview").size(11.5).color(MUTED));
            }
            7 => {
                section_title(ui, "Pembaruan");
                row(ui, "Repo GitHub", |ui| {
                    if ui.add(egui::TextEdit::singleline(&mut s.repo).desired_width(280.0)).changed() { self.dirty = true; }
                });
                if ui.checkbox(&mut s.auto_check_update, "Cek pembaruan saat aplikasi dibuka").changed() { self.dirty = true; }
                ui.horizontal(|ui| {
                    if fill_btn(ui, "Cek pembaruan sekarang", PRIMARY) {
                        deferred.push("__check_update__".to_string());
                    }
                    if small_btn(ui, "Buka halaman Releases") {
                        let url = updater::releases_page(&s.repo);
                        if let Err(e) = updater::open_url(&url) {
                            deferred.push(e);
                        }
                    }
                });
                ui.label(RichText::new(&self.update_status).size(12.0).color(MUTED));
                if !s.skipped_update_version.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("Versi dilewati: {}", s.skipped_update_version)).size(12.0).color(MUTED));
                        if small_btn(ui, "Batalkan lewati") {
                            s.skipped_update_version.clear();
                            self.dirty = true;
                        }
                    });
                }
                ui.label(RichText::new("Popup update hanya muncul bila ada versi baru, dan ditunda selama LIVE/rekaman. AdiLive tidak memasang apa pun diam-diam.").size(11.0).color(MUTED));
            }
            _ => {
                section_title(ui, "Tentang AdiLive");
                ui.label(RichText::new(format!("AdiLive v{} — studio LIVE desktop Rust egui/eframe (glow).", model::VERSION)).color(TEXT));
                ui.label(RichText::new("AdiLive tidak berafiliasi dengan TikTok/ByteDance. Nama TikTok hanya disebut untuk menjelaskan status koneksi. TikTok MediaSDK tidak dibundel dan belum terhubung; belum ada login/stream asli ke TikTok.").size(12.0).color(MUTED));
                ui.label(RichText::new(format!("Folder data: {}", self.data_dir.display())).size(12.0).color(MUTED));
                ui.label(RichText::new(format!("Profil JSON: {}", self.config_path.display())).size(12.0).color(MUTED));
                ui.horizontal(|ui| {
                    if small_btn(ui, "Diagnostik…") {
                        self.diagnostics_open = true;
                    }
                    if small_btn(ui, "Tutorial…") {
                        self.tutorial_open = true;
                    }
                    if small_btn(ui, "Cek pembaruan") {
                        deferred.push("__check_update__".to_string());
                    }
                });
                ui.separator();
                ui.label(RichText::new("Log terakhir").size(12.0).color(MUTED));
                for line in self.log.iter().rev().take(12) {
                    ui.label(RichText::new(line).size(11.0).color(MUTED));
                }
            }
        }
        }
        for msg in deferred {
            if msg == "__check_update__" {
                self.check_update();
            } else {
                self.log(msg);
            }
        }
    }

}

impl AdiLiveApp {
    fn selected_scene_id(&self) -> u64 {
        // Source terpilih bisa di scene Preview atau Program.
        if let Some(sel) = self.state.selected_source_id {
            for sc in &self.state.scenes {
                if sc.sources.iter().any(|s| s.id == sel) {
                    return sc.id;
                }
            }
        }
        self.state.preview_scene_id
    }

    fn selected_source_locked(&self) -> bool {
        let Some(sel) = self.state.selected_source_id else { return false };
        self.state.scenes.iter().flat_map(|sc| &sc.sources).any(|s| s.id == sel && s.locked)
    }

    fn properties_window(&mut self, ctx: &egui::Context) {
        if !self.properties_open {
            return;
        }
        let mut open = self.properties_open;
        let scene_id = self.selected_scene_id();
        let device_lists = self.device_lists.clone();
        let capture_status = self.state.selected_source_id
            .and_then(|id| self.capture.status(id))
            .map(|st| st.label());
        let mut pending_browser_refresh: Option<u64> = None;
        let mut pending_log: Option<String> = None;
        egui::Window::new("Properties Source")
            .open(&mut open)
            .collapsible(false)
            .default_width(460.0)
            .show(ctx, |ui| {
                let Some(sel) = self.state.selected_source_id else {
                    ui.label(RichText::new("Tidak ada source terpilih. Klik source di daftar Sources atau kanvas.").color(MUTED));
                    return;
                };
                let Some(scene) = self.state.scene_mut(scene_id) else { return };
                let Some(src) = scene.sources.iter_mut().find(|s| s.id == sel) else {
                    ui.label(RichText::new("Source terpilih tidak ditemukan di scene ini.").color(MUTED));
                    return;
                };
                ui.label(RichText::new(format!("{} · {}", src.kind.label(), src.kind.badge())).strong().color(TEXT));
                if src.locked {
                    ui.label(RichText::new("Source terkunci. Buka kunci untuk mengubah properties.").color(AMBER));
                    if small_btn(ui, "Buka kunci") {
                        src.locked = false;
                        self.dirty = true;
                    }
                    return;
                }
                row(ui, "Nama", |ui| {
                    if ui.add(egui::TextEdit::singleline(&mut src.name).desired_width(280.0)).changed() { self.dirty = true; }
                });
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut src.visible, "Terlihat").changed() { self.dirty = true; }
                    if ui.checkbox(&mut src.locked, "Terkunci").changed() { self.dirty = true; }
                });
                match src.kind {
                    SourceKind::Text | SourceKind::Chatbox => {
                        row(ui, "Teks", |ui| {
                            if ui.add(egui::TextEdit::singleline(&mut src.text).desired_width(280.0)).changed() { self.dirty = true; }
                        });
                        row(ui, "Ukuran font", |ui| {
                            if ui.add(egui::Slider::new(&mut src.font_size, 12.0..=72.0)).changed() { self.dirty = true; }
                        });
                        if ui.checkbox(&mut src.scrolling_text, "Teks berjalan (scrolling)").changed() { self.dirty = true; }
                    }
                    SourceKind::Browser => {
                        row(ui, "URL", |ui| {
                            if ui.add(egui::TextEdit::singleline(&mut src.url).desired_width(300.0).hint_text("google.com")).changed() { self.dirty = true; }
                        });
                        ui.horizontal(|ui| {
                            if small_btn(ui, "Muat ulang") {
                                pending_browser_refresh = Some(src.id);
                            }
                            if small_btn(ui, "Buka di browser sistem") {
                                if let Ok(url) = browser::normalize_url(&src.url) {
                                    if let Err(e) = updater::open_url(&url) {
                                        pending_log = Some(format!("Gagal membuka browser sistem: {e}"));
                                    }
                                }
                            }
                        });
                        row(ui, "Auto-refresh (detik, 0=mati)", |ui| {
                            if ui.add(egui::Slider::new(&mut src.browser_refresh_secs, 0..=300)).changed() { self.dirty = true; }
                        });
                        ui.label(RichText::new(capture_status.clone().unwrap_or_else(|| "Browser Chromium bawaan AdiLive — halaman asli tampil di kanvas & rekaman.".into())).size(11.0).color(MUTED));
                    }
                    SourceKind::PhoneCast => {
                        ui.label(RichText::new("Phone Cast belum terhubung (tidak ada scrcpy/AirPlay) — source lama ini tidak menampilkan apa pun. Hapus source ini.").size(11.5).color(AMBER));
                    }
                    SourceKind::Image => {
                        row(ui, "Path gambar", |ui| {
                            if ui.add(egui::TextEdit::singleline(&mut src.path).desired_width(300.0)).changed() { self.dirty = true; }
                        });
                        ui.label(RichText::new("png/jpg/jpeg/webp/bmp/gif — gambar asli tampil di kanvas & rekaman. Path salah/rusak tampil sebagai error.").size(11.0).color(MUTED));
                    }
                    SourceKind::DisplayCapture | SourceKind::GameCapture => {
                        ui.label(RichText::new("Menangkap layar utama penuh (gdigrab desktop). Untuk satu aplikasi pakai Window Capture.").size(11.5).color(MUTED));
                        ui.label(RichText::new(capture_status.clone().unwrap_or_else(|| "Capture ffmpeg bawaan.".into())).size(11.0).color(MUTED));
                    }
                    SourceKind::Camera
                    | SourceKind::WindowCapture
                    | SourceKind::CaptureCard => {
                        row(ui, if src.kind == SourceKind::WindowCapture { "Judul jendela" } else { "Perangkat" }, |ui| {
                            if ui.add(egui::TextEdit::singleline(&mut src.device).desired_width(280.0)).changed() { self.dirty = true; }
                        });
                        let options: Vec<String> = match src.kind {
                            SourceKind::Camera | SourceKind::CaptureCard => device_lists.video.clone(),
                            SourceKind::WindowCapture => device_lists.windows.clone(),
                            _ => Vec::new(),
                        };
                        if !options.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                for opt in &options {
                                    if small_btn(ui, &truncate(opt, 42)) {
                                        src.device = opt.clone();
                                        self.dirty = true;
                                    }
                                }
                            });
                        }
                        ui.label(RichText::new(capture_status.clone().unwrap_or_else(|| "Capture ffmpeg bawaan: kamera DirectShow, layar/game gdigrab, window menurut judul.".into())).size(11.0).color(MUTED));
                    }
                    _ => {}
                }
                row(ui, "Warna", |ui| {
                    if ui.color_edit_button_srgb(&mut src.color).changed() { self.dirty = true; }
                });
                row(ui, "Opacity", |ui| {
                    if ui.add(egui::Slider::new(&mut src.opacity, 0.0..=1.0)).changed() { self.dirty = true; }
                });
                ui.separator();
                ui.label(RichText::new("Posisi landscape 16:9 (0–1)").size(12.0).color(MUTED));
                for (label, field) in [
                    ("X", &mut src.x),
                    ("Y", &mut src.y),
                    ("Lebar", &mut src.w),
                    ("Tinggi", &mut src.h),
                ] {
                    row(ui, label, |ui| {
                        if ui.add(egui::Slider::new(field, 0.0..=1.0)).changed() { self.dirty = true; }
                    });
                }
                ui.label(RichText::new("Posisi portrait 9:16 (lebar 0 = otomatis dari landscape)").size(12.0).color(MUTED));
                for (label, field) in [
                    ("X portrait", &mut src.px),
                    ("Y portrait", &mut src.py),
                    ("Lebar portrait", &mut src.pw),
                    ("Tinggi portrait", &mut src.ph),
                ] {
                    row(ui, label, |ui| {
                        if ui.add(egui::Slider::new(field, 0.0..=1.0)).changed() { self.dirty = true; }
                    });
                }
            });
        self.properties_open = open;
        if pending_browser_refresh.is_some() {
            self.browser_refresh_request = pending_browser_refresh;
        }
        if let Some(msg) = pending_log {
            self.log(msg);
        }
    }

    fn filters_window(&mut self, ctx: &egui::Context) {
        if !self.filters_open {
            return;
        }
        let mut open = self.filters_open;
        let scene_id = self.selected_scene_id();
        egui::Window::new("Filters Source")
            .open(&mut open)
            .collapsible(false)
            .default_width(420.0)
            .show(ctx, |ui| {
                let Some(sel) = self.state.selected_source_id else {
                    ui.label(RichText::new("Tidak ada source terpilih.").color(MUTED));
                    return;
                };
                let Some(scene) = self.state.scene_mut(scene_id) else { return };
                let Some(src) = scene.sources.iter_mut().find(|s| s.id == sel) else {
                    ui.label(RichText::new("Source tidak ditemukan.").color(MUTED));
                    return;
                };
                ui.label(RichText::new(format!("Filter untuk \"{}\"", src.name)).strong().color(TEXT));
                if src.locked {
                    ui.label(RichText::new("Source terkunci — buka kunci di Properties untuk mengubah filter.").color(AMBER));
                    return;
                }
                row(ui, "Brightness", |ui| {
                    if ui.add(egui::Slider::new(&mut src.filter_brightness, -0.5..=0.5)).changed() { self.dirty = true; }
                });
                ui.label(RichText::new("Brightness langsung terlihat di kanvas.").size(11.0).color(MUTED));
                if small_btn(ui, "Reset filter") {
                    src.filter_brightness = 0.0;
                    self.dirty = true;
                }
            });
        self.filters_open = open;
    }

    fn add_source_window(&mut self, ctx: &egui::Context) {
        if !self.add_source_open {
            return;
        }
        let mut open = self.add_source_open;
        let scene_id = if self.state.studio_mode {
            self.state.preview_scene_id
        } else {
            self.state.program_scene_id
        };
        egui::Window::new(self.tr("Tambah Source", "Add Source"))
            .open(&mut open)
            .collapsible(false)
            .default_width(520.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.add_source_search)
                        .hint_text("Cari source…")
                        .desired_width(480.0),
                );
                ui.add_space(6.0);
                let query = self.add_source_search.to_ascii_lowercase();
                let mut chosen: Option<SourceKind> = None;
                egui::Grid::new("add-source-grid")
                    .num_columns(3)
                    .spacing(Vec2::new(8.0, 8.0))
                    .show(ui, |ui| {
                        let mut col = 0;
                        for kind in SourceKind::all() {
                            if kind == SourceKind::PhoneCast {
                                continue; // belum ada jalur cast nyata
                            }
                            if !query.is_empty()
                                && !kind.label().to_ascii_lowercase().contains(&query)
                            {
                                continue;
                            }
                            if ui
                                .add_sized(
                                    Vec2::new(155.0, 44.0),
                                    egui::Button::new(
                                        RichText::new(format!(
                                            "[{}]\n{}",
                                            kind.badge(),
                                            kind.label()
                                        ))
                                        .size(12.5)
                                        .color(TEXT),
                                    )
                                    .fill(CARD)
                                    .stroke(Stroke::new(1.0_f32, BORDER)),
                                )
                                .clicked()
                            {
                                chosen = Some(kind);
                            }
                            col += 1;
                            if col % 3 == 0 {
                                ui.end_row();
                            }
                        }
                    });
                if let Some(kind) = chosen {
                    self.state.add_source(scene_id, kind);
                    self.mark_dirty();
                    self.add_source_open = false;
                    self.log(format!("Source {} ditambahkan.", kind.label()));
                }
                ui.label(RichText::new("Kamera/game/window/display/capture card: capture ffmpeg asli. Browser: Chromium bawaan, halaman asli. Image: file gambar asli.").size(11.0).color(MUTED));
            });
        self.add_source_open = open && self.add_source_open;
    }

    fn soundboard_window(&mut self, ctx: &egui::Context) {
        if !self.soundboard_open {
            return;
        }
        let mut open = self.soundboard_open;
        egui::Window::new("Soundboard")
            .open(&mut open)
            .collapsible(false)
            .default_width(460.0)
            .show(ctx, |ui| {
                ui.label(RichText::new("Klik pad = bunyi instan hasil sintesis lokal via ffplay bawaan.").size(12.0).color(MUTED));
                const PADS: [&str; 6] = ["GG!", "Tepuk Tangan", "Horn", "Wow!", "Boom", "Rimshot"];
                let colors = [PRIMARY, LIVE_RED, GREEN, AMBER, Color32::from_rgb(0x7C, 0x3A, 0xED), Color32::from_rgb(0x0E, 0xA5, 0xB7)];
                let mut clicked: Option<usize> = None;
                egui::Grid::new("soundboard-grid")
                    .num_columns(3)
                    .spacing(Vec2::new(8.0, 8.0))
                    .show(ui, |ui| {
                        for (i, name) in PADS.iter().enumerate() {
                            let flash = self.pad_flash[i]
                                .map(|t| t.elapsed() < Duration::from_millis(350))
                                .unwrap_or(false);
                            if ui
                                .add_sized(
                                    Vec2::new(135.0, 64.0),
                                    egui::Button::new(
                                        RichText::new(*name).strong().color(TEXT),
                                    )
                                    .fill(if flash { TEXT } else { colors[i] }),
                                )
                                .clicked()
                            {
                                clicked = Some(i);
                            }
                            if i % 3 == 2 {
                                ui.end_row();
                            }
                        }
                    });
                if let Some(i) = clicked {
                    self.play_pad(i);
                }
            });
        self.soundboard_open = open;
    }

    fn remote_window(&mut self, ctx: &egui::Context) {
        if !self.remote_open {
            return;
        }
        let mut open = self.remote_open;
        egui::Window::new("Remote Control + QR")
            .open(&mut open)
            .collapsible(false)
            .default_width(420.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                if self.remote.is_none() {
                    ui.label(RichText::new("Kendali AdiLive dari HP di jaringan Wi-Fi yang sama. Server lokal dilindungi token di URL/QR.").color(MUTED));
                    if fill_btn(ui, "Nyalakan remote", PRIMARY) {
                        match extras::RemoteServer::start(self.state.settings.remote_port) {
                            Ok(server) => {
                                self.log(format!("Remote aktif: {}", server.url));
                                self.remote = Some(server);
                            }
                            Err(e) => self.log(e),
                        }
                    }
                } else {
                    let url = self.remote.as_ref().unwrap().url.clone();
                    ui.label(RichText::new("Pindai QR dari HP:").color(TEXT));
                    if let Some(modules) = extras::qr_modules(&url) {
                        let size = 220.0;
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(size, size), Sense::hover());
                        let painter = ui.painter_at(rect);
                        painter.rect_filled(rect, egui::CornerRadius::same(6), Color32::WHITE);
                        let n = modules.len() as f32;
                        let cell = size / (n + 2.0);
                        for (y, row) in modules.iter().enumerate() {
                            for (x, dark) in row.iter().enumerate() {
                                if *dark {
                                    let min = Pos2::new(
                                        rect.min.x + (x as f32 + 1.0) * cell,
                                        rect.min.y + (y as f32 + 1.0) * cell,
                                    );
                                    painter.rect_filled(
                                        Rect::from_min_size(min, Vec2::new(cell, cell)),
                                        egui::CornerRadius::ZERO,
                                        Color32::BLACK,
                                    );
                                }
                            }
                        }
                    }
                    ui.label(RichText::new(&url).size(12.0).color(MUTED));
                    ui.horizontal(|ui| {
                        if small_btn(ui, "Salin URL") {
                            ui.ctx().copy_text(url.clone());
                            self.log("URL remote disalin.");
                        }
                        if fill_btn(ui, "Matikan remote", LIVE_MUTED) {
                            self.remote = None;
                            self.log("Remote dimatikan.");
                        }
                    });
                    ui.label(RichText::new("Siapa pun di jaringanmu yang punya URL+token bisa menekan tombol remote. Matikan bila tidak dipakai.").size(11.0).color(AMBER));
                }
            });
        self.remote_open = open;
    }

    fn diagnostics_window(&mut self, ctx: &egui::Context) {
        if !self.diagnostics_open {
            return;
        }
        let mut open = self.diagnostics_open;
        egui::Window::new("Diagnostik")
            .open(&mut open)
            .collapsible(false)
            .default_width(520.0)
            .show(ctx, |ui| {
                let enc_fps = self.recorder.as_ref().and_then(|r| {
                    let e = r.elapsed().as_secs_f32();
                    if e > 0.5 {
                        Some(r.frames() as f32 / e)
                    } else {
                        None
                    }
                });
                let live_label = match self.live {
                    LiveState::Offline => "Offline",
                    LiveState::LiveLocal => "LIVE lokal",
                    LiveState::Paused => "LIVE dijeda",
                };
                let report = extras::diag_report(
                    self.cpu_percent,
                    self.fps_ema,
                    enc_fps,
                    live_label,
                    self.recorder.is_some(),
                );
                ui.label(RichText::new(&report).size(12.5).color(TEXT));
                ui.horizontal(|ui| {
                    if small_btn(ui, "Salin laporan") {
                        ui.ctx().copy_text(report.clone());
                        self.log("Laporan diagnostik disalin.");
                    }
                    if small_btn(ui, "Tulis adilive_diag.log") {
                        let path = self.data_dir.join("adilive_diag.log");
                        let _ = std::fs::create_dir_all(&self.data_dir);
                        match std::fs::write(&path, &report) {
                            Ok(()) => self.log(format!("Diagnostik ditulis ke {}", path.display())),
                            Err(e) => self.log(format!("Gagal menulis diagnostik: {e}")),
                        }
                    }
                });
                ui.separator();
                ui.label(RichText::new("Log aplikasi").size(12.0).color(MUTED));
                egui::ScrollArea::vertical()
                    .id_salt("diag-log")
                    .max_height(180.0)
                    .show(ui, |ui| {
                        for line in self.log.iter().rev().take(40) {
                            ui.label(RichText::new(line).size(11.0).color(MUTED));
                        }
                    });
            });
        self.diagnostics_open = open;
    }

    fn tutorial_window(&mut self, ctx: &egui::Context) {
        if !self.tutorial_open {
            return;
        }
        let mut open = self.tutorial_open;
        egui::Window::new("Tutorial AdiLive")
            .open(&mut open)
            .collapsible(false)
            .default_size(Vec2::new(780.0, 480.0))
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let sections: [(&str, &str); 8] = [
                    ("Mulai Cepat", "Pilih scene di dock Scenes, tambah source dengan tombol +, atur posisi dengan drag di kanvas, lalu Mulai LIVE lokal dari Controls. Ingat: TikTok MediaSDK belum terhubung, jadi LIVE saat ini lokal."),
                    ("Dual Canvas", "Kanvas kiri 16:9, kanan 9:16. Tab Landscape/Portrait memilih kanvas yang diedit; Copy Layout menyalin posisi landscape ke portrait. Mode Studio menampilkan Preview | Transition | Program."),
                    ("Atur Audio", "Dock Audio Mixer: perangkat asli via ffmpeg, slider gain dB, mute, balance, monitor, filter per channel. VU meter dari level PCM perangkat. Channel dipilih dari daftar perangkat terdeteksi."),
                    ("Kamera & Perangkat", "Menu Kamera & Perangkat membuka daftar kamera/audio/jendela asli. Kamera/capture card via DirectShow, display/game layar penuh via gdigrab, Window Capture mengikuti judul jendela nyata dan mencoba lagi otomatis. Browser memakai Chromium bawaan; Image memakai file gambar asli."),
                    ("Pause LIVE", "Saat LIVE lokal, tombol Pause LIVE menampilkan layar jeda di Program dan memute audio program. Lanjutkan LIVE untuk kembali."),
                    ("Goody Bag", "Tab Goody di Live Feed: undian lokal memakai saldo poin lokal AdiLive, peserta masuk dari chat lokal/manual, lalu Undi Pemenang. Ini bukan koin/API TikTok dan pemenang tidak menerima koin TikTok."),
                    ("Rekaman & Klip Segmen", "Mulai rekam menulis MP4/WebM via ffmpeg: canvas + capture/browser/image asli + teks/chat + audio mixer. Klip segmen merekam sejak tombol dinyalakan; Simpan klip memfinalisasi segmen itu lalu mulai segmen baru."),
                    ("Remote QR", "Menu Remote menyalakan server lokal + QR. Pindai dari HP di Wi-Fi yang sama untuk LIVE/Rekam/Pause/Scene/Transition/Klip. URL berisi token — jangan dibagikan."),
                ];
                let mut selected = ui.ctx().data(|d| d.get_temp::<usize>(egui::Id::new("tutorial-topic"))).unwrap_or(0).min(sections.len()-1);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(200.0);
                        for (i, (topic, _)) in sections.iter().enumerate() {
                            if ui.selectable_label(selected == i, RichText::new(*topic).size(13.0)).clicked() {
                                selected = i;
                                ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("tutorial-topic"), i));
                            }
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.label(RichText::new(sections[selected].0).strong().size(18.0).color(TEXT));
                        ui.add_space(8.0);
                        ui.label(RichText::new(sections[selected].1).size(14.0).color(MUTED));
                    });
                });
            });
        self.tutorial_open = open;
    }

    fn import_window(&mut self, ctx: &egui::Context) {
        if !self.import_open {
            return;
        }
        let mut open = self.import_open;
        egui::Window::new("Impor OBS / Backup Profil")
            .open(&mut open)
            .collapsible(false)
            .default_width(560.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                section_title(ui, "Impor scene collection OBS (JSON)");
                ui.label(RichText::new("Scene hasil impor ditambahkan, profil lama tidak ditimpa.").size(11.5).color(MUTED));
                row(ui, "Path file OBS JSON", |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.import_path).desired_width(340.0));
                });
                if fill_btn(ui, "Impor dari OBS", PRIMARY) {
                    let path = self.import_path.trim().to_string();
                    match std::fs::read_to_string(&path) {
                        Ok(json) => match extras::import_obs_collection(&json, &mut self.state) {
                            Ok(report) => {
                                self.mark_dirty();
                                self.log(format!(
                                    "Impor OBS \"{}\" selesai: {} scene, {} source, {} dilewati.",
                                    report.collection_name, report.scenes, report.sources, report.skipped
                                ));
                            }
                            Err(e) => self.log(format!("Impor OBS gagal: {e}")),
                        },
                        Err(e) => self.log(format!("Gagal membaca {path}: {e}")),
                    }
                }
                ui.separator();
                section_title(ui, "Backup / restore profil AdiLive (JSON)");
                row(ui, "Path backup", |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.export_path).desired_width(340.0));
                });
                ui.horizontal(|ui| {
                    if small_btn(ui, "Ekspor backup") {
                        let path = if self.export_path.trim().is_empty() {
                            self.data_dir.join("adilive-backup.json")
                        } else {
                            PathBuf::from(self.export_path.trim())
                        };
                        match model::save_state(&self.state, &path) {
                            Ok(()) => self.log(format!("Backup profil ditulis ke {}", path.display())),
                            Err(e) => self.log(e),
                        }
                    }
                    if small_btn(ui, "Restore backup") {
                        let path = PathBuf::from(self.export_path.trim());
                        match model::load_state(&path) {
                            Ok(Some(state)) => {
                                self.state = state;
                                self.mark_dirty();
                                self.log(format!("Profil direstore dari {}", path.display()));
                            }
                            Ok(None) => self.log("File backup tidak ditemukan."),
                            Err(e) => self.log(e),
                        }
                    }
                });
            });
        self.import_open = open;
    }

    fn devices_window(&mut self, ctx: &egui::Context) {
        if !self.devices_open {
            return;
        }
        let mut open = self.devices_open;
        let lists = self.device_lists.clone();
        let audio_devices = self.audio_engine.devices();
        egui::Window::new(self.tr("Kamera & Perangkat", "Camera & Devices"))
            .open(&mut open)
            .collapsible(false)
            .default_width(560.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(RichText::new("Capture asli via ffmpeg bawaan AdiLive: kamera/capture card DirectShow, layar/game gdigrab desktop, window menurut judul. Klik perangkat untuk menambah source ke scene Preview.").size(12.0).color(MUTED));
                let scene_id = self.state.preview_scene_id;
                let mut add: Option<(SourceKind, String, String)> = None;
                section_title(ui, "Kamera / capture card");
                if lists.video.is_empty() {
                    ui.label(RichText::new("Tidak ada kamera terdeteksi. Colok kamera lalu Refresh.").color(AMBER));
                }
                for dev in &lists.video {
                    if ui.add_sized(Vec2::new(ui.available_width(), 28.0),
                        egui::Button::new(RichText::new(format!("+ Kamera — {dev}")).color(TEXT)).fill(CARD).stroke(Stroke::new(1.0_f32, BORDER))).clicked() {
                        add = Some((SourceKind::Camera, dev.clone(), dev.clone()));
                    }
                }
                section_title(ui, "Layar / game / window");
                ui.horizontal_wrapped(|ui| {
                    if small_btn(ui, "+ Display Capture (layar utama)") {
                        add = Some((SourceKind::DisplayCapture, "desktop".into(), "Display Capture".into()));
                    }
                    if small_btn(ui, "+ Game Capture (layar/game aktif)") {
                        add = Some((SourceKind::GameCapture, "desktop".into(), "Game Capture".into()));
                    }
                });
                for title in lists.windows.iter().take(12) {
                    if ui.add_sized(Vec2::new(ui.available_width(), 26.0),
                        egui::Button::new(RichText::new(format!("+ Window — {}", truncate(title, 64))).color(TEXT)).fill(CARD).stroke(Stroke::new(1.0_f32, BORDER))).clicked() {
                        add = Some((SourceKind::WindowCapture, title.clone(), title.clone()));
                    }
                }
                section_title(ui, "Audio");
                if audio_devices.is_empty() {
                    ui.label(RichText::new("Tidak ada perangkat audio terdeteksi.").color(AMBER));
                }
                let mut add_channel: Option<String> = None;
                for dev in &audio_devices {
                    if ui.add_sized(Vec2::new(ui.available_width(), 26.0),
                        egui::Button::new(RichText::new(format!("+ Channel mixer — {} ({})", dev.name, dev.backend.as_str())).color(TEXT)).fill(CARD).stroke(Stroke::new(1.0_f32, BORDER))).clicked() {
                        add_channel = Some(dev.name.clone());
                    }
                }
                if let Some(name) = add_channel {
                    let id = self.state.alloc_id();
                    self.state.mixer.push(AudioChannel::new(id, &truncate(&name, 24), &name));
                    self.mark_dirty();
                    self.log(format!("Channel mixer ditambahkan: {name}"));
                }
                if let Some((kind, device, name)) = add {
                    if let Some(id) = self.state.add_source(scene_id, kind) {
                        if let Some(scene) = self.state.scene_mut(scene_id) {
                            if let Some(src) = scene.sources.iter_mut().find(|x| x.id == id) {
                                src.device = device;
                                src.name = truncate(&name, 40);
                            }
                        }
                        self.mark_dirty();
                        self.log(format!("Source {} ditambahkan, capture ffmpeg bawaan dimulai.", kind.label()));
                    }
                }
                ui.separator();
                if small_btn(ui, "Refresh devices") {
                    self.refresh_devices();
                }
                ui.label(RichText::new(&self.device_status).size(12.0).color(MUTED));
            });
        self.devices_open = open;
    }

    fn summary_window(&mut self, ctx: &egui::Context) {
        if !self.show_summary {
            return;
        }
        let mut open = self.show_summary;
        egui::Window::new("Ringkasan Sesi LIVE")
            .open(&mut open)
            .collapsible(false)
            .default_width(520.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                if let Some(s) = &self.summary {
                    egui::Grid::new("summary-grid")
                        .num_columns(3)
                        .spacing(Vec2::new(18.0, 10.0))
                        .show(ui, |ui| {
                            let cells = [
                                ("Durasi", fmt_duration(s.duration_secs)),
                                ("Puncak Penonton", s.peak_viewers.to_string()),
                                ("Total Like", s.total_likes.to_string()),
                                ("Total Koin Gift", s.total_coins.to_string()),
                                ("Pengikut Baru", s.new_followers.to_string()),
                                ("Share", s.shares.to_string()),
                            ];
                            for (i, (label, value)) in cells.iter().enumerate() {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(value).size(20.0).strong().color(TEXT));
                                    ui.label(RichText::new(*label).size(11.5).color(MUTED));
                                });
                                if i % 3 == 2 {
                                    ui.end_row();
                                }
                            }
                        });
                    if !s.top_gifters.is_empty() {
                        ui.separator();
                        ui.label(RichText::new("Top Pemberi Gift").strong().color(TEXT));
                        for (user, coins) in &s.top_gifters {
                            ui.label(RichText::new(format!("• {user} — {coins} koin")).color(MUTED));
                        }
                    }
                    ui.label(RichText::new("Angka dari sesi LIVE lokal (simulasi feed), bukan data TikTok.").size(11.0).color(AMBER));
                    if small_btn(ui, "Salin Ringkasan") {
                        let text = format!(
                            "Ringkasan LIVE AdiLive — Durasi {}, Puncak penonton {}, Like {}, Koin gift {}, Pengikut baru {}, Share {}",
                            fmt_duration(s.duration_secs),
                            s.peak_viewers,
                            s.total_likes,
                            s.total_coins,
                            s.new_followers,
                            s.shares
                        );
                        ui.ctx().copy_text(text);
                        self.log("Ringkasan sesi disalin.");
                    }
                }
            });
        self.show_summary = open;
    }

    fn update_popup_window(&mut self, ctx: &egui::Context) {
        let Some(info) = self.update_popup.clone() else {
            return;
        };
        egui::Window::new("Pembaruan AdiLive tersedia")
            .collapsible(false)
            .default_width(480.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!(
                        "Versi baru {} tersedia (kamu v{}).",
                        info.tag,
                        model::VERSION
                    ))
                    .strong()
                    .color(TEXT),
                );
                if !info.name.is_empty() {
                    ui.label(RichText::new(&info.name).color(MUTED));
                }
                if !info.notes.trim().is_empty() {
                    egui::ScrollArea::vertical()
                        .id_salt("update-notes")
                        .max_height(160.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new(truncate(&info.notes, 2000)).size(12.0).color(MUTED));
                        });
                }
                ui.horizontal(|ui| {
                    if fill_btn(ui, "Buka halaman rilis", PRIMARY) {
                        let url = if info.html_url.is_empty() {
                            updater::releases_page(&self.state.settings.repo)
                        } else {
                            info.html_url.clone()
                        };
                        if let Err(e) = updater::open_url(&url) {
                            self.log(e);
                        }
                        self.update_popup = None;
                    }
                    if small_btn(ui, "Lewati versi ini") {
                        self.state.settings.skipped_update_version = info.tag.clone();
                        self.mark_dirty();
                        self.update_popup = None;
                    }
                    if small_btn(ui, "Nanti") {
                        self.update_popup = None;
                    }
                });
                ui.label(RichText::new("AdiLive tidak mengunduh/memasang update diam-diam.").size(11.0).color(MUTED));
            });
    }
}

// ================================================================== app

impl AdiLiveApp {
    fn handle_hotkeys(&mut self, ctx: &egui::Context) {
        // Ctrl+0 selalu: skala UI 100%.
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Num0)) {
            self.state.settings.ui_scale = 1.0;
            ctx.set_zoom_factor(1.0);
            self.mark_dirty();
            self.log("Skala UI kembali 100%.");
            return;
        }
        if ctx.wants_keyboard_input() {
            return;
        }
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::S)) {
            self.save_now();
            self.log("Profil disimpan (Ctrl+S).");
            return;
        }
        // Ctrl+1..9 pilih scene Preview.
        for n in 1..=9usize {
            let key = [
                egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4,
                egui::Key::Num5, egui::Key::Num6, egui::Key::Num7, egui::Key::Num8,
                egui::Key::Num9,
            ][n - 1];
            if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(key)) {
                if let Some(scene) = self.state.scenes.get(n - 1) {
                    self.state.preview_scene_id = scene.id;
                    if !self.state.studio_mode {
                        self.state.program_scene_id = scene.id;
                    }
                    self.mark_dirty();
                }
                return;
            }
        }
        let s = &self.state.settings;
        let hk_live = extras::parse_hotkey(&s.hotkey_live);
        let hk_record = extras::parse_hotkey(&s.hotkey_record);
        let hk_pause = extras::parse_hotkey(&s.hotkey_pause);
        let hk_transition = extras::parse_hotkey(&s.hotkey_transition);
        if hk_live.map(|h| h.pressed(ctx)).unwrap_or(false) {
            if self.live == LiveState::Offline {
                self.broadcast_open = true;
            } else {
                self.end_live();
            }
        } else if hk_record.map(|h| h.pressed(ctx)).unwrap_or(false) {
            self.toggle_record();
        } else if hk_pause.map(|h| h.pressed(ctx)).unwrap_or(false) {
            self.toggle_pause();
        } else if hk_transition.map(|h| h.pressed(ctx)).unwrap_or(false) {
            self.do_transition();
        }
    }

    fn handle_remote_actions(&mut self) {
        let mut actions = Vec::new();
        if let Some(remote) = &self.remote {
            while let Ok(a) = remote.actions.try_recv() {
                actions.push(a);
            }
        }
        for action in actions {
            self.log(format!("Remote: perintah \"{action}\" diterima."));
            match action.as_str() {
                "live" => {
                    if self.live == LiveState::Offline {
                        self.start_live_local();
                    } else {
                        self.end_live();
                    }
                }
                "record" => self.toggle_record(),
                "pause" => self.toggle_pause(),
                "scene-next" => {
                    if !self.state.scenes.is_empty() {
                        let idx = self
                            .state
                            .scenes
                            .iter()
                            .position(|s| s.id == self.state.preview_scene_id)
                            .unwrap_or(0);
                        let next = self.state.scenes[(idx + 1) % self.state.scenes.len()].id;
                        self.state.preview_scene_id = next;
                        if !self.state.studio_mode {
                            self.state.program_scene_id = next;
                        }
                        self.mark_dirty();
                    }
                }
                "transition" => self.do_transition(),
                "replay" => self.save_replay_clip(),
                _ => {}
            }
        }
    }
}

impl eframe::App for AdiLiveApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame_count += 1;
        let dt = self.last_frame.elapsed().as_secs_f32();
        self.last_frame = Instant::now();
        if dt > 0.0 && dt < 1.0 {
            let fps = 1.0 / dt;
            self.fps_ema = if self.fps_ema == 0.0 {
                fps
            } else {
                self.fps_ema * 0.9 + fps * 0.1
            };
        }
        if self.last_cpu_check.elapsed() >= Duration::from_secs(1) {
            self.last_cpu_check = Instant::now();
            let cur = extras::read_cpu_times();
            if let (Some(prev), Some(cur)) = (self.cpu_prev, cur) {
                self.cpu_percent = extras::cpu_percent(prev, cur);
            }
            if cur.is_some() {
                self.cpu_prev = cur;
            }
        }
        self.sync_capture_audio(ctx);
        self.poll_update();
        self.sim_tick();
        self.handle_remote_actions();
        self.handle_hotkeys(ctx);
        // Goody Bag kedaluwarsa -> undi otomatis.
        if self.goody.active {
            let elapsed = self.goody_started.map(|t| t.elapsed().as_secs()).unwrap_or(0);
            if elapsed >= self.goody.duration_secs as u64 {
                self.draw_goody();
            }
        }
        // Clip 10 detik selesai sendiri.
        if let Some(until) = self.clip_until {
            if Instant::now() >= until && self.recorder.is_some() {
                self.stop_recording();
            }
        }
        if self.dirty
            && self.state.settings.auto_save
            && self.last_save.elapsed() >= Duration::from_secs(2)
        {
            self.save_now();
        }
        // Mode screenshot CLI: tunggu beberapa frame agar UI stabil.
        if let Some(path) = self.screenshot_cli.clone() {
            if self.frame_count >= 8
                && self.started.elapsed() >= self.screenshot_wait
                && !self.screenshot_done
                && self.pending_screenshot.is_none()
            {
                self.request_screenshot(ctx, path);
            }
        }
        self.handle_screenshot_event(ctx);

        egui::TopBottomPanel::top("adilive-menubar")
            .frame(egui::Frame::default().fill(PANEL).inner_margin(egui::Margin::symmetric(8, 4)))
            .show(ctx, |ui| self.menu_bar(ui));
        egui::TopBottomPanel::bottom("adilive-statusbar")
            .frame(egui::Frame::default().fill(PANEL).inner_margin(egui::Margin::symmetric(8, 3)))
            .show(ctx, |ui| self.status_bar(ui));
        egui::TopBottomPanel::bottom("adilive-dock")
            .exact_height(252.0)
            .frame(egui::Frame::default().fill(BG).inner_margin(egui::Margin::same(4)))
            .show(ctx, |ui| self.dock(ui));
        egui::SidePanel::right("adilive-livefeed")
            .exact_width(332.0)
            .resizable(false)
            .frame(panel_frame())
            .show(ctx, |ui| self.live_feed_panel(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(BG).inner_margin(egui::Margin::same(6)))
            .show(ctx, |ui| {
                self.dual_canvas_bar(ui);
                ui.add_space(4.0);
                self.canvas_area(ui);
            });
        self.windows(ctx);

        let repaint_ms = if self.state.settings.eco_mode && self.live != LiveState::Offline {
            500
        } else if self.state.settings.game_perf_mode {
            100
        } else if self.live != LiveState::Offline || self.recorder.is_some() {
            33
        } else {
            120
        };
        ctx.request_repaint_after(Duration::from_millis(repaint_ms));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.recorder.is_some() {
            self.stop_recording();
        }
        self.remote = None;
        if self.dirty {
            self.save_now();
        }
    }
}

fn print_help() {
    println!(
        "AdiLive v{} — studio LIVE desktop (Rust egui)\n\n\
         Pemakaian:\n  AdiLive [--data-dir <folder>] [--screenshot <file.png>]\n  AdiLive --version\n  AdiLive --help\n\n\
         --screenshot <file.png>  render UI, simpan PNG, lalu keluar\n\
         --data-dir <folder>      folder profil JSON + rekaman bawaan\n\
         Env: ADILIVE_DATA_DIR, ADILIVE_SCREENSHOT, ADILIVE_SCREENSHOT_WAIT_SECS\n\n\
         Catatan: TikTok MediaSDK belum terhubung dan tidak dibundel;\n\
         LIVE berjalan lokal. Rekaman memakai ffmpeg bila tersedia.",
        model::VERSION
    );
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut data_dir: Option<PathBuf> = None;
    let mut screenshot: Option<PathBuf> = std::env::var("ADILIVE_SCREENSHOT")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                print_help();
                return Ok(());
            }
            "--version" | "-V" => {
                println!("AdiLive v{}", model::VERSION);
                return Ok(());
            }
            "--data-dir" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    data_dir = Some(PathBuf::from(v));
                } else {
                    eprintln!("--data-dir butuh nilai folder");
                    std::process::exit(2);
                }
            }
            "--screenshot" => {
                match args.get(i + 1) {
                    Some(v) if !v.starts_with("--") => {
                        screenshot = Some(PathBuf::from(v));
                        i += 1;
                    }
                    _ => {
                        screenshot = Some(PathBuf::from("adilive-screenshot.png"));
                    }
                }
            }
            other => {
                eprintln!("Argumen tidak dikenal: {other} (lihat --help)");
                std::process::exit(2);
            }
        }
        i += 1;
    }
    let data_dir = data_dir.unwrap_or_else(model::default_data_dir);
    let _ = std::fs::create_dir_all(&data_dir);

    let window_icon = image::load_from_memory(include_bytes!("../assets/icons/icon-256.png"))
        .ok()
        .map(|img| {
            let img = img.to_rgba8();
            let (w, h) = img.dimensions();
            egui::IconData { rgba: img.into_raw(), width: w, height: h }
        });
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(format!("AdiLive v{}", model::VERSION));
    if let Some(icon) = window_icon {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    let options = eframe::NativeOptions {
        viewport: viewport
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1100.0, 700.0]),
        ..Default::default()
    };
    eframe::run_native(
        "AdiLive",
        options,
        Box::new(move |cc| {
            let mut visuals = egui::Visuals::dark();
            visuals.panel_fill = PANEL;
            visuals.window_fill = CARD;
            visuals.extreme_bg_color = BG;
            visuals.faint_bg_color = PANEL;
            visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
            visuals.widgets.inactive.bg_fill = CARD;
            visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
            visuals.widgets.hovered.bg_fill = SELECTED;
            visuals.widgets.active.bg_fill = PRIMARY;
            visuals.selection.bg_fill = SELECTED;
            visuals.hyperlink_color = PRIMARY;
            cc.egui_ctx.set_visuals(visuals);
            let app = AdiLiveApp::new(data_dir, screenshot);
            if (app.state.settings.ui_scale - 1.0).abs() > f32::EPSILON {
                cc.egui_ctx.set_zoom_factor(app.state.settings.ui_scale);
            }
            Ok(Box::new(app))
        }),
    )
}
