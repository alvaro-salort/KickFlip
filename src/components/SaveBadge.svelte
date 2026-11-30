<script lang="ts">
  import type { SaveState } from '../lib/autosave.svelte';

  let { state }: { state: SaveState } = $props();
</script>

{#if state !== 'idle'}
  <span
    class="save-badge"
    class:is-dirty={state === 'dirty'}
    class:is-ok={state === 'saved'}
    class:is-err={state === 'error'}
    role="status"
    aria-live="polite"
  >
    {#if state === 'dirty'}
      Cambios sin guardar
    {:else if state === 'saving'}
      Guardando…
    {:else if state === 'saved'}
      Guardado
    {:else}
      No se pudo guardar
    {/if}
  </span>
{/if}

<style>
  .save-badge {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border-radius: var(--radius-pill);
    font-size: var(--text-sm);
    font-weight: 600;
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
    background-color: var(--bg-surface-low);
    white-space: nowrap;
  }

  .save-badge.is-dirty {
    border-color: var(--accent-warn);
    color: var(--accent-warn);
    background-color: var(--accent-warn-dim);
  }

  .save-badge.is-ok {
    border-color: var(--border-subtle);
    color: var(--text-secondary);
    background-color: var(--bg-surface-low);
  }

  .save-badge.is-ok::before {
    content: '';
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background-color: var(--accent-success);
  }

  .save-badge.is-err {
    border-color: rgba(255, 180, 171, 0.4);
    color: var(--accent-danger);
    background-color: var(--accent-danger-dim);
  }
</style>
