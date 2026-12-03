<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import NavIcon from '../components/NavIcon.svelte';
  import { api, subscribe } from '../lib/api';
  import { kickLogin } from '../lib/kickLogin.svelte';
  import { emoteImageUrl, parseKickEmotes } from '../lib/emotes';
  import { checkOverlayServer, overlayHealth } from '../lib/overlayHealth.svelte';
  import { t } from '../lib/i18n';
  import type {
    ActivityEntry,
    AppConfig,
    EventKind,
    KickEvent,
    KickStatusSnapshot,
    LabelSnapshot
  } from '../lib/types';

  interface Props {
    config: AppConfig;
    events: KickEvent[];
    status: KickStatusSnapshot;
    labels: LabelSnapshot;
    overlayBaseUrl: string;
    onNotify: (msg: string, kind?: 'success' | 'error' | 'info') => void;
    onNavigate: (tab: 'settings' | 'overlays') => void;
    onConnectAccount: () => void;
  }

  let { config, events, status, labels, overlayBaseUrl, onNotify, onNavigate, onConnectAccount }: Props = $props();
  let filter = $state<'all' | 'chat' | 'alerts' | 'activity'>('all');
  let chatDraft = $state('');
  let testing = $state(false);
  let testTimer: ReturnType<typeof setTimeout> | null = null;
  let testMenuOpen = $state(false);
  let testMenuEl = $state<HTMLDetailsElement | null>(null);
  let activity = $state<ActivityEntry[]>([]);
  let unsubscribeActivity: (() => void) | null = null;

  const sceneUrl = $derived(
    `${overlayBaseUrl}/scene?token=${encodeURIComponent(config.overlayToken)}`
  );

  // OBS crea la fuente con este nombre y tamaño al soltar el enlace.
  const sceneDragUrl = $derived(
    `${sceneUrl}&layer-name=KickFlip&layer-width=1920&layer-height=1080`
  );

  async function loadActivity(): Promise<void> {
    try {
      activity = await api.listActivity(40);
    } catch {
      // El panel es informativo.
    }
  }

  async function copyScene(): Promise<void> {
    try {
      await navigator.clipboard.writeText(sceneUrl);
      onNotify('Copiado. En OBS: + → Navegador → pegalo y usá 1920×1080.');
    } catch {
      onNotify('No se pudo copiar el enlace', 'error');
    }
  }

  onMount(() => {
    const closeOnOutside = (event: MouseEvent) => {
      if (testMenuEl && !testMenuEl.contains(event.target as Node)) {
        testMenuOpen = false;
      }
    };
    document.addEventListener('click', closeOnOutside);
    void loadActivity();
    void checkOverlayServer(overlayBaseUrl);
    void subscribe('kickflip:activity', (payload) => {
      activity = [payload as ActivityEntry, ...activity].slice(0, 40);
    }).then((unsub) => {
      unsubscribeActivity = unsub;
    });
    return () => {
      document.removeEventListener('click', closeOnOutside);
      unsubscribeActivity?.();
    };
  });

  onDestroy(() => {
    if (testTimer) {
      clearTimeout(testTimer);
      testTimer = null;
    }
  });

  const filteredEvents = $derived(
    events.filter((ev) => {
      if (ev.kind === 'messageDeleted') return false;
      if (filter === 'chat') return ev.kind === 'chat';
      if (filter === 'alerts') return ev.kind !== 'chat';
      return true;
    })
  );

  function kindLabel(kind: EventKind): string {
    switch (kind) {
      case 'follow':
        return 'Follow';
      case 'sub':
        return 'Sub';
      case 'giftSub':
        return 'Gift Sub';
      case 'kicks':
        return 'Kicks';
      case 'raid':
        return 'Raid';
      case 'reward':
        return 'Canje';
      case 'modAction':
        return 'Mod';
      case 'streamStatus':
        return 'Stream';
      default:
        return 'Chat';
    }
  }

  async function quickTest(kind: EventKind): Promise<void> {
    if (testing) return;
    testMenuOpen = false;
    testing = true;
    if (testTimer) clearTimeout(testTimer);
    testTimer = setTimeout(() => {
      testing = false;
      testTimer = null;
    }, 3000);
    try {
      await api.triggerQuickTestEvent(kind);
      onNotify(`Evento de prueba enviado (${kindLabel(kind)})`);
    } catch (err) {
      if (testTimer) {
        clearTimeout(testTimer);
        testTimer = null;
      }
      testing = false;
      onNotify(String(err), 'error');
    }
  }

  async function sendChat(e: Event): Promise<void> {
    e.preventDefault();
    const msg = chatDraft.trim();
    if (!msg) return;
    try {
      await api.sendKickChat(msg);
      chatDraft = '';
    } catch (err) {
      onNotify(String(err), 'error');
    }
  }

  async function deleteMsg(id: string): Promise<void> {
    try {
      await api.deleteKickMessage(id);
      onNotify('Mensaje eliminado');
    } catch (err) {
      onNotify(String(err), 'error');
    }
  }

