<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import NavIcon from '../components/NavIcon.svelte';
  import HelpTip from '../components/HelpTip.svelte';
  import SaveBadge from '../components/SaveBadge.svelte';
  import { api } from '../lib/api';
  import { bindAutosave, createAutosave } from '../lib/autosave.svelte';
  import { uiMode } from '../lib/uiMode.svelte';
  import { t } from '../lib/i18n';
  import type { AppConfig, ChatRole, MusicConfig, MusicSnapshot } from '../lib/types';

  interface Props {
    config: AppConfig;
    music: MusicSnapshot | null;
    onSave: (next: AppConfig) => Promise<boolean>;
    onUpdateMusic: (next: MusicSnapshot) => void;
    onNotify: (msg: string, kind?: 'success' | 'error' | 'info') => void;
  }

  let { config, music, onSave, onUpdateMusic, onNotify }: Props = $props();
  let musicCfg = $state<MusicConfig>(untrack(() => $state.snapshot(config.music)));
  let songInput = $state('');
  let adding = $state(false);
  let showAdvanced = $state(false);

  const saver = createAutosave(save);
  const onField = bindAutosave(saver);

  onDestroy(() => {
    void saver.flush();
  });

  const smtcCoverSrc = $derived.by(() => {
    const raw = music?.smtc.coverUrl ?? '';
    if (!raw) return '';
    const sep = raw.includes('?') ? '&' : '?';
    const key = encodeURIComponent(`${music?.smtc.title ?? ''}|${music?.smtc.artist ?? ''}`);
    return `${raw}${sep}v=${key}`;
  });

  async function save(): Promise<boolean> {
    const snap = $state.snapshot(musicCfg);
    snap.maxDurationSeconds = Math.max(0, Math.round(Number(snap.maxDurationSeconds) || 0));
    snap.maxPerUser = Math.max(1, Math.round(Number(snap.maxPerUser) || 1));
    return await onSave({ ...$state.snapshot(config), music: snap });
  }

  async function addSong(e: Event): Promise<void> {
    e.preventDefault();
    const q = songInput.trim();
    if (!q) return;
    adding = true;
    try {
      const updated = await api.addMusicRequest(q);
      onUpdateMusic(updated);
      songInput = '';
    } catch (err) {
      onNotify(String(err), 'error');
    } finally {
      adding = false;
    }
  }

  async function skip(): Promise<void> {
    try {
      onUpdateMusic(await api.skipMusicTrack());
    } catch (err) {
      onNotify(String(err), 'error');
    }
  }

  async function togglePlay(): Promise<void> {
    if (!music) return;
    try {
      onUpdateMusic(await api.setMusicPlaying(!music.requestPlaying));
    } catch (err) {
      onNotify(String(err), 'error');
    }
  }

  async function removeTrack(id: string): Promise<void> {
    try {
      onUpdateMusic(await api.removeMusicTrack(id));
    } catch (err) {
      onNotify(String(err), 'error');
    }
  }

  async function clearAll(): Promise<void> {
    try {
      onUpdateMusic(await api.clearMusicQueue());
    } catch (err) {
      onNotify(String(err), 'error');
    }
  }
</script>

