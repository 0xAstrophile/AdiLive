// Desafio-relâmpago: o primeiro comentário que for o gatilho vence.

export const DESAFIOS = [
  { trigger: '🌹', anuncio: 'Tantangan kilat! Yang pertama kirim emoji mawar saja di chat dapat salam spesial dari Adi AI!' },
  { trigger: 'ADI', anuncio: 'Tantangan kilat! Yang pertama tulis kata ADI saja di chat dapat salam spesial!' },
  { trigger: '🕺', anuncio: 'Tantangan! Kirim emoji orang joget saja di chat. Yang pertama dapat salam dari Adi AI!' },
  { trigger: 'JOGET', anuncio: 'Tantangan! Yang pertama kirim kata JOGET saja di chat dapat salam spesial!' },
];

/**
 * O comentário vence se for SÓ o gatilho — maiúsculas, pontuação e repetição à parte
 * ("teddy!!!", "🌹🌹🌹"). Antes bastava conter: "boa noite Teddy!" vencia o desafio TEDDY
 * sem ninguém ter pedido, e o nome do urso é a palavra mais comum do chat.
 */
export function venceuDesafio(texto, gatilho) {
  const t = String(texto || '').normalize('NFKC');
  const g = String(gatilho || '').normalize('NFKC');
  if (!g) return false;

  if (/\p{L}/u.test(g)) {
    // Gatilho de palavra: ignora espaço, pontuação e símbolos (emoji inclusive), mas não
    // letras nem dígitos — "teddy!!!" vale, "TEDDY123" e "oi teddy" não.
    const essencia = (s) => s.normalize('NFKD').toLowerCase().replace(/[\s\p{P}\p{S}\p{M}\u200D]/gu, '');
    return essencia(t) === essencia(g);
  }

  // Gatilho de emoji: o comentário precisa ser só esse emoji, uma ou mais vezes
  // (seletor de variação, ZWJ e tom de pele não contam)
  const ruido = /\s|\uFE0E|\uFE0F|\u200D|[\u{1F3FB}-\u{1F3FF}]/gu;
  const semRuido = t.replace(ruido, '');
  const alvo = g.replace(ruido, '');
  return semRuido.length > 0 && semRuido.split(alvo).every((parte) => parte === '');
}
