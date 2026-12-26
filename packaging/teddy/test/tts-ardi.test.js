// Unit tests: TTS AI Host dikunci id-ID-ArdiNeural rate +10%,
// tanpa fallback SAPI/browser/voice lain (gagal = status error +
// retry di synthBuffer, bukan suara pengganti), ADILIVE_FEED
// status, WAV duration/player route, Tes Suara, dan overlay
// kepala-tengah tanpa kartu komentar. No network, no real audio.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import fsp from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { ROOT_DIR, TTS_RATE, TTS_VOICE, config } from '../src/config.js';
import { audioDurationSeconds, fallbackPlayerRoute, ffplayArgs, playWavScriptPath, powerShellPlayerScript, wavDurationSeconds } from '../src/player.js';
import { emitTtsStatus, reiniciarStatusTts } from '../src/tts-status.js';
import { runTtsTest } from '../src/cek-suara.js';
import { cacheFileFor, expressiveProsody, synthesizeEdgeOnly } from '../src/tts.js';

/** Minimal PCM WAV: 8000 Hz mono 16-bit, `seconds` long. */
function makeWav(seconds = 1, sampleRate = 8000) {
  const dataBytes = Math.floor(seconds * sampleRate) * 2;
  const buf = Buffer.alloc(44 + dataBytes);
  buf.write('RIFF', 0, 'ascii');
  buf.writeUInt32LE(36 + dataBytes, 4);
  buf.write('WAVE', 8, 'ascii');
  buf.write('fmt ', 12, 'ascii');
  buf.writeUInt32LE(16, 16);
  buf.writeUInt16LE(1, 20); // PCM
  buf.writeUInt16LE(1, 22); // mono
  buf.writeUInt32LE(sampleRate, 24);
  buf.writeUInt32LE(sampleRate * 2, 28); // byteRate
  buf.writeUInt16LE(2, 32);
  buf.writeUInt16LE(16, 34);
  buf.write('data', 36, 'ascii');
  buf.writeUInt32LE(dataBytes, 40);
  return buf;
}

async function tmpDir(t) {
  const dir = await fsp.mkdtemp(path.join(os.tmpdir(), 'adilive-tts-'));
  t.after(() => fsp.rm(dir, { recursive: true, force: true }));
  return dir;
}

test('voice dikunci Ardi +10%; TTS_VOICE lama tersimpan diabaikan', () => {
  assert.equal(TTS_VOICE, 'id-ID-ArdiNeural');
  assert.equal(TTS_RATE, '+10%');
  assert.equal(config.ttsVoice, 'id-ID-ArdiNeural');
  assert.equal(config.ttsRate, '+10%');
  // Proses baru dengan env lama (Gadis) tetap Ardi +10%.
  const out = execFileSync(
    process.execPath,
    ['--input-type=module', '-e', "import('./src/config.js').then(m=>console.log(m.config.ttsVoice, m.config.ttsRate))"],
    { cwd: ROOT_DIR, env: { ...process.env, TTS_VOICE: 'id-ID-GadisNeural', NODE_TEST_CONTEXT: '1' }, encoding: 'utf8' }
  );
  assert.equal(out.trim(), 'id-ID-ArdiNeural +10%');
});

test('prosodi semua persona/emosi persis rate +10%, tanpa pitch/volume', () => {
  const personaAwal = config.llm.persona;
  try {
    for (const persona of ['teddy', 'penyayang', 'sarjana', 'peramal', 'komedian', 'motivator', 'disco', 'tidak-ada']) {
      config.llm.persona = persona;
      for (const text of ['Halo!', 'Makasih banyak, wow keren!!', 'Kamu siapa?', 'Maaf, sedih sekali...', 'Biasa saja.']) {
        assert.deepEqual(expressiveProsody(text), { rate: '+10%' }, `${persona}: ${text}`);
      }
    }
  } finally {
    config.llm.persona = personaAwal;
  }
  assert.match(cacheFileFor('halo'), /\.mp3$/);
  assert.equal(cacheFileFor('halo'), cacheFileFor('halo'));
  assert.notEqual(cacheFileFor('halo'), cacheFileFor('halo!'));
});

