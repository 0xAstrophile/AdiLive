// Unit tests: Edge TTS -> Windows SAPI fallback, ADILIVE_FEED
// status, WAV duration/player route without ffplay/ffprobe, and
// the Tes Suara one-shot. No network, no Windows, no real audio:
// Edge and PowerShell are fakes injected through the seams.
import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import fs from 'node:fs';
import fsp from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { audioDurationSeconds, fallbackPlayerRoute, wavDurationSeconds } from '../src/player.js';
import {
  cultureFromEdgeVoice,
  playWavScriptPath,
  sapiInvocation,
  sapiRateFromProsody,
  sapiScriptPath,
  synthesizeSapiWav,
} from '../src/sapi-tts.js';
import { emitTtsStatus, reiniciarStatusTts } from '../src/tts-status.js';
import { runTtsTest } from '../src/cek-suara.js';
import { sapiCacheFileFor, sapiFallbackMode, synthesizeWithFallback } from '../src/tts.js';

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

/** Fake child_process.spawn result. */
function fakeProcess({ code = 0, stdout = '', stderr = '', onSpawn } = {}) {
  const p = new EventEmitter();
  p.stdout = new EventEmitter();
  p.stderr = new EventEmitter();
  p.kill = () => {};
  queueMicrotask(() => {
    onSpawn?.();
    if (stdout) p.stdout.emit('data', stdout);
    if (stderr) p.stderr.emit('data', stderr);
    p.emit('close', code);
  });
  return p;
}

test('bundled SAPI + SoundPlayer scripts exist in the package', () => {
  assert.ok(fs.existsSync(sapiScriptPath()), sapiScriptPath());
  assert.ok(fs.existsSync(playWavScriptPath()), playWavScriptPath());
  const sapi = fs.readFileSync(sapiScriptPath(), 'utf8');
  assert.match(sapi, /System\.Speech/);
  assert.match(sapi, /SetOutputToWaveFile/);
  assert.match(fs.readFileSync(playWavScriptPath(), 'utf8'), /SoundPlayer/);
});

test('culture/rate mapping and SAPI invocation keep text in env, not args', () => {
  assert.equal(cultureFromEdgeVoice('id-ID-ArdiNeural'), 'id-ID');
  assert.equal(cultureFromEdgeVoice('id-ID-GadisNeural'), 'id-ID');
  assert.equal(cultureFromEdgeVoice('pt-BR-AntonioNeural'), 'pt-BR');
  assert.equal(cultureFromEdgeVoice(''), 'id-ID');
  assert.equal(sapiRateFromProsody({ rate: '+20%' }), 2);
  assert.equal(sapiRateFromProsody({ rate: '-16%' }), -2);
  assert.equal(sapiRateFromProsody({}), 0);

  const inv = sapiInvocation('halo "dunia"; rm -rf', 'C:\\tmp\\x.wav', { voice: 'id-ID-ArdiNeural' });
  assert.equal(inv.cmd, 'powershell.exe');
  assert.ok(inv.args.includes('-File'));
  assert.ok(!inv.args.join(' ').includes('halo'), 'chat text must not be in argv');
  assert.equal(inv.env.TEDDY_TTS_TEXT, 'halo "dunia"; rm -rf');
  assert.equal(inv.env.TEDDY_TTS_CULTURE, 'id-ID');
  assert.equal(sapiFallbackMode({ ADILIVE_TTS_FORCE_SAPI: '1' }), 'force');
  assert.equal(sapiFallbackMode({ ADILIVE_TTS_DISABLE_SAPI: '1' }), 'off');
  assert.equal(sapiFallbackMode({}), 'auto');
  assert.match(sapiCacheFileFor('halo'), /\.wav$/);
});

test('synthesizeSapiWav runs bundled script and validates WAV', async (t) => {
  const dir = await tmpDir(t);
  const out = path.join(dir, 'sapi.wav');
  let seen;
  const criarProcesso = (cmd, args, opts) => {
    seen = { cmd, args, opts };
    return fakeProcess({
      stdout: 'Microsoft Andika\r\n',
      onSpawn: () => fs.writeFileSync(out, makeWav(1)),
    });
  };
  const r = await synthesizeSapiWav('halo Adi', out, { platform: 'win32', criarProcesso });
  assert.equal(r.voice, 'Microsoft Andika');
  assert.equal(seen.cmd, 'powershell.exe');
  assert.equal(seen.opts.env.TEDDY_TTS_TEXT, 'halo Adi');
  assert.equal(seen.opts.env.TEDDY_TTS_OUTPUT, out);
});

