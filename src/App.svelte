<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import NavIcon, { type IconName } from './components/NavIcon.svelte';
  import { api, subscribe } from './lib/api';
  import { t } from './lib/i18n';
  import logoUrl from './assets/logo.png';
  import bannerUrl from './assets/banner.png';
  import type {
    AppBootPayload,
    AppConfig,
    KickEvent,
    KickStatusSnapshot,
    LabelSnapshot,
    ModLogEntry,
    MusicSnapshot,
    TtsPlayPayload,
    TtsStatus,
    UpdateAvailableEvent
  } from './lib/types';

  import HomeView from './views/HomeView.svelte';
  import LiveView from './views/LiveView.svelte';
  import AlertsView from './views/AlertsView.svelte';
  import TtsView from './views/TtsView.svelte';
  import ChatbotView from './views/ChatbotView.svelte';
  import AutomodView from './views/AutomodView.svelte';
  import OverlaysView from './views/OverlaysView.svelte';
  import MusicView from './views/MusicView.svelte';
  import SettingsView from './views/SettingsView.svelte';

  type TabId =
    | 'home'
    | 'live'
    | 'alerts'
    | 'tts'
    | 'chatbot'
    | 'automod'
    | 'overlays'
    | 'music'
    | 'settings';

  let activeTab = $state<TabId>('home');
  let boot = $state<AppBootPayload | null>(null);
  let config = $state<AppConfig | null>(null);
  let status = $state<KickStatusSnapshot | null>(null);
  let events = $state<KickEvent[]>([]);
  let ttsStatus = $state<TtsStatus>({ muted: false, queue: [] });
  let music = $state<MusicSnapshot | null>(null);
  let modLogs = $state<ModLogEntry[]>([]);
  let labels = $state<LabelSnapshot>({
    latestFollower: '',
    latestSub: '',
    latestKicks: '',
    topKicksUser: '',
    topKicksAmount: 0,
    viewers: 0,
    followers: 0,
    subsSession: 0,
    kicksSession: 0,
    uptimeText: '0m',
    nowPlaying: ''
  });
  let overlayBaseUrl = $state('http://127.0.0.1:3877');
  let channelInput = $state('');
  let searchQuery = $state('');
  let searchInputEl = $state<HTMLInputElement | null>(null);
  let connecting = $state(false);
  let toastMessage = $state('');
  let pendingUpdate = $state<UpdateAvailableEvent | null>(null);
  let installingUpdate = $state(false);
  let activeAudio: HTMLAudioElement | null = null;
  const unsubs: Array<() => void> = [];

  const navItems: Array<{ id: TabId; label: string; icon: IconName; keywords: string }> = [
    { id: 'home', label: t('nav.home'), icon: 'home', keywords: 'inicio resumen panel home' },
    { id: 'live', label: t('nav.live'), icon: 'radio', keywords: 'en vivo chat eventos feed' },
    { id: 'alerts', label: t('nav.alerts'), icon: 'bell', keywords: 'alertas sonidos follow sub kicks' },
    { id: 'tts', label: t('nav.tts'), icon: 'volume2', keywords: 'tts voz fish audio edge neural' },
    { id: 'chatbot', label: t('nav.chatbot'), icon: 'bot', keywords: 'chatbot comandos timers variables' },
    { id: 'automod', label: t('nav.automod'), icon: 'shield', keywords: 'automod moderacion links spam palabras' },
    { id: 'overlays', label: t('nav.overlays'), icon: 'layers', keywords: 'obs overlays widgets metas labels' },
    { id: 'music', label: t('nav.music'), icon: 'music', keywords: 'musica smtc spotify song request sr' }
  ];

  function notify(msg: string): void {
    toastMessage = msg;
    setTimeout(() => {
      if (toastMessage === msg) toastMessage = '';
    }, 2400);
  }

  async function saveConfig(next: AppConfig): Promise<void> {
    try {
      const saved = await api.saveConfig(next);
      config = saved;
      notify('Configuración guardada');
    } catch (err) {
      notify(String(err));
    }
  }

  async function handleConnectToggle(): Promise<void> {
    if (!status) return;
    if (status.state === 'connected' || status.state === 'connecting' || status.state === 'reconnecting') {
      status = await api.disconnectKick();
      return;
    }
    const slug = channelInput.trim();
    if (!slug) {
      notify('Escribí el nombre de tu canal de Kick.');
      return;
    }
    connecting = true;
    try {
      status = await api.connectKick(slug);
    } catch (err) {
      notify(String(err));
    } finally {
      connecting = false;
    }
  }

  async function toggleMuteTts(): Promise<void> {
    ttsStatus = await api.setTtsMuted(!ttsStatus.muted);
  }

  async function togglePauseAlerts(): Promise<void> {
    if (!config) return;
    const snap = $state.snapshot(config);
    await saveConfig({
      ...snap,
      overlays: {
        ...snap.overlays,
        alertsPaused: !snap.overlays.alertsPaused
      }
    });
  }

  function handleSearchSubmit(e: Event): void {
    e.preventDefault();
    const q = searchQuery.trim().toLowerCase();
    if (!q) return;
    if ('ajustes configuracion sesion backup'.includes(q) || q.includes('ajuste')) {
      activeTab = 'settings';
      searchQuery = '';
      return;
    }
    const found = navItems.find(
      (item) => item.label.toLowerCase().includes(q) || item.keywords.includes(q)
    );
    if (found) {
      activeTab = found.id;
      searchQuery = '';
    }
  }

  function handleGlobalKeydown(e: KeyboardEvent): void {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      searchInputEl?.focus();
    }
  }

  function emitLocalTtsDone(): void {
    window.dispatchEvent(new CustomEvent('kickflip:local-tts-done'));
  }

  function playLocalTts(payload: TtsPlayPayload): void {
    if (payload.target === 'overlayOnly') {
      emitLocalTtsDone();
      return;
    }
    if (activeAudio) {
      activeAudio.pause();
      activeAudio = null;
    }
    if (!payload.useWebSpeech && payload.audioUrl) {
      const audio = new Audio(payload.audioUrl);
      audio.volume = Math.max(0, Math.min(1, payload.volume));
      activeAudio = audio;
      audio.addEventListener('ended', emitLocalTtsDone, { once: true });
      audio.addEventListener('error', emitLocalTtsDone, { once: true });
      audio.play().catch(emitLocalTtsDone);
      return;
    }
    if ('speechSynthesis' in window) {
      const utter = new SpeechSynthesisUtterance(payload.text);
      utter.lang = 'es-ES';
      utter.rate = payload.speed || 1;
      utter.volume = Math.max(0, Math.min(1, payload.volume));
      utter.onend = emitLocalTtsDone;
      utter.onerror = emitLocalTtsDone;
      window.speechSynthesis.speak(utter);
      return;
    }
    emitLocalTtsDone();
  }

  function statusLabel(state?: KickStatusSnapshot['state']): string {
    switch (state) {
      case 'connected':
        return t('topbar.connected');
      case 'connecting':
        return t('topbar.connecting');
      case 'reconnecting':
        return t('topbar.reconnecting');
      case 'error':
        return t('topbar.error');
      default:
        return t('topbar.disconnected');
    }
  }

  onMount(async () => {
    window.addEventListener('keydown', handleGlobalKeydown);
    const initial = await api.getBootState();
    boot = initial;
    config = initial.config;
    status = initial.status;
    channelInput = initial.config.channelSlug;
    events = initial.recentEvents;
    ttsStatus = initial.ttsStatus;
    music = initial.music;
    modLogs = initial.modLogs;
    labels = initial.labels;
    overlayBaseUrl = initial.overlayBaseUrl;

    unsubs.push(
      await subscribe('kickflip:status', (payload) => {
        status = payload as KickStatusSnapshot;
      }),
      await subscribe('kickflip:event', (payload) => {
        const ev = payload as KickEvent;
        events = [ev, ...events].slice(0, 200);
        if (ev.test) return;
        if (ev.kind === 'follow') {
          labels = { ...labels, followers: ev.amount || labels.followers + 1, latestFollower: ev.user.displayName };
        } else if (ev.kind === 'sub') {
          labels = { ...labels, subsSession: labels.subsSession + 1, latestSub: ev.user.displayName };
        } else if (ev.kind === 'giftSub') {
          labels = { ...labels, subsSession: labels.subsSession + Math.max(1, ev.amount) };
        } else if (ev.kind === 'kicks') {
          labels = { ...labels, kicksSession: labels.kicksSession + ev.amount };
        }
      }),
      await subscribe('kickflip:tts-status', (payload) => {
        ttsStatus = payload as TtsStatus;
      }),
      await subscribe('kickflip:tts-play', (payload) => {
        playLocalTts(payload as TtsPlayPayload);
      }),
      await subscribe('kickflip:tts-skip', () => {
        if (activeAudio) {
          activeAudio.pause();
          activeAudio = null;
        }
        if ('speechSynthesis' in window) window.speechSynthesis.cancel();
        emitLocalTtsDone();
      }),
      await subscribe('kickflip:music', (payload) => {
        music = payload as MusicSnapshot;
      }),
      await subscribe('kickflip:automod', (payload) => {
        modLogs = payload as ModLogEntry[];
      }),
      await subscribe('kickflip:update-available', (payload) => {
        pendingUpdate = payload as UpdateAvailableEvent;
      })
    );
  });

  onDestroy(() => {
    window.removeEventListener('keydown', handleGlobalKeydown);
    for (const off of unsubs) off();
  });
