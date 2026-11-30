const STORAGE_KEY = 'kickflip.checklist.v1';

export type ChecklistKey = 'alertTested' | 'voiceChosen' | 'obsCopied';

type Flags = Partial<Record<ChecklistKey, boolean>>;

function read(): Flags {
  if (typeof localStorage === 'undefined') return {};
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as Flags;
    return parsed && typeof parsed === 'object' ? parsed : {};
  } catch {
    return {};
  }
}

let flags = $state<Flags>(read());

export const checklist = {
  get flags(): Flags {
    return flags;
  },
  mark(key: ChecklistKey): void {
    if (flags[key]) return;
    flags = { ...flags, [key]: true };
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(flags));
    } catch {
      // Sin almacenamiento: la marca vive solo en memoria.
    }
  }
};
