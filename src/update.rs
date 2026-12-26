//! Verified self-update: check GitHub Releases, compare versions,
//! download the Setup asset and only hand it to the installer after
//! (1) the release's SHA256SUMS.txt carries a valid minisign
//! signature from the embedded AdiLive release key, and (2) the
//! installer's SHA256 matches that signed SHA256SUMS.txt. A missing
//! or invalid signature, or a mismatched download, is refused and
//! the partial file deleted, never executed.

use std::path::PathBuf;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_API_PATH: &str = "/repos/0xAstrophile/AdiLive/releases/latest";
/// Separate download caps: the release JSON uses the platform client's
/// 8 MiB cap, SHA256SUMS.txt is tiny, and the installer streams to a
/// file under a 64 MiB cap (current installer ~18.6 MiB). Before
/// 1.0.11 the installer went through the 8 MiB JSON path and every
/// update failed with "Platform response too large".
pub const SUMS_CAP_BYTES: u64 = 64 * 1024;
/// AdiLive release signing public key (minisign format, key id
/// CB2707F0A9ED1385; same key as `minisign.pub` in the repo root).
/// SHA256SUMS.txt is only trusted when SHA256SUMS.txt.minisig from
/// the same release verifies against this key. The private key is
/// kept outside the repo; releases are signed with
/// `packaging/sign-release.py`.
pub const MINISIGN_PUBLIC_KEY: &str = "RWSFE+2p8Acny0zegMtbuc5XbyWbUzgF77T25c4/IuBK5cvRd/e6PG3Z";
pub const INSTALLER_CAP_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: String,
    pub setup_url: String,
    pub setup_name: String,
    pub sums_url: String,
    pub sums_sig_url: String,
    pub html_url: String,
}

pub fn parse_version(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches('v')
        .split(|c: char| c == '.' || c == '-' || c == '+')
        .filter_map(|p| p.parse::<u64>().ok())
        .collect()
}

/// true when `candidate` is strictly newer than `current`.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    let a = parse_version(candidate);
    let b = parse_version(current);
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

pub fn parse_release_json(json: &serde_json::Value) -> Result<ReleaseInfo, String> {
    let tag = json["tag_name"]
        .as_str()
        .ok_or("release has no tag")?
        .to_owned();
    let mut setup_url = String::new();
    let mut setup_name = String::new();
    let mut sums_url = String::new();
    let mut sums_sig_url = String::new();
    if let Some(assets) = json["assets"].as_array() {
        for a in assets {
            let name = a["name"].as_str().unwrap_or("");
            let url = a["browser_download_url"].as_str().unwrap_or("");
            if name == "AdiLive-Setup.exe" {
                setup_url = url.to_owned();
                setup_name = name.to_owned();
            } else if name == "SHA256SUMS.txt" {
                sums_url = url.to_owned();
            } else if name == "SHA256SUMS.txt.minisig" {
                sums_sig_url = url.to_owned();
            }
        }
    }
    if setup_url.is_empty() {
        return Err("latest release has no AdiLive-Setup.exe asset".into());
    }
    Ok(ReleaseInfo {
        version: tag.trim_start_matches('v').to_owned(),
        tag,
        setup_url,
        setup_name,
        sums_url,
        sums_sig_url,
        html_url: json["html_url"].as_str().unwrap_or("").to_owned(),
    })
}

/// Parse `SHA256SUMS.txt` content, return expected hash for `name`.
pub fn expected_hash(sums: &str, name: &str) -> Option<String> {
    for line in sums.lines() {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let file = parts.next().unwrap_or("").trim_start_matches('*');
        if file == name && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(hash.to_lowercase());
        }
    }
    None
}

pub fn verify_bytes(bytes: &[u8], expected_hex: &str) -> bool {
    sha256_hex(bytes) == expected_hex.to_lowercase()
}

// ---- SHA-256 via the audited `sha2` crate (RustCrypto) ----

/// Incremental SHA-256 so a streamed installer is hashed while it is
/// written, never held whole in memory.
pub struct Sha256 {
    inner: sha2::Sha256,
}

impl Sha256 {
    pub fn new() -> Self {
        use sha2::Digest as _;
        Self {
            inner: sha2::Sha256::new(),
        }
    }

    pub fn update(&mut self, data: &[u8]) {
        use sha2::Digest as _;
        self.inner.update(data);
    }

