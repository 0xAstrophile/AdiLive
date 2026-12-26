//! Cek pembaruan AdiLive dari GitHub Releases.
//!
//! Memakai `curl` sistem (tersedia di Linux & Windows 10+) agar tidak perlu
//! dependensi TLS tambahan. Bila repo/rilis belum ada, error ditampilkan apa
//! adanya — tidak dikarang seolah sudah versi terbaru.

use std::cmp::Ordering;
use std::process::Command;

#[derive(Clone, Debug, Default)]
pub struct ReleaseInfo {
    pub tag: String,
    pub name: String,
    pub html_url: String,
    pub published_at: String,
    pub notes: String,
}

/// Repo harus berbentuk `owner/name` dengan karakter aman.
pub fn valid_repo(repo: &str) -> bool {
    let mut parts = repo.trim().split('/');
    let (Some(owner), Some(name), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let ok = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    ok(owner) && ok(name)
}

pub fn releases_page(repo: &str) -> String {
    format!("https://github.com/{}/releases", repo.trim())
}

pub fn parse_release(json: &str) -> Result<ReleaseInfo, String> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("respons GitHub bukan JSON valid: {e}"))?;
    let get = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let tag = get("tag_name");
    if tag.is_empty() {
        let msg = get("message");
        return Err(if msg.is_empty() {
            "respons GitHub tidak berisi tag rilis".to_string()
        } else {
            format!("GitHub: {msg}")
        });
    }
    Ok(ReleaseInfo {
        tag,
        name: get("name"),
        html_url: get("html_url"),
        published_at: get("published_at"),
        notes: get("body"),
    })
}

/// Bandingkan versi semver sederhana: "v1.2.0" vs "1.0.0".
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    fn parts(s: &str) -> Vec<u64> {
        s.trim()
            .trim_start_matches(['v', 'V'])
            .split(['.', '-', '+'])
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect()
    }
    let (pa, pb) = (parts(a), parts(b));
    for i in 0..pa.len().max(pb.len()) {
        let (x, y) = (
            pa.get(i).copied().unwrap_or(0),
            pb.get(i).copied().unwrap_or(0),
        );
        match x.cmp(&y) {
            Ordering::Equal => continue,
            other => return other,
        }
    }
    Ordering::Equal
}

/// GET releases/latest. Blocking — panggil dari thread latar.
pub fn check_latest(repo: &str) -> Result<ReleaseInfo, String> {
    let repo = repo.trim();
    if !valid_repo(repo) {
        return Err(format!(
            "format repo tidak valid: '{repo}' (harus owner/nama, mis. {})",
            crate::model::DEFAULT_REPO
        ));
    }
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let curl = if cfg!(windows) { "curl.exe" } else { "curl" };
    let output = Command::new(curl)
        .args([
            "-fsSL",
            "--max-time",
            "20",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            concat!("User-Agent: AdiLive/", env!("CARGO_PKG_VERSION")),
            &url,
        ])
        .output()
        .map_err(|e| format!("gagal menjalankan curl (cek pembaruan butuh curl): {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let hint = if stderr.contains("404") {
            " — repo/rilis belum ditemukan di GitHub (mungkin repo AdiLive belum dibuat atau belum ada rilis)"
        } else {
            ""
        };
        return Err(format!(
            "cek pembaruan gagal (curl {}): {}{hint}",
            output.status,
            stderr.trim()
        ));
    }
    parse_release(&String::from_utf8_lossy(&output.stdout))
}

/// Buka URL di browser bawaan sistem.
pub fn open_url(url: &str) -> Result<(), String> {
    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", "", url]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("gagal membuka browser: {e}"))
}

/// Buka folder di file manager sistem.
pub fn open_folder(path: &std::path::Path) -> Result<(), String> {
    open_url(&path.to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare() {
        assert_eq!(compare_versions("v1.0.0", "1.0.0"), Ordering::Equal);
        assert_eq!(compare_versions("v1.1.0", "1.0.9"), Ordering::Greater);
        assert_eq!(compare_versions("0.9.9", "1.0.0"), Ordering::Less);
        assert_eq!(compare_versions("v2", "1.9.9"), Ordering::Greater);
    }

    #[test]
    fn repo_validation() {
        assert!(valid_repo("0xAstrophile/AdiLive"));
        assert!(!valid_repo("AdiLive"));
        assert!(!valid_repo("a/b/c"));
        assert!(!valid_repo("a b/c"));
        assert!(!valid_repo(""));
    }

    #[test]
    fn parse_release_json() {
        let json = r#"{"tag_name":"v1.1.0","name":"AdiLive 1.1","html_url":"https://github.com/x/y/releases/tag/v1.1.0","published_at":"2026-12-26T00:00:00Z","body":"catatan"}"#;
        let r = parse_release(json).unwrap();
        assert_eq!(r.tag, "v1.1.0");
        assert_eq!(r.name, "AdiLive 1.1");
        assert!(parse_release(r#"{"message":"Not Found"}"#).is_err());
        assert!(parse_release("bukan json").is_err());
    }
}
