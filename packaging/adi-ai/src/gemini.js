// Gemini Interactions API (checked 2026-12-26). Default model is
// gemini-3.8-flash; gemini-2.0-flash was shut down and returns 404.
// If the preferred model is unavailable for a key, ask the key which
// models it can use (GET /v1beta/models) and fall back in order.
// Transient capacity errors (notably HTTP 503 "high demand") also fall
// through to the next model immediately, then the whole candidate list
// is retried with exponential backoff + jitter. The caller's serial
// queue keeps the request alive across those retries, so a busy model
// does not drop the queued comment/gift.
export const GEMINI_DEFAULT_MODEL = 'gemini-3.8-flash';
export const GEMINI_FALLBACK_MODELS = ['gemini-3.8-flash', 'gemini-3.5-flash-lite', 'gemini-3.1-flash-lite'];
export const GEMINI_TRANSIENT_STATUSES = new Set([408, 429, 500, 502, 503, 504]);
const BASE = 'https://generativelanguage.googleapis.com/v1beta';

export function geminiCandidates(preferred) {
  const first = String(preferred || GEMINI_DEFAULT_MODEL).trim() || GEMINI_DEFAULT_MODEL;
  return [...new Set([first, ...GEMINI_FALLBACK_MODELS])];
}

export function extractGeminiText(data) {
  if (typeof data?.output_text === 'string' && data.output_text.trim()) return data.output_text;
  const fromSteps = (data?.steps || [])
    .filter(s => s?.type === 'model_output' || s?.type === 'output')
    .flatMap(s => s.content || [])
    .map(c => c?.text || '')
    .join('');
  if (fromSteps.trim()) return fromSteps;
  const fromOutputs = (data?.outputs || []).map(o => o?.text || o?.content?.map?.(c => c?.text || '').join('') || '').join('');
  if (fromOutputs.trim()) return fromOutputs;
  return (data?.candidates?.[0]?.content?.parts || []).map(x => x.text || '').join('');
}

