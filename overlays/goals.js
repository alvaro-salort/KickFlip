(() => {
  const { params, connectOverlaySocket } = window.KickFlipOverlay;
  const goalKey = params.get('goal') || 'followers';
  const titleEl = document.getElementById('goal-title');
  const numEl = document.getElementById('goal-numbers');
  const fillEl = document.getElementById('goal-fill');
  const wrapEl = document.querySelector('.goal-wrap');

  function render(overlays) {
    const goal = overlays?.goals?.[goalKey];
    if (!goal) return;
    const current = Math.max(0, Number(goal.current) || 0);
    const target = Math.max(1, Number(goal.target) || 100);
    const pct = Math.min(100, (current / target) * 100);
    titleEl.textContent = goal.title || 'Meta';
    numEl.textContent = `${current} / ${target}`;
    fillEl.style.width = `${pct.toFixed(1)}%`;
    const rawColor = String(goal.accentColor || '').trim();
    const safeColor = /^#[0-9a-fA-F]{3,8}$/.test(rawColor) ? rawColor : '#53FC18';
    wrapEl.style.setProperty('--accent', safeColor);
  }

  connectOverlaySocket('goals', (msg) => {
    if (msg.type === 'hello' || msg.type === 'config') {
      render(msg.overlays);
    }
  });
})();
