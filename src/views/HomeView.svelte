<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import NavIcon from '../components/NavIcon.svelte';
  import { api, subscribe } from '../lib/api';
  import { checklist } from '../lib/checklist.svelte';
  import type {
    ActivityEntry,
    AppConfig,
    KickStatusSnapshot,
    LabelSnapshot,
    MusicSnapshot,
    OverlayClients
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
    onNotify: (msg: string, kind?: 'success' | 'error' | 'info') => void;
  }

  let { config, status, labels, music, overlayBaseUrl, onNavigate, onNotify }: Props = $props();
  let testing = $state(false);
  let testTimer: ReturnType<typeof setTimeout> | null = null;
  let activity = $state<ActivityEntry[]>([]);
  let overlayClients = $state<OverlayClients | null>(null);
  let serverOk = $state<boolean | null>(null);
  let showAllActivity = $state(false);
  let unsubscribeActivity: (() => void) | null = null;

  async function refreshDiagnostics(): Promise<void> {
    try {
      const [entries, clients] = await Promise.all([
        api.listActivity(30),
        api.overlayClients()
      ]);
      activity = entries;
      overlayClients = clients;
    } catch {
      // El panel es informativo: si falla, no rompe la home.
    }
    try {
      const res = await fetch(`${overlayBaseUrl}/health`);
      serverOk = res.ok;
    } catch {
      serverOk = false;
    }
  }

  onMount(() => {
    void refreshDiagnostics();
    void subscribe('kickflip:activity', (payload) => {
      activity = [payload as ActivityEntry, ...activity].slice(0, 30);
    }).then((unsub) => {
      unsubscribeActivity = unsub;
    });
  });

  onDestroy(() => {
    if (testTimer) {
      clearTimeout(testTimer);
      testTimer = null;
    }
    unsubscribeActivity?.();
  });

  const tok = $derived(encodeURIComponent(config.overlayToken));
  const activeAlertsCount = $derived(config.alerts.filter((a) => a.enabled).length);
  const activeCommandsCount = $derived(config.chatbot.commands.filter((c) => c.enabled).length);

  const connected = $derived(status.state === 'connected');
  const sessionReady = $derived(
    status.oauthConnected ||
      status.streamerSession.loggedIn ||
      status.botSession.loggedIn
  );
  const voiceReady = $derived(config.tts.enabled);
  const alertsReady = $derived(!config.overlays.alertsPaused && activeAlertsCount > 0);
  const musicReady = $derived(config.music.smtcEnabled || config.music.requestsEnabled);
  const visibleActivity = $derived(showAllActivity ? activity : activity.slice(0, 6));
  const alertsClients = $derived(overlayClients?.counts.alerts ?? 0);
  const chatClients = $derived(overlayClients?.counts.chat ?? 0);
  const hasOverlayIssue = $derived(
    serverOk === false || alertsClients > 1 || (overlayClients?.alertsDuplicates ?? false)
  );

  function relativeTime(at: number): string {
    const seconds = Math.max(0, Math.round((Date.now() - at) / 1000));
    if (seconds < 5) return 'ahora';
    if (seconds < 60) return `hace ${seconds} s`;
    const minutes = Math.round(seconds / 60);
    if (minutes < 60) return `hace ${minutes} min`;
    return `hace ${Math.round(minutes / 60)} h`;
  }

  const steps = $derived([
    {
      id: 'channel',
      label: 'Conectar tu canal',
      hint: connected ? `@${status.channelSlug}` : 'Falta',
      done: connected,
      page: 'settings' as NavTarget
    },
    {
      id: 'alert',
      label: 'Probar una alerta',
      hint: checklist.flags.alertTested ? 'Hecho' : 'Falta',
      done: Boolean(checklist.flags.alertTested),
      page: 'alerts' as NavTarget
    },
    {
      id: 'voice',
      label: 'Elegir tu voz',
      hint: checklist.flags.voiceChosen ? 'Hecho' : 'Falta',
      done: Boolean(checklist.flags.voiceChosen),
      page: 'tts' as NavTarget
    },
    {
      id: 'obs',
      label: 'Chat en OBS',
      hint: checklist.flags.obsCopied ? 'Hecho' : 'Falta',
      done: Boolean(checklist.flags.obsCopied),
      page: 'overlays' as NavTarget
    }
  ]);

  const doneCount = $derived(steps.filter((step) => step.done).length);
  const checklistDone = $derived(doneCount === steps.length);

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
    },
    {
      title: 'Pantalla de espera / BRB',
      display: `${overlayBaseUrl.replace('http://', '')}/brb`,
      url: `${overlayBaseUrl}/brb?token=${tok}`
    }
  ]);

  async function copyLink(url: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(url);
      checklist.mark('obsCopied');
      onNotify('Enlace copiado para OBS');
    } catch (err) {
      onNotify(String(err), 'error');
    }
  }

  async function triggerTest(kind: 'follow' | 'kicks'): Promise<void> {
    if (testing) return;
    testing = true;
    if (testTimer) clearTimeout(testTimer);
    testTimer = setTimeout(() => {
      testing = false;
      testTimer = null;
    }, 3000);
    try {
      await api.triggerQuickTestEvent(kind);
      checklist.mark('alertTested');
      onNotify(kind === 'follow' ? 'Alerta Follow enviada' : 'Alerta Kicks enviada');
    } catch (err) {
      if (testTimer) {
        clearTimeout(testTimer);
        testTimer = null;
      }
      testing = false;
      onNotify(String(err), 'error');
    }
  }
