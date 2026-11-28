<script lang="ts">
  import { onDestroy } from 'svelte';
  import NavIcon from '../components/NavIcon.svelte';
  import { api } from '../lib/api';
  import type {
    AppConfig,
    KickStatusSnapshot,
    LabelSnapshot,
    MusicSnapshot
  } from '../lib/types';

  export type NavTarget =
    | 'home'
    | 'live'
    | 'alerts'
    | 'tts'
    | 'chatbot'
    | 'automod'
    | 'overlays'
    | 'music'
    | 'settings';

  interface Props {
    config: AppConfig;
    status: KickStatusSnapshot;
    labels: LabelSnapshot;
    music: MusicSnapshot | null;
    overlayBaseUrl: string;
    onNavigate: (tab: NavTarget) => void;
    onNotify: (msg: string) => void;
  }

  let { config, status, labels, music, overlayBaseUrl, onNavigate, onNotify }: Props = $props();
  let testing = $state(false);
  let testTimer: ReturnType<typeof setTimeout> | null = null;

  onDestroy(() => {
    if (testTimer) {
      clearTimeout(testTimer);
      testTimer = null;
    }
  });

  const tok = $derived(encodeURIComponent(config.overlayToken));
  const activeAlertsCount = $derived(config.alerts.filter((a) => a.enabled).length);
  const activeCommandsCount = $derived(config.chatbot.commands.filter((c) => c.enabled).length);

  const obsLinks = $derived([
    {
      title: 'Overlay de alertas OBS',
      display: `${overlayBaseUrl.replace('http://', '')}/alerts`,
      url: `${overlayBaseUrl}/alerts?token=${tok}`
    },
    {
      title: 'Chat en pantalla OBS',
      display: `${overlayBaseUrl.replace('http://', '')}/chat`,
      url: `${overlayBaseUrl}/chat?token=${tok}`
    },
    {
      title: 'Canción actual OBS',
      display: `${overlayBaseUrl.replace('http://', '')}/nowplaying`,
      url: `${overlayBaseUrl}/nowplaying?token=${tok}`
    }
  ]);

  async function copyLink(url: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(url);
      onNotify('Enlace copiado para OBS');
    } catch (err) {
      onNotify(String(err));
    }
  }

  async function triggerTest(kind: 'follow' | 'kicks', msg: string): Promise<void> {
    if (testing) return;
    testing = true;
    if (testTimer) clearTimeout(testTimer);
    testTimer = setTimeout(() => {
      testing = false;
      testTimer = null;
    }, 3000);
    try {
      await api.triggerQuickTestEvent(kind);
      onNotify(msg);
    } catch (err) {
      if (testTimer) {
        clearTimeout(testTimer);
        testTimer = null;
      }
      testing = false;
      onNotify(String(err));
    }
  }
</script>

