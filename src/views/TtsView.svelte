<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import { openUrl } from '@tauri-apps/plugin-opener';
  import NavIcon from '../components/NavIcon.svelte';
  import HelpTip from '../components/HelpTip.svelte';
  import SaveBadge from '../components/SaveBadge.svelte';
  import { api } from '../lib/api';
  import { bindAutosave, createAutosave } from '../lib/autosave.svelte';
  import { checklist } from '../lib/checklist.svelte';
  import { uiMode } from '../lib/uiMode.svelte';
  import { t } from '../lib/i18n';
  import type {
    AppConfig,
    ChatRole,
    TtsAudioOutput,
    TtsConfig,
    TtsEmoteMode,
    TtsProvider,
    TtsStatus,
    TtsTriggerMode,
    VoiceInfo
  } from '../lib/types';

  interface Props {
    config: AppConfig;
    ttsStatus: TtsStatus;
    onSave: (next: AppConfig) => Promise<boolean>;
    onNotify: (msg: string, kind?: 'success' | 'error' | 'info') => void;
  }

  let { config, ttsStatus, onSave, onNotify }: Props = $props();
  let tts = $state<TtsConfig>(untrack(() => $state.snapshot(config.tts)));
  let voices = $state<VoiceInfo[]>([]);
  let voiceQuery = $state('');
  let keyMessage = $state('');
  let testText = $state('¡Hola! Así suena esta voz en KickFlip');
  let showAdvanced = $state(false);
  let testingVoice = $state(false);
  let testVoiceTimer: ReturnType<typeof setTimeout> | null = null;
  let voiceSearchTimer: ReturnType<typeof setTimeout> | null = null;
  let voiceReqSeq = 0;

  const saver = createAutosave(saveTts);
  const onField = bindAutosave(saver);

  const activeVoiceId = $derived(
    tts.provider === 'webSpeech'
      ? 'system-default'
      : tts.provider === 'fishAudio'
        ? tts.fishVoiceId
        : tts.edgeVoiceId
  );

  // El botón Voz activa / Voz apagada vive en el topbar y cambia config.tts.
  // Si esta vista está abierta, el switch tiene que seguirlo sin pisarlo.
  let lastConfigTtsEnabled = $state(untrack(() => config.tts.enabled));
  $effect(() => {
    const next = config.tts.enabled;
    if (next !== lastConfigTtsEnabled) {
      lastConfigTtsEnabled = next;
      tts.enabled = next;
    }
  });

  const providerLabel = $derived(
    tts.provider === 'fishAudio'
      ? 'Fish Audio'
      : tts.provider === 'edgeNeural'
        ? 'Edge Neural'
        : 'Voz del sistema'
  );

  function finishVoiceTest(): void {
    if (testVoiceTimer) {
      clearTimeout(testVoiceTimer);
      testVoiceTimer = null;
    }
    testingVoice = false;
  }

  async function loadVoices(): Promise<void> {
    const seq = ++voiceReqSeq;
    try {
      const list = await api.listTtsVoices(tts.provider, tts.fishApiKey, voiceQuery);
      if (seq === voiceReqSeq) {
        voices = list;
      }
    } catch (err) {
      if (seq === voiceReqSeq) {
        onNotify(String(err), 'error');
      }
    }
  }

  function scheduleLoadVoices(): void {
    if (voiceSearchTimer) clearTimeout(voiceSearchTimer);
    voiceSearchTimer = setTimeout(() => {
      voiceSearchTimer = null;
      loadVoices();
    }, 250);
  }

  async function validateFish(): Promise<void> {
    try {
      const res = await api.validateFishKey(tts.fishApiKey);
      keyMessage = res.message;
      if (res.valid) {
        await loadVoices();
      }
    } catch (err) {
      keyMessage = String(err);
      onNotify(String(err), 'error');
    }
  }

  async function openFishKeys(): Promise<void> {
    const url = 'https://fish.audio/app/api-keys';
    try {
      await openUrl(url);
    } catch {
      window.open(url, '_blank');
    }
  }

  async function saveTts(): Promise<boolean> {
    const snap = $state.snapshot(tts);
    snap.minKicks = Math.max(0, Math.round(Number(snap.minKicks) || 0));
    snap.maxChars = Math.min(500, Math.max(20, Math.round(Number(snap.maxChars) || 180)));
    snap.maxQueueSize = Math.min(50, Math.max(1, Math.round(Number(snap.maxQueueSize) || 8)));
    return await onSave({ ...$state.snapshot(config), tts: snap });
  }

  async function clearQueue(): Promise<void> {
    try {
      ttsStatus = await api.clearTtsQueue();
    } catch (err) {
      onNotify(String(err), 'error');
    }
  }

  async function testVoice(): Promise<void> {
    if (testingVoice) return;
    if (ttsStatus.muted) {
      onNotify('La voz está silenciada. Prendela arriba para escucharla.', 'error');
      return;
    }
    if (!tts.enabled) {
      onNotify('La voz está apagada. Prendela para escuchar la prueba.', 'error');
      return;
    }
    testingVoice = true;
    if (testVoiceTimer) clearTimeout(testVoiceTimer);
    testVoiceTimer = setTimeout(finishVoiceTest, 6000);
    try {
      const saved = await saveTts();
      if (!saved) {
        finishVoiceTest();
        return;
      }
      await api.testTtsVoice(testText);
      checklist.mark('voiceChosen');
      onNotify('Prueba de voz enviada');
    } catch (err) {
      finishVoiceTest();
      onNotify(String(err), 'error');
    }
  }

  function selectVoice(id: string): void {
    if (tts.provider === 'fishAudio') tts.fishVoiceId = id;
    else if (tts.provider === 'edgeNeural') tts.edgeVoiceId = id;
    checklist.mark('voiceChosen');
    saver.schedule();
  }

  function playVoice(id: string): void {
    selectVoice(id);
    void testVoice();
  }

  onMount(() => {
    loadVoices();
    window.addEventListener('kickflip:local-tts-done', finishVoiceTest);
  });

  onDestroy(() => {
    void saver.flush();
    window.removeEventListener('kickflip:local-tts-done', finishVoiceTest);
    if (voiceSearchTimer) {
      clearTimeout(voiceSearchTimer);
      voiceSearchTimer = null;
    }
    finishVoiceTest();
  });