</script>

<section class="view">
  <div class="view-header">
    <div>
      <h1>{t('live.title')}</h1>
    </div>

    <div class="segmented" role="group" aria-label="Filtrar eventos">
      <button type="button" aria-pressed={filter === 'all'} onclick={() => (filter = 'all')}>
        {t('live.filterAll')}
      </button>
      <button type="button" aria-pressed={filter === 'chat'} onclick={() => (filter = 'chat')}>
        {t('live.filterChat')}
      </button>
      <button type="button" aria-pressed={filter === 'alerts'} onclick={() => (filter = 'alerts')}>
        {t('live.filterEvents')}
      </button>
      <button
        type="button"
        aria-pressed={filter === 'activity'}
        onclick={() => {
          filter = 'activity';
          void loadActivity();
        }}
      >
        Actividad
      </button>
    </div>
  </div>

  <div class="status-bar panel">
    <div class="status-metrics">
      <span class="metric">
        <span class="muted">Espectadores</span>
        <strong class="tabular">{status.isLive ? status.viewers : '—'}</strong>
      </span>
      <span class="metric">
        <span class="muted">Seguidores</span>
        <strong class="tabular">{Math.max(status.followers, labels.followers)}</strong>
      </span>
      {#if overlayHealth.server === 'error'}
        <button type="button" class="metric metric-alert" onclick={() => onNavigate('overlays')}>
          <span class="muted">OBS</span>
          <strong class="is-bad">las escenas no cargan</strong>
        </button>
      {/if}
    </div>

    <div class="quick-actions">
      <button type="button" class="btn btn-secondary" disabled={testing} onclick={() => quickTest('follow')}>
        Probar Follow
      </button>
      <button type="button" class="btn btn-secondary" disabled={testing} onclick={() => quickTest('kicks')}>
        Probar Kicks
      </button>
      <a
        class="btn btn-primary scene-drag"
        href={sceneDragUrl}
        draggable="true"
        ondragstart={(e) => {
          e.dataTransfer?.setData('text/uri-list', sceneDragUrl);
          e.dataTransfer?.setData('text/plain', sceneDragUrl);
        }}
        onclick={(e) => {
          e.preventDefault();
          void copyScene();
        }}
        title="Arrastralo a OBS, o hacé clic para copiar el enlace"
      >
        Escena para OBS
      </a>
      <details class="test-menu" bind:this={testMenuEl} bind:open={testMenuOpen}>
        <summary class="btn btn-ghost">
          Más pruebas
          <NavIcon name="chevronDown" size={14} />
        </summary>
        <div class="test-menu-list">
          <button type="button" disabled={testing} onclick={() => quickTest('sub')}>
            {t('live.testSub')}
          </button>
          <button type="button" disabled={testing} onclick={() => quickTest('reward')}>
            {t('live.testReward')}
          </button>
          <button type="button" onclick={() => onNavigate('overlays')}>Ver overlays</button>
        </div>
      </details>
    </div>
  </div>

  <div class="feed panel">
    {#if filter === 'activity'}
      {#if activity.length === 0}
        <div class="empty-state">
          <span class="empty-icon"><NavIcon name="info" size={24} /></span>
          <strong>Sin actividad registrada</strong>
          <p class="muted">Los comandos y las alertas omitidas van a aparecer acá con su motivo.</p>
        </div>
      {:else}
        <ul class="feed-list">
          {#each activity as item (item.id)}
            <li class="feed-row">
              <div class="feed-main">
                <span class="feed-kind">{item.category}</span>
                <strong>{item.title}</strong>
                <span class="muted">{item.detail}</span>
              </div>
              <span class="muted feed-time">
                {new Date(item.at).toLocaleTimeString('es-AR', { hour: '2-digit', minute: '2-digit' })}
              </span>
            </li>
          {/each}
        </ul>
      {/if}
    {:else if filteredEvents.length === 0}
      <div class="empty-state">
        <span class="empty-icon"><NavIcon name="bell" size={24} /></span>
        <strong>Sin actividad todavía</strong>
        <p class="muted">Cuando alguien te siga, se suscriba o tire Kicks, va a aparecer acá.</p>
        <button type="button" class="btn btn-primary" disabled={testing} onclick={() => quickTest('follow')}>
          Probar una alerta
        </button>
      </div>
    {:else}
      <ul class="feed-list">
        {#each filteredEvents as ev (ev.id)}
          <li class="feed-row" class:is-alert={ev.kind !== 'chat'}>
            <div class="feed-main">
              <span class="feed-kind">{kindLabel(ev.kind)}</span>
              <strong style:color={ev.user.color || '#53FC18'}>
                {ev.user.displayName || ev.user.username || 'Sistema'}
              </strong>
              {#if ev.kind === 'kicks'}
                <span class="tabular">envió {ev.amount} Kicks</span>
              {:else if ev.kind === 'sub'}
                <span>se suscribió ({ev.months}m)</span>
              {:else if ev.kind === 'giftSub'}
                <span class="tabular">regaló {ev.amount} subs</span>
              {:else if ev.kind === 'reward'}
                <span>canjeó {ev.rewardTitle}</span>
              {:else if ev.kind === 'raid'}
                <span class="tabular">hizo raid con {ev.amount} viewers</span>
              {:else if ev.kind === 'modAction'}
                <span>acción de moderación</span>
              {:else if ev.kind === 'streamStatus'}
                <span>estado del directo</span>
              {/if}

              {#if ev.message}
                <span class="feed-msg">
                  {#each parseKickEmotes(ev.message) as seg}
                    {#if seg.type === 'emote' && seg.emoteId}
                      <img class="inline-emote" src={emoteImageUrl(seg.emoteId)} alt={seg.value} />
                    {:else}
                      {seg.value}
                    {/if}
                  {/each}
                </span>
              {/if}
            </div>

            {#if ev.kind === 'chat' && !ev.test && status.oauthConnected}
              <div class="feed-actions">
                <button type="button" class="btn btn-ghost" onclick={() => deleteMsg(ev.id)}>
                  {t('live.deleteMsg')}
                </button>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}

    {#if status.oauthConnected}
      <form class="chat-composer row-divider" onsubmit={sendChat}>
        <input
          class="input"
          type="text"
          bind:value={chatDraft}
          placeholder="Escribí un mensaje al chat de Kick..."
          aria-label="Mensaje para el chat"
        />
        <button type="submit" class="btn btn-primary">Enviar</button>
      </form>
    {:else}
      <div class="composer-locked row-divider">
        <span class="muted">Para escribir en el chat, conectá tu cuenta.</span>
        <button type="button" class="btn btn-primary" onclick={onConnectAccount}>
          {kickLogin.busy ? 'Abrir el navegador de nuevo' : 'Conectar con Kick'}
        </button>
      </div>
    {/if}
  </div>
</section>

<style>
  .scene-drag {
    cursor: grab;
    text-decoration: none;
  }

  .metric-alert {
    background: none;
    border: 0;
    padding: 0;
    cursor: pointer;
    text-align: left;
  }

  .view {
    display: flex;
    flex-direction: column;
    gap: 18px;
    min-height: calc(100vh - 104px);
  }

  .feed {
    flex: 1;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
  }

  .view-header {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 16px;
    flex-wrap: wrap;
  }

  .status-bar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    flex-wrap: wrap;
  }

  .status-metrics {
    display: flex;
    gap: 22px;
    flex-wrap: wrap;
  }

  .metric {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: var(--text-sm);
  }

  .metric strong.is-bad {
    color: var(--accent-warn, #ffb800);
  }

  .quick-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .feed-time {
    font-size: 0.72rem;
    flex-shrink: 0;
  }

  .test-menu {
    position: relative;
  }

  .test-menu summary {
    list-style: none;
    cursor: pointer;
  }

  .test-menu summary::-webkit-details-marker {
    display: none;
  }

  .test-menu-list {
    position: absolute;
    right: 0;
    top: calc(100% + 6px);
    z-index: 40;
    min-width: 180px;
    padding: 6px;
    border-radius: var(--radius-md);
    background-color: #111b0d;
    border: 1px solid var(--border-strong);
    box-shadow: 0 12px 30px rgba(0, 0, 0, 0.5);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .test-menu-list button {
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    text-align: left;
    font-size: var(--text-sm);
    color: var(--text-primary);
  }

  .test-menu-list button:hover:not(:disabled) {
    background-color: var(--bg-elevated);
  }

  .test-menu-list button:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .feed-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex: 1;
    min-height: 220px;
    overflow-y: auto;
  }

  .feed-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    padding: 9px 12px;
    border-radius: var(--radius-sm);
    background-color: var(--bg-asphalt);
    border-left: 3px solid var(--border-strong);
  }

  .feed-row.is-alert {
    border-left-color: var(--kick-neon);
  }

  .feed-main {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    min-width: 0;
  }

  .feed-kind {
    font-size: var(--text-sm);
    color: var(--text-muted);
    font-weight: 600;
  }

  .feed-msg {
    color: var(--text-primary);
    word-break: break-word;
  }

  .inline-emote {
    height: 1.3em;
    vertical-align: middle;
    margin: 0 2px;
  }

  .feed-actions {
    display: flex;
    gap: 4px;
    flex-shrink: 0;
  }

  .empty-state {
    max-width: none;
    width: 100%;
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 36px 16px;
    text-align: center;
  }

  .empty-state p {
    margin: 0;
    max-width: 340px;
  }

  .empty-icon {
    width: 48px;
    height: 48px;
    border-radius: 50%;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background-color: var(--bg-elevated);
    color: var(--text-secondary);
    margin-bottom: 4px;
  }

  .chat-composer {
    display: flex;
    gap: 10px;
  }

  .composer-locked {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }
</style>
