// Reprodução de áudio no Windows.
// Preferência: ffplay (sem janela, confiável p/ MP3). ffplay/ffprobe
// TIDAK dibundel AdiLive, jadi player wajib jalan tanpa mereka:
// MP3 Ardi -> PowerShell MediaPlayer, WAV (bila ada) ->
// System.Media.SoundPlayer (scripts/play-wav.ps1). Keduanya memutar
// ke output desktop default Windows; AdiLive menangkapnya lagi
// lewat WASAPI loopback ke channel Desktop Audio di mixer/stream.
// Todo processo tem prazo: um player pendurado segurava a fila para sempre (o Teddy
// emudecia até o fim da live, e o ocioso e o desafio paravam junto, porque esperam a fila).
import { spawn } from 'node:child_process';
import fs from 'node:fs/promises';
import path from 'node:path';
import { ROOT_DIR, config, log } from './config.js';
import { emitTtsStatus } from './tts-status.js';

/** Path script SoundPlayer yang dibundel (relatif terhadap paket teddy). */
export function playWavScriptPath() {
  return path.join(ROOT_DIR, 'scripts', 'play-wav.ps1');
}

let ffplayAvailable = null;
let falhasSeguidasFfplay = 0;
let tocando = null; // processo tocando agora (o encerramento precisa conseguir calar)
// Depois do stopPlayback() nada mais toca: o ffplay encerrado no Ctrl+C parecia "falha ao
// iniciar", o reserva do PowerShell abria e repetia a fala depois do programa fechado.
let encerrando = false;

// Saída com erro antes disto = o ffplay nem começou a tocar (arquivo inválido, dispositivo
// de áudio indisponível). Aí vale tentar o PowerShell sem risco de repetir a fala.
const FALHOU_AO_INICIAR_MS = 1500;
// Tantas falhas seguidas ao iniciar e o ffplay é deixado de lado de vez.
const FALHAS_PARA_DESISTIR = 3;

/**
 * Durasi WAV dari header RIFF sendiri (byteRate + ukuran chunk
 * data), tanpa ffprobe yang tidak dibundel. null bila bukan WAV
 * yang bisa dibaca. Chunk dicari satu-satu karena penulis WAV bisa
 * menulis chunk tambahan (LIST/fact) sebelum data.
 * @param {Buffer} buf
 * @returns {number|null} detik
 */
export function wavDurationSeconds(buf) {
  if (!buf || buf.length < 44) return null;
  if (buf.toString('ascii', 0, 4) !== 'RIFF' || buf.toString('ascii', 8, 12) !== 'WAVE') return null;
  let byteRate = 0;
  let dataBytes = 0;
  let off = 12;
  while (off + 8 <= buf.length) {
    const id = buf.toString('ascii', off, off + 4);
    const size = buf.readUInt32LE(off + 4);
    if (id === 'fmt ' && size >= 16 && off + 8 + 16 <= buf.length) {
      byteRate = buf.readUInt32LE(off + 8 + 8);
    } else if (id === 'data') {
      // Ukuran data bisa 0xFFFFFFFF di WAV streaming; pakai sisa file.
      dataBytes = Math.min(size, buf.length - (off + 8));
      if (byteRate > 0) break;
    }
    off += 8 + size + (size % 2);
  }
  if (byteRate <= 0 || dataBytes <= 0) return null;
  return dataBytes / byteRate;
}


const MP3_BITRATE = {1:[0,32,40,48,56,64,80,96,112,128,160,192,224,256,320],2:[0,8,16,24,32,40,48,56,64,80,96,112,128,144,160],25:[0,8,16,24,32,40,48,56,64,80,96,112,128,144,160]};
const MP3_RATE = {1:[44100,48000,32000],2:[22050,24000,16000],25:[11025,12000,8000]};
/** Durasi MP3 dari frame MPEG sendiri, tanpa ffprobe (tidak dibundel:
 * di PC Adi durasi Ardi sebelumnya 0, lip-sync menebak). null bila
 * bukan MP3 yang bisa dibaca. */
