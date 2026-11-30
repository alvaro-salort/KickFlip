<script lang="ts">
  import { tick } from 'svelte';
  import NavIcon from './NavIcon.svelte';
  import type { IconName } from './NavIcon.svelte';

  interface Props {
    onClose: () => void;
    onNavigate: (page: string) => void;
  }

  let { onClose, onNavigate }: Props = $props();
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
  }

  const STEPS: Step[] = [
    {
      icon: 'home',
      title: 'Bienvenido a KickFlip',
      text: 'Tu centro de control para el chat, las alertas y OBS. Todo corre en tu PC.',
      cta: 'Empezar'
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

  function next(): void {
    if (isLast) {
      onClose();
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

    <div class="onboarding-actions">
      <button type="button" class="btn btn-ghost" onclick={onClose}>Saltar</button>
      <div class="onboarding-next">
        {#if current.link}
          <button type="button" class="btn btn-secondary" onclick={() => go(current.link!.page)}>
            {current.link.label}
          </button>
        {/if}
        <button type="button" class="btn btn-primary" onclick={next}>
          {current.cta}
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
