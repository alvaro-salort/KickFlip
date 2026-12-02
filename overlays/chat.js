(() => {
  const { escapeHtml, renderKickMessage, connectOverlaySocket } = window.KickFlipOverlay;
  const isPreview = new URLSearchParams(window.location.search).get('preview') === '1';
  const list = document.getElementById('chat-list');
  const fadeTimers = new WeakMap();
  let maxMessages = 25;
  let fadeSeconds = 0;

  function sanitizeHex(hex, fallback) {
    const raw = String(hex || '').trim();
    return /^#[0-9a-fA-F]{3,8}$/.test(raw) ? raw : fallback;
  }

  function removeItem(node) {
    if (!node) return;
    const tid = fadeTimers.get(node);
    if (tid) {
      clearTimeout(tid);
      fadeTimers.delete(node);
    }
    node.remove();
  }

  function trimOverflow() {
    while (list.children.length > maxMessages) {
      removeItem(list.firstElementChild);
    }
  }

  function applyConfig(overlays) {
    if (!overlays) return;
    maxMessages = Math.max(5, Number(overlays.chatMaxMessages) || 25);
    fadeSeconds = Math.max(0, Number(overlays.chatFadeSeconds) || 0);
    const size = Math.max(12, Math.min(28, Number(overlays.chatFontSize) || 16));
    document.documentElement.style.setProperty('--chat-size', `${size}px`);
    const theme = ['street', 'minimal', 'compact'].includes(overlays.chatTheme)
      ? overlays.chatTheme
      : 'street';
    list.className = `chat-list theme-${theme}`;
    trimOverflow();
  }

  function addMessage(ev) {
    const li = document.createElement('li');
    li.className = 'chat-item';
    li.dataset.msgId = ev.id || '';
    li.style.setProperty('--user-color', sanitizeHex(ev.user?.color, '#53FC18'));
    const name = escapeHtml(ev.user?.displayName || ev.user?.username || 'Alguien');
    li.innerHTML = `<span class="chat-user">${name}:</span><span class="chat-body">${renderKickMessage(ev.message)}</span>`;
    list.appendChild(li);

    trimOverflow();

    if (fadeSeconds > 0) {
      const tid = setTimeout(() => {
        fadeTimers.delete(li);
        if (li.parentNode) li.remove();
      }, fadeSeconds * 1000);
      fadeTimers.set(li, tid);
    }
  }

  connectOverlaySocket('chat', (msg) => {
    if (window.KickFlipTts?.handle(msg)) return;
    if (msg.type === 'hello' || msg.type === 'config') {
      applyConfig(msg.overlays);
      if (isPreview && msg.type === 'hello' && list.children.length === 0) {
        addMessage({
          id: 'preview-1',
          user: { displayName: 'SkaterDemo', color: '#53FC18' },
          message: '¡Aguante el stream!'
        });
        addMessage({
          id: 'preview-2',
          user: { displayName: 'Lauty99', color: '#00E5FF' },
          message: 'Probando el chat en pantalla en OBS'
        });
      }
      return;
    }
    if (msg.type === 'chat' && msg.event) {
      addMessage(msg.event);
      return;
    }
    if (msg.type === 'deleteMessage' && msg.id) {
      const target = list.querySelector(`[data-msg-id="${CSS.escape(msg.id)}"]`);
      removeItem(target);
    }
  });
})();
