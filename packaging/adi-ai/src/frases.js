// Frases do Adi AI e montagem do anúncio de cada evento (texto, card e durações-base).
// Puro: não toca áudio, não chama a IA. A fila (queue.js) troca a frase pela da IA quando houver.
import { config, log } from './config.js';
import { controleIA, iaDisponivel } from './llm.js';
import { prepararComentario, textoBloqueado } from './moderation.js';
import { sortear } from './sorteio.js';
import { sanitizeName } from './tts.js';

const SHORT_PHRASES = [
  'Makasih, {nome}!',
  'Makasih banyak, {nome}, kamu luar biasa!',
  'Mantap, {nome}! Kita bareng terus!',
  '{nome}, kamu keren banget!',
  'Makasih gede, {nome}! Lanjut jogetnya!',
  'Nah itu dia, {nome}! Makasih banyak!',
];

const BIG_PHRASES = [
  'Wah! {nome} kirim {presente}! Kamu legenda lantai dansa!',
  'Gila, {nome}! Dapat {presente}! Adi AI sampai heboh!',
  'Tahan lantai dansanya! {nome} kirim {presente}! Kamu raksasa!',
  'Apa ini, {nome}! {presente}! Bersinar lebih dari bola disko!',
];

const FOLLOW_PHRASES = [
  'Selamat datang di lantai dansa, {nome}!',
  'Makasih sudah follow, {nome}!',
  '{nome} masuk tim Adi AI!',
];

const LIKES_PHRASES = [
  'Hujan like dari {nome}! Ayo moonwalk!',
  'Hujan hati nih, {nome}! Lihat moonwalk ini!',
  '{nome} kirim like! Tahan langkah Adi AI!',
];

const SHARE_PHRASES = [
  'Cheers, {nome}! Ini buat kamu!',
  '{nome} sudah share! Cheers, ini buat kamu!',
  'Makasih sudah menyebar pestanya, {nome}! Cheers!',
];

const WELCOME_PHRASES = [
  'Halo, {nome}! Kamu datang ke lantai yang tepat!',
  'Selamat datang, {nome}! Duduk santai, pestanya lagi jalan!',
  'Halo, {nome}! Gabung sini, pestanya buat kamu!',
  'Lihat siapa yang datang: {nome}! Selamat datang!',
];

// Frases de engajamento no ocioso (fallback da IA): puxam interação do chat.
// `se`: a frase promete algo, então só vale com o recurso ligado. Elas saem justamente quando
// a IA está fora, e o Adi AI dizia "eu respondo na hora" para depois ignorar o chat.
const IDLE_PHRASES = [
  { texto: 'Kalian nonton dari mana? Komentar dong!' },
  { texto: 'Siapa yang menikmati pestanya? Kasih like dong!' },
  { texto: 'Ayo ramaikan lantai dansa! Kirim mawar buat Adi AI!' },
  { texto: 'Ajak teman-teman ke sini! Share live-nya, malam ini pesta!' },
  { texto: 'Kirim halo di chat, langsung aku balas!', se: respondeChat },
  { texto: 'Komentar sesuatu, nanti aku ngobrol sama kamu!', se: respondeChat },
  { texto: 'Mau lihat moonwalk? Rajin-rajin kasih like!', se: () => config.thankLikes },
];

/** O Adi AI está respondendo comentários agora? (a fala e o banner do overlay só prometem se sim) */
export function respondeChat() {
  return config.llm.comments && iaDisponivel() && !controleIA.chatSuspenso;
}

const MILESTONE_PHRASES = [
  'Hore! Kita sudah {total} orang! Ayo ramaikan!',
  '{total} orang di pesta! Bola diskonya makin bersinar!',
  'Lihat ini: {total} orang! Adi AI terharu!',
  'Lantai dansanya makin penuh! Sudah {total} orang!',
  '{total} orang di pesta! Malam ini nggak ada yang diam!',
];

// Boas-vindas coletivas (diretor automático): para quem chegou em rajada, sem nomes.
const COLETIVA_PHRASES = [
  'Banyak teman baru datang! Selamat datang di pesta Adi AI! Komentar kalian nonton dari mana!',
  'Lantai dansanya penuh! Selamat datang buat yang baru datang! Kirim halo di chat!',
  'Lihat banyak yang datang! Selamat datang di pesta! Siapa yang baru di sini? Komentar dong!',
];

