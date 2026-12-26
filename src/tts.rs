//! Ardi-only TTS extracted from extras.rs.

use std::sync::{Arc, Mutex};

// ================= TTS =================
// Only voice: Edge TTS id-ID-ArdiNeural at rate +10% (Adi's voice).
// No SAPI/espeak/robot fallback: on failure nothing is spoken and
// the AI Host status line reports the error for a retry.

pub struct TtsQueue {
    tx: std::sync::mpsc::Sender<String>,
    pub spoken: Arc<Mutex<u64>>,
}
impl TtsQueue {
    pub fn start(_audio: crate::audio::SharedAudio) -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let spoken = Arc::new(Mutex::new(0u64));
        {
            let spoken = spoken.clone();
            std::thread::spawn(move || {
                while let Ok(text) = rx.recv() {
                    // Retry once on transient Edge/network failure,
                    // then stay silent rather than use another voice.
                    for _ in 0..2 {
                        if speak_ardi(&text).is_ok() {
                            *spoken.lock().unwrap() += 1;
                            break;
                        }
                    }
                }
            });
        }
        Self { tx, spoken }
    }
    pub fn speak(&self, text: &str) {
        let clean: String = text.chars().take(220).collect();
        if !clean.trim().is_empty() {
            let _ = self.tx.send(clean);
        }
    }
}

pub fn tts_available() -> bool {
    teddy_engine_dir().is_some()
}

fn teddy_engine_dir() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().unwrap_or_default();
    let base = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    [
        base.join("adi-ai"),
        std::path::PathBuf::from("packaging/adi-ai"),
    ]
    .into_iter()
    .find(|d| d.join("src/cek-suara.js").exists())
}

/// Speak one phrase with Ardi only, via the bundled AI Host engine
/// (which locks voice id-ID-ArdiNeural, rate +10%, full level, and
/// plays to the desktop output captured by WASAPI loopback).
pub fn speak_ardi(text: &str) -> Result<(), String> {
    let dir = teddy_engine_dir().ok_or("AI Host engine not found")?;
    let node = if dir.join("node.exe").exists() {
        dir.join("node.exe")
    } else {
        std::path::PathBuf::from("node")
    };
    let out = std::process::Command::new(node)
        .arg("src/cek-suara.js")
        .arg(text)
        .current_dir(&dir)
        .env("TTS_VOICE", "id-ID-ArdiNeural")
        .output()
        .map_err(|e| format!("Ardi TTS launch failed: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "Ardi TTS failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}