export function mp3DurationSeconds(buf) {
  if (!buf || buf.length < 10) return null;
  let off = 0;
  if (buf.toString('ascii',0,3)==='ID3') off = 10 + (((buf[6]&127)<<21)|((buf[7]&127)<<14)|((buf[8]&127)<<7)|(buf[9]&127));
  let frames = 0, seconds = 0;
  while (off + 4 <= buf.length) {
    if (buf[off] !== 0xff || (buf[off+1] & 0xe0) !== 0xe0) { off++; continue; }
    const verBits = (buf[off+1] >> 3) & 3, layer = (buf[off+1] >> 1) & 3;
    if (verBits === 1 || layer !== 1) { off++; continue; }
    const ver = verBits === 3 ? 1 : verBits === 2 ? 2 : 25;
    const brIdx = (buf[off+2] >> 4) & 15, srIdx = (buf[off+2] >> 2) & 3, pad = (buf[off+2] >> 1) & 1;
    if (brIdx === 0 || brIdx === 15 || srIdx === 3) { off++; continue; }
    const kbps = MP3_BITRATE[ver][brIdx], rate = MP3_RATE[ver][srIdx];
    const frameLen = Math.floor((ver === 1 ? 144 : 72) * kbps * 1000 / rate) + pad;
    if (frameLen < 4 || off + frameLen > buf.length + frameLen) break;
    seconds += (ver === 1 ? 1152 : 576) / rate; frames++; off += frameLen;
  }
  return frames > 0 ? seconds : null;
}
const durasiCache = new Map();

/**
 * Duração do áudio em segundos: WAV dibaca dari header (tanpa
 * ffprobe), selain itu via ffprobe; null se não conseguiu ler o
 * arquivo, undefined se estourou o prazo.
 * Usada para manter a cena de comemoração no ar enquanto o Teddy "fala".
 * @param {string} file
 * @param {(cmd: string, args: string[]) => any} [criarProcesso] só para testes
 */
export async function audioDurationSeconds(file, criarProcesso = spawn) {
  const st = await fs.stat(file).catch(() => null);
  const kunci = st ? `${file}|${st.size}|${st.mtimeMs}` : null;
  if (kunci && durasiCache.has(kunci)) return durasiCache.get(kunci);
  let dur = null;
  if (/\.(wav|mp3)$/i.test(file)) {
    const buf = await fs.readFile(file).catch(() => null);
    dur = buf ? (/\.wav$/i.test(file) ? wavDurationSeconds(buf) : mp3DurationSeconds(buf)) : null;
  }
  if (dur === null) dur = await audioDurationViaFfprobe(file, criarProcesso);
  if (kunci && dur !== null && dur !== undefined) {
    if (durasiCache.size >= 256) durasiCache.delete(durasiCache.keys().next().value);
    durasiCache.set(kunci, dur);
  }
  return dur;
}

function audioDurationViaFfprobe(file, criarProcesso = spawn) {
  return new Promise((resolve) => {
    const p = criarProcesso('ffprobe', ['-v', 'error', '-show_entries', 'format=duration', '-of', 'csv=p=0', file]);
    // Prazo estourado devolve undefined (não sei), não null (não consegui ler): um ffprobe
    // lento não pode fazer um arquivo de voz bom ser tratado como corrompido e apagado.
    let estourou = false;
    const watchdog = setTimeout(() => {
      estourou = true;
      p.kill();
    }, 5000);
    let out = '';
    p.stdout.on('data', (d) => (out += d));
    p.on('error', () => {
      clearTimeout(watchdog);
      resolve(null);
    });
    // 'close' e não 'exit': o processo pode terminar antes de o Node entregar o texto da
    // saída. Aí a duração vinha vazia e a fila apagava um áudio bom como se fosse corrompido.
    p.on('close', (code) => {
      clearTimeout(watchdog);
      if (estourou) return resolve(undefined);
      const dur = parseFloat(out.trim());
      resolve(code === 0 && Number.isFinite(dur) ? dur : null);
    });
  });
}

// `ffplay -version` também tem prazo: se ele travasse, a primeira fala da live esperaria
// para sempre, antes mesmo de qualquer watchdog de reprodução existir.
let ffprobeOk = null;

/**
 * O ffprobe existe e responde? Separa "não consegui medir porque o ffprobe não está
 * instalado" de "o ffprobe funciona e não leu este arquivo" (arquivo corrompido).
 */
export function ffprobeFunciona() {
  if (ffprobeOk !== null) return Promise.resolve(ffprobeOk);
  return new Promise((resolve) => {
    const p = spawn('ffprobe', ['-version'], { stdio: 'ignore' });
    const watchdog = setTimeout(() => p.kill(), 5000);
    const fim = (ok) => {
      clearTimeout(watchdog);
      ffprobeOk = ok;
      resolve(ok);
    };
    p.on('error', () => fim(false));
    p.on('exit', (code) => fim(code === 0));
  });
}