test('synthesizeSapiWav fails clearly: non-Windows, PS error, empty WAV', async (t) => {
  const dir = await tmpDir(t);
  await assert.rejects(
    synthesizeSapiWav('halo', path.join(dir, 'a.wav'), { platform: 'linux' }),
    /hanya ada di Windows/
  );
  await assert.rejects(
    synthesizeSapiWav('halo', path.join(dir, 'b.wav'), {
      platform: 'win32',
      criarProcesso: () => fakeProcess({ code: 1, stderr: 'SAPI TTS gagal: voice tidak ada\n' }),
    }),
    /SAPI lokal gagal: SAPI TTS gagal: voice tidak ada/
  );
  await assert.rejects(
    synthesizeSapiWav('halo', path.join(dir, 'c.wav'), {
      platform: 'win32',
      criarProcesso: () => fakeProcess({ onSpawn: () => fs.writeFileSync(path.join(dir, 'c.wav'), 'nope') }),
    }),
    /WAV kosong\/tidak valid/
  );
});

test('fallback: Edge ok stays MP3 and emits ok', async (t) => {
  const dir = await tmpDir(t);
  const emitted = [];
  const r = await synthesizeWithFallback('halo', {
    mp3File: path.join(dir, 'a.mp3'),
    wavFile: path.join(dir, 'a.wav'),
    edge: async () => Buffer.from('fake-mp3'),
    sapi: async () => { throw new Error('must not run'); },
    platform: 'win32',
    emit: (s) => emitted.push(s),
  });
  assert.equal(r.engine, 'edge');
  assert.match(r.file, /\.mp3$/);
  assert.equal(emitted[0].state, 'ok');
  assert.equal(emitted[0].engine, 'edge');
});

test('fallback: Edge fails -> SAPI WAV + fallback status for UI', async (t) => {
  const dir = await tmpDir(t);
  const emitted = [];
  const r = await synthesizeWithFallback('halo Adi', {
    mp3File: path.join(dir, 'a.mp3'),
    wavFile: path.join(dir, 'a.wav'),
    edge: async () => { throw new Error('Edge TTS WebSocket error: 403'); },
    sapi: async (wavTmp) => { await fsp.writeFile(wavTmp, makeWav(1)); return { voice: 'Microsoft Andika' }; },
    platform: 'win32',
    emit: (s) => emitted.push(s),
  });
  assert.equal(r.engine, 'sapi');
  assert.match(r.file, /\.wav$/);
  assert.ok(fs.existsSync(r.file));
  assert.equal(emitted.length, 1);
  assert.equal(emitted[0].state, 'fallback');
  assert.match(emitted[0].message, /Edge TTS gagal.*403.*TTS lokal Windows SAPI.*Microsoft Andika/);
  assert.match(emitted[0].message, /masuk mixer\/stream lewat output desktop \+ WASAPI loopback/);
});

test('fallback: both fail -> clear combined error emitted', async (t) => {
  const dir = await tmpDir(t);
  const emitted = [];
  await assert.rejects(
    synthesizeWithFallback('halo', {
      mp3File: path.join(dir, 'a.mp3'),
      wavFile: path.join(dir, 'a.wav'),
      edge: async () => { throw new Error('timeout 15s'); },
      sapi: async () => { throw new Error('SAPI lokal gagal: tidak ada voice'); },
      platform: 'win32',
      emit: (s) => emitted.push(s),
    }),
    /TTS gagal total: Edge TTS gagal \(timeout 15s\); SAPI lokal Windows juga gagal/
  );
  assert.equal(emitted[0].state, 'error');
  assert.match(emitted[0].message, /Settings > Time & language > Speech/);
});

