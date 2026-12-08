// The client's side of the protocol (ESC-834): a client of a newer protocol, which no longer speaks to a server of the
// protocol 1, refuses it at its `welcome` and says the server is the side to update; a server of before the protocols
// (none said) is taken. The numbers of this build are 1 and 1: here they are a later build's.

import { beforeEach, describe, expect, it, vi } from 'vitest';
import { connectionOf } from './connection.svelte';
import { setLang } from './i18n';
import { RemoteTransport, type Socket } from './transport';

vi.mock('./protocol', async (actual) => {
  const real = await actual<typeof import('./protocol')>();
  return {
    ...real,
    PROTOCOL: 3,
    MIN_SERVER_PROTOCOL: 2,
    serverTooOld: (p: unknown) => typeof p === 'number' && p > 0 && p < 2,
  };
});

class FakeSocket implements Socket {
  binaryType = 'blob';
  onopen: (() => void) | null = null;
  onmessage: ((e: { data: unknown }) => void) | null = null;
  onclose: ((e: { code: number; reason: string }) => void) | null = null;
  onerror: (() => void) | null = null;
  sent: string[] = [];
  closed = false;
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
}

describe('a client of a newer protocol', () => {
  let sockets: FakeSocket[];
  const start = () => {
    const conn = connectionOf();
    const refused = vi.fn();
    const transport = new RemoteTransport(
      { url: 'ws://127.0.0.1:4210/remote', token: 'secret', version: '2.5.0' },
      () => {
        const s = new FakeSocket();
        sockets.push(s);
        return s;
      },
      (async () => 'local') as never,
      [5, 10],
      null,
      conn,
      refused,
    );
    return { transport, conn, refused };
  };

  beforeEach(() => {
    setLang('fr');
    sockets = [];
  });

  it('says it in its handshake', () => {
    start();
    sockets[0].onopen?.();
    expect(JSON.parse(sockets[0].sent[0])).toMatchObject({ t: 'hello', version: '2.5.0', protocol: 3, minProtocol: 2 });
  });

  it('refuses a server too old for it, before any call, the server the side to update, and tries no more', async () => {
    const { transport, conn, refused } = start();
    const call = transport.invoke('closed_projects');
    sockets[0].onopen?.();
    sockets[0].json({ t: 'welcome', version: '2.3.0', session: 's1', desk: [], protocol: 1, minProtocol: 1, served: ['closed_projects'] });
    expect(sockets[0].closed).toBe(true);
    expect(conn.state).toBe('refused');
    expect(conn.refusal).toMatchObject({ code: 'version', serverVersion: '2.3.0', update: 'server', clientVersion: '2.5.0' });
    expect(conn.reason).toBe('Le serveur est en 2.3.0, ce client en 2.5.0 : mettre à jour le serveur.');
    expect(refused).toHaveBeenCalledTimes(1);
    await expect(call).rejects.toBe(conn.reason);
    // No call went: only the handshake.
    expect(sockets[0].sent.map((m) => JSON.parse(m).t)).toEqual(['hello']);
    await new Promise((r) => setTimeout(r, 30));
    expect(sockets).toHaveLength(1);
  });

  it('takes a server that speaks a protocol of its range, and one of before the protocols', async () => {
    for (const welcome of [{ protocol: 2, minProtocol: 1 }, {}]) {
      sockets = [];
      const { conn } = start();
      sockets[0].onopen?.();
      sockets[0].json({ t: 'welcome', version: '2.3.0', session: 's1', desk: [], ...welcome });
      expect(conn.state).toBe('open');
    }
  });
});
