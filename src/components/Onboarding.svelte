<script lang="ts">
  import { tick, untrack } from 'svelte';
  import NavIcon from './NavIcon.svelte';
  import type { IconName } from './NavIcon.svelte';
  import type { AppConfig } from '../lib/types';

  interface Props {
    config: AppConfig;
    onClose: () => void;
    onNavigate: (page: string) => void;
    onApply: (next: AppConfig) => Promise<void>;
  }

  let { config, onClose, onNavigate, onApply }: Props = $props();

  let features = $state(
    untrack(() => ({
      tts: config.tts.enabled,
      alerts: !config.overlays.alertsPaused,
      chatbot: config.chatbot.enabled,
      music: config.music.requestsEnabled || config.music.smtcEnabled
    }))
  );
  let applying = $state(false);
  let applyError = $state('');
  let step = $state(0);
  let cardEl = $state<HTMLDivElement | null>(null);

  $effect(() => {
    void tick().then(() => cardEl?.focus());
  });

  interface Step {
    icon: IconName;
    title: string;
    text: string;
    cta: string;
    link?: { label: string; page: string };
    features?: boolean;
  }

  const STEPS: Step[] = [
    {
      icon: 'home',
      title: 'Bienvenido a KickFlip',
      text: 'Tu centro de control para el chat, las alertas y OBS. Todo corre en tu PC.',
      cta: 'Empezar'
    },
    {
      icon: 'layers',
      title: 'Elegí qué usar',
      text: 'Activá solo lo que necesitás ahora. Todo se puede cambiar después desde el menú.',
      cta: 'Siguiente',
      features: true
    },
    {
      icon: 'shield',
      title: 'Conectá tu canal',
      text: 'Escribí tu usuario de Kick en la barra de la izquierda y tocá Conectar. Para moderar o responder, autorizá tu cuenta desde Ajustes.',
      cta: 'Siguiente',
      link: { label: 'Ir a Ajustes', page: 'settings' }
    },
    {
      icon: 'layers',
      title: 'Probá y mostralo en OBS',
      text: 'Desde Inicio podés probar una alerta. Cuando esté lista, copiá el link del chat y pegalo en OBS como fuente de Navegador.',
      cta: 'Listo',
      link: { label: 'Ver widgets', page: 'overlays' }
    }
  ];

  const current = $derived(STEPS[step]);
  const isLast = $derived(step === STEPS.length - 1);

  async function applyFeatures(): Promise<void> {
    const next = structuredClone($state.snapshot(config));
    next.tts.enabled = features.tts;
    next.overlays.alertsPaused = !features.alerts;
    next.chatbot.enabled = features.chatbot;
    next.music.requestsEnabled = features.music;
    next.music.smtcEnabled = features.music;
    await onApply(next);
  }

  async function next(): Promise<void> {
    if (isLast) {
      if (applying) return;
      applying = true;
      applyError = '';
      try {
        await applyFeatures();
        onClose();
      } catch (err) {
        applyError = String(err);
        applying = false;
      }
      return;
    }
    step += 1;
  }

  function go(page: string): void {
    onNavigate(page);
    onClose();
  }
</script>

<div
  class="onboarding-backdrop"
  role="presentation"
  onclick={(event) => {
    if (event.target === event.currentTarget) onClose();
  }}
>
  <div
    bind:this={cardEl}
    class="onboarding-card"
    role="dialog"
    aria-modal="true"
    aria-labelledby="onboarding-title"
    tabindex="-1"
    onkeydown={(event) => {
      if (event.key === 'Escape') onClose();
    }}
  >
    <div class="onboarding-progress" aria-hidden="true">
      {#each STEPS as _, index (index)}
        <span class:is-active={index === step} class:is-done={index < step}></span>
      {/each}
    </div>

    <div class="onboarding-icon">
      <NavIcon name={current.icon} size={26} />
    </div>

    <h2 id="onboarding-title">{current.title}</h2>
    <p class="muted">{current.text}</p>

    {#if current.features}
      <div class="feature-list">
        <label class="feature-row">
          <input type="checkbox" bind:checked={features.tts} />
          <span>
            <strong>Voz TTS</strong>
            <small>El chat y las alertas se leen en voz alta.</small>
          </span>
        </label>
        <label class="feature-row">
          <input type="checkbox" bind:checked={features.alerts} />
          <span>
            <strong>Alertas</strong>
            <small>Follows, subs, Kicks y canjes aparecen en pantalla.</small>
          </span>
        </label>
        <label class="feature-row">
          <input type="checkbox" bind:checked={features.chatbot} />
          <span>
            <strong>Chatbot</strong>
            <small>Comandos y anuncios automáticos en el chat.</small>
          </span>
        </label>
        <label class="feature-row">
          <input type="checkbox" bind:checked={features.music} />
          <span>
            <strong>Música</strong>
            <small>Detección de lo que suena y pedidos con !sr.</small>
          </span>
        </label>
      </div>
    {/if}

    {#if applyError}
      <p class="apply-error">No se pudo guardar: {applyError}</p>
    {/if}

    <div class="onboarding-actions">
      <button type="button" class="btn btn-ghost" onclick={onClose}>Saltar</button>
      <div class="onboarding-next">
        {#if current.link}
          <button type="button" class="btn btn-secondary" onclick={() => go(current.link!.page)}>
            {current.link.label}
          </button>
        {/if}
        <button type="button" class="btn btn-primary" disabled={applying} onclick={() => void next()}>
          {applying ? 'Guardando…' : current.cta}
        </button>
      </div>
    </div>
  </div>
</div>

<style>
  .onboarding-backdrop {
    position: fixed;
    inset: 0;
    z-index: 130;
    background-color: rgba(4, 8, 3, 0.72);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
  }

  .onboarding-card {
    width: min(520px, 100%);
    background-color: var(--bg-surface);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-lg);
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .onboarding-progress {
    display: flex;
    gap: 6px;
    margin-bottom: 6px;
  }

  .onboarding-progress span {
    width: 22px;
    height: 4px;
    border-radius: 999px;
    background-color: var(--bg-elevated);
  }

  .onboarding-progress span.is-active {
    background-color: var(--secondary-container);
  }

  .onboarding-progress span.is-done {
    background-color: var(--accent-success);
  }

  .onboarding-icon {
    width: 48px;
    height: 48px;
    border-radius: var(--radius-md);
    background-color: var(--bg-elevated);
    color: var(--text-secondary);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .onboarding-card h2 {
    font-size: 1.5rem;
  }

  .onboarding-card p {
    margin: 0;
    max-width: 44ch;
    line-height: 1.5;
  }

  .feature-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 6px 0;
  }

  .feature-row {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 9px 11px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background-color: var(--bg-asphalt);
    cursor: pointer;
  }

  .feature-row input {
    margin-top: 2px;
  }

  .feature-row span {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .feature-row strong {
    font-size: var(--text-sm);
  }

  .feature-row small {
    color: var(--text-muted);
    font-size: 0.72rem;
    line-height: 1.4;
  }

  .apply-error {
    color: var(--accent-danger, #ff6b6b);
    font-size: 0.75rem;
  }

  .onboarding-actions {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-top: 10px;
    flex-wrap: wrap;
  }

  .onboarding-next {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-left: auto;
  }
</style>