    pub fn finalize_hex(self) -> String {
        use sha2::Digest as _;
        self.inner
            .finalize()
            .iter()
            .map(|v| format!("{v:02x}"))
            .collect()
    }
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl std::io::Write for Sha256 {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.update(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Writer that tees bytes to a file and the running hash together.
struct TeeWriter<'a> {
    file: std::fs::File,
    hasher: &'a mut Sha256,
}
impl std::io::Write for TeeWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.file.write(buf)?;
        self.hasher.update(&buf[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize_hex()
}

/// Split an https URL into (host, path). Host may carry no port;
/// GitHub asset URLs never do.
fn split_https(url: &str) -> Result<(String, String), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| format!("update URL is not https: {url}"))?;
    Ok(match rest.split_once('/') {
        Some((h, p)) => (h.to_owned(), format!("/{p}")),
        None => (rest.to_owned(), "/".into()),
    })
}

/// Stream `url` (https, follows redirects to the asset CDN) into
/// `out` under a hard byte cap. Returns bytes written.
fn download_to(url: &str, max_bytes: u64, out: &mut dyn std::io::Write) -> Result<u64, String> {
    let mut current = url.to_owned();
    for _ in 0..4 {
        let (host, path) = split_https(&current)?;
        let outcome = crate::platform::https_download(
            &host,
            &path,
            &[("Accept".into(), "application/octet-stream".into())],
            max_bytes,
            out,
        )?;
        if (300..400).contains(&outcome.status) {
            if let Some(loc) = outcome.headers.get("location") {
                current = loc.clone();
                continue;
            }
            return Err(format!(
                "download redirect without Location (HTTP {})",
                outcome.status
            ));
        }
        if outcome.status != 200 {
            return Err(format!("download failed: HTTP {}", outcome.status));
        }
        return Ok(outcome.bytes_written);
    }
    Err("too many redirects downloading update".into())
}

pub fn check_latest() -> Result<ReleaseInfo, String> {
    let resp = crate::platform::https_request(
        "GET",
        "api.github.com",
        RELEASES_API_PATH,
        &[("Accept".into(), "application/vnd.github+json".into())],
        None,
    )?;
    if resp.status != 200 {
        return Err(format!("GitHub update check failed: HTTP {}", resp.status));
    }
    parse_release_json(&resp.json()?)
}

/// Verify the minisign signature (`SHA256SUMS.txt.minisig` content)
/// over the exact SHA256SUMS.txt bytes, against the embedded
/// release public key. Prehashed ("ED") signatures only, as
/// produced by `packaging/sign-release.py`; legacy mode is refused.
pub fn verify_sums_signature(sums: &[u8], signature_text: &str) -> Result<(), String> {
    verify_sums_signature_with_key(sums, signature_text, MINISIGN_PUBLIC_KEY)
}

fn verify_sums_signature_with_key(
    sums: &[u8],
    signature_text: &str,
    public_key_b64: &str,
) -> Result<(), String> {
    let public_key = minisign_verify::PublicKey::from_base64(public_key_b64)
        .map_err(|e| format!("embedded release public key is invalid: {e:?}"))?;
    let signature = minisign_verify::Signature::decode(signature_text)
        .map_err(|e| format!("SHA256SUMS.txt.minisig is malformed: {e:?}"))?;
    public_key.verify(sums, &signature, false).map_err(|e| {
        format!("SHA256SUMS.txt signature verification failed ({e:?}); refusing update")
    })
}

/// Download + verify the Setup asset, streaming it to a `.part` file
/// while hashing. On success returns the verified installer path in
/// the temp folder; on any mismatch/over-cap/truncation the partial
/// file is removed and an error returned. Never executes anything.
pub fn download_verified_setup(info: &ReleaseInfo) -> Result<PathBuf, String> {
    if info.sums_url.is_empty() {
        return Err("release has no SHA256SUMS.txt; refusing unverified update".into());
    }
    if info.sums_sig_url.is_empty() {
        return Err("release has no SHA256SUMS.txt.minisig; refusing unsigned update".into());
    }
    let mut sums_bytes = Vec::new();
    download_to(&info.sums_url, SUMS_CAP_BYTES, &mut sums_bytes)?;
    let mut sig_bytes = Vec::new();
    download_to(&info.sums_sig_url, SUMS_CAP_BYTES, &mut sig_bytes)?;
    let sig_text = String::from_utf8(sig_bytes)
        .map_err(|_| "SHA256SUMS.txt.minisig is not valid UTF-8".to_string())?;
    // Authenticate the sums file BEFORE trusting any hash inside it.
    verify_sums_signature(&sums_bytes, &sig_text)?;
    let sums = String::from_utf8_lossy(&sums_bytes).into_owned();
    let expected = expected_hash(&sums, &info.setup_name)
        .ok_or("SHA256SUMS.txt has no entry for the Setup asset")?;
    let path = std::env::temp_dir().join(format!("AdiLive-Setup-{}.exe", info.version));
    let part = path.with_extension("exe.part");
    let result = (|| -> Result<String, String> {
        let file =
            std::fs::File::create(&part).map_err(|e| format!("could not save update: {e}"))?;
        let mut hasher = Sha256::new();
        {
            let mut tee = TeeWriter {
                file,
                hasher: &mut hasher,
            };
            download_to(&info.setup_url, INSTALLER_CAP_BYTES, &mut tee)?;
            use std::io::Write as _;
            tee.flush()
                .map_err(|e| format!("could not save update: {e}"))?;
        }
        Ok(hasher.finalize_hex())
    })();
    let actual = match result {
        Ok(a) => a,
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
    };
    if actual != expected {
        let _ = std::fs::remove_file(&part);
        return Err(format!(
            "SHA256 mismatch for {} (expected {expected}); update refused",
            info.setup_name
        ));
    }
    std::fs::rename(&part, &path).map_err(|e| format!("could not save update: {e}"))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sha256_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(&vec![b'a'; 1_000_000]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }
    #[test]
    fn sha256_incremental_matches_one_shot() {
        // Streamed installer hashing: odd-sized chunks, >8 MiB total.
        let data: Vec<u8> = (0..(9 * 1024 * 1024 + 37))
            .map(|i| (i % 251) as u8)
            .collect();
        let mut h = Sha256::new();
        for chunk in data.chunks(65_537) {
            h.update(chunk);
        }
        assert_eq!(h.finalize_hex(), sha256_hex(&data));
        assert!(INSTALLER_CAP_BYTES > 18 * 1024 * 1024);
        assert!(SUMS_CAP_BYTES < INSTALLER_CAP_BYTES);
    }
    #[test]
    fn version_compare() {
        assert!(is_newer("v1.0.4", "1.0.3"));
        assert!(is_newer("1.1.0", "1.0.9"));
        assert!(!is_newer("1.0.3", "1.0.3"));
        assert!(!is_newer("1.0.2", "1.0.3"));
    }
    #[test]
    fn release_parse_and_sums() {
        let json = serde_json::json!({
            "tag_name": "v1.0.4",
            "html_url": "https://github.com/0xAstrophile/AdiLive/releases/tag/v1.0.4",
            "assets": [
                {"name": "AdiLive-Setup.exe", "browser_download_url": "https://example.invalid/setup"},
                {"name": "SHA256SUMS.txt", "browser_download_url": "https://example.invalid/sums"},
                {"name": "SHA256SUMS.txt.minisig", "browser_download_url": "https://example.invalid/sums.minisig"}
            ]
        });
        let info = parse_release_json(&json).unwrap();
        assert_eq!(info.version, "1.0.4");
        assert_eq!(info.sums_url, "https://example.invalid/sums");
        assert_eq!(info.sums_sig_url, "https://example.invalid/sums.minisig");
        let sums = format!(
            "{}  AdiLive-Setup.exe\n{}  other.zip\n",
            "a".repeat(64),
            "b".repeat(64)
        );
        assert_eq!(
            expected_hash(&sums, "AdiLive-Setup.exe"),
            Some("a".repeat(64))
        );
        assert!(expected_hash(&sums, "missing.exe").is_none());
        assert!(!verify_bytes(b"tampered", &"a".repeat(64)));
    }
    /// Signature made by packaging/sign-release.py with the real
    /// release key over the sample sums below; proves the embedded
    /// public key, the script, and minisign-verify all agree.
    const SIGNED_SUMS: &str = concat!(
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "  AdiLive-Setup.exe\n"
    );
    const SIGNED_SUMS_SIG: &str = "untrusted comment: signature from AdiLive release signing key\nRUSFE+2p8Acny5vfEre7809y0nGvfOYnrF6tNQ/evIbiS9mTdCv2Zx0BYaFruZScTRAT+2SbyKoE/PzbgUI5dt6K+aVkPPIzfw8=\ntrusted comment: timestamp:1798280648\tfile:SHA256SUMS.txt\thashed\n3BpzkKO8cNPC3LWqmdB160M5zLOXhXjEHirP4k8xogLyRuJ1oZ4BwifvGkEXNPFQK99CkMx367y09MY2h5D1Bg==\n";

    #[test]
    fn minisign_signature_valid_and_tamper_rejected() {
        verify_sums_signature(SIGNED_SUMS.as_bytes(), SIGNED_SUMS_SIG)
            .expect("valid signature must verify");
        // Tampered sums (attacker swaps the installer hash).
        let tampered = SIGNED_SUMS.replacen('a', "b", 1);
        assert!(verify_sums_signature(tampered.as_bytes(), SIGNED_SUMS_SIG).is_err());
        // Tampered signature bytes.
        let bad_sig = SIGNED_SUMS_SIG.replacen("RUSFE", "RUSFF", 1);
        assert!(verify_sums_signature(SIGNED_SUMS.as_bytes(), &bad_sig).is_err());
        // Missing / garbage signature: refused, never trusted.
        assert!(verify_sums_signature(SIGNED_SUMS.as_bytes(), "").is_err());
        assert!(verify_sums_signature(SIGNED_SUMS.as_bytes(), "not a signature").is_err());
        // A different (valid-format) public key must not verify it.
        assert!(verify_sums_signature_with_key(
            SIGNED_SUMS.as_bytes(),
            SIGNED_SUMS_SIG,
            "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3",
        )
        .is_err());
    }

    #[test]
    fn embedded_key_matches_repo_minisign_pub() {
        let pub_file = include_str!("../minisign.pub");
        assert!(
            pub_file.lines().any(|l| l.trim() == MINISIGN_PUBLIC_KEY),
            "minisign.pub must carry the embedded release key"
        );
        minisign_verify::PublicKey::from_base64(MINISIGN_PUBLIC_KEY).expect("embedded key parses");
    }
}