test('tidak ada jalur fallback voice lain di paket teddy', () => {
  assert.equal(fs.existsSync(path.join(ROOT_DIR, 'src', 'sapi-tts.js')), false);
  assert.equal(fs.existsSync(path.join(ROOT_DIR, 'scripts', 'sapi-tts.ps1')), false);
  const files = [
    ...fs.readdirSync(path.join(ROOT_DIR, 'src')).filter((f) => f.endsWith('.js')).map((f) => path.join('src', f)),
    'overlay/ai-host.html',
    'overlay/index.html',
    'overlay/ai-host/head.src.js',
    'overlay/ai-host/head.bundle.js',
  ];
  for (const rel of files) {
    const src = fs.readFileSync(path.join(ROOT_DIR, rel), 'utf8');
    for (const token of ['System.Speech', 'synthesizeSapiWav', '__speakBrowser', 'ADILIVE_TTS_FORCE_SAPI', 'SpeechSynthesisUtterance', 'id-ID-GadisNeural']) {
      assert.ok(!src.includes(token), `${rel} masih mengandung ${token}`);
    }
  }
  // Player WAV (SoundPlayer) tetap ada: itu player file, bukan TTS.
  assert.ok(fs.existsSync(playWavScriptPath()), playWavScriptPath());
  assert.match(fs.readFileSync(playWavScriptPath(), 'utf8'), /SoundPlayer/);
});

test('Edge ok -> MP3 + status ok Ardi; Edge gagal -> error, tanpa suara pengganti', async (t) => {
  const dir = await tmpDir(t);
  const emitted = [];
  const ok = await synthesizeEdgeOnly('halo', {
    mp3File: path.join(dir, 'a.mp3'),
    edge: async () => Buffer.from('fake-mp3'),
    emit: (s) => emitted.push(s),
  });
  assert.equal(ok.engine, 'edge');
  assert.match(ok.file, /\.mp3$/);
  assert.equal(emitted[0].state, 'ok');
  assert.match(emitted[0].message, /id-ID-ArdiNeural rate \+10%/);

  emitted.length = 0;
  let sapiDipanggil = false;
  await assert.rejects(
    synthesizeEdgeOnly('halo Adi', {
      mp3File: path.join(dir, 'b.mp3'),
      edge: async () => { throw new Error('Edge TTS WebSocket error: 403'); },
      // Parameter lama seperti ini harus diabaikan total.
      sapi: async () => { sapiDipanggil = true; return { voice: 'Microsoft Andika' }; },
      emit: (s) => emitted.push(s),
    }),
    /TTS gagal: Edge TTS id-ID-ArdiNeural rate \+10% gagal setelah retry \(Edge TTS WebSocket error: 403\)\. Tidak ada fallback suara lain/
  );
  assert.equal(sapiDipanggil, false);
  assert.equal(fs.existsSync(path.join(dir, 'b.mp3')), false);
  assert.equal(emitted.length, 1);
  assert.equal(emitted[0].state, 'error');
  assert.equal(emitted[0].engine, 'edge');
});

test('ADILIVE_FEED status line format, opt-in, dedupe', () => {
  reiniciarStatusTts();
  const lines = [];
  const write = (s) => lines.push(s);
  assert.equal(emitTtsStatus({ state: 'ok', engine: 'edge', message: 'jalan' }, { env: {}, write }), false);
  assert.equal(lines.length, 0);
  const env = { ADILIVE_FEED: '1' };
  assert.equal(emitTtsStatus({ state: 'error', engine: 'edge', message: 'Edge gagal', error: '403' }, { env, write }), true);
  assert.equal(emitTtsStatus({ state: 'error', engine: 'edge', message: 'Edge gagal lagi', error: 'pause' }, { env, write }), false);
  assert.equal(emitTtsStatus({ state: 'ok', engine: 'edge', message: 'Edge pulih' }, { env, write }), true);
  assert.equal(lines.length, 2);
  assert.ok(lines[0].startsWith('ADILIVE_FEED '));
  const payload = JSON.parse(lines[0].slice('ADILIVE_FEED '.length));
  assert.deepEqual(payload, { kind: 'tts_status', state: 'error', engine: 'edge', message: 'Edge gagal', error: '403' });
  reiniciarStatusTts();
});

test('WAV duration from header and player route need no ffprobe/ffplay', async (t) => {
  assert.equal(wavDurationSeconds(makeWav(2)), 2);
  assert.equal(wavDurationSeconds(Buffer.from('not a wav at all, padding padding padding!!')), null);
  const dir = await tmpDir(t);
  const file = path.join(dir, 'x.wav');
  await fsp.writeFile(file, makeWav(1.5));
  const dur = await audioDurationSeconds(file, () => { throw new Error('ffprobe must not run for WAV'); });
  assert.equal(dur, 1.5);
  assert.equal(fallbackPlayerRoute('x.wav'), 'soundplayer');
  assert.equal(fallbackPlayerRoute('x.mp3'), 'powershell');
});

