import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { parecePortugues } from '../src/llm.js';
import { FRASES_RESERVA } from '../src/tts.js';
import { DESAFIOS } from '../src/desafio.js';
import { tampunganPortugues } from '../src/tampungan.js';

test('narasi Portugis lama terdeteksi dan dibuang', () => {
  assert.equal(parecePortugues('Bem-vindo à pista, rendrarair, segura o passinho que a festa só começou!'), true);
  assert.equal(parecePortugues('Um brinde pra rendrarair que espalhou o brilho dessa pista pra todo mundo!'), true);
  assert.equal(tampunganPortugues('Valeu por seguir, Beto!'), true);
});

test('ucapan Indonesia tidak terdeteksi Portugis', () => {
  for (const t of [
    'Selamat datang, Ana! Sini gabung, LIVE-nya lagi seru banget!',
    'Makasih banyak, Carla, sudah menyebarkan LIVE ini ke mana-mana!',
    'Target tercapai, teman-teman! Malam ini kita rayakan bareng-bareng!',
  ]) assert.equal(parecePortugues(t), false, t);
});

test('template cadangan dan tantangan Bahasa Indonesia', () => {
  const semua = [...Object.values(FRASES_RESERVA).flat(), ...DESAFIOS.map(d => d.anuncio)];
  for (const t of semua) assert.equal(parecePortugues(t), false, t);
});

test('prompt Gemini tidak berisi contoh Portugis', () => {
  const src = fs.readFileSync(new URL('../src/llm.js', import.meta.url), 'utf8');
  for (const kata of ['Bem-vindo', 'Um brinde', 'boa noite Teddy', 'manda um salve', 'live brasileira']) {
    assert.equal(src.includes(kata), false, kata);
  }
  assert.match(src, /WAJIB selalu menjawab hanya dalam Bahasa Indonesia/);
});

test('label visual Inggris contoh, narasi Indonesia', () => {
  const html = fs.readFileSync(new URL('../overlay/ai-host.html', import.meta.url), 'utf8');
  for (const kata of ['LISTENING', 'SPEAKING', 'Gift goal', 'NEON PINK', 'MAHKOTA 3D']) assert.ok(html.includes(kata), kata);
  assert.match(html, /el\.textContent=on\?'— SPEAKING —':'— LISTENING —'/);
});

import { PERSONAS, validasiPersona } from '../src/llm.js';
test('semua persona tombol Manage Broadcast ada definisinya (termasuk disco)', () => {
  for (const id of ['penyayang','sarjana','peramal','komedian','motivator','disco']) {
    assert.ok(PERSONAS[id]?.gaya, id);
    assert.ok(PERSONAS[id]?.contoh, id);
  }
});
test('validasi persona menolak jawaban nyeleneh', () => {
  assert.ok(validasiPersona('Bem-vindo, galera!', 'disco'));
  assert.ok(validasiPersona('Kamu pasti akan kaya tahun ini', 'peramal'));
  assert.equal(validasiPersona('Aura kamu sepertinya cerah, mungkin ada kabar baik', 'peramal'), null);
  assert.ok(validasiPersona('Aura kamu bagus sekali', 'sarjana'));
  assert.equal(validasiPersona('Makasih sudah mampir, favyourhero, semoga harimu lembut ya', 'penyayang'), null);
  // Adi: jangan panggil sayang-sayang, username saja — semua persona.
  for (const id of ['penyayang','sarjana','peramal','komedian','motivator','disco','teddy']) {
    assert.ok(validasiPersona('Sayangku, makasih sudah mampir ya', id), id);
    assert.ok(validasiPersona('Sayang, makasih hadiahnya', id), id);
  }
  assert.doesNotMatch(PERSONAS.penyayang.gaya, /sayang/i);
  assert.doesNotMatch(PERSONAS.penyayang.contoh, /sayang/i);
});
