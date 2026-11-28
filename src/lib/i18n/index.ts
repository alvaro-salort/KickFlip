import { es } from './es';

export type Locale = 'es';

const dictionaries = { es };

let activeLocale: Locale = 'es';

export function setLocale(locale: Locale): void {
  activeLocale = locale;
}

export function getLocale(): Locale {
  return activeLocale;
}

/**
 * Resolves a dot-separated translation key with optional `{name}` interpolation.
 */
export function t(path: string, params?: Record<string, string | number>): string {
  const parts = path.split('.');
  let current: unknown = dictionaries[activeLocale];

  for (const part of parts) {
    if (current && typeof current === 'object' && part in current) {
      current = (current as Record<string, unknown>)[part];
    } else {
      return path;
    }
  }

  if (typeof current !== 'string') {
    return path;
  }

  if (!params) {
    return current;
  }

  return current.replace(/\{(\w+)\}/g, (_, key: string) =>
    key in params ? String(params[key]) : `{${key}}`
  );
}
