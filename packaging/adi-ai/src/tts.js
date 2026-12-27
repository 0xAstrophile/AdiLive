// Edge TTS (gratuito, sem API key) com cache de áudios em disco.
// Gera MP3 em assets/audio/cache/<hash-da-frase>.mp3 e reusa se já existir.
// Suara dikunci persis id-ID-ArdiNeural rate +10% (voice video Adi);
// persona hanya beda teks/gaya, prosodi tidak diubah. TIDAK ada
// fallback voice lain: SAPI lokal/browser speechSynthesis sudah
// dihapus atas permintaan Adi (suara pengganti jelek). Bila Edge
// gagal: retry terbatas (synthBufferComRepeticao), lalu status
// error di-emit ke AdiLive via ADILIVE_FEED (tts-status.js) untuk
// UI Manage Broadcast dan frase itu keluar tanpa suara — bukan
// dengan voice lain. Frase generik cadangan yang sudah ter-cache
// tetap Ardi +10% (kunci cache di bawah), jadi boleh dipakai.
import { spawn } from 'node:child_process';
import https from 'node:https';
import net from 'node:net';
import tls from 'node:tls';
import { createHash, randomBytes } from 'node:crypto';
import fs from 'node:fs/promises';
import path from 'node:path';
import { MsEdgeTTS, OUTPUT_FORMAT } from 'msedge-tts';
import { AUDIO_CACHE_DIR, TTS_RATE, TTS_VOICE, config, log } from './config.js';
import { apelidoBloqueado } from './moderation.js';
import { emitTtsStatus } from './tts-status.js';

// Emoji "de verdade": pictogramas, bandeiras, tons de pele e os conectores de sequência
// (ZWJ, seletor de variação, keycap). Não usar \p{Emoji_Component}: ele inclui os dígitos
// 0-9, # e * (por causa dos keycaps) e apagava "DiscoFan42" -> "DiscoFan".
// Os conectores (ZWJ, seletores de variação, keycap) ficam fora da classe: dentro dela eles se
// "grudam" no caractere vizinho e a regex fica enganosa de ler.
const EMOJI_RE = /[\p{Extended_Pictographic}\p{Regional_Indicator}\u{1F3FB}-\u{1F3FF}]|\u200D|\uFE0E|\uFE0F|\u20E3/gu;
const URL_RE = /https?:\/\/\S+|www\.\S+/gi;

// Edge TTS é serviço de rede e o msedge-tts não tem timeout próprio: uma conexão pendurada
// deixava a fila esperando para sempre, e o Teddy emudecia até o fim da live.
const TTS_TIMEOUT_MS = 15000;

// Disjuntor: com o Edge TTS fora do ar, cada fala esperava até 15s antes de desistir —
// 20 eventos sem cache eram 5 minutos de fila parada. Depois de 2 falhas seguidas, a rede
// fica em pausa por 60s (o cache continua funcionando normalmente nesse tempo).
const FALHAS_PARA_PAUSAR = 2;
const PAUSA_TTS_MS = 60000;
// Serviço lento, que derruba o pedido em vez de segurar a fila: pausa curta. Com 60s, uma hora
// de lentidão deixava quase todo agradecimento com a fala de reserva, sem o nome.
const PAUSA_TTS_CURTA_MS = 20000;
let falhasSeguidasTts = 0;
let ttsPausadoAte = 0;

/** true enquanto o disjuntor do Edge TTS estiver aberto (sem tentar a rede). */
export function ttsEmPausa() {
  return Date.now() < ttsPausadoAte;
}

