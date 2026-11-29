// No module of the window calls the core but through `transport.ts` (ESC-495): Tauri's `invoke` and `Channel` are
// imported there alone. What the window asks of the machine it is shown on (its dialogs, its window, the opener of a
// link, the events of its windows) goes through the façade `poste` (BC-2, ESC-711): its window's realization,
// `poste/window.ts`, is the only other module that imports `@tauri-apps/*`, as `docs/REMOTE.md` says it
// (« Le client navigateur, BC-2 »).

import { readdirSync, readFileSync, statSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const SRC = join(dirname(fileURLToPath(import.meta.url)), '..');

function sources(dir: string): string[] {
  const out: string[] = [];
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) {
      if (name !== 'test') out.push(...sources(path));
    } else if (/\.(ts|svelte)$/.test(name) && !/\.test\.ts$|\.test\.svelte$/.test(name)) {
      out.push(path);
    }
  }
  return out;
}

/** The imports of `@tauri-apps/…` of each module, by module (its path from `src`): static and dynamic ones. */
function tauriImports(): Record<string, string[]> {
  const found: Record<string, string[]> = {};
  for (const file of sources(SRC)) {
    const text = readFileSync(file, 'utf8');
    const modules = [...text.matchAll(/(?:from |import\()\s*'(@tauri-apps\/[^']+)'/g)].map((m) => m[1]);
    if (modules.length) found[relative(SRC, file).replaceAll('\\', '/')] = [...new Set(modules)].sort();
  }
  return found;
}

describe('the window and the core', () => {
  it('speaks to the core through transport.ts alone, and to its machine through the façade poste alone', () => {
    expect(tauriImports()).toEqual({
      // The calls of the core, on Tauri's IPC or the remote API.
      'lib/transport.ts': ['@tauri-apps/api/core'],
      // The window's own, as the façade's realization of the desktop: its dialogs (a file or a folder to pick), the
      // system's browser for a link, its window and webview (title bar, zoom, theme), the events between its windows.
      'lib/poste/window.ts': [
        '@tauri-apps/api/event',
        '@tauri-apps/api/webview',
        '@tauri-apps/api/window',
        '@tauri-apps/plugin-dialog',
        '@tauri-apps/plugin-opener',
      ],
    });
  });

  it('finds a dynamic import of Tauri as a static one', () => {
    const text = "void import('@tauri-apps/api/event').then(() => {}); import { x } from '@tauri-apps/api/window';";
    const modules = [...text.matchAll(/(?:from |import\()\s*'(@tauri-apps\/[^']+)'/g)].map((m) => m[1]);
    expect(modules).toEqual(['@tauri-apps/api/event', '@tauri-apps/api/window']);
  });
});

describe('the page has no service worker', () => {
  it('registers none: one of its origin is another page’s, and goes (browser-client.svelte.ts, BC-2)', () => {
    const found = sources(SRC).filter((file) => /serviceWorker\s*\.\s*register\s*\(/.test(readFileSync(file, 'utf8')));
    expect(found.map((f) => relative(SRC, f))).toEqual([]);
  });

  it("leaves the origin's one service worker to the phone's app, registered in one module alone (ESC-5)", () => {
    const app = join(SRC, '..', 'apps', 'mobile', 'src');
    const found = sources(app).filter((file) => /(serviceWorker|workers)\s*\.\s*register\s*\(/.test(readFileSync(file, 'utf8')));
    expect(found.map((f) => relative(app, f).replaceAll('\\', '/'))).toEqual(['lib/pwa/shell.ts']);
  });
});
