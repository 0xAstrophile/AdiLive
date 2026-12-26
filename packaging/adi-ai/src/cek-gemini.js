// Tes Gemini API key (tombol Tes Gemini di Manage Broadcast):
// satu request kecil, status jelas model + respons / error.
// Key hanya dari env GEMINI_API_KEY, tidak pernah dicetak.
const key = (process.env.GEMINI_API_KEY || '').trim();
const model = process.env.GEMINI_MODEL || 'gemini-2.0-flash';
function emit(ok, message) {
  console.log('ADILIVE_FEED ' + JSON.stringify({ kind: 'gemini_status', ok, model, message }));
}
if (!key) { emit(false, 'Gemini belum aktif: API key kosong. Isi key gratis dari Google AI Studio.'); process.exit(1); }
try {
  const res = await fetch(`https://generativelanguage.googleapis.com/v1beta/models/${model}:generateContent`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', 'x-goog-api-key': key },
    body: JSON.stringify({ contents: [{ role: 'user', parts: [{ text: 'Balas satu kalimat pendek Bahasa Indonesia: sapa penonton LIVE.' }] }], generationConfig: { maxOutputTokens: 60, temperature: 0.7 } }),
    signal: AbortSignal.timeout(20000),
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) { emit(false, `Gemini gagal HTTP ${res.status}: ${data.error?.message || 'key/model ditolak'}`); process.exit(1); }
  const text = (data.candidates?.[0]?.content?.parts || []).map(x => x.text || '').join('').trim();
  if (!text) { emit(false, `Gemini ${model} merespons kosong.`); process.exit(1); }
  emit(true, `Gemini AKTIF (${model}): "${text.slice(0, 140)}"`);
} catch (e) {
  emit(false, `Gemini gagal: ${e.message}`);
  process.exit(1);
}
