# Changelog

All notable changes to AdiLive are documented here, newest first.
The release workflow and `packaging/gh_release_adilive.py` read the
section matching the release version from this file.

## [1.4.19]

Adi AI voice reaches the LIVE digitally, natural intonation, and
viewers are addressed by username only.

- Root cause of the silent LIVE: Ardi was played to the Windows
  desktop output and captured back through WASAPI loopback, so a
  muted/low Desktop Audio channel or a different output device
  meant viewers heard nothing. Now the overlay plays the Ardi MP3
  digitally and AdiLive captures that page audio straight into
  the mixer/stream (new Adi AI Voice meter in the Audio Mixer).
  Desktop Audio mute/slider no longer silences the host. The
  desktop player remains only as fallback when no overlay is
  connected.
- Natural intonation: spoken text keeps its punctuation contour
  (comma breath, period fall, question rise, exclamation energy)
  instead of flattening, and lines without terminal punctuation
  get the mark their meaning needs. Voice stays locked to
  id-ID-ArdiNeural at +10%.
- Faster comment response: comment moderation and reply go to
  the lite Gemini model first, the model-list check no longer
  blocks the first comment (250 ms budget, cache fills behind),
  and every announcement logs its masuk->bunyi latency in ms.
- Removed the extra mouth oval overlay that looked like a nose
  line opening and closing; only the hologram's real mouth moves.
- No more "sayang": every persona prompt, the Penyayang persona
  definition/example, output validation, and the local answer
  store now address viewers by username only; stored answers
  using affectionate address are purged permanently.

## [1.4.18]

Anti-lag tuned to the AdiStudio v1.0.41 Self-Test on Adi's Acer
Aspire 3 (Ryzen 3, 4 threads): AMD AMF hardware encoder sustained
24 fps at 720x1280, software 1080p60 only 4.3 fps, display capture
real-frame probe failed.

- Prepare Adi AI now forces the hardware encoder first (AMD AMF /
  NVENC / Quick Sync via Media Foundation, low-latency CBR) with
  OpenH264 software as fallback, and caps video bitrate at
  4000 kbps for the 720x1280 portrait LIVE.
- Auto-adapt moved into the engine: when the encoder cannot hold
  the target rate it steps the effective FPS down 30 -> 24 -> 20
  -> 15 and scales the hardware bitrate with it, without
  restarting the output or dropping the LIVE, and steps back up
  after 10 s of headroom. The old UI auto-adapt changed the preset
  mid-LIVE, which tore the output down and stopped the stream.
- New 720p24 preset (3500 kbps recommended): the rate the AMF
  encoder actually sustained, now the bottom rung of the adaptive
  ladder instead of auto-adapt doing nothing at the 720p30 floor.
- Capture providers only run for the preview/program scenes. The
  Main scene's Display Capture (real-frame probe FAIL on Adi's
  laptop) no longer retries in the background during Adi AI LIVE.
- Self-Test gained a real hardware encode test at 720x1280
  (30 frames timed), like AdiStudio's, so the AMF rate is measured
  in AdiLive itself instead of only listing the MFT.

## [1.4.17]

Real remaining gaps: lip-sync duration without ffprobe, encoder
real-time on Ryzen 3, cancelled prefetches stop burning quota.

- MP3 duration is now parsed from the MPEG frames in JS. ffprobe is
  not bundled, so on Adi's PC every Ardi line measured 0 seconds and
  lip-sync / narration timing guessed; now speechDurationMs is the
  real measured duration. Durations are cached (path+size+mtime).
- Software H.264 at the 720x1280@30 portrait default now uses Low
  complexity and may skip frames to stay real-time on the Acer
  Aspire 3 Ryzen 3; Medium + no-skip turned encoder backlog into
  growing LIVE delay.
- A replaced/expired comment cancels its prefetch before the Gemini
  and TTS stages, instead of burning quota/synthesis for a line
  that will never be spoken.
- TTS voice cache is capped at 256 MB (oldest pruned at startup),
  not only by 14-day age.
- Dependency audit 2026-12-27: tiktok-live-connector 2.6.0,
  msedge-tts 2.1.1, ws 8.23.4, three.js 0.188.0, obs-websocket-js
  5.0.9 all latest; express 5 / dotenv 18 are major bumps held back
  deliberately (overlay/panel stability over churn). Voice stays
  id-ID-ArdiNeural +10%, no fallback voice.

