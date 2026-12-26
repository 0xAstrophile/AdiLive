// Fallback TTS lokal Windows: SAPI (System.Speech) lewat script
// PowerShell yang dibundel di scripts/sapi-tts.ps1. Dipakai bila
// Edge TTS (msedge-tts, layanan jaringan) gagal — di PC tanpa
// internet stabil / diblokir, AI Host tetap bersuara. Hasilnya WAV
// lokal; player memutarnya ke output desktop Windows dan AdiLive
// menangkapnya lagi lewat WASAPI loopback ke mixer/stream.
import { spawn } from 'node:child_process';
import fs from 'node:fs/promises';
import path from 'node:path';
import { ROOT_DIR, config, log } from './config.js';

const SAPI_TIMEOUT_MS = 30000;

/** Path script SAPI yang dibundel (relatif terhadap paket teddy). */
export function sapiScriptPath() {
  return path.join(ROOT_DIR, 'scripts', 'sapi-tts.ps1');
}

/** Script pemutar WAV yang dibundel (SoundPlayer, tanpa ffplay). */
export function playWavScriptPath() {
  return path.join(ROOT_DIR, 'scripts', 'play-wav.ps1');
}

/**
 * Kultur SAPI dari nama voice Edge: id-ID-ArdiNeural -> id-ID.
 * Nama tak dikenal -> id-ID (bahasa AdiLive/Teddy untuk Adi).
 */
export function cultureFromEdgeVoice(voice) {
  const m = /^([a-z]{2,3})-([A-Za-z]{2,4})(?:-|$)/.exec(String(voice || ''));
  return m ? `${m[1].toLowerCase()}-${m[2].toUpperCase()}` : 'id-ID';
}

/** Rate SAPI (-10..10) dari prosodi Edge (rate persen, mis. +6%). */
export function sapiRateFromProsody(prosody = {}) {
  const pct = parseInt(prosody.rate, 10);
  if (!Number.isFinite(pct)) return 0;
  return Math.max(-10, Math.min(10, Math.round(pct / 10)));
}

/**
 * Argumen + env untuk menjalankan script SAPI. Teks dan path file
 * lewat env, bukan argumen/script: teks chat tidak bisa menyusup
 * jadi perintah PowerShell, dan tidak muncul di daftar proses.
 */
export function sapiInvocation(text, outputFile, { voice = config.ttsVoice, prosody = {}, env = process.env } = {}) {
  return {
    cmd: 'powershell.exe',
    args: ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', sapiScriptPath()],
    env: {
      ...env,
      TEDDY_TTS_TEXT: String(text),
      TEDDY_TTS_OUTPUT: outputFile,
      TEDDY_TTS_CULTURE: cultureFromEdgeVoice(voice),
      TEDDY_TTS_RATE: String(sapiRateFromProsody(prosody)),
    },
  };
}

/**
 * Sintesis teks jadi WAV lokal via SAPI. Resolve { voice } (nama
 * voice Windows yang benar-benar dipakai). Reject dengan pesan
 * jelas bila bukan Windows, PowerShell/SAPI gagal, timeout, atau
 * WAV hasil kosong/bukan RIFF.
 * @param {string} text
 * @param {string} outputFile
 * @param {{ voice?: string, prosody?: object, platform?: string,
 *           criarProcesso?: typeof spawn, timeoutMs?: number }} [opcoes]
 */
export async function synthesizeSapiWav(text, outputFile, opcoes = {}) {
  const {
    voice = config.ttsVoice,
    prosody = {},
    platform = process.platform,
    criarProcesso = spawn,
    timeoutMs = SAPI_TIMEOUT_MS,
  } = opcoes;
  if (platform !== 'win32') {
    throw new Error('SAPI lokal hanya ada di Windows');
  }
  const { cmd, args, env } = sapiInvocation(text, outputFile, { voice, prosody });
  const voiceName = await new Promise((resolve, reject) => {
    let p;
    try {
      p = criarProcesso(cmd, args, { env, windowsHide: true });
    } catch (e) {
      reject(new Error(`PowerShell SAPI tidak bisa dijalankan: ${e.message}`));
      return;
    }
    let out = '';
    let err = '';
    let estourou = false;
    const watchdog = setTimeout(() => {
      estourou = true;
      try { p.kill(); } catch { /* já morreu */ }
    }, timeoutMs);
    p.stdout?.on('data', (d) => { out += d; });
    p.stderr?.on('data', (d) => { err += d; });
    p.on('error', (e) => {
      clearTimeout(watchdog);
      reject(new Error(`PowerShell SAPI tidak bisa dijalankan: ${e.message}`));
    });
    p.on('close', (code) => {
      clearTimeout(watchdog);
      if (estourou) return reject(new Error(`SAPI lokal tidak selesai dalam ${Math.round(timeoutMs / 1000)}s`));
      if (code !== 0) {
        const detalhe = (err || out).trim().split('\n').filter(Boolean).pop() || `kode ${code}`;
        return reject(new Error(`SAPI lokal gagal: ${detalhe}`));
      }
      resolve(out.trim().split('\n').filter(Boolean).pop() || '');
    });
  });
  // File harus WAV RIFF yang nyata, bukan file kosong dari SAPI yang
  // gagal diam-diam: player/queue tidak boleh mengira ini suara.
  const head = await fs.readFile(outputFile).catch(() => null);
  if (!head || head.length <= 44 || head.toString('ascii', 0, 4) !== 'RIFF' || head.toString('ascii', 8, 12) !== 'WAVE') {
    throw new Error('SAPI lokal menghasilkan WAV kosong/tidak valid');
  }
  log('tts', `SAPI lokal OK${voiceName ? ` (voice Windows: ${voiceName})` : ''} -> ${path.basename(outputFile)}`);
  return { voice: voiceName };
}
