/**
 * The one service worker of an origin `escouade-server --browser` serves (ESC-5, docs/REMOTE.md « L'app du téléphone en
 * PWA »): the phone's app's, `/m/sw.js`, of scope `/m/`. It keeps the app's shell for the app to open offline, and
 * nothing else: never `/`, never the API, never `/remote`.
 *
 * Any other registration of the origin is another page's (left by a server that held the port before, BC-2): the pages
 * of Escouade unregister it at their start, and the server answers its script with one that unregisters
 * (`remoteapi::page::SERVICE_WORKER_GONE`).
 */

/** Where the phone's app lives, and its service worker's scope (no wider). */
export const APP_SCOPE = '/m/';
/** Its service worker, at this path alone. */
export const APP_WORKER = '/m/sw.js';

type Registration = Pick<ServiceWorkerRegistration, 'scope' | 'active' | 'waiting' | 'installing'>;

/** Whether `r` is Escouade's own on `origin`: its scope `/m/`, and each of its scripts `/m/sw.js`. */
export function isEscouadeWorker(r: Registration, origin: string): boolean {
  if (r.scope !== origin + APP_SCOPE) return false;
  const scripts = [r.active, r.waiting, r.installing].filter((w): w is ServiceWorker => !!w).map((w) => w.scriptURL);
  return scripts.length > 0 && scripts.every((s) => s === origin + APP_WORKER);
}

/**
 * Every service worker of the origin that is not Escouade's unregistered (all of them when `keepEscouade` is false).
 * How many there were. Never throws: a browser that refuses (a private window) has none to fear.
 */
export async function dropForeignWorkers(
  workers: Pick<ServiceWorkerContainer, 'getRegistrations'> | null,
  origin: string,
  keepEscouade = true,
): Promise<number> {
  if (!workers) return 0;
  try {
    const all = await workers.getRegistrations();
    const foreign = all.filter((r) => !keepEscouade || !isEscouadeWorker(r, origin));
    await Promise.all(foreign.map((r) => r.unregister().catch(() => false)));
    if (foreign.length) console.warn(`escouade: ${foreign.length} service worker(s) of this origin unregistered: none is Escouade's`);
    return foreign.length;
  } catch {
    return 0;
  }
}
