(() => {
  const { params, connectOverlaySocket } = window.KickFlipOverlay;
  const key = params.get('label') || 'latest_follower';
  const captionEl = document.getElementById('label-caption');
  const valueEl = document.getElementById('label-value');

  const captions = {
    latest_follower: 'Último seguidor',
    latest_sub: 'Última sub',
    latest_kicks: 'Últimos Kicks',
    top_kicks: 'Top Kicks',
    viewers: 'Espectadores',
    followers: 'Seguidores',
    now_playing: 'Sonando ahora'
  };

  captionEl.textContent = captions[key] || key;

  function render(labels) {
    if (!labels) return;
    let value = '-';
    if (key === 'latest_follower') value = labels.latestFollower || '-';
    else if (key === 'latest_sub') value = labels.latestSub || '-';
    else if (key === 'latest_kicks') value = labels.latestKicks || '-';
    else if (key === 'top_kicks') {
      value = labels.topKicksUser ? `${labels.topKicksUser} (${labels.topKicksAmount})` : '-';
    } else if (key === 'viewers') value = String(labels.viewers ?? 0);
    else if (key === 'followers') value = String(labels.followers ?? 0);
    else if (key === 'now_playing') value = labels.nowPlaying || '-';
    valueEl.textContent = value;
  }

  connectOverlaySocket('labels', (msg) => {
    if (msg.type === 'hello' || msg.type === 'labels') {
      render(msg.labels);
    }
  });
})();
