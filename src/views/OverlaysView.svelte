<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import { openUrl } from '@tauri-apps/plugin-opener';
  import NavIcon from '../components/NavIcon.svelte';
  import HelpTip from '../components/HelpTip.svelte';
  import SaveBadge from '../components/SaveBadge.svelte';
  import PreviewState from '../components/PreviewState.svelte';
  import { api } from '../lib/api';
  import { bindAutosave, createAutosave } from '../lib/autosave.svelte';
  import { checklist } from '../lib/checklist.svelte';
  import { overlayHealth, checkOverlayServer } from '../lib/overlayHealth.svelte';
  import { uiMode } from '../lib/uiMode.svelte';
  import { t } from '../lib/i18n';
  import type { AppConfig, BrbOverlayConfig, OverlayClients, OverlaysConfig } from '../lib/types';

  type WidgetId = 'alerts' | 'chat' | 'goals' | 'labels' | 'nowplaying' | 'brb';

  const DEFAULT_BRB: BrbOverlayConfig = {
    showTitle: true,
    title: 'YA EMPEZAMOS',
    subtitle: 'Preparando el stream · En breve arrancamos',
    accentColor: '#53FC18',
    showSocials: false,
    socials: [
      { platform: 'kick', handle: '' },
      { platform: 'instagram', handle: '' },
      { platform: 'x', handle: '' },
      { platform: 'youtube', handle: '' }
    ],
    countdownEnabled: false,
    countdownMinutes: 5,
    countdownEndsAt: 0
  };

  const BRB_PRESETS = [
    {
      label: 'Ya empezamos',
      title: 'YA EMPEZAMOS',
      subtitle: 'Preparando el stream · En breve arrancamos'
    },
    {
      label: 'Ya volvemos',
      title: 'YA VOLVEMOS',
      subtitle: 'Pausa corta · No te vayas del stream'
    },
    {
      label: 'Gracias por pasar',
      title: 'GRACIAS POR PASAR',
      subtitle: 'Nos vemos en el próximo directo'
    }
  ] as const;

  interface Props {
    config: AppConfig;
    overlayBaseUrl: string;
    onSave: (next: AppConfig) => Promise<boolean>;
    onNotify: (msg: string, kind?: 'success' | 'error' | 'info') => void;
    onNavigate: (tab: 'alerts' | 'settings') => void;
  }

  let { config, overlayBaseUrl, onSave, onNotify, onNavigate }: Props = $props();
  let overlays = $state<OverlaysConfig>(
    untrack(() => {
      const snap = $state.snapshot(config.overlays);
      return {
        ...snap,
        brb: snap.brb ? { ...DEFAULT_BRB, ...snap.brb } : structuredClone(DEFAULT_BRB)
      };
    })
  );
  let selectedId = $state<WidgetId>('alerts');
  let selectedLabel = $state('latest_follower');
  let selectedGoal = $state('followers');
  let showUrlDetails = $state(false);
  let showObsHelp = $state(false);
  let previewKey = $state(0);
  let testing = $state(false);
  let testTimer: ReturnType<typeof setTimeout> | null = null;
  let brbPreviewTimer: ReturnType<typeof setTimeout> | null = null;
  let previewIframe = $state<HTMLIFrameElement | null>(null);
  let brbPreviewWidth = $state(560);
  let healthTimer: ReturnType<typeof setInterval> | null = null;
  let clientsTimer: ReturnType<typeof setInterval> | null = null;
  let overlayClients = $state<OverlayClients | null>(null);
  const previewState = $derived(overlayHealth.server);
  const brbPreviewScale = $derived(Math.max(0.1, brbPreviewWidth / 1920));
  const alertsClients = $derived(overlayClients?.counts?.alerts ?? 0);

  async function refreshClients(): Promise<void> {
    try {
      overlayClients = await api.overlayClients();
    } catch {
      overlayClients = null;
    }
  }

  const saver = createAutosave(save);
  const onField = bindAutosave(saver);

  function pushBrbPreview(): void {
    if (selectedId !== 'brb' || !overlays.brb || !previewIframe?.contentWindow) return;
    previewIframe.contentWindow.postMessage(
      { type: 'kickflip:brb-preview', brb: $state.snapshot(overlays.brb) },
      '*'
    );
  }

  $effect(() => {
    if (selectedId === 'brb' && overlays.brb) {
      const snap = $state.snapshot(overlays.brb);
      if (brbPreviewTimer) clearTimeout(brbPreviewTimer);
      brbPreviewTimer = setTimeout(() => {
        brbPreviewTimer = null;
        previewIframe?.contentWindow?.postMessage({ type: 'kickflip:brb-preview', brb: snap }, '*');
      }, 120);
    }
  });

  function finishTest(): void {
    if (testTimer) {
      clearTimeout(testTimer);
      testTimer = null;
    }
    testing = false;
  }

  async function runTest(): Promise<void> {
    if (testing || !activeWidget.testKind) return;
    testing = true;
    const maxWait = activeWidget.id === 'alerts' ? 5400 : 1400;
    testTimer = setTimeout(finishTest, maxWait);
    try {
      await api.triggerQuickTestEvent(activeWidget.testKind);
    } catch (err) {
      finishTest();
      onNotify(String(err), 'error');
    }
  }

  function handleWindowMessage(ev: MessageEvent): void {
    if (
      ev.origin !== window.location.origin &&
      !ev.origin.startsWith('http://127.0.0.1:') &&
      !ev.origin.startsWith('http://localhost:')
    ) {
      return;
    }
    if (ev.data?.type === 'kickflip:preview-alert-done') {
      finishTest();
    }
  }

  function retryPreview(): void {
    previewKey += 1;
    void checkOverlayServer(overlayBaseUrl);
  }

  onMount(() => {
    window.addEventListener('message', handleWindowMessage);
    void checkOverlayServer(overlayBaseUrl);
    void refreshClients();
    healthTimer = setInterval(() => {
      void checkOverlayServer(overlayBaseUrl);
    }, 15000);
    clientsTimer = setInterval(() => {
      void refreshClients();
    }, 3000);
  });

  onDestroy(() => {
    void saver.flush();
    window.removeEventListener('message', handleWindowMessage);
    if (healthTimer) {
      clearInterval(healthTimer);
      healthTimer = null;
    }
    if (clientsTimer) {
      clearInterval(clientsTimer);
      clientsTimer = null;
    }
    if (brbPreviewTimer) {
      clearTimeout(brbPreviewTimer);
      brbPreviewTimer = null;
    }
    finishTest();
  });

  const tok = $derived(encodeURIComponent(config.overlayToken));

  const widgetCards = $derived([
    {
      id: 'alerts' as const,
      name: t('overlays.alertsName'),
      desc: 'Muestra follows, subs y Kicks',
      obsSize: '800×400',
      url: `${overlayBaseUrl}/alerts?token=${tok}`,
      path: '/alerts',
      testKind: 'follow' as const
    },
    {
      id: 'chat' as const,
      name: t('overlays.chatName'),
      desc: 'Mensajes del chat en pantalla',
      obsSize: '420×600',
      url: `${overlayBaseUrl}/chat?token=${tok}`,
      path: '/chat',
      testKind: 'chat' as const
    },
    {
      id: 'goals' as const,
      name: t('overlays.goalsName'),
      desc: 'Progreso de followers, subs o Kicks',
      obsSize: '500×120',
      url: `${overlayBaseUrl}/goals?goal=${selectedGoal}&token=${tok}`,
      path: `/goals?goal=${selectedGoal}`,
      testKind: null
    },
    {
      id: 'labels' as const,
      name: t('overlays.labelsName'),
      desc: 'Último follower, viewers o dato fijo',
      obsSize: '400×80',
      url: `${overlayBaseUrl}/labels?label=${selectedLabel}&token=${tok}`,
      path: `/labels?label=${selectedLabel}`,
      testKind: null
    },
    {
      id: 'nowplaying' as const,
      name: t('overlays.nowPlayingName'),
      desc: 'Muestra la canción que suena',
      obsSize: '460×110',
      url: `${overlayBaseUrl}/nowplaying?token=${tok}`,
      path: '/nowplaying',
      testKind: null
    },
    {
      id: 'brb' as const,
      name: t('overlays.brbName'),
      desc: 'Ya empezamos, BRB o cierre con loop animado',
      obsSize: '1920×1080',
      url: `${overlayBaseUrl}/brb?token=${tok}`,
      path: '/brb',
      testKind: null
    }
  ]);

  function applyBrbPreset(title: string, subtitle: string): void {
    overlays.brb.showTitle = true;
    overlays.brb.title = title;
    overlays.brb.subtitle = subtitle;
    saver.schedule();
  }

  function setBrbAccent(color: string): void {
    overlays.brb.accentColor = color;
    saver.schedule();
  }

  async function startBrbCountdown(): Promise<void> {
    const mins = Math.min(180, Math.max(1, Number(overlays.brb.countdownMinutes) || 5));
    overlays.brb.countdownMinutes = mins;
    overlays.brb.countdownEnabled = true;
    overlays.brb.countdownEndsAt = Date.now() + mins * 60_000;
    saver.cancel();
    await save();
  }

  async function stopBrbCountdown(): Promise<void> {
    overlays.brb.countdownEndsAt = 0;
    saver.cancel();
    await save();
  }

  function addBrbSocial(): void {
    if (overlays.brb.socials.length >= 6) return;
    overlays.brb.socials = [...overlays.brb.socials, { platform: 'kick', handle: '' }];
    saver.schedule();
  }

  function removeBrbSocial(index: number): void {
    overlays.brb.socials = overlays.brb.socials.filter((_, i) => i !== index);
    saver.schedule();
  }

  const activeWidget = $derived(
    widgetCards.find((w) => w.id === selectedId) ?? widgetCards[0]
  );

  async function copyUrl(url: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(url);
      checklist.mark('obsCopied');
      onNotify('URL copiada. Pegala en OBS como fuente de navegador.');
    } catch (err) {
      onNotify(String(err), 'error');
    }
  }

  async function copySize(size: string, part: 'width' | 'height'): Promise<void> {
    const [width, height] = size.split(/[×x]/).map((value) => value.trim());
    const value = part === 'width' ? width : height;
    try {
      await navigator.clipboard.writeText(value);
      onNotify(`${part === 'width' ? 'Ancho' : 'Alto'} copiado: ${value}`);
    } catch (err) {
      onNotify(String(err), 'error');
    }
  }

  async function openExternal(url: string): Promise<void> {
    try {
      await openUrl(url);
    } catch {
      window.open(url, '_blank');
    }
  }

  async function save(): Promise<boolean> {
    const latest = $state.snapshot(config);
    const snap = $state.snapshot(overlays);
    snap.chatFontSize = Math.min(28, Math.max(12, Math.round(Number(snap.chatFontSize) || 16)));
    snap.alertsPaused = latest.overlays.alertsPaused;
    for (const [k, goal] of Object.entries(snap.goals)) {
      goal.target = Math.max(1, Math.round(Number(goal.target) || 1));
      if (latest.overlays.goals[k]) {
        goal.current = latest.overlays.goals[k].current;
      }
    }
    if (snap.brb) {
      snap.brb.countdownMinutes = Math.min(
        180,
        Math.max(1, Math.round(Number(snap.brb.countdownMinutes) || 5))
      );
    }
    overlays = snap;
    return await onSave({ ...latest, overlays: snap });
  }