/** O disjuntor em si (separado da rede para poder ser testado). */
export const disjuntorTts = {
  /** Lança erro se a voz pela rede estiver em pausa. */
  verificar() {
    if (ttsEmPausa()) {
      throw new Error(`Edge TTS em pausa por ${Math.ceil((ttsPausadoAte - Date.now()) / 1000)}s após falhas seguidas`);
    }
  },
  sucesso() {
    falhasSeguidasTts = 0;
  },
  /** @param {{ semResposta?: boolean }} [erro] semResposta: segurou a fila até o prazo */
  falha(erro = { semResposta: true }) {
    if (++falhasSeguidasTts >= FALHAS_PARA_PAUSAR) {
      const pausaMs = erro.semResposta ? PAUSA_TTS_MS : PAUSA_TTS_CURTA_MS;
      ttsPausadoAte = Date.now() + pausaMs;
      log('tts', `Edge TTS falhou ${falhasSeguidasTts} vezes seguidas: voz pela rede em pausa por ${pausaMs / 1000}s (o cache continua valendo)`);
    }
  },
  /** Força a pausa (estúdio de ensaio: simula o Edge TTS fora do ar). */
  forcarPausa(ms) {
    ttsPausadoAte = Date.now() + ms;
    log('tts', `voz pela rede em pausa forçada por ${Math.round(ms / 1000)}s (ensaio)`);
  },
  /** Só para testes: volta ao estado inicial. */
  reiniciar() {
    falhasSeguidasTts = 0;
    ttsPausadoAte = 0;
  },
};

// Falas genéricas (sem nome) geradas quando a voz está funcionando e guardadas no cache.
// Se o Edge TTS cair no meio da live, o anúncio usa uma delas em vez de sair mudo.
export const FRASES_RESERVA = {
  gift: ['Makasih hadiahnya, kamu luar biasa!', 'Makasih banyak hadiahnya, LIVE ini makin meriah!'],
  follow: ['Makasih sudah follow!'],
  share: ['Makasih sudah membagikan LIVE ini!'],
  likes: ['Hujan like! Ayo moonwalk!'],
  join: ['Selamat datang di LIVE Adi AI!'],
  meta: ['Target tercapai! Makasih semuanya!'],
  milestone: ['LIVE makin ramai! Makasih teman-teman!'],
  challenge_win: ['Kita punya juara! Selamat ya!'],
  idle: ['Komentar dong, Adi AI lagi menunggu!'],
  retorno: ['Lihat siapa yang kembali! Senang ketemu lagi!'],
  coletiva: ['Selamat datang semuanya di LIVE Adi AI!'],
  memoria: ['Siap, dicatat!'],
};

/**
 * Deixa o apelido pronto para a voz e o overlay: sem emoji, link e símbolo; mantém letras
 * (com acento) e números. Vazio, só números ou barrado pela moderação vira "teman" (Bahasa Indonesia).
 */
export function sanitizeName(raw) {
  if (!raw) return 'teman';
  // Modera o apelido ORIGINAL antes de limpar: a limpeza tira pontuação e símbolos, e o
  // filtro usa justamente eles para pegar disfarces como "p.o.r.r.a" e links.
  if (apelidoBloqueado(String(raw))) return 'teman';
  const clean = String(raw)
    .normalize('NFKC') // letras "estilizadas" (𝓛𝓾𝓷𝓪) viram letras comuns, que o TTS lê
    // Invisível some em vez de virar espaço: "Lu<zero width>na" era lido "Lu na", e o "nome em
    // branco" (U+3164, que o Unicode conta como letra) passava e a frase saía sem nome.
    .replace(/\p{Default_Ignorable_Code_Point}/gu, '')
    .replace(URL_RE, ' ')
    .replace(EMOJI_RE, ' ')
    .replace(/[^\p{L}\p{N} ]/gu, ' ')
    .replace(/\d{5,}/g, ' ') // "user8472910384": o TTS leria "oito bilhões..."
    .replace(/\s+/g, ' ')
    .trim();
  // Corta por caractere, não por unidade UTF-16 (slice podia partir uma letra ao meio)
  const curto = Array.from(clean).slice(0, 40).join('').trim();
  if (!curto || /^user$/i.test(curto) || apelidoBloqueado(curto)) return 'teman';
  return curto;
}

