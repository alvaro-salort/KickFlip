<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import NavIcon from '../components/NavIcon.svelte';
  import { api } from '../lib/api';
  import { emoteImageUrl, parseKickEmotes } from '../lib/emotes';
  import { t } from '../lib/i18n';
  import type { EventKind, KickEvent, KickStatusSnapshot } from '../lib/types';

  interface Props {
    events: KickEvent[];
    status: KickStatusSnapshot;
    onNotify: (msg: string, kind?: 'success' | 'error' | 'info') => void;
    onNavigate: (tab: 'settings') => void;
  }

  let { events, status, onNotify, onNavigate }: Props = $props();
  let filter = $state<'all' | 'chat' | 'events'>('all');
  let chatDraft = $state('');
  let testing = $state(false);
  let testTimer: ReturnType<typeof setTimeout> | null = null;
  let testMenuOpen = $state(false);
  let testMenuEl = $state<HTMLDetailsElement | null>(null);

  onMount(() => {
    const closeOnOutside = (event: MouseEvent) => {
      if (testMenuEl && !testMenuEl.contains(event.target as Node)) {
        testMenuOpen = false;
      }
    };
    document.addEventListener('click', closeOnOutside);
    return () => document.removeEventListener('click', closeOnOutside);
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
      if (filter === 'events') return ev.kind !== 'chat';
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
      case 'poll':
        return 'Encuesta';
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

  async function timeoutUser(username: string): Promise<void> {
    try {
      await api.timeoutKickUser(username, 5);
      onNotify(`Timeout de 5m aplicado a @${username}`);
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
      <button type="button" aria-pressed={filter === 'events'} onclick={() => (filter = 'events')}>
        {t('live.filterEvents')}
      </button>
    </div>
  </div>

  <div class="quick-bar panel">
    <div class="quick-meta">
      <strong>{status.channelSlug ? `@${status.channelSlug}` : 'Sin canal seleccionado'}</strong>
      {#if status.title}
        <span class="muted">{status.title} {status.category ? `· ${status.category}` : ''}</span>
      {/if}
    </div>

    <details class="test-menu" bind:this={testMenuEl} bind:open={testMenuOpen}>
      <summary class="btn btn-secondary">
        <NavIcon name="play" size={14} />
        Probar
        <NavIcon name="chevronDown" size={14} />
      </summary>
      <div class="test-menu-list">
        <button type="button" disabled={testing} onclick={() => quickTest('follow')}>
          {t('live.testFollow')}
        </button>
        <button type="button" disabled={testing} onclick={() => quickTest('sub')}>
          {t('live.testSub')}
        </button>
        <button type="button" disabled={testing} onclick={() => quickTest('kicks')}>
          {t('live.testKicks')}
        </button>
        <button type="button" disabled={testing} onclick={() => quickTest('reward')}>
          {t('live.testReward')}
        </button>
      </div>
    </details>
  </div>

  <div class="feed panel">
    {#if filteredEvents.length === 0}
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
              {:else if ev.kind === 'poll'}
                <span>actualizó encuesta</span>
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

            {#if ev.kind === 'chat' && !ev.test && (status.oauthConnected || status.streamerSession.loggedIn || status.botSession.loggedIn)}
              <div class="feed-actions">
                <button type="button" class="btn btn-ghost" onclick={() => deleteMsg(ev.id)}>
                  {t('live.deleteMsg')}
                </button>
                <button
                  type="button"
                  class="btn btn-ghost"
                  onclick={() => timeoutUser(ev.user.username)}
                >
                  {t('live.timeoutMsg')}
                </button>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}

    {#if status.oauthConnected || status.streamerSession.loggedIn || status.botSession.loggedIn}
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
        <span class="muted">Conectá tu cuenta para escribir en el chat.</span>
        <button type="button" class="btn btn-secondary" onclick={() => onNavigate('settings')}>
          Ir a Ajustes
        </button>
      </div>
    {/if}
  </div>
</section>

<style>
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

  .quick-bar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    flex-wrap: wrap;
  }

  .quick-meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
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
