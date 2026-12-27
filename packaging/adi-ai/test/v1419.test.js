// v1.4.19: suara Adi AI digital lewat overlay (bukan loopback
// desktop yang bisu kalau mute), panggilan username saja.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { OverlayServer } from '../src/overlay-server.js';
import { ThankQueue } from '../src/queue.js';
import { tampunganSayang } from '../src/tampungan.js';

test('overlay menyajikan file suara Ardi lewat URL token', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'adi-audio-'));
  const file = path.join(dir, 'ardi.mp3');
  fs.writeFileSync(file, Buffer.from([0xff, 0xfb, 1, 2, 3]));
  const overlay = new OverlayServer();
  const url = overlay.urlAudio(file);
  assert.match(url, /^\/adi-audio\/[0-9a-f]{32}$/);
  await new Promise((resolve) => overlay.server.listen(0, '127.0.0.1', resolve));
  try {
    const port = overlay.server.address().port;
    const res = await fetch(`http://127.0.0.1:${port}${url}`);
    assert.equal(res.status, 200);
    assert.equal((await res.arrayBuffer()).byteLength, 5);
    const bad = await fetch(`http://127.0.0.1:${port}/adi-audio/deadbeef`);
    assert.equal(bad.status, 404);
  } finally {
    overlay.server.close();
  }
});

test('queue memakai jalur digital, bukan player desktop', async () => {
  const digital = [];
  const queue = new ThankQueue({
    _preparar: async (event) => ({
      announcement: { type: event.type, nome: event.user, phrase: `halo ${event.user}` },
      audioFiles: ['ardi.mp3'],
      duracoes: [0.01],
    }),
    tocarDigital: async (_a, files) => { digital.push(...files); return true; },
  });
  queue.push({ type: 'follow', user: 'favyourhero' });
  await new Promise((r) => setTimeout(r, 300));
  assert.deepEqual(digital, ['ardi.mp3']);
});

test('tampungan sayang ditolak', () => {
  assert.ok(tampunganSayang('Sayangku, makasih ya'));
  assert.ok(!tampunganSayang('Makasih ya, favyourhero'));
});

import { geminiChat, clearGeminiModelCache } from '../src/gemini.js';
test('latency: daftar model lambat tidak memblokir jawaban Gemini', async () => {
  clearGeminiModelCache();
  const fetchImpl = async (url) => {
    if (String(url).endsWith('/models')) {
      await new Promise((r) => setTimeout(r, 2000));
      return { ok: true, json: async () => ({ models: [] }) };
    }
    return { ok: true, status: 200, json: async () => ({ output_text: 'Halo favyourhero!' }) };
  };
  const t0 = Date.now();
  const r = await geminiChat({
    key: 'tes', model: 'gemini-3.5-flash-lite',
    messages: [{ role: 'user', content: 'halo' }], fetchImpl,
  });
  const ms = Date.now() - t0;
  assert.equal(r.texto, 'Halo favyourhero!');
  assert.equal(r.model, 'gemini-3.5-flash-lite');
  assert.ok(ms < 1000, `latency ${ms}ms harus di bawah 1000ms`);
});
