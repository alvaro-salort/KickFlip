<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { open } from '@tauri-apps/plugin-dialog';
  import NavIcon from '../components/NavIcon.svelte';  import SaveBadge from '../components/SaveBadge.svelte';
  import { api } from '../lib/api';
  import { bindAutosave, createAutosave } from '../lib/autosave.svelte';
  import { t } from '../lib/i18n';
  import type { AlertAnimation, AlertRule, AppConfig, EventKind } from '../lib/types';

  interface Props {
    config: AppConfig;
    onSave: (next: AppConfig) => Promise<boolean>;
    onNotify: (msg: string, kind?: 'success' | 'error' | 'info') => void;
  }

  let { config, onSave, onNotify }: Props = $props();
  let rules = $state<AlertRule[]>(untrack(() => $state.snapshot(config.alerts)));
  let selectedId = $state<string>(untrack(() => config.alerts[0]?.id || ''));
  let showAdvanced = $state(false);
  let showTemplates = $state(false);
  let testing = $state(false);
  let previewTick = $state(0);
  let testTimer: ReturnType<typeof setTimeout> | null = null;
  let undoRule: AlertRule | null = $state(null);
  let undoIndex = $state(-1);
  let undoTimer: ReturnType<typeof setTimeout> | null = null;

  const selectedRule = $derived(rules.find((r) => r.id === selectedId) ?? rules[0] ?? null);

  const saver = createAutosave(saveAll);
  const onField = bindAutosave(saver);

  interface Template {
    label: string;
    hint: string;
    eventKind: EventKind;
    title: string;
    subtitle: string;
    soundId: string;
    animation: AlertAnimation;
    speakTts: boolean;
  }

  const TEMPLATES: Template[] = [
    {
      label: 'Follow',
      hint: 'Alguien nuevo te sigue',
      eventKind: 'follow',
      title: '{user} se sumó al crew',
      subtitle: 'Nuevo seguidor en Kick',
      soundId: 'builtin:kick-pop',
      animation: 'slideKick',
      speakTts: false
    },
    {
      label: 'Kicks',
      hint: 'Te mandaron Kicks con un mensaje',
      eventKind: 'kicks',
      title: '{user} tiró {amount} Kicks',
      subtitle: '{message}',
      soundId: 'builtin:chime',
      animation: 'popSticker',
      speakTts: true
    },
    {
      label: 'Subs',
      hint: 'Se suscribieron a tu canal',
      eventKind: 'sub',
      title: '{user} se suscribió',
      subtitle: '¡Gracias por el apoyo!',
      soundId: 'builtin:sub-fanfare',
      animation: 'glitchFlip',
      speakTts: false
    }
  ];

  onDestroy(() => {
    void saver.flush();
    if (testTimer) {
      clearTimeout(testTimer);
      testTimer = null;
    }
    if (undoTimer) clearTimeout(undoTimer);
  });

  function eventLabel(kind: EventKind): string {
    switch (kind) {
      case 'follow':
        return 'Follow';
      case 'sub':
        return 'Sub';
      case 'giftSub':
        return 'Subs regaladas';
      case 'kicks':
        return 'Kicks';
      case 'raid':
        return 'Raid';
      case 'reward':
        return 'Canje';
      default:
        return kind;
    }
  }

  function uniqueName(base: string): string {
    if (!rules.some((r) => r.name.toLowerCase() === base.toLowerCase())) return base;
    let n = 2;
    while (rules.some((r) => r.name.toLowerCase() === `${base} ${n}`.toLowerCase())) n += 1;
    return `${base} ${n}`;
  }

  function baseRule(): AlertRule {
    return {
      id: `rule_${Date.now()}`,
      name: 'Nueva alerta',
      enabled: true,
      eventKind: 'follow',
      minAmount: 0,
      rewardMatch: '',
      titleTemplate: '{user}',
      subtitleTemplate: '¡Gracias por el apoyo!',
      soundId: 'builtin:kick-pop',
      mediaFile: '',
      volume: 0.85,
      durationMs: 4500,
      cooldownSeconds: 2,
      animation: 'slideKick',
      accentColor: '#53FC18',
      speakTts: false,
      order: rules.length + 1
    };
  }

  function addFromTemplate(template?: Template): void {
    const base = baseRule();
    const created: AlertRule = template
      ? {
          ...base,
          name: uniqueName(template.label),
          eventKind: template.eventKind,
          titleTemplate: template.title,
          subtitleTemplate: template.subtitle,
          soundId: template.soundId,
          animation: template.animation,
          speakTts: template.speakTts
        }
      : { ...base, name: uniqueName('Nueva alerta') };
    rules = [...rules, created];
    selectedId = created.id;
    showTemplates = false;
    previewTick += 1;
    saver.schedule();
  }

  function removeSelected(): void {
    if (!selectedRule) return;
    const index = rules.findIndex((r) => r.id === selectedRule.id);
    undoRule = $state.snapshot(selectedRule);
    undoIndex = index;
    rules = rules.filter((r) => r.id !== selectedRule.id);
    selectedId = rules[0]?.id || '';
    saver.schedule();
    if (undoTimer) clearTimeout(undoTimer);
    undoTimer = setTimeout(() => {
      undoRule = null;
      undoIndex = -1;
      undoTimer = null;
    }, 7000);
  }

  function undoDelete(): void {
    if (!undoRule) return;
    const restored = undoRule;
    const next = [...rules];
    next.splice(Math.max(0, Math.min(undoIndex, next.length)), 0, restored);
    rules = next;
    selectedId = restored.id;
    undoRule = null;
    undoIndex = -1;
    if (undoTimer) {
      clearTimeout(undoTimer);
      undoTimer = null;
    }
    saver.schedule();
  }

  async function saveAll(): Promise<boolean> {
    const snap = $state.snapshot(rules).map((r) => ({
      ...r,
      minAmount: Math.max(0, Math.round(Number(r.minAmount) || 0)),
      durationMs: Math.min(30000, Math.max(1000, Math.round(Number(r.durationMs) || 4500))),
      cooldownSeconds: Math.min(3600, Math.max(0, Math.round(Number(r.cooldownSeconds) || 0)))
    }));
    return await onSave({ ...$state.snapshot(config), alerts: snap });
  }

  async function testRule(): Promise<void> {
    if (!selectedRule || testing) return;
    testing = true;
    previewTick += 1;
    if (testTimer) clearTimeout(testTimer);
    const waitMs = Math.max(1500, (selectedRule.durationMs ?? 4500) + 400);
    testTimer = setTimeout(() => {
      testing = false;
      testTimer = null;
    }, waitMs);
    try {
      const saved = await saveAll();
      if (!saved) {
        testing = false;
        return;
      }
      await api.testAlertRule(selectedRule.id);      onNotify('Alerta de prueba enviada al overlay');
    } catch (err) {
      if (testTimer) {
        clearTimeout(testTimer);
        testTimer = null;
      }
      testing = false;
      onNotify(String(err), 'error');
    }
  }

  async function pickAsset(kind: 'sound' | 'media'): Promise<void> {
    if (!selectedRule) return;
    try {
      const filters =
        kind === 'sound'
          ? [{ name: 'Audio', extensions: ['mp3', 'wav', 'ogg', 'm4a'] }]
          : [{ name: 'Media', extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif', 'webm', 'mp4'] }];
      const chosen = await open({ multiple: false, filters });
      if (typeof chosen !== 'string') return;
      const stored = await api.uploadLocalAsset(kind, chosen);
      if (kind === 'sound') selectedRule.soundId = stored;
      else selectedRule.mediaFile = stored;
      rules = [...rules];
      onNotify('Archivo cargado en la carpeta local');
    } catch (err) {
      onNotify(String(err), 'error');
    }
  }

  function renderTemplate(template: string): string {
    return template
      .replaceAll('{user}', 'SkaterArg')
      .replaceAll('{amount}', '250')
      .replaceAll('{message}', '¡Vamos con esos Kicks!')
      .replaceAll('{months}', '3')
      .replaceAll('{reward}', 'Canje de prueba');
  }
</script>

<section class="view" oninput={onField} onchange={onField}>
  <div class="view-header">
    <div class="title-line">
      <h1>{t('alerts.title')}</h1>
          </div>
    <SaveBadge state={saver.state} />
  </div>

  <div class="split-layout">
    <div class="panel list-col" data-search="alertas-lista">
      <div class="list-top">
        <h2>Reglas</h2>
        <button type="button" class="btn btn-secondary" onclick={() => (showTemplates = true)}>
          {t('alerts.addRule')}
        </button>
      </div>

      <ul class="rule-list">
        {#each rules as rule (rule.id)}
          <li>
            <button
              type="button"
              class="rule-btn"
              class:is-selected={selectedRule?.id === rule.id}
              onclick={() => {
                selectedId = rule.id;
                previewTick += 1;
              }}
            >
              <span>{rule.name}</span>
              <span class="muted">{rule.enabled ? eventLabel(rule.eventKind) : 'Pausada'}</span>
            </button>
          </li>
        {/each}
      </ul>

      {#if rules.length === 0}
        <p class="muted empty-list">Todavía no hay reglas. Creá la primera con una plantilla.</p>
      {/if}
    </div>

    <div class="panel editor-col">
      {#if selectedRule}
        <div class="editor-head">
          <h2>{selectedRule.name}</h2>
          <div class="editor-actions">
            <div class="preview-actions" data-search="alertas-probar">
              <button
                type="button"
                class="btn btn-secondary"
                disabled={testing}
                onclick={testRule}
              >
                <NavIcon name="play" size={14} />
                {testing ? 'Probando…' : `${t('alerts.testRule')} en OBS`}
              </button>
            </div>
            <button type="button" class="btn btn-danger" onclick={removeSelected}>
              {t('alerts.delete')}
            </button>
          </div>
        </div>

        <div class="preview-shell">
          <div class="preview-stage">
            {#key previewTick}
              <div
                class="preview-alert"
                class:anim-slide={selectedRule.animation === 'slideKick'}
                class:anim-pop={selectedRule.animation === 'popSticker'}
                class:anim-glitch={selectedRule.animation === 'glitchFlip'}
                style={`--accent: ${selectedRule.accentColor}`}
              >
                <span class="preview-kicker">Vista previa</span>
                <strong>{renderTemplate(selectedRule.titleTemplate) || 'Tu texto acá'}</strong>
                {#if selectedRule.subtitleTemplate}
                  <span class="preview-sub">{renderTemplate(selectedRule.subtitleTemplate)}</span>
                {/if}
              </div>
            {/key}
          </div>
          <button type="button" class="btn btn-ghost btn-sm" onclick={() => (previewTick += 1)}>
            <NavIcon name="shuffle" size={14} />
            Repetir
          </button>
        </div>

        <div class="form-grid">
          <label class="switch field-full">
            <input type="checkbox" bind:checked={selectedRule.enabled} />
            <span>Regla activa</span>
          </label>
          <p class="field-hint field-full">Si la desactivás, el evento sigue llegando pero no se muestra esta alerta.</p>

          <label class="field">
            <span class="muted">Nombre</span>
            <input class="input" type="text" bind:value={selectedRule.name} />
            <span class="field-hint">Solo sirve para reconocer la regla en esta lista.</span>
          </label>

          <label class="field">
            <span class="muted">Evento</span>
            <select class="select" bind:value={selectedRule.eventKind as EventKind}>
              <option value="follow">Follow</option>
              <option value="sub">Suscripción</option>
              <option value="giftSub">Subs regaladas</option>
              <option value="kicks">Kicks</option>
              <option value="raid">Raid / Host</option>
            </select>
            <span class="field-hint">
              El evento de Kick que dispara esta alerta.
            </span>
            {#if selectedRule.eventKind === 'follow'}
              <span class="muted hint-xs">Kick ya no envía el nombre; la alerta usa «Nuevo seguidor».</span>
            {/if}
          </label>

          {#if selectedRule.eventKind === 'reward'}
            <label class="field field-full">
              <span class="muted">Nombre del canje (* = todos)</span>
              <input class="input" type="text" bind:value={selectedRule.rewardMatch} placeholder="*" />
              <span class="field-hint">Escribí el nombre exacto del canje o * para cualquier recompensa.</span>
            </label>
          {/if}

          <div class="field" data-search="alertas-sonido">
            <span class="muted">Sonido</span>
            <div class="inline-row">
              <select class="select" bind:value={selectedRule.soundId}>
                <option value="">Sin sonido</option>
                <option value="builtin:kick-pop">Kick Pop</option>
                <option value="builtin:sub-fanfare">Sub Fanfare</option>
                <option value="builtin:skate-grind">Skate Grind</option>
                <option value="builtin:chime">Campana Kicks</option>
                <option value="builtin:airhorn">Airhorn Raid</option>
                {#if selectedRule.soundId && !selectedRule.soundId.startsWith('builtin:')}
                  <option value={selectedRule.soundId}>{selectedRule.soundId}</option>
                {/if}
              </select>
              <button type="button" class="btn btn-secondary shrink-btn" onclick={() => pickAsset('sound')}>
                {t('alerts.uploadAudio')}
              </button>
            </div>
            <span class="field-hint">Se reproduce al aparecer la alerta; si la alerta habla, el sonido se silencia.</span>
          </div>

          <label class="field" data-search="alertas-volumen">
            <span class="muted">Volumen ({Math.round(selectedRule.volume * 100)}%)</span>
            <input
              type="range"
              min="0"
              max="1"
              step="0.05"
              bind:value={selectedRule.volume}
              style={`--pct: ${Math.round(selectedRule.volume * 100)}%`}
            />
            <span class="field-hint">Solo afecta a esta alerta, no al volumen general del TTS.</span>
          </label>

          <div class="field" data-search="alertas-texto">
            <span class="muted label-with-help">
              Texto en pantalla
                          </span>
            <input
              class="input"
              type="text"
              bind:value={selectedRule.titleTemplate}
              placeholder="{'{user}'}"
            />
            <span class="field-hint">
              Texto grande de la alerta. Las variables como {'{user}'} o {'{amount}'} se completan solas.
            </span>
          </div>

          <div class="field">
            <span class="muted">Imagen / GIF / Video</span>
            <div class="inline-row">
              <input class="input" type="text" bind:value={selectedRule.mediaFile} placeholder="Opcional" />
              <button type="button" class="btn btn-secondary shrink-btn" onclick={() => pickAsset('media')}>
                {t('alerts.uploadMedia')}
              </button>
            </div>
            <span class="field-hint">Si lo dejás vacío, se usa solo el texto y el sonido.</span>
          </div>

          <label class="switch field-full">
            <input type="checkbox" bind:checked={selectedRule.speakTts} />
            <span>Leer esta alerta con voz TTS</span>
          </label>
          <p class="field-hint field-full">Cuando está activo, la alerta se lee y su sonido no suena para no duplicar audio.</p>

            <div class="field-full">
              <button
                type="button"
                class="advanced-toggle"
                class:is-open={showAdvanced}
                onclick={() => (showAdvanced = !showAdvanced)}
                aria-expanded={showAdvanced}
              >
                <span class="chev"><NavIcon name="chevronDown" size={16} /></span>
                <span>Más opciones de la alerta</span>
              </button>

              {#if showAdvanced}
                <div class="advanced-box">
                  <div class="form-grid">
                    <label class="field field-full">
                      <span class="muted">Subtítulo</span>
                      <input class="input" type="text" bind:value={selectedRule.subtitleTemplate} />
                      <span class="muted hint-xs">Se ve debajo del texto principal.</span>
                    </label>

                    <label class="field">
                      <span class="muted">Mínimo para que suene</span>
                      <input class="input tabular" type="number" min="0" bind:value={selectedRule.minAmount} />
                      <span class="field-hint">Kicks, subs o viewers mínimos. 0 = cualquier cantidad.</span>
                    </label>

                    <label class="field">
                      <span class="muted">Animación</span>
                      <select class="select" bind:value={selectedRule.animation as AlertAnimation}>
                        <option value="slideKick">Deslizar</option>
                        <option value="popSticker">Aparecer</option>
                        <option value="glitchFlip">Girar</option>
                      </select>
                      <span class="field-hint">Cómo entra la tarjeta en pantalla.</span>
                    </label>

                    <label class="field">
                      <span class="muted">Color de acento</span>
                      <input class="input color-input" type="color" bind:value={selectedRule.accentColor} />
                      <span class="field-hint">Se usa en el brillo, el borde y el texto de esta alerta.</span>
                    </label>

                    <label class="field">
                      <span class="muted">Cuánto dura (segundos)</span>
                      <input
                        class="input tabular"
                        type="number"
                        min="1"
                        max="30"
                        step="0.5"
                        value={Math.round(selectedRule.durationMs / 100) / 10}
                        oninput={(e) => {
                          selectedRule.durationMs = Math.round(Number(e.currentTarget.value) * 1000);
                        }}
                      />
                      <span class="field-hint">Tiempo que queda visible antes de salir.</span>
                    </label>

                    <label class="field">
                      <span class="muted">Esperar entre usos (segundos)</span>
                      <input class="input tabular" type="number" min="0" max="3600" bind:value={selectedRule.cooldownSeconds} />
                      <span class="field-hint">Evita que el mismo usuario dispare la alerta en ráfaga. 0 = sin espera.</span>
                    </label>
                  </div>
                </div>
              {/if}
            </div>
        </div>
      {:else}
        <div class="editor-empty">
          <span class="empty-icon"><NavIcon name="bell" size={26} /></span>
          <h2>Elegí una regla</h2>
          <p class="muted">Seleccioná una regla de la izquierda o creá una nueva con una plantilla.</p>
          <button type="button" class="btn btn-primary" onclick={() => (showTemplates = true)}>
            {t('alerts.addRule')}
          </button>
        </div>
      {/if}
    </div>
  </div>
</section>

{#if showTemplates}
  <div
    class="modal-backdrop"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) showTemplates = false;
    }}
  >
    <div class="modal" role="dialog" aria-modal="true" aria-labelledby="templates-title">
      <div class="modal-head">
        <div>
          <h2 id="templates-title">¿Para qué evento es la alerta?</h2>
          <p class="muted">Elegí una plantilla y después cambiá solo el texto.</p>
        </div>
        <button type="button" class="btn btn-ghost" aria-label="Cerrar" onclick={() => (showTemplates = false)}>
          ✕
        </button>
      </div>

      <div class="template-grid">
        {#each TEMPLATES as template (template.label)}
          <button type="button" class="template-card" onclick={() => addFromTemplate(template)}>
            <span class="template-icon">
              <NavIcon
                name={template.eventKind === 'kicks' ? 'music' : template.eventKind === 'sub' ? 'layers' : 'bell'}
                size={20}
              />
            </span>
            <strong>{template.label}</strong>
            <span class="muted">{template.hint}</span>
          </button>
        {/each}
        <button type="button" class="template-card is-blank" onclick={() => addFromTemplate()}>
          <span class="template-icon"><NavIcon name="download" size={20} /></span>
          <strong>Desde cero</strong>
          <span class="muted">Configurá todo a mano.</span>
        </button>
      </div>
    </div>
  </div>
{/if}

{#if undoRule}
  <div class="undo-bar" role="status" aria-live="polite">
    <span>Regla eliminada</span>
    <button type="button" class="btn btn-secondary btn-sm" onclick={undoDelete}>Deshacer</button>
  </div>
{/if}

<style>
  .view {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .view-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
  }

  .title-line {
    display: flex;
    align-items: center;
  }

  .split-layout {
    display: grid;
    grid-template-columns: 280px 1fr;
    gap: 16px;
    align-items: start;
  }

  .list-top,
  .editor-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    margin-bottom: 14px;
  }

  .editor-actions {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .preview-actions {
    display: flex;
    gap: 8px;
  }

  .rule-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .rule-btn {
    width: 100%;
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background-color: var(--bg-asphalt);
    border: 1px solid var(--border-subtle);
    text-align: left;
  }

  .rule-btn.is-selected {
    border-color: var(--kick-neon);
    background-color: var(--bg-elevated);
  }

  .empty-list {
    margin-top: 12px;
  }

  .preview-shell {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 16px;
    padding: 10px;
    border-radius: var(--radius-md);
    background-color: var(--bg-asphalt);
    border: 1px solid var(--border-subtle);
  }

  .preview-stage {
    flex: 1;
    min-width: 0;
    height: 116px;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: var(--radius-sm);
    background:
      radial-gradient(circle at 50% 40%, rgba(83, 252, 24, 0.1), transparent 60%),
      var(--bg-lowest);
  }

  .preview-alert {
    --accent: #53fc18;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    text-align: center;
    max-width: 92%;
    padding: 10px 18px;
    border-left: 4px solid var(--accent);
    background: linear-gradient(90deg, rgba(0, 0, 0, 0.55), rgba(0, 0, 0, 0.15));
    transform: rotate(-1.5deg);
  }

  .preview-alert strong {
    font-family: var(--font-display);
    font-size: 1.35rem;
    line-height: 1.1;
    color: #f7faf8;
    text-transform: uppercase;
    letter-spacing: -0.02em;
    text-shadow: 0 2px 0 rgba(0, 0, 0, 0.45);
  }

  .preview-sub {
    font-size: var(--text-sm);
    color: #d7e3cc;
  }

  .preview-kicker {
    font-size: 0.6875rem;
    letter-spacing: 0.12em;
    text-transform: uppercase;
    color: var(--accent);
    font-weight: 700;
  }

  .preview-alert.anim-slide {
    animation: kf-slide 620ms cubic-bezier(0.2, 0.9, 0.2, 1);
  }

  .preview-alert.anim-pop {
    animation: kf-pop 620ms cubic-bezier(0.2, 1.4, 0.4, 1);
  }

  .preview-alert.anim-glitch {
    animation: kf-glitch 700ms cubic-bezier(0.2, 0.9, 0.2, 1);
  }

  @keyframes kf-slide {
    from {
      opacity: 0;
      transform: translateX(-40px) rotate(-4deg);
    }
    to {
      opacity: 1;
      transform: translateX(0) rotate(-1.5deg);
    }
  }

  @keyframes kf-pop {
    from {
      opacity: 0;
      transform: scale(0.6) rotate(4deg);
    }
    to {
      opacity: 1;
      transform: scale(1) rotate(-1.5deg);
    }
  }

  @keyframes kf-glitch {
    from {
      opacity: 0;
      transform: rotateY(85deg) rotate(-1.5deg);
    }
    to {
      opacity: 1;
      transform: rotateY(0) rotate(-1.5deg);
    }
  }

  .btn-sm {
    padding: 6px 10px;
    font-size: var(--text-sm);
  }

  .form-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 14px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .field-full {
    grid-column: 1 / -1;
  }

  .label-with-help {
    display: inline-flex;
    align-items: center;
  }

  .inline-row {
    display: flex;
    gap: 8px;
  }

  .shrink-btn {
    flex-shrink: 0;
  }

  .hint-xs {
    font-size: 0.75rem;
  }

  .color-input {
    height: 38px;
    padding: 4px;
  }

  .editor-empty {
    min-height: 320px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    text-align: center;
  }

  .editor-empty p {
    max-width: 320px;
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
  }

  .modal-backdrop {
    position: fixed;
    inset: 0;
    z-index: 100;
    background-color: rgba(4, 8, 3, 0.72);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
  }

  .modal {
    width: min(760px, 100%);
    background-color: var(--bg-surface);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-lg);
    padding: 20px;
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.6);
  }

  .modal-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
    margin-bottom: 16px;
  }

  .template-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }

  .template-card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    padding: 14px;
    border-radius: var(--radius-md);
    background-color: var(--bg-asphalt);
    border: 1px solid var(--border-subtle);
    text-align: left;
    transition:
      border-color var(--dur-fast) var(--ease-state),
      background-color var(--dur-fast) var(--ease-state);
  }

  .template-card:hover {
    border-color: var(--kick-neon);
    background-color: var(--bg-elevated);
  }

  .template-card.is-blank {
    border-style: dashed;
  }

  .template-icon {
    width: 34px;
    height: 34px;
    border-radius: var(--radius-sm);
    background-color: var(--bg-elevated);
    color: var(--text-secondary);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    margin-bottom: 4px;
  }

  .template-card strong {
    font-size: var(--text-body);
  }

  .undo-bar {
    position: fixed;
    left: 24px;
    bottom: 24px;
    z-index: 95;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 14px;
    border-radius: var(--radius-md);
    background-color: var(--bg-elevated);
    border: 1px solid var(--border-strong);
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.45);
    font-size: var(--text-sm);
  }
</style>