## [1.4.16]

Adi AI overlay timing survives bursts; spoken text always matches
the voice; Gemini proof counts real answers.

- Overlay timers are generation-safe: when comments/gifts arrive
  in a burst, a previous event's timers can no longer hide the
  narration box, switch SPEAKING back to LISTENING early, or
  shift the word-by-word caption of the current event. The
  narration box now stays until the spoken line actually ends
  (+1.2 s) instead of being cut by a fixed 9-second timer.
- Overlay WebSocket reconnect uses backoff with jitter (0.5 s to
  15 s) instead of hammering every 2 seconds while the engine
  restarts.
- If Edge TTS fails and the cached Ardi reserve line is spoken,
  the overlay text, caption, and lip-sync now show that reserve
  line - exactly what viewers hear - instead of the original
  phrase that never got synthesized.
- Viewers with an empty/blocked nickname are called "teman"
  (Indonesian), not the old Portuguese template word "amigo".
- Gemini status now counts answers that really came from Gemini
  ("N jawaban dari Gemini") as proof the key is used; when the
  local answer store answers instead, the status says so plainly
  ("bukan jawaban Gemini baru") instead of only logging it.
- Ryzen 3 iGPU profile (Adi's Acer Aspire 3, 16 GB RAM - GPU is
  the bottleneck, not RAM): hologram render scale adapts
  1 / 0.85 / 0.7 / 0.55 from measured FPS (starts 0.85, steps
  down under 24 FPS, particles/shards fade out at the lowest
  tiers, steps back up only after 3 stable seconds at 29+ FPS;
  window.__perf exposes scale/FPS). Overlay drops backdrop-blur
  and trims wave bars/sparks.
- TikTok reconnect now honours SignatureRateLimitError
  retryAfter instead of reconnecting into the rate limit; the
  per-viewer like accumulator is capped so a busy LIVE cannot
  grow it without bound.
- Dependency audit 2026-12-27: gemini-3.8-flash still stable
  (fallbacks gemini-3.5-flash-lite, gemini-3.1-flash-lite),
  tiktok-live-connector 2.6.0, msedge-tts 2.1.1, three.js
  0.188.0 - all already latest, no change needed. Voice stays
  locked to id-ID-ArdiNeural at +10% with no fallback voice.

## [1.4.15]

Adi AI overlay no longer sits on a black canvas.

- The Adi AI overlay URL now uses 127.0.0.1 instead of localhost.
  The engine binds IPv4 loopback only, and localhost can resolve
  to IPv6 first on Windows, leaving the Browser Source on a
  refused connection. Saved scenes are normalized automatically.
- The Browser Source waits until the overlay engine is actually
  listening before navigating, instead of racing engine startup.
- Black-frame watchdog: if the loaded overlay screencast delivers
  only black frames, no frames, or undecodable frames, the
  browser session restarts automatically with software rendering
  (--disable-gpu), then PNG screencast, instead of staying black.
- Windows occlusion detection is disabled for the headless
  browser window, which could stop painting entirely.
- Browser/overlay sources now show the same honest status box on
  the canvas as capture sources while loading or black, with
  frame count, last-frame time, and rendering method tracked.

## [1.4.14]

No more laggy, delayed, silent LIVE.

- Prepare Adi AI now sets 720x1280 at 30 FPS (TikTok portrait)
  instead of 60, halving compose and encode load that dropped
  frames on the live PC.
- The Adi AI overlay Browser Source now uses JPEG screencast at
  30 FPS instead of a full PNG frame every paint; the overlay
  stage is opaque, so transparency was pure overhead.
- Hologram rendering is capped at 30 FPS with antialiasing off,
  matching the stream rate.
- Prepare Adi AI automatically unmutes Desktop Audio and raises
  it to full level, so the Adi AI voice actually reaches the
  stream through the loopback channel.
- Speech stays fresh, not templated: Gemini gets the last spoken
  lines as a do-not-repeat list with rotating angles, near-duplicate
  replies are regenerated, and the local answer store keeps and
  rotates multiple variants instead of repeating one template.
- Live audio backlog is trimmed before mixing, keeping mic and
  desktop latency at roughly 150 ms instead of half a second.

## [1.4.13]

Adi AI overlay no longer stays black.

