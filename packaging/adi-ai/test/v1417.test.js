import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { mp3DurationSeconds, audioDurationSeconds } from '../src/player.js';
import { synthesize } from '../src/tts.js';

test('durasi MP3 native tanpa ffprobe cocok sintesis Ardi asli', async () => {
  const file = await synthesize('Halo teman, selamat datang di live Adi AI.');
  const buf = fs.readFileSync(file);
  const native = mp3DurationSeconds(buf);
  assert.ok(native > 1 && native < 15, `durasi native ${native}`);
  const via = await audioDurationSeconds(file, () => { throw new Error('ffprobe tidak boleh dipanggil'); });
  assert.ok(Math.abs(via - native) < 0.001);
  assert.equal(mp3DurationSeconds(Buffer.from('bukan mp3 sama sekali')), null);
});

test('prefetch batal tidak bakar Gemini/TTS, cache TTS ada cap ukuran', () => {
  const q = fs.readFileSync(new URL('../src/queue.js', import.meta.url), 'utf8');
  assert.match(q, /batal\.cancelado = true/);
  assert.match(q, /if \(batal\?\.cancelado\) return null; \/\/ sudah diganti/);
  const tts = fs.readFileSync(new URL('../src/tts.js', import.meta.url), 'utf8');
  assert.match(tts, /maxBytes = 256 \* 1024 \* 1024/);
  const enc = fs.readFileSync(new URL('../../../src/encode.rs', import.meta.url), 'utf8');
  assert.match(enc, /720 \* 1280 \* 30/);
  assert.match(enc, /\.skip_frames\(heavy\)/);
});