function checkFfplay() {
  return new Promise((resolve) => {
    const p = spawn('ffplay', ['-version'], { stdio: 'ignore', shell: false });
    const watchdog = setTimeout(() => {
      p.kill();
      resolve(false);
    }, 5000);
    p.on('error', () => {
      clearTimeout(watchdog);
      resolve(false);
    });
    p.on('exit', (code) => {
      clearTimeout(watchdog);
      resolve(code === 0);
    });
  });
}

/**
 * Roda um player e resolve com o resultado — inclusive quando estoura o prazo (aí ele é
 * encerrado). Só rejeita se o processo nem conseguiu ser criado.
 * @returns {Promise<{ ok: boolean, code: number|null, estourou: boolean, interrompido: boolean, ms: number }>}
 */
function tocarCom(cmd, args, opts, prazoMs, signal) {
  return new Promise((resolve, reject) => {
    const inicio = Date.now();
    const p = spawn(cmd, args, { stdio: 'ignore', ...opts });
    tocando = p;
    let estourou = false;
    let interrompido = false;
    const watchdog = setTimeout(() => {
      estourou = true;
      p.kill();
    }, prazoMs);
    // Interrupção pelo operador: encerra este processo; não é falha nem prazo estourado
    const aoAbortar = () => {
      interrompido = true;
      p.kill();
    };
    signal?.addEventListener('abort', aoAbortar, { once: true });
    if (signal?.aborted) aoAbortar(); // abortado entre o play() e o spawn: o evento já passou
    const fim = () => {
      clearTimeout(watchdog);
      signal?.removeEventListener('abort', aoAbortar);
      if (tocando === p) tocando = null;
    };
    p.on('error', (e) => {
      fim();
      reject(e);
    });
    p.on('exit', (code) => {
      fim();
      const ms = Date.now() - inicio;
      if (estourou) log('player', `${cmd} passou de ${Math.round(prazoMs / 1000)}s e foi encerrado`);
      else if (code && !interrompido) log('player', `${cmd} saiu com código ${code}`);
      resolve({ ok: !estourou && !interrompido && code === 0, code, estourou, interrompido, ms });
    });
  });
}

// Level penuh deterministik ala channel mixer AdiStudio (gain
// channel tetap, bukan ikut volume aplikasi): ffplay -volume 100
// dan MediaPlayer Volume=1.0 di bawah. Default WPF MediaPlayer
// Volume=0.5 membuat TTS masuk mixer setengah level.
export function ffplayArgs(file) {
  return ['-nodisp', '-autoexit', '-loglevel', 'quiet', '-volume', '100', file];
}

function playWithFfplay(file, prazoMs, signal) {
  return tocarCom('ffplay', ffplayArgs(file), {}, prazoMs, signal);
}

/**
 * Jalur putar tanpa ffplay: WAV -> SoundPlayer (tidak butuh Media
 * Feature Pack), selain itu MediaPlayer. Diekspor untuk unit test.
 * Ini player file saja, bukan TTS: tidak ada voice pengganti.
 */
export function fallbackPlayerRoute(file) {
  return /\.wav$/i.test(file) ? 'soundplayer' : 'powershell';
}

// WAV via System.Media.SoundPlayer (script dibundel): PlaySync ke
// output desktop default, persis yang ditangkap WASAPI loopback.
function playWavWithSoundPlayer(file, prazoMs, signal) {
  return tocarCom(
    'powershell.exe',
    ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', playWavScriptPath()],
    { env: { ...process.env, TEDDY_AUDIO_FILE: file }, windowsHide: true },
    prazoMs + 6000,
    signal
  );
}

// Fallback nativo: WPF MediaPlayer via PowerShell (suporta MP3, sem janela).
// O caminho vai por variável de ambiente, não colado no script: o PowerShell trata as aspas
// tipográficas (’ ‘) como aspas simples, e um caminho com "D’Ávila" quebrava o comando.
// Se o arquivo não abrir em 5s (MP3 corrompido, Windows N sem Media Feature Pack), desiste
// em vez de ficar esperando a duração para sempre.
export function powerShellPlayerScript() {
  return `
    Add-Type -AssemblyName PresentationCore;
    $p = New-Object System.Windows.Media.MediaPlayer;
    $p.Volume = 1.0;
    $p.Open([Uri]::new($env:TEDDY_AUDIO_FILE));
    $n = 0;
    while (-not $p.NaturalDuration.HasTimeSpan) { Start-Sleep -Milliseconds 100; $n++; if ($n -ge 50) { $p.Close(); exit 1 } };
    $p.Play();
    Start-Sleep -Milliseconds ($p.NaturalDuration.TimeSpan.TotalMilliseconds + 300);
    $p.Close();
  `;
}

