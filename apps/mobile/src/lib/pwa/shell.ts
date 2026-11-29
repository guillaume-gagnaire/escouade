/**
 * The shell of the PWA offline (ESC-5): Escouade's service worker, `/m/sw.js` of scope `/m/`, registered here alone.
 * Every other registration of the origin is unregistered first (BC-2: one would be another page's, which could serve
 * its own page here and sign with the browser's key); the server, for its part, answers any other script with one that
 * unregisters. What the worker keeps and never keeps: `apps/mobile/pwa/sw.js`.
 */

import { APP_SCOPE, APP_WORKER, dropForeignWorkers } from '$shared/lib/service-worker';

export type Workers = Pick<ServiceWorkerContainer, 'getRegistrations' | 'register'>;

/** The worker registered (after the others went): false when the browser has none or refuses it. */
export async function registerShell(
  workers: Workers | null = typeof navigator !== 'undefined' && navigator.serviceWorker ? navigator.serviceWorker : null,
  origin: string = typeof location === 'undefined' ? '' : location.origin,
): Promise<boolean> {
  if (!workers) return false;
  await dropForeignWorkers(workers, origin);
  try {
    await workers.register(APP_WORKER, { scope: APP_SCOPE, type: 'classic', updateViaCache: 'none' });
    return true;
  } catch (e) {
    console.warn('escouade: the shell offline is not kept', e);
    return false;
  }
}