// O texto é inserido em SSML pelo msedge-tts; escapar entidades XML.
function escapeXml(text) {
  return text
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&apos;');
}

// Prosodi dikunci: persis Ardi +10% untuk semua persona dan semua
// emosi tanda baca. Dulu per-persona pitch/rate/volume digeser
// (penyayang -6%, peramal -14%, disco +16Hz, dst) sehingga suara
// berubah-ubah dan jelek; sekarang persona hanya beda teks/gaya
// bicara dari LLM/frase, voice+rate tidak pernah diganti. Nama
// fungsi dipertahankan supaya pemanggil lama tidak berubah.
export function expressiveProsody(_text) {
  return { rate: TTS_RATE };
}
// SSML inner text: PLAIN escaped text only. Do NOT insert <break>
// elements: proven 26/12/2026 against the live Edge service that a
// single <break time="220ms"/> makes the server close the stream
// after turn.start/response with 0 audio bytes and no turn.end
// ("Stream closed before the synthesis completed"), while the same
// phrase as plain text synthesizes fine every time. That was why
// Ardi was silent on Adi's PC for any phrase with a comma/period.
// Natural pauses come from the punctuation itself.
export function ssmlInner(text) {
  return escapeXml(lancarUntukSuara(text));
}

/**
 * Haluskan teks sebelum diucapkan supaya pengucapan tidak
 * patah-patah: elipsis/titik beruntun, titik koma, garis pisah,
 * dan tanda baca dobel membuat Edge TTS berhenti lama di tengah
 * kalimat. Diganti koma (jeda napas pendek alami), kalimat tetap
 * mengalir. Teks tampilan overlay tidak diubah, hanya suara.
 */
export function lancarUntukSuara(text) {
  // Intonasi natural Ardi datang dari tanda baca: koma = jeda napas
  // pendek, titik = nada turun, tanya = nada naik, seru = energi.
  // Jangan ratakan semuanya jadi koma (suara datar), dan kalimat
  // tanpa tanda akhir diberi tanda yang sesuai maksudnya.
  let t = String(text)
    .replace(/\s+/g, ' ')
    .replace(/…|\.{2,}/g, ',')
    .replace(/[;:]/g, ',')
    .replace(/\s[—–-]\s/g, ', ')
    .replace(/([!?])\1+/g, '$1')
    .replace(/,\s*,/g, ',')
    .replace(/\s+([,.!?])/g, '$1')
    .replace(/([,.!?])(?=[^\s,.!?])/g, '$1 ')
    .trim();
  if (t && !/[.!?]$/.test(t)) {
    const tanya = /\b(apa|apakah|siapa|kapan|kenapa|mengapa|bagaimana|gimana|berapa|mana|bolehkah|bisakah|maukah)\b/i.test(t)
      || /\b(kan|ya|dong|nggak|tidak|belum|sudah)\s*$/i.test(t);
    t += tanya ? '?' : '.';
  }
  return t;
}

export function cacheFileFor(text) {
  // Prefix versi + voice/rate di hash: cache lama (voice lain,
  // prosodi persona, WAV SAPI) tidak pernah kepakai lagi.
  const hash = createHash('sha1').update(`ardi10-v6-intonasi|${TTS_VOICE}|${TTS_RATE}|${lancarUntukSuara(text)}`).digest('hex');
  return path.join(AUDIO_CACHE_DIR, `${hash}.mp3`);
}

// O arquivo está no cache? O HIT renova a data dele: a limpeza apaga por data, então sem
// isso as frases fixas mais usadas eram apagadas e geradas de novo a cada 14 dias.
async function cacheHit(file) {
  try {
    const stat = await fs.stat(file);
    if (stat.size === 0) return false;
    const agora = new Date();
    await fs.utimes(file, agora, agora).catch(() => {});
    return true;
  } catch {
    return false; // não existe, gerar
  }
}