function playWithPowerShell(file, prazoMs, signal) {
  return tocarCom(
    'powershell',
    ['-NoProfile', '-NonInteractive', '-Command', powerShellPlayerScript()],
    { env: { ...process.env, TEDDY_AUDIO_FILE: file } },
    prazoMs + 6000, // + o tempo de abrir o PowerShell e carregar o arquivo
    signal
  );
}

// Player PowerShell HANGAT (persisten): audit 27/12/2026 pengucapan
// patah-patah — tiap kalimat spawn powershell.exe baru + Add-Type
// PresentationCore + poll NaturalDuration 100ms + ekor tidur 300ms,
// jadi jeda antar kalimat bisa 0,8-1,5 detik walau TTS berikutnya
// sudah siap. Sekarang satu proses PowerShell hidup terus: Node
// kirim path file per baris stdin, script putar dan balas DONE/ERR.
// Add-Type hanya sekali di awal, tidak ada ekor 300ms (tunggu
// Position mencapai durasi, poll 15ms), kalimat berikutnya mulai
// begitu yang sekarang selesai. Gagal/abort/timeout: proses dibunuh
// dan spawn ulang bersih pada kalimat berikutnya.
export function warmPlayerScript() {
  return `
    Add-Type -AssemblyName PresentationCore;
    $p = New-Object System.Windows.Media.MediaPlayer;
    $p.Volume = 1.0;
    [Console]::Out.WriteLine('READY'); [Console]::Out.Flush();
    while ($true) {
      $line = [Console]::In.ReadLine();
      if ($null -eq $line) { break }
      if ($line -eq '') { continue }
      try {
        $p.Close();
        $p.Open([Uri]::new($line));
        $n = 0;
        while (-not $p.NaturalDuration.HasTimeSpan) { Start-Sleep -Milliseconds 10; $n++; if ($n -ge 500) { throw 'open timeout' } };
        $dur = $p.NaturalDuration.TimeSpan.TotalMilliseconds;
        $p.Play();
        while ($p.Position.TotalMilliseconds -lt ($dur - 20)) { Start-Sleep -Milliseconds 15 };
        $p.Close();
        [Console]::Out.WriteLine('DONE'); [Console]::Out.Flush();
      } catch {
        try { $p.Close() } catch {}
        [Console]::Out.WriteLine('ERR ' + $_.Exception.Message); [Console]::Out.Flush();
      }
    }
  `;
}

let warmPlayer = null; // { proc, ready: Promise, pending: {resolve}|null, buffer }

function spawnWarmPlayer() {
  const proc = spawn('powershell', ['-NoProfile', '-NonInteractive', '-Command', warmPlayerScript()], {
    stdio: ['pipe', 'pipe', 'ignore'],
    windowsHide: true,
  });
  const wp = { proc, pending: null, buffer: '', readyResolve: null, dead: false };
  wp.ready = new Promise((resolve) => (wp.readyResolve = resolve));
  proc.stdout.on('data', (d) => {
    wp.buffer += d.toString();
    let idx;
    while ((idx = wp.buffer.indexOf('\n')) >= 0) {
      const line = wp.buffer.slice(0, idx).trim();
      wp.buffer = wp.buffer.slice(idx + 1);
      if (line === 'READY') wp.readyResolve(true);
      else if (line === 'DONE' || line.startsWith('ERR')) {
        const pending = wp.pending;
        wp.pending = null;
        pending?.resolve(line === 'DONE' ? { ok: true } : { ok: false, motivo: line.slice(4) || 'player error' });
      }
    }
  });
  const mati = () => {
    wp.dead = true;
    wp.readyResolve(false);
    const pending = wp.pending;
    wp.pending = null;
    pending?.resolve({ ok: false, motivo: 'warm player mati' });
    if (warmPlayer === wp) warmPlayer = null;
  };
  proc.on('error', mati);
  proc.on('exit', mati);
  warmPlayer = wp;
  return wp;
}

/** Panaskan player sejak awal supaya kalimat pertama juga tanpa jeda spawn. */
export function warmUpPlayer() {
  if (process.platform !== 'win32' || encerrando) return;
  if (!warmPlayer || warmPlayer.dead) spawnWarmPlayer();
}

