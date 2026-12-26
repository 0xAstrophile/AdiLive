import test from 'node:test';
import assert from 'node:assert/strict';
import { geminiChat, geminiCandidates, extractGeminiText, GEMINI_DEFAULT_MODEL } from '../src/gemini.js';

test('default model is current, never shut-down 2.0', () => {
  assert.equal(GEMINI_DEFAULT_MODEL, 'gemini-3.8-flash');
  assert.ok(!geminiCandidates().includes('gemini-2.0-flash'));
});

test('extracts output_text and steps', () => {
  assert.equal(extractGeminiText({ output_text: 'halo' }), 'halo');
  assert.equal(extractGeminiText({ steps: [{ type: 'model_output', content: [{ text: 'hai ' }, { text: 'bro' }] }] }), 'hai bro');
});

test('falls back to next model the key lists when preferred 404s', async () => {
  const calls = [];
  const fetchImpl = async (url, opts = {}) => {
    calls.push(url);
    if (url.endsWith('/models')) return { ok: true, json: async () => ({ models: [{ name: 'models/gemini-3.8-flash' }, { name: 'models/gemini-3.5-flash-lite' }] }) };
    const body = JSON.parse(opts.body);
    if (body.model === 'gemini-3.8-flash') return { ok: false, status: 404, json: async () => ({ error: { message: 'model no longer available' } }) };
    assert.equal(body.store, false);
    return { ok: true, status: 200, json: async () => ({ output_text: 'Halo penonton!' }) };
  };
  const r = await geminiChat({ key: 'k', messages: [{ role: 'system', content: 's' }, { role: 'user', content: 'hai' }], fetchImpl });
  assert.equal(r.model, 'gemini-3.5-flash-lite');
  assert.equal(r.texto, 'Halo penonton!');
  assert.ok(calls.some(u => u.endsWith('/interactions')));
});

test('bad key error does not retry every model', async () => {
  let posts = 0;
  const fetchImpl = async (url) => {
    if (url.endsWith('/models')) return { ok: false, status: 400, json: async () => ({}) };
    posts++;
    return { ok: false, status: 400, json: async () => ({ error: { message: 'API key not valid' } }) };
  };
  await assert.rejects(() => geminiChat({ key: 'bad', messages: [{ role: 'user', content: 'x' }], fetchImpl }), /API key not valid/);
  assert.equal(posts, 1);
});
