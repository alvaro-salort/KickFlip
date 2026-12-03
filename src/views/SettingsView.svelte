<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { save as saveDialog } from '@tauri-apps/plugin-dialog';
  import NavIcon from '../components/NavIcon.svelte';
  import { api } from '../lib/api';
  import { kickLogin } from '../lib/kickLogin.svelte';
  import { checkOverlayServer, overlayHealth } from '../lib/overlayHealth.svelte';
  import { t } from '../lib/i18n';
  import type {
    AppConfig,
    KickStatusSnapshot,
    UpdateAvailableEvent,
    UpdateCheckResult
  } from '../lib/types';

  interface Props {
    config: AppConfig;
    status: KickStatusSnapshot;
    overlayBaseUrl: string;
    onSave: (next: AppConfig) => Promise<boolean>;
    onUpdateStatus: (next: KickStatusSnapshot) => void;
    onUpdateAvailable: (ev: UpdateAvailableEvent) => void;
    onConfigImported: (next: AppConfig) => void;
    onConnectAccount: () => void;
    onDisconnectAccount: () => void;
    onNotify: (msg: string, kind?: 'success' | 'error' | 'info') => void;
  }

  let {
    config,
    status,
    overlayBaseUrl,
    onSave,
    onUpdateStatus,
    onUpdateAvailable,
    onConfigImported,
    onConnectAccount,
    onDisconnectAccount,
    onNotify
  }: Props = $props();
  let draft = $state<AppConfig>(untrack(() => $state.snapshot(config)));
  let fileInput = $state<HTMLInputElement | null>(null);
  let showAdvanced = $state(false);
  let checkingUpdate = $state(false);
  let installingUpdate = $state(false);
  let saving = $state(false);
  let savedFlash = $state(false);
  let updateFound = $state<UpdateCheckResult | null>(null);
  let probing = $state(false);

  const overlayUrl = $derived(overlayBaseUrl);

  const dirty = $derived(draft.overlayPort !== config.overlayPort);

  onMount(() => {
    void checkOverlayServer(overlayBaseUrl);
  });

  async function runDiagnostics(): Promise<void> {
    if (probing) return;
    probing = true;
    await checkOverlayServer(overlayUrl);
    probing = false;
  }

  let updateNote = $state('');

  async function checkUpdate(): Promise<void> {
    if (checkingUpdate) return;
    checkingUpdate = true;
    try {
      const res = await api.checkForUpdate();
      if (res.portable) {
        updateFound = null;
        updateNote = `Versión portable v${res.currentVersion} (las actualizaciones automáticas aplican al instalador).`;
      } else if (res.available) {
        updateFound = res;
        updateNote = `Nueva versión v${res.latestVersion} disponible.`;
        onUpdateAvailable({ version: res.latestVersion, notes: res.notes });
      } else {
        updateFound = null;
        updateNote = `Tenés la última versión (v${res.currentVersion}).`;
      }
    } catch (err) {
      updateNote = String(err);
    } finally {
      checkingUpdate = false;
    }
  }

  async function installFoundUpdate(): Promise<void> {
    if (!updateFound?.available || installingUpdate) return;
    installingUpdate = true;
    try {
      await api.installUpdate();
    } catch (err) {
      installingUpdate = false;
      onNotify(String(err), 'error');
    }
  }

  async function saveSettings(): Promise<void> {
    if (!dirty || saving) return;
    const port = Math.min(65530, Math.max(1024, Math.round(Number(draft.overlayPort) || 3877)));
    const portChanged = port !== config.overlayPort;
    draft.overlayPort = port;
    saving = true;
    const latest = $state.snapshot(config);
    const ok = await onSave({
      ...latest,
      overlayPort: port
    });
    saving = false;
    if (ok) {
      savedFlash = true;
      window.setTimeout(() => (savedFlash = false), 2200);
      if (portChanged) {
        onNotify('Puerto actualizado. Reiniciá KickFlip para aplicarlo.', 'info');
      }
    }
  }

  async function exportBackup(): Promise<void> {
    try {
      const json = await api.exportConfigJson();
      try {
        const path = await saveDialog({
          defaultPath: 'kickflip-backup.json',
          filters: [{ name: 'Copia de seguridad', extensions: ['json'] }]
        });
        if (path) {
          await api.writeBackupFile(path);
          onNotify('Copia guardada en disco');
          return;
        }
        // El usuario canceló el selector: no pisar el portapapeles.
        return;
      } catch {
        // Fallback al portapapeles si falla el selector de archivo
      }
      await navigator.clipboard.writeText(json);
      onNotify('Copia guardada en el portapapeles');
    } catch (err) {
      onNotify(String(err), 'error');
    }
  }

  async function restoreFromFile(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    try {
      const raw = await file.text();
      const imported = await api.importConfigJson(raw);
      draft = imported;
      onConfigImported(imported);
      onNotify('Copia restaurada');
    } catch {
      onNotify('Ese archivo no es una copia válida de KickFlip.', 'error');
    } finally {
      input.value = '';
    }
  }

  function pickBackupFile(): void {
    fileInput?.click();
  }
</script>

