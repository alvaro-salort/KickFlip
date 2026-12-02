(() => {
  'use strict';

  // Reproductor de TTS compartido por los overlays (chat y alertas).
  // El servidor entrega cada línea a un solo cliente: el "primario" del TTS.
  const isPreview = new URLSearchParams(window.location.search).get('preview') === '1';
  const queue = [];
  const MAX_QUEUE = 8;
  const MAX_AGE_MS = 20000;
  const seenIds = new Set();
  const seenOrder = [];

  let playing = false;
  let activeAudio = null;
  let activeToken = 0;
  let cleaners = null;
  let watchdog = null;

  function releaseMediaElement(el) {
    if (!el) return;
    try {
      el.pause();
      el.removeAttribute('src');
      el.load();
    } catch {
      // ignore teardown errors
    }
  }

  function teardown() {
    if (watchdog !== null) {
      clearTimeout(watchdog);
      watchdog = null;
    }
    if (cleaners) {
      cleaners();
      cleaners = null;
    }
    if (activeAudio) {
      releaseMediaElement(activeAudio);
      activeAudio = null;
    }
    if ('speechSynthesis' in window) {
      window.speechSynthesis.cancel();
    }
  }

  function remember(id) {
    if (seenIds.has(id)) return true;
    seenIds.add(id);
    seenOrder.push(id);
    while (seenOrder.length > 300) seenIds.delete(seenOrder.shift());
    return false;
  }

  function next() {
    if (playing) return;
    const now = Date.now();
    while (queue.length > 0 && now - (queue[0]._queuedAt ?? now) > MAX_AGE_MS) {
      queue.shift();
    }
    if (queue.length === 0) return;
    playing = true;
    const item = queue.shift();
    const tokenId = ++activeToken;
    let settled = false;

    const finish = () => {
      if (settled || tokenId !== activeToken) return;
      settled = true;
      teardown();
      playing = false;
      next();
    };

    const watchdogMs = Math.max(15000, (String(item.text || '').length || 20) * 180);
    watchdog = setTimeout(() => {
      console.warn('[KickFlip TTS] watchdog timeout');
      finish();
    }, watchdogMs);

    if (!item.useWebSpeech && item.audioUrl) {
      const audio = new Audio(item.audioUrl);
      const vol = Number.isFinite(item.volume) ? Math.max(0, Math.min(1, item.volume)) : 0.9;
      audio.volume = vol;
      activeAudio = audio;
      const onEnd = () => finish();
      const onErr = () => finish();
      audio.addEventListener('ended', onEnd, { once: true });
      audio.addEventListener('error', onErr, { once: true });
      cleaners = () => {
        audio.removeEventListener('ended', onEnd);
        audio.removeEventListener('error', onErr);
      };
      audio.play().catch((err) => {
        console.warn('[KickFlip TTS] audio play failed:', err);
        finish();
      });
      return;
    }

    if ('speechSynthesis' in window) {
      const utter = new SpeechSynthesisUtterance(item.text);
      utter.lang = 'es-ES';
      utter.rate = Math.max(0.5, Math.min(2, item.speed || 1));
      utter.volume = Number.isFinite(item.volume) ? Math.max(0, Math.min(1, item.volume)) : 0.9;
      utter.onend = finish;
      utter.onerror = finish;
      cleaners = () => {
        utter.onend = null;
        utter.onerror = null;
      };
      window.speechSynthesis.speak(utter);
    } else {
      finish();
    }
  }

  function skip() {
    activeToken += 1;
    teardown();
    playing = false;
    next();
  }

  // Devuelve true si el mensaje era de TTS (para que la página no lo procese).
  function handle(msg) {
    if (!msg || typeof msg !== 'object') return false;
    if (msg.type === 'tts' && msg.tts) {
      if (isPreview) return true;
      const id = msg.tts.id;
      if (id && remember(id)) return true;
      if (queue.length >= MAX_QUEUE) queue.shift();
      queue.push({ ...msg.tts, _queuedAt: Date.now() });
      next();
      return true;
    }
    if (msg.type === 'ttsClear') {
      queue.length = 0;
      skip();
      return true;
    }
    if (msg.type === 'ttsSkip') {
      skip();
      return true;
    }
    return false;
  }

  window.addEventListener('pagehide', teardown);
  window.KickFlipTts = { handle, teardown };
})();
