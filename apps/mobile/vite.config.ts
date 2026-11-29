// The phone's app (MO-1, docs/MOBILE.md § 8): its page is built from apps/mobile, on the app's Svelte interface
// (src/, shared, never copied: its tokens, its icons, its texts, its transport to the core). Svelte, Vite and the fonts
// come from the repository's node_modules (`npm ci` at its root first): one copy of Svelte for both. Capacitor's own
// packages are this folder's (`npm ci` here).
//
// `--mode pwa` (ESC-5, docs/REMOTE.md « L'app du téléphone en PWA »): the same app as a PWA, under /m/, into
// `dist-web/m/` for escouade-server to embed and serve (`npm run build:web` at the root builds it after the browser's
// page): each `@tauri-apps/*` replaced by its refusing stub, as the browser's page; its manifest, its icons and its
// service worker (pwa/build.ts).
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { svelte, vitePreprocess } from '@sveltejs/vite-plugin-svelte';
import { defineConfig, type PluginOption } from 'vite';
import { noTauriInBundle, tauriStubs } from '../../vite.web.config';
import { pwaShell, SCOPE } from './pwa/build';

const root = fileURLToPath(new URL('../..', import.meta.url));
// The app's version, said in the handshake: the core takes a client of its own version alone.
const version = JSON.parse(readFileSync(new URL('../../package.json', import.meta.url), 'utf8')).version as string;

export default defineConfig(({ mode }) => {
  const pwa = mode === 'pwa';
  const plugins: PluginOption[] = [svelte({ configFile: false, preprocess: vitePreprocess() })];
  if (pwa) plugins.unshift(tauriStubs(), noTauriInBundle(), pwaShell());
  return {
    root: fileURLToPath(new URL('.', import.meta.url)),
    base: pwa ? SCOPE : '/',
    plugins,
    clearScreen: false,
    define: {
      __ESCOUADE_VERSION__: JSON.stringify(version),
      ...(pwa
        ? {
            'import.meta.env.ESCOUADE_PWA': 'true',
            'import.meta.env.ESCOUADE_WEB': 'true',
            'import.meta.env.ESCOUADE_VERSION': JSON.stringify(version),
          }
        : {}),
    },
    // The app's interface, shared: imported where it is (`$shared/lib/transport`), never copied.
    // The native side's API (MO-3, MO-4), from its sources: in a browser, its web side stands for it (`web.ts`).
    resolve: {
      alias: {
        $shared: fileURLToPath(new URL('../../src', import.meta.url)),
        '@escouade/capacitor-mobile': fileURLToPath(new URL('../mobile-plugin/src/index.ts', import.meta.url)),
        '@capacitor/core': fileURLToPath(new URL('./node_modules/@capacitor/core', import.meta.url)),
      },
    },
    server: {
      port: Number(process.env.PORT ?? 0) || 5174,
      strictPort: true,
      host: '127.0.0.1',
      fs: { allow: [root] },
    },
    preview: { port: Number(process.env.PORT ?? 0) || 4174, strictPort: true, host: '127.0.0.1' },
    build: {
      target: 'es2022',
      outDir: pwa ? fileURLToPath(new URL('../../dist-web/m', import.meta.url)) : 'dist',
      emptyOutDir: true,
      chunkSizeWarningLimit: 2000,
    },
  };
});
