<script lang="ts">
  let {
    previewState,
    onRetry
  }: { previewState: 'idle' | 'checking' | 'ok' | 'error'; onRetry: () => void } = $props();
</script>

{#if previewState === 'checking' || previewState === 'idle'}
  <div class="preview-state">
    <span class="spinner" aria-hidden="true"></span>
    <span class="muted">Cargando vista previa…</span>
  </div>
{:else}
  <div class="preview-state is-error">
    <strong>No se pudo cargar la vista previa</strong>
    <span class="muted">Se activa cuando KickFlip está sirviendo los widgets.</span>
    <button type="button" class="btn btn-secondary btn-sm" onclick={onRetry}>Reintentar</button>
  </div>
{/if}

<style>
  .preview-state {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 16px;
    text-align: center;
    background-color: #0b110a;
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius-sm);
    z-index: 2;
  }

  .preview-state.is-error strong {
    font-size: var(--text-body);
  }

  .spinner {
    width: 18px;
    height: 18px;
    border-radius: 50%;
    border: 2px solid var(--border-strong);
    border-top-color: var(--kick-neon);
    animation: spin 0.8s linear infinite;
  }

  .btn-sm {
    padding: 6px 10px;
    font-size: var(--text-sm);
    margin-top: 4px;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
