# AdiLive v1.4.3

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
