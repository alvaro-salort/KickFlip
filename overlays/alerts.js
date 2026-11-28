(() => {
  const { escapeHtml, connectOverlaySocket } = window.KickFlipOverlay;
  const isPreview = new URLSearchParams(window.location.search).get('preview') === '1';
  const stage = document.getElementById('alert-stage');
  const canvas = document.getElementById('kf-spray-canvas');
  const ctx = canvas ? canvas.getContext('2d') : null;
  const alertQueue = [];
  const ttsQueue = [];
  let showingAlert = false;
  let playingTts = false;
  let activeTtsAudio = null;
  let paused = false;

  let rafId = null;
  let transientParticles = [];
  let persistentSpeckles = [];
  let nozzlePasses = [];
  let animStartTime = 0;

  function resizeCanvas() {
    if (!canvas || !ctx) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const w = window.innerWidth;
    const h = window.innerHeight;
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }

  function resetSprayCanvas() {
    if (rafId) {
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

  function hexToRgb(hex) {
    const clean = String(hex || '#53FC18').replace('#', '').trim();
    const full =
      clean.length === 3
        ? clean
            .split('')
            .map((c) => c + c)
            .join('')
        : clean.padEnd(6, '0').slice(0, 6);
    const num = parseInt(full, 16) || 0x53fc18;
    return { r: (num >> 16) & 255, g: (num >> 8) & 255, b: num & 255 };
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
    if (!canvas || !ctx) return;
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
    animStartTime = performance.now();

    function emitNozzleBurst(x, y, spreadY, intensity) {
      const mistCount = Math.max(2, Math.round(3 * intensity));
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
          decay: 0.011 + Math.random() * 0.01,
          rgb
        });
      }

      const dropCount = Math.max(5, Math.round(12 * intensity));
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

      for (let i = transientParticles.length - 1; i >= 0; i--) {
        const pt = transientParticles[i];
        pt.x += pt.vx;
        pt.y += pt.vy;
        pt.vx *= 0.96;
        pt.vy *= 0.96;
        pt.alpha -= pt.decay;

        if (pt.alpha <= 0.01) {
          transientParticles.splice(i, 1);
          continue;
        }

        if (pt.kind === 'mist') {
          pt.r += 0.45;
          const grad = ctx.createRadialGradient(pt.x, pt.y, 0, pt.x, pt.y, pt.r);
          grad.addColorStop(0, `rgba(${pt.rgb.r}, ${pt.rgb.g}, ${pt.rgb.b}, ${pt.alpha.toFixed(3)})`);
          grad.addColorStop(1, `rgba(${pt.rgb.r}, ${pt.rgb.g}, ${pt.rgb.b}, 0)`);
          ctx.globalAlpha = 1;
          ctx.fillStyle = grad;
          ctx.beginPath();
          ctx.arc(pt.x, pt.y, pt.r, 0, Math.PI * 2);
          ctx.fill();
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

  function playBuiltinSound(name, volume) {
    const AudioCtx = window.AudioContext || window.webkitAudioContext;
    if (!AudioCtx) return;
    try {
      const ctxAudio = new AudioCtx();
      const gain = ctxAudio.createGain();
      gain.gain.value = Math.max(0.01, Math.min(1, volume || 0.8)) * 0.35;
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
        osc.start(ctxAudio.currentTime + idx * 0.08);
        osc.stop(ctxAudio.currentTime + idx * 0.08 + 0.18);
      });
    } catch {
      // Autoplay blocked until interaction
    }
  }

  function playAlertSound(alert) {
    if (alert.soundUrl) {
      const audio = new Audio(alert.soundUrl);
      audio.volume = Math.max(0, Math.min(1, alert.volume ?? 0.85));
      audio.play().catch(() => {});
      return;
    }
    if (alert.soundBuiltin) {
      playBuiltinSound(alert.soundBuiltin, alert.volume ?? 0.85);
    }
  }

  function nextAlert() {
    if (showingAlert || paused || alertQueue.length === 0) return;
    showingAlert = true;
    resetSprayCanvas();

    const alert = alertQueue.shift();
    const animClass = `anim-${alert.animation || 'slideKick'}`;
    const accent = alert.accentColor || '#53FC18';
    const safeTitle = escapeHtml(alert.title);

    document.documentElement.style.setProperty('--accent', accent);

    const mediaHtml = alert.mediaUrl
      ? alert.mediaIsVideo
        ? `<video class="alert-media" src="${escapeHtml(alert.mediaUrl)}" autoplay muted playsinline></video>`
        : `<img class="alert-media" src="${escapeHtml(alert.mediaUrl)}" alt="" />`
      : '';

    stage.innerHTML = `
      <div class="alert-card ${animClass}" style="--accent:${escapeHtml(accent)}">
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
      requestAnimationFrame(() => startLiveSprayEffect(cardEl, accent, alert.animation));
    }

    playAlertSound(alert);

    const duration = Math.max(1200, Number(alert.durationMs) || 4500);
    setTimeout(() => {
      const card = stage.firstElementChild;
      if (card) card.classList.add('is-exiting');
      if (canvas) canvas.classList.add('is-exiting');
      setTimeout(() => {
        resetSprayCanvas();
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

  function nextTts() {
    if (playingTts || ttsQueue.length === 0) return;
    playingTts = true;
    const item = ttsQueue.shift();

    const finish = () => {
      activeTtsAudio = null;
      playingTts = false;
      nextTts();
    };

    if (!item.useWebSpeech && item.audioUrl) {
      const audio = new Audio(item.audioUrl);
      audio.volume = Math.max(0, Math.min(1, item.volume ?? 0.9));
      activeTtsAudio = audio;
      audio.addEventListener('ended', finish, { once: true });
      audio.addEventListener('error', finish, { once: true });
      audio.play().catch(finish);
      return;
    }

    if ('speechSynthesis' in window) {
      const utter = new SpeechSynthesisUtterance(item.text);
      utter.lang = 'es-ES';
      utter.rate = Math.max(0.5, Math.min(2, item.speed || 1));
      utter.volume = Math.max(0, Math.min(1, item.volume ?? 0.9));
      utter.onend = finish;
      utter.onerror = finish;
      window.speechSynthesis.speak(utter);
    } else {
      finish();
    }
  }

  function skipTts() {
    if (activeTtsAudio) {
      activeTtsAudio.pause();
      activeTtsAudio = null;
    }
    if ('speechSynthesis' in window) {
      window.speechSynthesis.cancel();
    }
    playingTts = false;
    nextTts();
  }

  connectOverlaySocket('alerts', (msg) => {
    if (msg.type === 'hello' || msg.type === 'config') {
      paused = Boolean(msg.alertsPaused ?? msg.overlays?.alertsPaused);
      renderIdleHint();
      if (!paused) nextAlert();
      return;
    }
    if (msg.type === 'alert' && msg.alert) {
      alertQueue.push(msg.alert);
      nextAlert();
      return;
    }
    if (msg.type === 'tts' && msg.tts) {
      if (isPreview) return;
      ttsQueue.push(msg.tts);
      nextTts();
      return;
    }
    if (msg.type === 'ttsSkip') {
      skipTts();
    }
  });

  renderIdleHint();
})();
