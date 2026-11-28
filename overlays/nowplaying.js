(() => {
  const { connectOverlaySocket } = window.KickFlipOverlay;
  const card = document.getElementById('np-card');
  const coverEl = document.getElementById('np-cover');
  const titleEl = document.getElementById('np-title');
  const artistEl = document.getElementById('np-artist');
  const reqEl = document.getElementById('np-requester');

  let lastCoverKey = '';

  coverEl.addEventListener('error', () => {
    coverEl.style.display = 'none';
  });

  function render(np) {
    if (!np || !np.active) {
      card.classList.add('is-hidden');
      card.classList.remove('is-playing');
      lastCoverKey = '';
      coverEl.removeAttribute('src');
      coverEl.style.display = 'none';
      return;
    }
    card.classList.remove('is-hidden');
    card.classList.toggle('is-playing', Boolean(np.isPlaying));
    titleEl.textContent = np.title || '';
    artistEl.textContent = np.artist || '';
    reqEl.textContent = np.requestedBy ? `Pedido por @${np.requestedBy}` : '';
    reqEl.style.display = np.requestedBy ? 'block' : 'none';

    if (np.hasCover && np.coverUrl) {
      const nextKey = `${np.coverUrl}|${np.title || ''}|${np.artist || ''}`;
      if (nextKey !== lastCoverKey) {
        lastCoverKey = nextKey;
        const isLocal = np.coverUrl.includes('/api/music/cover');
        coverEl.src = isLocal
          ? `${np.coverUrl}${np.coverUrl.includes('?') ? '&' : '?'}t=${Date.now()}`
          : np.coverUrl;
      }
      coverEl.style.display = 'block';
    } else {
      lastCoverKey = '';
      coverEl.removeAttribute('src');
      coverEl.style.display = 'none';
    }
  }

  connectOverlaySocket('nowplaying', (msg) => {
    if (msg.type === 'hello' || msg.type === 'nowPlaying') {
      render(msg.nowPlaying);
    }
  });
})();
