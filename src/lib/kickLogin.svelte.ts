import { api } from './api';
import type { KickOAuthStatus } from './types';

/** Estado del login con Kick, compartido entre la barra lateral, el chat y Ajustes. */
export const kickLogin = $state({ busy: false });

let attempt = 0;

/**
 * Abre el navegador para autorizar la cuenta. Cada llamada es un intento nuevo
 * y el backend cancela el anterior, así que se puede volver a abrir si el
 * streamer cerró la pestaña.
 *
 * Devuelve `null` si otro intento más nuevo lo reemplazó (no es un error).
 */
export async function startKickLogin(): Promise<KickOAuthStatus | null> {
  const mine = ++attempt;
  kickLogin.busy = true;
  try {
    const result = await api.startKickOAuth();
    return mine === attempt ? result : null;
  } catch (err) {
    if (mine !== attempt) return null;
    throw err;
  } finally {
    if (mine === attempt) kickLogin.busy = false;
  }
}