</script>

<div class="shell">
  <!-- Fixed Left Sidebar (240px, #081005) -->
  <aside class="sidebar">
    <div class="sidebar-top">
      <div class="brand">
        <img class="brand-logo" src={logoUrl} alt="KickFlip" />
        <span class="brand-word">KickFlip</span>
      </div>

      <!-- Channel Switcher & Connection Form -->
      <form
        class="channel-card"
        onsubmit={(e) => {
          e.preventDefault();
          handleConnectToggle();
        }}
      >
        <div class="channel-top">
          <div class="channel-avatar">
            {(status?.channelSlug || channelInput || 'KF').slice(0, 2).toUpperCase()}
          </div>
          <div class="channel-status">
            <span class="channel-name">
              {status?.channelSlug || 'Sin canal'}
            </span>
            <span class="channel-state-line">
              <span
                class="state-dot"
                class:is-on={status?.state === 'connected'}
                class:is-warn={status?.state === 'connecting' || status?.state === 'reconnecting'}
                class:is-err={status?.state === 'error'}
              ></span>
              <span class="muted">
                {statusLabel(status?.state)}
                {#if status?.isLive} · {status.viewers}{/if}
              </span>
            </span>
          </div>
        </div>

        <div class="channel-input-row">
          <input
            class="input channel-input"
            type="text"
            bind:value={channelInput}
            placeholder={t('topbar.channelPlaceholder')}
            aria-label="Canal de Kick"
          />
          <button type="submit" class="btn btn-primary connect-btn" disabled={connecting}>
            {status?.state === 'connected' || status?.state === 'connecting' || status?.state === 'reconnecting'
              ? t('topbar.disconnect')
              : t('topbar.connect')}
          </button>
        </div>
      </form>

      <nav class="nav-list" aria-label="Navegación principal">
        {#each navItems as item}
          <button
            type="button"
            class="nav-item"
            class:is-active={activeTab === item.id}
            onclick={() => (activeTab = item.id)}
          >
            <span class="nav-icon"><NavIcon name={item.icon} size={18} /></span>
            <span>{item.label}</span>
          </button>
        {/each}
      </nav>
    </div>

    <div class="sidebar-footer">
      <button
        type="button"
        class="nav-item"
        class:is-active={activeTab === 'settings'}
        onclick={() => (activeTab = 'settings')}
      >
        <span class="nav-icon"><NavIcon name="settings" size={18} /></span>
        <span>{t('nav.settings')}</span>
      </button>
    </div>
  </aside>

  <!-- Main Workspace with Atmospheric Graffiti Banner -->
  <div class="main-pane">
    <div class="banner-backdrop" aria-hidden="true">
      <img class="banner-img" src={bannerUrl} alt="" />
      <div class="banner-fade"></div>
    </div>

    <header class="topbar">
      <form class="search-wrap" onsubmit={handleSearchSubmit}>
        <span class="search-icon"><NavIcon name="search" size={16} /></span>
        <input
          bind:this={searchInputEl}
          class="input search-input"
          type="search"
          bind:value={searchQuery}
          placeholder={t('topbar.searchPlaceholder')}
          aria-label={t('topbar.searchPlaceholder')}
        />
        <span class="mono kbd-chip">Ctrl K</span>
      </form>

      <div class="topbar-actions">
        {#if pendingUpdate}
          <button
            type="button"
            class="btn btn-primary"
            disabled={installingUpdate}
            onclick={async () => {
              installingUpdate = true;
              notify(`Descargando KickFlip ${pendingUpdate?.version ?? ''}...`);
              try {
                await api.installUpdate();
              } catch (err) {
                installingUpdate = false;
                notify(String(err));
              }
            }}
          >
            {installingUpdate ? 'Actualizando...' : `Actualizar a v${pendingUpdate.version}`}
          </button>
        {/if}

        <button
          type="button"
          class="btn btn-secondary"
          onclick={toggleMuteTts}
          aria-pressed={ttsStatus.muted}
        >
          <NavIcon name={ttsStatus.muted ? 'volumeX' : 'volume2'} size={16} />
          <span>{ttsStatus.muted ? 'TTS silenciado' : 'TTS activo'}</span>
        </button>

        <button
          type="button"
          class="btn btn-secondary"
          onclick={togglePauseAlerts}
          aria-pressed={config?.overlays.alertsPaused ?? false}
        >
          <NavIcon name={config?.overlays.alertsPaused ? 'play' : 'pause'} size={16} />
          <span>{config?.overlays.alertsPaused ? 'Alertas pausadas' : 'Alertas activas'}</span>
        </button>
      </div>
    </header>

    <main class="content">
      {#if !config || !status || !boot}
        <div class="panel">Cargando KickFlip...</div>
      {:else if activeTab === 'home'}
        <HomeView
          {config}
          {status}
          {labels}
          {music}
          {overlayBaseUrl}
          onNavigate={(tab) => (activeTab = tab)}
          onNotify={notify}
        />
      {:else if activeTab === 'live'}
        <LiveView {events} {status} onNotify={notify} />
      {:else if activeTab === 'alerts'}
        <AlertsView {config} onSave={saveConfig} onNotify={notify} />
      {:else if activeTab === 'tts'}
        <TtsView {config} {ttsStatus} onSave={saveConfig} onNotify={notify} />
      {:else if activeTab === 'chatbot'}
        <ChatbotView {config} onSave={saveConfig} onNotify={notify} />
      {:else if activeTab === 'automod'}
        <AutomodView {config} {modLogs} onSave={saveConfig} />
      {:else if activeTab === 'overlays'}
        <OverlaysView {config} {overlayBaseUrl} onSave={saveConfig} onNotify={notify} />
      {:else if activeTab === 'music'}
        <MusicView {config} {music} onSave={saveConfig} onUpdateMusic={(m) => (music = m)} onNotify={notify} />
      {:else if activeTab === 'settings'}
        <SettingsView
          {config}
          {status}
          onSave={saveConfig}
          onUpdateStatus={(s) => (status = s)}
          onNotify={notify}
        />
      {/if}
    </main>
  </div>

  {#if toastMessage}
    <div class="toast" role="status" aria-live="polite">
      <NavIcon name="check" size={16} />
      <span>{toastMessage}</span>
    </div>
  {/if}
</div>

<style>
  .shell {
    display: flex;
    height: 100vh;
    overflow: hidden;
  }

  .sidebar {
    width: 248px;
    background-color: var(--bg-lowest);
    border-right: 1px solid var(--border-subtle);
    padding: 16px 12px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 16px;
    flex-shrink: 0;
    overflow-y: auto;
  }

  .sidebar-top {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 4px;
  }

  .brand-logo {
    width: 34px;
    height: 34px;
    object-fit: contain;
    flex-shrink: 0;
  }

  .brand-word {
    font-family: var(--font-display);
    font-size: 1.2rem;
    font-weight: 800;
    letter-spacing: -0.03em;
    color: var(--text-primary);
  }

  .channel-card {
    background-color: var(--bg-surface-low);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .channel-top {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .channel-avatar {
    width: 32px;
    height: 32px;
    border-radius: var(--radius-pill);
    background-color: var(--bg-elevated);
    border: 1px solid var(--border-subtle);
    color: var(--kick-neon);
    font-size: 0.75rem;
    font-weight: 700;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .channel-status {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .channel-name {
    font-size: var(--text-sm);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .channel-state-line {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .state-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background-color: var(--text-muted);
    flex-shrink: 0;
  }

  .state-dot.is-on {
    background-color: var(--kick-neon);
  }

  .state-dot.is-warn {
    background-color: var(--accent-warn);
  }

  .state-dot.is-err {
    background-color: var(--accent-danger);
  }

  .channel-input-row {
    display: flex;
    gap: 6px;
  }

  .channel-input {
    padding: 6px 8px;
    font-size: var(--text-sm);
  }

  .connect-btn {
    min-height: 32px;
    padding: 0 10px;
    flex-shrink: 0;
  }

  .nav-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .nav-item {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 9px 12px;
    border-radius: var(--radius-md);
    border: 1px solid transparent;
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--text-secondary);
    text-align: left;
    transition:
      background-color var(--dur-fast) var(--ease-state),
      color var(--dur-fast) var(--ease-state);
  }

  .nav-item:hover {
    background-color: var(--bg-surface-low);
    color: var(--text-primary);
  }

  .nav-item.is-active {
    background-color: var(--bg-elevated);
    border-color: var(--border-subtle);
    color: var(--text-primary);
  }

  .nav-item.is-active .nav-icon {
    color: var(--kick-neon);
  }

  .nav-icon {
    display: inline-flex;
    flex-shrink: 0;
  }

  .sidebar-footer {
    border-top: 1px solid var(--border-subtle);
    padding-top: 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .main-pane {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background-color: var(--bg-asphalt);
  }

  .banner-backdrop {
    pointer-events: none;
    user-select: none;
    position: absolute;
    top: 64px;
    left: 0;
    right: 0;
    height: 280px;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    z-index: 0;
  }

  .banner-img {
    width: 100%;
    max-width: 780px;
    object-fit: contain;
    opacity: 0.26;
    transform: rotate(-2deg);
  }

  .banner-fade {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      to bottom,
      rgba(13, 22, 9, 0.18),
      rgba(13, 22, 9, 0.74) 68%,
      var(--bg-asphalt) 100%
    );
  }

  .topbar {
    position: relative;
    z-index: 10;
    height: 64px;
    padding: 0 28px;
    border-bottom: 1px solid var(--border-subtle);
    background-color: rgba(13, 22, 9, 0.8);
    backdrop-filter: blur(8px);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex-shrink: 0;
  }

  .search-wrap {
    position: relative;
    flex: 1;
    max-width: 420px;
    display: flex;
    align-items: center;
  }

  .search-icon {
    position: absolute;
    left: 11px;
    color: var(--text-secondary);
    display: inline-flex;
    pointer-events: none;
  }

  .search-input {
    padding: 7px 66px 7px 34px;
    font-size: var(--text-sm);
  }

  .kbd-chip {
    position: absolute;
    right: 8px;
    padding: 2px 7px;
    border-radius: var(--radius-sm);
    background-color: var(--bg-elevated);
    border: 1px solid var(--border-subtle);
    font-size: 0.75rem;
    color: var(--text-secondary);
    pointer-events: none;
  }

  .topbar-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .content {
    position: relative;
    z-index: 10;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 20px 28px;
  }

  .toast {
    position: fixed;
    right: 24px;
    bottom: 24px;
    z-index: 50;
    padding: 10px 16px;
    border-radius: var(--radius-md);
    background-color: var(--kick-neon);
    color: var(--kick-on-container);
    font-size: var(--text-sm);
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
</style>
