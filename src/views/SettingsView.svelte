<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { save as saveDialog } from '@tauri-apps/plugin-dialog';
  import NavIcon from '../components/NavIcon.svelte';
  import { api } from '../lib/api';
  import { t } from '../lib/i18n';
  import type {
    AppConfig,
    KickOAuthStatus,
    KickStatusSnapshot,
    SessionKind,
    UpdateAvailableEvent,
    UpdateCheckResult
  } from '../lib/types';

  interface Props {
    config: AppConfig;
    status: KickStatusSnapshot;
    onSave: (next: AppConfig) => Promise<boolean>;
    onUpdateStatus: (next: KickStatusSnapshot) => void;
    onUpdateAvailable: (ev: UpdateAvailableEvent) => void;
    onConfigImported: (next: AppConfig) => void;
    onNotify: (msg: string) => void;
  }

  let {
    config,
    status,
    onSave,
    onUpdateStatus,
    onUpdateAvailable,
    onConfigImported,
    onNotify
  }: Props = $props();
  let draft = $state<AppConfig>(untrack(() => $state.snapshot(config)));
  let importText = $state('');
  let showRestore = $state(false);
  let showAdvanced = $state(false);
  let checkingUpdate = $state(false);
  let installingUpdate = $state(false);
  let updateFound = $state<UpdateCheckResult | null>(null);
  let oauth = $state<KickOAuthStatus>({
    connected: false,
    expired: false,
    expiresAt: 0,
    userName: ''
  });
  let oauthBusy = $state(false);

  async function refreshOauth(): Promise<void> {
    try {
      oauth = await api.kickOAuthStatus();
    } catch {
      // Sin backend (dev web) no hay estado que mostrar.
    }
  }

  onMount(() => {
    void refreshOauth();
  });

  async function connectOauth(): Promise<void> {
    if (oauthBusy) return;
    oauthBusy = true;
    onNotify('Terminá la autorización en el navegador…');
    try {
      oauth = await api.startKickOAuth();
      onNotify(
        oauth.connected
          ? 'Cuenta autorizada con la API oficial de Kick'
          : 'Kick no devolvió la autorización'
      );
    } catch (err) {
      onNotify(String(err));
    } finally {
      oauthBusy = false;
    }
  }

  async function disconnectOauth(): Promise<void> {
    try {
      oauth = await api.disconnectKickOAuth();
      onNotify('Autorización de Kick eliminada');
    } catch (err) {
      onNotify(String(err));
    }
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
      onNotify(String(err));
    }
  }

  async function saveSettings(): Promise<void> {
    const port = Math.min(65530, Math.max(1024, Math.round(Number(draft.overlayPort) || 3877)));
    const cluster = draft.pusherCluster.trim() || 'us2';
    const portChanged = port !== config.overlayPort;
    draft.overlayPort = port;
    draft.pusherCluster = cluster;

    const latest = $state.snapshot(config);
    const ok = await onSave({
      ...latest,
      overlayPort: port,
      pusherCluster: cluster,
      writeLabelFiles: draft.writeLabelFiles
    });
    if (ok && portChanged) {
      onNotify('Puerto de OBS actualizado — reiniciá KickFlip para aplicarlo');
    }
  }

  async function openLogin(kind: SessionKind): Promise<void> {
    try {
      await api.openKickLogin(kind);
      onNotify('Iniciá sesión en la ventana de Kick y luego tocá Comprobar');
    } catch (err) {
      onNotify(String(err));
    }
  }

  async function checkSession(kind: SessionKind): Promise<void> {
    try {
      const session = await api.refreshKickSession(kind);
      const next = $state.snapshot(status);
      if (kind === 'streamer') next.streamerSession = session;
      else next.botSession = session;
      onUpdateStatus(next);
      onNotify(session.loggedIn ? `Sesión detectada: @${session.username}` : 'Todavía no hay sesión iniciada');
    } catch (err) {
      onNotify(String(err));
    }
  }

  async function logout(kind: SessionKind): Promise<void> {
    try {
      await api.logoutKickSession(kind);
      const next = $state.snapshot(status);
      if (kind === 'streamer') next.streamerSession = { loggedIn: false, username: '' };
      else next.botSession = { loggedIn: false, username: '' };
      onUpdateStatus(next);
      onNotify('Sesión cerrada');
    } catch (err) {
      onNotify(String(err));
    }
  }

  async function exportBackup(): Promise<void> {
    try {
      const json = await api.exportConfigJson();
      try {
        const path = await saveDialog({
          defaultPath: 'kickflip-backup.json',
          filters: [{ name: 'JSON', extensions: ['json'] }]
        });
        if (path) {
          await api.writeBackupFile(path);
          onNotify('Respaldo guardado en disco');
          return;
        }
      } catch {
        // Fallback al portapapeles si falla el selector de archivo
      }
      await navigator.clipboard.writeText(json);
      onNotify('Respaldo copiado al portapapeles');
    } catch (err) {
      onNotify(String(err));
    }
  }

  async function importBackup(): Promise<void> {
    if (!importText.trim()) return;
    try {
      const imported = await api.importConfigJson(importText);
      draft = imported;
      onConfigImported(imported);
      importText = '';
      showRestore = false;
      onNotify('Respaldo importado');
    } catch (err) {
      onNotify(String(err));
    }
  }
</script>

