//! Model data AdiLive + persistence JSON.
//!
//! Semua state yang bisa diedit user (scenes, sources, mixer, settings,
//! saldo koin lokal, riwayat Goody Bag) disimpan ke satu file JSON lokal
//! (`adilive.json` di folder data). Tidak ada data yang dikirim ke mana pun:
//! integrasi TikTok MediaSDK belum terhubung (lihat README).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "AdiLive";
pub const VERSION: &str = "1.1.0";
pub const DEFAULT_REPO: &str = "0xAstrophile/AdiLive";

// ---------------------------------------------------------------- sources

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceKind {
    DisplayCapture,
    Camera,
    GameCapture,
    WindowCapture,
    CaptureCard,
    Browser,
    Text,
    Image,
    Color,
    Chatbox,
    Soundboard,
    PhoneCast,
}

impl SourceKind {
    pub fn all() -> [SourceKind; 12] {
        [
            SourceKind::DisplayCapture,
            SourceKind::Camera,
            SourceKind::GameCapture,
            SourceKind::WindowCapture,
            SourceKind::CaptureCard,
            SourceKind::Browser,
            SourceKind::Text,
            SourceKind::Image,
            SourceKind::Color,
            SourceKind::Chatbox,
            SourceKind::Soundboard,
            SourceKind::PhoneCast,
        ]
    }
    pub fn label(self) -> &'static str {
        match self {
            SourceKind::DisplayCapture => "Display / Layar",
            SourceKind::Camera => "Kamera",
            SourceKind::GameCapture => "Game Capture",
            SourceKind::WindowCapture => "Window Capture",
            SourceKind::CaptureCard => "Capture Card",
            SourceKind::Browser => "Browser",
            SourceKind::Text => "Text",
            SourceKind::Image => "Image",
            SourceKind::Color => "Color",
            SourceKind::Chatbox => "Chatbox",
            SourceKind::Soundboard => "Soundboard",
            SourceKind::PhoneCast => "Phone Cast",
        }
    }
    /// Badge teks pendek untuk canvas (font bawaan egui tidak selalu punya emoji).
    pub fn badge(self) -> &'static str {
        match self {
            SourceKind::DisplayCapture => "DISP",
            SourceKind::Camera => "CAM",
            SourceKind::GameCapture => "GAME",
            SourceKind::WindowCapture => "WIN",
            SourceKind::CaptureCard => "CARD",
            SourceKind::Browser => "WEB",
            SourceKind::Text => "TXT",
            SourceKind::Image => "IMG",
            SourceKind::Color => "CLR",
            SourceKind::Chatbox => "CHAT",
            SourceKind::Soundboard => "SFX",
            SourceKind::PhoneCast => "PHONE",
        }
    }
    pub fn default_color(self) -> [u8; 3] {
        match self {
            SourceKind::DisplayCapture => [36, 64, 110],
            SourceKind::Camera => [38, 92, 140],
            SourceKind::GameCapture => [92, 44, 140],
            SourceKind::WindowCapture => [44, 110, 92],
            SourceKind::CaptureCard => [140, 84, 32],
            SourceKind::Browser => [52, 72, 120],
            SourceKind::Text => [24, 24, 28],
            SourceKind::Image => [96, 110, 44],
            SourceKind::Color => [254, 44, 85], // aksen pink TikTok-ish
            SourceKind::Chatbox => [20, 24, 32],
            SourceKind::Soundboard => [120, 52, 96],
            SourceKind::PhoneCast => [32, 116, 120],
        }
    }
    /// Apakah source ini punya jalur audio di mixer secara konsep.
    pub fn has_audio(self) -> bool {
        matches!(
            self,
            SourceKind::DisplayCapture
                | SourceKind::Camera
                | SourceKind::GameCapture
                | SourceKind::CaptureCard
                | SourceKind::Browser
                | SourceKind::Soundboard
                | SourceKind::PhoneCast
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    pub id: u64,
    pub name: String,
    pub kind: SourceKind,
    pub visible: bool,
    pub locked: bool,
    /// Posisi/ukuran ternormalisasi 0.0..=1.0 terhadap canvas 16:9.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub opacity: f32,
    pub text: String,
    pub url: String,
    pub path: String,
    pub device: String,
    pub color: [u8; 3],
    pub volume: f32,
    pub font_size: f32,
    /// Layout khusus kanvas portrait 9:16 (pw == 0 = belum diatur,
    /// pakai pemetaan otomatis dari layout landscape).
    #[serde(default)]
    pub px: f32,
    #[serde(default)]
    pub py: f32,
    #[serde(default)]
    pub pw: f32,
    #[serde(default)]
    pub ph: f32,
    /// Filter per-source (0 = mati).
    #[serde(default)]
    pub filter_blur: f32,
    #[serde(default)]
    pub filter_sharpen: f32,
    #[serde(default)]
    pub filter_brightness: f32,
    #[serde(default)]
    pub scrolling_text: bool,
}

impl Source {
    pub fn new(kind: SourceKind, id: u64, index: usize) -> Self {
        let off = (index % 5) as f32 * 0.045;
        let (x, y, w, h) = match kind {
            SourceKind::Camera => (0.66 + off * 0.4, 0.58, 0.30, 0.36),
            SourceKind::DisplayCapture
            | SourceKind::GameCapture
            | SourceKind::WindowCapture
            | SourceKind::CaptureCard => {
                (0.03 + off, 0.05 + off, 0.78, 0.82)
            }
            SourceKind::Browser => (0.05 + off, 0.06 + off, 0.62, 0.72),
            SourceKind::Text => (0.06, 0.06 + off, 0.55, 0.14),
            SourceKind::Image => (0.70, 0.05 + off, 0.24, 0.30),
            SourceKind::Color => (0.0, 0.88, 1.0, 0.12),
            SourceKind::Chatbox => (0.02, 0.30, 0.26, 0.62),
            SourceKind::Soundboard => (0.70, 0.40 + off, 0.27, 0.30),
            SourceKind::PhoneCast => (0.76, 0.08 + off, 0.19, 0.62),
        };
        let text = match kind {
            SourceKind::Text => "Judul LIVE AdiLive".to_string(),
            SourceKind::Chatbox => "Chatbox LIVE".to_string(),
            _ => String::new(),
        };
        let url = match kind {
            SourceKind::Browser => "https://www.tiktok.com".to_string(),
            SourceKind::PhoneCast => "adilive://cast".to_string(),
            _ => String::new(),
        };
        let device = match kind {
            SourceKind::DisplayCapture => "Layar utama".to_string(),
            SourceKind::Camera => "Kamera bawaan".to_string(),
            SourceKind::CaptureCard => "Capture card USB".to_string(),
            SourceKind::GameCapture => "Game fullscreen".to_string(),
            SourceKind::WindowCapture => "Jendela aplikasi".to_string(),
            _ => String::new(),
        };
        Source {
            id,
            name: kind.label().to_string(),
            kind,
            visible: true,
            locked: false,
            x,
            y,
            w,
            h,
            opacity: 1.0,
            text,
            url,
            path: String::new(),
            device,
            color: kind.default_color(),
            volume: 0.8,
            font_size: 28.0,
            px: 0.0,
            py: 0.0,
            pw: 0.0,
            ph: 0.0,
            filter_blur: 0.0,
            filter_sharpen: 0.0,
            filter_brightness: 0.0,
            scrolling_text: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Scene {
    pub id: u64,
    pub name: String,
    pub sources: Vec<Source>,
}

// ------------------------------------------------------------------ mixer

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MonitorMode {
    Off,
    MonitorOnly,
    MonitorAndOutput,
}

impl MonitorMode {
    pub fn label(self) -> &'static str {
        match self {
            MonitorMode::Off => "Monitor: Mati",
            MonitorMode::MonitorOnly => "Monitor: Saja",
            MonitorMode::MonitorAndOutput => "Monitor: + Output",
        }
    }
    pub fn next(self) -> Self {
        match self {
            MonitorMode::Off => MonitorMode::MonitorOnly,
            MonitorMode::MonitorOnly => MonitorMode::MonitorAndOutput,
            MonitorMode::MonitorAndOutput => MonitorMode::Off,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AudioChannel {
    pub id: u64,
    pub name: String,
    pub device: String,
    pub gain_db: f32,
    pub muted: bool,
    pub monitor: MonitorMode,
    pub balance: f32, // -1 kiri .. 1 kanan
    pub noise_suppression: bool,
    pub echo_cancel: bool,
    pub compressor: bool,
    pub limiter: bool,
}

impl AudioChannel {
    pub fn new(id: u64, name: &str, device: &str) -> Self {
        AudioChannel {
            id,
            name: name.to_string(),
            device: device.to_string(),
            gain_db: 0.0,
            muted: false,
            monitor: MonitorMode::Off,
            balance: 0.0,
            noise_suppression: true,
            echo_cancel: true,
            compressor: false,
            limiter: true,
        }
    }
    /// Faktor linear dari gain dB untuk meter/volume.
    pub fn gain_linear(&self) -> f32 {
        if self.muted {
            0.0
        } else {
            10f32.powf(self.gain_db / 20.0)
        }
    }
}

// ------------------------------------------------------------------- feed

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FeedKind {
    Chat,
    Gift,
    Follow,
    Share,
    Join,
    System,
}

impl FeedKind {
    pub fn label(self) -> &'static str {
        match self {
            FeedKind::Chat => "Chat",
            FeedKind::Gift => "Gift",
            FeedKind::Follow => "Follow",
            FeedKind::Share => "Share",
            FeedKind::Join => "Join",
            FeedKind::System => "Sistem",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FeedEntry {
    pub id: u64,
    pub kind: FeedKind,
    pub user: String,
    pub text: String,
    pub gift_name: String,
    pub coins: u32,
    pub pinned: bool,
}

// -------------------------------------------------------------- goody bag

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GoodyBag {
    pub active: bool,
    pub coins: u32,
    pub winners_count: u32,
    pub duration_secs: u32,
    pub entries: Vec<String>,
    pub winners: Vec<String>,
}

impl GoodyBag {
    /// Undi pemenang dari entries (tanpa duplikat). `seed` dari waktu agar
    /// hasil tidak selalu urutan yang sama; deterministik untuk seed sama
    /// (dipakai test).
    pub fn draw(&mut self, seed: u64) -> Vec<String> {
        let mut pool: Vec<String> = Vec::new();
        for e in &self.entries {
            if !pool.contains(e) {
                pool.push(e.clone());
            }
        }
        // Fisher-Yates dengan LCG sederhana.
        let mut s = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut next = move || {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (s >> 33) as usize
        };
        if pool.len() > 1 {
            for i in (1..pool.len()).rev() {
                let j = next() % (i + 1);
                pool.swap(i, j);
            }
        }
        let n = (self.winners_count as usize).min(pool.len());
        self.winners = pool.into_iter().take(n).collect();
        self.active = false;
        self.winners.clone()
    }
    pub fn coins_per_winner(&self) -> u32 {
        if self.winners.is_empty() {
            0
        } else {
            self.coins / self.winners.len() as u32
        }
    }
}

// --------------------------------------------------------------- settings

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    // Tab 1 — Umum
    pub language: String,
    pub confirm_on_exit: bool,
    pub auto_save: bool,
    pub start_studio_mode: bool,
    pub ui_scale: f32,
    // Tab 2 — Stream
    pub stream_title: String,
    pub stream_category: String,
    pub stream_quality: String,
    pub bitrate_kbps: u32,
    pub encoder: String,
    pub server: String,
    pub stream_key: String,
    pub stream_delay_secs: u32,
    pub audience_18plus: bool,
    // Tab 3 — Output / Rekaman
    pub output_dir: String,
    pub rec_format: String, // "mp4" | "webm"
    pub rec_bitrate_kbps: u32,
    pub rec_fps: u32,
    pub filename_prefix: String,
    pub rec_orientation: String, // "16:9" | "9:16"
    pub rec_same_as_stream: bool,
    pub rec_audio_bitrate_kbps: u32,
    // Tab 4 — Video
    pub canvas_w: u32,
    pub canvas_h: u32,
    pub fps: u32,
    pub scale_filter: String,
    // Tab 6 — Adaptif
    pub auto_bitrate: bool,
    pub gpu_preset: String,
    pub low_latency: bool,
    pub adaptive_resolution: bool,
    pub eco_mode: bool,
    pub game_perf_mode: bool,
    pub replay_buffer_secs: u32,
    pub remote_port: u32,
    pub virtual_cam_enabled: bool,
    // Tab 5 — Audio
    pub sample_rate: u32,
    pub mic_device: String,
    pub desktop_device: String,
    pub monitor_device: String,
    pub master_gain_db: f32,
    pub ducking: bool,
    // Tab 6 — Hotkeys (di dalam aplikasi)
    pub hotkey_live: String,
    pub hotkey_record: String,
    pub hotkey_pause: String,
    pub hotkey_transition: String,
    // Tab 7 — Akun TikTok
    pub tiktok_username: String,
    pub mediasdk_path: String,
    pub auto_reconnect: bool,
    // Tab 8 — Overlay / Chat
    pub chatbox_font_size: f32,
    pub show_gift_banner: bool,
    pub show_viewer_count: bool,
    pub watermark_text: String,
    pub sim_feed_enabled: bool,
    // Tab 9 — Tentang / Update
    pub repo: String,
    pub auto_check_update: bool,
    pub update_channel: String,
    pub skipped_update_version: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: "Bahasa Indonesia".into(),
            confirm_on_exit: false,
            auto_save: true,
            start_studio_mode: false,
            ui_scale: 1.0,
            stream_title: "LIVE AdiLive".into(),
            stream_category: "Obrolan".into(),
            stream_quality: "720p".into(),
            bitrate_kbps: 4500,
            encoder: "x264 (CPU)".into(),
            server: "TikTok (belum terhubung)".into(),
            stream_key: String::new(),
            stream_delay_secs: 0,
            audience_18plus: false,
            output_dir: String::new(), // diisi app: <data_dir>/recordings
            rec_format: "mp4".into(),
            rec_bitrate_kbps: 6000,
            rec_fps: 30,
            filename_prefix: "AdiLive".into(),
            rec_orientation: "16:9".into(),
            rec_same_as_stream: false,
            rec_audio_bitrate_kbps: 128,
            canvas_w: 1280,
            canvas_h: 720,
            fps: 30,
            scale_filter: "Bicubic".into(),
            auto_bitrate: true,
            gpu_preset: "Otomatis (aman)".into(),
            low_latency: true,
            adaptive_resolution: true,
            eco_mode: false,
            game_perf_mode: false,
            replay_buffer_secs: 30,
            remote_port: 8765,
            virtual_cam_enabled: false,
            sample_rate: 48000,
            mic_device: "Mikrofon bawaan".into(),
            desktop_device: "Audio desktop".into(),
            monitor_device: "Headphone".into(),
            master_gain_db: 0.0,
            ducking: true,
            hotkey_live: "Ctrl+L".into(),
            hotkey_record: "Ctrl+R".into(),
            hotkey_pause: "Ctrl+P".into(),
            hotkey_transition: "Ctrl+T".into(),
            tiktok_username: String::new(),
            mediasdk_path: String::new(),
            auto_reconnect: true,
            chatbox_font_size: 14.0,
            show_gift_banner: true,
            show_viewer_count: true,
            watermark_text: "AdiLive".into(),
            sim_feed_enabled: true,
            repo: DEFAULT_REPO.into(),
            auto_check_update: false,
            update_channel: "Stable".into(),
            skipped_update_version: String::new(),
        }
    }
}

pub const SETTINGS_TABS: [&str; 9] = [
    "Umum",
    "Siaran",
    "Keluaran",
    "Audio",
    "Video",
    "Adaptif",
    "Pintasan",
    "Pembaruan",
    "Tentang",
];

// -------------------------------------------------------------- app state

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppState {
    pub scenes: Vec<Scene>,
    pub preview_scene_id: u64,
    pub program_scene_id: u64,
    pub selected_source_id: Option<u64>,
    pub mixer: Vec<AudioChannel>,
    pub settings: Settings,
    pub studio_mode: bool,
    pub transition_kind: String, // Cut | Fade | Slide
    pub transition_ms: u32,
    pub coin_balance: u32,
    pub goody_history: Vec<String>,
    pub pinned_text: String,
    #[serde(default)]
    pub welcomed: bool,
    pub next_id: u64,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new_default()
    }
}

impl AppState {
    pub fn new_default() -> Self {
        let mut st = AppState {
            scenes: Vec::new(),
            preview_scene_id: 0,
            program_scene_id: 0,
            selected_source_id: None,
            mixer: Vec::new(),
            settings: Settings::default(),
            studio_mode: false,
            transition_kind: "Fade".into(),
            transition_ms: 300,
            coin_balance: 1000,
            goody_history: Vec::new(),
            pinned_text: String::new(),
            welcomed: false,
            next_id: 1,
        };
        // Scene 1: LIVE utama
        let s1 = st.alloc_id();
        let mut scene1 = Scene {
            id: s1,
            name: "LIVE Utama".into(),
            sources: Vec::new(),
        };
        for (i, kind) in [
            SourceKind::GameCapture,
            SourceKind::Camera,
            SourceKind::Text,
            SourceKind::Chatbox,
            SourceKind::Color,
        ]
        .into_iter()
        .enumerate()
        {
            let id = st.alloc_id();
            let mut src = Source::new(kind, id, i);
            if kind == SourceKind::GameCapture {
                src.name = "Layar / Game".into();
            }
            if kind == SourceKind::Color {
                src.name = "Bar bawah".into();
            }
            scene1.sources.push(src);
        }
        // Scene 2: ngobrol (kamera besar + chatbox)
        let s2 = st.alloc_id();
        let mut scene2 = Scene {
            id: s2,
            name: "Ngobrol".into(),
            sources: Vec::new(),
        };
        for (i, kind) in [SourceKind::Camera, SourceKind::Chatbox, SourceKind::Text]
            .into_iter()
            .enumerate()
        {
            let id = st.alloc_id();
            let mut src = Source::new(kind, id, i);
            if kind == SourceKind::Camera {
                src.x = 0.30;
                src.y = 0.06;
                src.w = 0.66;
                src.h = 0.86;
            }
            if kind == SourceKind::Text {
                src.text = "Ngobrol santai".into();
            }
            scene2.sources.push(src);
        }
        // Scene 3: jeda / BRB
        let s3 = st.alloc_id();
        let mut scene3 = Scene {
            id: s3,
            name: "Jeda (BRB)".into(),
            sources: Vec::new(),
        };
        for (i, kind) in [SourceKind::Color, SourceKind::Text, SourceKind::Soundboard]
            .into_iter()
            .enumerate()
        {
            let id = st.alloc_id();
            let mut src = Source::new(kind, id, i);
            if kind == SourceKind::Color {
                src.x = 0.0;
                src.y = 0.0;
                src.w = 1.0;
                src.h = 1.0;
                src.color = [18, 20, 30];
                src.name = "Latar jeda".into();
            }
            if kind == SourceKind::Text {
                src.x = 0.18;
                src.y = 0.38;
                src.w = 0.64;
                src.h = 0.20;
                src.text = "Sebentar ya, lagi jeda".into();
                src.font_size = 40.0;
            }
            scene3.sources.push(src);
        }
        st.selected_source_id = scene1.sources.get(1).map(|s| s.id);
        st.scenes = vec![scene1, scene2, scene3];
        st.preview_scene_id = s2;
        st.program_scene_id = s1;
        for (name, dev) in [
            ("Mikrofon", "Mikrofon bawaan"),
            ("Audio Desktop", "Audio desktop"),
            ("Musik / Soundboard", "Soundboard AdiLive"),
            ("Phone Cast", "Phone Cast"),
        ] {
            let id = st.alloc_id();
            st.mixer.push(AudioChannel::new(id, name, dev));
        }
        st
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn scene(&self, id: u64) -> Option<&Scene> {
        self.scenes.iter().find(|s| s.id == id)
    }
    pub fn scene_mut(&mut self, id: u64) -> Option<&mut Scene> {
        self.scenes.iter_mut().find(|s| s.id == id)
    }
    pub fn preview_scene(&self) -> Option<&Scene> {
        self.scene(self.preview_scene_id)
            .or_else(|| self.scenes.first())
    }
    pub fn program_scene(&self) -> Option<&Scene> {
        self.scene(self.program_scene_id)
            .or_else(|| self.scenes.first())
    }

    pub fn add_scene(&mut self) -> u64 {
        let id = self.alloc_id();
        let n = self.scenes.len() + 1;
        self.scenes.push(Scene {
            id,
            name: format!("Scene {n}"),
            sources: Vec::new(),
        });
        self.preview_scene_id = id;
        id
    }

    pub fn duplicate_scene(&mut self, id: u64) -> Option<u64> {
        let orig = self.scene(id)?.clone();
        let new_id = self.alloc_id();
        let mut copy = Scene {
            id: new_id,
            name: format!("{} (salinan)", orig.name),
            sources: Vec::new(),
        };
        for mut src in orig.sources {
            src.id = self.alloc_id();
            copy.sources.push(src);
        }
        let pos = self.scenes.iter().position(|s| s.id == id).unwrap_or(0);
        self.scenes.insert(pos + 1, copy);
        self.preview_scene_id = new_id;
        Some(new_id)
    }

    /// Hapus scene; menolak menghapus scene terakhir. Mengembalikan true bila terhapus.
    pub fn delete_scene(&mut self, id: u64) -> bool {
        if self.scenes.len() <= 1 {
            return false;
        }
        let before = self.scenes.len();
        self.scenes.retain(|s| s.id != id);
        if self.scenes.len() == before {
            return false;
        }
        self.ensure_valid();
        true
    }

    pub fn move_scene(&mut self, id: u64, delta: isize) -> bool {
        move_item(&mut self.scenes, |s| s.id == id, delta)
    }

    pub fn add_source(&mut self, scene_id: u64, kind: SourceKind) -> Option<u64> {
        let id = self.alloc_id();
        let scene = self.scene_mut(scene_id)?;
        let index = scene.sources.len();
        let mut src = Source::new(kind, id, index);
        // Nama unik sederhana: "Kamera 2" bila sudah ada.
        let base = src.name.clone();
        let count = scene.sources.iter().filter(|s| s.name.starts_with(&base)).count();
        if count > 0 {
            src.name = format!("{base} {}", count + 1);
        }
        scene.sources.push(src);
        self.selected_source_id = Some(id);
        Some(id)
    }

    pub fn delete_source(&mut self, scene_id: u64, source_id: u64) -> bool {
        let Some(scene) = self.scene_mut(scene_id) else {
            return false;
        };
        let before = scene.sources.len();
        scene.sources.retain(|s| s.id != source_id);
        if scene.sources.len() == before {
            return false;
        }
        if self.selected_source_id == Some(source_id) {
            self.selected_source_id = None;
        }
        true
    }

    pub fn duplicate_source(&mut self, scene_id: u64, source_id: u64) -> Option<u64> {
        let new_id = self.alloc_id();
        let scene = self.scene_mut(scene_id)?;
        let pos = scene.sources.iter().position(|s| s.id == source_id)?;
        let mut copy = scene.sources[pos].clone();
        copy.id = new_id;
        copy.name = format!("{} (salinan)", copy.name);
        copy.x = (copy.x + 0.03).min(0.95);
        copy.y = (copy.y + 0.03).min(0.95);
        scene.sources.insert(pos + 1, copy);
        self.selected_source_id = Some(new_id);
        Some(new_id)
    }

    pub fn move_source(&mut self, scene_id: u64, source_id: u64, delta: isize) -> bool {
        let Some(scene) = self.scene_mut(scene_id) else {
            return false;
        };
        move_item(&mut scene.sources, |s| s.id == source_id, delta)
    }

    pub fn selected_source(&self, scene_id: u64) -> Option<&Source> {
        let id = self.selected_source_id?;
        self.scene(scene_id)?.sources.iter().find(|s| s.id == id)
    }

    /// Perbaiki referensi yang menggantung (mis. setelah hapus / file lama).
    pub fn ensure_valid(&mut self) {
        if self.scenes.is_empty() {
            *self = AppState::new_default();
            return;
        }
        if self.scene(self.preview_scene_id).is_none() {
            self.preview_scene_id = self.scenes[0].id;
        }
        if self.scene(self.program_scene_id).is_none() {
            self.program_scene_id = self.scenes[0].id;
        }
        if let Some(sel) = self.selected_source_id {
            let exists = self
                .scenes
                .iter()
                .any(|sc| sc.sources.iter().any(|s| s.id == sel));
            if !exists {
                self.selected_source_id = None;
            }
        }
        let max_id = self
            .scenes
            .iter()
            .flat_map(|sc| {
                std::iter::once(sc.id).chain(sc.sources.iter().map(|s| s.id))
            })
            .chain(self.mixer.iter().map(|c| c.id))
            .max()
            .unwrap_or(0);
        if self.next_id <= max_id {
            self.next_id = max_id + 1;
        }
    }
}

fn move_item<T>(v: &mut Vec<T>, pred: impl Fn(&T) -> bool, delta: isize) -> bool {
    let Some(pos) = v.iter().position(|x| pred(x)) else {
        return false;
    };
    let new_pos = pos as isize + delta;
    if new_pos < 0 || new_pos as usize >= v.len() {
        return false;
    }
    v.swap(pos, new_pos as usize);
    true
}

// ------------------------------------------------------------ persistence

/// Folder data: `--data-dir` / env `ADILIVE_DATA_DIR` ditangani pemanggil;
/// di sini default per-OS.
pub fn default_data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("ADILIVE_DATA_DIR") {
        if !d.trim().is_empty() {
            return PathBuf::from(d);
        }
    }
    // Portable build: a portable.txt marker next to the executable keeps
    // settings/recordings in a data/ folder beside it (no install needed).
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("portable.txt").exists() {
                return dir.join("data");
            }
        }
    }
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join(APP_NAME);
        }
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.trim().is_empty() {
            return PathBuf::from(xdg).join("adilive");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".local/share/adilive");
    }
    PathBuf::from(".adilive")
}