// Memória de espectadores. Nomes e títulos neutros de gênero ("noite" é que concorda).
const RETORNO_PHRASES = [
  'Lihat siapa yang kembali: {nome}! Ini malam ke-{noite} di sini!',
  '{nome} kembali ke pesta! Ini malam ke-{noite} bareng Adi AI!',
  'Hei, {nome}, kamu kembali! Ini sudah malam ke-{noite}!',
];
const MEMORIA_PHRASES = {
  aderiu: 'Dicatat, {nome}! Live berikutnya aku ingat kamu. Berubah pikiran? Kirim !lupa.',
  ja_aderido: 'Sudah dicatat, {nome}! Adi AI nggak lupa yang dansa bareng dia.',
  esqueceu: 'Beres, {nome}! Semua kuhapus, bersih lagi.',
};
const ORDINAIS = ['', '1', '2', '3', '4', '5', '6', '7', '8', '9', '10'];

/** "terceira", "décima", "12ª" (concorda com "noite"). */
export function ordinalDaNoite(n) {
  return ORDINAIS[n] || `${n}`;
}

/** Título por frequência (3+ lives: cadeira cativa; 10+: lenda do globo). */
export function tituloDaPista(vezes) {
  if (vezes >= 10) return 'Legenda Bola Disko!';
  if (vezes >= 3) return 'Sudah punya kursi tetap di lantai dansa!';
  return '';
}

/** Tipos de fala pessoal: sem IA, sem cache de voz, sem nome nem frase no log. */
export const TIPOS_PRIVADOS = new Set(['retorno', 'memoria']);

const pick = sortear;

// Preenche {nome} e {presente}. A função de troca evita que um "$&" no texto vire padrão
// especial do String.replace.
const preencher = (template, vars) => template.replace(/\{(\w+)\}/g, (m, k) => (k in vars ? String(vars[k]) : m));

/**
 * Nome do presente pronto para voz e card: vem do TikTok, mas é texto de terceiros como
 * qualquer outro — sem emoji, símbolo ou link, curto e moderado.
 */
export function nomeDoPresente(raw) {
  if (!raw || textoBloqueado(String(raw))) return 'hadiah';
  const limpo = String(raw)
    .normalize('NFKC')
    .replace(/[^\p{L}\p{N} ]/gu, ' ')
    .replace(/\s+/g, ' ')
    .trim();
  const curto = Array.from(limpo).slice(0, 30).join('').trim();
  return curto || 'hadiah';
}

/**
 * Monta o anúncio (frase + metadados de exibição) para um evento.
 */