// Sínteses em andamento por arquivo de cache. Com a fila preparando a próxima fala enquanto
// a atual toca, duas preparações podem pedir a MESMA frase ao mesmo tempo; sem isto elas
// escreviam no mesmo .tmp e a segunda renomeação falhava. A segunda agora espera a primeira.
const emAndamento = new Map();

function umaPorVez(chave, gerar) {
  const atual = emAndamento.get(chave);
  if (atual) return atual;
  const promessa = gerar().finally(() => emAndamento.delete(chave));
  emAndamento.set(chave, promessa);
  return promessa;
}

/**
 * Inti sintesis Ardi-saja, terpisah dari jaringan asli supaya bisa
 * di-unit-test. Retry ada di synthBuffer (3x percobaan Edge).
 * Bila tetap gagal: emit status error jelas ke AdiLive lalu throw —
 * TIDAK ada fallback SAPI/browser/voice lain, frase keluar tanpa
 * suara daripada suara pengganti jelek.
 * @param {string} text
 * @param {{ mp3File: string,
 *           edge?: () => Promise<Buffer>,
 *           emit?: typeof emitTtsStatus }} opcoes
 * @returns {Promise<{ file: string, engine: 'edge' }>}
 */
export async function synthesizeEdgeOnly(text, opcoes) {
  const {
    mp3File,
    edge = () => synthBuffer(text),
    emit = emitTtsStatus,
  } = opcoes;
  try {
    const buffer = await edge();
    const tmp = `${mp3File}.tmp`;
    await fs.writeFile(tmp, buffer);
    await fs.rename(tmp, mp3File);
    emit({ state: 'ok', engine: 'edge', message: `TTS Edge jalan (${TTS_VOICE} rate ${TTS_RATE}). Suara diputar ke output desktop dan ditangkap WASAPI loopback ke mixer/stream.` });
    return { file: mp3File, engine: 'edge' };
  } catch (e) {
    const message = `TTS gagal: Edge TTS ${TTS_VOICE} rate ${TTS_RATE} gagal setelah retry (${e.message}). Tidak ada fallback suara lain; AI Host tanpa suara untuk frase ini, cek internet lalu coba lagi.`;
    log('tts', message);
    emit({ state: 'error', engine: 'edge', message, error: e.message });
    throw new Error(message);
  }
}

/**
 * Gera (ou reusa do cache) o áudio da frase: MP3 Edge Ardi +10%.
 * Retorna o caminho do arquivo; gagal = throw (status sudah emit).
 */
export function synthesize(text) {
  return umaPorVez(cacheFileFor(text), () => synthesizeAgora(text));
}

async function synthesizeAgora(text) {
  await fs.mkdir(AUDIO_CACHE_DIR, { recursive: true });
  const file = cacheFileFor(text);
  if (await cacheHit(file)) {
    log('tts', `cache HIT: "${text}"`);
    return file;
  }
  log('tts', `gerando: "${text}" (${TTS_VOICE} rate ${TTS_RATE})`);
  const { file: pronto } = await synthesizeEdgeOnly(text, { mp3File: file });
  return pronto;
}

// Falas pessoais (memória de espectadores: "olha quem voltou: X, terceira noite") não vão
// para o cache por hash nem para o log: viram um arquivo temporário, apagado depois de
// tocar (e varrido na inicialização, periodicamente e no encerramento).
const vozTemporariaDir = () => path.join(config.dadosDir, 'voz-temporaria');

/** O arquivo é uma fala pessoal temporária? */
export function ehVozTemporaria(file) {
  return path.dirname(path.resolve(file)) === path.resolve(vozTemporariaDir());
}