pub fn config_path(data_dir: &Path) -> PathBuf {
    data_dir.join("adilive.json")
}

pub fn save_state(state: &AppState, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("gagal membuat folder {}: {e}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(state)
        .map_err(|e| format!("gagal serialisasi JSON: {e}"))?;
    // Tulis ke file sementara lalu rename agar tidak korup bila crash.
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| format!("gagal menulis {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path)
        .map_err(|e| format!("gagal menyimpan {}: {e}", path.display()))?;
    Ok(())
}

/// Ok(None) = file belum ada. Err = file ada tapi rusak (pemanggil membackup).
pub fn load_state(path: &Path) -> Result<Option<AppState>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("gagal membaca {}: {e}", path.display()))?;
    let mut state: AppState = serde_json::from_str(&text)
        .map_err(|e| format!("JSON rusak di {}: {e}", path.display()))?;
    state.ensure_valid();
    Ok(Some(state))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_state_valid() {
        let st = AppState::new_default();
        assert_eq!(st.scenes.len(), 3);
        assert!(st.preview_scene().is_some());
        assert!(st.program_scene().is_some());
        assert_eq!(st.mixer.len(), 4);
        assert_eq!(SETTINGS_TABS.len(), 9);
        assert_eq!(SourceKind::all().len(), 12);
    }

    #[test]
    fn scene_and_source_crud() {
        let mut st = AppState::new_default();
        let sid = st.add_scene();
        assert_eq!(st.scenes.len(), 4);
        let src = st.add_source(sid, SourceKind::Camera).unwrap();
        let src2 = st.add_source(sid, SourceKind::Camera).unwrap();
        assert_ne!(src, src2);
        // nama unik
        let names: Vec<_> = st
            .scene(sid)
            .unwrap()
            .sources
            .iter()
            .map(|s| s.name.clone())
            .collect();
        assert_eq!(names, vec!["Kamera".to_string(), "Kamera 2".to_string()]);
        assert!(st.move_source(sid, src2, -1));
        assert_eq!(st.scene(sid).unwrap().sources[0].id, src2);
        assert!(!st.move_source(sid, src2, -1)); // sudah paling atas
        let dup = st.duplicate_source(sid, src).unwrap();
        assert_eq!(st.scene(sid).unwrap().sources.len(), 3);
        assert!(st.delete_source(sid, dup));
        let scene_dup = st.duplicate_scene(sid).unwrap();
        assert_eq!(st.scenes.len(), 5);
        assert!(st.delete_scene(scene_dup));
        assert!(st.delete_scene(sid));
        // tidak boleh hapus scene terakhir
        while st.scenes.len() > 1 {
            let id = st.scenes[0].id;
            assert!(st.delete_scene(id));
        }
        let last = st.scenes[0].id;
        assert!(!st.delete_scene(last));
        st.ensure_valid();
        assert!(st.program_scene().is_some());
    }

    #[test]
    fn persistence_roundtrip() {
        let dir = std::env::temp_dir().join(format!("adilive-test-{}", std::process::id()));
        let path = config_path(&dir);
        let mut st = AppState::new_default();
        st.settings.stream_title = "Tes judul".into();
        st.coin_balance = 777;
        save_state(&st, &path).unwrap();
        let loaded = load_state(&path).unwrap().unwrap();
        assert_eq!(loaded.settings.stream_title, "Tes judul");
        assert_eq!(loaded.coin_balance, 777);
        assert_eq!(loaded.scenes.len(), st.scenes.len());
        // file rusak -> Err, bukan panic
        std::fs::write(&path, "{bukan json").unwrap();
        assert!(load_state(&path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn goody_draw_unique_and_deterministic() {
        let mut bag = GoodyBag {
            active: true,
            coins: 300,
            winners_count: 2,
            duration_secs: 60,
            entries: vec!["a".into(), "b".into(), "a".into(), "c".into()],
            winners: Vec::new(),
        };
        let w1 = bag.draw(42);
        assert_eq!(w1.len(), 2);
        assert_ne!(w1[0], w1[1]);
        assert!(!bag.active);
        assert_eq!(bag.coins_per_winner(), 150);
        let mut bag2 = bag.clone();
        bag2.active = true;
        assert_eq!(bag2.draw(42), w1);
    }

    #[test]
    fn monitor_cycle_and_gain() {
        assert_eq!(MonitorMode::Off.next(), MonitorMode::MonitorOnly);
        assert_eq!(
            MonitorMode::MonitorAndOutput.next(),
            MonitorMode::Off
        );
        let mut ch = AudioChannel::new(1, "Mic", "dev");
        assert!((ch.gain_linear() - 1.0).abs() < 0.001);
        ch.muted = true;
        assert_eq!(ch.gain_linear(), 0.0);
    }
}