</script>

<div class="home-wrap">
  <section class="hero" data-search="home-top">
    <h1>
      Bienvenido a KickFlip{status.channelSlug ? `, ${status.channelSlug}` : ''}
    </h1>
  </section>

  <div class="home-grid">
    <section class="col-left">
      <div class="col-head">
        <h2>Tu KickFlip de un vistazo</h2>
      </div>

      <div class="glance-card">
        <div class="setup-strip" class:is-complete={checklistDone}>
          {#if checklistDone}
            <div class="setup-done">
              <span class="setup-mark is-done"><NavIcon name="check" size={12} /></span>
              <span>Todo listo para salir en vivo</span>
            </div>
          {:else}
            <div class="setup-head">
              <span class="setup-title">Puesta en marcha</span>
              <span class="setup-count">{doneCount} de {steps.length}</span>
              <span class="setup-progress" aria-hidden="true">
                <span style={`width: ${(doneCount / steps.length) * 100}%`}></span>
              </span>
            </div>
            <div class="setup-steps">
              {#each steps as step (step.id)}
                <button
                  type="button"
                  class="setup-step"
                  class:is-done={step.done}
                  aria-label={`Ir a ${step.label}`}
                  onclick={() => onNavigate(step.page)}
                >
                  <span class="setup-mark" class:is-done={step.done}>
                    {#if step.done}<NavIcon name="check" size={11} />{/if}
                  </span>
                  <span class="setup-label">{step.label}</span>
                </button>
              {/each}
            </div>
          {/if}
        </div>

        <button
          type="button"
          class="glance-row"
          class:is-ready={sessionReady}
          class:is-off={!sessionReady}
          onclick={() => onNavigate('settings')}
        >
          <div class="row-left">
            <span class="row-icon"><NavIcon name="shield" size={18} /></span>
            <div class="row-body">
              <h3>Sesiones de Kick</h3>
              <p class="muted">
                {status.streamerSession.loggedIn
                  ? `Streamer conectado (@${status.streamerSession.username})${status.botSession.loggedIn ? ` · Bot @${status.botSession.username}` : ''}`
                  : status.oauthConnected
                    ? `Cuenta autorizada (@${status.oauthUsername})${status.botSession.loggedIn ? ` · Bot @${status.botSession.username}` : ''}`
                    : 'Conectá tu cuenta para enviar mensajes y moderar.'}
              </p>
            </div>
          </div>
          <span class="state-pill" class:is-ready={sessionReady} class:is-off={!sessionReady}>
            {sessionReady ? 'Conectada' : 'Opcional'}
          </span>
          <NavIcon name="chevronRight" size={18} />
        </button>

        <button
          type="button"
          class="glance-row"
          class:is-ready={voiceReady}
          class:is-off={!voiceReady}
          onclick={() => onNavigate('tts')}
        >
          <div class="row-left">
            <span class="row-icon"><NavIcon name="volume2" size={18} /></span>
            <div class="row-body">
              <h3>Voz TTS ({config.tts.provider === 'fishAudio' ? 'Fish Audio' : config.tts.provider === 'edgeNeural' ? 'Edge Neural' : 'Sistema'})</h3>
              <p class="muted">
                {config.tts.enabled ? 'Lectura de chat y alertas lista para salir en vivo.' : 'TTS desactivado en este momento.'}
              </p>
            </div>
          </div>
          <span class="state-pill" class:is-ready={voiceReady} class:is-off={!voiceReady}>
            {voiceReady ? 'Activo' : 'Apagado'}
          </span>
          <NavIcon name="chevronRight" size={18} />
        </button>

        <button
          type="button"
          class="glance-row"
          class:is-ready={alertsReady}
          class:needs-attention={!alertsReady}
          onclick={() => onNavigate('alerts')}
        >
          <div class="row-left">
            <span class="row-icon"><NavIcon name="bell" size={18} /></span>
            <div class="row-body">
              <h3>Alertas visuales y sonoras</h3>
              <p class="muted tabular">
                {activeAlertsCount} regla(s) activas · {config.overlays.alertsPaused ? 'Pausadas' : 'Escuchando en vivo'}
              </p>
            </div>
          </div>
          {#if !alertsReady}
            <span class="state-pill is-warn">{config.overlays.alertsPaused ? 'Pausadas' : 'Falta'}</span>
          {:else}
            <span class="state-pill is-ready">Activa</span>
          {/if}
          <NavIcon name="chevronRight" size={18} />
        </button>

        <button
          type="button"
          class="glance-row"
          class:is-ready={config.chatbot.enabled}
          class:is-off={!config.chatbot.enabled}
          onclick={() => onNavigate('chatbot')}
        >
          <div class="row-left">
            <span class="row-icon"><NavIcon name="bot" size={18} /></span>
            <div class="row-body">
              <h3>Chatbot y Timers</h3>
              <p class="muted tabular">
                {activeCommandsCount} comando(s) activos · {config.chatbot.timers.filter((tm) => tm.enabled).length} timer(s)
              </p>
            </div>
          </div>
          <span class="state-pill" class:is-ready={config.chatbot.enabled} class:is-off={!config.chatbot.enabled}>
            {config.chatbot.enabled ? 'Activo' : 'Apagado'}
          </span>
          <NavIcon name="chevronRight" size={18} />
        </button>

        <button
          type="button"
          class="glance-row"
          class:is-ready={config.automod.enabled}
          class:is-off={!config.automod.enabled}
          onclick={() => onNavigate('automod')}
        >
          <div class="row-left">
            <span class="row-icon"><NavIcon name="shield" size={18} /></span>
            <div class="row-body">
              <h3>Automoderación</h3>
              <p class="muted">
                {config.automod.enabled ? 'Protección activa contra spam, enlaces y palabras.' : 'Filtros en pausa.'}
              </p>
            </div>
          </div>
          <span class="state-pill" class:is-ready={config.automod.enabled} class:is-off={!config.automod.enabled}>
            {config.automod.enabled ? 'Activo' : 'Apagado'}
          </span>
          <NavIcon name="chevronRight" size={18} />
        </button>

        <button
          type="button"
          class="glance-row"
          class:is-ready={musicReady}
          class:is-off={!musicReady}
          onclick={() => onNavigate('music')}
        >
          <div class="row-left">
            <span class="row-icon"><NavIcon name="music" size={18} /></span>
            <div class="row-body">
              <h3>Música y Song Requests</h3>
              <p class="muted">
                {#if music?.activeOverlay.active}
                  Sonando: {music.activeOverlay.title}
                {:else if musicReady}
                  Detección automática y cola !sr listos.
                {:else}
                  Desactivado.
                {/if}
              </p>
            </div>
          </div>
          <span class="state-pill" class:is-ready={musicReady} class:is-off={!musicReady}>
            {musicReady ? 'Activo' : 'Apagado'}
          </span>
          <NavIcon name="chevronRight" size={18} />
        </button>
      </div>
    </section>

    <div class="col-right">
      <section class="stack-block">
        <div class="block-head">
          <h2>Sesión actual</h2>
          {#if !connected}<span class="state-pill is-off">Sin conexión</span>{/if}
        </div>
        <div class="glance-card">
          <div class="metric-row">
            <span class="muted">Espectadores</span>
            <strong class="tabular">{connected ? status.viewers : '—'}</strong>
          </div>
          <div class="metric-row">
            <span class="muted">Seguidores del canal</span>
            <strong class="tabular">{connected ? Math.max(status.followers, labels.followers) : '—'}</strong>
          </div>
          <div class="metric-row">
            <span class="muted">Subs en esta sesión</span>
            <strong class="tabular">{connected ? labels.subsSession : '—'}</strong>
          </div>
          <div class="metric-row">
            <span class="muted">Kicks en esta sesión</span>
            <strong class="tabular">{connected ? labels.kicksSession : '—'}</strong>
          </div>
        </div>
        <div class="quick-tests">
          <button
            type="button"
            class="btn btn-secondary"
            disabled={testing}
            onclick={() => triggerTest('follow')}
          >
            <NavIcon name="play" size={14} />
            Probar Follow
          </button>
          <button
            type="button"
            class="btn btn-secondary"
            disabled={testing}
            onclick={() => triggerTest('kicks')}
          >
            <NavIcon name="play" size={14} />
            Probar Kicks
          </button>
        </div>
        <p class="muted quick-note">Se ven en tu overlay de OBS.</p>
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

      <section class="stack-block" data-search="home-diagnostico">
        <div class="block-head">
          <h2>¿Por qué no funcionó?</h2>
          <button type="button" class="link-btn" onclick={() => void refreshDiagnostics()}>
            Actualizar
          </button>
        </div>

        <div class="diag-card">
          <div class="diag-line">
            <span class="muted">Servidor de widgets</span>
            <span
              class="state-pill"
              class:is-ready={serverOk === true}
              class:is-warn={serverOk === false}
              class:is-off={serverOk === null}
            >
              {serverOk === true ? 'Activo' : serverOk === false ? 'Sin respuesta' : 'Comprobando…'}
            </span>
          </div>
          <div class="diag-line">
            <span class="muted">Overlays conectados</span>
            <span class="diag-counts tabular">
              {chatClients} chat · {alertsClients} alertas
            </span>
          </div>

          {#if alertsClients > 1 || overlayClients?.alertsDuplicates}
            <p class="diag-warn">
              Hay más de una fuente de alertas conectada. En OBS dejá una sola y activá
              «Apagar fuente cuando no esté visible» para evitar audio duplicado.
            </p>
          {/if}
          {#if serverOk === false}
            <p class="diag-warn">
              El servidor local no responde. Revisá el puerto en Ajustes o si otro programa lo ocupa.
            </p>
          {/if}
          {#if !hasOverlayIssue && activity.length === 0}
            <p class="muted diag-empty">
              Sin novedades. Cuando una alerta o el TTS se omita, el motivo va a aparecer acá.
            </p>
          {/if}

          {#if activity.length > 0}
            <div class="activity-list">
              {#each visibleActivity as item (item.id)}
                <div
                  class="activity-row"
                  class:is-skipped={item.outcome === 'skipped'}
                  class:is-error={item.outcome === 'error'}
                >
                  <span class="activity-dot" aria-hidden="true"></span>
                  <div class="activity-body">
                    <strong>{item.title}</strong>
                    <p class="muted">{item.detail}</p>
                  </div>
                  <span class="muted activity-time">{relativeTime(item.at)}</span>
                </div>
              {/each}
            </div>
            {#if activity.length > 6}
              <button
                type="button"
                class="link-btn activity-more"
                onclick={() => (showAllActivity = !showAllActivity)}
              >
                {showAllActivity ? 'Ver menos' : `Ver todo (${activity.length})`}
              </button>
            {/if}
          {/if}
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

  /* Puesta en marcha dentro del panel de vistazo */
  .setup-strip {
    padding: 11px 16px 12px;
    border-bottom: 1px solid var(--border-subtle);
    background-color: var(--bg-surface-low);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .setup-strip.is-complete {
    padding: 12px 16px;
  }

  .setup-head {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .setup-title {
    font-size: var(--text-sm);
    font-weight: 700;
    color: var(--text-primary);
  }

  .setup-count {
    font-size: 0.75rem;
    color: var(--text-secondary);
    margin-left: auto;
    white-space: nowrap;
  }

  .setup-progress {
    width: 84px;
    height: 4px;
    border-radius: 999px;
    background-color: var(--bg-elevated);
    overflow: hidden;
    flex-shrink: 0;
  }

  .setup-progress span {
    display: block;
    height: 100%;
    background-color: var(--accent-success);
    border-radius: 999px;
    transition: width var(--dur-med) var(--ease-state);
  }

  .setup-steps {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(135px, 1fr));
    gap: 4px 8px;
  }

  .setup-step {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 4px 6px;
    margin-left: -6px;
    border-radius: var(--radius-sm);
    color: var(--text-primary);
    text-align: left;
    font-size: var(--text-sm);
    min-width: 0;
    transition: background-color var(--dur-fast) var(--ease-state);
  }

  .setup-step:hover {
    background-color: var(--bg-elevated);
  }

  .setup-step.is-done {
    color: var(--text-secondary);
  }

  .setup-mark {
    width: 17px;
    height: 17px;
    border-radius: 50%;
    border: 1px solid var(--border-strong);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    color: var(--on-secondary-container);
  }

  .setup-mark.is-done {
    background-color: var(--secondary-container);
    border-color: var(--secondary-container);
  }

  .setup-label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .setup-done {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: var(--text-sm);
    font-weight: 600;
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

  .col-head,
  .block-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 26px;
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
    gap: 12px;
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
    flex: 1;
  }

  .row-body {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .row-icon {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--text-secondary);
  }

  .glance-row.needs-attention .row-icon {
    color: var(--accent-warn);
  }

  .glance-row.is-off .row-icon {
    color: var(--text-muted);
  }

  .glance-row.needs-attention {
    border-left: 3px solid var(--accent-warn);
    padding-left: 13px;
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

  .quick-note {
    margin-top: -4px;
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

  .link-btn {
    font-size: 0.75rem;
    color: var(--kick-neon);
    opacity: 0.9;
  }

  .link-btn:hover {
    text-decoration: underline;
  }

  .diag-card {
    padding: 12px 14px;
    border-radius: var(--radius-md);
    border: 1px solid var(--border-subtle);
    background-color: var(--bg-asphalt);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .diag-line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    font-size: var(--text-sm);
  }

  .diag-counts {
    color: var(--text-secondary);
  }

  .diag-warn {
    margin: 2px 0;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background-color: rgba(255, 184, 0, 0.1);
    border: 1px solid rgba(255, 184, 0, 0.35);
    color: var(--text-primary);
    font-size: 0.75rem;
    line-height: 1.45;
  }

  .diag-empty {
    margin: 2px 0 0;
    font-size: 0.75rem;
    line-height: 1.45;
  }

  .activity-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin-top: 4px;
    border-top: 1px solid var(--border-subtle);
    padding-top: 8px;
  }

  .activity-row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 6px 2px;
  }

  .activity-dot {
    width: 7px;
    height: 7px;
    margin-top: 5px;
    border-radius: 50%;
    background-color: var(--accent-success);
    flex-shrink: 0;
  }

  .activity-row.is-skipped .activity-dot {
    background-color: var(--accent-warn, #ffb800);
  }

  .activity-row.is-error .activity-dot {
    background-color: var(--accent-danger, #ff6b6b);
  }

  .activity-body {
    min-width: 0;
    flex: 1;
  }

  .activity-body strong {
    font-size: 0.78rem;
    font-weight: 600;
  }

  .activity-body p {
    margin: 1px 0 0;
    font-size: 0.72rem;
    line-height: 1.4;
  }

  .activity-time {
    font-size: 0.68rem;
    white-space: nowrap;
    flex-shrink: 0;
  }

  .activity-more {
    align-self: flex-start;
    margin-top: 2px;
  }
</style>
