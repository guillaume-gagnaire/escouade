// The build of the phone's app as a PWA (ESC-5, docs/REMOTE.md « L'app du téléphone en PWA »): `vite build --mode pwa`
// in apps/mobile (`npm run build:web` at the root does it after the browser's page), into `dist-web/m/`, which
// escouade-server embeds and serves at /m/.
//
// - Its page: the policy of apps/mobile/index.html taken off (the server gives its own, by its headers, as for the
//   browser's page), the `<style>` of the nonce put in (the server refuses a page without it), the manifest, the icons
//   and the colours of the system's bars named.
// - Its files: the manifest (`manifest.webmanifest`), the icons drawn from the logo (`pwa/icons/`, by
//   `node apps/mobile/scripts/icons.mjs --pwa`), and the service worker (`pwa/sw.js`) with the list of the shell's files
//   and their version (a hash of their names and bytes): a new build is a new worker.

import { createHash } from 'node:crypto';
import { readFileSync, readdirSync } from 'node:fs';
import { dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Plugin } from 'vite';

const HERE = dirname(fileURLToPath(import.meta.url));
/** The app's dark panel (src/app.css, `--panel`): the colour of the bars and of the launch. */
export const PANEL = '#0e0f11';
export const SCOPE = '/m/';

/** The manifest of the PWA. */
export function manifest(): Record<string, unknown> {
  return {
    id: SCOPE,
    name: 'Escouade',
    short_name: 'Escouade',
    description: 'Tes agents de code, depuis ton téléphone, sur ton serveur.',
    lang: 'fr',
    start_url: SCOPE,
    scope: SCOPE,
    display: 'standalone',
    orientation: 'portrait',
    background_color: PANEL,
    theme_color: PANEL,
    icons: [
      { src: 'icons/icon-192.png', sizes: '192x192', type: 'image/png', purpose: 'any' },
      { src: 'icons/icon-512.png', sizes: '512x512', type: 'image/png', purpose: 'any' },
      { src: 'icons/maskable-512.png', sizes: '512x512', type: 'image/png', purpose: 'maskable' },
    ],
  };
}

/** apps/mobile/index.html as the PWA serves it. */
export function pwaHtml(html: string): string {
  const head = [
    '<style id="escouade-style-nonce"></style>',
    `<link rel="manifest" href="${SCOPE}manifest.webmanifest" />`,
    `<meta name="theme-color" content="${PANEL}" />`,
    `<link rel="icon" type="image/png" href="${SCOPE}icons/icon-192.png" />`,
    `<link rel="apple-touch-icon" href="${SCOPE}icons/apple-touch-icon-180.png" />`,
    '<meta name="mobile-web-app-capable" content="yes" />',
    '<meta name="apple-mobile-web-app-capable" content="yes" />',
    '<meta name="apple-mobile-web-app-status-bar-style" content="black-translucent" />',
    '<meta name="apple-mobile-web-app-title" content="Escouade" />',
  ].join('\n    ');
  const out = html.replace(/\s*<meta\s+http-equiv="Content-Security-Policy"[^>]*>/i, '').replace('</head>', `    ${head}\n  </head>`);
  if (out.includes('http-equiv="Content-Security-Policy"')) throw new Error('index.html: its policy was not taken off');
  return out;
}

/** The service worker, with the shell's files (relative to /m/) and their version. */
export function serviceWorker(files: Record<string, string | Uint8Array>): string {
  const names = Object.keys(files)
    // pdf.js (its worker, its WebAssembly) is left out: a PDF is read from the server, never offline.
    .filter((n) => n !== 'index.html' && n !== 'sw.js' && !n.endsWith('.map') && !/\.wasm$|pdf\.worker/.test(n))
    .sort();
  const hash = createHash('sha256');
  for (const n of [...names, 'index.html'].filter((n) => n in files)) {
    hash.update(n);
    hash.update(files[n]);
  }
  const version = hash.digest('hex').slice(0, 16);
  return readFileSync(`${HERE}/sw.js`, 'utf8')
    .replace("'__ESCOUADE_SHELL_VERSION__'", JSON.stringify(version))
    .replace('__ESCOUADE_SHELL_FILES__', JSON.stringify(names));
}

/** The plugin of the PWA's build. */
export function pwaShell(): Plugin {
  return {
    name: 'escouade-pwa-shell',
    apply: 'build',
    enforce: 'post',
    transformIndexHtml: { order: 'pre', handler: (html) => pwaHtml(html) },
    generateBundle(_options, bundle) {
      this.emitFile({ type: 'asset', fileName: 'manifest.webmanifest', source: JSON.stringify(manifest(), null, 2) });
      for (const name of readdirSync(`${HERE}/icons`)) {
        this.emitFile({ type: 'asset', fileName: `icons/${name}`, source: readFileSync(`${HERE}/icons/${name}`) });
      }
      const files: Record<string, string | Uint8Array> = {};
      for (const [name, out] of Object.entries(bundle)) files[name] = out.type === 'chunk' ? out.code : out.source;
      files['manifest.webmanifest'] = JSON.stringify(manifest(), null, 2);
      for (const name of readdirSync(`${HERE}/icons`)) files[`icons/${name}`] = readFileSync(`${HERE}/icons/${name}`);
      this.emitFile({ type: 'asset', fileName: 'sw.js', source: serviceWorker(files) });
    },
  };
}
