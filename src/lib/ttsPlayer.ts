import type { TtsPlayPayload } from './types';

// Reproductor único de TTS de la app de escritorio. Los overlays de OBS ya no
// reproducen audio: el MP3 siempre sale de acá, así nunca suena dos veces.

const MAX_QUEUE = 25;
const WATCHDOG_MS = 20000;

let queue: TtsPlayPayload[] = [];
let playing = false;
let muted = false;
let watchdog: ReturnType<typeof setTimeout> | null = null;
let activeAudio: HTMLAudioElement | null = null;
let activeCleanup: (() => void) | null = null;

function emitDone(): void {
  window.dispatchEvent(new CustomEvent('kickflip:local-tts-done'));
}

function releaseAudio(): void {
  if (watchdog !== null) {
    clearTimeout(watchdog);
    watchdog = null;
  }
  if (activeCleanup) {
    activeCleanup();
    activeCleanup = null;
  }
  if (activeAudio) {
    try {
      activeAudio.pause();
      activeAudio.removeAttribute('src');
      activeAudio.load();
    } catch {
      // El elemento ya estaba liberado.
    }
    activeAudio = null;
  }
}

function finishStep(): void {
  releaseAudio();
  playing = false;
  if (queue.length > 0 && !muted) {
    pump();
  } else {
    emitDone();
  }
}

function pump(): void {
  if (playing || muted) return;
  const payload = queue.shift();
  if (!payload) {
    emitDone();
    return;
  }
  if (!payload.audioUrl) {
    pump();
    return;
  }
  playing = true;
  watchdog = setTimeout(finishStep, WATCHDOG_MS);
  const audio = new Audio(payload.audioUrl);
  audio.volume = Math.max(0, Math.min(1, payload.volume));
  let settled = false;
  const done = (): void => {
    if (settled) return;
    settled = true;
    finishStep();
  };
  audio.addEventListener('ended', done);
  audio.addEventListener('error', done);
  activeAudio = audio;
  activeCleanup = () => {
    settled = true;
    audio.removeEventListener('ended', done);
    audio.removeEventListener('error', done);
  };
  void audio.play().catch(done);
}

export function playLocalTts(payload: TtsPlayPayload): void {
  if (muted) {
    if (!playing) emitDone();
    return;
  }
  if (queue.length >= MAX_QUEUE) {
    queue = queue.slice(-(MAX_QUEUE - 1));
  }
  queue.push(payload);
  pump();
}

export function clearLocalTts(): void {
  queue = [];
  playing = false;
  releaseAudio();
  emitDone();
}

export function setLocalTtsMuted(next: boolean): void {
  muted = next;
  if (next) clearLocalTts();
}
