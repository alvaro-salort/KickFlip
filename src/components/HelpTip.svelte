<script lang="ts">
  import { guide } from '../lib/guide.svelte';
  import type { GuideId } from '../lib/guide';

  let {
    text,
    example = '',
    label = 'Más información',
    align = 'center',
    guideId
  }: {
    text: string;
    example?: string;
    label?: string;
    align?: 'left' | 'center' | 'right';
    guideId?: GuideId;
  } = $props();

  let open = $state(false);
  let openTimer: ReturnType<typeof setTimeout> | null = null;
  let closeTimer: ReturnType<typeof setTimeout> | null = null;

  function clearOpenTimer(): void {
    if (openTimer) {
      clearTimeout(openTimer);
      openTimer = null;
    }
  }

  function clearCloseTimer(): void {
    if (closeTimer) {
      clearTimeout(closeTimer);
      closeTimer = null;
    }
  }

  function scheduleOpen(): void {
    clearCloseTimer();
    if (open) return;
    clearOpenTimer();
    openTimer = setTimeout(() => {
      open = true;
      openTimer = null;
    }, 1000);
  }

  function scheduleClose(): void {
    clearOpenTimer();
    clearCloseTimer();
    closeTimer = setTimeout(() => {
      open = false;
      closeTimer = null;
    }, 180);
  }

  function close(): void {
    clearOpenTimer();
    clearCloseTimer();
    open = false;
  }

  function toggle(): void {
    clearOpenTimer();
    clearCloseTimer();
    open = !open;
  }

  function openGuide(): void {
    if (!guideId) return;
    close();
    guide.show(guideId);
  }
</script>

<!-- El wrapper solo mantiene abierto el popover mientras el puntero está adentro; el control accesible es el botón. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<span
  class="help-tip"
  class:is-open={open}
  role="group"
  aria-label={label}
  onmouseenter={scheduleOpen}
  onmouseleave={scheduleClose}
  onfocusout={(event) => {
    if (!event.currentTarget.contains(event.relatedTarget as Node | null)) close();
  }}
  onkeydown={(event) => {
    if (event.key === 'Escape') close();
  }}
>
  <button
    type="button"
    class="help-trigger"
    aria-label={label}
    aria-expanded={open}
    onfocus={() => {
      clearOpenTimer();
      clearCloseTimer();
      open = true;
    }}
    onclick={toggle}
  >
    ?
  </button>

  {#if open}
    <span class="help-bubble" class:align-left={align === 'left'} class:align-right={align === 'right'} role="tooltip">
      <span>{text}</span>
      {#if example}<code class="mono">{example}</code>{/if}
      {#if guideId}
        <button type="button" class="help-more" onclick={openGuide}>
          Ver más en la guía →
        </button>
      {/if}
    </span>
  {/if}
</span>

<style>
  .help-tip {
    position: relative;
    display: inline-flex;
    vertical-align: middle;
    margin-left: 6px;
  }

  .help-trigger {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: 1px solid var(--border-subtle);
    background-color: var(--bg-surface-low);
    color: var(--text-secondary);
    font-size: 0.75rem;
    font-weight: 700;
    line-height: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: help;
    flex-shrink: 0;
    transition:
      color var(--dur-fast) var(--ease-state),
      border-color var(--dur-fast) var(--ease-state);
  }

  .help-trigger:hover,
  .help-trigger:focus-visible,
  .is-open .help-trigger {
    color: var(--secondary);
    border-color: var(--secondary);
  }

  .help-bubble {
    position: absolute;
    top: calc(100% + 8px);
    left: 50%;
    transform: translateX(-50%);
    z-index: 80;
    width: max-content;
    max-width: 280px;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background-color: #111b0d;
    border: 1px solid var(--border-strong);
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.5);
    color: var(--text-primary);
    font-size: var(--text-sm);
    font-weight: 400;
    line-height: 1.4;
    text-align: left;
    display: flex;
    flex-direction: column;
    gap: 6px;
    white-space: normal;
    cursor: default;
  }

  .help-bubble.align-left {
    left: 0;
    transform: none;
  }

  .help-bubble.align-right {
    left: auto;
    right: 0;
    transform: none;
  }

  .help-bubble code {
    font-size: 0.78rem;
    color: var(--secondary);
    overflow-wrap: anywhere;
  }

  .help-more {
    align-self: flex-start;
    margin-top: 2px;
    font-size: 0.75rem;
    font-weight: 700;
    color: var(--secondary);
    text-align: left;
    cursor: pointer;
  }

  .help-more:hover {
    text-decoration: underline;
  }
</style>
