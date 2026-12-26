// Edge TTS (gratuito, sem API key) com cache de áudios em disco.
// Gera MP3 em assets/audio/cache/<hash-da-frase>.mp3 e reusa se já existir.
// Bila Edge gagal (jaringan/403/timeout — kasus PC Windows Adi),
// fallback lokal Windows SAPI (System.Speech, scripts/sapi-tts.ps1)
// menulis WAV ke cache terpisah (<hash>.wav) supaya AI Host tetap
// bersuara tanpa internet dan tanpa ffplay. Statusnya di-emit ke
// AdiLive via ADILIVE_FEED (tts-status.js) untuk UI Manage Broadcast.
import { spawn } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import fs from 'node:fs/promises';
import path from 'node:path';
import { MsEdgeTTS, OUTPUT_FORMAT } from 'msedge-tts';
import { AUDIO_CACHE_DIR, config, log } from './config.js';
import { apelidoBloqueado } from './moderation.js';
import { cultureFromEdgeVoice, synthesizeSapiWav } from './sapi-tts.js';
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
  gift: ['Valeu pelo presente, você é demais!', 'Obrigado pelo presente, a pista agradece!'],
  follow: ['Valeu por seguir o canal!'],
  share: ['Valeu por compartilhar a live! Esse brinde é seu!'],
  likes: ['Chuva de likes! Bora de moonwalk!'],
  join: ['Bem-vindo à pista!'],
  meta: ['Batemos a meta! Valeu, pista!'],
  milestone: ['A pista tá cheia! Valeu, galera!'],
  challenge_win: ['Temos um campeão! Parabéns!'],
  idle: ['Comenta aí, a pista tá esperando!'],
  retorno: ['Olha quem voltou pra pista! Que bom te ver de novo!'],
  coletiva: ['Sejam bem-vindos à pista!'],
  memoria: ['Combinado!'],
};

/**
 * Deixa o apelido pronto para a voz e o overlay: sem emoji, link e símbolo; mantém letras
 * (com acento) e números. Vazio, só números ou barrado pela moderação vira "amigo".
 */