/** Gera a fala num arquivo temporário (sem cache, sem o texto no log). */
export async function sintetizarTemporario(text) {
  await fs.mkdir(vozTemporariaDir(), { recursive: true });
  log('tts', 'gerando fala pessoal (sem cache; texto fora do log)');
  const base = path.join(vozTemporariaDir(), randomBytes(12).toString('hex'));
  const { file } = await synthesizeEdgeOnly(text, { mp3File: `${base}.mp3` });
  return file;
}

/** Apaga uma fala temporária (sem erro se já não existir). */
export async function apagarVozTemporaria(file) {
  if (ehVozTemporaria(file)) await fs.unlink(file).catch(() => {});
}

/** Varre as falas temporárias com mais de `idadeMs` (0 = todas). */
export async function limparVozTemporaria(idadeMs = 0) {
  const nomes = await fs.readdir(vozTemporariaDir()).catch(() => null);
  if (!nomes) return 0;
  let apagados = 0;
  for (const nome of nomes) {
    const file = path.join(vozTemporariaDir(), nome);
    try {
      if (idadeMs > 0 && Date.now() - (await fs.stat(file)).mtimeMs < idadeMs) continue;
      await fs.unlink(file);
      apagados++;
    } catch {
      // em uso ou já apagado
    }
  }
  return apagados;
}

/**
 * Uma fala de reserva para o tipo de anúncio, se já estiver no cache (não usa a rede).
 * Devolve o caminho do arquivo ou null.
 */
export async function audioDeReserva(tipo) {
  const frases = FRASES_RESERVA[tipo] || [];
  for (const frase of [...frases].sort(() => Math.random() - 0.5)) {
    // Hanya cache Ardi +10% (kunci cacheFileFor); WAV SAPI lama
    // tidak pernah dipakai lagi sebagai suara cadangan.
    // Kembalikan juga teksnya: overlay/kaption/lip-sync WAJIB sama
    // persis dengan yang benar-benar diucapkan suara cadangan,
    // bukan frase asli yang gagal disintesis.
    const file = cacheFileFor(frase);
    if (await cacheHit(file)) return { file, frase };
  }
  return null;
}

/**
 * Gera (ou renova no cache) as falas de reserva. Melhor-esforço, em segundo plano, na
 * inicialização: se a voz estiver fora do ar agora, tenta de novo na próxima vez.
 */
export async function prepararReserva() {
  let prontas = 0;
  for (const frase of Object.values(FRASES_RESERVA).flat()) {
    try {
      // Já no cache Ardi: só renova a data, sem poluir o log
      // com um "cache HIT" por frase
      if (!(await cacheHit(cacheFileFor(frase)))) {
        await synthesize(frase);
      }
      prontas++;
    } catch {
      break; // voz fora do ar: não insiste agora
    }
  }
  if (prontas > 0) log('tts', `falas de reserva prontas no cache: ${prontas}`);
}

/**
 * Limpa do cache os áudios não usados há mais de N dias (o cache cresceria sem
 * limite com as frases únicas geradas pela IA). Chamada uma vez na inicialização.
 */