<section class="view">
  <div class="view-header">
    <div>
      <h1>{t('settings.title')}</h1>
      <p class="muted">{t('settings.subtitle')}</p>
    </div>
    <button type="button" class="btn btn-primary" onclick={saveSettings}>
      {t('settings.save')}
    </button>
  </div>

  <div class="grid-two" class:is-expanded={showAdvanced || showRestore}>
    <div class="panel stack">
      <h2>Cuentas de Kick</h2>
      <p class="muted">
        Conectar tu cuenta habilita responder comandos en chat, moderar mensajes y leer canjes. La cuenta bot opcional envía las respuestas con otro usuario.
      </p>

      <div class="session-box">
        <div>
          <strong>API oficial de Kick</strong>
          <div class="muted">
            {#if oauth.connected && !oauth.expired}
              Autorizado{oauth.userName ? ` como @${oauth.userName}` : ''} — se renueva solo
            {:else if oauth.connected}
              Autorización vencida, reconectá
            {:else}
              Recomendado: autorizá en el navegador, sin ventanas de login
            {/if}
          </div>
        </div>
        <div class="inline-row">
          <button
            type="button"
            class="btn btn-secondary"
            disabled={oauthBusy}
            onclick={connectOauth}
          >
            {oauthBusy ? 'Esperando…' : oauth.connected ? 'Reautorizar' : 'Autorizar con Kick'}
          </button>
          {#if oauth.connected}
            <button type="button" class="btn btn-danger" onclick={disconnectOauth}>Quitar</button>
          {/if}
        </div>
      </div>

      <div class="session-box">
        <div>
          <strong>{t('settings.streamerSession')}</strong>
          <div class="muted">
            {status.streamerSession.loggedIn ? `Conectado como @${status.streamerSession.username}` : 'Sin iniciar sesión'}
          </div>
        </div>
        <div class="inline-row">
          <button type="button" class="btn btn-secondary" onclick={() => openLogin('streamer')}>
            {t('settings.loginKick')}
          </button>
          <button type="button" class="btn btn-secondary" onclick={() => checkSession('streamer')}>
            Comprobar
          </button>
          {#if status.streamerSession.loggedIn}
            <button type="button" class="btn btn-danger" onclick={() => logout('streamer')}>
              {t('settings.logoutKick')}
            </button>
          {/if}
        </div>
      </div>

      <div class="session-box">
        <div>
          <strong>{t('settings.botSession')}</strong>
          <div class="muted">
            {status.botSession.loggedIn ? `Bot activo como @${status.botSession.username}` : 'Opcional (sin configurar)'}
          </div>
        </div>
        <div class="inline-row">
          <button type="button" class="btn btn-secondary" onclick={() => openLogin('bot')}>
            {t('settings.loginKick')}
          </button>
          <button type="button" class="btn btn-secondary" onclick={() => checkSession('bot')}>
            Comprobar
          </button>
          {#if status.botSession.loggedIn}
            <button type="button" class="btn btn-danger" onclick={() => logout('bot')}>
              {t('settings.logoutKick')}
            </button>
          {/if}
        </div>
      </div>
    </div>

    <div class="panel stack">
      <h2>Respaldos y mantenimiento</h2>
      <p class="muted">
        Guardá una copia de tus alertas, comandos y ajustes para no perderlos o pasarlos a otra PC.
      </p>

      <div class="inline-row">
        <button type="button" class="btn btn-secondary" onclick={exportBackup}>
          {t('settings.exportBackup')}
        </button>
        <button type="button" class="btn btn-secondary" onclick={() => (showRestore = !showRestore)}>
          Restaurar respaldo
        </button>
      </div>

      {#if showRestore}
        <div class="advanced-box">
          <textarea
            class="textarea"
            rows="3"
            bind:value={importText}
            placeholder="Pegá aquí el texto JSON de tu respaldo..."
          ></textarea>
          <div>
            <button type="button" class="btn btn-secondary" onclick={importBackup}>
              {t('settings.importBackup')}
            </button>
          </div>
        </div>
      {/if}

      <div class="row-divider stack">
        <div class="inline-row">
          <button
            type="button"
            class="btn btn-secondary"
            onclick={async () => {
              try {
                await api.clearTtsCache();
                onNotify('Caché de voces vaciada');
              } catch (err) {
                onNotify(String(err));
              }
            }}
          >
            Limpiar caché de voces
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
        <p class="muted">
          {updateNote || 'Borra audios temporales guardados del TTS para liberar espacio en disco.'}
        </p>
      </div>

      <div class="row-divider">
        <button
          type="button"
          class="advanced-toggle"
          class:is-open={showAdvanced}
          onclick={() => (showAdvanced = !showAdvanced)}
          aria-expanded={showAdvanced}
        >
          <span class="chev"><NavIcon name="chevronDown" size={16} /></span>
          <span>Opciones avanzadas (red y OBS)</span>
        </button>

        {#if showAdvanced}
          <div class="advanced-box">
            <div class="two-cols">
              <label class="field">
                <span class="muted">Puerto local de OBS</span>
                <input class="input tabular" type="number" min="1024" max="65530" bind:value={draft.overlayPort} />
                <span class="muted hint-xs">Solo cambialo si otro programa ya usa el 3877.</span>
              </label>
              <label class="field">
                <span class="muted">Cluster de conexión</span>
                <input class="input" type="text" bind:value={draft.pusherCluster} />
                <span class="muted hint-xs">Usá us2 salvo que Kick cambie de servidor.</span>
              </label>
            </div>

            <div class="toggle-group">
              <label class="switch">
                <input type="checkbox" bind:checked={draft.writeLabelFiles} />
                <span>Exportar archivos .txt para OBS</span>
              </label>
              <p class="muted hint-xs">
                Guarda último seguidor y viewers en archivos de texto si preferís usar fuentes de texto en OBS.
              </p>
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

  .field,
  .toggle-group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .hint-xs {
    font-size: 0.75rem;
  }
</style>
