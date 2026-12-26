// Gemini Interactions API (checked 2026-12-26). Default model is
// gemini-3.8-flash; gemini-2.0-flash was shut down and returns 404.
// If the preferred model is unavailable for a key, ask the key which
// models it can use (GET /v1beta/models) and fall back in order.
export const GEMINI_DEFAULT_MODEL = 'gemini-3.8-flash';
export const GEMINI_FALLBACK_MODELS = ['gemini-3.8-flash', 'gemini-3.5-flash-lite', 'gemini-3.1-flash-lite'];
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

async function listModels(key, fetchImpl, timeoutMs) {
  try {
    const res = await fetchImpl(`${BASE}/models`, {
      headers: { 'x-goog-api-key': key },
      signal: AbortSignal.timeout(Math.min(timeoutMs, 10000)),
    });
    if (!res.ok) return null;
    const data = await res.json();
    return new Set((data.models || []).map(m => String(m.name || '').replace(/^models\//, '')));
  } catch { return null; }
}

/**
 * One stateless Interactions API call. messages: [{role, content}].
 * Returns { texto, cortado, pensou, model } or throws with exact error.
 */
export async function geminiChat({ key, model, messages, temperature, maxTokens, formato, timeoutMs = 20000, fetchImpl = fetch }) {
  const system = messages.filter(m => m.role === 'system').map(m => m.content).join('\n');
  const input = messages.filter(m => m.role !== 'system')
    .map(m => `${m.role === 'assistant' ? 'Adi AI' : 'Pengguna'}: ${m.content}`).join('\n');
  let candidates = geminiCandidates(model);
  const available = await listModels(key, fetchImpl, timeoutMs);
  if (available) {
    const filtered = candidates.filter(c => available.has(c));
    if (filtered.length) candidates = filtered;
  }
  let lastError;
  for (const candidate of candidates) {
    const body = {
      model: candidate,
      input,
      store: false,
      generation_config: { max_output_tokens: Math.max(512, maxTokens || 60) },
    };
    if (system) body.system_instruction = system;
    if (formato) body.response_format = { type: 'text', mime_type: 'application/json', schema: formato };
    const res = await fetchImpl(`${BASE}/interactions`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'x-goog-api-key': key, 'Api-Revision': '2026-05-20' },
      body: JSON.stringify(body),
      signal: AbortSignal.timeout(timeoutMs),
    });
    const data = await res.json().catch(() => ({}));
    if (res.ok) {
      const texto = extractGeminiText(data);
      if (texto.trim()) return { texto, cortado: false, pensou: false, model: candidate };
      lastError = new Error(`Gemini ${candidate} merespons kosong`);
      continue;
    }
    const message = data.error?.message || `HTTP ${res.status}`;
    lastError = new Error(`Gemini HTTP ${res.status} (${candidate}): ${message}`);
    // Only model-availability errors fall through to the next model;
    // a bad key / quota error would fail identically on every model.
    if (![400, 404].includes(res.status) || !/model|not found|no longer available|not supported/i.test(message)) throw lastError;
  }
  throw lastError || new Error('Gemini tidak merespons');
}
