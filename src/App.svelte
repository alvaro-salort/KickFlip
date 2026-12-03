<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import NavIcon, { type IconName } from './components/NavIcon.svelte';
  import GuideDrawer from './components/GuideDrawer.svelte';
  import { api, subscribe } from './lib/api';
  import { clearLocalTts, playLocalTts, setLocalTtsMuted } from './lib/ttsPlayer';
  import { guide } from './lib/guide.svelte';
  import { kickLogin, startKickLogin } from './lib/kickLogin.svelte';
  import { t } from './lib/i18n';
  import logoUrl from './assets/logo.png';
  import bannerUrl from './assets/banner.png';
  import type {
    AppBootPayload,
    AppConfig,
    KickEvent,
    KickStatusSnapshot,
    LabelSnapshot,
    TtsPlayPayload,
    TtsStatus,
    UpdateAvailableEvent
  } from './lib/types';

  import LiveView from './views/LiveView.svelte';
  import AlertsView from './views/AlertsView.svelte';
  import TtsView from './views/TtsView.svelte';
  import ChatbotView from './views/ChatbotView.svelte';
  import OverlaysView from './views/OverlaysView.svelte';
  import SettingsView from './views/SettingsView.svelte';

  type TabId =
    | 'live'
    | 'alerts'
    | 'tts'
    | 'chatbot'
    | 'overlays'
    | 'settings';

  let activeTab = $state<TabId>('live');
  let boot = $state<AppBootPayload | null>(null);
  let config = $state<AppConfig | null>(null);
  let status = $state<KickStatusSnapshot | null>(null);
  let events = $state<KickEvent[]>([]);
  let ttsStatus = $state<TtsStatus>({ muted: false, queue: [] });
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
    uptimeText: '0m'
  });
  let overlayBaseUrl = $state('http://127.0.0.1:3877');
  let channelInput = $state('');
  let connecting = $state(false);
  let toastMessage = $state('');
  let toastKind = $state<'success' | 'error' | 'info'>('success');
  let pendingUpdate = $state<UpdateAvailableEvent | null>(null);
  let installingUpdate = $state(false);
  let toastTimer: ReturnType<typeof setTimeout> | null = null;
  let disposed = false;
  const unsubs: Array<() => void> = [];

  const ttsOn = $derived(Boolean(config?.tts.enabled) && !ttsStatus.muted);
  const alertsPaused = $derived(Boolean(config?.overlays.alertsPaused));
  const channelActive = $derived(
    status?.state === 'connected' || status?.state === 'connecting' || status?.state === 'reconnecting'
  );

  const navItems: Array<{ id: TabId; label: string; icon: IconName; keywords: string }> = [
    { id: 'live', label: t('nav.live'), icon: 'radio', keywords: 'en vivo chat eventos feed inicio' },
    { id: 'alerts', label: t('nav.alerts'), icon: 'bell', keywords: 'alertas sonidos follow sub kicks' },
    { id: 'tts', label: t('nav.tts'), icon: 'volume2', keywords: 'tts voz fish audio edge neural' },
    { id: 'chatbot', label: t('nav.chatbot'), icon: 'bot', keywords: 'chatbot comandos timers variables' },
    { id: 'overlays', label: t('nav.overlays'), icon: 'layers', keywords: 'obs overlays widgets alertas chat brb' }
  ];

  function notify(msg: string, kind: 'success' | 'error' | 'info' = 'success'): void {
    if (toastTimer) clearTimeout(toastTimer);
    toastMessage = msg;
    toastKind = kind;
    toastTimer = setTimeout(() => {
      toastMessage = '';
      toastTimer = null;
    }, kind === 'error' ? 4200 : 2400);
  }

  async function persistSection(pending: Promise<AppConfig>): Promise<boolean> {
    try {
      config = await pending;
      return true;
    } catch (err) {
      notify(String(err), 'error');
      return false;
    }
  }

  const saveAlertsSection = (next: AppConfig): Promise<boolean> =>
    persistSection(api.saveAlerts(next.alerts));
  const saveTtsSection = (next: AppConfig): Promise<boolean> =>
    persistSection(api.saveTts(next.tts));
  const saveChatbotSection = (next: AppConfig): Promise<boolean> =>
    persistSection(api.saveChatbot(next.chatbot));
  const saveOverlaysSection = (next: AppConfig): Promise<boolean> =>
    persistSection(api.saveOverlays(next.overlays));
  const saveNetworkSection = (next: AppConfig): Promise<boolean> =>
    persistSection(api.saveNetwork(next.overlayPort, next.overlayToken));

  function resetChannelSession(): void {
    events = [];
    labels = {
      ...labels,
      latestFollower: '',
      latestSub: '',
      latestKicks: '',
      topKicksUser: '',
      topKicksAmount: 0,
      viewers: 0,
      followers: 0,
      subsSession: 0,
      kicksSession: 0,
      uptimeText: '0m'
    };
  }

  // Desconectar pide un segundo clic: en vivo, un clic perdido corta el chat,
  // las alertas y el chatbot.
  let confirmingDisconnect = $state(false);
  let confirmTimer: ReturnType<typeof setTimeout> | null = null;

  async function handleDisconnect(): Promise<void> {
    if (!confirmingDisconnect) {
      confirmingDisconnect = true;
      if (confirmTimer) clearTimeout(confirmTimer);
      confirmTimer = setTimeout(() => (confirmingDisconnect = false), 3500);
      return;
    }
    confirmingDisconnect = false;
    if (confirmTimer) clearTimeout(confirmTimer);
    try {
      status = await api.disconnectKick();
    } catch (err) {
      notify(String(err), 'error');
    }
  }

  // "Solo ver un canal" es para mirar el chat de un canal sin cuenta (o de
  // otro canal). La vía normal es el botón "Conectar con Kick".
  let showChannelField = $state(false);

  async function handleWatchChannel(): Promise<void> {
    const slug = channelInput.trim().replace(/^@/, '');
    if (!slug) {
      notify('Escribí el nombre del canal.', 'error');
      return;
    }
    await connectChannel(slug);
    if (status?.state !== 'error') showChannelField = false;
  }

  /** Un solo botón: login → canal de la cuenta → conectado. */
  async function handleConnectAccount(): Promise<void> {
    notify('Autorizá KickFlip en el navegador que se abrió.', 'info');
    try {
      const result = await startKickLogin();
      if (!result) return;
      if (!result.connected) {
        notify('Kick no devolvió la autorización. Probá de nuevo.', 'error');
        return;
      }
      notify(`Listo, conectado como @${result.userName || result.channelSlug}`);
      const slug = result.channelSlug || config?.channelSlug || '';
      if (slug && !channelActive) await connectChannel(slug);
    } catch (err) {
      notify(String(err), 'error');
    }
  }

  async function handleDisconnectAccount(): Promise<void> {
    try {
      await api.disconnectKickOAuth();
      if (status) status = { ...status, oauthConnected: false, oauthUsername: '' };
      notify('Cuenta desconectada');
    } catch (err) {
      notify(String(err), 'error');
    }
  }

  async function connectChannel(slug: string, quiet = false): Promise<void> {
    if (!status || connecting) return;
    if (slug.toLowerCase() !== (status.channelSlug || '').toLowerCase()) {
      resetChannelSession();
    }
    channelInput = slug;
    connecting = true;
    try {
      status = await api.connectKick(slug);
      if (status.channelSlug) {
        channelInput = status.channelSlug;
      }
    } catch (err) {
      // Al arrancar solo se marca en la tarjeta del canal; un toast al abrir
      // la app sin internet asusta más de lo que ayuda.
      if (!quiet) notify(String(err), 'error');
    } finally {
      connecting = false;
    }
  }

  async function toggleTts(): Promise<void> {
    if (!config) return;
    if (ttsOn) {
      clearLocalTts();
      const snap = $state.snapshot(config);
      await saveTtsSection({ ...snap, tts: { ...snap.tts, enabled: false } });
      return;
    }
    if (ttsStatus.muted) {
      try {
        ttsStatus = await api.setTtsMuted(false);
      } catch (err) {
        notify(String(err), 'error');
      }
    }
    if (!config.tts.enabled) {
      const snap = $state.snapshot(config);
      await saveTtsSection({ ...snap, tts: { ...snap.tts, enabled: true } });
    }
  }

  async function togglePauseAlerts(): Promise<void> {
    if (!config) return;
    const snap = $state.snapshot(config);
    await saveOverlaysSection({
      ...snap,
      overlays: {
        ...snap.overlays,
        alertsPaused: !snap.overlays.alertsPaused
      }
    });
  }

  function navigateTo(page: string): void {
    const tabs: TabId[] = [
      'live',
      'alerts',
      'tts',
      'chatbot',
      'overlays',
      'settings'
    ];
    if (tabs.includes(page as TabId)) {
      activeTab = page as TabId;
    }
  }

  function statusLabel(state?: KickStatusSnapshot['state']): string {
    switch (state) {
      case 'connected':
        return status?.isLive
          ? `${t('topbar.live')} · ${status.viewers} ${status.viewers === 1 ? 'espectador' : 'espectadores'}`
          : t('topbar.connected');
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
    try {
      const initial = await api.getBootState();
      if (disposed) return;
      boot = initial;
      config = initial.config;
      status = initial.status;
      channelInput = initial.config.channelSlug;
      events = initial.recentEvents;
      ttsStatus = initial.ttsStatus;
      setLocalTtsMuted(initial.ttsStatus.muted);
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
          setLocalTtsMuted(next.muted);
        }),
        subscribe('kickflip:tts-play', (payload) => {
          playLocalTts(payload as TtsPlayPayload);
        }),
        subscribe('kickflip:tts-skip', () => {
          clearLocalTts();
        }),
        subscribe('kickflip:tts-error', (payload) => {
          const msg = (payload as { message?: string })?.message;
          notify(msg ? `TTS: ${msg}` : 'TTS: no se pudo generar la voz', 'error');
        }),
        subscribe('kickflip:chatbot-error', (payload) => {
          const msg = (payload as { message?: string })?.message;
          notify(msg ? `Chatbot: ${msg}` : 'Chatbot: no se pudo responder en el chat', 'error');
        }),
        subscribe('kickflip:update-available', (payload) => {
          pendingUpdate = payload as UpdateAvailableEvent;
        })
      ]);

      if (disposed) {
        for (const off of subs) off();
      } else {
        unsubs.push(...subs);
        // Reconectar solo al último canal: el streamer abre la app y ya está.
        const savedSlug = initial.config.channelSlug.trim();
        if (savedSlug && initial.status.state === 'disconnected') {
          void connectChannel(savedSlug, true);
        }
      }
    } catch (err) {
      notify(String(err), 'error');
    }
  });

  onDestroy(() => {
    disposed = true;
    if (toastTimer) clearTimeout(toastTimer);
    clearLocalTts();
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

      <!-- Conexión: un solo botón lleva de cero a conectado. -->
      <div class="channel-card">
        {#if status && (channelActive || status.state === 'error')}
          <div class="channel-top">
            <div class="channel-avatar">{(status.channelSlug || channelInput || 'KF').slice(0, 2).toUpperCase()}</div>
            <div class="channel-status">
              <span class="channel-name">@{status.channelSlug || channelInput}</span>
              <span class="channel-state-line">
                <span
                  class="state-dot"
                  class:is-live={status.state === 'connected' && status.isLive}
                  class:is-on={status.state === 'connected' && !status.isLive}
                  class:is-warn={status.state === 'connecting' || status.state === 'reconnecting'}
                  class:is-err={status.state === 'error'}
                ></span>
                <span class="muted">{statusLabel(status.state)}</span>
              </span>
            </div>
          </div>

          {#if status.state === 'reconnecting'}
            <p class="channel-hint">Kick no responde. Reintentando solo…</p>
          {:else if status.state === 'error'}
            <p class="channel-error">{status.errorMessage || 'No se pudo conectar.'}</p>
            <button
              type="button"
              class="btn btn-primary channel-main-btn"
              disabled={connecting}
              onclick={() => connectChannel(status?.channelSlug || channelInput)}
            >
              {connecting ? 'Conectando…' : 'Reintentar'}
            </button>
          {/if}

          {#if channelActive && !status.oauthConnected}
            <p class="channel-hint">Solo lectura: el chatbot no puede responder.</p>
            <button type="button" class="btn btn-secondary channel-main-btn" onclick={handleConnectAccount}>
              {kickLogin.busy ? 'Abrir el navegador de nuevo' : 'Conectar con Kick'}
            </button>
          {/if}

          {#if channelActive}
            <button
              type="button"
              class="btn btn-ghost channel-small-btn"
              class:is-danger={confirmingDisconnect}
              onclick={handleDisconnect}
            >
              {confirmingDisconnect ? 'Tocá de nuevo para desconectar' : 'Desconectar'}
            </button>
          {/if}
        {:else if status?.oauthConnected && (config?.channelSlug || status.oauthUsername)}
          <div class="channel-top">
            <div class="channel-avatar">{(config?.channelSlug || status.oauthUsername).slice(0, 2).toUpperCase()}</div>
            <div class="channel-status">
              <span class="channel-name">@{config?.channelSlug || status.oauthUsername}</span>
              <span class="channel-state-line">
                <span class="state-dot"></span>
                <span class="muted">{t('topbar.disconnected')}</span>
              </span>
            </div>
          </div>
          <button
            type="button"
            class="btn btn-primary channel-main-btn"
            disabled={connecting}
            onclick={() => connectChannel(config?.channelSlug || status?.oauthUsername || '')}
          >
            {connecting ? 'Conectando…' : 'Conectar'}
          </button>
        {:else}
          <button
            type="button"
            class="btn btn-primary channel-main-btn channel-hero-btn"
            disabled={connecting}
            onclick={handleConnectAccount}
          >
            <img class="kick-mark" src={logoUrl} alt="" />
            {kickLogin.busy ? 'Abrir el navegador de nuevo' : 'Conectar con Kick'}
          </button>
          {#if kickLogin.busy}
            <p class="channel-hint">Autorizá en el navegador y volvé acá.</p>
          {/if}
        {/if}

        {#if !channelActive}
          {#if showChannelField}
            <form
              class="channel-input-row"
              onsubmit={(e) => {
                e.preventDefault();
                void handleWatchChannel();
              }}
            >
              <input
                class="input channel-input"
                type="text"
                bind:value={channelInput}
                placeholder={t('topbar.channelPlaceholder')}
                aria-label="Nombre del canal de Kick"
              />
              <button type="submit" class="btn btn-secondary connect-btn" disabled={connecting}>Ver</button>
            </form>
          {:else}
            <button type="button" class="link-btn" onclick={() => (showChannelField = true)}>
              {status?.oauthConnected || status?.state === 'error' ? 'Ver otro canal' : 'Solo ver un canal, sin cuenta'}
            </button>
          {/if}
        {/if}
      </div>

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
          class="update-row"
          disabled={installingUpdate || Boolean(status?.isLive)}
          title={status?.isLive
            ? 'Estás en vivo: podés actualizar cuando termines el stream.'
            : 'Se instala sin asistentes y la app se reinicia sola.'}
          aria-label={`Descargar actualización v${pendingUpdate.version}`}
          onclick={async () => {
            if (installingUpdate) return;
            if (status?.isLive) {
              notify('Terminá el stream para actualizar sin cortar la transmisión.', 'info');
              return;
            }
            installingUpdate = true;
            try {
              await api.installUpdate();
            } catch (err) {
              notify(String(err), 'error');
              installingUpdate = false;
            }
          }}
        >
          <span class="nav-icon"><NavIcon name="download" size={18} /></span>
          <span class="update-row-text">
            {#if status?.isLive}
              Actualizar al terminar
            {:else if installingUpdate}
              Instalando…
            {:else}
              Actualizar app
            {/if}
            <span class="update-row-version">v{pendingUpdate.version}</span>
          </span>
          {#if !installingUpdate && !status?.isLive}<span class="state-pill is-ready">Nuevo</span>{/if}
        </button>
      {/if}

      <button
        type="button"
        class="nav-item"
        onclick={() => guide.show('canal')}
      >
        <span class="nav-icon"><NavIcon name="book" size={18} /></span>
        <span>Guía</span>
      </button>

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

      <div class="topbar-actions">
        <button
          type="button"
          class="btn btn-secondary toggle-btn"
          onclick={toggleTts}
          aria-pressed={ttsOn}
          title={ttsOn ? 'Apagar la voz' : 'Prender la voz'}
        >
          <span class="status-dot" class:is-on={ttsOn} class:is-off={!ttsOn}></span>
          <NavIcon name={ttsOn ? 'volume2' : 'volumeX'} size={16} />
          <span>{ttsOn ? 'Voz activa' : 'Voz apagada'}</span>
        </button>

        <button
          type="button"
          class="btn btn-secondary toggle-btn"
          onclick={togglePauseAlerts}
          aria-pressed={!alertsPaused}
          title={alertsPaused ? 'Reanudar las alertas' : 'Pausar las alertas'}
        >
          <span class="status-dot" class:is-on={!alertsPaused} class:is-warn={alertsPaused}></span>
          <NavIcon name="bell" size={16} />
          <span>{alertsPaused ? 'Alertas pausadas' : 'Alertas activas'}</span>
        </button>
      </div>
    </header>

    <main class="content">
      {#if !config || !status || !boot}
        <div class="panel">Cargando KickFlip...</div>
      {:else if activeTab === 'live'}
        <LiveView
          {config}
          {events}
          {status}
          {labels}
          {overlayBaseUrl}
          onNotify={notify}
          onNavigate={(tab) => (activeTab = tab)}
          onConnectAccount={handleConnectAccount}
        />
      {:else if activeTab === 'alerts'}
        <AlertsView {config} onSave={saveAlertsSection} onNotify={notify} />
      {:else if activeTab === 'tts'}
        <TtsView {config} {ttsStatus} onSave={saveTtsSection} onNotify={notify} />
      {:else if activeTab === 'chatbot'}
        <ChatbotView
          {config}
          onSave={saveChatbotSection}
          onNotify={notify}
          accountConnected={Boolean(status.oauthConnected)}
          onConnectAccount={handleConnectAccount}
        />
      {:else if activeTab === 'overlays'}
        <OverlaysView
          {config}
          {overlayBaseUrl}
          onSave={saveOverlaysSection}
          onNotify={notify}
          onNavigate={(tab) => (activeTab = tab)}
        />
      {:else if activeTab === 'settings'}
        <SettingsView
          {config}
          {status}
          {overlayBaseUrl}
          onSave={saveNetworkSection}
          onUpdateStatus={(s) => (status = s)}
          onUpdateAvailable={(u) => (pendingUpdate = u)}
          onConfigImported={(c) => {
            config = c;
            channelInput = c.channelSlug;
          }}
          onConnectAccount={handleConnectAccount}
          onDisconnectAccount={handleDisconnectAccount}
          onNotify={notify}
        />
      {/if}
    </main>
  </div>

  {#if toastMessage}
    <div
      class="toast"
      class:is-error={toastKind === 'error'}
      class:is-info={toastKind === 'info'}
      class:is-success={toastKind === 'success'}
      role={toastKind === 'error' ? 'alert' : 'status'}
      aria-live="polite"
    >
      <span class="toast-icon">
        <NavIcon name={toastKind === 'success' ? 'check' : 'info'} size={16} />
      </span>
      <span>{toastMessage}</span>
    </div>
  {/if}
</div>

<GuideDrawer onNavigate={navigateTo} />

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
    min-height: 36px;
    padding: 0 10px;
    flex-shrink: 0;
  }

  .channel-main-btn {
    width: 100%;
    justify-content: center;
  }

  .channel-hero-btn {
    min-height: 44px;
    gap: 8px;
    font-size: var(--text-sm);
  }

  .kick-mark {
    width: 18px;
    height: 18px;
    object-fit: contain;
  }

  .channel-small-btn {
    width: 100%;
    justify-content: center;
    min-height: 30px;
    font-size: 0.78rem;
    color: var(--text-secondary);
  }

  .channel-small-btn.is-danger {
    color: var(--accent-danger);
    border-color: var(--accent-danger);
  }

  .channel-hint {
    margin: 0;
    font-size: 0.75rem;
    line-height: 1.35;
    color: var(--text-secondary);
  }

  .link-btn {
    align-self: flex-start;
    padding: 2px 0;
    font-size: 0.75rem;
    color: var(--text-secondary);
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .link-btn:hover {
    color: var(--text-primary);
  }

  .state-dot.is-live {
    background-color: var(--accent-danger);
    box-shadow: 0 0 0 3px rgba(255, 70, 70, 0.18);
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

  .update-row {
    width: 100%;
    min-height: 38px;
    padding: 6px 10px;
    border-radius: var(--radius-md);
    border: 1px solid rgba(83, 252, 24, 0.28);
    background-color: var(--bg-surface-low);
    color: var(--text-primary);
    display: flex;
    align-items: center;
    gap: 10px;
    text-align: left;
    transition:
      background-color var(--dur-fast) var(--ease-state),
      border-color var(--dur-fast) var(--ease-state);
  }

  .update-row:hover:not(:disabled),
  .update-row:focus-visible:not(:disabled) {
    background-color: var(--bg-elevated);
    border-color: rgba(83, 252, 24, 0.5);
  }

  .update-row:disabled {
    opacity: 0.7;
    cursor: wait;
  }

  .update-row .nav-icon {
    color: var(--kick-neon);
  }

  .update-row-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
    font-size: var(--text-sm);
    font-weight: 600;
    line-height: 1.25;
  }

  .update-row-version {
    font-size: 0.75rem;
    font-weight: 500;
    color: var(--text-secondary);
  }

  .update-row .state-pill {
    margin-left: auto;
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
    z-index: 40;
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


  .toggle-btn {
    gap: 8px;
  }

  .status-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background-color: var(--text-muted);
    flex-shrink: 0;
  }

  .status-dot.is-on {
    background-color: var(--accent-success);
  }

  .status-dot.is-warn {
    background-color: var(--accent-warn);
  }

  .topbar-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
    margin-left: auto;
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
    z-index: 90;
    max-width: 440px;
    padding: 10px 16px;
    border-radius: var(--radius-md);
    background-color: var(--bg-elevated);
    border: 1px solid var(--border-strong);
    color: var(--text-primary);
    font-size: var(--text-sm);
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }

  .toast-icon {
    display: inline-flex;
    flex-shrink: 0;
  }

  .toast.is-success {
    border-color: rgba(68, 228, 0, 0.45);
  }

  .toast.is-success .toast-icon {
    color: var(--accent-success);
  }

  .toast.is-error {
    background-color: #3a1410;
    border-color: var(--accent-danger);
    color: #ffd9d4;
  }

  .toast.is-error .toast-icon {
    color: var(--accent-danger);
  }

  .toast.is-info {
    background-color: var(--bg-elevated);
    border-color: var(--border-strong);
    color: var(--text-primary);
  }
</style>
