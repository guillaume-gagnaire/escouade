// The poste of Escouade's window (BC-2, ESC-711): what the desktop does by Tauri, as it did before the façade. The one
// module, with `transport.ts` (the core's IPC), that imports `@tauri-apps/*` (`transport-only.test.ts`).

import { emit as tauriEmit, listen as tauriListen } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { open, save } from '@tauri-apps/plugin-dialog';
import { openUrl } from '@tauri-apps/plugin-opener';
import type { PickOptions, Poste, PosteWindow, SaveOptions } from './index';

const theWindow: PosteWindow = {
  isMaximized: () => getCurrentWindow().isMaximized(),
  onResized: (f) => getCurrentWindow().onResized(() => f()),
  minimize: () => getCurrentWindow().minimize(),
  toggleMaximize: () => getCurrentWindow().toggleMaximize(),
  close: () => getCurrentWindow().close(),
  hide: () => getCurrentWindow().hide(),
  setTheme: (theme) => getCurrentWindow().setTheme(theme),
  innerSize: async () => {
    const w = getCurrentWindow();
    const [size, scale] = await Promise.all([w.innerSize(), w.scaleFactor()]);
    return { width: size.width / scale, height: size.height / scale };
  },
  setZoom: (factor) => getCurrentWebview().setZoom(factor),
};

export const windowPoste: Poste = {
  kind: 'window',
  hasWindow: true,
  async pick(options: PickOptions) {
    const got = await open({ ...options, multiple: false });
    return typeof got === 'string' ? got : null;
  },
  async pickSave(options: SaveOptions) {
    const got = await save(options);
    return typeof got === 'string' ? got : null;
  },
  openUrl: (url) => openUrl(url),
  window: () => theWindow,
  async listen<T>(name: string, f: (payload: T) => void) {
    return tauriListen<T>(name, (e) => f(e.payload));
  },
};

/** The desktop's event `name` sent to its windows (`emit`). */
export function emitToWindows(name: string, payload?: unknown): Promise<void> {
  return tauriEmit(name, payload);
}