export function buildAnnouncement(event) {
  const a = buildAnnouncementInner(event);
  if (a && event.avatar) a.avatar = event.avatar;
  return a;
}
function buildAnnouncementInner(event) {
  const nome = sanitizeName(event.user);

  if (event.type === 'gift') {
    const big = event.coins >= config.bigGiftCoins;
    const template = big ? pick(BIG_PHRASES) : pick(SHORT_PHRASES);
    const presente = nomeDoPresente(event.giftName);
    return {
      type: 'gift',
      big,
      nome,
      giftName: presente,
      coins: event.coins,
      phrase: preencher(template, { nome, presente }),
      celebrationSeconds: big ? 8 : 3,
      overlaySeconds: big ? 10 : 5,
    };
  }

  if (event.type === 'follow') {
    return {
      type: 'follow',
      big: false,
      nome,
      phrase: preencher(pick(FOLLOW_PHRASES), { nome }),
      celebrationSeconds: 0,
      talkSeconds: 3, // cena "fala" (se configurada); estendida até o fim do áudio
      overlaySeconds: 4,
    };
  }

  if (event.type === 'join') {
    return {
      type: 'join',
      big: false,
      nome,
      phrase: preencher(pick(WELCOME_PHRASES), { nome }),
      celebrationSeconds: 0,
      welcomeSeconds: 4, // cena "boasvindas" (se configurada); estendida até o fim do áudio
      overlaySeconds: 5,
    };
  }

  if (event.type === 'share') {
    return {
      type: 'share',
      big: false,
      nome,
      phrase: preencher(pick(SHARE_PHRASES), { nome }),
      celebrationSeconds: 0,
      shareSeconds: 8, // duração do vídeo do bar; estendida até o fim do áudio
      overlaySeconds: 6,
    };
  }

  if (event.type === 'comment') {
    return {
      type: 'comment',
      big: false,
      nome,
      // A mesma forma que a moderação e a IA analisam: o card nunca mostra texto não moderado
      commentText: prepararComentario(event.text),
      phrase: '', // preenchida pela IA em #process; vazia => comentário ignorado
      celebrationSeconds: 0,
      talkSeconds: 3, // cena "fala" (urso conversando)
      overlaySeconds: 6,
    };
  }

  if (event.type === 'meta') {
    const alvoTxt = event.metaTipo === 'coins' ? `${event.alvo} coins` : `${event.alvo} pengikut baru`;
    return {
      type: 'meta',
      big: true,
      count: event.alvo,
      phrase: `Target ${alvoTxt} tercapai! Kalian luar biasa, makasih semuanya!`,
      celebrationSeconds: 6,
      overlaySeconds: 8,
    };
  }

  if (event.type === 'challenge') {
    return {
      type: 'challenge',
      big: false,
      trigger: event.trigger,
      phrase: event.anuncio,
      celebrationSeconds: 0,
      talkSeconds: 4, // cena "fala": Adi AI anunciando o desafio
      overlaySeconds: event.windowSec || 60, // card fica na tela enquanto o desafio vale
    };
  }

  if (event.type === 'challenge_win') {
    return {
      type: 'challenge_win',
      big: true,
      nome,
      phrase: `Kita punya juara! ${nome} yang tercepat! Salam spesial buat kamu!`,
      celebrationSeconds: 5,
      overlaySeconds: 8,
    };
  }

  if (event.type === 'milestone') {
    return {
      type: 'milestone',
      big: false,
      count: event.count,
      phrase: preencher(pick(MILESTONE_PHRASES), { total: event.count }),
      celebrationSeconds: 5, // cena de comemoração
      overlaySeconds: 6,
    };
  }

  if (event.type === 'idle') {
    return {
      type: 'idle',
      big: false,
      phrase: pick(IDLE_PHRASES, (f) => !f.se || f.se()).texto, // pode ser trocada pela IA em #process
      celebrationSeconds: 0,
      talkSeconds: 3, // cena "fala" (urso puxando papo)
      overlaySeconds: 0, // sem card; é só o Adi AI falando
    };
  }

  if (event.type === 'likes') {
    return {
      type: 'likes',
      big: false,
      nome,
      count: event.count,
      phrase: preencher(pick(LIKES_PHRASES), { nome }),
      celebrationSeconds: 0,
      moonwalkSeconds: 8, // cena "moonwalk" (se configurada); estendida até o fim do áudio
      overlaySeconds: 5,
    };
  }

  if (event.type === 'coletiva') {
    return {
      type: 'coletiva',
      big: false,
      nome: 'teman-teman',
      count: event.count,
      phrase: pick(COLETIVA_PHRASES), // pode ser trocada pela IA (sem nomes)
      celebrationSeconds: 0,
      welcomeSeconds: 4, // cena "boasvindas"; estendida até o fim do áudio
      overlaySeconds: 5,
    };
  }

  if (event.type === 'retorno') {
    const vezes = Math.max(2, Math.floor(Number(event.vezes) || 2));
    const titulo = tituloDaPista(vezes);
    return {
      type: 'retorno',
      big: false,
      privado: true,
      nome,
      chaveMemoria: event.chaveMemoria,
      detalhe: `malam ke-${vezes} di lantai dansa`,
      phrase: preencher(pick(RETORNO_PHRASES), { nome, noite: ordinalDaNoite(vezes) }) + (titulo ? ` ${titulo}` : ''),
      celebrationSeconds: 0,
      welcomeSeconds: 4, // cena "boasvindas"; estendida até o fim do áudio
      overlaySeconds: 5,
    };
  }

  if (event.type === 'memoria') {
    const modelo = MEMORIA_PHRASES[event.resultado];
    if (!modelo) return null;
    return {
      type: 'memoria',
      big: false,
      privado: true,
      nome,
      chaveMemoria: event.chaveMemoria,
      phrase: preencher(modelo, { nome }),
      celebrationSeconds: 0,
      talkSeconds: 3, // cena "fala"
      overlaySeconds: 0, // sem card: é só a confirmação falada
    };
  }

  // Tipo desconhecido: melhor calar do que anunciar a coisa errada. Antes o ramo de likes
  // era o fim da função sem guarda, então um tipo novo virava "Chuva de likes!" no overlay
  // — sem erro no console e sem nada que denunciasse a troca.
  log('fila', `tipo de evento desconhecido: "${event.type}" (ignorado)`);
  return null;
}
