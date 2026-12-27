// Tampungan lokal jawaban Gemini: makin banyak nampung, makin bisa
// dipakai saat Gemini gagal / AI lokal dinyalakan Adi.
import fs from 'node:fs';
import path from 'node:path';
import { DADOS_DIR } from './config.js';

const FILE = path.join(DADOS_DIR, 'adi-ai-tampungan.json');
let cache = null;
const PT = /\b(bem-vindo|bem-vindos|brinde|pista|festa|passinho|galera|obrigado|obrigada|valeu|voce|nao|pra|chegou|danca|urso|noite|presente|compartilhou|seguidores|salve|manda|esse|essa|isso|aqui|hoje|quero|muito|todos|tudo|mundo|brilho|espalhou|segura|comecou|pessoal)\b|[ãõç]/i;
export const tampunganPortugues = (t) => PT.test(String(t || '').normalize('NFKD').replace(/\p{M}/gu, ''));
// Adi: jangan panggil sayang-sayang, username saja. Tampungan lama
// yang memakai panggilan mesra dibuang permanen seperti Portugis.
export const tampunganSayang = (t) => /\b(sayangku|sayang|beb|darling|sweetheart)\b/i.test(String(t || ''));
const tampunganDitolak = (t) => tampunganPortugues(t) || tampunganSayang(t);
function load() {
  if (cache) return cache;
  try { cache = JSON.parse(fs.readFileSync(FILE, 'utf8')); if (!Array.isArray(cache)) cache = []; }
  catch { cache = []; }
  // Tampungan lama Portugis dibuang permanen, tidak boleh diucapkan lagi.
  const bersih = cache.filter(x => x && !tampunganDitolak(x.a) && !tampunganDitolak(x.p));
  if (bersih.length !== cache.length) {
    cache = bersih;
    try { fs.mkdirSync(DADOS_DIR, { recursive: true }); fs.writeFileSync(FILE, JSON.stringify(cache)); } catch {}
  }
  return cache;
}
const kata = (t) => new Set(String(t).toLowerCase().replace(/[^a-z0-9 ]/g, ' ').split(/\s+/).filter(w => w.length > 2));
export function tampunganCount() { return load().length; }
export function tampunganSave(prompt, answer) {
  const p = String(prompt || '').trim(), a = String(answer || '').trim();
  if (!p || !a || tampunganDitolak(a) || tampunganDitolak(p)) return tampunganCount();
  const list = load();
  // Simpan banyak varian per prompt, jangan timpa: rotasi biar fresh.
  if (!list.some(x => x.p === p && x.a === a)) list.push({ p, a, t: Date.now() });
  if (list.length > 5000) list.splice(0, list.length - 5000);
  try { fs.mkdirSync(DADOS_DIR, { recursive: true }); fs.writeFileSync(FILE, JSON.stringify(list)); } catch {}
  return list.length;
}
const terakhirDipakai = new Set();
export function tampunganFind(prompt) {
  const want = kata(prompt);
  if (!want.size) return null;
  const kandidat = [];
  for (const x of load()) {
    const have = kata(x.p);
    let hit = 0; for (const w of want) if (have.has(w)) hit++;
    const s = hit / want.size;
    if (s >= 0.5) kandidat.push({ x, s });
  }
  if (!kandidat.length) return null;
  kandidat.sort((a, b) => b.s - a.s);
  const top = kandidat.filter(k => k.s >= kandidat[0].s - 0.01).map(k => k.x);
  // Rotasi: jangan pakai jawaban yang baru dipakai; acak dari varian segar.
  let segar = top.filter(x => !terakhirDipakai.has(x.a));
  if (!segar.length) { terakhirDipakai.clear(); segar = top; }
  const pilih = segar[Math.floor(Math.random() * segar.length)];
  terakhirDipakai.add(pilih.a);
  return pilih.a;
}
