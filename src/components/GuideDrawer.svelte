<script lang="ts">
  import { tick } from 'svelte';
  import NavIcon from './NavIcon.svelte';
  import { GUIDE, findGuide, type GuideId } from '../lib/guide';
  import { guide } from '../lib/guide.svelte';

  interface Props {
    onNavigate: (page: string) => void;
  }

  let { onNavigate }: Props = $props();
  let query = $state('');
  let searchEl = $state<HTMLInputElement | null>(null);
  let drawerEl = $state<HTMLElement | null>(null);

  const filtered = $derived.by(() => {
    const normalize = (value: string): string =>
      value
        .toLowerCase()
        .normalize('NFD')
        .replace(/[\u0300-\u036f]/g, '')
        .trim();
    const q = normalize(query);
    if (!q) return GUIDE;
    return GUIDE.map((section) => {
      const title = normalize(section.title);
      const summary = normalize(section.summary);
      const rest = normalize(`${section.steps.join(' ')} ${section.keywords}`);
      const score = title.includes(q) ? 0 : summary.includes(q) ? 1 : rest.includes(q) ? 2 : -1;
      return { section, score };
    })
      .filter((item) => item.score >= 0)
      .sort((a, b) => a.score - b.score)
      .map((item) => item.section);
  });

  const activeSection = $derived(findGuide(guide.active));
  let lastQuery = '';

  $effect(() => {
    const q = query.trim();
    if (q === lastQuery) return;
    lastQuery = q;
    if (q && filtered.length > 0) {
      guide.setActive(filtered[0].id);
    }
  });

  $effect(() => {
    if (guide.open) {
      void tick().then(() => searchEl?.focus());
    } else {
      query = '';
    }
  });

  function close(): void {
    guide.close();
  }

  function select(id: GuideId): void {
    guide.setActive(id);
  }

  function goTo(page: string): void {
    onNavigate(page);
    close();
  }

  function handleKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape') close();
    if (event.key === 'Tab' && drawerEl) {
      const focusables = drawerEl.querySelectorAll<HTMLElement>(
        'button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])'
      );
      if (focusables.length === 0) return;
      const first = focusables[0];
      const last = focusables[focusables.length - 1];
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    }
  }
</script>

{#if guide.open}
  <div
    class="guide-backdrop"
    role="presentation"
    onclick={(event) => {
      if (event.target === event.currentTarget) close();
    }}
  >
    <div
      bind:this={drawerEl}
      class="guide-drawer"
      role="dialog"
      aria-modal="true"
      aria-labelledby="guide-title"
      tabindex="-1"
      onkeydown={handleKeydown}
    >
      <header class="guide-head">
        <div>
          <h2 id="guide-title">Guía rápida</h2>
          <p class="muted">Qué hace cada cosa y cómo dejarla andando.</p>
        </div>
        <button type="button" class="icon-btn" aria-label="Cerrar la guía" onclick={close}>
          ✕
        </button>
      </header>

      <div class="guide-search">
        <NavIcon name="search" size={16} />
        <input
          bind:this={searchEl}
          class="input"
          type="search"
          bind:value={query}
          placeholder="Buscar en la guía…"
          aria-label="Buscar en la guía"
        />
      </div>

      <div class="guide-body">
        <nav class="guide-nav" aria-label="Temas de la guía">
          {#if filtered.length === 0}
            <p class="muted guide-empty">No encontramos ese tema. Probá con “voz”, “OBS” o “alertas”.</p>
          {:else}
            {#each filtered as section (section.id)}
              <button
                type="button"
                class="guide-topic"
                class:is-active={activeSection.id === section.id}
                aria-current={activeSection.id === section.id ? 'true' : undefined}
                onclick={() => select(section.id)}
              >
                <span>{section.title}</span>
                <NavIcon name="chevronRight" size={15} />
              </button>
            {/each}
          {/if}
        </nav>

        {#if filtered.length > 0}
          <section class="guide-detail">
            <h3>{activeSection.title}</h3>
            <p class="muted">{activeSection.summary}</p>
            {#if activeSection.images?.length}
              <div class="guide-images">
                {#each activeSection.images as image (image.src)}
                  <figure>
                    <img src={image.src} alt={image.alt} loading="lazy" />
                    <figcaption>{image.caption}</figcaption>
                  </figure>
                {/each}
              </div>
            {/if}
            <ol>
              {#each activeSection.steps as step (step)}
                <li>{step}</li>
              {/each}
            </ol>
            <button type="button" class="btn btn-secondary" onclick={() => goTo(activeSection.page)}>
              Ir a esta sección
            </button>
          </section>
        {/if}
      </div>

      <footer class="guide-foot">
        <span class="muted">Atajo: Ctrl K busca ajustes. La guía se abre desde “Guía”.</span>
      </footer>
    </div>
  </div>
{/if}

<style>
  .guide-backdrop {
    position: fixed;
    inset: 0;
    z-index: 120;
    background-color: rgba(4, 8, 3, 0.6);
    display: flex;
    justify-content: flex-end;
  }

  .guide-drawer {
    width: min(460px, 100%);
    height: 100%;
    background-color: var(--bg-surface);
    border-left: 1px solid var(--border-strong);
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 18px;
    overflow: hidden;
  }

  .guide-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
  }

  .guide-head h2 {
    font-size: var(--text-heading);
  }

  .guide-head p {
    margin: 4px 0 0;
  }

  .icon-btn {
    width: 32px;
    height: 32px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border-subtle);
    background-color: var(--bg-surface-low);
    color: var(--text-secondary);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .icon-btn:hover {
    color: var(--text-primary);
    border-color: var(--border-strong);
  }

  .guide-search {
    position: relative;
    display: flex;
    align-items: center;
  }

  .guide-search > :global(svg) {
    position: absolute;
    left: 10px;
    color: var(--text-secondary);
    pointer-events: none;
  }

  .guide-search .input {
    padding-left: 32px;
  }

  .guide-body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 14px;
    overflow-y: auto;
    padding-right: 2px;
  }

  .guide-nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .guide-topic {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    text-align: left;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    font-weight: 600;
  }

  .guide-topic:hover {
    background-color: var(--bg-surface-low);
    color: var(--text-primary);
  }

  .guide-topic.is-active {
    background-color: var(--bg-elevated);
    border-color: var(--border-subtle);
    color: var(--text-primary);
  }

  .guide-empty {
    padding: 10px;
  }

  .guide-detail {
    border-top: 1px solid var(--border-subtle);
    padding-top: 14px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .guide-detail h3 {
    font-size: var(--text-body);
  }

  .guide-detail p {
    margin: 0;
  }

  .guide-detail ol {
    margin: 0;
    padding-left: 20px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .guide-detail .btn {
    align-self: flex-start;
    margin-top: 4px;
  }

  .guide-images {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 4px 0 8px;
  }

  .guide-images figure {
    margin: 0;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    overflow: hidden;
    background-color: var(--bg-asphalt);
  }

  .guide-images img {
    display: block;
    width: 100%;
    height: auto;
  }

  .guide-images figcaption {
    padding: 6px 8px;
    font-size: 0.7rem;
    line-height: 1.4;
    color: var(--text-muted);
  }

  .guide-foot {
    border-top: 1px solid var(--border-subtle);
    padding-top: 10px;
  }

  @media (max-width: 640px) {
    .guide-backdrop {
      justify-content: stretch;
    }

    .guide-drawer {
      width: 100%;
      border-left: none;
    }
  }
</style>
