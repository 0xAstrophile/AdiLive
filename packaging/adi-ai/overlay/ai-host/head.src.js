// AdiLive AI Host avatar.
// Default mode "hologram": smooth human head (facecap.glb, the Face Cap model
// from the three.js examples, as in Adi's ai-host-manusia.html) rendered as an
// orange/blue wireframe hologram, lip-syncing Indonesian visemes onto its
// ARKit blendshapes. ?mode=avatar keeps the TalkingHead (MIT, met4citizen) +
// Visage (MIT) full-body woman. Audio comes from AdiLive TTS; the avatar is
// muted and only animates from the phrase text. ?color=RRGGBB sets the
// hologram colour (the standalone file's colour picker, as a parameter).
//
// Improved standalone (ai-host-manusia__1.html, 2026-12-26) ported in:
// expressions senang/kaget/angguk/geleng (window.__aksi(name), keys 1-4),
// pupil saccades, falling dust (debu) + orbiting shards (serpih), a
// time/voice shader on skin+wireframe (hidupkan; in the standalone it was
// defined but never called, and serpih was hidden every frame — both are
// actually wired here), zoom/brightness (?zoom=0.5..1.8, ?terang=0.2..2,
// arrow keys, __zoom/__terang). Head stays dead-centre in the overlay
// stage: no bob, tilt, sway or mouse-follow (only angguk/geleng on
// __aksi). Audio is AdiLive server TTS only, locked to
// id-ID-ArdiNeural rate +10%; browser speechSynthesis fallback was
// removed so no other voice can ever speak. Particle radii are
// shrunk to the portrait safe zone (the standalone's ring sat off-canvas in
// the overlay's head box); the bundled meshopt facecap.glb (289 KB) is kept
// instead of the standalone's uncompressed 3.6 MB embed — same model/morphs.
//
// Build (head.bundle.js is what ai-host.html loads):
//   npm i three@0.188.0 @met4citizen/talkinghead@1.8.2 esbuild
//   npx esbuild head.src.js --bundle --minify --format=iife --outfile=head.bundle.js \
//     --alias:three/addons/loaders/FBXLoader.js=./three-stubs.mjs \
//     --alias:three/addons/loaders/DRACOLoader.js=./three-stubs.mjs
//   then patch TalkingHead's worklet URL (import.meta.url is empty in an IIFE
//   bundle): replace new URL("./playback-worklet.js",<x>.url) with
//   new URL("ai-host/playback-worklet.js",document.baseURI)
import * as THREE from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { MeshoptDecoder } from 'three/addons/libs/meshopt_decoder.module.js';
import { TalkingHead } from '@met4citizen/talkinghead';
import { LipsyncId } from './lipsync-id.mjs';

const params = new URLSearchParams(location.search);
const mode = params.get('mode') === 'avatar' ? 'avatar' : 'hologram';
document.body.dataset.mode = mode;
window.__mode = mode;
window.__fps = 0;

const node = document.getElementById('headwrap');
const lipsync = new LipsyncId();
let ready = false;

// Hologram colour: orange by default, flips blue on gift (see __hue).
const holoColor = new THREE.Color('#' + (params.get('color') || 'ff6a1f'));
const holoTarget = holoColor.clone();

// ---------------------------------------------------------------- hologram
// Indonesian viseme -> Face Cap (ARKit) blendshape weights.
const VISEMES = {
  aa: { jawOpen: 0.85, mouthLowerDown_L: 0.3, mouthLowerDown_R: 0.3 },
  E: { jawOpen: 0.48, mouthStretch_L: 0.45, mouthStretch_R: 0.45 },
  I: { jawOpen: 0.24, mouthStretch_L: 0.6, mouthStretch_R: 0.6, mouthSmile_L: 0.25, mouthSmile_R: 0.25 },
  O: { jawOpen: 0.68, mouthFunnel: 0.72 },
  U: { jawOpen: 0.42, mouthPucker: 0.82, mouthFunnel: 0.35 },
  PP: { mouthPress_L: 0.85, mouthPress_R: 0.85, mouthClose: 0.5 },
  FF: { jawOpen: 0.08, mouthRollLower: 0.65 },
  TH: { jawOpen: 0.22, tongueOut: 0.4 },
  DD: { jawOpen: 0.36 },
  kk: { jawOpen: 0.45 },
  CH: { jawOpen: 0.38, mouthFunnel: 0.45 },
  SS: { jawOpen: 0.09, mouthStretch_L: 0.35, mouthStretch_R: 0.35 },
  nn: { jawOpen: 0.3 },
  RR: { jawOpen: 0.42, mouthFunnel: 0.3 },
  sil: { mouthSmile_L: 0.16, mouthSmile_R: 0.16 },
};
const UNIT_MS = 68; // lipsync-id durations are relative units, ~68 ms each

