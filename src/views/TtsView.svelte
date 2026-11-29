<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import { openUrl } from '@tauri-apps/plugin-opener';
  import NavIcon from '../components/NavIcon.svelte';
  import { api } from '../lib/api';
  import { t } from '../lib/i18n';
  import type {
    AppConfig,
    ChatRole,
    TtsAudioOutput,
    TtsConfig,
    TtsProvider,
    TtsStatus,
    TtsTriggerMode,
    VoiceInfo
  } from '../lib/types';

  interface Props {
    config: AppConfig;
    ttsStatus: TtsStatus;
    onSave: (next: AppConfig) => Promise<boolean>;
    onNotify: (msg: string) => void;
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
        onNotify(String(err));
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
      onNotify(String(err));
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
    tts = snap;
    return await onSave({ ...$state.snapshot(config), tts: snap });
  }

  async function testVoice(): Promise<void> {
    if (testingVoice) return;
    if (ttsStatus.muted) {
      onNotify('El TTS está silenciado — activalo arriba para escuchar la prueba');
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
      onNotify('Prueba de voz enviada');
    } catch (err) {
      finishVoiceTest();
      onNotify(String(err));
    }
  }

  function selectVoice(id: string): void {
    if (tts.provider === 'fishAudio') tts.fishVoiceId = id;
    else if (tts.provider === 'edgeNeural') tts.edgeVoiceId = id;
  }

  const activeVoiceId = $derived(
    tts.provider === 'fishAudio' ? tts.fishVoiceId : tts.edgeVoiceId
  );

  onMount(() => {
    loadVoices();
    window.addEventListener('kickflip:local-tts-done', finishVoiceTest);
  });

  onDestroy(() => {
    window.removeEventListener('kickflip:local-tts-done', finishVoiceTest);
    if (voiceSearchTimer) {
      clearTimeout(voiceSearchTimer);
      voiceSearchTimer = null;
    }
    finishVoiceTest();
  });
</script>

