export type HealthState = 'idle' | 'checking' | 'ok' | 'error';

let serverState = $state<HealthState>('checking');
let serverLatency = $state(0);
let serverCheckedAt = $state(0);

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

export const overlayHealth = {
  get server(): HealthState {
    return serverState;
  },
  get serverLatency(): number {
    return serverLatency;
  },
  get serverCheckedAt(): number {
    return serverCheckedAt;
  }
};