let face = null;          // mesh with morphTargetDictionary
let pupils = [];
let speech = null;        // {visemes, times, durations, start}
let talkUntil = 0;        // generic jaw flap fallback (__talk)
let celebrateUntil = 0;
const morphNow = {};      // smoothed current weights by name
window.__morph = morphNow; // diagnostics

// Improved-standalone state: expression, zoom, brightness.
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
let zoom = clamp(parseFloat(params.get('zoom')) || 1, 0.5, 1.8);
let terang = clamp(parseFloat(params.get('terang')) || 1, 0.2, 2);
let aksi = '', aksiMulai = -1e9;         // senang|kaget|angguk|geleng, 1.5 s
window.__state = () => ({ mode, zoom, terang, aksi, voice: 'id-ID-ArdiNeural', rate: '+10%' });

function glowTexture() {
  const c = document.createElement('canvas'); c.width = c.height = 256;
  const g = c.getContext('2d');
  const grad = g.createRadialGradient(128, 128, 0, 128, 128, 128);
  grad.addColorStop(0, 'rgba(255,255,255,0.8)');
  grad.addColorStop(0.45, 'rgba(255,255,255,0.25)');
  grad.addColorStop(1, 'rgba(255,255,255,0)');
  g.fillStyle = grad; g.fillRect(0, 0, 256, 256);
  return new THREE.CanvasTexture(c);
}

