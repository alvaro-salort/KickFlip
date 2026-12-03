(() => {
  const params = new URLSearchParams(window.location.search);
  const token = params.get('token') || '';

  function escapeHtml(text) {
    return String(text || '')
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#39;');
  }

  function renderKickMessage(raw) {
    const str = String(raw || '');
    const regex = /\[emote:(\d+):([^\]]+)\]/g;
    let out = '';
    let last = 0;
    let match;
    while ((match = regex.exec(str)) !== null) {
      out += escapeHtml(str.slice(last, match.index));
      const id = match[1];
      const name = escapeHtml(match[2]);
      out += `<img class="kick-emote" src="https://files.kick.com/emotes/${id}/fullsize" alt="${name}" title="${name}" />`;
      last = regex.lastIndex;
    }
    out += escapeHtml(str.slice(last));
    return out;
  }

  function connectOverlaySocket(widget, onMessage) {
    let ws = null;
    let attempt = 0;
    let closed = false;
    let reconnectTimer = null;

    function clearReconnect() {
      if (reconnectTimer !== null) {
        clearTimeout(reconnectTimer);
        reconnectTimer = null;
      }
    }

    function open() {
      if (closed) return;
      clearReconnect();
      const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
      const preview = params.get('preview') === '1' ? '&preview=1' : '';
      const url = `${proto}//${window.location.host}/ws?token=${encodeURIComponent(token)}&widget=${encodeURIComponent(widget)}${preview}`;
      ws = new WebSocket(url);

      ws.addEventListener('open', () => {
        attempt = 0;
      });

      ws.addEventListener('message', (event) => {
        try {
          const payload = JSON.parse(event.data);
          onMessage(payload);
        } catch {
          // Ignore malformed payloads
        }
      });

      ws.addEventListener('close', () => {
        ws = null;
        if (closed) return;
        attempt += 1;
        const maxDelay = attempt > 5 ? 60000 : 15000;
        const base = Math.min(maxDelay, 1000 * Math.pow(1.6, attempt));
        const jitter = base * (0.75 + Math.random() * 0.5);
        reconnectTimer = setTimeout(open, Math.round(jitter));
      });
    }

    function handleOnline() {
      if (!closed && !ws) {
        attempt = 0;
        open();
      }
    }

    function cleanup() {
      closed = true;
      clearReconnect();
      window.removeEventListener('online', handleOnline);
      if (ws) {
        try {
          ws.close();
        } catch {
          // ignore
        }
        ws = null;
      }
    }

    window.addEventListener('online', handleOnline);
    window.addEventListener('pagehide', cleanup);

    open();
    return cleanup;
  }

  window.KickFlipOverlay = {
    params,
    token,
    escapeHtml,
    renderKickMessage,
    connectOverlaySocket
  };
})();