- Root cause: the Adi AI Browser Source could navigate to the
  overlay page before the Adi AI engine's overlay server was
  listening (fresh start, account switch, engine restart). The
  navigation failed with connection refused and was never
  retried, so the canvas stayed completely black — no hologram,
  no gift menu, no text.
- Browser Sources now watch for failed document loads and
  automatically re-navigate every few seconds until the real
  page loads, so the overlay appears by itself once the engine
  is up.
- Preparing Adi AI now starts the engine before creating the
  Browser Source that loads its overlay.
- Engine errors are no longer swallowed: stderr from the Adi AI
  engine is shown in the status line and Live Feed instead of
  failing silently behind a black canvas.

## [1.4.12]

Smooth, flowing speech with no gaps between sentences.

- Root cause of the choppy delivery found: every sentence spawned
  a brand-new powershell.exe, reloaded PresentationCore
  (Add-Type), polled for the media duration, and then slept an
  extra 300 ms after the audio ended, so sentences were separated
  by roughly 0.8-1.5 seconds even when the next TTS was ready.
- The Windows player is now one warm, persistent PowerShell
  process started at launch: Adi AI sends one audio file per line
  and the player answers when it finishes. No per-sentence spawn,
  no 300 ms tail; the next sentence starts as soon as the current
  one ends. If the warm player fails before any sound, the old
  one-shot player is tried so the sentence is never lost, and a
  failed or interrupted warm player respawns cleanly.
- Spoken text is smoothed before synthesis: ellipses, semicolons,
  dashes, and doubled punctuation (which made Edge TTS stop for a
  long pause mid-sentence) become short natural breath commas.
  The overlay text is unchanged; only the voice is smoothed.
  Voice stays locked to id-ID-ArdiNeural at +10%.
- The hologram head moves now: it was locked at rotation zero
  with only eyes and mouth moving. It turns, nods, and tilts
  smoothly — slow idle sway, nods following the jaw while
  speaking, a happier nod on gifts — with small amplitudes and
  smoothed motion so it stays centred, proportional, and calm.
  Pupils follow the gaze direction.
- Switching accounts no longer signs the old account back in:
  the isolated login profile kept the previous TikTok session,
  so the "new" login window opened already signed in as the old
  account. Switch Account, Log Out, and every login window now
  wipe AdiLive's own isolated login profile completely (window
  closed first, cookies deleted, empty profile recreated). The
  main Edge/Chrome profile and its cookies are never read or
  touched.
- The next sentences keep being prepared (Gemini + TTS prefetch of
  the top three queued items) while the current one speaks, and
  the actual gap between sentences is now measured and logged
  ("jeda antar kalimat ...ms") so any remaining pause is visible
  as a number.

## [1.4.11]

Visible account switching.

- The active account (@username) and a Switch Account button are
  now always visible at the top right, next to the Ready/LIVE
  status. Previously the account button was buried below Settings
  in the Controls panel and easy to miss.
- Manage Broadcast now shows the active account at the top with a
  clear Switch Account button (or Sign In when signed out).
- Controls panel hierarchy cleaned up and made scrollable, so
  important buttons are never cut off at the bottom of the dock:
  Start Streaming, Prepare Adi AI, Manage Broadcast/Pause, the
  account row (@username + Switch Account), Recording/Boost,
  Studio Mode/Settings, Virtual Camera/Refresh.
- Fast comment response: the Gemini model list is cached per key
  for 10 minutes (it was re-fetched before every call, so one
  comment cost four sequential HTTP requests), moderation and the
  reply now run in parallel (the reply is only spoken when
  moderation passes), Gemini calls no longer queue behind gift/idle
  phrases, comments outrank small gifts, the queue prefetches the
  next three items (Gemini + TTS) in parallel while one speaks,
  audio durations are measured in parallel, and fallback hops are
  shorter. Queue and preparation times are logged per event.
  Simulated benchmark (300 ms model list, 600 ms Gemini call):
  comment moderation+reply drops from ~1800 ms sequential to
  ~600 ms parallel with the model list asked once.
- Personas actually work: every Manage Broadcast persona
  (Penyayang, Sarjana, Peramal, Komedian, Motivator, Disco) now has
  a strong style directive and example in the Gemini system prompt
  (Disco previously fell back to the default persona), and every
  answer is validated against the persona and language before it
  is spoken, with one correction retry and then the fixed-phrase
  fallback. Peramal may never promise certainty. Button audit:
  no empty click handlers and no dummy controls in the app.
