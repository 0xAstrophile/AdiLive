// Status TTS untuk AdiLive: satu baris JSON di stdout yang dibaca
// AdiLive (ADILIVE_FEED) lalu ditampilkan di Manage Broadcast +
// Live Feed. Tanpa ADILIVE_FEED=1 (Teddy standalone) tidak menulis
// apa pun, jadi output lama tidak berubah.
let ultimoEmitido = '';

/** Lupakan status terakhir (hanya untuk tes). */
export function reiniciarStatusTts() {
  ultimoEmitido = '';
}

/**
 * Emit status TTS yang jelas ke UI AdiLive.
 * State+engine yang sama tidak diulang (satu live bisa ratusan
 * frase, dan pesan pause Edge berubah tiap detik; Live Feed tidak
 * boleh penuh baris yang sama), tetapi perubahan state/engine
 * selalu lolos — mis. Edge pulih setelah fallback SAPI, atau
 * error player setelah fallback.
 * @param {{ state: 'ok'|'fallback'|'error', engine: string, message: string, error?: string }} status
 * @param {{ env?: NodeJS.ProcessEnv, write?: (linha: string) => void }} [opcoes] só para testes
 * @returns {boolean} true se a linha foi escrita
 */
export function emitTtsStatus(status, { env = process.env, write } = {}) {
  if (env.ADILIVE_FEED !== '1') return false;
  const payload = {
    kind: 'tts_status',
    state: status.state,
    engine: status.engine,
    message: String(status.message || '').slice(0, 500),
  };
  if (status.error) payload.error = String(status.error).slice(0, 500);
  const linha = `ADILIVE_FEED ${JSON.stringify(payload)}\n`;
  const chave = `${payload.state}|${payload.engine}`;
  if (chave === ultimoEmitido) return false;
  ultimoEmitido = chave;
  try {
    (write || ((s) => process.stdout.write(s)))(linha);
  } catch {
    return false;
  }
  return true;
}