export async function cleanupOldCache(maxAgeDays = 14, maxBytes = 256 * 1024 * 1024) {
  try {
    const limite = Date.now() - maxAgeDays * 24 * 60 * 60 * 1000;
    // Temporário (.tmp, .tmp.mp3) que sobrou de uma geração interrompida: 1 dia basta
    const limiteTmp = Date.now() - 24 * 60 * 60 * 1000;
    const files = await fs.readdir(AUDIO_CACHE_DIR).catch(() => []);
    let removidos = 0;
    for (const f of files) {
      const temporario = f.endsWith('.tmp') || f.endsWith('.tmp.mp3') || f.endsWith('.tmp.wav');
      // WAV di cache ini hanya sisa fallback SAPI lama: hapus
      // langsung berapa pun umurnya, jangan sampai terputar lagi.
      const wavSapiLama = f.endsWith('.wav');
      if (!temporario && !wavSapiLama && !f.endsWith('.mp3')) continue;
      const p = path.join(AUDIO_CACHE_DIR, f);
      const st = await fs.stat(p).catch(() => null);
      if (st && (wavSapiLama || st.mtimeMs < (temporario ? limiteTmp : limite))) {
        // Só conta o que saiu de fato (antes contava até exclusão que falhou)
        if (await fs.unlink(p).then(() => true, () => false)) removidos++;
      }
    }
    // Cap ukuran: frase unik AI bisa menumpuk ratusan MB dalam 14 hari LIVE ramai.
    const sisa = [];
    let total = 0;
    for (const f of await fs.readdir(AUDIO_CACHE_DIR).catch(() => [])) {
      if (!f.endsWith('.mp3')) continue;
      const st = await fs.stat(path.join(AUDIO_CACHE_DIR, f)).catch(() => null);
      if (st) { sisa.push({ f, size: st.size, mtimeMs: st.mtimeMs }); total += st.size; }
    }
    sisa.sort((a, b) => a.mtimeMs - b.mtimeMs);
    for (const item of sisa) {
      if (total <= maxBytes) break;
      if (await fs.unlink(path.join(AUDIO_CACHE_DIR, item.f)).then(() => true, () => false)) { total -= item.size; removidos++; }
    }
    if (removidos > 0) log('tts', `cache: ${removidos} áudio(s) antigos removidos`);
  } catch {
    // limpeza é melhor-esforço; nunca impede o sistema de subir
  }
}

async function synthBuffer(text) {
  disjuntorTts.verificar();
  try {
    const buffer = await synthBufferComRepeticao(text);
    disjuntorTts.sucesso();
    return buffer;
  } catch (e) {
    disjuntorTts.falha(e);
    throw e;
  }
}

// O serviço derruba o pedido quando a voz demora uns 2,5 s para começar, o que acontece em
// horas de lentidão (medido em 24/12/2026: 4 de cada 5 pedidos com o Antonio). Insistir costuma
// resolver; sem isso, o agradecimento saía com a fala de reserva, sem o nome da pessoa. O
// limite de tempo existe para a fila não esperar demais por uma fala só.
const TENTATIVAS_VOZ = 5;
const LIMITE_PARA_INSISTIR_MS = 20000;

async function synthBufferComRepeticao(text) {
  const inicio = Date.now();
  for (let tentativa = 1; ; tentativa++) {
    try {
      // As tentativas dividem um prazo só: a última não ganha mais 15s
      return await synthBufferRede(text, TTS_TIMEOUT_MS - (Date.now() - inicio));
    } catch (e) {
      if (tentativa >= TENTATIVAS_VOZ || Date.now() - inicio > LIMITE_PARA_INSISTIR_MS) throw e;
      log('tts', `o serviço de voz falhou (${e.message.split(' (')[0]}); tentativa ${tentativa + 1} de ${TENTATIVAS_VOZ}`);
      await new Promise((r) => setTimeout(r, 400 * tentativa));
    }
  }
}

// HTTPS CONNECT proxy agent: honours HTTPS_PROXY/http_proxy env so
// the voice also works behind a proxy (and is testable on the build
// server, whose egress proxy otherwise breaks the wss TLS handshake).
export class ConnectProxyAgent extends https.Agent {
  constructor(proxyUrl) {
    super({ keepAlive: false });
    this.proxy = new URL(proxyUrl);
  }
  createConnection(options, cb) {
    const host = options.host || options.hostname;
    const port = options.port || 443;
    const socket = net.connect(Number(this.proxy.port || 80), this.proxy.hostname, () => {
      const auth = this.proxy.username
        ? `Proxy-Authorization: Basic ${Buffer.from(`${decodeURIComponent(this.proxy.username)}:${decodeURIComponent(this.proxy.password)}`).toString('base64')}\r\n`
        : '';
      socket.write(`CONNECT ${host}:${port} HTTP/1.1\r\nHost: ${host}:${port}\r\n${auth}Proxy-Connection: keep-alive\r\n\r\n`);
    });
    let buf = Buffer.alloc(0);
    const onData = (d) => {
      buf = Buffer.concat([buf, d]);
      const idx = buf.indexOf('\r\n\r\n');
      if (idx === -1) return;
      socket.removeListener('data', onData);
      const head = buf.subarray(0, idx).toString();
      if (!/^HTTP\/1\.[01] 200/.test(head)) {
        cb(new Error(`proxy CONNECT gagal: ${head.split('\r\n')[0]}`));
        socket.destroy();
        return;
      }
      const rest = buf.subarray(idx + 4);
      const secure = tls.connect({ socket, servername: host }, () => {
        if (rest.length) secure.unshift(rest);
        cb(null, secure);
      });
      secure.on('error', cb);
    };
    socket.on('data', onData);
    socket.on('error', cb);
  }
}

