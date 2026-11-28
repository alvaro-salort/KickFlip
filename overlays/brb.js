(() => {
  const { params, token, connectOverlaySocket } = window.KickFlipOverlay;
  const isPreview = params.get('preview') === '1';

  const stageEl = document.getElementById('brb-stage');
  const bgEl = document.getElementById('brb-bg');
  const heroEl = document.getElementById('brb-hero');
  const countdownEl = document.getElementById('brb-countdown');
  const titleBlockEl = document.getElementById('brb-title-block');
  const titleEl = document.getElementById('brb-title');
  const titleInkEl = document.getElementById('brb-title-ink');
  const subtitleEl = document.getElementById('brb-subtitle');
  const socialsEl = document.getElementById('brb-socials');

  if (isPreview) {
    stageEl.classList.add('is-preview');
    bgEl.addEventListener(
      'load',
      () => {
        const canvas = document.createElement('canvas');
        canvas.className = 'brb-bg';
        canvas.width = 1280;
        canvas.height = 720;
        const ctx = canvas.getContext('2d');
        if (ctx) {
          ctx.imageSmoothingEnabled = true;
          ctx.imageSmoothingQuality = 'high';
          ctx.drawImage(bgEl, 0, 0, canvas.width, canvas.height);
          bgEl.parentNode?.insertBefore(canvas, bgEl);
          bgEl.removeAttribute('src');
          bgEl.remove();
        }
      },
      { once: true }
    );
  }

  bgEl.src = `/assets/loop-brb.webp?token=${encodeURIComponent(token)}`;

  const SVG_NS = 'http://www.w3.org/2000/svg';
  const ICON_PATHS = {
    kick: 'M3 3h6v6h3V6h3V3h6v6h-3v3h-3v3h3v3h3v3h-6v-3h-3v-3H9v6H3V3z',
    instagram:
      'M7 2h10a5 5 0 0 1 5 5v10a5 5 0 0 1-5 5H7a5 5 0 0 1-5-5V7a5 5 0 0 1 5-5zm0 2a3 3 0 0 0-3 3v10a3 3 0 0 0 3 3h10a3 3 0 0 0 3-3V7a3 3 0 0 0-3-3H7zm5 3.5A4.5 4.5 0 1 1 7.5 12 4.5 4.5 0 0 1 12 7.5zm0 2A2.5 2.5 0 1 0 14.5 12 2.5 2.5 0 0 0 12 9.5zm5.25-3.25a1.25 1.25 0 1 1-1.25 1.25 1.25 1.25 0 0 1 1.25-1.25z',
    x: 'M18.244 2H21.5l-7.11 8.126L22.75 22h-6.545l-5.125-6.706L5.21 22H1.95l7.604-8.69L1.5 2h6.71l4.633 6.126L18.244 2zm-1.14 18h1.803L7.23 3.896H5.295L17.104 20z',
    youtube:
      'M22.54 6.42a2.78 2.78 0 0 0-1.94-1.96C18.88 4 12 4 12 4s-6.88 0-8.6.46A2.78 2.78 0 0 0 1.46 6.42 29 29 0 0 0 1 12a29 29 0 0 0 .46 5.58 2.78 2.78 0 0 0 1.94 1.96C5.12 20 12 20 12 20s6.88 0 8.6-.46a2.78 2.78 0 0 0 1.94-1.96A29 29 0 0 0 23 12a29 29 0 0 0-.46-5.58zM9.75 15.02V8.98L15.5 12l-5.75 3.02z',
    tiktok:
      'M19.59 6.69a4.83 4.83 0 0 1-3.77-4.25V2h-3.45v13.67a2.89 2.89 0 0 1-2.88 2.5 2.89 2.89 0 0 1-2.89-2.89 2.89 2.89 0 0 1 2.89-2.89c.28 0 .54.04.79.1v-3.5a6.37 6.37 0 0 0-.79-.05A6.34 6.34 0 0 0 3 15.28a6.34 6.34 0 0 0 6.34 6.34 6.34 6.34 0 0 0 6.34-6.34V8.42a8.16 8.16 0 0 0 4.77 1.52V6.49a4.85 4.85 0 0 1-.86.2z',
    discord:
      'M20.317 4.37a19.8 19.8 0 0 0-4.885-1.515.07.07 0 0 0-.079.037c-.21.375-.444.864-.608 1.25a18.27 18.27 0 0 0-5.487 0 12.6 12.6 0 0 0-.617-1.25.08.08 0 0 0-.079-.037A19.74 19.74 0 0 0 3.677 4.37a.07.07 0 0 0-.032.028C.533 9.046-.32 13.58.099 18.058a.08.08 0 0 0 .031.056 19.9 19.9 0 0 0 5.993 3.03.08.08 0 0 0 .084-.028c.462-.63.874-1.295 1.226-1.994a.08.08 0 0 0-.041-.106 13.1 13.1 0 0 1-1.872-.892.08.08 0 0 1-.008-.128c.126-.094.252-.192.372-.291a.08.08 0 0 1 .078-.01c3.927 1.793 8.18 1.793 12.061 0a.08.08 0 0 1 .079.01c.12.099.245.198.372.292a.08.08 0 0 1-.006.127 12.3 12.3 0 0 1-1.873.892.08.08 0 0 0-.041.106c.36.698.772 1.363 1.225 1.993a.08.08 0 0 0 .084.028 19.84 19.84 0 0 0 6.002-3.03.08.08 0 0 0 .032-.055c.5-5.177-.838-9.674-3.549-13.66a.06.06 0 0 0-.031-.028zM8.02 15.33c-1.183 0-2.157-1.086-2.157-2.419 0-1.333.956-2.419 2.157-2.419 1.21 0 2.176 1.096 2.157 2.42 0 1.332-.956 2.418-2.157 2.418zm7.975 0c-1.183 0-2.157-1.086-2.157-2.419 0-1.333.955-2.419 2.157-2.419 1.21 0 2.176 1.096 2.157 2.42 0 1.332-.946 2.418-2.157 2.418z',
    default:
      'M12 2a10 10 0 1 0 10 10A10 10 0 0 0 12 2zm6.93 6h-2.95a15.65 15.65 0 0 0-1.38-3.56A8.03 8.03 0 0 1 18.93 8zM12 4.04c.83 1.2 1.48 2.53 1.91 3.96h-3.82c.43-1.43 1.08-2.76 1.91-3.96zM4.26 14C4.1 13.36 4 12.69 4 12s.1-1.36.26-2h3.38a16.5 16.5 0 0 0 0 4zm.81 2h2.95a15.65 15.65 0 0 0 1.38 3.56A8.03 8.03 0 0 1 5.07 16zm2.95-8H5.07a8.03 8.03 0 0 1 4.33-3.56A15.65 15.65 0 0 0 8.02 8zM12 19.96c-.83-1.2-1.48-2.53-1.91-3.96h3.82c-.43 1.43-1.08 2.76-1.91 3.96zM14.34 14H9.66a14.7 14.7 0 0 1 0-4h4.68a14.7 14.7 0 0 1 0 4zm.26 5.56A15.65 15.65 0 0 0 15.98 16h2.95a8.03 8.03 0 0 1-4.33 3.56zM16.36 14a16.5 16.5 0 0 0 0-4h3.38c.16.64.26 1.31.26 2s-.1 1.36-.26 2z'
  };

  let tickTimer = null;
  let activeEndsAt = 0;
  let lastClockText = '';
  let receivedPreviewPost = false;

  function clearCountdownTimer() {
    if (tickTimer !== null) {
      clearInterval(tickTimer);
      tickTimer = null;
    }
  }

  function sanitizeColor(hex) {
    const raw = String(hex || '').trim();
    return /^#[0-9a-fA-F]{3,8}$/.test(raw) ? raw : '#53FC18';
  }

  function hexToRgb(hex) {
    const clean = sanitizeColor(hex).replace('#', '');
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

  function formatRemainingMs(ms) {
    const totalSeconds = Math.max(0, Math.ceil(ms / 1000));
    const hours = Math.floor(totalSeconds / 3600);
    const minutes = Math.floor((totalSeconds % 3600) / 60);
    const seconds = totalSeconds % 60;
    const mm = String(minutes).padStart(2, '0');
    const ss = String(seconds).padStart(2, '0');
    return hours > 0 ? `${hours}:${mm}:${ss}` : `${mm}:${ss}`;
  }

  function updateClock() {
    if (activeEndsAt <= 0) return;
    const remaining = activeEndsAt - Date.now();
    const formatted = formatRemainingMs(remaining);
    if (formatted !== lastClockText) {
      lastClockText = formatted;
      countdownEl.textContent = formatted;
    }
    if (remaining <= 0) {
      clearCountdownTimer();
    }
  }

  function syncCountdownInterval() {
    clearCountdownTimer();
    if (activeEndsAt > Date.now() && !document.hidden) {
      tickTimer = setInterval(updateClock, 1000);
    }
  }

  function buildPlatformIcon(platform) {
    const span = document.createElement('span');
    span.className = 'brb-social-icon';
    span.setAttribute('aria-hidden', 'true');

    const svg = document.createElementNS(SVG_NS, 'svg');
    svg.setAttribute('viewBox', '0 0 24 24');
    svg.setAttribute('fill', 'currentColor');

    const path = document.createElementNS(SVG_NS, 'path');
    const key = String(platform || '').toLowerCase();
    path.setAttribute('d', ICON_PATHS[key] || ICON_PATHS.default);
    svg.appendChild(path);
    span.appendChild(svg);
    return span;
  }

  function applyConfig(brb) {
    if (!brb || typeof brb !== 'object') return;

    const accent = sanitizeColor(brb.accentColor);
    const rgb = hexToRgb(accent);
    stageEl.style.setProperty('--accent', accent);
    stageEl.style.setProperty('--accent-rgb', `${rgb.r}, ${rgb.g}, ${rgb.b}`);

    const titleText = String(brb.title || '').trim();
    const subtitleText = String(brb.subtitle || '').trim();
    const titleVisible = Boolean(brb.showTitle) && titleText.length > 0;

    if (titleVisible) {
      titleEl.setAttribute('data-text', titleText);
      if (titleInkEl) titleInkEl.textContent = titleText;
      titleBlockEl.classList.remove('is-hidden');
      if (subtitleText.length > 0) {
        subtitleEl.textContent = subtitleText;
        subtitleEl.classList.remove('is-hidden');
      } else {
        subtitleEl.textContent = '';
        subtitleEl.classList.add('is-hidden');
      }
    } else {
      titleEl.setAttribute('data-text', '');
      if (titleInkEl) titleInkEl.textContent = '';
      subtitleEl.textContent = '';
      subtitleEl.classList.add('is-hidden');
      titleBlockEl.classList.add('is-hidden');
    }

    clearCountdownTimer();
    const countdownVisible = Boolean(brb.countdownEnabled);
    if (countdownVisible) {
      countdownEl.classList.remove('is-hidden');
      activeEndsAt = Number(brb.countdownEndsAt) || 0;
      if (activeEndsAt > 0) {
        lastClockText = '';
        updateClock();
        syncCountdownInterval();
      } else {
        const mins = Math.max(1, Number(brb.countdownMinutes) || 5);
        const txt = formatRemainingMs(mins * 60 * 1000);
        if (txt !== lastClockText) {
          lastClockText = txt;
          countdownEl.textContent = txt;
        }
      }
    } else {
      activeEndsAt = 0;
      countdownEl.classList.add('is-hidden');
    }

    if (titleVisible || countdownVisible) {
      heroEl.classList.remove('is-hidden');
    } else {
      heroEl.classList.add('is-hidden');
    }

    const activeSocials = Array.isArray(brb.socials)
      ? brb.socials.filter((item) => item && String(item.handle || '').trim().length > 0)
      : [];

    socialsEl.replaceChildren();
    if (Boolean(brb.showSocials) && activeSocials.length > 0) {
      for (const item of activeSocials) {
        const li = document.createElement('li');
        li.className = 'brb-social-pill';
        li.appendChild(buildPlatformIcon(item.platform));

        const handleSpan = document.createElement('span');
        handleSpan.className = 'brb-social-handle';
        handleSpan.textContent = String(item.handle).trim();
        li.appendChild(handleSpan);
        socialsEl.appendChild(li);
      }
      socialsEl.classList.remove('is-hidden');
    } else {
      socialsEl.classList.add('is-hidden');
    }
  }

  document.addEventListener('visibilitychange', () => {
    if (!document.hidden && activeEndsAt > 0) {
      updateClock();
    }
    syncCountdownInterval();
  });

  connectOverlaySocket('brb', (msg) => {
    if ((msg.type === 'hello' || msg.type === 'config') && msg.overlays?.brb) {
      if (isPreview && receivedPreviewPost) return;
      applyConfig(msg.overlays.brb);
    }
  });

  window.addEventListener('message', (ev) => {
    if (!isPreview) return;
    if (ev.data?.type === 'kickflip:brb-preview' && ev.data.brb) {
      receivedPreviewPost = true;
      applyConfig(ev.data.brb);
    }
  });

  window.addEventListener('pagehide', clearCountdownTimer);
})();
