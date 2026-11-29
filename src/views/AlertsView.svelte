<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { open } from '@tauri-apps/plugin-dialog';
  import NavIcon from '../components/NavIcon.svelte';
  import { api } from '../lib/api';
  import { t } from '../lib/i18n';
  import type { AlertAnimation, AlertRule, AppConfig, EventKind } from '../lib/types';

  interface Props {
    config: AppConfig;
    onSave: (next: AppConfig) => Promise<boolean>;
    onNotify: (msg: string) => void;
  }

  let { config, onSave, onNotify }: Props = $props();
  let rules = $state<AlertRule[]>(untrack(() => $state.snapshot(config.alerts)));
  let selectedId = $state<string>(untrack(() => config.alerts[0]?.id || ''));
  let showAdvanced = $state(false);
  let testing = $state(false);
  let testTimer: ReturnType<typeof setTimeout> | null = null;

  onDestroy(() => {
    if (testTimer) {
      clearTimeout(testTimer);
      testTimer = null;
    }
  });

  const selectedRule = $derived(rules.find((r) => r.id === selectedId) ?? rules[0] ?? null);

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

  function addRule(): void {
    const created: AlertRule = {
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
    rules = [...rules, created];
    selectedId = created.id;
  }

  function removeSelected(): void {
    if (!selectedRule) return;
    rules = rules.filter((r) => r.id !== selectedRule.id);
    selectedId = rules[0]?.id || '';
  }

  async function saveAll(): Promise<boolean> {
    const snap = $state.snapshot(rules).map((r) => ({
      ...r,
      minAmount: Math.max(0, Math.round(Number(r.minAmount) || 0)),
      durationMs: Math.min(30000, Math.max(1000, Math.round(Number(r.durationMs) || 4500))),
      cooldownSeconds: Math.min(3600, Math.max(0, Math.round(Number(r.cooldownSeconds) || 0)))
    }));
    rules = snap;
    return await onSave({ ...$state.snapshot(config), alerts: snap });
  }

  async function testRule(id: string): Promise<void> {
    if (testing) return;
    testing = true;
    if (testTimer) clearTimeout(testTimer);
    const waitMs = Math.max(1500, (selectedRule?.durationMs ?? 4500) + 400);
    testTimer = setTimeout(() => {
      testing = false;
      testTimer = null;
    }, waitMs);
    try {
      const saved = await saveAll();
      if (!saved) {
        if (testTimer) {
          clearTimeout(testTimer);
          testTimer = null;
        }
        testing = false;
        return;
      }
      await api.testAlertRule(id);
      onNotify('Alerta de prueba enviada al overlay');
    } catch (err) {
      if (testTimer) {
        clearTimeout(testTimer);
        testTimer = null;
      }
      testing = false;
      onNotify(String(err));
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
      onNotify(String(err));
    }
  }
</script>

<section class="view">
  <div class="view-header">
    <div>
      <h1>{t('alerts.title')}</h1>
      <p class="muted">{t('alerts.subtitle')}</p>
    </div>
    <button type="button" class="btn btn-primary" onclick={saveAll}>{t('alerts.save')}</button>
  </div>

  <div class="split-layout">
    <div class="panel list-col">
      <div class="list-top">
        <h2>Reglas</h2>
        <button type="button" class="btn btn-secondary" onclick={addRule}>{t('alerts.addRule')}</button>
      </div>

      <ul class="rule-list">
        {#each rules as rule (rule.id)}
          <li>
            <button
              type="button"
              class="rule-btn"
              class:is-selected={selectedRule?.id === rule.id}
              onclick={() => (selectedId = rule.id)}
            >
              <span>{rule.name}</span>
              <span class="muted">{rule.enabled ? eventLabel(rule.eventKind) : 'Pausada'}</span>
            </button>
          </li>
        {/each}
      </ul>
    </div>

    <div class="panel editor-col">
      {#if selectedRule}
        <div class="editor-head">
          <h2>{selectedRule.name}</h2>
          <div class="editor-actions">
            <button
              type="button"
              class="btn btn-secondary"
              disabled={testing}
              onclick={() => testRule(selectedRule.id)}
            >
              {testing ? 'Probando...' : t('alerts.testRule')}
            </button>
            <button type="button" class="btn btn-danger" onclick={removeSelected}>
              {t('alerts.delete')}
            </button>
          </div>
        </div>

        <p class="muted">
          La prueba se ve y suena en el overlay de OBS. Si la escena está oculta o no hay un
          browser source con esta URL, no vas a escuchar nada en la app.
        </p>

        <div class="form-grid">
          <label class="switch field-full">
            <input type="checkbox" bind:checked={selectedRule.enabled} />
            <span>Regla activa</span>
          </label>

          <label class="field">
            <span class="muted">Nombre</span>
            <input class="input" type="text" bind:value={selectedRule.name} />
          </label>

          <label class="field">
            <span class="muted">Evento</span>
            <select class="select" bind:value={selectedRule.eventKind as EventKind}>
              <option value="follow">Follow</option>
              <option value="sub">Suscripción</option>
              <option value="giftSub">Subs regaladas</option>
              <option value="kicks">Kicks</option>
              <option value="raid">Raid / Host</option>
              <option value="reward">Canje de Puntos</option>
            </select>
          </label>

          {#if selectedRule.eventKind === 'reward'}
            <label class="field field-full">
              <span class="muted">Nombre del canje (* = todas)</span>
              <input class="input" type="text" bind:value={selectedRule.rewardMatch} placeholder="*" />
            </label>
          {/if}

          <div class="field">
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
          </div>

          <label class="field">
            <span class="muted">Volumen ({Math.round(selectedRule.volume * 100)}%)</span>
            <input type="range" min="0" max="1" step="0.05" bind:value={selectedRule.volume} />
          </label>

          <label class="field">
            <span class="muted">Texto en pantalla</span>
            <input
              class="input"
              type="text"
              bind:value={selectedRule.titleTemplate}
              placeholder="{'{user}'}"
              title="Variables: {'{user}'}, {'{amount}'}, {'{months}'}, {'{reward}'}"
            />
            <span class="muted hint-xs">Podés usar {'{user}'} o {'{amount}'}.</span>
          </label>

          <div class="field">
            <span class="muted">Imagen / GIF / Video</span>
            <div class="inline-row">
              <input class="input" type="text" bind:value={selectedRule.mediaFile} placeholder="Opcional" />
              <button type="button" class="btn btn-secondary shrink-btn" onclick={() => pickAsset('media')}>
                {t('alerts.uploadMedia')}
              </button>
            </div>
          </div>

          <label class="switch field-full">
            <input type="checkbox" bind:checked={selectedRule.speakTts} />
            <span>Leer esta alerta con voz TTS</span>
          </label>

          <div class="field-full">
            <button
              type="button"
              class="advanced-toggle"
              class:is-open={showAdvanced}
              onclick={() => (showAdvanced = !showAdvanced)}
              aria-expanded={showAdvanced}
            >
              <span class="chev"><NavIcon name="chevronDown" size={16} /></span>
              <span>Opciones avanzadas</span>
            </button>

            {#if showAdvanced}
              <div class="advanced-box">
                <div class="form-grid">
                  <label class="field field-full">
                    <span class="muted">Subtítulo ({'{message}'})</span>
                    <input class="input" type="text" bind:value={selectedRule.subtitleTemplate} />
                  </label>

                  <label class="field">
                    <span class="muted">Mínimo (Kicks / Subs / Viewers)</span>
                    <input class="input tabular" type="number" min="0" bind:value={selectedRule.minAmount} />
                  </label>

                  <label class="field">
                    <span class="muted">Animación</span>
                    <select class="select" bind:value={selectedRule.animation as AlertAnimation}>
                      <option value="slideKick">Slide Kick</option>
                      <option value="popSticker">Pop Sticker</option>
                      <option value="glitchFlip">Glitch Flip</option>
                    </select>
                  </label>

                  <label class="field">
                    <span class="muted">Color acento</span>
                    <input class="input color-input" type="color" bind:value={selectedRule.accentColor} />
                  </label>

                  <label class="field">
                    <span class="muted">Duración (ms)</span>
                    <input class="input tabular" type="number" min="1000" max="30000" step="250" bind:value={selectedRule.durationMs} />
                  </label>

                  <label class="field">
                    <span class="muted">Cooldown por usuario (s)</span>
                    <input class="input tabular" type="number" min="0" max="3600" bind:value={selectedRule.cooldownSeconds} />
                  </label>
                </div>
              </div>
            {/if}
          </div>
        </div>
      {/if}
    </div>
  </div>
</section>

<style>
  .view {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .view-header {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 16px;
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
    background-color: var(--kick-neon-dim);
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
</style>
