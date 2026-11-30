const STORAGE_KEY = 'kickflip.ui.simpleMode';

function read(): boolean {
  if (typeof localStorage === 'undefined') return false;
  // Arranca en modo completo para no esconder opciones existentes; se activa desde Ajustes.
  return localStorage.getItem(STORAGE_KEY) === 'true';
}

let simple = $state<boolean>(read());

export const uiMode = {
  get simple(): boolean {
    return simple;
  },
  set simple(value: boolean) {
    simple = value;
    try {
      localStorage.setItem(STORAGE_KEY, String(value));
    } catch {
      // Sin almacenamiento: se mantiene en memoria.
    }
  }
};