test('fallback: force SAPI skips Edge; off/non-Windows never fakes voice', async (t) => {
  const dir = await tmpDir(t);
  const forced = await synthesizeWithFallback('halo', {
    mp3File: path.join(dir, 'f.mp3'),
    wavFile: path.join(dir, 'f.wav'),
    edge: async () => { throw new Error('must not run'); },
    sapi: async (wavTmp) => { await fsp.writeFile(wavTmp, makeWav(1)); return { voice: 'Andika' }; },
    platform: 'win32',
    mode: 'force',
    emit: () => {},
  });
  assert.equal(forced.engine, 'sapi');

  await assert.rejects(
    synthesizeWithFallback('halo', {
      mp3File: path.join(dir, 'o.mp3'),
      wavFile: path.join(dir, 'o.wav'),
      edge: async () => { throw new Error('403'); },
      sapi: async () => { throw new Error('must not run'); },
      platform: 'linux',
      emit: () => {},
    }),
    /SAPI lokal hanya ada di Windows/
  );
});

test('ADILIVE_FEED status line format, opt-in, dedupe', () => {
  reiniciarStatusTts();
  const lines = [];
  const write = (s) => lines.push(s);
  assert.equal(emitTtsStatus({ state: 'ok', engine: 'edge', message: 'jalan' }, { env: {}, write }), false);
  assert.equal(lines.length, 0);
  const env = { ADILIVE_FEED: '1' };
  assert.equal(emitTtsStatus({ state: 'fallback', engine: 'sapi', message: 'pakai SAPI', error: '403' }, { env, write }), true);
  // Same state+engine repeats are suppressed even if the message
  // wording changes (Edge pause countdown), so Live Feed stays clean.
  assert.equal(emitTtsStatus({ state: 'fallback', engine: 'sapi', message: 'pakai SAPI (pause 42s)', error: 'pause' }, { env, write }), false);
  assert.equal(emitTtsStatus({ state: 'ok', engine: 'edge', message: 'Edge pulih' }, { env, write }), true);
  assert.equal(lines.length, 2);
  assert.ok(lines[0].startsWith('ADILIVE_FEED '));
  const payload = JSON.parse(lines[0].slice('ADILIVE_FEED '.length));
  assert.deepEqual(payload, { kind: 'tts_status', state: 'fallback', engine: 'sapi', message: 'pakai SAPI', error: '403' });
  reiniciarStatusTts();
});

test('WAV duration from header and player route need no ffprobe/ffplay', async (t) => {
  assert.equal(wavDurationSeconds(makeWav(2)), 2);
  assert.equal(wavDurationSeconds(Buffer.from('not a wav at all, padding padding padding!!')), null);
  const dir = await tmpDir(t);
  const file = path.join(dir, 'sapi.wav');
  await fsp.writeFile(file, makeWav(1.5));
  const dur = await audioDurationSeconds(file, () => { throw new Error('ffprobe must not run for WAV'); });
  assert.equal(dur, 1.5);
  assert.equal(fallbackPlayerRoute('x.wav'), 'soundplayer');
  assert.equal(fallbackPlayerRoute('x.WAV'), 'soundplayer');
  assert.equal(fallbackPlayerRoute('x.mp3'), 'powershell');
});

test('Tes Suara one-shot: synthesize + play + ok status; failures honest', async () => {
  const emitted = [];
  const ok = await runTtsTest({
    synthesizeFn: async () => '/tmp/tes.wav',
    durationFn: async () => 3,
    playFn: async (file, opts) => {
      assert.equal(file, '/tmp/tes.wav');
      assert.equal(opts.esperadoSeg, 3);
      return { ok: true, via: 'soundplayer' };
    },
    emit: (s) => emitted.push(s),
  });
  assert.equal(ok.ok, true);
  assert.equal(emitted[0].state, 'ok');
  assert.match(emitted[0].message, /Tes suara berhasil via TTS lokal Windows SAPI.*WASAPI loopback/);

  const synthFail = await runTtsTest({
    synthesizeFn: async () => { throw new Error('TTS gagal total'); },
    playFn: async () => { throw new Error('must not play'); },
    emit: () => {},
  });
  assert.equal(synthFail.ok, false);

  const playFail = await runTtsTest({
    synthesizeFn: async () => '/tmp/tes.mp3',
    durationFn: async () => 2,
    playFn: async () => ({ ok: false, via: 'powershell', motivo: 'kode 1' }),
    emit: () => {},
  });
  assert.equal(playFail.ok, false);
  assert.equal(playFail.via, 'powershell');
});