<section class="view" oninput={onField} onchange={onField}>
  <div class="view-header">
    <div class="title-line">
      <h1>{t('music.title')}</h1>
      <HelpTip
        text="KickFlip puede mostrar en OBS lo que suena en tu PC, y aceptar pedidos de canciones desde el chat."
        align="left" guideId="musica"
      />
    </div>
    <SaveBadge state={saver.state} />
  </div>

  <div class="grid-two" class:is-expanded={showAdvanced}>
    <div class="panel stack">
      <h2>{t('music.nowPlaying')}</h2>

      {#if music?.currentRequest}
        <div class="np-box">
          {#if music.currentRequest.thumbnailUrl}
            <img class="cover" src={music.currentRequest.thumbnailUrl} alt="" />
          {/if}
          <div class="np-meta">
            <strong>{music.currentRequest.title}</strong>
            <span class="muted">{music.currentRequest.author} · Pedido por @{music.currentRequest.requestedBy}</span>
          </div>
          <div class="np-btns">
            <button type="button" class="btn btn-secondary" onclick={togglePlay}>
              {music.requestPlaying ? 'Pausar' : 'Reproducir'}
            </button>
            <button type="button" class="btn btn-secondary" onclick={skip}>
              {t('music.skipTrack')}
            </button>
          </div>
        </div>

        {#if music.requestPlaying}
          <p class="muted" style="font-size: 0.8125rem;">
            Reproduciendo en segundo plano (podés cambiar de pestaña sin cortar el tema).
          </p>
        {/if}
      {:else if music?.smtc.active}
        <div class="np-box">
          {#if music.smtc.hasCover && smtcCoverSrc}
            <img class="cover" src={smtcCoverSrc} alt="" />
          {/if}
          <div class="np-meta">
            <strong>{music.smtc.title}</strong>
            <span class="muted">{music.smtc.artist} · Detectado en tu PC</span>
          </div>
        </div>
      {:else}
        <p class="muted">{t('music.nothingPlaying')}</p>
      {/if}

      <div class="row-divider stack">
        <h3>Configuración rápida</h3>
        <div class="toggle-group" data-search="musica-smtc">
          <label class="switch">
            <input type="checkbox" bind:checked={musicCfg.smtcEnabled} />
            <span>Mostrar lo que escuchás en tu PC</span>
          </label>
          <p class="muted toggle-desc">
            Aparece en OBS el tema que suena en Spotify, Chrome, YouTube o VLC.
          </p>
        </div>

        <div class="toggle-group" data-search="musica-pedidos">
          <div class="switch-with-help">
            <label class="switch">
              <input type="checkbox" bind:checked={musicCfg.requestsEnabled} />
              <span>Permitir pedidos por chat</span>
            </label>
            <HelpTip text="Los viewers piden canciones escribiendo !sr y el nombre del tema." guideId="musica" />
          </div>
        </div>

        {#if !uiMode.simple}
          <div>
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
                <div class="two-cols">
                  <label class="field">
                    <span class="muted">Comando</span>
                    <input class="input" type="text" bind:value={musicCfg.requestCommand} />
                    <span class="field-hint">Lo que escribe el viewer antes del nombre del tema.</span>
                  </label>
                  <label class="field">
                    <span class="muted">Quién puede pedir</span>
                    <select class="select" bind:value={musicCfg.minRole as ChatRole}>
                      <option value="everyone">Todos</option>
                      <option value="follower">Seguidores</option>
                      <option value="subscriber">Suscriptores</option>
                      <option value="vip">VIPs</option>
                      <option value="moderator">Mods</option>
                    </select>
                    <span class="field-hint">Rol mínimo para aceptar un pedido.</span>
                  </label>
                  <label class="field">
                    <span class="muted">Duración máx. (seg)</span>
                    <input class="input tabular" type="number" min="30" bind:value={musicCfg.maxDurationSeconds} />
                    <span class="field-hint">Rechaza videos más largos para no trabar la cola.</span>
                  </label>
                  <label class="field">
                    <span class="muted">Máximo por usuario</span>
                    <input class="input tabular" type="number" min="1" bind:value={musicCfg.maxPerUser} />
                    <span class="field-hint">Cuántos pedidos puede tener en cola la misma persona.</span>
                  </label>
                </div>
              </div>
            {/if}
          </div>
        {/if}
      </div>
    </div>

    <div class="panel stack">
      <div class="queue-head">
        <h2>{t('music.queueTitle')} ({music?.queue.length ?? 0})</h2>
        <button
          type="button"
          class="btn btn-danger"
          disabled={!music || music.queue.length === 0}
          onclick={clearAll}
        >
          {t('music.clearQueue')}
        </button>
      </div>

      <form class="inline-row" onsubmit={addSong}>
        <input
          class="input"
          type="text"
          bind:value={songInput}
          placeholder={t('music.addUrlPlaceholder')}
          data-no-save
          aria-label="Buscar una canción"
        />
        <button type="submit" class="btn btn-secondary shrink-btn" disabled={adding}>
          {adding ? 'Buscando...' : t('music.addTrack')}
        </button>
      </form>

      {#if !music || music.queue.length === 0}
        <p class="muted">La cola de pedidos está vacía.</p>
      {:else}
        <ul class="queue-list">
          {#each music.queue as track (track.id)}
            <li class="queue-row">
              <div>
                <strong>{track.title}</strong>
                <div class="muted">{track.author} · @{track.requestedBy}</div>
              </div>
              <button type="button" class="btn btn-ghost" onclick={() => removeTrack(track.id)}>
                Quitar
              </button>
            </li>
          {/each}
        </ul>
      {/if}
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

  .view-header,
  .queue-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }

  .title-line {
    display: flex;
    align-items: center;
  }

  .switch-with-help {
    display: flex;
    align-items: center;
    gap: 4px;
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

  .np-box {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px;
    background-color: var(--bg-asphalt);
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
  }

  .cover {
    width: 52px;
    height: 52px;
    border-radius: 6px;
    object-fit: cover;
    flex-shrink: 0;
  }

  .np-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  .np-btns,
  .inline-row {
    display: flex;
    gap: 8px;
  }

  .shrink-btn {
    flex-shrink: 0;
  }

  .toggle-group {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .toggle-desc {
    padding-left: 50px;
    font-size: 0.8125rem;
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

  .queue-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .queue-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 9px 12px;
    background-color: var(--bg-asphalt);
    border-radius: var(--radius-sm);
  }
</style>
