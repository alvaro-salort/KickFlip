export type SaveState = 'idle' | 'dirty' | 'saving' | 'saved' | 'error';

/**
 * Autoguardado con debounce. Reemplaza los botones "Guardar X" por un badge
 * discreto: "Cambios sin guardar" → "Guardando…" → "Guardado".
 */
export function createAutosave(saveFn: () => Promise<boolean>, delay = 700) {
  let state = $state<SaveState>('idle');
  let timer: ReturnType<typeof setTimeout> | null = null;
  let resetTimer: ReturnType<typeof setTimeout> | null = null;

  async function run(): Promise<void> {
    if (timer) {
      clearTimeout(timer);
      timer = null;
    }
    state = 'saving';
    let ok = false;
    try {
      ok = await saveFn();
    } catch {
      ok = false;
    }
    state = ok ? 'saved' : 'error';
    if (resetTimer) clearTimeout(resetTimer);
    resetTimer = setTimeout(() => {
      if (state === 'saved' || state === 'error') state = 'idle';
    }, 2400);
  }

  function schedule(): void {
    state = 'dirty';
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => {
      void run();
    }, delay);
  }

  function flush(): Promise<void> {
    if (timer) return run();
    return Promise.resolve();
  }

  function cancel(): void {
    if (timer) {
      clearTimeout(timer);
      timer = null;
    }
    if (state === 'dirty') state = 'idle';
  }

  function markSaved(): void {
    state = 'saved';
    if (resetTimer) clearTimeout(resetTimer);
    resetTimer = setTimeout(() => {
      if (state === 'saved') state = 'idle';
    }, 2400);
  }

  return {
    get state(): SaveState {
      return state;
    },
    schedule,
    flush,
    cancel,
    markSaved
  };
}

type Saver = ReturnType<typeof createAutosave>;

/** Handler para poner una sola vez en el contenedor de la vista. */
export function bindAutosave(saver: Saver) {
  return (event: Event): void => {
    const target = event.target as HTMLElement | null;
    if (target?.closest('[data-no-save]')) return;
    saver.schedule();
  };
}