async function initHologram() {
  const scene = new THREE.Scene();
  const cam = new THREE.PerspectiveCamera(30, 1, 0.1, 100);
  cam.position.set(0, 0, 5.5); // centred on the head, no vertical offset
  const renderer = new THREE.WebGLRenderer({ antialias: false, alpha: true, powerPreference: 'low-power' });
  // Kualitas adaptif buat iGPU kelas Ryzen 3 (laptop Adi): mulai
  // skala render 0.85, turun bertahap kalau FPS < 24, naik lagi
  // pelan-pelan kalau stabil 30. RAM bukan bottleneck, GPU iya.
  const SKALA = [1, 0.85, 0.7, 0.55];
  let tingkat = 1, fpsBagus = 0;
  window.__perf = { skala: SKALA[tingkat], fps: 0, tingkat };
  renderer.setPixelRatio(SKALA[tingkat]);
  node.appendChild(renderer.domElement);
  const resize = () => {
    const w = node.clientWidth || 466, h = node.clientHeight || 557;
    cam.aspect = w / h; cam.updateProjectionMatrix();
    renderer.setSize(w, h);
  };
  const aturSkala = (baru) => {
    tingkat = Math.max(0, Math.min(SKALA.length - 1, baru));
    renderer.setPixelRatio(SKALA[tingkat]);
    resize();
    window.__perf.skala = SKALA[tingkat];
    window.__perf.tingkat = tingkat;
  };
  new ResizeObserver(resize).observe(node); resize();

  scene.add(new THREE.AmbientLight(0xffffff, 0.35));
  const front = new THREE.DirectionalLight(0xffffff, 0.6);
  front.position.set(1, 1, 3); scene.add(front);
  const rim = [-1, 1].map(s => {
    const l = new THREE.DirectionalLight(holoColor, 0.7);
    l.position.set(s * 3, 0.5, -1); scene.add(l); return l;
  });

  // Materials exactly as Adi's ai-host-manusia.html (kulit/garis/mata/gigi).
  const kulit = new THREE.MeshPhongMaterial({
    shininess: 30, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1,
  });
  const garis = new THREE.MeshBasicMaterial({
    wireframe: true, transparent: true, opacity: 0.32,
    depthWrite: false, blending: THREE.AdditiveBlending,
  });
  const mataMat = new THREE.MeshPhongMaterial({ shininess: 80 });
  const gigiMat = new THREE.MeshPhongMaterial();
  const irisMat = new THREE.MeshBasicMaterial();

  // Falling dust (debu, 220 points) + orbiting wireframe shards (serpih, 18
  // tetrahedra) from the improved standalone, radii fitted to this portrait
  // head box (half-width ~1.23 world units) and kept behind the face so they
  // never cross the caption/gift safe zones.
  const debu = new Float32Array(220 * 3);
  for (let i = 0; i < 220; i++) {
    const a = Math.random() * Math.PI * 2, j = 0.85 + Math.random() * 0.33;
    debu.set([Math.cos(a) * j, (Math.random() - 0.5) * 3.9, Math.sin(a) * j * 0.5 - 0.75], i * 3);
  }
  const debuGeo = new THREE.BufferGeometry();
  debuGeo.setAttribute('position', new THREE.BufferAttribute(debu, 3));
  const debuMat = new THREE.PointsMaterial({
    size: 0.022, transparent: true, opacity: 0.6,
    depthWrite: false, blending: THREE.AdditiveBlending,
  });
  scene.add(new THREE.Points(debuGeo, debuMat));
  const serpihMat = new THREE.MeshBasicMaterial({
    wireframe: true, transparent: true, opacity: 0.3,
    depthWrite: false, blending: THREE.AdditiveBlending,
  });
  const orbit = new THREE.Group(); scene.add(orbit);
  const serpih = [];
  for (let i = 0; i < 18; i++) {
    const m = new THREE.Mesh(new THREE.TetrahedronGeometry(0.03 + Math.random() * 0.07), serpihMat);
    m.userData = {
      a: Math.random() * Math.PI * 2, j: 0.92 + Math.random() * 0.2,
      y: (Math.random() - 0.5) * 2.9, v: 0.04 + Math.random() * 0.08,
    };
    orbit.add(m); serpih.push(m);
  }

  // Time/voice shader (hidupkan): a scan wave travelling up the head plus a
  // voice-driven ripple/glow. Uniforms are shared; pusat/jari are set from
  // the face geometry once the model loads.
  const U = {
    waktu: { value: 0 }, suara: { value: 0 },
    pusat: { value: new THREE.Vector3() }, jari: { value: 1 },
  };
  const hidupkan = (mat, angkat) => {
    mat.onBeforeCompile = sh => {
      Object.assign(sh.uniforms, U);
      const kepalaShader = 'uniform float waktu,suara,jari; uniform vec3 pusat; varying vec3 vp;\n';
      sh.vertexShader = kepalaShader + sh.vertexShader.replace('#include <begin_vertex>', `#include <begin_vertex>
        vp=(position-pusat)/jari;
        float g1=pow(0.5+0.5*sin(vp.y*3.0-waktu*0.9),6.0);
        float g2=sin(vp.x*11.0+waktu*5.0)*sin(vp.y*9.0-waktu*4.0)*sin(vp.z*10.0+waktu*3.0);
        transformed+=normalize(position-pusat)*jari*${Number(angkat).toFixed(3)}*(0.003*g1+g2*0.004*suara);`);
      sh.fragmentShader = kepalaShader + sh.fragmentShader.replace('#include <premultiplied_alpha_fragment>', `
        float w1=pow(0.5+0.5*sin(vp.y*3.0-waktu*0.9),8.0);
        float w2=pow(0.5+0.5*sin(length(vp.xz)*9.0+vp.y*3.0-waktu*4.5),10.0);
        float kelip=suara>0.01?step(0.975,fract(sin(dot(floor(vp*14.0),vec3(12.9,78.2,37.7))+floor(waktu*6.0))*43758.5)):0.0;
        gl_FragColor.rgb+=vec3(0.15)*w1+vec3(0.10)*kelip*suara;
        gl_FragColor.a*=0.85+0.5*w1+w2*0.3*suara;
        #include <premultiplied_alpha_fragment>`);
    };
    mat.customProgramCacheKey = () => 'hidup' + angkat;
  };

  const paint = () => {
    const white = new THREE.Color(0xffffff);
    kulit.color.copy(holoColor).multiplyScalar(0.55);
    garis.color.copy(holoColor).lerp(white, 0.25);
    mataMat.color.copy(holoColor).lerp(white, 0.6);
    gigiMat.color.copy(holoColor).lerp(white, 0.5);
    irisMat.color.copy(holoColor).multiplyScalar(0.12);
    debuMat.color.copy(holoColor);
    serpihMat.color.copy(holoColor);
    rim.forEach(l => l.color.copy(holoColor));
  };
  paint();

  const kepala = new THREE.Group(); scene.add(kepala);
  const loader = new GLTFLoader();
  loader.setMeshoptDecoder(MeshoptDecoder);
  const gltf = await loader.loadAsync('ai-host/facecap.glb');
  const model = gltf.scene, meshes = [], eyes = [];
  model.traverse(o => { if (o.isMesh) meshes.push(o); });
  face = meshes.find(m => m.morphTargetDictionary);
  if (face) {
    face.geometry.computeBoundingSphere();
    U.pusat.value.copy(face.geometry.boundingSphere.center);
    U.jari.value = face.geometry.boundingSphere.radius;
    hidupkan(kulit, 1);
    hidupkan(garis, 1);
  }
  meshes.forEach(m => {
    let n = '', q = m; while (q) { n += ' ' + q.name; q = q.parent; }
    if (m === face) {
      m.material = kulit;
      const w = new THREE.Mesh(m.geometry, garis);
      w.morphTargetInfluences = m.morphTargetInfluences;
      w.morphTargetDictionary = m.morphTargetDictionary;
      w.position.copy(m.position); w.quaternion.copy(m.quaternion); w.scale.copy(m.scale);
      m.parent.add(w);
    } else if (/eye/i.test(n)) { m.material = mataMat; eyes.push(m); }
    else m.material = gigiMat;
  });
  // Normal proportions: uniform scale to a fixed head height, centred.
  // The model bbox includes neck below the chin, so bbox-centring left
  // the visible face 34px above canvas centre at 720x1280 (measured
  // from a screenshot: face centre y=606 vs canvas 640). The -0.18
  // world offset (=34px in the head box) puts the face itself at
  // dead centre; it scales with zoom because it is on the model.
  const box = new THREE.Box3().setFromObject(model);
  const size = box.getSize(new THREE.Vector3()), centre = box.getCenter(new THREE.Vector3());
  const k = 2.8 / size.y;
  model.scale.multiplyScalar(k);
  model.position.sub(centre.multiplyScalar(k));
  model.position.y -= 0.18;
  kepala.add(model);
  kepala.updateMatrixWorld(true);
  eyes.forEach(m => {
    const bb = new THREE.Box3().setFromObject(m);
    const u = bb.getSize(new THREE.Vector3()), c = bb.getCenter(new THREE.Vector3());
    const iris = new THREE.Mesh(new THREE.CircleGeometry(u.x * 0.13, 32), irisMat);
    iris.position.set(c.x, c.y, bb.max.z + 0.004);
    iris.userData.asal = iris.position.clone();
    kepala.add(iris); pupils.push(iris);
  });

  const glow = new THREE.Sprite(new THREE.SpriteMaterial({
    map: glowTexture(), color: holoColor, transparent: true, opacity: 0.34,
    depthWrite: false, blending: THREE.AdditiveBlending,
  }));
  glow.scale.setScalar(2.6); glow.position.set(0, 0, -0.9); glow.renderOrder = -1;
  scene.add(glow);

  const rings = new THREE.Group();
  [[0.72, 0.32], [0.55, 0.22]].forEach(([r, op], i) => {
    const ring = new THREE.Mesh(
      new THREE.TorusGeometry(r, 0.008, 8, 80),
      new THREE.MeshBasicMaterial({
        color: holoColor, transparent: true, opacity: op,
        depthWrite: false, blending: THREE.AdditiveBlending,
      }));
    ring.rotation.x = Math.PI / 2 - 0.3; ring.position.y = i * 0.09;
    rings.add(ring);
  });
  rings.position.y = -1.52; scene.add(rings);

  ready = true;
  document.title = 'loaded';
  let frames = 0, at = performance.now(), last = at;
  let lastRender = 0;
  const loop = now => {
    requestAnimationFrame(loop);
    if (now - lastRender < 33) return; // 30 FPS cap: stream is 30, lighter
    lastRender = now;
    const t = now / 1000, dt = Math.min(0.05, (now - last) / 1000); last = now;
    holoColor.lerp(holoTarget, 1 - Math.exp(-dt * 3.2));
    paint();

    // Current viseme target (speech timeline, generic flap, or idle smile)
    let target = VISEMES.sil;
    if (speech) {
      const el = (now - speech.start) / (speech.unitMs || UNIT_MS);
      let i = speech.visemes.length - 1;
      while (i > 0 && speech.times[i] > el) i--;
      if (el > speech.times[i] + speech.durations[i] + 2) speech = null;
      else target = VISEMES[speech.visemes[i]] || VISEMES.sil;
    } else if (now < talkUntil) {
      target = { jawOpen: 0.18 + 0.4 * Math.abs(Math.sin(t * 9)), mouthStretch_L: 0.2, mouthStretch_R: 0.2 };
    }
    if (now < celebrateUntil) {
      target = { ...target, mouthSmile_L: 0.75, mouthSmile_R: 0.75, cheekSquint_L: 0.5, cheekSquint_R: 0.5 };
    }
    // Idle smile + brow lift while speaking (improved standalone), merged as
    // a floor so visemes/expressions can still exceed it.
    const idleSmile = speech ? 0.04 : 0.12 + Math.max(0, Math.sin(t * 0.37)) * 0.3;
    const jaw = target.jawOpen || 0;
    target = {
      ...target,
      mouthSmile_L: Math.max(target.mouthSmile_L || 0, idleSmile),
      mouthSmile_R: Math.max(target.mouthSmile_R || 0, idleSmile),
      browInnerUp: Math.max(target.browInnerUp || 0, Math.max(0, Math.sin(t * 0.8)) * jaw * 0.9),
    };
    // Expression envelope: 1.5 s sine, as in the standalone (keys 1-4).
    const u = (now - aksiMulai) / 1500;
    const kuat = (u >= 0 && u < 1) ? Math.sin(u * Math.PI) : 0;
    if (kuat > 0 && aksi === 'senang') {
      const s = 0.12 + kuat * 0.8;
      target = { ...target, mouthSmile_L: Math.max(target.mouthSmile_L, s), mouthSmile_R: Math.max(target.mouthSmile_R, s), cheekSquint_L: kuat * 0.5, cheekSquint_R: kuat * 0.5 };
    } else if (kuat > 0 && aksi === 'kaget') {
      target = {
        ...target, eyeWide_L: kuat, eyeWide_R: kuat, browInnerUp: kuat,
        jawOpen: Math.max(jaw, kuat * 0.6),
      };
    }
    // Blink every 4 s; pupils saccade sideways in quantized steps.
    const blink = (t % 4) > 3.85 ? 1 : 0;
    pupils.forEach(p => {
      p.visible = !blink;
      if (p.userData.asal) {
        // Tatapan halus mengikuti arah kepala + lirik kecil.
        p.position.x = p.userData.asal.x + Math.sin(t * 0.7) * 0.016 + kepala.rotation.y * 0.05;
        p.position.y = p.userData.asal.y + Math.sin(t * 0.53 + 1) * 0.008 - kepala.rotation.x * 0.04;
      }
    });
    const want = { ...target, eyeBlink_L: blink, eyeBlink_R: blink };
    if (face) {
      const dict = face.morphTargetDictionary, inf = face.morphTargetInfluences;
      for (const name in dict) {
        const goal = want[name] || 0;
        const cur = morphNow[name] || 0;
        const next = cur + (goal - cur) * (1 - Math.exp(-dt * (goal > cur ? 42 : 24)));
        morphNow[name] = next; inf[dict[name]] = next;
      }
    }
    // Animasi kepala hidup (Adi 27/12: kepala diam, mata+mulut
    // doang yang gerak): menoleh, mengangguk, miring halus.
    // Idle: ayunan lambat kecil. Bicara: anggukan mengikuti rahang
    // + miring bergantian. Gift: anggukan senang lebih besar.
    // Semua amplitudo kecil dan di-lerp supaya smooth, proporsional,
    // tetap di tengah, tidak seram/tidak miring permanen.
    const bicara = speech || now < talkUntil;
    const rayakan = now < celebrateUntil;
    let yaw = Math.sin(t * 0.42) * 0.055 + Math.sin(t * 0.17) * 0.03;
    let pitch = Math.sin(t * 0.31 + 1.2) * 0.028;
    let roll = Math.sin(t * 0.26 + 0.6) * 0.02;
    let bob = Math.sin(t * 0.9) * 0.012;
    if (bicara) {
      pitch += (morphNow.jawOpen || 0) * 0.045 + Math.sin(t * 2.1) * 0.012;
      yaw += Math.sin(t * 0.85) * 0.035;
      roll += Math.sin(t * 0.55) * 0.022;
      bob += Math.abs(Math.sin(t * 2.1)) * 0.008;
    }
    if (rayakan) {
      pitch += Math.sin(t * 6.5) * 0.05;
      roll += Math.sin(t * 3.2) * 0.035;
      bob += Math.abs(Math.sin(t * 6.5)) * 0.02;
    }
    if (aksi === 'angguk' && kuat > 0) pitch += Math.sin(u * Math.PI * 6) * kuat * 0.06;
    if (aksi === 'geleng' && kuat > 0) yaw += Math.sin(u * Math.PI * 6) * kuat * 0.09;
    const lembut = 1 - Math.exp(-dt * 5.5);
    kepala.rotation.x += (pitch - kepala.rotation.x) * lembut;
    kepala.rotation.y += (yaw - kepala.rotation.y) * lembut;
    kepala.rotation.z += (roll - kepala.rotation.z) * lembut;
    kepala.position.y += (bob - kepala.position.y) * lembut;
    kepala.position.x = 0;
    window.__headMotion = { yaw: kepala.rotation.y, pitch: kepala.rotation.x, roll: kepala.rotation.z };
    kepala.scale.setScalar(zoom);
    garis.opacity = 0.28 * terang;
    if (tingkat < 3) debuMat.opacity = Math.min(0.9, 0.6 * terang);
    if (tingkat < 2) serpihMat.opacity = Math.min(0.8, 0.3 * terang);
    // Dust falls and wraps; shards orbit and tumble.
    for (let i = 1; i < debu.length; i += 3) { debu[i] -= dt * 0.09; if (debu[i] < -1.95) debu[i] = 1.95; }
    debuGeo.attributes.position.needsUpdate = true;
    serpih.forEach(m => {
      const d = m.userData, a = d.a + t * d.v;
      m.position.set(Math.cos(a) * d.j, d.y + Math.sin(t * d.v * 3 + d.a) * 0.15, Math.sin(a) * d.j * 0.55 - 0.35);
      m.rotation.x = t * d.v; m.rotation.y = t * d.v;
    });
    // Shader clock + voice amplitude (jaw opening).
    U.waktu.value = t;
    U.suara.value = clamp((morphNow.jawOpen || 0) / 0.62, 0, 1);
    renderer.render(scene, cam);
    frames++;
    if (now - at >= 1000) {
      window.__fps = Math.round(frames * 1000 / (now - at)); frames = 0; at = now;
      window.__perf.fps = window.__fps;
      // Adaptif: 2 detik di bawah 24 FPS -> turun skala + matikan
      // partikel/serpih di tingkat terendah. Stabil >=29 FPS
      // 3 detik -> naik satu tingkat (maks skala 1).
      if (window.__fps < 24 && tingkat < SKALA.length - 1) { aturSkala(tingkat + 1); fpsBagus = 0; }
      else if (window.__fps >= 29 && tingkat > 0) { if (++fpsBagus >= 3) { aturSkala(tingkat - 1); fpsBagus = 0; } }
      else fpsBagus = 0;
      debuMat.opacity = tingkat >= 3 ? 0 : Math.min(0.9, 0.6 * terang);
      serpihMat.opacity = tingkat >= 2 ? 0.12 : Math.min(0.8, 0.3 * terang);
    }
  };
  requestAnimationFrame(loop);
}

