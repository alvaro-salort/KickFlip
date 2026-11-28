<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import { openUrl } from '@tauri-apps/plugin-opener';
  import NavIcon from '../components/NavIcon.svelte';
  import { api } from '../lib/api';
  import { t } from '../lib/i18n';
  import type { AppConfig, OverlaysConfig } from '../lib/types';

  type WidgetId = 'alerts' | 'chat' | 'goals' | 'labels' | 'nowplaying';

  interface Props {
    config: AppConfig;
    overlayBaseUrl: string;
    onSave: (next: AppConfig) => Promise<void>;
    onNotify: (msg: string) => void;
  }

  let { config, overlayBaseUrl, onSave, onNotify }: Props = $props();
  let overlays = $state<OverlaysConfig>(untrack(() => $state.snapshot(config.overlays)));
  let selectedId = $state<WidgetId>('alerts');
  let selectedLabel = $state('latest_follower');
  let selectedGoal = $state('followers');
  let showUrlDetails = $state(false);
  let testing = $state(false);
  let testTimer: ReturnType<typeof setTimeout> | null = null;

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
    const maxWait = activeWidget.testKind === 'kicks' ? 5400 : 1400;
    testTimer = setTimeout(finishTest, maxWait);
    try {
      await api.triggerQuickTestEvent(activeWidget.testKind);
    } catch (err) {
      finishTest();
      onNotify(String(err));
    }
  }

  function handleWindowMessage(ev: MessageEvent): void {
    if (ev.data?.type === 'kickflip:preview-alert-done') {
      finishTest();
    }
  }

  onMount(() => {
    window.addEventListener('message', handleWindowMessage);
  });

  onDestroy(() => {
    window.removeEventListener('message', handleWindowMessage);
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
      testKind: 'kicks' as const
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
      testKind: 'follow' as const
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
    }
  ]);

  const activeWidget = $derived(
    widgetCards.find((w) => w.id === selectedId) ?? widgetCards[0]
  );

  async function copyUrl(url: string): Promise<void> {
    await navigator.clipboard.writeText(url);
    onNotify('URL copiada — en OBS agregá "Navegador" y pegala');
  }

  async function openExternal(url: string): Promise<void> {
    try {
      await openUrl(url);
    } catch {
      window.open(url, '_blank');
    }
  }

  async function save(): Promise<void> {
    await onSave({ ...$state.snapshot(config), overlays: $state.snapshot(overlays) });
  }
</script>

<section class="view">
  <div class="view-header">
    <div>
      <h1>{t('overlays.title')}</h1>
      <p class="muted">{t('overlays.subtitle')}</p>
    </div>
    <button type="button" class="btn btn-primary" onclick={save}>Guardar Overlays</button>
  </div>

  <div class="steps-strip">
    <span class="step-pill"><strong>1.</strong> Elegí un widget</span>
    <span class="step-pill"><strong>2.</strong> Copiá el enlace</span>
    <span class="step-pill"><strong>3.</strong> En OBS: Fuentes → + → Navegador y pegalo</span>
  </div>

  <div class="widgets-grid">
    <div class="panel list-col">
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
            <button
              type="button"
              class="btn btn-secondary shrink-btn"
              onclick={(e) => {
                e.stopPropagation();
                selectedId = w.id;
                copyUrl(w.url);
              }}
            >
              <NavIcon name="copy" size={15} />
              <span>Copiar para OBS</span>
            </button>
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
            onclick={() => openExternal(activeWidget.url)}
          >
            <NavIcon name="externalLink" size={16} />
            <span>{t('overlays.openPreview')}</span>
          </button>
        </div>
      </div>

      <iframe
        class="preview-frame"
        title="Vista previa overlay"
        src={`${overlayBaseUrl}${activeWidget.path}${activeWidget.path.includes('?') ? '&' : '?'}token=${tok}&preview=1`}
      ></iframe>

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
            </label>
            <label class="field">
              <span class="muted">Tamaño texto (px)</span>
              <input class="input tabular" type="number" min="12" max="28" bind:value={overlays.chatFontSize} />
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
            </label>
            {#if overlays.goals[selectedGoal]}
              <label class="field">
                <span class="muted">Título</span>
                <input class="input" type="text" bind:value={overlays.goals[selectedGoal].title} />
              </label>
              <label class="field">
                <span class="muted">Objetivo</span>
                <input class="input tabular" type="number" min="1" bind:value={overlays.goals[selectedGoal].target} />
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
          </label>
        {:else if selectedId === 'alerts'}
          <p class="muted">Personalizá sonidos, textos y reglas desde la pestaña Alertas.</p>
        {:else}
          <p class="muted">Se actualiza automáticamente con lo que suena en tu PC o la cola de Música.</p>
        {/if}

        <div>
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

  .steps-strip {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .step-pill {
    padding: 6px 12px;
    border-radius: var(--radius-pill);
    background-color: var(--bg-surface);
    border: 1px solid var(--border-subtle);
    font-size: var(--text-sm);
    color: var(--text-secondary);
  }

  .step-pill strong {
    color: var(--kick-neon);
  }

  .widgets-grid {
    display: grid;
    grid-template-columns: 1fr 1.1fr;
    gap: 16px;
    align-items: start;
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
    background-color: var(--kick-neon-dim);
  }

  .widget-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .shrink-btn {
    flex-shrink: 0;
  }

  .title-with-size {
    display: flex;
    align-items: center;
    gap: 10px;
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

  .preview-frame {
    width: 100%;
    height: 240px;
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
</style>
