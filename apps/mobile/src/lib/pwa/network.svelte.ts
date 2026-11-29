/**
 * Whether the phone has a network (ESC-5): offline, the PWA opens on its shell and says « Hors ligne », with the last
 * state it knew (M13, `kept.ts`), read only.
 */

export const network = $state<{ online: boolean }>({ online: typeof navigator === 'undefined' ? true : navigator.onLine !== false });

/** Follows the browser's `online` and `offline`. */
export function watchNetwork(win: Pick<Window, 'addEventListener'> = window): void {
  win.addEventListener('online', () => (network.online = true));
  win.addEventListener('offline', () => (network.online = false));
}