async function playWithWarmPlayer(file, prazoMs, signal) {
  const inicio = Date.now();
  if (!warmPlayer || warmPlayer.dead) spawnWarmPlayer();
  const wp = warmPlayer;
  const ready = await Promise.race([
    wp.ready,
    new Promise((r) => setTimeout(() => r(false), 8000)),
  ]);
  if (!ready || wp.dead) {
    try { wp.proc.kill(); } catch {}
    if (warmPlayer === wp) warmPlayer = null;
    return { ok: false, code: null, estourou: false, interrompido: false, ms: Date.now() - inicio, warmGagal: true };
  }
  if (signal?.aborted) return { ok: false, code: null, estourou: false, interrompido: true, ms: 0 };
  return new Promise((resolve) => {
    let selesai = false;
    const fim = (r) => {
      if (selesai) return;
      selesai = true;
      clearTimeout(watchdog);
      signal?.removeEventListener('abort', aoAbortar);
      resolve({ code: r.ok ? 0 : 1, estourou: false, interrompido: false, ...r, ms: Date.now() - inicio });
    };
    const watchdog = setTimeout(() => {
      try { wp.proc.kill(); } catch {}
      if (warmPlayer === wp) warmPlayer = null;
      fim({ ok: false, estourou: true, motivo: 'prazo estourado' });
    }, prazoMs + 6000);
    const aoAbortar = () => {
      try { wp.proc.kill(); } catch {}
      if (warmPlayer === wp) warmPlayer = null;
      fim({ ok: false, interrompido: true, motivo: 'interrompido' });
    };
    signal?.addEventListener('abort', aoAbortar, { once: true });
    wp.pending = { resolve: fim };
    try {
      wp.proc.stdin.write(`${file}\n`);
    } catch (e) {
      fim({ ok: false, motivo: e.message, warmGagal: true });
    }
  });
}

/**
 * Depois que o ffplay termina: vale tentar o PowerShell? Só quando ele saiu com erro logo
 * no início (nada foi tocado). Se tocou parte e falhou, ou estourou o prazo, tentar de novo
 * repetiria a fala no ar.
 */
export function deveTentarReserva(r) {
  return !r.ok && !r.estourou && r.ms < FALHOU_AO_INICIAR_MS;
}

/**
 * O ffplay sai com código 0 até quando não toca nada (arquivo corrompido: 0,1s e "sucesso").
 * Se ele terminou em menos da metade da duração esperada, não tocou de verdade.
 */
export function terminouCedoDemais(r, esperadoSeg) {
  return r.ok && esperadoSeg >= 1 && r.ms < esperadoSeg * 500;
}

/**
 * Toca o arquivo de áudio e só resolve quando terminar (essencial p/ fila).
 * `maxSeconds`: prazo máximo (a fila passa a duração medida + folga); sem ele, 2 minutos.
 * `esperadoSeg`: duração medida do áudio, quando conhecida (detecta o "tocou" falso).
 * `signal`: interrompe (painel). Interrompido não aciona o reserva nem conta como falha.
 * Nunca rejeita: devolve se o áudio tocou de fato. Antes uma falha do ffplay contava como
 * sucesso — o Teddy ficava mudo e o sistema seguia como se tivesse falado.
 * @param {string} file
 * @param {{ maxSeconds?: number, esperadoSeg?: number, signal?: AbortSignal }} [opcoes]
 * @returns {Promise<{ ok: boolean, via: string, motivo?: string }>}
 */
