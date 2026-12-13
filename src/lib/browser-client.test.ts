// The page escouade-server serves, as a client (BC-2, ESC-711): put on RemoteTransport by the server's mark, it pairs
// by its key (no token, ever), proves itself by the challenge, resumes, reloads once for another version and never in a
// loop, comes back to the pairing when its device is revoked, and forgets the server by a proof made for it.

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Socket } from './transport';
import { MIN_SERVER_PROTOCOL, PROTOCOL } from './protocol';

/** A socket of the test: what the page sent, and what the server answers. */
class FakeSocket implements Socket {
  binaryType = 'blob';
  onopen: (() => void) | null = null;
  onmessage: ((e: { data: unknown }) => void) | null = null;
  onclose: ((e: { code: number; reason: string }) => void) | null = null;
  onerror: (() => void) | null = null;
  sent: string[] = [];
  closed = false;
  constructor(public url: string) {}
  send(data: string | ArrayBuffer | Uint8Array) {
    if (typeof data === 'string') this.sent.push(data);
  }
  close(code = 1000, reason = '') {
    if (this.closed) return;
    this.closed = true;
    this.onclose?.({ code, reason });
  }
  json(m: unknown) {
    this.onmessage?.({ data: JSON.stringify(m) });
  }
  texts(): Record<string, any>[] {
    return this.sent.map((m) => JSON.parse(m));
  }
}

const ORIGIN = 'http://127.0.0.1:8765';
const until = async (f: () => boolean) => {
  for (let i = 0; i < 200 && !f(); i++) await new Promise((r) => setTimeout(r, 5));
  expect(f()).toBe(true);
};

/** The modules of the page fresh, as the served page loads them: its mark in the document first. */
async function servedModules() {
  vi.resetModules();
  document.head.querySelectorAll('meta[name="escouade-served"]').forEach((m) => m.remove());
  const mark = document.createElement('meta');
  mark.name = 'escouade-served';
  mark.content = 'escouade-server';
  document.head.append(mark);
  const i18n = await import('./i18n');
  i18n.setLang('fr');
  const client = await import('./browser-client.svelte');
  const transport = await import('./transport');
  const identity = await import('./poste/identity');
  const { connection } = await import('./connection.svelte');
  const sockets: FakeSocket[] = [];
  const store = identity.memoryStore();
  const session = new Map<string, string>();
  const reload = vi.fn();
  /** The service workers of the origin, as a test leaves them (none by default), and what happened to them. */
  const workers = { registered: [] as { unregister: ReturnType<typeof vi.fn> }[], asked: [] as string[] };
  client.setBrowserDeps({
    store,
    open: (url) => {
      const s = new FakeSocket(url);
      sockets.push(s);
      return s;
    },
    origin: ORIGIN,
    url: 'ws://127.0.0.1:8765/remote',
    version: '2.3.0',
    reload,
    session: { getItem: (k) => session.get(k) ?? null, setItem: (k, v) => void session.set(k, v) },
    supported: true,
    workers: {
      getRegistrations: async () => {
        workers.asked.push('getRegistrations');
        return workers.registered as unknown as ServiceWorkerRegistration[];
      },
    },
  });
  const realGet = store.get;
  store.get = async () => {
    workers.asked.push('store.get');
    return realGet();
  };
  return { client, transport, identity, connection, sockets, store, session, reload, workers };
}

/** Verifies `signature` of `message` by the public key `spki` (base64), as the core does. */
async function verified(spki: string, message: string, signature: string): Promise<boolean> {
  const b = (s: string) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));
  const key = await crypto.subtle.importKey('spki', b(spki), { name: 'ECDSA', namedCurve: 'P-256' }, false, ['verify']);
  return crypto.subtle.verify({ name: 'ECDSA', hash: 'SHA-256' }, key, b(signature), new TextEncoder().encode(message));
}

