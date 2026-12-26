//! Web Remote / Local Remote Control API: token-protected HTTP server
//! on the LAN so a phone browser can switch scenes, mute, record,
//! stream, save replay and trigger soundboard pads. Own implementation
//! (std TcpListener, no framework). Token is per-session, shown as QR
//! in Tools > Web Remote; requests without it are rejected.

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub struct RemoteState {
    pub scenes: Vec<String>,
    pub active_scene: usize,
    pub streaming: bool,
    pub recording: bool,
    pub mic_muted: bool,
    pub desktop_muted: bool,
    pub viewers: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RemoteAction {
    SwitchScene(usize),
    ToggleMicMute,
    ToggleDesktopMute,
    ToggleRecord,
    ToggleStream,
    SaveReplay,
    SoundPad(usize),
    Transition,
    TogglePauseLive,
    ToggleStudioMode,
    SoundboardStopAll,
    CounterIncrement,
}

pub struct WebRemote {
    stop: Arc<AtomicBool>,
    pub port: u16,
    pub token: String,
    pub state: Arc<Mutex<RemoteState>>,
    pub actions: Arc<Mutex<Vec<RemoteAction>>>,
}

pub fn generate_token() -> String {
    // 128-bit session token from the OS CSPRNG (getrandom), hex
    // encoded. Never derive it from time/pid: the remote can start
    // a stream, so the token must be unguessable on the LAN. If the
    // OS RNG is unavailable there is no safe fallback — fail closed
    // by refusing to start rather than minting a weak token.
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("OS CSPRNG unavailable for Web Remote token");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Constant-time token comparison: the loop always scans the full
/// expected token, so response timing does not leak how many
/// leading characters of a guessed token were correct.
pub fn token_matches(provided: Option<&str>, expected: &str) -> bool {
    let Some(provided) = provided else {
        return false;
    };
    let (p, e) = (provided.as_bytes(), expected.as_bytes());
    let mut diff: u8 = if p.len() == e.len() { 0 } else { 1 };
    for i in 0..e.len() {
        diff |= p.get(i).copied().unwrap_or(0) ^ e[i];
    }
    diff == 0
}

const PAGE: &str = r#"<!doctype html><html><head><meta name="viewport" content="width=device-width,initial-scale=1">
<title>AdiLive Remote</title><style>
body{background:#0d1017;color:#e2e8f0;font-family:sans-serif;margin:16px}
button{background:#1c2230;color:#e2e8f0;border:1px solid #2a3244;border-radius:10px;
padding:14px;margin:4px;font-size:16px;min-width:44%}
button.on{background:#2563eb}.red{background:#dc2626}
</style></head><body><h2>AdiLive Remote</h2><div id="st"></div><div id="sc"></div>
<div><button onclick="act('transition')">Transition</button>
<button onclick="act('mic')">Mic Mute</button>
<button onclick="act('desktop')">Desktop Mute</button>
<button class="red" onclick="act('stream')">Stream</button>
<button onclick="act('record')">Record</button>
<button onclick="act('replay')">Save Replay</button><button onclick="act('pause')">Pause LIVE</button><button onclick="act('studio')">Studio Mode</button><button onclick="act('stop_pads')">Stop Soundboard</button><button onclick="act('counter')">Counter +1</button></div>
<div id="pads"></div>
<script>
const q=new URLSearchParams(location.search);const tok=q.get('token')||'';
async function act(a,extra){await fetch('/api/'+a+'?token='+tok+(extra||''),{method:'POST'});refresh()}
async function refresh(){const r=await fetch('/api/state?token='+tok);const s=await r.json();
document.getElementById('st').textContent=(s.streaming?'LIVE ':'Offline ')+(s.recording?'REC ':'')+'Viewers '+s.viewers;
document.getElementById('sc').innerHTML=s.scenes.map((n,i)=>'<button class="'+(i==s.active?'on':'')+'" onclick="act(\'scene\',\'&i='+i+'\')">'+n+'</button>').join('');
document.getElementById('pads').innerHTML=Array.from({length:12},(_,i)=>'<button onclick="act(\'pad\',\'&i='+i+'\')">Pad '+(i+1)+'</button>').join('');}
refresh();setInterval(refresh,2000);
</script></body></html>"#;

impl WebRemote {
    pub fn start(port: u16) -> Result<Self, String> {
        let listener = std::net::TcpListener::bind(("0.0.0.0", port))
            .map_err(|e| format!("Web Remote bind {port} failed: {e}"))?;
        listener.set_nonblocking(true).ok();
        let port = listener.local_addr().map(|a| a.port()).unwrap_or(port);
        let token = generate_token();
        let state = Arc::new(Mutex::new(RemoteState::default()));
        let actions = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        {
            let (state, actions, stop, token) =
                (state.clone(), actions.clone(), stop.clone(), token.clone());
            std::thread::spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            handle(&mut stream, &token, &state, &actions);
                        }
                        Err(_) => std::thread::sleep(std::time::Duration::from_millis(40)),
                    }
                }
            });
        }
        Ok(Self {
            stop,
            port,
            token,
            state,
            actions,
        })
    }
    pub fn url(&self) -> String {
        format!(
            "http://{}:{}/remote?token={}",
            crate::extras::local_ip(),
            self.port,
            self.token
        )
    }
    pub fn drain_actions(&self) -> Vec<RemoteAction> {
        std::mem::take(&mut *self.actions.lock().unwrap())
    }
    pub fn stop(self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

fn handle(
    stream: &mut std::net::TcpStream,
    token: &str,
    state: &Arc<Mutex<RemoteState>>,
    actions: &Arc<Mutex<Vec<RemoteAction>>>,
) {
    stream
        .set_read_timeout(Some(std::time::Duration::from_millis(800)))
        .ok();
    let mut buf = [0u8; 8192];
    let n = stream.read(&mut buf).unwrap_or(0);
    if n == 0 {
        return;
    }
    let req = String::from_utf8_lossy(&buf[..n]).to_string();
    let first = req.lines().next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("/");
    let (route, query) = match path.split_once('?') {
        Some((r, q)) => (r, q),
        None => (path, ""),
    };
    let param = |key: &str| -> Option<String> {
        query.split('&').find_map(|kv| {
            let (k, v) = kv.split_once('=')?;
            (k == key).then(|| v.to_string())
        })
    };
    let respond = |stream: &mut std::net::TcpStream, code: u32, ctype: &str, body: &str| {
        let _ = write!(
            stream,
            "HTTP/1.1 {code} OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
    };
    if !token_matches(param("token").as_deref(), token) {
        respond(stream, 401, "text/plain", "unauthorized: token required");
        return;
    }
    match (method, route) {
        ("GET", "/remote") | ("GET", "/") => respond(stream, 200, "text/html", PAGE),
        ("GET", "/api/state") => {
            let s = state.lock().unwrap();
            let body = serde_json::json!({
                "scenes": s.scenes, "active": s.active_scene,
                "streaming": s.streaming, "recording": s.recording,
                "mic_muted": s.mic_muted, "desktop_muted": s.desktop_muted,
                "viewers": s.viewers,
            })
            .to_string();
            respond(stream, 200, "application/json", &body);
        }
        ("POST", route) if route.starts_with("/api/") => {
            let i: usize = param("i").and_then(|v| v.parse().ok()).unwrap_or(0);
            let action = match &route[5..] {
                "scene" => Some(RemoteAction::SwitchScene(i)),
                "mic" => Some(RemoteAction::ToggleMicMute),
                "desktop" => Some(RemoteAction::ToggleDesktopMute),
                "record" => Some(RemoteAction::ToggleRecord),
                "stream" => Some(RemoteAction::ToggleStream),
                "replay" => Some(RemoteAction::SaveReplay),
                "pad" => Some(RemoteAction::SoundPad(i)),
                "transition" => Some(RemoteAction::Transition),
                "pause" => Some(RemoteAction::TogglePauseLive),
                "studio" => Some(RemoteAction::ToggleStudioMode),
                "stop_pads" => Some(RemoteAction::SoundboardStopAll),
                "counter" => Some(RemoteAction::CounterIncrement),
                _ => None,
            };
            match action {
                Some(a) => {
                    actions.lock().unwrap().push(a);
                    respond(stream, 200, "application/json", "{\"ok\":true}");
                }
                None => respond(stream, 404, "text/plain", "unknown action"),
            }
        }
        _ => respond(stream, 404, "text/plain", "not found"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn http(port: u16, req: &str) -> String {
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(req.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    #[test]
    fn token_is_128_bit_hex_and_unique() {
        let a = generate_token();
        let b = generate_token();
        assert_eq!(a.len(), 32, "128 bits as hex: {a}");
        assert!(a
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        assert_ne!(a, b, "CSPRNG tokens must not repeat");
        assert!(token_matches(Some(&a), &a));
        assert!(!token_matches(Some(&b), &a));
        assert!(!token_matches(None, &a));
        assert!(!token_matches(Some(""), &a));
        // Same prefix, wrong tail / wrong length: still rejected.
        let mut wrong = a.clone();
        wrong.replace_range(31..32, if a.ends_with('0') { "1" } else { "0" });
        assert!(!token_matches(Some(&wrong), &a));
        assert!(!token_matches(Some(&a[..31]), &a));
        assert!(!token_matches(Some(&format!("{a}0")), &a));
    }

    #[test]
    fn web_remote_token_and_actions() {
        let remote = WebRemote::start(0).unwrap();
        let port = remote.port;
        {
            let mut st = remote.state.lock().unwrap();
            st.scenes = vec!["Main".into(), "BRB".into()];
        }
        // no token -> 401
        let r = http(port, "GET /api/state HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(r.contains("401"), "{r}");
        // state with token
        let r = http(
            port,
            &format!(
                "GET /api/state?token={} HTTP/1.1\r\nHost: x\r\n\r\n",
                remote.token
            ),
        );
        assert!(r.contains("Main"), "{r}");
        // action
        let r = http(
            port,
            &format!(
                "POST /api/scene?token={}&i=1 HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\n\r\n",
                remote.token
            ),
        );
        assert!(r.contains("ok"), "{r}");
        assert_eq!(remote.drain_actions(), vec![RemoteAction::SwitchScene(1)]);
        remote.stop();
    }
}