- Switching accounts signs out the old session, disconnects the
  Live Feed, clears the old account's room URL, stream key, and
  Adi AI username, then opens sign-in for the other account.

## [1.4.10]

Indonesian narration and Micin-style overlay polish.

- Fixed Portuguese narration ("Bem-vindo...", "Um brinde..."): the
  Gemini persona, few-shot examples, event prompts, idle topics,
  and moderation prompt were still Portuguese templates, so Gemini
  answered in Portuguese. All prompts and examples are now
  Indonesian with an explicit Indonesian-only rule.
- Portuguese output is detected and discarded before it can be
  spoken or shown; the Indonesian fixed phrase is used instead.
- The local answer store purges old Portuguese entries on load and
  refuses to save new ones.
- Reserve TTS phrases, flash challenges, and simulator comments
  are Indonesian; challenge triggers are now ADI and JOGET.
- Overlay matched closer to the reference: gift goal bar, right
  gift-effect menu with short two-line labels, orbit
  rings, collar with center panel, host name, speaking label, and
  orange waveform, and a LISTENING/SPEAKING status that changes
  text and color like the reference. Narration stays Indonesian.
  The hologram head is unchanged. Fixed the
  duplicated goal label ("Target pengikut baru: 1/5 1/5").

## [1.4.9]

Gemini high-demand fallback.