describe('the browser’s page as a client', () => {
  let m: Awaited<ReturnType<typeof servedModules>>;

  beforeEach(async () => {
    m = await servedModules();
  });
  afterEach(() => {
    for (const s of m.sockets) s.onclose = null;
    m.transport.remoteTransport()?.close();
    document.head.querySelectorAll('meta[name="escouade-served"]').forEach((x) => x.remove());
  });

  it('is put on the page’s WebSocket by the server’s mark, and waits for its pairing', async () => {
    expect(m.transport.served).toBe(true);
    expect(m.transport.pageSocketUrl({ protocol: 'http:', host: '127.0.0.1:8765' })).toBe('ws://127.0.0.1:8765/remote');
    expect(m.transport.pageSocketUrl({ protocol: 'https:', host: 'escouade.example.org' })).toBe('wss://escouade.example.org/remote');
    // The desktop's commands are refused here, and said.
    await expect(m.transport.local('servers_list')).rejects.toMatchObject({ what: 'desk' });
    await m.client.startBrowserClient();
    expect(m.client.browserClient.screen).toBe('pairing');
    expect(m.sockets).toEqual([]);
  });

  it('pairs by its public key, keeps its key and never a token, then proves itself, resumes and calls', async () => {
    await m.client.startBrowserClient();
    const call = m.transport.invoke<number>('closed_projects');
    const pairing = m.client.pairBrowser('abcd-efgh', 'Tablette');
    await until(() => m.sockets.length === 1);
    const pairSocket = m.sockets[0];
    pairSocket.onopen?.();
    const [pair] = pairSocket.texts();
    expect(pair).toMatchObject({ t: 'pair', code: 'ABCD-EFGH', name: 'Tablette' });
    expect(typeof pair.publicKey).toBe('string');
    expect(pair).not.toHaveProperty('token');
    pairSocket.json({ t: 'paired', device: { id: 'dev-1', name: 'Tablette' }, token: '' });
    await expect(pairing).resolves.toBe(true);
    // The key kept as a CryptoKey that cannot be read; nothing in the page's storages.
    const kept = await m.store.get();
    expect(kept?.device).toBe('dev-1');
    expect(kept?.keys.privateKey.extractable).toBe(false);
    expect(localStorage.length).toBe(0);
    expect(document.cookie).toBe('');
    expect(m.client.browserClient.screen).toBe('none');
    // Its connection: `prove`, the challenge signed for this origin, then the calls that waited.
    await until(() => m.sockets.length === 2);
    const ws = m.sockets[1];
    expect(ws.url).toBe('ws://127.0.0.1:8765/remote');
    ws.onopen?.();
    // With the protocol it speaks (ESC-834).
    expect(ws.texts()[0]).toEqual({ t: 'prove', version: '2.3.0', device: 'dev-1', protocol: PROTOCOL, minProtocol: MIN_SERVER_PROTOCOL });
    ws.json({ t: 'challenge', challenge: 'Q0hBTExFTkdF' });
    await until(() => ws.texts().length === 2);
    const proof = ws.texts()[1];
    expect(proof.t).toBe('proof');
    expect(proof.challenge).toBe('Q0hBTExFTkdF');
    const message = m.identity.proofMessage('connect', 'Q0hBTExFTkdF', ORIGIN, 'dev-1', '2.3.0');
    expect(await verified(pair.publicKey, message, proof.signature)).toBe(true);
    expect(JSON.stringify(ws.texts())).not.toMatch(/token/);
    ws.json({ t: 'welcome', session: 's1', desk: [], device: 'Tablette' });
    await until(() => ws.texts().some((x) => x.t === 'call'));
    const sent = ws.texts().find((x) => x.t === 'call')!;
    expect(sent.cmd).toBe('closed_projects');
    ws.json({ t: 'reply', id: sent.id, ok: 3 });
    await expect(call).resolves.toBe(3);
    expect(m.connection.state).toBe('open');
  });

  it('says why a code is refused, in its words, and keeps no key of a refused pairing', async () => {
    for (const [reason, words] of [
      ['none', 'Aucun code'],
      ['expired', 'expiré'],
      ['wrong', 'pas le bon'],
      ['wait', 'attends une minute'],
    ]) {
      const before = m.sockets.length;
      const pairing = m.client.pairBrowser('ABCD-EFGH', 'Tablette');
      await until(() => m.sockets.length === before + 1);
      m.sockets.at(-1)!.onopen?.();
      m.sockets.at(-1)!.json({ t: 'refused', code: 'pairing', error: 'refusé', reason });
      await expect(pairing).resolves.toBe(false);
      expect(m.client.browserClient.error).toContain(words);
      expect(await m.store.get()).toBeNull();
    }
  });

  it('comes back to the pairing when its device is revoked, the key erased and the revocation said', async () => {
    const { keys } = await m.identity.newKeys();
    await m.store.put({ device: 'dev-1', name: 'Tablette', keys, origin: ORIGIN, at: 1 });
    await m.client.startBrowserClient();
    const ws = m.sockets[0];
    ws.onopen?.();
    ws.json({ t: 'refused', code: 'token', error: 'révoqué', revoked: { device: 'Tablette', at: 1_700_000_000_000, by: 'Portable' } });
    ws.close(1008, 'token');
    await until(() => m.client.browserClient.screen === 'pairing');
    expect(m.client.browserClient.revoked).toMatchObject({ device: 'Tablette', by: 'Portable' });
    await until(() => m.store.kept === null);
    // Paired again: the page is read again from its server (its state was another device's).
    const pairing = m.client.pairBrowser('ABCD-EFGH', 'Tablette');
    await until(() => m.sockets.length === 2);
    m.sockets[1].onopen?.();
    m.sockets[1].json({ t: 'paired', device: { id: 'dev-2', name: 'Tablette' }, token: '' });
    await expect(pairing).resolves.toBe(true);
    expect(m.reload).toHaveBeenCalledTimes(1);
  });

  it('reloads once for another version of the server, never in a loop', async () => {
    const { keys } = await m.identity.newKeys();
    await m.store.put({ device: 'dev-1', name: 'Tablette', keys, origin: ORIGIN, at: 1 });
    await m.client.startBrowserClient();
    const refuse = (server: string) => {
      const ws = m.sockets.at(-1)!;
      ws.onopen?.();
      ws.json({ t: 'refused', code: 'version', error: 'versions', serverVersion: server, update: 'client' });
      ws.close(1008, 'version');
    };
    refuse('2.3.1');
    expect(m.reload).toHaveBeenCalledTimes(1);
    expect(m.session.get('escouade-reloaded-for-server')).toBe('2.3.1');
    // The page loaded again, and still another version: no second reload, it says so.
    m.client.onRefused({ code: 'version', error: '', serverVersion: '2.3.1', clientVersion: '2.3.0' });
    expect(m.reload).toHaveBeenCalledTimes(1);
    expect(m.client.browserClient.screen).toBe('version');
    expect(m.client.browserClient.versions).toEqual({ server: '2.3.1', client: '2.3.0' });
    // The server updated once more: once more, for that version.
    m.client.onRefused({ code: 'version', error: '', serverVersion: '2.3.2', clientVersion: '2.3.0' });
    expect(m.reload).toHaveBeenCalledTimes(2);
  });

  it('forgets the server: the device revoked by a proof made to forget, then its key erased', async () => {
    const { keys, publicKey } = await m.identity.newKeys();
    await m.store.put({ device: 'dev-1', name: 'Tablette', keys, origin: ORIGIN, at: 1 });
    const forgetting = m.client.forgetServer();
    await until(() => m.sockets.length === 1);
    const ws = m.sockets[0];
    ws.onopen?.();
    expect(ws.texts()[0]).toEqual({ t: 'prove', version: '2.3.0', device: 'dev-1', forget: true });
    ws.json({ t: 'challenge', challenge: 'Rk9SR0VU' });
    await until(() => ws.texts().length === 2);
    const proof = ws.texts()[1];
    const message = m.identity.proofMessage('forget', 'Rk9SR0VU', ORIGIN, 'dev-1', '2.3.0');
    expect(await verified(publicKey, message, proof.signature)).toBe(true);
    ws.json({ t: 'unpaired' });
    await expect(forgetting).resolves.toBe(true);
    expect(await m.store.get()).toBeNull();
    expect(m.client.browserClient.screen).toBe('pairing');
    expect(m.client.browserClient.notice).toContain('oublié');
  });

  it('erases the key even when the server cannot revoke it, and says how to', async () => {
    const { keys } = await m.identity.newKeys();
    await m.store.put({ device: 'dev-1', name: 'Tablette', keys, origin: ORIGIN, at: 1 });
    const forgetting = m.client.forgetServer();
    await until(() => m.sockets.length === 1);
    m.sockets[0].close(1006, 'cut');
    await expect(forgetting).resolves.toBe(false);
    expect(await m.store.get()).toBeNull();
    expect(m.client.browserClient.notice).toContain('Réglages › Appareils › « Retirer »');
    expect(m.client.browserClient.notice).not.toContain('escouade-server');
  });

  it('unregisters every service worker of its origin first, before it reads its key', async () => {
    const one = { unregister: vi.fn(async () => true) };
    const two = { unregister: vi.fn(async () => true) };
    m.workers.registered.push(one, two);
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    await m.client.startBrowserClient();
    expect(one.unregister).toHaveBeenCalledTimes(1);
    expect(two.unregister).toHaveBeenCalledTimes(1);
    expect(m.workers.asked).toEqual(['getRegistrations', 'store.get']);
    expect(warn).toHaveBeenCalled();
    // None, or a browser that refuses to say: nothing to do, the page starts all the same.
    m.workers.registered.length = 0;
    await expect(m.client.dropServiceWorkers()).resolves.toBe(0);
  });

  it("keeps Escouade's own service worker (the phone's app's, /m/sw.js of scope /m/), and drops one that only looks like it", async () => {
    const worker = (url: string) => ({ scriptURL: url }) as ServiceWorker;
    const ours = {
      scope: `${ORIGIN}/m/`,
      active: worker(`${ORIGIN}/m/sw.js`),
      waiting: null,
      installing: null,
      unregister: vi.fn(async () => true),
    };
    const wider = {
      scope: `${ORIGIN}/`,
      active: worker(`${ORIGIN}/m/sw.js`),
      waiting: null,
      installing: null,
      unregister: vi.fn(async () => true),
    };
    const other = {
      scope: `${ORIGIN}/m/`,
      active: worker(`${ORIGIN}/m/sw.js`),
      waiting: worker(`${ORIGIN}/evil.js`),
      installing: null,
      unregister: vi.fn(async () => true),
    };
    m.workers.registered.push(ours, wider, other);
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    await expect(m.client.dropServiceWorkers()).resolves.toBe(2);
    expect(ours.unregister).not.toHaveBeenCalled();
    expect(wider.unregister).toHaveBeenCalledTimes(1);
    expect(other.unregister).toHaveBeenCalledTimes(1);
  });

  it('keeps its key when a challenge is answered too late, and tries again', async () => {
    const { keys } = await m.identity.newKeys();
    await m.store.put({ device: 'dev-1', name: 'Tablette', keys, origin: ORIGIN, at: 1 });
    await m.client.startBrowserClient();
    const ws = m.sockets[0];
    ws.onopen?.();
    ws.json({ t: 'refused', code: 'challenge', error: 'late' });
    ws.close(1008, 'challenge');
    expect(m.connection.reason).toContain('trop lente');
    expect(m.client.browserClient.screen).toBe('none');
    expect(await m.store.get()).not.toBeNull();
    // A new connection, a new challenge.
    await until(() => m.sockets.length === 2);
    m.sockets[1].onopen?.();
    expect(m.sockets[1].texts()[0]).toMatchObject({ t: 'prove', device: 'dev-1' });
  });

  it('without WebCrypto nor IndexedDB, says so and pairs nothing', async () => {
    m.client.setBrowserDeps({
      store: m.store,
      open: () => {
        throw new Error('no socket');
      },
      origin: ORIGIN,
      url: '',
      version: '2.3.0',
      reload: m.reload,
      session: null,
      supported: false,
      workers: null,
    });
    await m.client.startBrowserClient();
    expect(m.client.browserClient.screen).toBe('pairing');
    expect(m.client.browserClient.error).toContain('WebCrypto');
  });
});
