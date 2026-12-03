(() => {
  const { params, token, connectOverlaySocket } = window.KickFlipOverlay;
  const preview = params.get('preview') === '1';
  const alertsFrame = document.getElementById('scene-alerts');
  const chatWrap = document.getElementById('scene-chat');
  const chatFrame = document.getElementById('scene-chat-frame');

  function overlayUrl(path) {
    return `${path}?token=${encodeURIComponent(token)}${preview ? '&preview=1' : ''}`;
  }

  // scene=1 le dice a /alerts que respete la alineación de la escena; suelto
  // sigue centrado como siempre.
  alertsFrame.src = `${overlayUrl('/alerts')}&scene=1`;
  chatFrame.src = overlayUrl('/chat');

  function applyScene(overlays) {
    const scene = overlays?.scene || {};
    alertsFrame.style.display = scene.showAlerts === false ? 'none' : 'block';
    chatWrap.style.display = scene.showChat === false ? 'none' : 'block';
    const pos = scene.chatPosition || 'bottom-left';
    chatWrap.dataset.pos = ['bottom-left', 'bottom-right', 'top-left', 'top-right'].includes(pos)
      ? pos
      : 'bottom-left';
  }

  connectOverlaySocket('scene', (msg) => {
    if (msg.type === 'hello' || msg.type === 'config') {
      applyScene(msg.overlays);
    }
  });
})();
