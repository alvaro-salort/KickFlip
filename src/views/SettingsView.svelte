<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { save as saveDialog } from '@tauri-apps/plugin-dialog';
  import NavIcon from '../components/NavIcon.svelte';
  import HelpTip from '../components/HelpTip.svelte';
  import { api } from '../lib/api';
  import { checkOverlayServer, overlayHealth, probeObs } from '../lib/overlayHealth.svelte';
  import { uiMode } from '../lib/uiMode.svelte';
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
    overlayBaseUrl: string;
    onSave: (next: AppConfig) => Promise<boolean>;
    onUpdateStatus: (next: KickStatusSnapshot) => void;
    onUpdateAvailable: (ev: UpdateAvailableEvent) => void;
    onConfigImported: (next: AppConfig) => void;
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
    onNotify
  }: Props = $props();
  let draft = $state<AppConfig>(untrack(() => $state.snapshot(config)));
  let fileInput = $state<HTMLInputElement | null>(null);
  let showBrowserLogin = $state(false);
  let showBot = $state(false);
  let showAdvanced = $state(false);
  let checkingUpdate = $state(false);
  let installingUpdate = $state(false);
  let saving = $state(false);
  let savedFlash = $state(false);
  let updateFound = $state<UpdateCheckResult | null>(null);
  let oauth = $state<KickOAuthStatus>({
    connected: false,
    expired: false,
    expiresAt: 0,
    userName: ''
  });
  let oauthBusy = $state(false);
  let probing = $state(false);

  const overlayUrl = $derived(overlayBaseUrl);

  const dirty = $derived(
    draft.overlayPort !== config.overlayPort ||
      draft.writeLabelFiles !== config.writeLabelFiles
  );

  async function refreshOauth(): Promise<void> {
    try {
      const next = await api.kickOAuthStatus();
      if (next) oauth = next;
    } catch {
      // Sin backend (dev web) no hay estado que mostrar.
    }
  }

  onMount(() => {
    void refreshOauth();
    void checkOverlayServer(overlayBaseUrl);
  });

  async function runDiagnostics(): Promise<void> {
    if (probing) return;
    probing = true;
    await checkOverlayServer(overlayUrl);
    await probeObs();
    probing = false;
  }

  async function connectOauth(): Promise<void> {
    if (oauthBusy) return;
    oauthBusy = true;
    onNotify('Terminá la autorización en el navegador…', 'info');
    try {
      const next = await api.startKickOAuth();
      if (next) oauth = next;
      onNotify(
        oauth.connected ? 'Cuenta autorizada con Kick' : 'Kick no devolvió la autorización',
        oauth.connected ? 'success' : 'error'
      );
    } catch (err) {
      onNotify(String(err), 'error');
    } finally {
      oauthBusy = false;
    }
  }

  async function disconnectOauth(): Promise<void> {
    try {
      const next = await api.disconnectKickOAuth();
      if (next) oauth = next;
      onNotify('Autorización de Kick eliminada');
    } catch (err) {
      onNotify(String(err), 'error');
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
      overlayPort: port,
      writeLabelFiles: draft.writeLabelFiles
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

  async function openLogin(kind: SessionKind): Promise<void> {
    try {
      await api.openKickLogin(kind);
      onNotify('Iniciá sesión en la ventana de Kick y volvé a esta pantalla.', 'info');
    } catch (err) {
      onNotify(String(err), 'error');
    }
  }

  async function checkSession(kind: SessionKind): Promise<void> {
    try {
      const session = await api.refreshKickSession(kind);
      const next = $state.snapshot(status);
      if (kind === 'streamer') next.streamerSession = session;
      else next.botSession = session;
      onUpdateStatus(next);
      onNotify(
        session.loggedIn ? `Sesión detectada: @${session.username}` : 'Todavía no hay sesión iniciada',
        session.loggedIn ? 'success' : 'error'
      );
    } catch (err) {
      onNotify(String(err), 'error');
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
      onNotify(String(err), 'error');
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
      <HelpTip
        text="Conectá tu cuenta de Kick para moderar y responder. Las copias de seguridad guardan toda la configuración en un archivo."
        align="left" guideId="ajustes"
      />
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

  <div class="grid-two" class:is-expanded={showAdvanced || showBrowserLogin || showBot}>
    <div class="panel stack" data-search="ajustes-cuenta">
      <h2>Cuentas de Kick</h2>

      <div class="session-box is-primary">
        <div>
          <strong>Conectá tu canal</strong>
          <div class="muted">
            {#if oauth.connected && !oauth.expired}
              Autorizado{oauth.userName ? ` como @${oauth.userName}` : ''}. Se renueva solo.
            {:else if oauth.connected}
              La autorización venció. Volvé a conectar.
            {:else}
              Es la forma recomendada: se abre el navegador una vez.
            {/if}
          </div>
        </div>
        <div class="inline-row">
          <button
            type="button"
            class="btn btn-primary"
            disabled={oauthBusy}
            onclick={connectOauth}
          >
            {oauthBusy ? 'Esperando…' : oauth.connected ? 'Volver a conectar' : 'Conectar con Kick'}
          </button>
          {#if oauth.connected}
            <button type="button" class="btn btn-danger" onclick={disconnectOauth}>Quitar</button>
          {/if}
        </div>
      </div>

      <div class="session-current">
        <span class="muted">Sesión principal:</span>
        <strong>
          {status.streamerSession.loggedIn
            ? `@${status.streamerSession.username}`
            : status.oauthConnected
              ? `@${status.oauthUsername} (OAuth)`
              : 'sin iniciar sesión'}
        </strong>
        {#if status.botSession.loggedIn}
          <span class="muted">· Bot @{status.botSession.username}</span>
        {/if}
      </div>

      <button
        type="button"
        class="advanced-toggle"
        class:is-open={showBrowserLogin}
        aria-expanded={showBrowserLogin}
        onclick={() => (showBrowserLogin = !showBrowserLogin)}
      >
        <span class="chev"><NavIcon name="chevronDown" size={16} /></span>
        <span>Usar inicio de sesión del navegador</span>
      </button>

      {#if showBrowserLogin}
        <div class="advanced-box">
          <p class="muted hint-xs">
            Abre una ventana de Kick. Después de entrar, volvé y comprobá la sesión.
          </p>
          <div class="session-box">
            <div>
              <strong>{t('settings.streamerSession')}</strong>
              <div class="muted">
                {status.streamerSession.loggedIn
                  ? `Conectado como @${status.streamerSession.username}`
                  : status.oauthConnected
                    ? `Autorizado como @${status.oauthUsername} (OAuth)`
                    : 'Sin iniciar sesión'}
              </div>
            </div>
            <div class="inline-row">
              <button type="button" class="btn btn-secondary" onclick={() => openLogin('streamer')}>
                {t('settings.loginKick')}
              </button>
              <button type="button" class="btn btn-secondary" onclick={() => checkSession('streamer')}>
                Comprobar sesión
              </button>
              {#if status.streamerSession.loggedIn}
                <button type="button" class="btn btn-danger" onclick={() => logout('streamer')}>
                  {t('settings.logoutKick')}
                </button>
              {/if}
            </div>
          </div>
        </div>
      {/if}

      <button
        type="button"
        class="advanced-toggle"
        class:is-open={showBot}
        aria-expanded={showBot}
        onclick={() => (showBot = !showBot)}
      >
        <span class="chev"><NavIcon name="chevronDown" size={16} /></span>
        <span>Usar una cuenta bot para responder (opcional)</span>
      </button>

      {#if showBot}
        <div class="advanced-box">
          <div class="session-box">
            <div>
              <strong>{t('settings.botSession')}</strong>
              <div class="muted">
                {status.botSession.loggedIn
                  ? `Bot activo como @${status.botSession.username}`
                  : 'Opcional (sin configurar)'}
              </div>
            </div>
            <div class="inline-row">
              <button type="button" class="btn btn-secondary" onclick={() => openLogin('bot')}>
                {t('settings.loginKick')}
              </button>
              <button type="button" class="btn btn-secondary" onclick={() => checkSession('bot')}>
                Comprobar sesión
              </button>
              {#if status.botSession.loggedIn}
                <button type="button" class="btn btn-danger" onclick={() => logout('bot')}>
                  {t('settings.logoutKick')}
                </button>
              {/if}
            </div>
          </div>
        </div>
      {/if}
    </div>

    <div class="panel stack" data-search="ajustes-respaldo">
      <h2>Copias de seguridad</h2>
      <p class="muted">Guardá tus alertas, comandos y ajustes en un archivo, o recuperalos después.</p>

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
        <p class="muted">
          {updateNote || 'Los audios de voz se guardan temporales para responder más rápido.'}
        </p>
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
          <span>Puerto y red</span>
        </button>

        {#if showAdvanced}
          <div class="advanced-box">
            <div class="two-cols">
              <label class="field">
                <span class="muted">Puerto local de OBS</span>
                <input class="input tabular" type="number" min="1024" max="65530" bind:value={draft.overlayPort} />
                <span class="muted hint-xs">Solo cambialo si otro programa ya usa el 3877.</span>
              </label>
              <div class="field">
                <span class="muted">Feed en vivo</span>
                <span class="state-pill is-ready">Automático</span>
                <span class="muted hint-xs">Kick elige el servidor al conectar; no hay nada que configurar.</span>
              </div>
            </div>

            <div class="diag">
              <div class="diag-row">
                <span class="muted">Servidor de widgets</span>
                <span
                  class="state-pill"
                  class:is-ready={overlayHealth.server === 'ok'}
                  class:is-warn={overlayHealth.server === 'error'}
                  class:is-off={overlayHealth.server === 'checking'}
                >
                  {#if overlayHealth.server === 'ok'}
                    Activo · {overlayHealth.serverLatency} ms
                  {:else if overlayHealth.server === 'error'}
                    Sin respuesta
                  {:else}
                    Comprobando…
                  {/if}
                </span>
              </div>
              <div class="diag-row">
                <span class="muted">OBS</span>
                <span
                  class="state-pill"
                  class:is-ready={overlayHealth.obs === 'ok'}
                  class:is-off={overlayHealth.obs !== 'ok'}
                >
                  {#if overlayHealth.obs === 'ok'}
                    Detectado
                  {:else if overlayHealth.obs === 'error'}
                    No detectado
                  {:else if overlayHealth.obs === 'checking'}
                    Comprobando…
                  {:else}
                    Sin comprobar
                  {/if}
                </span>
              </div>
              <div class="diag-actions">
                <button type="button" class="btn btn-secondary btn-sm" disabled={probing} onclick={runDiagnostics}>
                  {probing ? 'Comprobando…' : 'Probar de nuevo'}
                </button>
                <span class="muted hint-xs">Puerto {draft.overlayPort}</span>
              </div>
              <p class="muted hint-xs">
                Si el servidor no responde, puede que el puerto esté ocupado por otro programa. OBS se detecta
                solo si su WebSocket está activado (puerto 4455).
              </p>
            </div>

            <div class="toggle-group">
              <label class="switch">
                <input type="checkbox" bind:checked={draft.writeLabelFiles} />
                <span>Exportar archivos .txt para OBS</span>
              </label>
              <p class="muted hint-xs">
                Guarda el último seguidor y los viewers en archivos de texto, para fuentes de texto de OBS.
              </p>
            </div>
          </div>
        {/if}
      </div>
    </div>
  </div>

  <div class="panel preferences" data-search="ajustes-modo">
    <div>
      <strong>Modo simple</strong>
      <p class="muted">Oculta las opciones avanzadas de todas las secciones.</p>
    </div>
    <label class="switch">
      <input
        type="checkbox"
        checked={uiMode.simple}
        onchange={(e) => (uiMode.simple = e.currentTarget.checked)}
      />
      <span>{uiMode.simple ? 'Activado' : 'Desactivado'}</span>
    </label>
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

  .session-current {
    display: flex;
    align-items: baseline;
    gap: 6px;
    flex-wrap: wrap;
    font-size: var(--text-sm);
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
    margin: 0;
  }

  .preferences {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }

  .diag {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    border-radius: var(--radius-sm);
    background-color: var(--bg-surface-low);
    border: 1px solid var(--border-subtle);
  }

  .diag-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .diag-actions {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .btn-sm {
    padding: 6px 10px;
    font-size: var(--text-sm);
  }

  .preferences p {
    margin: 2px 0 0;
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
