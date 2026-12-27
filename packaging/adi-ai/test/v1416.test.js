import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { sanitizeName, audioDeReserva } from '../src/tts.js';
import { geminiJawaban } from '../src/llm.js';

test('nama cadangan Bahasa Indonesia: teman, bukan amigo', () => {
  assert.equal(sanitizeName(''), 'teman');
  assert.equal(sanitizeName(null), 'teman');
  assert.equal(sanitizeName('12345'), 'teman');
  const norm = fs.readFileSync(new URL('../src/tiktok-normalizar.js', import.meta.url), 'utf8');
  assert.ok(!norm.includes("'amigo'"), 'tiktok-normalizar masih amigo');
});

test('suara cadangan mengembalikan teks yang diucapkan', async () => {
  const r = await audioDeReserva('gift');
  if (r !== null) {
    assert.equal(typeof r.file, 'string');
    assert.match(r.frase, /Makasih/);
  }
  const queue = fs.readFileSync(new URL('../src/queue.js', import.meta.url), 'utf8');
  assert.match(queue, /announcement\.phrase = reserva\.frase/);
});

test('overlay: timer generasi-aman, kotak tidak dipotong 9 detik', () => {
  const html = fs.readFileSync(new URL('../overlay/ai-host.html', import.meta.url), 'utf8');
  assert.match(html, /gen\+\+/);
  assert.match(html, /if\(g===gen\)setSpeaking\(false\)/);
  assert.match(html, /capAt\+dur\+1200/);
  assert.match(html, /— LISTENING —/);
  assert.match(html, /— SPEAKING —/);
  // hanya komentar yang dijawab yang tampil: tidak ada daftar komentar
  assert.ok(!/commentList|daftarKomentar/.test(html));
});

test('bukti Gemini: hitungan jawaban diekspor', () => {
  assert.equal(typeof geminiJawaban, 'number');
  const llm = fs.readFileSync(new URL('../src/llm.js', import.meta.url), 'utf8');
  assert.match(llm, /jawaban dari Gemini/);
  assert.match(llm, /bukan jawaban Gemini baru/);
});