<div class="home-wrap">
  <section class="hero">
    <h1>
      Bienvenido a KickFlip{status.channelSlug ? `, ${status.channelSlug}` : ''}
    </h1>
  </section>

  <div class="home-grid">
    <section class="col-left">
      <div class="col-head">
        <h2>Tu KickFlip de un vistazo</h2>
        <span class="muted tabular">{activeAlertsCount + activeCommandsCount} reglas activas</span>
      </div>

      <div class="glance-card">
        <button type="button" class="glance-row" onclick={() => onNavigate('settings')}>
          <div class="row-left">
            <span class="row-icon is-accent"><NavIcon name="shield" size={18} /></span>
            <div>
              <h3>Sesiones de Kick</h3>
              <p class="muted">
                {status.streamerSession.loggedIn
                  ? `Streamer conectado (@${status.streamerSession.username})${status.botSession.loggedIn ? ` · Bot @${status.botSession.username}` : ''}`
                  : 'Conecta tu cuenta en Ajustes para enviar mensajes y moderar.'}
              </p>
            </div>
          </div>
          <NavIcon name="chevronRight" size={18} />
        </button>

        <button type="button" class="glance-row" onclick={() => onNavigate('tts')}>
          <div class="row-left">
            <span class="row-icon is-accent">
              <NavIcon name="volume2" size={18} />
            </span>
            <div>
              <h3>Voz TTS ({config.tts.provider === 'fishAudio' ? 'Fish Audio' : config.tts.provider === 'edgeNeural' ? 'Edge Neural' : 'Sistema'})</h3>
              <p class="muted">
                {config.tts.enabled ? 'Lectura de chat y alertas lista para salir en vivo.' : 'TTS desactivado en este momento.'}
              </p>
            </div>
          </div>
          <NavIcon name="chevronRight" size={18} />
        </button>

        <button type="button" class="glance-row" onclick={() => onNavigate('alerts')}>
          <div class="row-left">
            <span class="row-icon is-accent"><NavIcon name="bell" size={18} /></span>
            <div>
              <h3>Alertas visuales y sonoras</h3>
              <p class="muted tabular">
                {activeAlertsCount} regla(s) activas · {config.overlays.alertsPaused ? 'Pausadas' : 'Escuchando en vivo'}
              </p>
            </div>
          </div>
          <NavIcon name="chevronRight" size={18} />
        </button>

        <button type="button" class="glance-row" onclick={() => onNavigate('chatbot')}>
          <div class="row-left">
            <span class="row-icon is-accent"><NavIcon name="bot" size={18} /></span>
            <div>
              <h3>Chatbot y Timers</h3>
              <p class="muted tabular">
                {activeCommandsCount} comando(s) activos · {config.chatbot.timers.filter((tm) => tm.enabled).length} timer(s)
              </p>
            </div>
          </div>
          <NavIcon name="chevronRight" size={18} />
        </button>

        <button type="button" class="glance-row" onclick={() => onNavigate('automod')}>
          <div class="row-left">
            <span class="row-icon is-accent"><NavIcon name="shield" size={18} /></span>
            <div>
              <h3>Automoderación</h3>
              <p class="muted">
                {config.automod.enabled ? 'Protección activa contra spam, enlaces y palabras.' : 'Filtros en pausa.'}
              </p>
            </div>
          </div>
          <NavIcon name="chevronRight" size={18} />
        </button>

        <button type="button" class="glance-row" onclick={() => onNavigate('music')}>
          <div class="row-left">
            <span class="row-icon is-accent"><NavIcon name="music" size={18} /></span>
            <div>
              <h3>Música y Song Requests</h3>
              <p class="muted">
                {#if music?.activeOverlay.active}
                  Sonando: {music.activeOverlay.title}
                {:else if config.music.smtcEnabled || config.music.requestsEnabled}
                  Detección automática y cola !sr listos.
                {:else}
                  Desactivado.
                {/if}
              </p>
            </div>
          </div>
          <NavIcon name="chevronRight" size={18} />
        </button>
      </div>
    </section>

    <div class="col-right">
      <section class="stack-block">
        <h2>Sesión actual</h2>
        <div class="glance-card">
          <div class="metric-row">
            <span class="muted">Espectadores</span>
            <strong class="tabular">{status.viewers}</strong>
          </div>
          <div class="metric-row">
            <span class="muted">Seguidores del canal</span>
            <strong class="tabular">{Math.max(status.followers, labels.followers)}</strong>
          </div>
          <div class="metric-row">
            <span class="muted">Subs en esta sesión</span>
            <strong class="tabular">{labels.subsSession}</strong>
          </div>
          <div class="metric-row">
            <span class="muted">Kicks en esta sesión</span>
            <strong class="tabular">{labels.kicksSession}</strong>
          </div>
        </div>
        <div class="quick-tests">
          <button
            type="button"
            class="btn btn-secondary"
            disabled={testing}
            onclick={() => triggerTest('follow', 'Alerta Follow enviada')}
          >
            Probar Follow
          </button>
          <button
            type="button"
            class="btn btn-secondary"
            disabled={testing}
            onclick={() => triggerTest('kicks', 'Alerta Kicks enviada')}
          >
            Probar Kicks
          </button>
        </div>
      </section>

      <section class="stack-block">
        <h2>Tus enlaces OBS</h2>
        <div class="links-stack">
          {#each obsLinks as link (link.title)}
            <div class="link-card">
              <div class="link-text">
                <h3>{link.title}</h3>
                <p class="mono link-url">{link.display}</p>
              </div>
              <button
                type="button"
                class="icon-btn"
                aria-label={`Copiar ${link.title}`}
                onclick={() => copyLink(link.url)}
              >
                <NavIcon name="copy" size={17} />
              </button>
            </div>
          {/each}
        </div>
      </section>
    </div>
  </div>
</div>

<style>
  .home-wrap {
    max-width: 1180px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .hero {
    display: flex;
    align-items: center;
  }

  .home-grid {
    margin-top: clamp(44px, 11vh, 112px);
    display: grid;
    grid-template-columns: 7fr 5fr;
    gap: 20px;
    align-items: start;
  }

  @media (max-width: 980px) {
    .home-grid {
      grid-template-columns: 1fr;
    }
  }

  .col-left,
  .col-right,
  .stack-block {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .col-right {
    gap: 16px;
  }

  .col-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
  }

  .glance-card {
    background-color: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    overflow: hidden;
  }

  .glance-row {
    width: 100%;
    padding: 11px 16px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    text-align: left;
    border-bottom: 1px solid var(--border-subtle);
    transition: background-color var(--dur-fast) var(--ease-state);
  }

  .glance-row:last-child {
    border-bottom: none;
  }

  button.glance-row:hover {
    background-color: var(--bg-elevated);
  }

  .row-left {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }

  .row-icon {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--text-secondary);
  }

  .row-icon.is-accent {
    color: var(--kick-neon);
  }

  .metric-row {
    padding: 10px 16px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    border-bottom: 1px solid var(--border-subtle);
  }

  .metric-row:last-child {
    border-bottom: none;
  }

  .quick-tests {
    display: flex;
    gap: 8px;
  }

  .links-stack {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .link-card {
    background-color: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    padding: 10px 14px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .link-text {
    min-width: 0;
  }

  .link-url {
    font-size: 0.75rem;
    color: var(--text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .icon-btn {
    width: 36px;
    height: 36px;
    border-radius: var(--radius-md);
    background-color: var(--bg-elevated);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    transition:
      background-color var(--dur-fast) var(--ease-state),
      color var(--dur-fast) var(--ease-state);
  }

  .icon-btn:hover {
    background-color: var(--bg-hover);
    color: var(--text-primary);
  }
</style>
