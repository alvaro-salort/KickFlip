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

    function open() {
      const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
      const url = `${proto}//${window.location.host}/ws?token=${encodeURIComponent(token)}&widget=${encodeURIComponent(widget)}`;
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
        attempt += 1;
        const delay = Math.min(15000, 1000 * Math.pow(1.6, attempt));
        setTimeout(open, delay);
      });
    }

    open();
  }

  window.KickFlipOverlay = {
    params,
    token,
    escapeHtml,
    renderKickMessage,
    connectOverlaySocket
  };
})();