export function sanitizeName(raw) {
  if (!raw) return 'amigo';
  // Modera o apelido ORIGINAL antes de limpar: a limpeza tira pontuação e símbolos, e o
  // filtro usa justamente eles para pegar disfarces como "p.o.r.r.a" e links.
  if (apelidoBloqueado(String(raw))) return 'amigo';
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
  if (!curto || /^user$/i.test(curto) || apelidoBloqueado(curto)) return 'amigo';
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

// Expressive Indonesian prosody: per-persona pitch/rate/volume plus
// emotion from punctuation, so the host sounds alive, not flat robot.
const PERSONA_PROSODY = {
  penyayang: { pitch: '+6Hz', rate: '-6%', volume: '+4%' },
  sarjana: { pitch: '-4Hz', rate: '-8%', volume: '+0%' },
  peramal: { pitch: '-8Hz', rate: '-14%', volume: '-2%' },
  komedian: { pitch: '+14Hz', rate: '+10%', volume: '+8%' },
  motivator: { pitch: '+8Hz', rate: '+4%', volume: '+12%' },
  disco: { pitch: '+16Hz', rate: '+12%', volume: '+10%' },
  teddy: { pitch: '+10Hz', rate: '+6%', volume: '+6%' },
};
export function expressiveProsody(text) {
  const base = { ...(PERSONA_PROSODY[config.llm?.persona] || PERSONA_PROSODY.penyayang) };
  const t = String(text || '');
  const exclaim = (t.match(/!/g) || []).length;
  const question = (t.match(/\?/g) || []).length;
  if (exclaim >= 2 || /makasih|terima kasih|wow|keren|mantap|hebat/i.test(t)) {
    base.pitch = `+${parseInt(base.pitch) + 12}Hz`;
    base.rate = `+${Math.max(0, parseInt(base.rate) + 8)}%`;
    base.volume = '+14%';
  } else if (question >= 1) {
    base.pitch = `+${parseInt(base.pitch) + 8}Hz`;
    base.rate = `${parseInt(base.rate) - 4}%`;
  } else if (/maaf|sedih|sayang sekali|pelan/i.test(t)) {
    base.pitch = `${parseInt(base.pitch) - 8}Hz`;
    base.rate = '-16%';
    base.volume = '-4%';
  }
  return base;
}
// SSML inner text with natural pauses: commas breathe, sentence ends rest.
export function ssmlInner(text) {
  return escapeXml(text)
    .replace(/,\s*/g, ',<break time="220ms"/> ')
    .replace(/\.\.\.\s*/g, '...<break time="420ms"/> ')
    .replace(/([.!?])\s+/g, '$1<break time="340ms"/> ');
}

export function cacheFileFor(text) {
  const hash = createHash('sha1').update(`${config.ttsVoice}|${config.llm?.persona}|${JSON.stringify(expressiveProsody(text))}|${text}`).digest('hex');
  return path.join(AUDIO_CACHE_DIR, `${hash}.mp3`);
}

/**
 * Cache WAV hasil SAPI lokal. Terpisah dari cache MP3 Edge: WAV
 * tidak boleh menyamar jadi .mp3 (player PowerShell percaya
 * ekstensi), dan begitu Edge pulih frase yang sama kembali
 * memakai suara Edge, bukan terkunci di SAPI selamanya.
 */
export function sapiCacheFileFor(text) {
  const hash = createHash('sha1').update(`sapi|${cultureFromEdgeVoice(config.ttsVoice)}|${text}`).digest('hex');
  return path.join(AUDIO_CACHE_DIR, `${hash}.wav`);
}

/** Fallback SAPI dimatikan/dipaksa lewat env (tes & simulator). */
export function sapiFallbackMode(env = process.env) {
  if (env.ADILIVE_TTS_FORCE_SAPI === '1') return 'force';
  if (env.ADILIVE_TTS_DISABLE_SAPI === '1') return 'off';
  return 'auto';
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
 * Inti fallback, terpisah dari jaringan/SAPI asli supaya bisa
 * di-unit-test: coba Edge dulu; bila gagal di Windows, SAPI lokal
 * menulis WAV. Emit status jelas ke AdiLive di semua hasil.
 * @param {string} text
 * @param {{ mp3File: string, wavFile: string,
 *           edge?: () => Promise<Buffer>,
 *           sapi?: (wavTmp: string) => Promise<{ voice?: string }>,
 *           platform?: string, mode?: string,
 *           emit?: typeof emitTtsStatus }} opcoes
 * @returns {Promise<{ file: string, engine: 'edge'|'sapi' }>}
 */
export async function synthesizeWithFallback(text, opcoes) {
  const {
    mp3File,
    wavFile,
    edge = () => synthBuffer(text, expressiveProsody(text)),
    sapi = (wavTmp) => synthesizeSapiWav(text, wavTmp, { prosody: expressiveProsody(text) }),
    platform = process.platform,
    mode = sapiFallbackMode(),
    emit = emitTtsStatus,
  } = opcoes;
  let edgeError = null;
  if (mode !== 'force') {
    try {
      const buffer = await edge();
      const tmp = `${mp3File}.tmp`;
      await fs.writeFile(tmp, buffer);
      await fs.rename(tmp, mp3File);
      emit({ state: 'ok', engine: 'edge', message: 'TTS Edge jalan. Suara diputar ke output desktop dan ditangkap WASAPI loopback ke mixer/stream.' });
      return { file: mp3File, engine: 'edge' };
    } catch (e) {
      edgeError = e;
    }
  } else {
    edgeError = new Error('Edge TTS dilewati (ADILIVE_TTS_FORCE_SAPI=1)');
  }

  if (mode === 'off' || platform !== 'win32') {
    const message = platform !== 'win32'
      ? (mode === 'force'
        ? 'TTS gagal: SAPI lokal hanya ada di Windows (ADILIVE_TTS_FORCE_SAPI=1 di sistem ini).'
        : `TTS gagal: Edge TTS gagal (${edgeError.message}) dan SAPI lokal hanya ada di Windows. AI Host bisu untuk frase ini.`)
      : `TTS gagal: Edge TTS gagal (${edgeError.message}); fallback SAPI dimatikan (ADILIVE_TTS_DISABLE_SAPI=1).`;
    emit({ state: 'error', engine: 'edge', message, error: edgeError.message });
    throw new Error(message);
  }

  try {
    const wavTmp = `${wavFile}.tmp.wav`;
    const { voice } = await sapi(wavTmp);
    await fs.rename(wavTmp, wavFile);
    const message = mode === 'force'
      ? `TTS lokal Windows SAPI jalan${voice ? ` (voice: ${voice})` : ''}. Suara diputar ke output desktop dan ditangkap WASAPI loopback ke mixer/stream.`
      : `Edge TTS gagal (${edgeError.message}); memakai TTS lokal Windows SAPI${voice ? ` (voice: ${voice})` : ''}. Suara tetap masuk mixer/stream lewat output desktop + WASAPI loopback.`;
    log('tts', message);
    emit({ state: mode === 'force' ? 'ok' : 'fallback', engine: 'sapi', message, error: mode === 'force' ? undefined : edgeError.message });
    return { file: wavFile, engine: 'sapi' };
  } catch (sapiError) {
    const message = `TTS gagal total: Edge TTS gagal (${edgeError.message}); SAPI lokal Windows juga gagal (${sapiError.message}). Cek output suara Windows dan voice SAPI di Settings > Time & language > Speech.`;
    log('tts', message);
    emit({ state: 'error', engine: 'sapi', message, error: sapiError.message });
    throw new Error(message);
  }
}

/**
 * Gera (ou reusa do cache) o áudio da frase: MP3 do Edge, ou WAV
 * do SAPI local quando o Edge falha. Retorna o caminho do arquivo.
 */
export function synthesize(text) {
  return umaPorVez(cacheFileFor(text), () => synthesizeAgora(text));
}

async function synthesizeAgora(text) {
  await fs.mkdir(AUDIO_CACHE_DIR, { recursive: true });
  const file = cacheFileFor(text);
  const wavFile = sapiCacheFileFor(text);

  if (await cacheHit(file)) {
    log('tts', `cache HIT: "${text}"`);
    return file;
  }
  // Edge sedang di-pause disjuntor dan frase ini sudah pernah
  // dibuat SAPI: pakai WAV cache langsung, jangan tunggu jaringan
  // gagal lagi untuk frase yang sama.
  if (ttsEmPausa() && (await cacheHit(wavFile))) {
    log('tts', `cache HIT SAPI (Edge em pausa): "${text}"`);
    return wavFile;
  }

  log('tts', `gerando: "${text}" (${config.ttsVoice})`);
  const { file: pronto } = await synthesizeWithFallback(text, { mp3File: file, wavFile });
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
  const { file } = await synthesizeWithFallback(text, {
    mp3File: `${base}.mp3`,
    wavFile: `${base}.wav`,
  });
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
    const file = cacheFileFor(frase);
    if (await cacheHit(file)) return file;
    // Reserva yang dibuat SAPI saat Edge mati tetap bisa dipakai.
    const wav = sapiCacheFileFor(frase);
    if (await cacheHit(wav)) return wav;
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
      // Já no cache (MP3 Edge ou WAV SAPI): só renova a data, sem
      // poluir o log com um "cache HIT" por frase
      if (!(await cacheHit(cacheFileFor(frase))) && !(await cacheHit(sapiCacheFileFor(frase)))) {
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
export async function cleanupOldCache(maxAgeDays = 14) {
  try {
    const limite = Date.now() - maxAgeDays * 24 * 60 * 60 * 1000;
    // Temporário (.tmp, .tmp.mp3) que sobrou de uma geração interrompida: 1 dia basta
    const limiteTmp = Date.now() - 24 * 60 * 60 * 1000;
    const files = await fs.readdir(AUDIO_CACHE_DIR).catch(() => []);
    let removidos = 0;
    for (const f of files) {
      const temporario = f.endsWith('.tmp') || f.endsWith('.tmp.mp3') || f.endsWith('.tmp.wav');
      if (!temporario && !f.endsWith('.mp3') && !f.endsWith('.wav')) continue;
      const p = path.join(AUDIO_CACHE_DIR, f);
      const st = await fs.stat(p).catch(() => null);
      if (st && st.mtimeMs < (temporario ? limiteTmp : limite)) {
        // Só conta o que saiu de fato (antes contava até exclusão que falhou)
        if (await fs.unlink(p).then(() => true, () => false)) removidos++;
      }
    }
    if (removidos > 0) log('tts', `cache: ${removidos} áudio(s) antigos removidos`);
  } catch {
    // limpeza é melhor-esforço; nunca impede o sistema de subir
  }
}

async function synthBuffer(text, prosody = {}) {
  disjuntorTts.verificar();
  try {
    const buffer = await synthBufferComRepeticao(text, prosody);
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
const TENTATIVAS_VOZ = 3;
const LIMITE_PARA_INSISTIR_MS = 7000;

async function synthBufferComRepeticao(text, prosody) {
  const inicio = Date.now();
  for (let tentativa = 1; ; tentativa++) {
    try {
      // As tentativas dividem um prazo só: a última não ganha mais 15s
      return await synthBufferRede(text, prosody, TTS_TIMEOUT_MS - (Date.now() - inicio));
    } catch (e) {
      if (tentativa >= TENTATIVAS_VOZ || Date.now() - inicio > LIMITE_PARA_INSISTIR_MS) throw e;
      log('tts', `o serviço de voz falhou (${e.message.split(' (')[0]}); tentativa ${tentativa + 1} de ${TENTATIVAS_VOZ}`);
    }
  }
}

async function synthBufferRede(text, prosody, prazoMs) {
  const tts = new MsEdgeTTS();
  let timer;
  try {
    const trabalho = (async () => {
      await tts.setMetadata(config.ttsVoice, OUTPUT_FORMAT.AUDIO_24KHZ_48KBITRATE_MONO_MP3);
      const { audioStream } = tts.toStream(ssmlInner(text), prosody);
      const chunks = [];
      for await (const chunk of audioStream) chunks.push(chunk);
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

// Notas do "canto" robótico: tons sobem a cada sílaba (melodia genérica,
// de propósito — NÃO é a melodia de Stayin' Alive, que é protegida).
const CHANT_NOTES = [
  { text: 'á!', pitch: '+0Hz' },
  { text: 'á!', pitch: '+45Hz' },
  { text: 'á!', pitch: '+90Hz' },
];

/**
 * Bordão "cantado": "á, á, á, stayin' {nome}!" com tons crescentes.
 * Gera cada nota separada no Edge TTS e emenda com ffmpeg. Cache por nome.
 */
export function synthesizeChant(nome) {
  const hash = createHash('sha1').update(`chant3|${config.ttsVoice}|${nome}`).digest('hex');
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
  const parts = [...CHANT_NOTES, { text: `stêinn ${nome}!`, pitch: '+70Hz', rate: 0.85 }];
  const tmpFiles = [];
  try {
    for (let i = 0; i < parts.length; i++) {
      const { text, ...prosody } = parts[i];
      const buf = await synthBuffer(text, prosody);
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
    // satu gagal, ucapkan frasenya biasa lewat jalur Edge/SAPI —
    // jangan sampai gift besar keluar tanpa suara sama sekali.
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