export function edgeProxyAgent(env = process.env) {
  const url = env.HTTPS_PROXY || env.https_proxy || env.HTTP_PROXY || env.http_proxy || '';
  if (!url) return undefined;
  try { return new ConnectProxyAgent(url); } catch { return undefined; }
}

async function synthBufferRede(text, prazoMs) {
  const tts = new MsEdgeTTS({ agent: edgeProxyAgent() });
  let timer;
  try {
    const trabalho = (async () => {
      // 96k mono (bukan 48k): speech Ardi masuk mixer/stream lebih
      // bersih; cache v3 di atas membuat file 48k lama tidak kepakai.
      await tts.setMetadata(TTS_VOICE, OUTPUT_FORMAT.AUDIO_24KHZ_96KBITRATE_MONO_MP3);
      // Rate dikunci di seam terakhir ini juga: prosodi pemanggil
      // (chant/persona) tidak bisa menggeser voice/rate Ardi +10%.
      const { audioStream } = tts.toStream(ssmlInner(text), { rate: TTS_RATE });
      const chunks = [];
      try {
        for await (const chunk of audioStream) chunks.push(chunk);
      } catch (e) {
        // Server sometimes closes after sending the full audio but
        // without turn.end; a substantial MP3 buffer is playable and
        // must not be thrown away (that silenced the host).
        const partial = Buffer.concat(chunks);
        if (/no turn\.end/.test(e.message) && partial.length >= 6000) {
          log('tts', `turn.end hilang tapi audio utuh ${partial.length} byte diterima`);
          return partial;
        }
        throw e;
      }
      return Buffer.concat(chunks);
    })();
    trabalho.catch(() => {}); // se o timeout vencer, o erro tardio não vira rejeição solta
    const limite = new Promise((_, reject) => {
      timer = setTimeout(
        () => reject(Object.assign(new Error(`Edge TTS não respondeu em ${TTS_TIMEOUT_MS / 1000}s`), { semResposta: true })),
        prazoMs
      );
    });
    const buffer = await Promise.race([trabalho, limite]);
    if (buffer.length === 0) throw new Error('Edge TTS retornou áudio vazio');
    return buffer;
  } finally {
    clearTimeout(timer);
    try {
      tts.close(); // cada frase abria um WebSocket que nunca era fechado
    } catch {
      // já fechado
    }
  }
}

