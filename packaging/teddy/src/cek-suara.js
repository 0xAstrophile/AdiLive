// Tes Suara AI Host (tombol di Manage Broadcast AdiLive):
// sintesis satu frase (Edge TTS dulu, SAPI lokal Windows bila
// gagal) lalu putar ke output desktop default. AdiLive menangkap
// output itu lewat WASAPI loopback ke channel Desktop Audio di
// mixer, jadi meter Desktop Audio harus bergerak dan suara masuk
// stream selama channel tidak mute dan capture = semua desktop.
// Status di-emit sebagai ADILIVE_FEED tts_status untuk UI.
import { log } from './config.js';
import { audioDurationSeconds, play } from './player.js';
import { synthesize } from './tts.js';
import { emitTtsStatus } from './tts-status.js';

export const FRASE_TES = 'Halo Adi, ini tes suara AI Host AdiLive. Kalau meter Desktop Audio bergerak, suara ini masuk mixer dan stream.';

/**
 * Jalankan tes suara. Dependensi bisa diganti untuk unit test.
 * @param {{ frase?: string,
 *           synthesizeFn?: typeof synthesize,
 *           playFn?: typeof play,
 *           durationFn?: typeof audioDurationSeconds,
 *           emit?: typeof emitTtsStatus }} [opcoes]
 * @returns {Promise<{ ok: boolean, file?: string, via?: string, motivo?: string }>}
 */
export async function runTtsTest(opcoes = {}) {
  const {
    frase = FRASE_TES,
    synthesizeFn = synthesize,
    playFn = play,
    durationFn = audioDurationSeconds,
    emit = emitTtsStatus,
  } = opcoes;
  let file;
  try {
    file = await synthesizeFn(frase);
  } catch (e) {
    // synthesize() sudah emit status error rinci; jangan timpa.
    log('cek-suara', `sintesis gagal: ${e.message}`);
    return { ok: false, motivo: e.message };
  }
  const dur = (await durationFn(file).catch(() => 0)) || 0;
  const r = await playFn(file, dur > 0 ? { maxSeconds: dur + 10, esperadoSeg: dur } : { maxSeconds: 60 });
  if (!r.ok) {
    // play() sudah emit status error player.
    log('cek-suara', `putar gagal (${r.via}: ${r.motivo})`);
    return { ok: false, file, via: r.via, motivo: r.motivo };
  }
  const engine = /\.wav$/i.test(file) ? 'sapi' : 'edge';
  emit({
    state: 'ok',
    engine,
    message: `Tes suara berhasil via ${engine === 'sapi' ? 'TTS lokal Windows SAPI' : 'Edge TTS'} (player: ${r.via}). Suara diputar ke output desktop dan ditangkap WASAPI loopback ke mixer/stream; pastikan Desktop Audio tidak mute.`,
  });
  log('cek-suara', `OK (${engine}, player ${r.via}) -> ${file}`);
  return { ok: true, file, via: r.via };
}

// Execução direta: node src/cek-suara.js ["frase opcional"]
if (process.argv[1] && /cek-suara\.js$/.test(process.argv[1].replace(/\\/g, '/'))) {
  const frase = process.argv.slice(2).filter((a) => !a.startsWith('--')).join(' ') || FRASE_TES;
  runTtsTest({ frase })
    .then((r) => process.exit(r.ok ? 0 : 1))
    .catch((e) => {
      emitTtsStatus({ state: 'error', engine: 'cek-suara', message: `Tes suara gagal: ${e.message}`, error: e.message });
      process.exit(1);
    });
}
