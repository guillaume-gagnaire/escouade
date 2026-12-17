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
    clients: {
      claim: vi.fn(async () => {}),
      // The app's windows open (ESC-6): those of a notification touched.
      windows: [] as { url: string; postMessage: ReturnType<typeof vi.fn>; focus: ReturnType<typeof vi.fn> }[],
      matchAll: vi.fn(async function (this: any) {
        return self.clients.windows;
      }),
      openWindow: vi.fn(async (_url: string) => null),
    },
    registration: { showNotification: vi.fn(async (_title: string, _options: Record<string, unknown>) => {}) },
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
  return { code, stores, fetch, event, request, self };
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

describe('the notifications of the service worker (ESC-6)', () => {
  const push = (data: unknown) => ({
    data: data === undefined ? null : { json: () => (typeof data === 'string' ? JSON.parse(data) : data) },
  });
  const notice = {
    v: 1,
    kind: 'question',
    title: 'Un agent attend ta réponse',
    body: 'Escouade · tests-e2e',
    target: { open: 'agent', projectId: 'p1', agentId: 'a_1' },
    at: 1,
  };

  it('shows what the server said may be shown, its target by ids alone', async () => {
    const sw = sandbox(BUNDLE, async (u) => new Response(u));
    await sw.event('push', push(notice));
    const [title, options] = sw.self.registration.showNotification.mock.calls[0];
    expect(title).toBe('Un agent attend ta réponse');
    expect(options).toMatchObject({
      body: 'Escouade · tests-e2e',
      icon: `${O}/m/icons/icon-192.png`,
      tag: 'agent-a_1',
      data: { target: { open: 'agent', projectId: 'p1', agentId: 'a_1' } },
    });
  });

  it('shows « Escouade » for a push it cannot read, and drops a target that is not ids', async () => {
    const sw = sandbox(BUNDLE, async (u) => new Response(u));
    await sw.event('push', push(undefined));
    await sw.event('push', {
      data: {
        json: () => {
          throw new SyntaxError('x');
        },
      },
    });
    await sw.event('push', push({ title: 'T', target: { open: 'agent', projectId: '../x', agentId: 'a' } }));
    await sw.event('push', push({ title: 'x'.repeat(500), body: 42, target: { open: 'elsewhere', url: 'https://evil.example' } }));
    const calls = sw.self.registration.showNotification.mock.calls;
    expect(calls.map((c) => c[0])).toEqual(['Escouade', 'Escouade', 'T', 'x'.repeat(120)]);
    expect(calls.map((c) => (c[1] as { data: unknown }).data)).toEqual([
      { target: null },
      { target: null },
      { target: null },
      { target: null },
    ]);
    expect((calls[3][1] as { body: string }).body).toBe('');
  });

  it('touched: opens /m/ on its agent, or focuses the app open and tells it; never another page', async () => {
    const sw = sandbox(BUNDLE, async (u) => new Response(u));
    const close = vi.fn();
    const touched = (target: unknown) => ({ notification: { close, data: { target } } });
    await sw.event('notificationclick', touched({ open: 'agent', projectId: 'p1', agentId: 'a1' }));
    expect(close).toHaveBeenCalled();
    expect(sw.self.clients.openWindow).toHaveBeenLastCalledWith(`${O}/m/#agent/p1/a1`);
    await sw.event('notificationclick', touched({ open: 'board', projectId: 'p1' }));
    expect(sw.self.clients.openWindow).toHaveBeenLastCalledWith(`${O}/m/#kanban`);
    // A target the worker does not take opens the app's page and nothing else.
    await sw.event('notificationclick', touched({ open: 'agent', projectId: 'p1', agentId: 'https://evil.example' }));
    expect(sw.self.clients.openWindow).toHaveBeenLastCalledWith(`${O}/m/`);
    // The app open (and the browser's page of / beside it): the app focused, told what to open.
    const page = { url: `${O}/`, postMessage: vi.fn(), focus: vi.fn() };
    const app = { url: `${O}/m/#inbox`, postMessage: vi.fn(), focus: vi.fn() };
    sw.self.clients.windows.push(page, app);
    sw.self.clients.openWindow.mockClear();
    await sw.event('notificationclick', touched({ open: 'agent', projectId: 'p1', agentId: 'a1' }));
    expect(sw.self.clients.openWindow).not.toHaveBeenCalled();
    expect(app.focus).toHaveBeenCalled();
    expect(app.postMessage).toHaveBeenCalledWith({ escouade: 'open', target: { open: 'agent', projectId: 'p1', agentId: 'a1' } });
    expect(page.postMessage).not.toHaveBeenCalled();
  });

  // A request to enter a team (MT-6, M7-C): « Refuser » is the only gesture; letting in is the computer's.
  const entry = `teamadmission:${'a'.repeat(32)}:${'b'.repeat(32)}`;
  const asked = { v: 1, kind: 'entry', title: 'Une demande d’entrée attend', body: 'Acme', refuse: 'Refuser', at: 1 };

  it('offers « Refuser » alone on a request to enter, and nothing on any other notice', async () => {
    const sw = sandbox(BUNDLE, async (u) => new Response(u));
    await sw.event(
      'push',
      push({ ...asked, target: { open: 'inbox', key: entry }, actions: [{ action: 'admit', title: 'Faire entrer' }] }),
    );
    await sw.event('push', push({ ...asked, target: { open: 'inbox' } }));
    await sw.event('push', push({ ...asked, target: { open: 'inbox', key: '#agent/p1/a1' } }));
    await sw.event('push', push({ ...notice, refuse: 'Refuser' }));
    const options = sw.self.registration.showNotification.mock.calls.map((c) => c[1] as Record<string, unknown>);
    expect(options[0]).toMatchObject({ tag: entry, data: { target: { open: 'inbox', key: entry } } });
    expect(options.map((o) => o.actions)).toEqual([[{ action: 'refuse', title: 'Refuser' }], undefined, undefined, undefined]);
    expect(options[2]).toMatchObject({ tag: 'entries', data: { target: { open: 'inbox' } } });
  });

  it('touched, opens « À toi » on the request; « Refuser » is said by a message, never by the address', async () => {
    const sw = sandbox(BUNDLE, async (u) => new Response(u));
    const opened = { postMessage: vi.fn() };
    sw.self.clients.openWindow.mockResolvedValue(opened as never);
    const target = { open: 'inbox', key: entry };
    const touched = (action: string) => ({ action, notification: { close: vi.fn(), data: { target } } });
    await sw.event('notificationclick', touched(''));
    expect(sw.self.clients.openWindow).toHaveBeenLastCalledWith(`${O}/m/#inbox/${entry}`);
    expect(opened.postMessage).not.toHaveBeenCalled();
    await sw.event('notificationclick', touched('refuse'));
    expect(sw.self.clients.openWindow).toHaveBeenLastCalledWith(`${O}/m/#inbox/${entry}`);
    expect(opened.postMessage).toHaveBeenCalledWith({ escouade: 'open', target, act: 'refuse' });
    // No other action exists: one made up opens the line and answers nothing.
    const app = { url: `${O}/m/`, postMessage: vi.fn(), focus: vi.fn() };
    sw.self.clients.windows.push(app);
    await sw.event('notificationclick', touched('accept'));
    expect(app.postMessage).toHaveBeenLastCalledWith({ escouade: 'open', target });
  });

  it('still keeps no answer of the API', () => {
    const { code } = sandbox(BUNDLE, async () => new Response('x'));
    const live = code.replace(/^\s*\/\/.*$/gm, '').replace(/\/\*\*.*\*\//g, '');
    expect(live).not.toContain('/remote');
    expect(live.match(/cache\.put/g)).toHaveLength(1);
  });
});