- HTTP 503 ("gemini-3.8-flash is currently experiencing high
  demand") no longer fails the request: Adi AI immediately falls
  back to the next model the key can use
  (`gemini-3.5-flash-lite`, then `gemini-3.1-flash-lite`), and if
  every model is busy it retries the whole list once more with
  exponential backoff and jitter. The same transient handling
  covers 408/429/500/502/504, network failures, timeouts, and
  empty responses. A bad key or permission error is still reported
  exactly without retrying every model.
- The serial request queue is preserved across retries: queued
  comments and gifts wait out the failure pause instead of being
  dropped, so the host still answers them when a model frees up.
- Lip-sync now follows the real Ardi audio: the queue sends the
  measured MP3 duration (and any jingle delay before it) to the
  overlay, the Indonesian viseme timeline is scaled to that
  duration, and the mouth starts when the voice starts instead of
  1.7 s later when the narration box appeared. Jaw movement is
  stronger with faster attack, and the idle smile no longer masks
  the mouth while speaking. Caption word highlighting uses the
  same audio duration.
- The streaming overlay is fully Indonesian (software UI is
  unchanged): "Target hadiah", "SEDANG BICARA", gift menu
  "MERAH MUDA NEON & DENYUT / BIRU FUTURISTIK + KACAMATA &
  HEADSET / LEDAKAN MATAHARI + JOGET / PLASMA ANGKASA + PETIR /
  MAHKOTA 3D + SEMUA!", and HADIAH / MENGIKUTI / MEMBAGIKAN tags.
- Status shows the model that actually answered: Manage Broadcast
  and "Tes Gemini" report the fallback hop (for example
  "Gemini gemini-3.8-flash penuh (503 high demand), mencoba
  gemini-3.5-flash-lite...") and then "Gemini AKTIF (<model>)"
  for the active model. Gemini stays the top priority, local AI
  stays off by default, and the local answer store keeps learning
  from Gemini answers.

## [1.4.8]

Gemini model fix and dependency refresh (checked 2026-12-26).

- Gemini: `gemini-2.0-flash` was shut down and returned HTTP 404
  ("This model ... is no longer available"). Adi AI now uses the
  Interactions API (`POST /v1beta/interactions`, stateless
  `store: false`) with `gemini-3.8-flash` by default. Before calling,
  it asks the API key which models it can use
  (`GET /v1beta/models`) and falls back in order
  `gemini-3.8-flash` -> `gemini-3.5-flash-lite` ->
  `gemini-3.1-flash-lite` if a model is unavailable; the status line
  and "Tes Gemini" report the model that actually answered. A bad
  key or quota error is reported exactly, without retrying every
  model. Gemini stays the top priority and local AI stays off by
  default, exactly as in 1.4.7.
- Dependency audit, checked 2026-12-26 against upstream changelogs:
  bundled Node.js 22.14.0 -> 24.24.0 (December 2026 security floor
  for the 24 line; official binary SHA-256 verified against
  nodejs.org SHASUMS256.txt), tiktok-live-connector 2.4.2 -> 2.6.0,
  obs-websocket-js -> 5.0.9, express -> 4.22.3 (stays on the 4.x
  line), dotenv -> 16.6.1, three.js 0.186.1 -> 0.188.0 (avatar
  bundle rebuilt, worklet URL patch re-applied). Already current:
  scrcpy v5.2, egui/eframe 0.38.1, msedge-tts 2.1.1, ws 8.23.4,
  TalkingHead 1.8.2. Express 5 and dotenv 18 are major-version
  jumps and were deliberately not taken in a patch release.

## [1.4.7]

Copy-paste fixed everywhere.

- Root cause: eframe was built with default features off and the
  "clipboard" feature missing, so Ctrl+V / Ctrl+C / Ctrl+X and the
  right-click Paste menu did nothing in every text field, including
  the Gemini API key field in Manage Broadcast. The clipboard
  feature (arboard) is now enabled.
- Explicit "Tempel" (Paste) buttons next to the Gemini API key,
  stream key, and YouTube key fields.
- App hotkeys no longer fire while typing in a text field, so
  Ctrl+V/C/X/A always reach the field.
- Gift menu icons are bundled inline SVG (rose, headset heart,
  doughnut, galaxy bolt, crown) instead of emoji, so no tofu boxes
  on systems without a color emoji font. Crown, gift burst, and
  sparks are SVG/CSS shapes too; the overlay contains no emoji.
- Viewer comment/gift/follow box shows the viewer's real TikTok
  profile photo (avatar URL from the live event), with a clean
  no-photo fallback when the URL is missing or fails to load.
- The host is now named Adi AI everywhere visible: overlay brand,
  spoken phrases, UI buttons, scene name, and the bundled engine
  folder (packaging/adi-ai, installed as adi-ai). Upstream
  attribution stays in LICENSE and THIRD_PARTY_NOTICES.
- Gemini is the top priority with a clear indicator in Manage
  Broadcast (green "Gemini AKTIF" when a key is set), a "Tes Gemini"
  button that reports the model and a real response or the exact
  error, and local AI (Ollama) off by default, only when Adi turns
  it on manually. Gemini answers are saved to a local reservoir
  (tampungan, count shown in the status); the more it holds, the
  more Adi AI can answer from it when Gemini fails.

## [1.4.6]

AI Host voice fix and Micin-style stage.

- Fixed the silent AI Host: SSML `<break>` elements inserted after
  commas and periods made the Edge TTS service close the stream
  with zero audio bytes and no `turn.end`, so Ardi
  (id-ID-ArdiNeural, rate +10%) never sounded for punctuated
  phrases. Synthesis now sends plain text, accepts a complete MP3
  buffer even if `turn.end` is missing, retries up to five times,
  and honours `HTTPS_PROXY` via a CONNECT tunnel. No fallback
  voice: Ardi only, exactly as before. Verified with a real
  synthesis of a punctuated Indonesian phrase (5.6 s MP3).
- AI Host stage restyled like the reference: big hologram head in
  the centre with orbit ring and collar, gift goal bar on top,
  gift effect menu on the right (Neon Pink & Pulse, Cyber Blue,
  Solar Flare + dance, Void Plasma + lightning, 3D Crown), host
  name with SPEAKING indicator and waveform.
- Comment box flow: the viewer's comment or gift appears in the
  bottom box first, the host reads it, then the same box becomes
  the host narration with word-by-word highlighting. Gift effects
  trigger by gift name and coin tier.

## [1.4.5]

Security and repository hardening release.

- TikTok login no longer scans the main browser profile's cookie
  store. Login uses an isolated AdiLive login window, or a cookie you
  paste manually. The session stays local, protected with Windows
  DPAPI.
- Web remote control is off by default; when enabled it binds to the
  LAN only and requires a random 128-bit token.
- Updater downloads are verified with SHA-256 plus a minisign
  signature checked against the embedded public key before install.
- `SECURITY.md` rewritten to match the current behaviour (login,
  DPAPI session storage, web remote, verified updates, MediaSDK not
  bundled, binaries not yet code-signed).
- CI added (`.github/workflows/ci.yml`): `cargo fmt --check`,
  `cargo clippy`, `cargo test --locked`, and `npm test` for the AI
  Host engine in `packaging/teddy`, on push and pull requests.
- Release notes consolidated into this `CHANGELOG.md`; the old
  per-version `RELEASE-NOTES-v*.md` files were merged in below and
  removed.
- README completed in English with screenshots, build instructions
  for Windows (MSVC) and Linux, system requirements, and an
  explanation of the `packaging/teddy` AI Host engine.
- License aligned to MIT across README, `LICENSE`, `SECURITY.md`, and
  `Cargo.toml`.
- AI Host voice locked to Edge TTS `id-ID-ArdiNeural` at rate +10%
  only. The SAPI/robot fallback voices were removed everywhere: on
  failure the status line reports the error and retries, never a
  substitute voice. Full-level playback (player volume 1.0) and
  96k mono Edge audio, following the AdiStudio mixer-channel audio
  path pattern.
- Hologram head centered in the 720x1280 canvas; viewer comment/chat
  cards removed from the LIVE overlay (the host still reads and
  answers comments aloud; gift animation and host captions stay).
- Large modules split gradually: `ui.rs` from `main.rs`, `proto.rs`
  from `platform.rs`, `tts.rs` from `extras.rs`, `media_mf.rs` from
  `media.rs`. SHA-256 now uses the `sha2` crate.

## [1.4.4]

- AI Host voice fixed: Edge TTS first, automatic local Windows SAPI fallback when the network voice fails, clear voice status in Manage Broadcast and Live Feed, and a Test Voice button. Voice plays to the Windows desktop output and enters the stream through Desktop Audio loopback (keep Desktop Audio unmuted, capture all desktop audio).
- AI Host hologram now uses the human head shape from the supplied facecap model: smooth orange wireframe hologram, normal proportions, Indonesian lip-sync, blue on gifts, TikTok safe-zone layout.
- License note: three.js is MIT; the facecap head model license is not verified and is documented honestly in THIRD_PARTY_NOTICES.md.

## [1.4.3]

AI Host gets a friendly face.

- The scary orange wireframe head is gone. AI Host now uses the
  TalkingHead runtime (MIT) with a Visage avatar (MIT), bundled fully
  offline (avatar model compressed to about 1.1 MB).
- Indonesian lip-sync: the avatar animates real visemes from the
  spoken phrase using TalkingHead's `lipsync-id` module, while AdiLive
  TTS provides the voice.
- Same AI Host layout: comment card on top, word-by-word caption,
  chat on the left, gift cards and burst animation on the right,
  warm/blue accent light on gifts, happy mood and celebration on gift.
- Avatar renders at 60 FPS target (modelFPS 60, pixel ratio capped,
  simplified geometry) for smooth movement on a real GPU.
- Compared alternatives: Talking Avatar (MIT, face close-up, English
  trained) and OpenIris (photoreal hologram head). TalkingHead was
  chosen for native Indonesian lip-sync and a friendly full avatar;
  its sample brunette avatar is CC BY-NC so it was not used — the
  bundled Visage avatar is MIT.

Honest limits: not yet tested LIVE on the test account PC; headless
software rendering in the sandbox is not representative of GPU FPS.

Layout and performance fixes from the first real LIVE:

- AI Host browser source now renders at native portrait 720x1280
  (was 1280x720 landscape stretched into portrait, squishing the
  avatar and text). Compose now aspect-fits every source instead of
  stretching, with bilinear sampling.
- TikTok viewer safe zones: avatar large and centered in the upper
  middle, comment card below the top bar, caption above the bottom
  UI, chat above the comment input area, gift cards on the left away
  from the right action rail.
- Encoder drops: 1:1 full-frame compose fast path, AI Host preset
  720x1280@60 with auto-adapt enabled so drops step down instead of
  piling up.
- Expressive Indonesian TTS: per-persona pitch/rate/volume, emotion
  from punctuation and keywords, natural SSML pauses. Voice choice
  Wanita (Gadis) or Pria (Ardi) in Manage Broadcast; Gadis is the
  default matching the avatar.

## [1.4.2]

AI Host head rebuilt as a real 3D hologram, close to the reference video.

- Realistic 3D head mesh (Microsoft Rocketbox avatar via interviewflowai/talking-avatar, MIT) rendered with Three.js (MIT), bundled offline
- Dense orange wireframe over a solid hologram surface, blue on gift, pupils, blinking, gentle head motion
- Mouth moves with speech via ARKit/viseme morph targets (jawOpen, viseme_aa)
- No more flat code-drawn oval head
- Performance: morph targets stripped 67 to 8, wireframe mesh replaced by a surface grid shader, pixel ratio capped with adaptive quality, smooth jaw/head motion. Software-render test (SwiftShader, DPR 2): 1.2 fps before, about 22 fps after; a real GPU targets 60 fps.
- Premium overlay: hologram glow, glass comment card, smooth chat/caption/gift animations.
- Teddy branding removed from the UI: button, scene and controls are AI Host; the connector engine stays internal.

## [1.4.0]

AI Host like the reference video: wireframe talking head (orange/blue), top comment card, word captions, live chat feed, gift icons and burst animation on every gift.

- Reads comments and replies mentioning the viewer's name
- Greets new joiners, talks on its own when the room is quiet
- Personas: Penyayang, Sarjana, Peramal, Komedian, Motivator, Teddy Disco
- Brain: your own free Gemini API key from Google AI Studio, stored locally protected (DPAPI on Windows), never in chat
- Live Feed chat/gifts come through the Teddy connector

## [1.3.3]

- Live Feed now comes from the bundled Teddy Travolta connector (tiktok-live-connector), not the signing-blocked im/fetch path that the platform refused with an empty body.
- Chat, gifts, follows, joins, shares, likes, viewers and milestones from Teddy fill the AdiLive Live Feed panel automatically when Teddy LIVE or the simulator runs.
- Connect Live Feed and Start Streaming start Teddy for your username; Disconnect stops it.
- Honest limit: the account must actually be LIVE for real events; Teddy waits and reconnects until the broadcast starts. Not yet proven on a real LIVE account.

## [1.3.2]

- One-click **Prepare Teddy LIVE** button in Controls: builds the Portrait Teddy LIVE scene automatically (character video full canvas, disco music, Teddy overlay http://localhost:3000), asks for the TikTok username if needed, then starts Teddy LIVE. Press Start Streaming to go LIVE.
- Teddy now speaks Indonesian by default: voice id-ID-ArdiNeural and Indonesian reaction phrases for gifts, follows, joins, likes, shares, milestones and idle chat.
- AdiLive UI defaults to Bahasa Indonesia (existing profiles switch once); English remains available in Settings.

## [1.3.1]

- Default Teddy character media is now bundled - nothing to add yourself.
- Six vertical character scene videos in teddy/assets/videos: danca_loop (idle dance), comemoracao (gift celebration), fala (talking), bar (share toast), boasvindas (welcome), moonwalk (like storm).
- Background disco music and big-gift jingle in teddy/assets/musica.
- All scenes are enabled automatically when Teddy starts from AdiLive.
- The character art and music are original, code-drawn/synthesized for AdiLive; no upstream media is redistributed. Replace the files in teddy/assets any time to use your own character.

## [1.3.0]

Teddy Travolta Live (github.com/klucilla/teddytravolta, MIT) is now built into AdiLive as-is, with Node.js and production dependencies bundled. No separate install.

- Manage Broadcast panel: enter TikTok username, Teddy Simulator or Teddy LIVE, Stop.
- Teddy reacts to gifts, chat, follows and likes with Edge TTS voice and overlay at http://localhost:3000 (add as Browser source).
- Character videos/music are not distributed by the upstream project; add your own in teddy/assets per its guide. Without media, voice and overlay still run.
- Go LIVE in AdiLive first (test account), then Teddy LIVE connects to that broadcast and waits for it if needed.

## [1.2.0]

AdiLive is now derived from AdiStudio and stays in sync with it as AdiStudio continues to be developed.

- Setup shrinks from 131 MB to 18 MB, Portable from 180 MB to 25 MB. No bundled FFmpeg or Chromium.
- Native Windows capture, camera, WASAPI audio, hardware encoding, recording, virtual camera, phone cast.
- Browser source uses system Edge. TikTok LIVE via login session and RTMP stream key.
- Honest limit: TikTok chat/gift feed can be rejected by the platform without request signing; LIVE is ready to test with a test account.
