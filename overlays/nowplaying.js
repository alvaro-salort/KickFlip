(() => {
  const { connectOverlaySocket } = window.KickFlipOverlay;
  const card = document.getElementById('np-card');
  const coverEl = document.getElementById('np-cover');
  const titleEl = document.getElementById('np-title');
  const artistEl = document.getElementById('np-artist');
  const reqEl = document.getElementById('np-requester');

  function render(np) {
    if (!np || !np.active) {
      card.classList.add('is-hidden');
      card.classList.remove('is-playing');
      return;
    }
    card.classList.remove('is-hidden');
    card.classList.toggle('is-playing', Boolean(np.isPlaying));
    titleEl.textContent = np.title || '';
    artistEl.textContent = np.artist || '';
    reqEl.textContent = np.requestedBy ? `Pedido por @${np.requestedBy}` : '';
    reqEl.style.display = np.requestedBy ? 'block' : 'none';

    if (np.hasCover && np.coverUrl) {
      coverEl.src = `${np.coverUrl}${np.coverUrl.includes('?') ? '&' : '?'}t=${Date.now()}`;
      coverEl.style.display = 'block';
    } else {
      coverEl.style.display = 'none';
    }
  }

  connectOverlaySocket('nowplaying', (msg) => {
    if (msg.type === 'hello' || msg.type === 'nowPlaying') {
      render(msg.nowPlaying);
    }
  });
})();