// ------------------------------------------------------------------ avatar
let head = null;
async function initAvatar() {
  head = new TalkingHead(node, {
    lipsyncLang: 'id',
    lipsyncModules: [], // registered below from the bundle, no runtime fetch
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
  head.lipsync.id = lipsync;
  window.__head = head;
  await head.showAvatar({
    url: 'ai-host/avatar.glb', body: 'F', avatarMood: 'happy', lipsyncLang: 'id',
  });
  ready = true;
  document.title = 'loaded';
  let frames = 0, at = performance.now();
  const loop = () => {
    requestAnimationFrame(loop);
    frames++;
    const now = performance.now();
    if (now - at >= 1000) { window.__fps = Math.round(frames * 1000 / (now - at)); frames = 0; at = now; }
  };
  requestAnimationFrame(loop);
}

(mode === 'hologram' ? initHologram() : initAvatar())
  .catch(e => { document.title = 'err ' + e.message; console.error(e); });

// Called by overlay with the spoken phrase: animate Indonesian visemes.
// Audio is AdiLive server TTS only (Ardi +10%); no browser voice here.
window.__speak = (text, durationMs, delayMs) => {
  if (!ready || !text) return;
  if (mode === 'avatar') {
    try { head.speakText(String(text), { avatarMute: true, lipsyncLang: 'id' }); } catch (e) { console.error(e); }
    return;
  }
  try {
    const o = lipsync.wordsToVisemes(lipsync.preProcessText(String(text)));
    // Scale the viseme timeline to the real Ardi MP3 duration so the
    // mouth starts and ends with the voice, not a fixed 68 ms guess.
    const totalUnits = o.times.length ? o.times[o.times.length - 1] + o.durations[o.durations.length - 1] : 0;
    const unitMs = durationMs > 0 && totalUnits > 0
      ? Math.min(115, Math.max(32, durationMs / totalUnits)) : UNIT_MS;
    speech = { ...o, unitMs, start: performance.now() + Math.max(0, Number(delayMs) || 0) };
    window.__speech = speech; // diagnostics
  } catch (e) { console.error(e); }
};

// Expressions + zoom/brightness (standalone keys 1-4 and arrows).
window.__aksi = name => {
  if (!['senang', 'kaget', 'angguk', 'geleng'].includes(name)) return false;
  if (mode === 'avatar') {
    try { head.speakEmoji({ senang: '😍', kaget: '😲', angguk: '🙂', geleng: '😐' }[name]); } catch (e) {}
    return true;
  }
  aksi = name; aksiMulai = performance.now();
  return true;
};
window.__zoom = v => (zoom = clamp(parseFloat(v) || zoom, 0.5, 1.8));
window.__terang = v => (terang = clamp(parseFloat(v) || terang, 0.2, 2));
if (mode === 'hologram') {
  addEventListener('keydown', e => {
    if (/INPUT|SELECT|TEXTAREA/.test(e.target?.tagName || '')) return;
    const pilih = { Digit1: 'senang', Digit2: 'kaget', Digit3: 'angguk', Digit4: 'geleng' }[e.code];
    if (pilih) window.__aksi(pilih);
    if (e.code === 'ArrowUp') window.__zoom(zoom + 0.05);
    if (e.code === 'ArrowDown') window.__zoom(zoom - 0.05);
    if (e.code === 'ArrowRight') window.__terang(terang + 0.1);
    if (e.code === 'ArrowLeft') window.__terang(terang - 0.1);
  });
}
// Back-compat: old overlay called __talk(ms) with no text.
window.__talk = ms => { if (mode === 'hologram') talkUntil = performance.now() + (ms || 1200); };
// Gift accent: hologram glow flips orange<->blue, happy celebration face.
window.__hue = h => {
  holoTarget.set(h === 24 ? '#ff6a1f' : '#2f9bff');
  document.documentElement.style.setProperty('--glow', h === 24 ? 'rgba(255,106,0,.20)' : 'rgba(47,155,255,.20)');
  if (!ready) return;
  if (mode === 'avatar') {
    try {
      head.setMood('happy');
      if (head.lightSpot) head.lightSpot.color.set(h === 24 ? 0xff7a1a : 0x3b82f6);
    } catch (e) {}
  }
};
window.__celebrate = () => {
  if (!ready) return;
  if (mode === 'hologram') {
    celebrateUntil = performance.now() + 1800;
    window.__aksi('senang');
  } else try { head.speakEmoji('😍'); } catch (e) {}
};
