// The PWA as a client of its server (ESC-5): paired by the browser's key with a phone's scope (no token, the key kept
// once paired), connected by a proof bound to its origin, its pairing again once revoked, a reload once for another
// version, « Oublier ce serveur » by a proof made to forget.

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '$shared/lib/i18n';
import { memoryStore, proofMessage } from '$shared/lib/poste/identity';
import type { Socket } from '$shared/lib/transport';
import type { PairedSpace } from '../paired';
import { forgetPwa, onRefused, pairPwa, pwaClient, serverSpace, setPwaDeps, startPwa, type PwaDeps } from './client.svelte';

class FakeSocket implements Socket {
  binaryType = 'blob';
  onopen: (() => void) | null = null;
  onmessage: ((e: { data: unknown }) => void) | null = null;
  onclose: ((e: { code: number; reason: string }) => void) | null = null;
  onerror: (() => void) | null = null;
  sent: Record<string, any>[] = [];
  constructor(public url: string) {}
  send(data: string | ArrayBuffer | Uint8Array) {
    if (typeof data === 'string') this.sent.push(JSON.parse(data));
  }
  close() {}
  json(m: unknown) {
    this.onmessage?.({ data: JSON.stringify(m) });
  }
}

const ORIGIN = 'https://escouade.example.org';
const until = async (f: () => boolean) => {
  for (let i = 0; i < 200 && !f(); i++) await new Promise((r) => setTimeout(r, 5));
  expect(f()).toBe(true);
};

function deps() {
  const sockets: FakeSocket[] = [];
  const connected: PairedSpace[][] = [];
  const session = new Map<string, string>();
  const d: PwaDeps & { store: ReturnType<typeof memoryStore> } = {
    store: memoryStore(),
    open: (url) => {
      const s = new FakeSocket(url);
      sockets.push(s);
      return s;
    },
    origin: ORIGIN,
    url: 'wss://escouade.example.org/remote',
    host: 'escouade.example.org',
    version: '2.3.0',
    reload: vi.fn(),
    session: { getItem: (k) => session.get(k) ?? null, setItem: (k, v) => void session.set(k, v) },
    supported: true,
    shell: vi.fn(async () => true),
    lock: vi.fn(async () => true),
    connect: (spaces) => void connected.push(spaces),
    disconnect: vi.fn(),
  };
  setPwaDeps(d);
  return { d, sockets, connected };
}

