import test from 'node:test';
import assert from 'node:assert/strict';
import { catatUcapan, konteksFresh, ucapanRecente, parecidas } from '../src/llm.js';

test('konteks fresh melarang pengulangan riwayat ucapan', () => {
  ucapanRecente.length = 0;
  catatUcapan('Halo semua, ayo joget bareng malam ini!');
  const k = konteksFresh();
  assert.match(k, /VARIASI WAJIB/);
  assert.match(k, /DILARANG mengulang/);
  assert.match(k, /Halo semua/);
  assert.ok(parecidas('Halo semua ayo joget bareng malam ini', 'Halo semua, ayo joget bareng malam ini!'));
  ucapanRecente.length = 0;
});
