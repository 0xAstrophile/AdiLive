// AdiLive AI Host avatar: TalkingHead (MIT, met4citizen) + Visage avatar (MIT).
// Lip-sync Bahasa Indonesia via lipsync-id module; audio comes from AdiLive TTS,
// so the avatar itself is muted and only animates visemes from the phrase text.
import { TalkingHead } from './talkinghead.mjs';

const node = document.getElementById('headwrap');
let head = null, ready = false, hue = 24;
window.__fps = 0;

async function init() {
  head = new TalkingHead(node, {
    lipsyncLang: 'id',
    lipsyncModules: ['id'],
    ttsLang: 'id-ID',
    cameraView: 'upper',
    cameraRotateEnable: false,
    modelFPS: 60,
    modelPixelRatio: 1,
    avatarMood: 'happy',
    avatarMute: true,
    avatarIdleEyeContact: 0.6,
    avatarSpeakingEyeContact: 0.8,
    avatarIdleHeadMove: 0.4,
    avatarSpeakingHeadMove: 0.6,
    lightAmbientColor: 0xfff2e0,
    lightAmbientIntensity: 1.1,
    lightDirectColor: 0xffd9b0,
    lightDirectIntensity: 10,
    lightDirectPhi: 1.1,
    lightDirectTheta: 0.6,
    lightSpotIntensity: 5,
    lightSpotColor: 0xff7a1a,
  });
  await head.showAvatar({
    url: 'ai-host/avatar.glb',
    body: 'F',
    avatarMood: 'happy',
    lipsyncLang: 'id',
  });
  ready = true;
  document.title = 'loaded';
  // FPS meter for diagnostics
  let frames = 0, at = performance.now();
  const loop = () => {
    requestAnimationFrame(loop);
    frames++;
    const now = performance.now();
    if (now - at >= 1000) { window.__fps = Math.round(frames * 1000 / (now - at)); frames = 0; at = now; }
  };
  requestAnimationFrame(loop);
}
init().catch(e => { document.title = 'err ' + e.message; console.error(e); });

// Called by overlay with the spoken phrase: animate Indonesian visemes, no audio.
window.__speak = text => {
  if (!ready || !text) return;
  try { head.speakText(String(text), { avatarMute: true, lipsyncLang: 'id' }); } catch (e) { console.error(e); }
};
// Back-compat: old overlay called __talk(ms)
window.__talk = () => {};
// Gift accent: happy mood + brief celebration expression, warm<->blue spot light
window.__hue = h => {
  hue = h;
  if (!ready) return;
  try {
    head.setMood('happy');
    if (head.lightSpot) head.lightSpot.color.set(h === 24 ? 0xff7a1a : 0x3b82f6);
  } catch (e) {}
};
window.__celebrate = () => { if (ready) try { head.speakEmoji('😍'); } catch (e) {} };
