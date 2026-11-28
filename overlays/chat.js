(() => {
  const { escapeHtml, renderKickMessage, connectOverlaySocket } = window.KickFlipOverlay;
  const isPreview = new URLSearchParams(window.location.search).get('preview') === '1';
  const list = document.getElementById('chat-list');
  let maxMessages = 25;
  let fadeSeconds = 0;

  function applyConfig(overlays) {
    if (!overlays) return;
    maxMessages = Math.max(5, Number(overlays.chatMaxMessages) || 25);
    fadeSeconds = Math.max(0, Number(overlays.chatFadeSeconds) || 0);
    const size = Math.max(12, Math.min(28, Number(overlays.chatFontSize) || 16));
    document.documentElement.style.setProperty('--chat-size', `${size}px`);
    list.className = `chat-list theme-${overlays.chatTheme || 'street'}`;
  }

  function addMessage(ev) {
    const li = document.createElement('li');
    li.className = 'chat-item';
    li.dataset.msgId = ev.id || '';
    li.style.setProperty('--user-color', ev.user?.color || '#53FC18');
    const name = escapeHtml(ev.user?.displayName || ev.user?.username || 'Alguien');
    li.innerHTML = `<span class="chat-user">${name}:</span><span class="chat-body">${renderKickMessage(ev.message)}</span>`;
    list.appendChild(li);

    while (list.children.length > maxMessages) {
      list.removeChild(list.firstElementChild);
    }

    if (fadeSeconds > 0) {
      setTimeout(() => {
        if (li.parentNode) li.remove();
      }, fadeSeconds * 1000);
    }
  }

  connectOverlaySocket('chat', (msg) => {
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
      if (target) target.remove();
    }
  });
})();
