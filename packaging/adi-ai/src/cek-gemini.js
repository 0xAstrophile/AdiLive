// Tes Gemini API key (tombol Tes Gemini di Manage Broadcast):
// Interactions API, model terbaru + fallback dari daftar model key.
import { geminiChat, GEMINI_DEFAULT_MODEL } from './gemini.js';
const key = (process.env.GEMINI_API_KEY || '').trim();
const model = process.env.GEMINI_MODEL || GEMINI_DEFAULT_MODEL;
function emit(ok, message, usedModel = model) {
  console.log('ADILIVE_FEED ' + JSON.stringify({ kind: 'gemini_status', ok, model: usedModel, message }));
}
if (!key) { emit(false, 'Gemini belum aktif: API key kosong. Isi key gratis dari Google AI Studio.'); process.exit(1); }
try {
  const r = await geminiChat({ key, model, timeoutMs: 30000, maxTokens: 60,
    onStatus: (st) => { if (st.state !== 'active') emit(true, st.message, st.model); },
    messages: [{ role: 'user', content: 'Balas satu kalimat pendek Bahasa Indonesia: sapa penonton LIVE.' }] });
  emit(true, `Gemini AKTIF (${r.model}): "${r.texto.trim().slice(0, 140)}"`, r.model);
} catch (e) {
  emit(false, `Gemini gagal: ${e.message}`);
  process.exit(1);
}