describe('the PWA as a client', () => {
  beforeEach(() => {
    setLang('fr');
    Object.assign(pwaClient, { screen: 'loading', revoked: false, notice: '', error: '', busy: false, noLock: false, versions: null });
  });
  afterEach(() => setPwaDeps(null));

  it('registers its shell and asks the pairing when it has no key; says a phone without a lock', async () => {
    const { d } = deps();
    (d.lock as ReturnType<typeof vi.fn>).mockResolvedValue(false);
    await startPwa();
    expect(d.shell).toHaveBeenCalledTimes(1);
    expect(pwaClient.screen).toBe('pairing');
    await until(() => pwaClient.noLock);
  });

  it('pairs by its public key with a phone’s scope, no token, its key kept once paired; then connects by its proof', async () => {
    const { d, sockets, connected } = deps();
    await startPwa();
    const pairing = pairPwa(' abcd-efgh ', 'Mon Pixel');
    await until(() => sockets.length === 1);
    sockets[0].onopen?.();
    const [pair] = sockets[0].sent;
    expect(pair).toMatchObject({ t: 'pair', code: 'ABCD-EFGH', name: 'Mon Pixel', scope: 'phone' });
    expect(typeof pair.publicKey).toBe('string');
    expect(pair).not.toHaveProperty('token');
    expect(await d.store.get()).toBeNull();
    sockets[0].json({ t: 'paired', device: { id: 'dev-9', name: 'Mon Pixel' }, token: '' });
    await expect(pairing).resolves.toBe(true);
    const kept = await d.store.get();
    expect(kept?.device).toBe('dev-9');
    expect(kept?.keys.privateKey.extractable).toBe(false);
    expect(kept?.origin).toBe(ORIGIN);
    expect(pwaClient.screen).toBe('app');
    // Its one space: the server, its device proving itself for this origin.
    const [space] = connected[0];
    expect(space).toMatchObject({ id: 'server', name: 'escouade.example.org', url: 'wss://escouade.example.org/remote', token: '' });
    const signature = await space.device!.prove('connect', 'c-1');
    const spki = Uint8Array.from(atob(pair.publicKey), (c) => c.charCodeAt(0));
    const key = await crypto.subtle.importKey('spki', spki, { name: 'ECDSA', namedCurve: 'P-256' }, false, ['verify']);
    const message = proofMessage('connect', 'c-1', ORIGIN, 'dev-9', '2.3.0');
    const sig = Uint8Array.from(atob(signature), (c) => c.charCodeAt(0));
    expect(await crypto.subtle.verify({ name: 'ECDSA', hash: 'SHA-256' }, key, sig, new TextEncoder().encode(message))).toBe(true);
  });

  it('keeps nothing of a refused pairing, and says why', async () => {
    const { d, sockets } = deps();
    const pairing = pairPwa('ZZZZ-ZZZZ', 'Mon Pixel');
    await until(() => sockets.length === 1);
    sockets[0].onopen?.();
    sockets[0].json({ t: 'refused', code: 'pairing', reason: 'wrong' });
    await expect(pairing).resolves.toBe(false);
    expect(await d.store.get()).toBeNull();
    expect(pwaClient.error).toContain('n’est pas le bon');
  });

  it('opens on its key of this origin, never one of another', async () => {
    const { d, connected } = deps();
    const { newKeys } = await import('$shared/lib/poste/identity');
    const { keys } = await newKeys();
    await d.store.put({ device: 'dev-1', name: 'x', keys, origin: 'http://localhost:8765', at: 1 });
    await startPwa();
    expect(pwaClient.screen).toBe('pairing');
    await d.store.put({ device: 'dev-1', name: 'x', keys, origin: ORIGIN, at: 1 });
    await startPwa();
    expect(pwaClient.screen).toBe('app');
    expect(connected).toHaveLength(1);
    expect(serverSpace({ device: 'dev-1', name: 'x', keys, origin: ORIGIN, at: 1 }, d).device?.id).toBe('dev-1');
  });

  it('revoked: its key erased, the pairing again, saying it; another version: reloaded once, never in a loop', async () => {
    const { d } = deps();
    const { newKeys } = await import('$shared/lib/poste/identity');
    await d.store.put({ device: 'dev-1', name: 'x', keys: (await newKeys()).keys, origin: ORIGIN, at: 1 });
    onRefused('server', { code: 'token', reason: 'revoked' } as never);
    await until(() => d.store.kept === null);
    expect(d.disconnect).toHaveBeenCalled();
    expect(pwaClient).toMatchObject({ screen: 'pairing', revoked: true });
    onRefused('server', { code: 'version', reason: '', serverVersion: '2.4.0', clientVersion: '2.3.0' } as never);
    expect(d.reload).toHaveBeenCalledTimes(1);
    onRefused('server', { code: 'version', reason: '', serverVersion: '2.4.0', clientVersion: '2.3.0' } as never);
    expect(d.reload).toHaveBeenCalledTimes(1);
    expect(pwaClient.screen).toBe('version');
  });

  it('forgets the server by a proof made to forget, then erases its key', async () => {
    const { d, sockets } = deps();
    const { newKeys } = await import('$shared/lib/poste/identity');
    await d.store.put({ device: 'dev-1', name: 'x', keys: (await newKeys()).keys, origin: ORIGIN, at: 1 });
    const forgetting = forgetPwa();
    await until(() => sockets.length === 1);
    sockets[0].onopen?.();
    expect(sockets[0].sent[0]).toMatchObject({ t: 'prove', device: 'dev-1', forget: true });
    sockets[0].json({ t: 'challenge', challenge: 'c-2' });
    await until(() => sockets[0].sent.length === 2);
    expect(sockets[0].sent[1]).toMatchObject({ t: 'proof', challenge: 'c-2' });
    sockets[0].json({ t: 'unpaired' });
    await expect(forgetting).resolves.toBe(true);
    expect(await d.store.get()).toBeNull();
    expect(pwaClient).toMatchObject({ screen: 'pairing', notice: 'Ce serveur est oublié.' });
  });
});