// Emenda os MP3s removendo o silêncio que o Edge TTS deixa em volta de cada
// trecho, com uma pausa rítmica de ~0,1s entre eles (senão o "canto" se arrasta).
function concatMp3(files, output) {
  return new Promise((resolve, reject) => {
    const inputs = files.flatMap((f) => ['-i', f]);
    const trim = 'silenceremove=start_periods=1:start_threshold=-40dB,areverse,' +
      'silenceremove=start_periods=1:start_threshold=-40dB,areverse';
    const chains = files
      .map((_, i) => {
        const pad = i < files.length - 1 ? ',apad=pad_dur=0.1' : '';
        return `[${i}:a]${trim}${pad}[a${i}]`;
      })
      .join(';');
    const filter = `${chains};${files.map((_, i) => `[a${i}]`).join('')}concat=n=${files.length}:v=0:a=1[out]`;
    const p = spawn('ffmpeg', ['-y', '-v', 'error', ...inputs, '-filter_complex', filter, '-map', '[out]', '-q:a', '4', output]);
    const watchdog = setTimeout(() => p.kill(), 30000); // 4 trechos curtos: 30s é folga de sobra
    p.on('error', (e) => {
      clearTimeout(watchdog);
      reject(e);
    });
    p.on('exit', (code) => {
      clearTimeout(watchdog);
      if (code === 0) resolve(undefined);
      else reject(new Error(`ffmpeg saiu com código ${code}`));
    });
  });
}

// Bordão tetap Ardi +10% persis: pitch naik-turun lama dibuang
// supaya tidak ada jalur TTS yang menggeser voice Adi.
const CHANT_NOTES = [{ text: 'á!' }, { text: 'á!' }, { text: 'á!' }];

/**
 * Bordão: "á, á, á, stayin' {nome}!" suara Ardi +10%.
 * Gera cada trecho separada no Edge TTS e emenda com ffmpeg. Cache por nome.
 */
export function synthesizeChant(nome) {
  const hash = createHash('sha1').update(`chant-ardi10-v4|${TTS_VOICE}|${TTS_RATE}|${nome}`).digest('hex');
  const file = path.join(AUDIO_CACHE_DIR, `${hash}.mp3`);
  return umaPorVez(file, () => synthesizeChantAgora(nome, hash, file));
}

async function synthesizeChantAgora(nome, hash, file) {
  await fs.mkdir(AUDIO_CACHE_DIR, { recursive: true });

  if (await cacheHit(file)) {
    log('tts', `cache HIT (bordão): ${nome}`);
    return file;
  }

  log('tts', `gerando bordão: "á á á stayin ${nome}!"`);
  const parts = [...CHANT_NOTES, { text: `stêinn ${nome}!` }];
  const tmpFiles = [];
  try {
    for (let i = 0; i < parts.length; i++) {
      const buf = await synthBuffer(parts[i].text);
      const tmp = path.join(AUDIO_CACHE_DIR, `${hash}.part${i}.mp3`);
      await fs.writeFile(tmp, buf);
      tmpFiles.push(tmp);
    }
    // Grava num temporário e só então renomeia: um ffmpeg interrompido deixava um .mp3
    // truncado com o nome final, e ele virava cache "válido" para sempre.
    const tmp = path.join(AUDIO_CACHE_DIR, `${hash}.tmp.mp3`);
    await concatMp3(tmpFiles, tmp);
    await fs.rename(tmp, file);
  } catch (e) {
    // Chant butuh Edge + ffmpeg (ffmpeg tidak dibundel). Bila salah
    // satu gagal, ucapkan frasenya biasa lewat Edge Ardi yang sama;
    // bila itu pun gagal, status error + tanpa suara (bukan SAPI).
    log('tts', `bordão falhou (${e.message}); falando a frase sem canto`);
    return synthesize(`Á, á, á, stayin ${nome}!`);
  } finally {
    await Promise.all(tmpFiles.map((f) => fs.unlink(f).catch(() => {})));
  }
  return file;
}

// Execução direta: node src/tts.js "frase opcional"
if (process.argv[1] && /tts\.js$/.test(process.argv[1].replace(/\\/g, '/'))) {
  const text = process.argv.slice(2).filter((a) => !a.startsWith('--')).join(' ') || 'Valeu, TeddyFan! Você é demais!';
  synthesize(text)
    .then((file) => {
      log('tts', `OK -> ${file}`);
      process.exit(0);
    })
    .catch((e) => {
      console.error('Erro no TTS:', e);
      process.exit(1);
    });
}
