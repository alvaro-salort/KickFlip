<script lang="ts">
  import { onDestroy } from 'svelte';
  import { api } from '../lib/api';
  import { emoteImageUrl, parseKickEmotes } from '../lib/emotes';
  import { t } from '../lib/i18n';
  import type { EventKind, KickEvent, KickStatusSnapshot } from '../lib/types';

  interface Props {
    events: KickEvent[];
    status: KickStatusSnapshot;
    onNotify: (msg: string) => void;
  }

  let { events, status, onNotify }: Props = $props();
  let filter = $state<'all' | 'chat' | 'events'>('all');
  let chatDraft = $state('');
  let testing = $state(false);
  let testTimer: ReturnType<typeof setTimeout> | null = null;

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
      onNotify(String(err));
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
      onNotify(String(err));
    }
  }

  async function deleteMsg(id: string): Promise<void> {
    try {
      await api.deleteKickMessage(id);
      onNotify('Mensaje eliminado');
    } catch (err) {
      onNotify(String(err));
    }
  }

  async function timeoutUser(username: string): Promise<void> {
    try {
      await api.timeoutKickUser(username, 5);
      onNotify(`Timeout de 5m aplicado a @${username}`);
    } catch (err) {
      onNotify(String(err));
    }
  }
</script>

<section class="view">
  <div class="view-header">
    <div>
      <h1>{t('live.title')}</h1>
      <p class="muted">{t('live.subtitle')}</p>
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
      <span class="muted">
        {#if status.title}
          {status.title} {status.category ? `· ${status.category}` : ''}
        {:else}
          Pruebas instantáneas de alertas y overlays
        {/if}
      </span>
    </div>
    <div class="quick-actions">
      <button type="button" class="btn btn-secondary" disabled={testing} onclick={() => quickTest('follow')}>
        {t('live.testFollow')}
      </button>
      <button type="button" class="btn btn-secondary" disabled={testing} onclick={() => quickTest('sub')}>
        {t('live.testSub')}
      </button>
      <button type="button" class="btn btn-secondary" disabled={testing} onclick={() => quickTest('kicks')}>
        {t('live.testKicks')}
      </button>
      <button type="button" class="btn btn-secondary" disabled={testing} onclick={() => quickTest('reward')}>
        {t('live.testReward')}
      </button>
    </div>
  </div>

  <div class="feed panel">
    {#if filteredEvents.length === 0}
      <p class="muted empty-state">{t('live.empty')}</p>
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

            {#if ev.kind === 'chat' && !ev.test && (status.streamerSession.loggedIn || status.botSession.loggedIn)}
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

    <form class="chat-composer row-divider" onsubmit={sendChat}>
      <input
        class="input"
        type="text"
        bind:value={chatDraft}
        placeholder={status.streamerSession.loggedIn || status.botSession.loggedIn
          ? 'Escribí un mensaje al chat de Kick...'
          : 'Iniciá sesión en Ajustes para enviar mensajes desde KickFlip'}
        disabled={!status.streamerSession.loggedIn && !status.botSession.loggedIn}
      />
      <button
        type="submit"
        class="btn btn-primary"
        disabled={!status.streamerSession.loggedIn && !status.botSession.loggedIn}
      >
        Enviar
      </button>
    </form>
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

  .quick-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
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
    align-items: center;
    justify-content: center;
    padding: 36px 16px;
    text-align: center;
  }

  .chat-composer {
    display: flex;
    gap: 10px;
  }
</style>
