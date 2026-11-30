export type HealthState = 'idle' | 'checking' | 'ok' | 'error';

let serverState = $state<HealthState>('checking');
let serverLatency = $state(0);
let serverCheckedAt = $state(0);

let obsState = $state<HealthState>('idle');
let obsCheckedAt = $state(0);

/**
 * Comprueba el servidor local de widgets. Si el puerto está ocupado por otro
 * programa (o KickFlip no lo levantó), el fetch falla y lo reportamos.
 */
export async function checkOverlayServer(baseUrl: string): Promise<boolean> {
  serverState = 'checking';
  const started = performance.now();
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 1800);
  try {
    await fetch(`${baseUrl}/health`, {
      mode: 'no-cors',
      cache: 'no-store',
      signal: controller.signal
    });
    serverState = 'ok';
    serverLatency = Math.round(performance.now() - started);
    return true;
  } catch {
    serverState = 'error';
    serverLatency = 0;
    return false;
  } finally {
    clearTimeout(timeout);
    serverCheckedAt = Date.now();
  }
}

/**
 * Heurística de OBS: su WebSocket (por defecto 4455) abre aunque después pida
 * contraseña. Si no está habilitado o OBS está cerrado, no se detecta.
 */
export function probeObs(timeout = 1200): Promise<boolean> {
  obsState = 'checking';
  return new Promise((resolve) => {
    let settled = false;
    let socket: WebSocket | null = null;
    const finish = (ok: boolean): void => {
      if (settled) return;
      settled = true;
      try {
        socket?.close();
      } catch {
        // El socket ya estaba cerrado.
      }
      obsState = ok ? 'ok' : 'error';
      obsCheckedAt = Date.now();
      resolve(ok);
    };
    try {
      socket = new WebSocket('ws://127.0.0.1:4455');
      socket.onopen = () => finish(true);
      socket.onerror = () => finish(false);
      socket.onclose = () => finish(false);
      setTimeout(() => finish(false), timeout);
    } catch {
      finish(false);
    }
  });
}

export const overlayHealth = {
  get server(): HealthState {
    return serverState;
  },
  get serverLatency(): number {
    return serverLatency;
  },
  get serverCheckedAt(): number {
    return serverCheckedAt;
  },
  get obs(): HealthState {
    return obsState;
  },
  get obsCheckedAt(): number {
    return obsCheckedAt;
  }
};
