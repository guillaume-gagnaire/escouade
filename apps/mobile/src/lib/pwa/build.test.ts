// The PWA's build (ESC-5): its manifest and icons, its page (the server's policy alone, the nonce's `<style>`), and its
// service worker run in a sandbox: it keeps the shell and nothing else, opens the page offline from its copy, and never
// answers for /, the API, another origin, a query or another method.

import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it, vi } from 'vitest';
import { manifest, pwaHtml, serviceWorker } from '../../../pwa/build';

const HERE = dirname(fileURLToPath(import.meta.url));
const ICONS = join(HERE, '..', '..', '..', 'pwa', 'icons') + '/';
const pngSize = (name: string) => {
  const b = readFileSync(ICONS + name);
  return [b.readUInt32BE(16), b.readUInt32BE(20)];
};

describe('the manifest and the icons', () => {
  it('is standalone under /m/, its icons drawn from the logo at their sizes, a maskable one', () => {
    const m = manifest() as { icons: { src: string; sizes: string; purpose: string }[] } & Record<string, unknown>;
    expect(m).toMatchObject({ id: '/m/', start_url: '/m/', scope: '/m/', display: 'standalone', name: 'Escouade' });
    expect(m.icons.map((i) => i.purpose)).toEqual(['any', 'any', 'maskable']);
    for (const icon of m.icons) {
      const [w, h] = pngSize(icon.src.replace('icons/', ''));
      expect(`${w}x${h}`).toBe(icon.sizes);
    }
    expect(pngSize('apple-touch-icon-180.png')).toEqual([180, 180]);
  });
});

describe('the page of the PWA', () => {
  const source = readFileSync(join(HERE, '..', '..', '..', 'index.html'), 'utf8');

  it('takes the server’s policy alone, the nonce’s style, the manifest and the icon of iOS', () => {
    expect(source).toContain('http-equiv="Content-Security-Policy"');
    const html = pwaHtml(source);
    expect(html).not.toContain('Content-Security-Policy');
    expect(html.match(/<style id="escouade-style-nonce"><\/style>/g)).toHaveLength(1);
    expect(html).toContain('<link rel="manifest" href="/m/manifest.webmanifest" />');
    expect(html).toContain('<link rel="apple-touch-icon" href="/m/icons/apple-touch-icon-180.png" />');
  });
});

/** The service worker run in a sandbox: its handlers, its caches, its network. */
function sandbox(files: Record<string, string>, network: (url: string) => Promise<Response>) {
  const code = serviceWorker(files);
  const handlers: Record<string, (e: any) => void> = {};
  const stores = new Map<string, Map<string, Response>>();
  const caches = {
    open: async (name: string) => {
      if (!stores.has(name)) stores.set(name, new Map());
      const store = stores.get(name)!;
      return {
        addAll: async (urls: string[]) => {
          for (const u of urls) store.set(u, await network(u));
        },
        put: async (u: string, r: Response) => void store.set(u, r),
      };
    },
    keys: async () => [...stores.keys()],
    delete: async (name: string) => stores.delete(name),
    match: async (u: string, o?: { cacheName?: string }) => stores.get(o?.cacheName ?? '')?.get(u),
  };
  const self = {
    location: { href: 'https://escouade.example.org/m/sw.js', origin: 'https://escouade.example.org' },
    addEventListener: (type: string, f: (e: any) => void) => (handlers[type] = f),
    skipWaiting: vi.fn(async () => {}),
    clients: { claim: vi.fn(async () => {}) },
  };
  const fetch = vi.fn((r: Request | string) => network(typeof r === 'string' ? r : r.url));
  new Function('self', 'caches', 'fetch', code)(self, caches, fetch);
  const event = async (type: string, extra: Record<string, unknown> = {}) => {
    const waits: Promise<unknown>[] = [];
    let answered = null as Promise<Response> | null;
    handlers[type]({ ...extra, waitUntil: (p: Promise<unknown>) => waits.push(p), respondWith: (p: Promise<Response>) => (answered = p) });
    await Promise.all(waits);
    const answer = answered ? await answered : null;
    await Promise.all(waits);
    return answer;
  };
  const request = (url: string, mode = 'cors', method = 'GET') => ({ request: { url, mode, method } });
  return { code, stores, fetch, event, request };
}