<section class="view">
  <div class="view-header">
    <div>
      <h1>{t('tts.title')}</h1>
      <p class="muted">{t('tts.subtitle')}</p>
    </div>
    <button type="button" class="btn btn-primary" onclick={saveTts}>Guardar TTS</button>
  </div>

  <div class="grid-two" class:is-expanded={showAdvanced}>
    <div class="panel">
      <div class="form-stack">
        <label class="switch">
          <input type="checkbox" bind:checked={tts.enabled} />
          <span>TTS habilitado</span>
        </label>

        <label class="field">
          <span class="muted">Motor de voz</span>
          <select
            class="select"
            bind:value={tts.provider as TtsProvider}
            onchange={loadVoices}
          >
            <option value="edgeNeural">{t('tts.providerEdge')}</option>
            <option value="fishAudio">{t('tts.providerFish')}</option>
            <option value="webSpeech">{t('tts.providerWebSpeech')}</option>
          </select>
        </label>

        {#if tts.provider === 'fishAudio'}
          <div class="field">
            <div class="label-between">
              <span class="muted">{t('tts.apiKeyLabel')}</span>
              <button type="button" class="subtle-link" onclick={openFishKeys}>
                <span>Conseguir API key gratis</span>
                <NavIcon name="externalLink" size={13} />
              </button>
            </div>
            <div class="inline-row">
              <input
                class="input"
                type="password"
                bind:value={tts.fishApiKey}
                placeholder="Pegá tu API key gratuita de fish.audio"
              />
              <button type="button" class="btn btn-secondary shrink-btn" onclick={validateFish}>
                {t('tts.validateKey')}
              </button>
            </div>
            {#if keyMessage}
              <span class="muted">{keyMessage}</span>
            {/if}
          </div>
        {/if}

        <label class="field">
          <span class="muted">Cuándo leer</span>
          <select class="select" bind:value={tts.triggerMode as TtsTriggerMode}>
            <option value="commandOnly">Solo comando (!tts)</option>
            <option value="allChat">Todo el chat</option>
            <option value="kicksMin">Kicks mínimos</option>
            <option value="rewardMatch">Canje de puntos</option>
          </select>
        </label>

        {#if tts.triggerMode === 'commandOnly'}
          <label class="field">
            <span class="muted">Comando</span>
            <input class="input" type="text" bind:value={tts.commandPrefix} />
          </label>
        {:else if tts.triggerMode === 'kicksMin'}
          <label class="field">
            <span class="muted">Mínimo de Kicks</span>
            <input class="input tabular" type="number" min="1" bind:value={tts.minKicks} />
          </label>
        {:else if tts.triggerMode === 'rewardMatch'}
          <label class="field">
            <span class="muted">Nombre de la recompensa</span>
            <input class="input" type="text" bind:value={tts.rewardMatch} />
          </label>
        {/if}

        <div class="two-cols">
          <label class="field">
            <span class="muted">Velocidad ({tts.speed.toFixed(1)}x)</span>
            <input type="range" min="0.6" max="1.8" step="0.1" bind:value={tts.speed} />
          </label>
          <label class="field">
            <span class="muted">Volumen ({Math.round(tts.volume * 100)}%)</span>
            <input type="range" min="0.1" max="1" step="0.05" bind:value={tts.volume} />
          </label>
        </div>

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
                  <span class="muted">Rol mínimo</span>
                  <select class="select" bind:value={tts.minRole as ChatRole}>
                    <option value="everyone">Cualquier usuario</option>
                    <option value="follower">Seguidores</option>
                    <option value="subscriber">Suscriptores</option>
                    <option value="vip">VIPs</option>
                    <option value="moderator">Moderadores</option>
                  </select>
                </label>

                <label class="field">
                  <span class="muted">Salida de audio</span>
                  <select class="select" bind:value={tts.outputTarget as TtsAudioOutput}>
                    <option value="overlayOnly">Solo Overlay OBS</option>
                    <option value="appOnly">Solo App local</option>
                    <option value="overlayAndApp">Ambos (suena doble si OBS captura el audio de la PC)</option>
                  </select>
                </label>
              </div>

              <div class="two-cols">
                <label class="switch">
                  <input type="checkbox" bind:checked={tts.readUsername} />
                  <span>Leer usuario</span>
                </label>
                <label class="switch">
                  <input type="checkbox" bind:checked={tts.antiSpam} />
                  <span>Filtro anti-spam</span>
                </label>
              </div>
            </div>
          {/if}
        </div>

        <div class="row-divider">
          <div class="inline-row">
            <input class="input" type="text" bind:value={testText} />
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
          />
        </div>
      </div>

      <ul class="voice-list">
        {#each voices as voice (voice.id)}
          <li>
            <button
              type="button"
              class="voice-item"
              class:is-selected={activeVoiceId === voice.id}
              onclick={() => selectVoice(voice.id)}
            >
              <div>
                <strong>{voice.name}</strong>
                <div class="muted">{voice.description}</div>
              </div>
              <span class="muted">{voice.languages.join(', ')}</span>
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
            onclick={() => api.skipTtsCurrent().catch((err) => onNotify(String(err)))}
          >
            {t('tts.skip')}
          </button>
          <button
            type="button"
            class="btn btn-danger"
            onclick={() => api.clearTtsQueue().catch((err) => onNotify(String(err)))}
          >
            {t('tts.clearQueue')}
          </button>
        </div>
      </div>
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
  .label-between {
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

  .voice-list {
    list-style: none;
    margin: 12px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex: 1;
    max-height: 440px;
    overflow-y: auto;
  }

  .voice-item {
    width: 100%;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background-color: var(--bg-asphalt);
    border: 1px solid var(--border-subtle);
    text-align: left;
  }

  .voice-item.is-selected {
    border-color: var(--kick-neon);
    background-color: var(--kick-neon-dim);
  }
</style>