<section class="view">
  <div class="view-header">
    <div class="title-line">
      <h1>{t('settings.title')}</h1>
          </div>
    <div class="header-actions">
      {#if savedFlash}
        <span class="save-ok">✓ Guardado</span>
      {/if}
      <button
        type="button"
        class="btn btn-secondary"
        disabled={!dirty || saving}
        onclick={saveSettings}
        data-search="ajustes-guardar"
      >
        {saving ? 'Guardando…' : t('settings.save')}
      </button>
    </div>
  </div>

  <div class="grid-two" class:is-expanded={showAdvanced}>
    <div class="panel stack" data-search="ajustes-cuenta">
      <h2>Cuenta de Kick</h2>

      <div class="session-box is-primary">
        <div>
          {#if status.oauthConnected}
            <strong>@{status.oauthUsername || status.channelSlug}</strong>
            <div class="muted">Conectada</div>
          {:else}
            <strong>Sin cuenta</strong>
            <div class="muted">Sin cuenta el chatbot no puede responder.</div>
          {/if}
        </div>
        <div class="inline-row">
          <button type="button" class="btn btn-primary" onclick={onConnectAccount}>
            {kickLogin.busy
              ? 'Abrir el navegador de nuevo'
              : status.oauthConnected
                ? 'Volver a conectar'
                : 'Conectar con Kick'}
          </button>
          {#if status.oauthConnected}
            <button type="button" class="btn btn-danger" onclick={onDisconnectAccount}>Desconectar cuenta</button>
          {/if}
        </div>
      </div>
    </div>

    <div class="panel stack" data-search="ajustes-respaldo">
      <h2>Copias de seguridad</h2>

      <div class="inline-row">
        <button type="button" class="btn btn-secondary" onclick={exportBackup}>
          Guardar copia…
        </button>
        <button type="button" class="btn btn-secondary" onclick={pickBackupFile}>
          Restaurar desde archivo…
        </button>
        <input
          bind:this={fileInput}
          class="visually-hidden"
          type="file"
          accept="application/json,.json"
          onchange={restoreFromFile}
          tabindex="-1"
        />
      </div>

      <div class="row-divider stack">
        <div class="inline-row">
          <button
            type="button"
            class="btn btn-secondary"
            onclick={async () => {
              try {
                await api.clearTtsCache();
                onNotify('Audios temporales borrados');
              } catch (err) {
                onNotify(String(err), 'error');
              }
            }}
          >
            Liberar espacio de voz
          </button>
          <button
            type="button"
            class="btn btn-secondary"
            disabled={checkingUpdate}
            onclick={checkUpdate}
          >
            {checkingUpdate ? 'Buscando...' : 'Buscar actualizaciones'}
          </button>
          {#if updateFound?.available}
            <button
              type="button"
              class="btn btn-primary"
              disabled={installingUpdate}
              onclick={installFoundUpdate}
            >
              {installingUpdate ? 'Descargando...' : `Descargar v${updateFound.latestVersion}`}
            </button>
          {/if}
        </div>
        {#if updateNote}
          <p class="muted">{updateNote}</p>
        {/if}
      </div>

      <div class="row-divider">
        <button
          type="button"
          class="advanced-toggle"
          class:is-open={showAdvanced}
          aria-expanded={showAdvanced}
          onclick={() => (showAdvanced = !showAdvanced)}
          data-search="ajustes-avanzado"
        >
          <span class="chev"><NavIcon name="chevronDown" size={16} /></span>
          <span>Avanzado</span>
        </button>

        {#if showAdvanced}
          <div class="advanced-box">
            <div class="two-cols">
              <label class="field">
                <span class="muted">Puerto de las escenas</span>
                <input class="input tabular" type="number" min="1024" max="65530" bind:value={draft.overlayPort} />
                <span class="muted hint-xs">Cambialo solo si las escenas de OBS no cargan.</span>
              </label>
            </div>

            <div class="diag-row">
              <span class="muted">Escenas de OBS</span>
              <span
                class="state-pill"
                class:is-ready={overlayHealth.server === 'ok'}
                class:is-warn={overlayHealth.server === 'error'}
                class:is-off={overlayHealth.server === 'checking'}
              >
                {overlayHealth.server === 'ok' ? 'Funcionando' : overlayHealth.server === 'error' ? 'No cargan' : 'Comprobando…'}
              </span>
              {#if overlayHealth.server === 'error'}
                <button type="button" class="btn btn-secondary btn-sm" disabled={probing} onclick={runDiagnostics}>
                  {probing ? 'Comprobando…' : 'Probar de nuevo'}
                </button>
              {/if}
            </div>
          </div>
        {/if}
      </div>
    </div>
  </div>

</section>

<style>
  .view,
  .stack {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .view-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }

  .title-line {
    display: flex;
    align-items: center;
  }

  .header-actions {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .save-ok {
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--accent-success);
  }

  .grid-two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
    align-items: stretch;
  }

  .grid-two > .panel {
    height: 100%;
  }

  .grid-two.is-expanded {
    align-items: start;
  }

  .grid-two.is-expanded > .panel {
    height: auto;
  }

  .session-box {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    border-radius: var(--radius-sm);
    background-color: var(--bg-asphalt);
    border: 1px solid var(--border-subtle);
  }

  .session-box.is-primary {
    border-color: rgba(83, 252, 24, 0.32);
    background-color: var(--bg-asphalt);
  }

  .inline-row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .two-cols {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .hint-xs {
    font-size: 0.75rem;
    margin: 0;
  }

  .diag-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .btn-sm {
    padding: 6px 10px;
    font-size: var(--text-sm);
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
    white-space: nowrap;
    border: 0;
  }
</style>