const BUNDLE = {
  'index.html': '<html></html>',
  'assets/index-1.js': 'app()',
  'assets/index-1.css': 'a{}',
  'assets/pdf.worker.min-2.mjs': 'pdf',
  'assets/openjpeg-3.wasm': 'wasm',
  'manifest.webmanifest': '{}',
  'icons/icon-192.png': 'png',
};
const O = 'https://escouade.example.org';

describe('the service worker of the PWA', () => {
  it('lists the shell (pdf.js aside), its version drawn from its files; nothing of the API', () => {
    const { code } = sandbox(BUNDLE, async () => new Response('x'));
    const files = JSON.parse(/const FILES = (\[.*\]);/.exec(code)![1]);
    expect(files).toEqual(['assets/index-1.css', 'assets/index-1.js', 'icons/icon-192.png', 'manifest.webmanifest']);
    // Its code (its comments aside) names nothing of the API.
    expect(code.replace(/^\s*\/\/.*$/gm, '')).not.toContain('/remote');
    expect(code).not.toContain('__ESCOUADE_SHELL');
    const other = serviceWorker({ ...BUNDLE, 'assets/index-1.js': 'app(2)' });
    expect(/const VERSION = "(\w+)"/.exec(other)![1]).not.toBe(/const VERSION = "(\w+)"/.exec(code)![1]);
  });

  it('keeps the shell at its install, opens the page from its copy offline, and answers for nothing else', async () => {
    let online = true;
    const network = async (url: string) => {
      if (!online) throw new TypeError('offline');
      return Object.assign(new Response(`net:${url}`), {});
    };
    const sw = sandbox(BUNDLE, network);
    await sw.event('install');
    const [name] = sw.stores.keys();
    expect(name).toMatch(/^escouade-shell-/);
    expect([...sw.stores.get(name)!.keys()].sort()).toEqual(
      [
        `${O}/m/`,
        `${O}/m/assets/index-1.css`,
        `${O}/m/assets/index-1.js`,
        `${O}/m/icons/icon-192.png`,
        `${O}/m/manifest.webmanifest`,
      ].sort(),
    );
    await sw.event('activate');

    // Online, the page from the network; offline, from its copy.
    const page = await sw.event('fetch', sw.request(`${O}/m/`, 'navigate'));
    expect(await page!.text()).toBe(`net:${O}/m/`);
    online = false;
    const offline = await sw.event('fetch', sw.request(`${O}/m/`, 'navigate'));
    expect(await offline!.text()).toBe(`net:${O}/m/`);
    // A file of the shell, from its copy.
    sw.fetch.mockClear();
    const script = await sw.event('fetch', sw.request(`${O}/m/assets/index-1.js`));
    expect(await script!.text()).toBe(`net:${O}/m/assets/index-1.js`);
    expect(sw.fetch).not.toHaveBeenCalled();

    // Never: the browser's page, the API, another file, a query, another origin, another method, another page.
    for (const [url, mode, method] of [
      [`${O}/`, 'navigate', 'GET'],
      [`${O}/remote`, 'cors', 'GET'],
      [`${O}/m/assets/pdf.worker.min-2.mjs`, 'cors', 'GET'],
      [`${O}/m/assets/index-1.js?v=2`, 'cors', 'GET'],
      [`https://other.example/m/assets/index-1.js`, 'cors', 'GET'],
      [`${O}/m/assets/index-1.js`, 'cors', 'POST'],
      [`${O}/m/other`, 'navigate', 'GET'],
      [`${O}/m/?x=1`, 'navigate', 'GET'],
    ]) {
      expect(await sw.event('fetch', sw.request(url, mode, method)), url).toBeNull();
    }
  });

  it('drops the shells of its other versions when it takes over', async () => {
    const sw = sandbox(BUNDLE, async (u) => new Response(u));
    sw.stores.set('escouade-shell-old', new Map());
    sw.stores.set('someone-else', new Map());
    await sw.event('install');
    await sw.event('activate');
    expect([...sw.stores.keys()].filter((k) => k.startsWith('escouade-shell-'))).toHaveLength(1);
    expect(sw.stores.has('someone-else')).toBe(true);
  });
});
