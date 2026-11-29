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
  let toastTimer: ReturnType<typeof setTimeout> | null = null;
  let activeAudio: HTMLAudioElement | null = null;
  let activeAudioCleanup: (() => void) | null = null;
  let localTtsQueue: TtsPlayPayload[] = [];
  let localTtsPlaying = false;
  let localTtsWatchdog: ReturnType<typeof setTimeout> | null = null;
  let ytIframeEl = $state<HTMLIFrameElement | null>(null);
  let lastYtEndedKey = '';
  let disposed = false;
  const unsubs: Array<() => void> = [];

  const activeYtVideoId = $derived(
    music?.currentRequest && music.requestPlaying ? music.currentRequest.videoId : ''
  );
  const ytOrigin = $derived(
    typeof window !== 'undefined' && window.location?.origin ? window.location.origin : ''
  );

  function postYtCommand(func: string, args: unknown[] = []): void {
    ytIframeEl?.contentWindow?.postMessage(
      JSON.stringify({ event: 'command', func, args }),
      'https://www.youtube.com'
    );
  }

  function handleYtLoad(): void {
    ytIframeEl?.contentWindow?.postMessage(
      JSON.stringify({ event: 'listening', id: 1 }),
      'https://www.youtube.com'
    );
    const vol = Math.max(0, Math.min(100, config?.music.volume ?? 65));
    postYtCommand('setVolume', [vol]);
  }

  function handleYtMessage(ev: MessageEvent): void {
    if (ev.origin !== 'https://www.youtube.com' || typeof ev.data !== 'string') return;
    let payload: { event?: string; info?: { playerState?: number } };
    try {
      payload = JSON.parse(ev.data);
    } catch {
      return;
    }
    if (payload.event === 'onReady') {
      const vol = Math.max(0, Math.min(100, config?.music.volume ?? 65));
      postYtCommand('setVolume', [vol]);
      return;
    }
    if (payload.event === 'infoDelivery' && payload.info?.playerState === 0) {
      const trackKey = `${music?.currentRequest?.id ?? ''}:${activeYtVideoId}`;
      if (!trackKey || lastYtEndedKey === trackKey) return;
      lastYtEndedKey = trackKey;
      api
        .skipMusicTrack()
        .then((nextMusic) => {
          music = nextMusic;
        })
        .catch(() => {});
    }
  }

  $effect(() => {
    const vol = config?.music.volume;
    if (vol != null && activeYtVideoId) {
      postYtCommand('setVolume', [Math.max(0, Math.min(100, vol))]);
    }
  });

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
    if (toastTimer) clearTimeout(toastTimer);
    toastMessage = msg;
    toastTimer = setTimeout(() => {
      toastMessage = '';
      toastTimer = null;
    }, 2400);
  }

  async function saveConfig(next: AppConfig): Promise<boolean> {
    try {
      const saved = await api.saveConfig(next);
      config = saved;
      notify('Configuración guardada');
      return true;
    } catch (err) {
      notify(String(err));
      return false;
    }
  }

  async function handleConnectToggle(): Promise<void> {
    if (!status) return;
    if (status.state === 'connected' || status.state === 'connecting' || status.state === 'reconnecting') {
      try {
        status = await api.disconnectKick();
      } catch (err) {
        notify(String(err));
      }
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
      if (status.channelSlug) {
        channelInput = status.channelSlug;
      }
    } catch (err) {
      notify(String(err));
    } finally {
      connecting = false;
    }
  }

  async function toggleMuteTts(): Promise<void> {
    const wantMuted = !ttsStatus.muted;
    if (wantMuted) {
      clearLocalTts();
    }
    try {
      ttsStatus = await api.setTtsMuted(wantMuted);
    } catch (err) {
      notify(String(err));
    }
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
    if ((q.length >= 3 && 'ajustes configuracion sesion backup'.includes(q)) || q.includes('ajuste')) {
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

  function releaseLocalAudio(): void {
    if (localTtsWatchdog) {
      clearTimeout(localTtsWatchdog);
      localTtsWatchdog = null;
    }
    if (activeAudioCleanup) {
      activeAudioCleanup();
      activeAudioCleanup = null;
    }
    if (activeAudio) {
      try {
        activeAudio.pause();
        activeAudio.removeAttribute('src');
        activeAudio.load();
      } catch {
        // Elemento ya liberado
      }
      activeAudio = null;
    }
    if (typeof window !== 'undefined' && 'speechSynthesis' in window) {
      window.speechSynthesis.cancel();
    }
  }

  function clearLocalTts(): void {
    localTtsQueue = [];
    localTtsPlaying = false;
    releaseLocalAudio();
    emitLocalTtsDone();
  }

  function finishLocalTtsStep(): void {
    releaseLocalAudio();
    localTtsPlaying = false;
    if (localTtsQueue.length > 0 && !ttsStatus.muted) {
      pumpLocalTts();
    } else {
      emitLocalTtsDone();
    }
  }

  function pumpLocalTts(): void {
    if (localTtsPlaying || ttsStatus.muted) return;
    const payload = localTtsQueue.shift();
    if (!payload) {
      emitLocalTtsDone();
      return;
    }
    localTtsPlaying = true;
    localTtsWatchdog = setTimeout(finishLocalTtsStep, 20000);

    if (!payload.useWebSpeech && payload.audioUrl) {
      const audio = new Audio(payload.audioUrl);
      audio.volume = Math.max(0, Math.min(1, payload.volume));
      let settled = false;
      const done = (): void => {
        if (settled) return;
        settled = true;
        finishLocalTtsStep();
      };
      audio.addEventListener('ended', done);
      audio.addEventListener('error', done);
      activeAudio = audio;
      activeAudioCleanup = () => {
        settled = true;
        audio.removeEventListener('ended', done);
        audio.removeEventListener('error', done);
      };
      audio.play().catch(done);
      return;
    }

    if ('speechSynthesis' in window) {
      const utter = new SpeechSynthesisUtterance(payload.text);
      utter.lang = 'es-ES';
      utter.rate = payload.speed || 1;
      utter.volume = Math.max(0, Math.min(1, payload.volume));
      let settled = false;
      const done = (): void => {
        if (settled) return;
        settled = true;
        utter.onend = null;
        utter.onerror = null;
        finishLocalTtsStep();
      };
      utter.onend = done;
      utter.onerror = done;
      window.speechSynthesis.speak(utter);
      return;
    }

    finishLocalTtsStep();
  }

  function playLocalTts(payload: TtsPlayPayload): void {
    if (payload.target === 'overlayOnly' || ttsStatus.muted) {
      if (!localTtsPlaying) emitLocalTtsDone();
      return;
    }
    if (localTtsQueue.length >= 25) {
      localTtsQueue = localTtsQueue.slice(-24);
    }
    localTtsQueue.push(payload);
    pumpLocalTts();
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
    window.addEventListener('message', handleYtMessage);
    try {
      const initial = await api.getBootState();
      if (disposed) return;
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

      const subs = await Promise.all([
        subscribe('kickflip:status', (payload) => {
          status = payload as KickStatusSnapshot;
        }),
        subscribe('kickflip:config', (payload) => {
          config = payload as AppConfig;
        }),
        subscribe('kickflip:event', (payload) => {
          const ev = payload as KickEvent;
          if (ev.kind === 'messageDeleted') {
            events = events.filter((item) => item.id !== ev.targetId);
            return;
          }
          if (events.some((item) => item.id === ev.id)) return;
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
        subscribe('kickflip:tts-status', (payload) => {
          const next = payload as TtsStatus;
          ttsStatus = next;
          if (next.muted) {
            clearLocalTts();
          }
        }),
        subscribe('kickflip:tts-play', (payload) => {
          playLocalTts(payload as TtsPlayPayload);
        }),
        subscribe('kickflip:tts-skip', () => {
          clearLocalTts();
        }),
        subscribe('kickflip:tts-error', (payload) => {
          const msg = (payload as { message?: string })?.message;
          notify(msg ? `TTS: ${msg}` : 'TTS: no se pudo generar la voz');
        }),
        subscribe('kickflip:music', (payload) => {
          music = payload as MusicSnapshot;
        }),
        subscribe('kickflip:automod', (payload) => {
          modLogs = payload as ModLogEntry[];
        }),
        subscribe('kickflip:update-available', (payload) => {
          pendingUpdate = payload as UpdateAvailableEvent;
        })
      ]);

      if (disposed) {
        for (const off of subs) off();
      } else {
        unsubs.push(...subs);
      }
    } catch (err) {
      notify(String(err));
    }
  });

  onDestroy(() => {
    disposed = true;
    if (toastTimer) clearTimeout(toastTimer);
    clearLocalTts();
    window.removeEventListener('keydown', handleGlobalKeydown);
    window.removeEventListener('message', handleYtMessage);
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

        {#if status?.state === 'error' && status.errorMessage}
          <p class="channel-error">{status.errorMessage}</p>
        {/if}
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
      {#if pendingUpdate}
        <button
          type="button"
          class="update-tray-btn"
          disabled={installingUpdate}
          aria-label={`Descargar actualización (v${pendingUpdate.version})`}
          data-tooltip={installingUpdate
            ? 'Descargando actualización...'
            : `Nueva actualización disponible · v${pendingUpdate.version}`}
          onclick={async () => {
            if (installingUpdate) return;
            installingUpdate = true;
            try {
              await api.installUpdate();
            } catch (err) {
              notify(String(err));
              installingUpdate = false;
            }
          }}
        >
          <span class="update-tray-icon">
            <NavIcon name="download" size={18} />
            <span class="update-dot" aria-hidden="true"></span>
          </span>
        </button>
      {/if}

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
          onUpdateAvailable={(u) => (pendingUpdate = u)}
          onConfigImported={(c) => {
            config = c;
            channelInput = c.channelSlug;
          }}
          onNotify={notify}
        />
      {/if}
    </main>
  </div>

  {#if activeYtVideoId}
    <iframe
      bind:this={ytIframeEl}
      class="yt-bg-player"
      title="Reproductor Song Request"
      src={`https://www.youtube.com/embed/${activeYtVideoId}?autoplay=1&enablejsapi=1&origin=${encodeURIComponent(ytOrigin)}`}
      allow="autoplay; encrypted-media"
      onload={handleYtLoad}
    ></iframe>
  {/if}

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

  .channel-error {
    margin: 0;
    font-size: 0.72rem;
    line-height: 1.3;
    color: var(--accent-danger);
    word-break: break-word;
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

  .update-tray-btn {
    position: relative;
    width: 38px;
    height: 36px;
    padding: 0;
    border-radius: var(--radius-md);
    border: 1px solid rgba(83, 252, 24, 0.35);
    background-color: rgba(83, 252, 24, 0.1);
    color: var(--kick-neon);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background-color var(--dur-fast) var(--ease-state),
      border-color var(--dur-fast) var(--ease-state);
  }

  .update-tray-btn:hover:not(:disabled),
  .update-tray-btn:focus-visible:not(:disabled) {
    background-color: rgba(83, 252, 24, 0.18);
    border-color: var(--kick-neon);
  }

  .update-tray-btn:disabled {
    opacity: 0.6;
    cursor: wait;
  }

  .update-tray-icon {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .update-dot {
    position: absolute;
    top: -3px;
    right: -4px;
    width: 8px;
    height: 8px;
    border-radius: 999px;
    background-color: var(--kick-neon);
    box-shadow: 0 0 0 2px var(--bg-sidebar);
  }

  .update-tray-btn::after {
    content: attr(data-tooltip);
    position: absolute;
    left: 0;
    bottom: calc(100% + 8px);
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    background-color: #111b0d;
    border: 1px solid rgba(83, 252, 24, 0.38);
    color: var(--text-primary);
    font-size: 0.75rem;
    font-weight: 600;
    white-space: nowrap;
    pointer-events: none;
    opacity: 0;
    transform: translateY(4px);
    transition: opacity 0.14s ease, transform 0.14s ease;
    z-index: 60;
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.45);
  }

  .update-tray-btn:hover::after,
  .update-tray-btn:focus-visible::after {
    opacity: 1;
    transform: translateY(0);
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
    background-color: var(--bg-asphalt);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex-shrink: 0;
  }

  .yt-bg-player {
    position: fixed;
    width: 1px;
    height: 1px;
    bottom: 0;
    right: 0;
    opacity: 0;
    pointer-events: none;
    border: 0;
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
