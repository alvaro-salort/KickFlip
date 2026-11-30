(() => {
  const { escapeHtml, connectOverlaySocket } = window.KickFlipOverlay;
  const isPreview = new URLSearchParams(window.location.search).get('preview') === '1';
  const stage = document.getElementById('alert-stage');
  const canvas = document.getElementById('kf-spray-canvas');
  const ctx = canvas ? canvas.getContext('2d') : null;
  const alertQueue = [];
  const ttsQueue = [];
  const MAX_ALERT_QUEUE = 50;
  const MAX_TTS_QUEUE = 8;
  const TTS_MAX_AGE_MS = 20000;

  let showingAlert = false;
  let playingTts = false;
  let activeTtsAudio = null;
  let activeAlertAudio = null;
  let activeTtsToken = 0;
  let activeTtsCleaners = null;
  let ttsWatchdogTimer = null;
  let paused = false;

  let sharedAudioCtx = null;
  let rafId = null;
  let transientParticles = [];
  let persistentSpeckles = [];
  let nozzlePasses = [];
  let animStartTime = 0;
  let lastFrameTime = 0;
  let mistSprite = null;
  let mistSpriteColor = '';

  function getSharedAudioContext() {
    const AudioCtx = window.AudioContext || window.webkitAudioContext;
    if (!AudioCtx) return null;
    if (!sharedAudioCtx) {
      sharedAudioCtx = new AudioCtx();
    }
    if (sharedAudioCtx.state === 'suspended') {
      sharedAudioCtx.resume().catch((err) => {
        console.warn('[KickFlip Alerts] AudioContext resume blocked:', err);
      });
    }
    return sharedAudioCtx;
  }

  function resizeCanvas() {
    if (!canvas || !ctx) return;
    canvas.width = window.innerWidth;
    canvas.height = window.innerHeight;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
  }

  function resetSprayCanvas() {
    if (rafId !== null) {
      cancelAnimationFrame(rafId);
      rafId = null;
    }
    transientParticles = [];
    persistentSpeckles = [];
    nozzlePasses = [];
    if (canvas) canvas.classList.remove('is-exiting');
    if (ctx) ctx.clearRect(0, 0, window.innerWidth, window.innerHeight);
  }

  window.addEventListener('resize', resizeCanvas);
  resizeCanvas();

  function sanitizeHexColor(hex) {
    const raw = String(hex || '').trim();
    return /^#[0-9a-fA-F]{3,8}$/.test(raw) ? raw : '#53FC18';
  }

  function hexToRgb(hex) {
    const clean = sanitizeHexColor(hex).replace('#', '');
    const full =
      clean.length === 3
        ? clean
            .split('')
            .map((c) => c + c)
            .join('')
        : clean.slice(0, 6).padEnd(6, '0');
    const num = parseInt(full, 16) || 0x53fc18;
    return { r: (num >> 16) & 255, g: (num >> 8) & 255, b: num & 255 };
  }

  function getMistSprite(rgb, hex) {
    if (mistSprite && mistSpriteColor === hex) return mistSprite;
    const size = 64;
    const half = size / 2;
    const off = document.createElement('canvas');
    off.width = size;
    off.height = size;
    const octx = off.getContext('2d');
    if (octx) {
      const grad = octx.createRadialGradient(half, half, 0, half, half, half);
      grad.addColorStop(0, `rgba(${rgb.r}, ${rgb.g}, ${rgb.b}, 1)`);
      grad.addColorStop(1, `rgba(${rgb.r}, ${rgb.g}, ${rgb.b}, 0)`);
      octx.fillStyle = grad;
      octx.fillRect(0, 0, size, size);
    }
    mistSprite = off;
    mistSpriteColor = hex;
    return mistSprite;
  }

  function getElementSprayLine(el, startDelay, duration, spreadY, intensity) {
    const rect = el.getBoundingClientRect();
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    const angleRad = (-3 * Math.PI) / 180;
    const halfLen = Math.max(40, (rect.width * 0.94) / 2);
    return {
      x0: cx - Math.cos(angleRad) * halfLen,
      y0: cy - Math.sin(angleRad) * halfLen,
      x1: cx + Math.cos(angleRad) * halfLen,
      y1: cy + Math.sin(angleRad) * halfLen,
      startDelay,
      duration,
      spreadY,
      intensity
    };
  }

  function startLiveSprayEffect(cardEl, accentHex, animationType) {
    if (!canvas || !ctx || !cardEl.isConnected) {
      rafId = null;
      return;
    }
    resetSprayCanvas();

    const titleEl = cardEl.querySelector('.alert-title');
    const subEl = cardEl.querySelector('.alert-subtitle');
    if (!titleEl) return;

    const timings =
      animationType === 'popSticker'
        ? { titleDur: 430, subDelay: 290, subDur: 370 }
        : animationType === 'glitchFlip'
          ? { titleDur: 510, subDelay: 350, subDur: 410 }
          : { titleDur: 730, subDelay: 490, subDur: 540 };

    nozzlePasses.push(getElementSprayLine(titleEl, 35, timings.titleDur, 20, 1.0));
    if (subEl) {
      nozzlePasses.push(getElementSprayLine(subEl, timings.subDelay, timings.subDur, 10, 0.55));
    }

    const rgb = hexToRgb(accentHex);
    const sprite = getMistSprite(rgb, accentHex);
    animStartTime = performance.now();
    lastFrameTime = animStartTime;

    function emitNozzleBurst(x, y, spreadY, intensity) {
      if (transientParticles.length < 220) {
        const mistCount = Math.max(1, Math.round(2 * intensity));
        for (let i = 0; i < mistCount; i++) {
          const angle = Math.random() * Math.PI * 2;
          const speed = 0.25 + Math.random() * 1.1;
          transientParticles.push({
            kind: 'mist',
            x: x + (Math.random() - 0.5) * 14,
            y: y + (Math.random() - 0.5) * spreadY,
            vx: Math.cos(angle) * speed + 0.45,
            vy: Math.sin(angle) * speed - 0.12,
            r: (14 + Math.random() * 18) * intensity,
            alpha: (0.14 + Math.random() * 0.14) * intensity,
            decay: 0.011 + Math.random() * 0.01
          });
        }

        const dropCount = Math.max(4, Math.round(9 * intensity));
        for (let i = 0; i < dropCount; i++) {
          const spreadAngle = (Math.random() - 0.5) * Math.PI * 1.6;
          const speed = 0.7 + Math.random() * 2.8;
          const roll = Math.random();
          const color = roll < 0.62 ? accentHex : roll < 0.9 ? '#07090a' : '#ffffff';
          transientParticles.push({
            kind: 'drop',
            x: x + (Math.random() - 0.5) * 18,
            y: y + (Math.random() - 0.5) * (spreadY * 1.3),
            vx: Math.cos(spreadAngle) * speed + 0.55,
            vy: Math.sin(spreadAngle) * speed,
            r: 0.8 + Math.random() * 2.0,
            alpha: 0.75 + Math.random() * 0.25,
            decay: 0.028 + Math.random() * 0.025,
            color
          });
        }
      }

      if (persistentSpeckles.length < 130 && Math.random() < 0.72 * intensity) {
        const speckleCount = Math.random() > 0.55 ? 2 : 1;
        for (let i = 0; i < speckleCount; i++) {
          const offsetY = (Math.random() - 0.5) * (spreadY * 2.4);
          const offsetX = (Math.random() - 0.5) * 26;
          const roll = Math.random();
          persistentSpeckles.push({
            x: x + offsetX,
            y: y + offsetY,
            r: 0.7 + Math.random() * 1.65,
            alpha: 0.4 + Math.random() * 0.45,
            color: roll < 0.65 ? accentHex : roll < 0.92 ? '#07090a' : '#f7faf8'
          });
        }
      }
    }

    function step(now) {
      const elapsed = now - animStartTime;
      const dtScale = Math.min(50, Math.max(4, now - lastFrameTime)) / 16.667;
      lastFrameTime = now;

      ctx.clearRect(0, 0, window.innerWidth, window.innerHeight);

      let anyPassActive = false;
      for (let i = 0; i < nozzlePasses.length; i++) {
        const p = nozzlePasses[i];
        if (elapsed < p.startDelay) {
          anyPassActive = true;
          continue;
        }
        const rawT = (elapsed - p.startDelay) / p.duration;
        if (rawT <= 1) {
          anyPassActive = true;
          const t = 1 - Math.pow(1 - rawT, 1.85);
          const baseX = p.x0 + (p.x1 - p.x0) * t;
          const baseY = p.y0 + (p.y1 - p.y0) * t;
          const wristFlick = Math.sin(rawT * Math.PI * 9) * (p.spreadY * 0.5);
          emitNozzleBurst(baseX, baseY + wristFlick, p.spreadY, p.intensity);
        }
      }

      for (let i = 0; i < persistentSpeckles.length; i++) {
        const s = persistentSpeckles[i];
        ctx.globalAlpha = s.alpha;
        ctx.fillStyle = s.color;
        ctx.beginPath();
        ctx.arc(s.x, s.y, s.r, 0, Math.PI * 2);
        ctx.fill();
      }

      const drag = Math.pow(0.96, dtScale);
      for (let i = transientParticles.length - 1; i >= 0; i--) {
        const pt = transientParticles[i];
        pt.x += pt.vx * dtScale;
        pt.y += pt.vy * dtScale;
        pt.vx *= drag;
        pt.vy *= drag;
        pt.alpha -= pt.decay * dtScale;

        if (pt.alpha <= 0.01) {
          transientParticles.splice(i, 1);
          continue;
        }

        if (pt.kind === 'mist') {
          pt.r += 0.45 * dtScale;
          ctx.globalAlpha = Math.max(0, Math.min(1, pt.alpha));
          ctx.drawImage(sprite, pt.x - pt.r, pt.y - pt.r, pt.r * 2, pt.r * 2);
        } else {
          ctx.globalAlpha = pt.alpha;
          ctx.fillStyle = pt.color;
          ctx.beginPath();
          ctx.arc(pt.x, pt.y, pt.r, 0, Math.PI * 2);
          ctx.fill();
        }
      }

      ctx.globalAlpha = 1;
      if (anyPassActive || transientParticles.length > 0) {
        rafId = requestAnimationFrame(step);
      } else {
        rafId = null;
      }
    }

    rafId = requestAnimationFrame(step);
  }

  function renderIdleHint() {
    if (!isPreview || showingAlert) return;
    stage.innerHTML = '<div class="preview-idle">Transparente en OBS · Tocá «Enviar prueba»</div>';
  }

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

  function stopActiveAlertAudio() {
    if (activeAlertAudio) {
      releaseMediaElement(activeAlertAudio);
      activeAlertAudio = null;
    }
  }

  function cleanupStageMedia() {
    stopActiveAlertAudio();
    const vids = stage.querySelectorAll('video');
    vids.forEach((v) => releaseMediaElement(v));
  }

  function playBuiltinSound(name, volume) {
    const vol = Number.isFinite(volume) ? Math.max(0, Math.min(1, volume)) : 0.8;
    if (vol === 0) return;

    const ctxAudio = getSharedAudioContext();
    if (!ctxAudio) return;

    try {
      const gain = ctxAudio.createGain();
      gain.gain.value = vol * 0.35;
      gain.connect(ctxAudio.destination);

      const notes =
        name === 'sub-fanfare'
          ? [523.25, 659.25, 783.99, 1046.5]
          : name === 'skate-grind'
            ? [220, 311.13, 466.16, 622.25]
            : name === 'airhorn'
              ? [440, 444, 587.33]
              : name === 'chime'
                ? [659.25, 880, 1318.5]
                : [587.33, 880];

      notes.forEach((freq, idx) => {
        const osc = ctxAudio.createOscillator();
        osc.type = name === 'airhorn' ? 'sawtooth' : 'triangle';
        osc.frequency.setValueAtTime(freq, ctxAudio.currentTime + idx * 0.08);
        osc.connect(gain);
        if (idx === notes.length - 1) {
          osc.addEventListener(
            'ended',
            () => {
              try {
                osc.disconnect();
                gain.disconnect();
              } catch {
                // ignore
              }
            },
            { once: true }
          );
        }
        osc.start(ctxAudio.currentTime + idx * 0.08);
        osc.stop(ctxAudio.currentTime + idx * 0.08 + 0.18);
      });
    } catch (err) {
      console.warn('[KickFlip Alerts] builtin audio failed:', err);
    }
  }

  function playAlertSound(alert) {
    if (isPreview) return;
    stopActiveAlertAudio();
    if (alert.soundUrl) {
      const vol = Number.isFinite(alert.volume) ? Math.max(0, Math.min(1, alert.volume)) : 0.85;
      if (vol === 0) return;
      const audio = new Audio(alert.soundUrl);
      audio.volume = vol;
      activeAlertAudio = audio;
      audio.addEventListener(
        'ended',
        () => {
          if (activeAlertAudio === audio) {
            releaseMediaElement(audio);
            activeAlertAudio = null;
          }
        },
        { once: true }
      );
      audio.play().catch((err) => {
        console.warn('[KickFlip Alerts] alert audio play failed:', err);
      });
      return;
    }
    if (alert.soundBuiltin) {
      playBuiltinSound(alert.soundBuiltin, alert.volume);
    }
  }

  function nextAlert() {
    if (showingAlert || paused || alertQueue.length === 0) return;
    showingAlert = true;
    resetSprayCanvas();
    cleanupStageMedia();

    const alert = alertQueue.shift();
    const animName = ['slideKick', 'popSticker', 'glitchFlip'].includes(alert.animation)
      ? alert.animation
      : 'slideKick';
    const animClass = `anim-${animName}`;
    const accent = sanitizeHexColor(alert.accentColor);
    const rgb = hexToRgb(accent);
    const safeTitle = escapeHtml(alert.title);

    document.documentElement.style.setProperty('--accent', accent);
    document.documentElement.style.setProperty('--accent-rgb', `${rgb.r}, ${rgb.g}, ${rgb.b}`);

    const mediaHtml = alert.mediaUrl
      ? alert.mediaIsVideo
        ? `<video class="alert-media" src="${escapeHtml(alert.mediaUrl)}" autoplay muted playsinline></video>`
        : `<img class="alert-media" src="${escapeHtml(alert.mediaUrl)}" alt="" />`
      : '';

    stage.innerHTML = `
      <div class="alert-card ${animClass}" style="--accent:${accent};--accent-rgb:${rgb.r}, ${rgb.g}, ${rgb.b}">
        ${mediaHtml}
        <div class="alert-title kf-paint-reveal" data-text="${safeTitle}">
          <span class="kf-title-ink">${safeTitle}</span>
        </div>
        <div class="kf-underline-wrap" aria-hidden="true">
          <svg class="kf-underline-svg" viewBox="0 0 420 28" preserveAspectRatio="none">
            <path class="kf-underline-aura" d="M 10 10 Q 150 3, 290 7 T 408 5" />
            <path class="kf-underline-core" d="M 12 10 Q 150 3, 290 7 T 406 5" />
            <path class="kf-wet-drip" style="--drip-dur: 2.5s; --drip-delay: 820ms" d="M 88 7 L 92 7 L 91.5 19 C 91.5 22 88.5 22 88.5 19 Z" />
            <path class="kf-wet-drip kf-wet-drip--ink" style="--drip-dur: 3.1s; --drip-delay: 980ms" d="M 276 7 L 280 7 L 279.6 15 C 279.6 18 276.4 18 276.4 15 Z" />
            <path class="kf-wet-drip" style="--drip-dur: 2.8s; --drip-delay: 900ms" d="M 358 6 L 361.5 6 L 361 21 C 361 24 358.5 24 358.5 21 Z" />
          </svg>
        </div>
        ${alert.subtitle ? `<div class="alert-subtitle kf-paint-reveal">${escapeHtml(alert.subtitle)}</div>` : ''}
      </div>
    `;

    const cardEl = stage.firstElementChild;
    if (cardEl) {
      rafId = requestAnimationFrame(() => startLiveSprayEffect(cardEl, accent, animName));
    }

    playAlertSound(alert);

    const duration = Math.max(1200, Number(alert.durationMs) || 4500);
    setTimeout(() => {
      const card = stage.firstElementChild;
      if (card) card.classList.add('is-exiting');
      if (canvas) canvas.classList.add('is-exiting');
      setTimeout(() => {
        resetSprayCanvas();
        cleanupStageMedia();
        stage.innerHTML = '';
        showingAlert = false;
        if (isPreview) {
          renderIdleHint();
          try {
            window.parent.postMessage({ type: 'kickflip:preview-alert-done' }, '*');
          } catch {
            // ignore cross-context errors
          }
        }
        nextAlert();
      }, 260);
    }, duration);
  }

  function teardownCurrentTts() {
    if (ttsWatchdogTimer !== null) {
      clearTimeout(ttsWatchdogTimer);
      ttsWatchdogTimer = null;
    }
    if (activeTtsCleaners) {
      activeTtsCleaners();
      activeTtsCleaners = null;
    }
    if (activeTtsAudio) {
      releaseMediaElement(activeTtsAudio);
      activeTtsAudio = null;
    }
    if ('speechSynthesis' in window) {
      window.speechSynthesis.cancel();
    }
  }

  function nextTts() {
    if (playingTts) return;
    const now = Date.now();
    while (ttsQueue.length > 0 && now - (ttsQueue[0]._queuedAt ?? now) > TTS_MAX_AGE_MS) {
      ttsQueue.shift();
    }
    if (ttsQueue.length === 0) return;
    playingTts = true;
    const item = ttsQueue.shift();
    const tokenId = ++activeTtsToken;
    let settled = false;

    const finish = () => {
      if (settled || tokenId !== activeTtsToken) return;
      settled = true;
      teardownCurrentTts();
      playingTts = false;
      nextTts();
    };

    const watchdogMs = Math.max(15000, (String(item.text || '').length || 20) * 180);
    ttsWatchdogTimer = setTimeout(() => {
      console.warn('[KickFlip TTS] overlay playback watchdog timeout');
      finish();
    }, watchdogMs);

    if (!item.useWebSpeech && item.audioUrl) {
      const audio = new Audio(item.audioUrl);
      const vol = Number.isFinite(item.volume) ? Math.max(0, Math.min(1, item.volume)) : 0.9;
      audio.volume = vol;
      activeTtsAudio = audio;
      const onEnd = () => finish();
      const onErr = () => finish();
      audio.addEventListener('ended', onEnd, { once: true });
      audio.addEventListener('error', onErr, { once: true });
      activeTtsCleaners = () => {
        audio.removeEventListener('ended', onEnd);
        audio.removeEventListener('error', onErr);
      };
      audio.play().catch((err) => {
        console.warn('[KickFlip TTS] overlay audio play failed:', err);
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
      activeTtsCleaners = () => {
        utter.onend = null;
        utter.onerror = null;
      };
      window.speechSynthesis.speak(utter);
    } else {
      finish();
    }
  }

  function skipTts() {
    activeTtsToken += 1;
    teardownCurrentTts();
    playingTts = false;
    nextTts();
  }

  connectOverlaySocket('alerts', (msg) => {
    if (msg.type === 'hello' || msg.type === 'config') {
      paused = Boolean(msg.alertsPaused ?? msg.overlays?.alertsPaused);
      if (paused) stopActiveAlertAudio();
      renderIdleHint();
      if (!paused) nextAlert();
      return;
    }
    if (msg.type === 'alert' && msg.alert) {
      if (alertQueue.length >= MAX_ALERT_QUEUE) alertQueue.shift();
      alertQueue.push(msg.alert);
      nextAlert();
      return;
    }
    if (msg.type === 'tts' && msg.tts) {
      if (isPreview) return;
      if (ttsQueue.length >= MAX_TTS_QUEUE) ttsQueue.shift();
      ttsQueue.push({ ...msg.tts, _queuedAt: Date.now() });
      nextTts();
      return;
    }
    if (msg.type === 'ttsClear') {
      ttsQueue.length = 0;
      skipTts();
      return;
    }
    if (msg.type === 'ttsSkip') {
      skipTts();
    }
  });

  window.addEventListener('pagehide', () => {
    resetSprayCanvas();
    cleanupStageMedia();
    teardownCurrentTts();
  });

  renderIdleHint();
})();