</script>

<section class="view" oninput={onField} onchange={onField}>
  <div class="view-header">
    <div class="title-line">
      <h1>{t('tts.title')}</h1>
      <HelpTip
        text="KickFlip puede leer en voz alta lo que escribe el chat y tus alertas. Elegí una voz y probala."
        align="left" guideId="voz"
      />
    </div>
    <SaveBadge state={saver.state} />
  </div>

  <div class="grid-two" class:is-expanded={showAdvanced}>
    <div class="panel">
      <div class="form-stack">
        <div class="switch-row" data-search="voz-habilitado">
          <label class="switch">
            <input type="checkbox" bind:checked={tts.enabled} />
            <span>Leer en voz alta</span>
          </label>
          <span class="state-pill" class:is-ready={tts.enabled} class:is-off={!tts.enabled}>
            {tts.enabled ? 'Activa' : 'Apagada'}
          </span>
        </div>
        <p class="field-hint">
          Si lo apagás, el chat y las alertas no se leen. Los sonidos de alerta siguen funcionando.
        </p>

        <label class="field" data-search="voz-voz">
          <span class="muted label-with-help">
            Voz
            <HelpTip
              text="Edge Neural es gratis y no necesita clave. Fish Audio usa tu propia clave gratuita."
              example="Elegí una voz del catálogo →"
              guideId="voz"
            />
          </span>
          <select class="select" bind:value={tts.provider as TtsProvider} onchange={loadVoices}>
            <option value="edgeNeural">{t('tts.providerEdge')}</option>
            <option value="fishAudio">{t('tts.providerFish')}</option>
            <option value="webSpeech">{t('tts.providerWebSpeech')}</option>
          </select>
          <span class="field-hint">
            Edge es la opción más estable y no pide cuenta. Fish Audio permite clonar voces con tu clave.
          </span>
        </label>

        {#if tts.provider === 'fishAudio'}
          <div class="field">
            <div class="label-between">
              <span class="muted">{t('tts.apiKeyLabel')}</span>
              <button type="button" class="subtle-link" onclick={openFishKeys}>
                <span>Conseguir clave gratis</span>
                <NavIcon name="externalLink" size={13} />
              </button>
            </div>
            <div class="inline-row">
              <input
                class="input"
                type="password"
                bind:value={tts.fishApiKey}
                placeholder="Pegá tu clave de fish.audio"
              />
              <button type="button" class="btn btn-secondary shrink-btn" onclick={validateFish}>
                {t('tts.validateKey')}
              </button>
            </div>
            {#if keyMessage}
              <span class="muted">{keyMessage}</span>
            {/if}
            <span class="field-hint">
              La clave se guarda solo en tu PC y se usa para pedir el audio a Fish Audio.
            </span>
          </div>
        {/if}

        <label class="field" data-search="voz-cuando">
          <span class="muted">Qué leer</span>
          <select class="select" bind:value={tts.triggerMode as TtsTriggerMode}>
            <option value="commandOnly">Solo cuando escriben !tts</option>
            <option value="allChat">Todo el chat</option>
            <option value="kicksMin">Solo desde cierta cantidad de Kicks</option>
            <option value="rewardMatch">Solo canjes de puntos</option>
          </select>
          <span class="field-hint">
            Elegí si querés leer todo el chat o limitarlo a un comando, a los que donaron Kicks o a un canje.
          </span>
        </label>

        {#if tts.triggerMode === 'commandOnly'}
          <label class="field">
            <span class="muted">Comando</span>
            <input class="input" type="text" bind:value={tts.commandPrefix} />
            <span class="field-hint">El mensaje debe empezar con este texto, por ejemplo «!tts hola».</span>
          </label>
        {:else if tts.triggerMode === 'kicksMin'}
          <label class="field">
            <span class="muted">Mínimo de Kicks</span>
            <input class="input tabular" type="number" min="1" bind:value={tts.minKicks} />
            <span class="field-hint">Solo se leen los mensajes de quienes hayan enviado al menos esta cantidad.</span>
          </label>
        {:else if tts.triggerMode === 'rewardMatch'}
          <label class="field">
            <span class="muted">Nombre de la recompensa</span>
            <input class="input" type="text" bind:value={tts.rewardMatch} />
            <span class="field-hint">Coincide con el nombre del canje; podés usar * como comodín.</span>
          </label>
        {/if}

        <div class="two-cols">
          <label class="field" data-search="voz-velocidad">
            <span class="muted">Velocidad ({tts.speed.toFixed(1)}x)</span>
            <input
              type="range"
              min="0.6"
              max="1.8"
              step="0.1"
              bind:value={tts.speed}
              aria-label="Velocidad"
              style={`--pct: ${Math.round(((tts.speed - 0.6) / 1.2) * 100)}%`}
            />
            <span class="range-hint"><span>Más lento</span><span>Más rápido</span></span>
          </label>
          <label class="field" data-search="voz-volumen">
            <span class="muted">Volumen ({Math.round(tts.volume * 100)}%)</span>
            <input
              type="range"
              min="0.1"
              max="1"
              step="0.05"
              bind:value={tts.volume}
              aria-label="Volumen"
              style={`--pct: ${Math.round(((tts.volume - 0.1) / 0.9) * 100)}%`}
            />
            <span class="range-hint"><span>Bajo</span><span>Alto</span></span>
          </label>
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
              <span>Más opciones de voz</span>
            </button>

            {#if showAdvanced}
              <div class="advanced-box">
                <div class="two-cols">
                  <label class="field">
                    <span class="muted">Quién puede usarla</span>
                    <select class="select" bind:value={tts.minRole as ChatRole}>
                      <option value="everyone">Cualquier usuario</option>
                      <option value="follower">Seguidores</option>
                      <option value="subscriber">Suscriptores</option>
                      <option value="vip">VIPs</option>
                      <option value="moderator">Moderadores</option>
                    </select>
                  </label>

                  <label class="field">
                    <span class="muted">Dónde suena</span>
                    <select class="select" bind:value={tts.outputTarget as TtsAudioOutput}>
                      <option value="auto">Automático (recomendado)</option>
                      <option value="overlayOnly">Solo en el overlay de OBS</option>
                      <option value="appOnly">Solo en la app</option>
                      <option value="overlayAndApp">En los dos (puede sonar doble)</option>
                    </select>
                    <span class="field-hint">
                      Automático suena una sola vez: en el overlay si hay uno abierto; si no, en la app.
                    </span>
                  </label>
                </div>

                <div class="two-cols">
                  <div class="field">
                    <label class="switch">
                      <input type="checkbox" bind:checked={tts.readUsername} />
                      <span>Decir quién lo escribió</span>
                    </label>
                    <span class="field-hint">Antes del mensaje dice el nombre de quien escribe.</span>
                  </div>
                  <div class="field">
                    <label class="switch">
                      <input type="checkbox" bind:checked={tts.antiSpam} />
                      <span>Filtrar spam</span>
                    </label>
                    <span class="field-hint">Descarta URLs, mayúsculas excesivas y texto repetido.</span>
                  </div>
                </div>

                <div class="two-cols">
                  <label class="field">
                    <span class="muted">Máximo de caracteres</span>
                    <input class="input tabular" type="number" min="20" max="500" bind:value={tts.maxChars} />
                    <span class="field-hint">Los mensajes más largos se cortan para no atrasar la cola.</span>
                  </label>
                  <label class="field">
                    <span class="muted">Tamaño máximo de la cola</span>
                    <input class="input tabular" type="number" min="1" max="50" bind:value={tts.maxQueueSize} />
                    <span class="field-hint">Cuántos mensajes pueden esperar turno antes de descartar los viejos.</span>
                  </label>
                </div>

                <div class="two-cols">
                  <label class="field">
                    <span class="muted">Longitud mínima (0 = todas)</span>
                    <input class="input tabular" type="number" min="0" max="500" bind:value={tts.minChars} />
                    <span class="field-hint">Ignora mensajes más cortos que esto, por ejemplo «xd».</span>
                  </label>
                  <label class="field">
                    <span class="muted">No repetir durante (segundos)</span>
                    <input
                      class="input tabular"
                      type="number"
                      min="0"
                      max="600"
                      bind:value={tts.repeatWindowSecs}
                    />
                    <span class="field-hint">Si el mismo texto se repite dentro de esta ventana, se lee una sola vez.</span>
                  </label>
                </div>

                <label class="field">
                  <span class="muted">Emotes en la lectura</span>
                  <select class="select" bind:value={tts.emoteMode as TtsEmoteMode}>
                    <option value="skip">Omitirlos</option>
                    <option value="cue">Decir «emote»</option>
                    <option value="read">Leer su nombre</option>
                  </select>
                  <span class="field-hint">Define qué hace la voz cuando el mensaje trae emotes o emojis.</span>
                </label>

                <p class="muted tts-headphones-hint">
                  Si no usás auriculares, bajá el volumen de la fuente del overlay en el mezclador
                  de OBS: el micrófono capta el TTS de los parlantes y se escucha doble.
                </p>
              </div>
            {/if}
          </div>
        {/if}

        <div class="row-divider">
          <div class="inline-row">
            <input class="input" type="text" bind:value={testText} data-no-save aria-label="Texto de prueba" />
            <button type="button" class="btn btn-secondary shrink-btn" disabled={testingVoice} onclick={testVoice}>
              {testingVoice ? 'Probando...' : t('tts.testVoice')}
            </button>
          </div>
        </div>
      </div>
    </div>

    <div class="panel">
      <div class="list-head">
        <h2>Catálogo de voces</h2>
        <div class="inline-row">
          <input
            class="input"
            type="search"
            bind:value={voiceQuery}
            placeholder={t('tts.searchVoices')}
            oninput={scheduleLoadVoices}
            data-no-save
            aria-label="Buscar voces"
          />
        </div>
      </div>

      <p class="muted provider-line">Voces de {providerLabel}.</p>

      <ul class="voice-list" data-search="voz-catalogo">
        {#each voices as voice (voice.id)}
          <li class="voice-item" class:is-selected={activeVoiceId === voice.id}>
            <button type="button" class="voice-main" onclick={() => selectVoice(voice.id)}>
              <div class="voice-text">
                <strong>{voice.name}</strong>
                <div class="muted">{voice.description}</div>
              </div>
              <span class="muted voice-lang">{voice.languages.join(', ')}</span>
            </button>
            <button
              type="button"
              class="icon-btn voice-play"
              aria-label={`Escuchar ${voice.name}`}
              title="Escuchar"
              onclick={() => playVoice(voice.id)}
            >
              <NavIcon name="play" size={15} />
            </button>
          </li>
        {/each}
      </ul>

      <div class="row-divider queue-head">
        <h3>Cola en vivo ({ttsStatus.queue.length})</h3>
        <div class="inline-row">
          <button
            type="button"
            class="btn btn-secondary"
            disabled={ttsStatus.queue.length === 0}
            onclick={() => api.skipTtsCurrent().catch((err) => onNotify(String(err), 'error'))}
          >
            {t('tts.skip')}
          </button>
          <button
            type="button"
            class="btn btn-danger"
            disabled={ttsStatus.queue.length === 0}
            onclick={clearQueue}
          >
            {t('tts.clearQueue')}
          </button>
        </div>
      </div>

      {#if ttsStatus.queue.length === 0}
        <p class="muted queue-empty">No hay mensajes esperando para leerse.</p>
      {:else}
        <ul class="queue-list">
          {#each ttsStatus.queue as item (item.id)}
            <li class="queue-item">
              <strong>@{item.username}</strong>
              <span>{item.text}</span>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  </div>
</section>

<style>
  .view,
  .form-stack {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .view-header,
  .list-head,
  .queue-head,
  .label-between,
  .switch-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }

  .title-line {
    display: flex;
    align-items: center;
  }

  .switch-row {
    justify-content: flex-start;
    flex-wrap: wrap;
  }

  .switch-row .switch {
    flex-shrink: 0;
  }

  .switch-row .state-pill {
    margin-left: auto;
  }

  .label-with-help {
    display: inline-flex;
    align-items: center;
  }

  .grid-two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
    align-items: stretch;
  }

  @media (max-width: 960px) {
    .grid-two {
      grid-template-columns: 1fr;
    }
  }

  .grid-two > .panel {
    height: 100%;
    display: flex;
    flex-direction: column;
  }

  .grid-two.is-expanded {
    align-items: start;
  }

  .grid-two.is-expanded > .panel {
    height: auto;
  }

  .two-cols {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .inline-row {
    display: flex;
    gap: 8px;
  }

  .shrink-btn {
    flex-shrink: 0;
  }

  .range-hint {
    display: flex;
    justify-content: space-between;
    font-size: 0.6875rem;
    color: var(--text-muted);
    margin-top: -4px;
  }

  .field-hint {
    display: block;
    font-size: 0.6875rem;
    color: var(--text-muted);
    margin-top: 2px;
    line-height: 1.4;
  }

  .tts-headphones-hint {
    font-size: 0.72rem;
    line-height: 1.45;
    margin: 0;
  }

  .provider-line {
    margin: 8px 0 0;
  }

  .voice-list {
    list-style: none;
    margin: 10px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex: 1;
    max-height: 440px;
    overflow-y: auto;
  }

  .voice-item {
    display: flex;
    align-items: stretch;
    gap: 6px;
    /* Sin flex-shrink:0 la lista larga aplasta las filas hasta superponer el texto. */
    flex: 0 0 auto;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background-color: var(--bg-asphalt);
    overflow: hidden;
  }

  .voice-item.is-selected {
    border-color: var(--kick-neon);
    background-color: var(--bg-elevated);
  }

  .voice-main {
    flex: 1;
    min-width: 0;
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 10px;
    padding: 10px 12px;
    text-align: left;
    color: var(--text-primary);
  }

  .voice-text {
    flex: 1;
    min-width: 0;
  }

  .voice-text strong {
    display: block;
  }

  /* Las descripciones de Fish Audio traen varios párrafos: mostrar solo dos. */
  .voice-text .muted {
    display: -webkit-box;
    line-clamp: 2;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    line-height: 1.4;
  }

  .voice-lang {
    flex-shrink: 0;
    max-width: 38%;
    font-size: 0.75rem;
    text-align: right;
    overflow-wrap: anywhere;
  }

  .icon-btn {
    width: 40px;
    border-radius: 0;
    border: none;
    border-left: 1px solid var(--border-subtle);
    background-color: transparent;
    color: var(--text-secondary);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .icon-btn:hover {
    background-color: var(--bg-elevated);
    color: var(--kick-neon);
  }

  .queue-list {
    list-style: none;
    margin: 10px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 220px;
    overflow-y: auto;
  }

  .queue-item {
    display: flex;
    gap: 8px;
    align-items: baseline;
    padding: 7px 10px;
    border-radius: var(--radius-sm);
    background-color: var(--bg-elevated);
    font-size: var(--text-sm);
  }

  .queue-item strong {
    flex-shrink: 0;
    color: var(--accent);
  }

  .queue-item span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .queue-empty {
    margin: 10px 0 0;
  }
</style>