test('Tes Suara one-shot: Ardi ok status; failures honest, no fallback voice', async () => {
  const emitted = [];
  const ok = await runTtsTest({
    synthesizeFn: async () => '/tmp/tes.mp3',
    durationFn: async () => 3,
    playFn: async (file, opts) => {
      assert.equal(file, '/tmp/tes.mp3');
      assert.equal(opts.esperadoSeg, 3);
      return { ok: true, via: 'powershell' };
    },
    emit: (s) => emitted.push(s),
  });
  assert.equal(ok.ok, true);
  assert.equal(emitted[0].engine, 'edge');
  assert.match(emitted[0].message, /Tes suara berhasil via Edge TTS id-ID-ArdiNeural rate \+10%.*WASAPI loopback/);

  const synthFail = await runTtsTest({
    synthesizeFn: async () => { throw new Error('TTS gagal: tidak ada fallback suara lain'); },
    playFn: async () => { throw new Error('must not play'); },
    emit: () => {},
  });
  assert.equal(synthFail.ok, false);
});

test('overlay: kepala pas tengah, tanpa kartu komentar/chat, gift+caption tetap', () => {
  const aiHost = fs.readFileSync(path.join(ROOT_DIR, 'overlay', 'ai-host.html'), 'utf8');
  assert.match(aiHost, /#headwrap\{position:absolute;left:50%;top:50%;transform:translate\(-50%,-50%\)/);
  assert.ok(!aiHost.includes('holoBob'), 'animasi bob/geser harus hilang');
  const index = fs.readFileSync(path.join(ROOT_DIR, 'overlay', 'index.html'), 'utf8');
  assert.match(index, /#head\{position:absolute;left:50%;top:50%;transform:translate\(-50%,-50%\)/);
  for (const [name, html] of [['ai-host.html', aiHost], ['index.html', index]]) {
    for (const token of ['id="chat"', 'id="alert"', 'chatLine', 'commentText||', "getElementById('chat')", '$(\'chat\')', '$(\'alert\')']) {
      assert.ok(!html.includes(token), `${name} masih menampilkan visual komentar: ${token}`);
    }
    assert.ok(html.includes('id="caption"'), `${name}: caption ucapan host tetap`);
    assert.ok(html.includes('id="gifts"') && html.includes('burst()'), `${name}: gift animasi tetap`);
    assert.ok(html.includes("a.type==='gift'"), `${name}: gift tetap ditangani`);
    assert.ok(html.includes('if(a.phrase)caption(a.phrase)'), `${name}: host tetap balas bersuara+caption`);
  }
  const headSrc = fs.readFileSync(path.join(ROOT_DIR, 'overlay', 'ai-host', 'head.src.js'), 'utf8');
  assert.ok(headSrc.includes('kepala.rotation.set(0, 0, 0)'), 'rotasi dasar kepala harus 0 (tidak miring)');
  assert.ok(headSrc.includes('kepala.position.set(0, 0, 0)'), 'posisi kepala harus 0 (tidak geser)');
});

test('jalur audio ke mixer: level penuh deterministik + format 96k', () => {
  // Pola channel mixer AdiStudio: gain tetap penuh, bukan default
  // aplikasi (WPF MediaPlayer Volume default 0.5 = setengah level).
  assert.deepEqual(ffplayArgs('x.mp3'), ['-nodisp', '-autoexit', '-loglevel', 'quiet', '-volume', '100', 'x.mp3']);
  assert.match(powerShellPlayerScript(), /\$p\.Volume = 1\.0;/);
  const tts = fs.readFileSync(path.join(ROOT_DIR, 'src', 'tts.js'), 'utf8');
  assert.ok(tts.includes('AUDIO_24KHZ_96KBITRATE_MONO_MP3'), 'Edge output harus 96k mono');
  assert.ok(!tts.includes('AUDIO_24KHZ_48KBITRATE_MONO_MP3'), 'format 48k lama tidak boleh kepakai');
  const player = fs.readFileSync(path.join(ROOT_DIR, 'src', 'player.js'), 'utf8');
  assert.ok(player.includes('retry sekali'), 'player native gagal-di-awal harus retry sekali');
});