export async function play(file, { maxSeconds = 120, esperadoSeg = 0, signal } = {}) {
  const INTERROMPIDO = { ok: false, via: 'nenhum', motivo: 'interrompido' };
  if (encerrando) return { ok: false, via: 'nenhum', motivo: 'encerrando' };
  if (signal?.aborted) return INTERROMPIDO;
  if (config.audioMudo) {
    // Ensaio sem som: segura o tempo da fala (o overlay e as cenas seguem o ritmo real)
    await new Promise((resolve) => {
      const t = setTimeout(resolve, Math.min(esperadoSeg || 2, maxSeconds) * 1000);
      signal?.addEventListener('abort', () => {
        clearTimeout(t);
        resolve(undefined);
      }, { once: true });
    });
    return signal?.aborted ? INTERROMPIDO : { ok: true, via: 'mudo' };
  }
  const prazoMs = Math.max(1, maxSeconds) * 1000;
  if (ffplayAvailable === null) {
    ffplayAvailable = await checkFfplay();
    log('player', ffplayAvailable ? 'usando ffplay' : 'ffplay tidak ditemukan (tidak dibundel), memakai player PowerShell bawaan Windows');
  }
  if (ffplayAvailable) {
    let r = null;
    try {
      r = await playWithFfplay(file, prazoMs, signal);
    } catch (e) {
      log('player', `ffplay não pôde ser iniciado (${e.message}); passando a usar o PowerShell`);
      ffplayAvailable = false;
    }
    if (r && terminouCedoDemais(r, esperadoSeg)) {
      log('player', `ffplay terminou em ${(r.ms / 1000).toFixed(1)}s um áudio de ${esperadoSeg.toFixed(1)}s: não tocou`);
      r = { ...r, ok: false };
    }
    if (r) {
      if (r.ok) {
        falhasSeguidasFfplay = 0;
        return { ok: true, via: 'ffplay' };
      }
      // Interrompido pelo operador: nem reserva, nem falha do ffplay
      if (r.interrompido || signal?.aborted) return { ...INTERROMPIDO, via: 'ffplay' };
      // Encerrado no Ctrl+C: não é falha do ffplay e não conta para deixá-lo de lado
      if (encerrando) return { ok: false, via: 'nenhum', motivo: 'encerrando' };
      if (!deveTentarReserva(r)) {
        const motivo = r.estourou ? 'prazo estourado' : `saiu com código ${r.code}`;
        emitTtsStatus({ state: 'error', engine: 'player', message: `Audio TTS gagal diputar via ffplay (${motivo}). Cek output suara Windows; suara tidak masuk mixer/stream.`, error: motivo });
        return { ok: false, via: 'ffplay', motivo };
      }
      if (++falhasSeguidasFfplay >= FALHAS_PARA_DESISTIR) {
        log('player', `ffplay falhou ${falhasSeguidasFfplay} vezes seguidas ao iniciar; passando a usar o PowerShell`);
        ffplayAvailable = false;
      } else {
        log('player', 'ffplay falhou ao iniciar; tentando o PowerShell');
      }
    }
  }
  if (encerrando) return { ok: false, via: 'nenhum', motivo: 'encerrando' };
  if (signal?.aborted) return INTERROMPIDO;
  const via = fallbackPlayerRoute(file);
  try {
    let r = via === 'soundplayer'
      ? await playWavWithSoundPlayer(file, prazoMs, signal)
      : await playWithWarmPlayer(file, prazoMs, signal);
    // Player hangat gagal sebelum bunyi (spawn/READY): jalur lama
    // sekali jalan tetap dicoba, kalimat tidak hilang.
    if (!r.ok && r.warmGagal && !encerrando && !signal?.aborted) {
      log('player', 'warm player gagal di awal; mencoba PowerShell sekali jalan');
      r = await playWithPowerShell(file, prazoMs, signal);
    }
    // Pola App Audio auto-rebind/retry AdiStudio: player native
    // gagal di awal (belum ada suara keluar) dicoba sekali lagi
    // sebelum status error; gagal di tengah tidak diulang supaya
    // frase tidak terdengar dua kali di stream.
    if (!r.ok && !r.interrompido && deveTentarReserva(r) && !encerrando && !signal?.aborted) {
      log('player', `${via} gagal di awal (kode ${r.code}); retry sekali`);
      r = via === 'soundplayer'
        ? await playWavWithSoundPlayer(file, prazoMs, signal)
        : await playWithPowerShell(file, prazoMs, signal);
    }
    if (r.ok) return { ok: true, via };
    if (r.interrompido) return { ...INTERROMPIDO, via };
    const motivo = r.estourou ? 'prazo estourado' : `saiu com código ${r.code}`;
    emitTtsStatus({ state: 'error', engine: 'player', message: `Audio TTS gagal diputar via ${via} (${motivo}). Cek output suara Windows; suara tidak masuk mixer/stream.`, error: motivo });
    return { ok: false, via, motivo };
  } catch (e) {
    emitTtsStatus({ state: 'error', engine: 'player', message: `Audio TTS gagal diputar via ${via} (${e.message}). Cek output suara Windows; suara tidak masuk mixer/stream.`, error: e.message });
    return { ok: false, via, motivo: e.message };
  }
}

/** Interrompe o áudio em andamento (usado no encerramento). */
export function stopPlayback() {
  encerrando = true;
  if (tocando) tocando.kill();
  if (warmPlayer) {
    try { warmPlayer.proc.kill(); } catch {}
    warmPlayer = null;
  }
}
