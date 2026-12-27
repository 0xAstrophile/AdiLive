// Pengucapan lancar: teks suara dihaluskan, player hangat tanpa
// spawn per kalimat, kalimat berikutnya disiapkan (prefetch)
// sebelum yang sekarang selesai bicara. Tanpa jaringan/audio asli.
import assert from 'node:assert/strict';
import test from 'node:test';
import { warmPlayerScript } from '../src/player.js';
import { ThankQueue } from '../src/queue.js';
import { lancarUntukSuara, ssmlInner } from '../src/tts.js';

test('teks suara: elipsis/titik koma/garis pisah jadi jeda napas pendek', () => {
  assert.equal(lancarUntukSuara('Halo... apa kabar; sehat — kan?'), 'Halo, apa kabar, sehat, kan?');
  assert.equal(lancarUntukSuara('Wah!! Seru banget… lanjut'), 'Wah! Seru banget, lanjut.');
  assert.equal(lancarUntukSuara('Satu,dua.Tiga'), 'Satu, dua. Tiga.');
  // Intonasi: tanya naik, seru berenergi, titik turun — tidak diratakan.
  assert.equal(lancarUntukSuara('Kamu sudah makan belum'), 'Kamu sudah makan belum?');
  assert.equal(lancarUntukSuara('Makasih hadiahnya, favyourhero!'), 'Makasih hadiahnya, favyourhero!');
  assert.equal(lancarUntukSuara('Selamat datang di LIVE ini'), 'Selamat datang di LIVE ini.');
  assert.ok(!ssmlInner('Halo... dunia').includes('...'));
});

test('warm player: satu proses, protokol READY/DONE, tanpa ekor 300ms', () => {
  const script = warmPlayerScript();
  assert.ok(script.includes("WriteLine('READY')"));
  assert.ok(script.includes("WriteLine('DONE')"));
  assert.ok(script.includes('ReadLine()'));
  assert.ok(!script.includes('+ 300'));
  // Add-Type hanya sekali (di luar loop baca baris)
  assert.equal(script.match(/Add-Type/g).length, 1);
  assert.ok(script.indexOf('Add-Type') < script.indexOf('while ($true)'));
});

test('kalimat berikutnya disiapkan sebelum yang sekarang selesai', async () => {
  const urutan = [];
  const queue = new ThankQueue({
    _preparar: async (event) => {
      urutan.push(`siap:${event.user}`);
      return {
        announcement: { type: event.type, nome: event.user, phrase: `halo ${event.user}` },
        audioFiles: ['x.mp3'],
        duracoes: [0.05],
      };
    },
    _tocar: async (announcement) => {
      urutan.push(`mulai:${announcement.nome}`);
      await new Promise((r) => setTimeout(r, 60));
      urutan.push(`selesai:${announcement.nome}`);
    },
  });
  queue.push({ type: 'follow', user: 'satu' });
  queue.push({ type: 'follow', user: 'dua' });
  queue.push({ type: 'follow', user: 'tiga' });
  await new Promise((r) => setTimeout(r, 400));
  // Prefetch: dua+tiga siap sebelum satu selesai bicara, jadi
  // tidak ada jeda persiapan antar kalimat.
  assert.ok(urutan.indexOf('siap:dua') < urutan.indexOf('selesai:satu'), urutan.join(','));
  assert.ok(urutan.indexOf('siap:tiga') < urutan.indexOf('selesai:satu'), urutan.join(','));
  assert.deepEqual(
    urutan.filter((u) => u.startsWith('mulai:')),
    ['mulai:satu', 'mulai:dua', 'mulai:tiga'],
  );
});