</script>

<section class="view" oninput={onField} onchange={onField}>
  <div class="view-header">
    <div class="title-line">
      <h1>{t('overlays.title')}</h1>
      <HelpTip
        text="Cada widget es una ventana que se agrega en OBS. Elegí uno, copiá su enlace y pegalo en una fuente de navegador."
        align="left" guideId="widgets"
      />
    </div>
    <SaveBadge state={saver.state} />
  </div>

  <div class="widgets-grid">
    <div class="panel list-col" data-search="widgets-lista">
      <h2>Elegí un widget</h2>
      <div class="widget-list">
        {#each widgetCards as w (w.id)}
          <div
            class="widget-row"
            class:is-selected={selectedId === w.id}
            role="button"
            tabindex="0"
            onclick={() => (selectedId = w.id)}
            onkeydown={(e) => {
              if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault();
                selectedId = w.id;
              }
            }}
          >
            <div class="widget-info">
              <strong>{w.name}</strong>
              <span class="muted">{w.desc}</span>
            </div>
          </div>
        {/each}
      </div>
    </div>

    <div class="panel config-col">
      <div class="preview-head">
        <div class="title-with-size">
          <h2>{activeWidget.name}</h2>
          <span class="size-badge mono">OBS {activeWidget.obsSize}</span>
        </div>
        <div class="inline-row">
          <button
            type="button"
            class="btn btn-primary"
            data-search="widgets-copiar"
            onclick={() => copyUrl(activeWidget.url)}
          >
            <NavIcon name="copy" size={15} />
            Copiar para OBS
          </button>
          {#if activeWidget.testKind}
            <button
              type="button"
              class="btn btn-secondary"
              disabled={testing}
              onclick={runTest}
            >
              {testing ? 'Probando...' : t('overlays.testOverlay')}
            </button>
          {/if}
          <button
            type="button"
            class="btn btn-ghost"
            title={t('overlays.openPreview')}
            onclick={() => openExternal(`${activeWidget.url}&preview=1`)}
          >
            <NavIcon name="externalLink" size={16} />
            <span>{t('overlays.openPreview')}</span>
          </button>
        </div>
      </div>
      <div class="size-copy-row">
        <p class="field-hint">
          En OBS, creá una fuente de <strong>Navegador</strong> y usá exactamente
          {activeWidget.obsSize} px.
        </p>
        <div class="inline-row size-copy-actions">
          <button
            type="button"
            class="btn btn-ghost btn-sm"
            title="Copiar ancho recomendado"
            onclick={() => copySize(activeWidget.obsSize, 'width')}
          >
            Copiar ancho
          </button>
          <button
            type="button"
            class="btn btn-ghost btn-sm"
            title="Copiar alto recomendado"
            onclick={() => copySize(activeWidget.obsSize, 'height')}
          >
            Copiar alto
          </button>
        </div>
      </div>

      <div class="server-line" class:is-ok={previewState === 'ok'} class:is-error={previewState === 'error'}>
        <span class="server-dot" class:is-ok={previewState === 'ok'} class:is-error={previewState === 'error'}></span>
        {#if previewState === 'checking'}
          Comprobando el servidor local…
        {:else if previewState === 'ok'}
          Servidor local activo · {overlayHealth.serverLatency} ms
        {:else}
          <span>El servidor local no responde. Si el puerto está ocupado, cambialo.</span>
          <button type="button" class="link-btn" onclick={() => onNavigate('settings')}>Revisar puerto</button>
        {/if}
      </div>

      {#if selectedId === 'alerts' && alertsClients > 1}
        <div class="clients-warning">
          <strong>Hay {alertsClients} fuentes de alertas conectadas.</strong>
          Es la causa más común de TTS o sonidos duplicados: en OBS revisá que no tengas la
          fuente «alertas» repetida (o en dos escenas) y activá «Apagar fuente cuando no esté
          visible».
        </div>
      {:else if selectedId === 'alerts' && alertsClients === 1}
        <div class="clients-ok">1 fuente de alertas conectada · el TTS suena una sola vez.</div>
      {/if}

      <button
        type="button"
        class="advanced-toggle obs-help-toggle"
        class:is-open={showObsHelp}
        aria-expanded={showObsHelp}
        onclick={() => (showObsHelp = !showObsHelp)}
      >
        <span class="chev"><NavIcon name="chevronDown" size={16} /></span>
        <span>¿Cómo lo pego en OBS?</span>
      </button>

      {#if showObsHelp}
        <div class="obs-help">
          <p><strong>1.</strong> En OBS, agregá una fuente con el <strong>+</strong>.</p>
          <p><strong>2.</strong> Elegí <strong>Navegador</strong>.</p>
          <p><strong>3.</strong> Pegá la URL que copiaste y poné el tamaño {activeWidget.obsSize}.</p>
        </div>
      {/if}

      {#if selectedId === 'brb'}
        <div class="brb-preview-shell" bind:clientWidth={brbPreviewWidth}>
          {#if previewState === 'ok'}
            {#key previewKey}
              <iframe
                bind:this={previewIframe}
                class="brb-scaled-frame"
                style={`transform: scale(${brbPreviewScale});`}
                title="Vista previa overlay"
                src={`${overlayBaseUrl}${activeWidget.path}?token=${tok}&preview=1`}
                onload={pushBrbPreview}
              ></iframe>
            {/key}
            <span class="preview-static-tag">Vista previa estática · En OBS corre animado</span>
          {:else}
            <PreviewState {previewState} onRetry={retryPreview} />
          {/if}
        </div>
      {:else}
        <div class="preview-frame-wrap">
          {#if previewState === 'ok'}
            {#key previewKey}
              <iframe
                class="preview-frame"
                title="Vista previa overlay"
                src={`${overlayBaseUrl}${activeWidget.path}${activeWidget.path.includes('?') ? '&' : '?'}token=${tok}&preview=1`}
              ></iframe>
            {/key}
          {:else}
            <PreviewState {previewState} onRetry={retryPreview} />
          {/if}
        </div>
      {/if}

      <div class="widget-controls">
        {#if selectedId === 'chat'}
          <div class="two-cols">
            <label class="field">
              <span class="muted">Tema de Chat</span>
              <select class="select" bind:value={overlays.chatTheme}>
                <option value="street">Street Neon</option>
                <option value="minimal">Minimal Oscuro</option>
                <option value="compact">Texto flotante</option>
              </select>
              <span class="field-hint">Cambia el fondo y el estilo de los mensajes en el overlay.</span>
            </label>
            <label class="field">
              <span class="muted">Tamaño texto (px)</span>
              <input class="input tabular" type="number" min="12" max="28" bind:value={overlays.chatFontSize} />
              <span class="field-hint">Si el chat se ve chico en OBS, subilo de a 2 px.</span>
            </label>
          </div>
        {:else if selectedId === 'goals'}
          <div class="three-cols">
            <label class="field">
              <span class="muted">Tipo de meta</span>
              <select class="select" bind:value={selectedGoal}>
                <option value="followers">Followers</option>
                <option value="subs">Subs</option>
                <option value="kicks">Kicks</option>
              </select>
              <span class="field-hint">Qué contador muestra esta fuente de OBS.</span>
            </label>
            {#if overlays.goals[selectedGoal]}
              <label class="field">
                <span class="muted">Título</span>
                <input class="input" type="text" bind:value={overlays.goals[selectedGoal].title} />
                <span class="field-hint">Texto que aparece arriba de la barra.</span>
              </label>
              <label class="field">
                <span class="muted">Objetivo</span>
                <input class="input tabular" type="number" min="1" bind:value={overlays.goals[selectedGoal].target} />
                <span class="field-hint">La barra se llena al llegar a este número.</span>
              </label>
            {/if}
          </div>
        {:else if selectedId === 'labels'}
          <label class="field">
            <span class="muted">Dato a mostrar en OBS</span>
            <select class="select" bind:value={selectedLabel}>
              <option value="latest_follower">Último seguidor</option>
              <option value="latest_sub">Última sub</option>
              <option value="latest_kicks">Últimos Kicks</option>
              <option value="top_kicks">Top Kicks</option>
              <option value="viewers">Viewers</option>
              <option value="now_playing">Canción actual</option>
            </select>
            <span class="field-hint">Cada etiqueta es una fuente de OBS distinta; copiá la URL después de elegir.</span>
          </label>
        {:else if selectedId === 'alerts'}
          <div class="alerts-link-row">
            <p class="muted">
              «Alertas» decide qué eventos se muestran y con qué sonido; este widget es solo la
              fuente de OBS que los dibuja. Es la misma alerta, no hace falta agregar otra fuente.
            </p>
            <button type="button" class="btn btn-secondary" onclick={() => onNavigate('alerts')}>
              Ir a Alertas
            </button>
          </div>
        {:else if selectedId === 'brb'}
          <div class="brb-controls">
            <div class="brb-section">
              <span class="muted">Escena rápida</span>
              <span class="field-hint">Rellena el título y el subtítulo con un preset; después podés editarlos.</span>
              <div class="preset-row">
                {#each BRB_PRESETS as preset (preset.label)}
                  <button
                    type="button"
                    class="btn btn-secondary btn-sm"
                    onclick={() => applyBrbPreset(preset.title, preset.subtitle)}
                  >
                    {preset.label}
                  </button>
                {/each}
              </div>
            </div>

            <div class="brb-section">
              <label class="switch">
                <input type="checkbox" bind:checked={overlays.brb.showTitle} />
                <span>Mostrar título en pantalla</span>
              </label>

              {#if overlays.brb.showTitle}
                <div class="two-cols">
                  <label class="field">
                    <span class="muted">Título principal</span>
                    <input class="input" type="text" maxlength="60" bind:value={overlays.brb.title} />
                    <span class="field-hint">Lo que se lee grande sobre el loop animado.</span>
                  </label>
                  <label class="field">
                    <span class="muted">Subtítulo opcional</span>
                    <input
                      class="input"
                      type="text"
                      maxlength="90"
                      placeholder="Dejalo vacío para ocultarlo"
                      bind:value={overlays.brb.subtitle}
                    />
                    <span class="field-hint">Una línea extra, por ejemplo «Volvemos en unos minutos».</span>
                  </label>
                </div>
              {/if}
            </div>

            <div class="brb-row-split">
              <div class="field">
                <span class="muted">Color de acento</span>
                <div class="accent-row">
                  <button
                    type="button"
                    class="accent-chip"
                    class:is-active={overlays.brb.accentColor.toUpperCase() === '#53FC18'}
                    onclick={() => setBrbAccent('#53FC18')}
                  >
                    <span class="swatch" style="background:#53FC18"></span>
                    <span>Verde Kick</span>
                  </button>
                  <button
                    type="button"
                    class="accent-chip"
                    class:is-active={overlays.brb.accentColor.toUpperCase() === '#F7A678'}
                    onclick={() => setBrbAccent('#F7A678')}
                  >
                    <span class="swatch" style="background:#F7A678"></span>
                    <span>Atardecer</span>
                  </button>
                  <input
                    class="color-picker"
                    type="color"
                    aria-label="Color de acento personalizado"
                    bind:value={overlays.brb.accentColor}
                  />
                  <span class="mono hex-label">{overlays.brb.accentColor}</span>
                </div>
              </div>
            </div>

            <div class="brb-section">
              <label class="switch">
                <input type="checkbox" bind:checked={overlays.brb.countdownEnabled} />
                <span>Mostrar cuenta regresiva</span>
              </label>
              <span class="field-hint">Se calcula con la hora de tu PC; Reiniciar la pone en marcha.</span>

              {#if overlays.brb.countdownEnabled}
                <div class="countdown-row">
                  <label class="field countdown-mins">
                    <span class="muted">Minutos</span>
                    <input
                      class="input tabular"
                      type="number"
                      min="1"
                      max="180"
                      bind:value={overlays.brb.countdownMinutes}
                    />
                  </label>
                  <button type="button" class="btn btn-secondary btn-sm" onclick={startBrbCountdown}>
                    Iniciar / Reiniciar
                  </button>
                  {#if overlays.brb.countdownEndsAt > 0}
                    <button type="button" class="btn btn-ghost btn-sm" onclick={stopBrbCountdown}>
                      Detener
                    </button>
                  {/if}
                </div>
              {/if}
            </div>

            <div class="brb-section">
              <div class="socials-head">
                <label class="switch">
                  <input type="checkbox" bind:checked={overlays.brb.showSocials} />
                  <span>Mostrar redes sociales</span>
                </label>
                {#if overlays.brb.showSocials && overlays.brb.socials.length < 6}
                  <button type="button" class="btn btn-secondary btn-sm" onclick={addBrbSocial}>
                    + Agregar red
                  </button>
                {/if}
              </div>

              {#if overlays.brb.showSocials}
                <div class="socials-list">
                  {#each overlays.brb.socials as social, i (i)}
                    <div class="social-edit-row">
                      <select class="select social-plat" bind:value={social.platform}>
                        <option value="kick">Kick</option>
                        <option value="instagram">Instagram</option>
                        <option value="x">X / Twitter</option>
                        <option value="youtube">YouTube</option>
                        <option value="tiktok">TikTok</option>
                        <option value="discord">Discord</option>
                      </select>
                      <input
                        class="input"
                        type="text"
                        maxlength="60"
                        placeholder="@tuusuario (vacío = oculto)"
                        bind:value={social.handle}
                      />
                      <button
                        type="button"
                        class="btn btn-ghost btn-sm"
                        title="Quitar red"
                        onclick={() => removeBrbSocial(i)}
                      >
                        ✕
                      </button>
                    </div>
                  {/each}
                </div>
              {/if}
            </div>
          </div>
        {:else if selectedId === 'nowplaying'}
          <p class="muted">Se actualiza solo con lo que suena en tu PC o con la cola de Música.</p>
        {/if}

        <div>
          {#if !uiMode.simple}
            <button
              type="button"
              class="advanced-toggle"
              class:is-open={showUrlDetails}
              onclick={() => (showUrlDetails = !showUrlDetails)}
              aria-expanded={showUrlDetails}
            >
              <span class="chev"><NavIcon name="chevronDown" size={16} /></span>
              <span>Ver enlace completo</span>
            </button>

            {#if showUrlDetails}
              <div class="advanced-box">
                <input class="input mono url-box" type="text" readonly value={activeWidget.url} />
              </div>
            {/if}
          {/if}
        </div>
      </div>
    </div>
  </div>
</section>

<style>
  .view,
  .widget-list,
  .config-col,
  .widget-controls {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .view-header,
  .preview-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }

  .title-line {
    display: flex;
    align-items: center;
  }

  .server-line {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    font-size: 0.75rem;
    color: var(--text-muted);
    margin-top: 2px;
  }

  .server-line.is-ok {
    color: var(--text-secondary);
  }

  .server-line.is-error {
    color: var(--accent-warn);
  }

  .clients-warning {
    margin-top: 8px;
    padding: 10px 12px;
    border-radius: 10px;
    border: 1px solid color-mix(in srgb, var(--accent-warn) 45%, transparent);
    background: color-mix(in srgb, var(--accent-warn) 12%, transparent);
    color: var(--text-secondary);
    font-size: 0.78rem;
    line-height: 1.45;
  }

  .clients-warning strong {
    display: block;
    color: var(--accent-warn);
    margin-bottom: 2px;
  }

  .clients-ok {
    margin-top: 8px;
    font-size: 0.75rem;
    color: var(--text-muted);
  }

  .server-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background-color: var(--text-muted);
    flex-shrink: 0;
  }

  .server-dot.is-ok {
    background-color: var(--accent-success);
  }

  .server-dot.is-error {
    background-color: var(--accent-warn);
  }

  .link-btn {
    font-size: 0.75rem;
    font-weight: 700;
    color: var(--secondary);
    text-decoration: underline;
    cursor: pointer;
  }

  .obs-help-toggle {
    align-self: flex-start;
    margin-top: 2px;
  }

  .obs-help {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 10px 12px;
    margin-top: -4px;
    border-radius: var(--radius-md);
    background-color: var(--bg-asphalt);
    border: 1px solid var(--border-subtle);
    font-size: var(--text-sm);
    color: var(--text-secondary);
  }

  .obs-help p {
    margin: 0;
  }

  .obs-help strong {
    color: var(--text-primary);
  }

  .widgets-grid {
    display: grid;
    grid-template-columns: 1fr 1.1fr;
    gap: 16px;
    align-items: start;
  }

  @media (max-width: 1150px) {
    .widgets-grid {
      grid-template-columns: 1fr;
    }
  }

  .list-col h2 {
    margin-bottom: 12px;
  }

  .widget-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    background-color: var(--bg-asphalt);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    cursor: pointer;
    transition:
      border-color var(--dur-fast) var(--ease-state),
      background-color var(--dur-fast) var(--ease-state);
  }

  .widget-row:hover {
    border-color: var(--border-strong);
  }

  .widget-row.is-selected {
    border-color: var(--kick-neon);
    background-color: var(--bg-elevated);
  }

  .widget-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .title-with-size {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .size-copy-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .size-copy-actions {
    flex-shrink: 0;
  }

  .size-badge {
    padding: 2px 8px;
    border-radius: var(--radius-sm);
    background-color: var(--bg-asphalt);
    border: 1px solid var(--border-subtle);
    font-size: 0.75rem;
    color: var(--text-secondary);
  }

  .inline-row {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .two-cols {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }

  .three-cols {
    display: grid;
    grid-template-columns: 1fr 1fr 100px;
    gap: 10px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .url-box {
    font-size: var(--text-sm);
    color: var(--text-secondary);
  }

  .preview-frame-wrap {
    position: relative;
    width: 100%;
    height: 240px;
  }

  .preview-frame {
    width: 100%;
    height: 100%;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    background:
      linear-gradient(45deg, #101417 25%, transparent 25%),
      linear-gradient(-45deg, #101417 25%, transparent 25%),
      linear-gradient(45deg, transparent 75%, #101417 75%),
      linear-gradient(-45deg, transparent 75%, #101417 75%);
    background-size: 16px 16px;
    background-position: 0 0, 0 8px, 8px -8px, -8px 0;
  }

  .alerts-link-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .alerts-link-row p {
    margin: 0;
  }
  .brb-preview-shell {
    position: relative;
    width: 100%;
    aspect-ratio: 16 / 9;
    overflow: hidden;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    background-color: #101417;
  }

  .brb-scaled-frame {
    position: absolute;
    top: 0;
    left: 0;
    width: 1920px;
    height: 1080px;
    transform-origin: top left;
    border: 0;
    pointer-events: none;
  }

  .preview-static-tag {
    position: absolute;
    left: 8px;
    bottom: 8px;
    padding: 3px 8px;
    border-radius: var(--radius-sm);
    background: rgba(13, 18, 12, 0.78);
    border: 1px solid var(--border-subtle);
    font-size: 0.72rem;
    color: var(--text-secondary);
    pointer-events: none;
  }

  .brb-controls,
  .brb-section,
  .socials-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .brb-section {
    padding-top: 8px;
    border-top: 1px solid var(--border-subtle);
  }

  .preset-row,
  .accent-row,
  .countdown-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .socials-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
  }

  .btn-sm {
    padding: 6px 10px;
    font-size: var(--text-sm);
  }

  .accent-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    background-color: var(--bg-asphalt);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
    font-size: var(--text-sm);
    cursor: pointer;
  }

  .accent-chip.is-active {
    border-color: var(--kick-neon);
    background-color: var(--bg-elevated);
  }

  .swatch {
    width: 12px;
    height: 12px;
    border-radius: 3px;
    border: 1px solid rgba(255, 255, 255, 0.25);
  }

  .color-picker {
    width: 36px;
    height: 30px;
    padding: 2px;
    background: var(--bg-asphalt);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    cursor: pointer;
  }

  .hex-label {
    font-size: 0.78rem;
    color: var(--text-secondary);
  }

  .countdown-mins {
    width: 96px;
  }

  .countdown-row {
    align-items: flex-end;
  }

  .social-edit-row {
    display: grid;
    grid-template-columns: 130px 1fr auto;
    gap: 8px;
    align-items: center;
  }
</style>