// Daftar model per key di-cache 10 menit + dedupe in-flight.
// Dulu SETIAP panggilan Gemini nanya /models dulu: komentar =
// moderasi + balasan = 4 HTTP berurutan, itu sumber lambat utama.
const MODEL_LIST_TTL_MS = 10 * 60 * 1000;
const modelListCache = new Map(); // key -> { at, promise }
export function clearGeminiModelCache() { modelListCache.clear(); }
async function listModels(key, fetchImpl, timeoutMs) {
  const hit = modelListCache.get(key);
  if (hit && Date.now() - hit.at < MODEL_LIST_TTL_MS) return hit.promise;
  const promise = (async () => {
    try {
      const res = await fetchImpl(`${BASE}/models`, {
        headers: { 'x-goog-api-key': key },
        signal: AbortSignal.timeout(Math.min(timeoutMs, 10000)),
      });
      if (!res.ok) return null;
      const data = await res.json();
      return new Set((data.models || []).map(m => String(m.name || '').replace(/^models\//, '')));
    } catch { return null; }
  })();
  modelListCache.set(key, { at: Date.now(), promise });
  // Hasil null (jaringan/key gagal) jangan di-cache lama: coba lagi
  // panggilan berikutnya.
  promise.then(v => { if (!v && modelListCache.get(key)?.promise === promise) modelListCache.delete(key); });
  return promise;
}

const defaultSleep = (ms) => new Promise(resolve => setTimeout(resolve, ms));

/**
 * One stateless Interactions API call. messages: [{role, content}].
 * Returns { texto, cortado, pensou, model, attempts } or throws with
 * the exact last error. onStatus({state, model, status, attempt,
 * message}) reports fallback/retry/active so the UI can show which
 * model is actually answering.
 */
export async function geminiChat({
  key, model, messages, temperature, maxTokens, formato,
  timeoutMs = 20000, fetchImpl = fetch, onStatus,
  rounds = 2, sleepImpl = defaultSleep, randomImpl = Math.random,
}) {
  const system = messages.filter(m => m.role === 'system').map(m => m.content).join('\n');
  const input = messages.filter(m => m.role !== 'system')
    .map(m => `${m.role === 'assistant' ? 'Adi AI' : 'Pengguna'}: ${m.content}`).join('\n');
  let candidates = geminiCandidates(model);
  // Jangan blokir komentar pertama menunggu daftar model: beri
  // 250ms, lewat itu jalan dengan kandidat default dan cache
  // terisi di belakang untuk panggilan berikutnya.
  const available = await Promise.race([
    listModels(key, fetchImpl, timeoutMs),
    new Promise((r) => setTimeout(() => r(null), 250)),
  ]);
  if (available) {
    const filtered = candidates.filter(c => available.has(c));
    if (filtered.length) candidates = filtered;
  }
  const totalRounds = Math.max(1, rounds);
  let lastError;
  let attempt = 0;
  for (let round = 0; round < totalRounds; round++) {
    for (let i = 0; i < candidates.length; i++) {
      const candidate = candidates[i];
      attempt++;
      const body = {
        model: candidate,
        input,
        store: false,
        generation_config: { max_output_tokens: Math.max(512, maxTokens || 60) },
      };
      if (system) body.system_instruction = system;
      if (formato) body.response_format = { type: 'text', mime_type: 'application/json', schema: formato };
      let res;
      let data;
      try {
        res = await fetchImpl(`${BASE}/interactions`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json', 'x-goog-api-key': key, 'Api-Revision': '2026-05-20' },
          body: JSON.stringify(body),
          signal: AbortSignal.timeout(timeoutMs),
        });
        data = await res.json().catch(() => ({}));
      } catch (e) {
        // Network failure / timeout: another model (or the next round)
        // may well answer; never drop the queued request on this.
        lastError = new Error(`Gemini jaringan/timeout (${candidate}): ${e.message}`);
        const more = i + 1 < candidates.length || round + 1 < totalRounds;
        if (!more) throw lastError;
        const next = candidates[i + 1] || candidates[0];
        onStatus?.({ state: 'fallback', model: next, status: 0, attempt, message: `${candidate} gagal jaringan/timeout, mencoba ${next}...` });
        await sleepImpl(Math.min(1500, 100 * 2 ** attempt) + Math.floor(randomImpl() * 100));
        continue;
      }
      if (res.ok) {
        const texto = extractGeminiText(data);
        if (texto.trim()) {
          onStatus?.({ state: 'active', model: candidate, status: res.status, attempt, message: `Gemini AKTIF (${candidate})` });
          return { texto, cortado: false, pensou: false, model: candidate, attempts: attempt };
        }
        lastError = new Error(`Gemini ${candidate} merespons kosong`);
        const more = i + 1 < candidates.length || round + 1 < totalRounds;
        if (!more) throw lastError;
        const next = candidates[i + 1] || candidates[0];
        onStatus?.({ state: 'fallback', model: next, status: res.status, attempt, message: `${candidate} merespons kosong, mencoba ${next}...` });
        await sleepImpl(Math.min(1500, 100 * 2 ** attempt) + Math.floor(randomImpl() * 100));
        continue;
      }
      const message = data.error?.message || `HTTP ${res.status}`;
      lastError = new Error(`Gemini HTTP ${res.status} (${candidate}): ${message}`);
      const modelUnavailable = [400, 404].includes(res.status)
        && /model|not found|no longer available|not supported/i.test(message);
      const transient = GEMINI_TRANSIENT_STATUSES.has(res.status);
      // A bad key / permission error fails identically on every model:
      // report it exactly instead of burning the queue on retries.
      if (!modelUnavailable && !transient) throw lastError;
      const more = i + 1 < candidates.length || round + 1 < totalRounds;
      if (!more) throw lastError;
      const next = candidates[i + 1] || candidates[0];
      const reason = res.status === 503 ? 'penuh (503 high demand)' : `HTTP ${res.status}`;
      onStatus?.({
        state: i + 1 < candidates.length ? 'fallback' : 'retry',
        model: next, status: res.status, attempt,
        message: `Gemini ${candidate} ${reason}, mencoba ${next}...`,
      });
      // Short hop to the next model; longer exponential backoff before
      // a fresh round over the whole list. Jitter avoids retry storms.
      const base = i + 1 < candidates.length ? 50 : Math.min(2000, 400 * 2 ** round);
      await sleepImpl(base + Math.floor(randomImpl() * 100));
    }
  }
  throw lastError || new Error('Gemini tidak merespons');
}
