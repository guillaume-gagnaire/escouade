// The window on the remote API (ESC-495): the transport against a fake server, its calls, errors, channels, raw bodies,
// and its resume after a cut.

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { connection, connectionOf } from './connection.svelte';
import { setLang } from './i18n';
import { MIN_SERVER_PROTOCOL, PROTOCOL } from './protocol';
import { Channel, RemoteTransport, namedError, onHostEvent, serverUpdateOf, type Socket } from './transport';

/** What the handshake says of the protocol (ESC-834). */
const SPOKEN = { protocol: PROTOCOL, minProtocol: MIN_SERVER_PROTOCOL };

/** A socket of the test: what the transport sent, and what the server answers. */
class FakeSocket implements Socket {
  binaryType = 'blob';
  onopen: (() => void) | null = null;
  onmessage: ((e: { data: unknown }) => void) | null = null;
  onclose: ((e: { code: number; reason: string }) => void) | null = null;
  onerror: (() => void) | null = null;
  sent: (string | Uint8Array)[] = [];
  closed = false;
  constructor(public url: string) {}
  send(data: string | ArrayBuffer | Uint8Array) {
    this.sent.push(typeof data === 'string' ? data : new Uint8Array(data as ArrayBuffer).slice());
  }
  close(code = 1000, reason = '') {
    if (this.closed) return;
    this.closed = true;
    this.onclose?.({ code, reason });
  }
  /** The server's message, in JSON. */
  json(m: unknown) {
    this.onmessage?.({ data: JSON.stringify(m) });
  }
  /** The server's binary frame. */
  binary(bytes: Uint8Array) {
    this.onmessage?.({ data: bytes.slice().buffer });
  }
  /** What the transport sent in JSON. */
  texts(): Record<string, any>[] {
    return this.sent.filter((m): m is string => typeof m === 'string').map((m) => JSON.parse(m));
  }
  calls(): Record<string, any>[] {
    return this.texts().filter((m) => m.t === 'call');
  }
}

const enc = new TextEncoder();
const dec = new TextDecoder();

function head(kind: number, id: number, rest: Uint8Array): Uint8Array {
  const out = new Uint8Array(9 + rest.length);
  out[0] = kind;
  new DataView(out.buffer).setBigUint64(1, BigInt(id));
  out.set(rest, 9);
  return out;
}

/** A terminal's output on `channel`, its bytes ending at `end` (`proto::term_frame`). */
function term(channel: number, end: number, text: string): Uint8Array {
  const data = enc.encode(text);
  const rest = new Uint8Array(8 + data.length);
  new DataView(rest.buffer).setBigUint64(0, BigInt(end));
  rest.set(data, 8);
  return head(3, channel, rest);
}

const tick = () => new Promise((r) => setTimeout(r, 0));

describe('the transport on the remote API', () => {
  let sockets: FakeSocket[];
  let local: ReturnType<typeof vi.fn>;
  let transport: RemoteTransport;

  const socket = () => sockets.at(-1)!;
  /** The handshake of the last socket passed. */
  const welcome = (session = 's1') => {
    socket().onopen?.();
    socket().json({ t: 'welcome', version: '2.3.0', client: 'c1', device: 'test', session, resumed: false, desk: ['open_url'] });
  };

  beforeEach(() => {
    setLang('fr');
    sockets = [];
    local = vi.fn(async () => 'local');
    transport = new RemoteTransport(
      { url: 'ws://127.0.0.1:4210/remote', token: 'secret', version: '2.3.0' },
      (url) => {
        const s = new FakeSocket(url);
        sockets.push(s);
        return s;
      },
      local as never,
      [5, 10],
    );
  });
  afterEach(() => {
    for (const s of sockets) s.onclose = null;
  });

  it('says its version, its token and its session first, and holds the calls until the handshake passed', async () => {
    const answer = transport.invoke<number>('closed_projects');
    socket().onopen?.();
    expect(socket().texts()).toEqual([{ t: 'hello', version: '2.3.0', token: 'secret', ...SPOKEN }]);
    expect(socket().calls()).toEqual([]);
    expect(connection.state).toBe('connecting');
    socket().json({ t: 'welcome', session: 's1', desk: [] });
    await tick();
    const [call] = socket().calls();
    expect(call).toMatchObject({ cmd: 'closed_projects', args: {} });
    socket().json({ t: 'reply', id: call.id, ok: 42 });
    await expect(answer).resolves.toBe(42);
    expect(connection.state).toBe('open');
  });

  it('reads in the handshake whether the core keeps its secrets in a file (a server, ESC-514)', async () => {
    socket().onopen?.();
    socket().json({ t: 'welcome', session: 's1', desk: [], secretsInFile: true });
    await tick();
    expect(connection.secretsInFile).toBe(true);
    socket().close(1006, 'cut');
    await new Promise((r) => setTimeout(r, 20));
    socket().onopen?.();
    socket().json({ t: 'welcome', session: 's1', desk: [] });
    await tick();
    expect(connection.secretsInFile).toBe(false);
  });

  it('gives the results and the errors as the IPC does, and the named ones in the window’s language', async () => {
    welcome();
    const ok = transport.invoke('set_ui', { ui: {} });
    const failed = transport.invoke('create_agent', { projectId: 'p' });
    const desk = transport.invoke('voice_start');
    const notYet = transport.invoke('lsp_start');
    const [a, b, c, d] = socket().calls();
    socket().json({ t: 'reply', id: a.id, ok: null });
    socket().json({ t: 'reply', id: b.id, error: 'Projet introuvable' });
    socket().json({ t: 'reply', id: c.id, error: '“voice_start” is a command of the desktop', code: 'desk-only' });
    socket().json({ t: 'reply', id: d.id, error: 'not served', code: 'not-served-yet' });
    await expect(ok).resolves.toBeNull();
    await expect(failed).rejects.toBe('Projet introuvable');
    await expect(desk).rejects.toBe('« voice_start » ne se fait que sur le poste lui-même.');
    await expect(notYet).rejects.toBe('« lsp_start » n’est pas encore disponible à distance.');
    setLang('en');
    expect(namedError('token', 'x', '')).toBe('This device is no longer recognized. Pair it again.');
  });

  it('does the desktop’s own commands on this window’s IPC', async () => {
    welcome();
    await expect(transport.invoke('open_url', { url: 'https://escouade.dev' })).resolves.toBe('local');
    expect(local).toHaveBeenCalledWith('open_url', { url: 'https://escouade.dev' }, undefined);
    expect(socket().calls()).toEqual([]);
  });

  it('never sends the core of this computer a command that is not its own, whatever the server says', async () => {
    socket().onopen?.();
    socket().json({ t: 'welcome', ...SPOKEN, session: 's1', desk: ['open_url', 'save_settings'] });
    await tick();
    void transport.invoke('save_settings', { settings: {} }).catch(() => {});
    expect(local).not.toHaveBeenCalledWith('save_settings', expect.anything(), undefined);
    expect(
      socket()
        .calls()
        .map((c) => c.cmd),
    ).toEqual(['save_settings']);
  });

  it('hands a channel its JSON messages and a terminal its numbered bytes once, in order', async () => {
    welcome();
    const events: unknown[] = [];
    const events$ = new Channel<unknown>();
    events$.onmessage = (e) => events.push(e);
    const out: string[] = [];
    const output = new Channel<ArrayBuffer>();
    output.onmessage = (d) => out.push(dec.decode(d));
    void transport.invoke('subscribe', { channel: events$ });
    void transport.invoke('term_spawn', { projectId: 'p', output });
    expect(socket().calls()[1].args.output).toBe(`__CHANNEL__:${output.id}`);
    socket().json({ t: 'channel', channel: events$.id, data: { type: 'teams' } });
    socket().binary(term(output.id, 3, 'abc'));
    socket().binary(term(output.id, 6, 'def'));
    // A replay that overlaps: nothing twice.
    socket().binary(term(output.id, 6, 'cdef'));
    socket().binary(term(output.id, 8, 'efgh'));
    expect(events).toEqual([{ type: 'teams' }]);
    expect(out.join('')).toBe('abcdefgh');
    // A hole (the core dropped some for a slow reading): resumed from where it stands, nothing shown past it.
    socket().binary(term(output.id, 20, 'xyz'));
    expect(out.join('')).toBe('abcdefgh');
    expect(socket().texts().at(-1)).toEqual({ t: 'resume', channels: [{ channel: output.id, after: 8 }] });
    socket().binary(term(output.id, 17, 'ijklmnopq'));
    socket().json({ t: 'resumed', channel: output.id });
    socket().binary(term(output.id, 20, 'xyz'));
    expect(out.join('')).toBe('abcdefghijklmnopqxyz');
    // The core says a gap of its own: the same resume.
    socket().json({ t: 'gap', channel: output.id });
    expect(socket().texts().at(-1)).toEqual({ t: 'resume', channels: [{ channel: output.id, after: 20 }] });
  });

  it('shows a replay of a screen, then numbers from its mark, and says what a cut lost', async () => {
    welcome();
    const out: string[] = [];
    const output = new Channel<ArrayBuffer>();
    output.onmessage = (d) => out.push(dec.decode(d));
    void transport.invoke('agent_terminal', { id: 'a1', output });
    socket().binary(head(1, output.id, enc.encode('screen')));
    socket().json({ t: 'mark', channel: output.id, end: 1000 });
    socket().binary(term(output.id, 1000, 'old'));
    socket().binary(term(output.id, 1004, 'next'));
    expect(out.join('')).toBe('screennext');
    socket().json({ t: 'lost', channel: output.id, bytes: 2048 });
    expect(out.at(-1)).toContain('perdus pendant la coupure');
    socket().binary(term(output.id, 3057, 'later'));
    expect(out.at(-1)).toBe('later');
  });

  it('after a cut: fails the call without its answer, never sends it again, comes back in its session and resumes', async () => {
    vi.useFakeTimers();
    try {
      welcome('s-42');
      const out: string[] = [];
      const output = new Channel<ArrayBuffer>();
      output.onmessage = (d) => out.push(dec.decode(d));
      transport.invoke('term_spawn', { projectId: 'p', output }).catch(() => {});
      socket().binary(term(output.id, 5, 'hello'));
      const stale = vi.fn();
      transport.onStale(stale);
      const merge = transport.invoke('merge_agent', { id: 'a1' });
      const first = socket();
      const callsBefore = first.calls().length;
      first.close(1006, '');
      await expect(merge).rejects.toBe('Connexion perdue : « merge_agent » n’a peut-être pas abouti. Vérifie avant de recommencer.');
      expect(connection.state).toBe('lost');
      // A call meanwhile fails at once, said as not sent.
      await expect(transport.invoke('closed_projects')).rejects.toContain('n’a pas été envoyée');
      // A new try after the first delay.
      expect(sockets).toHaveLength(1);
      await vi.advanceTimersByTimeAsync(5);
      expect(sockets).toHaveLength(2);
      socket().onopen?.();
      expect(socket().texts()[0]).toEqual({ t: 'hello', version: '2.3.0', token: 'secret', session: 's-42', ...SPOKEN });
      socket().json({ t: 'welcome', session: 's-42', resumed: true, desk: [] });
      // The terminal from the end of what it had; the state read again; the merge never sent again.
      expect(socket().texts()[1]).toEqual({ t: 'resume', channels: [{ channel: output.id, after: 5 }] });
      expect(stale).toHaveBeenCalledTimes(1);
      expect(socket().calls()).toEqual([]);
      expect(first.calls()).toHaveLength(callsBefore);
      // What the terminal printed during the cut, then what it prints now: no hole, no byte twice.
      socket().binary(term(output.id, 11, ' world'));
      socket().json({ t: 'resumed', channel: output.id });
      socket().binary(term(output.id, 11, ' world'));
      socket().binary(term(output.id, 14, '!!!'));
      expect(out.join('')).toBe('hello world!!!');
      expect(connection.state).toBe('open');
    } finally {
      vi.useRealTimers();
    }
  });

  it('tries again after growing delays, up to their bound', async () => {
    vi.useFakeTimers();
    try {
      welcome();
      for (const delay of [5, 10, 10, 10]) {
        const before = sockets.length;
        socket().close(1006, '');
        await vi.advanceTimersByTimeAsync(delay - 1);
        expect(sockets).toHaveLength(before);
        await vi.advanceTimersByTimeAsync(1);
        expect(sockets).toHaveLength(before + 1);
      }
    } finally {
      vi.useRealTimers();
    }
  });

  it('stops trying, and says why, once its token is refused', async () => {
    vi.useFakeTimers();
    try {
      welcome();
      socket().close(1006, '');
      await vi.advanceTimersByTimeAsync(5);
      socket().onopen?.();
      socket().json({ t: 'refused', code: 'token', error: 'Device token missing, unknown or revoked.' });
      socket().close(1008, 'token');
      expect(connection.state).toBe('refused');
      expect(connection.reason).toBe('Cet appareil n’est plus reconnu. Appaire-le de nouveau.');
      await vi.advanceTimersByTimeAsync(1000);
      expect(sockets).toHaveLength(2);
      await expect(transport.invoke('closed_projects')).rejects.toBe(connection.reason);
    } finally {
      vi.useRealTimers();
    }
  });

  it('says, when the versions differ, which side to update and how to put the server at its version (ESC-515)', async () => {
    vi.useFakeTimers();
    try {
      socket().onopen?.();
      socket().json({
        t: 'refused',
        code: 'version',
        error: 'Le serveur est en 2.2.9, ce client en 2.3.0 : mettre à jour le serveur.',
        serverVersion: '2.2.9',
        protocol: 1,
        minProtocol: 1,
        update: 'server',
        serverUpdate: { how: 'command', command: 'escouade-server update --to 2.3.0' },
      });
      socket().close(1008, 'version');
      expect(connection.state).toBe('refused');
      expect(connection.reason).toContain('mettre à jour le serveur');
      expect(connection.refusal).toMatchObject({
        code: 'version',
        serverVersion: '2.2.9',
        update: 'server',
        serverUpdate: { how: 'command', command: 'escouade-server update --to 2.3.0' },
      });
      // No other try: nothing changes by trying again.
      await vi.advanceTimersByTimeAsync(1000);
      expect(sockets).toHaveLength(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it('says a server of before the protocols is the one to update, once, never this client, whatever it said (ESC-855)', async () => {
    vi.useFakeTimers();
    try {
      socket().onopen?.();
      // Before 2.3.0-beta.14: its version alone, no protocol; here it even says the client.
      socket().json({
        t: 'refused',
        code: 'version',
        error: 'Le serveur est en 2.3.0-beta.13, ce client en 2.3.0-beta.12 : mettre à jour le client.',
        serverVersion: '2.3.0-beta.13',
        update: 'client',
        serverUpdate: { how: 'command', command: 'escouade-server update --to 2.3.0-beta.18' },
      });
      socket().close(1008, 'version');
      expect(connection.state).toBe('refused');
      expect(connection.reason).toBe(
        'Le serveur est en 2.3.0-beta.13, d’avant la compatibilité par protocole : mets le serveur à jour une fois, en 2.3.0 ou plus récent.',
      );
      expect(connection.reason).not.toContain('client');
      expect(connection.refusal).toMatchObject({
        code: 'version',
        update: 'server',
        beforeProtocols: true,
        serverVersion: '2.3.0-beta.13',
      });
      expect(connection.refusal?.error).not.toContain('mettre à jour le client');
      // Said once: the tries stop.
      await vi.advanceTimersByTimeAsync(1000);
      expect(sockets).toHaveLength(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it('takes a server of its protocol at another version, hides what it does not serve and answers its call here (ESC-834)', async () => {
    socket().onopen?.();
    socket().json({
      t: 'welcome',
      version: '2.4.0-beta.2',
      session: 's1',
      desk: ['open_url'],
      protocol: PROTOCOL,
      minProtocol: 1,
      served: ['closed_projects', 'space_glance'],
    });
    await tick();
    expect(connection.state).toBe('open');
    expect(connection.served).toEqual(['closed_projects', 'space_glance']);
    expect(transport.serves('closed_projects')).toBe(true);
    expect(transport.serves('open_url')).toBe(true);
    expect(transport.serves('term_spawn')).toBe(false);
    // Not served: refused at once, never sent to fail there.
    await expect(transport.invoke('term_spawn')).rejects.toBe('« term_spawn » n’est pas servi à distance par ce serveur.');
    expect(socket().calls()).toEqual([]);
    // Served: sent.
    const answer = transport.invoke('closed_projects');
    const [call] = socket().calls();
    socket().json({ t: 'reply', id: call.id, ok: [] });
    await expect(answer).resolves.toEqual([]);
  });

  it('takes a server of before the protocols as before: it says nothing of them, everything is served', async () => {
    socket().onopen?.();
    socket().json({ t: 'welcome', version: '2.3.0', session: 's1', desk: [] });
    await tick();
    expect(connection.state).toBe('open');
    expect(connection.served).toBeNull();
    expect(transport.serves('term_spawn')).toBe(true);
    const answer = transport.invoke('term_spawn');
    expect(socket().calls()).toMatchObject([{ cmd: 'term_spawn' }]);
    socket().json({ t: 'reply', id: socket().calls()[0].id, ok: 1 });
    await expect(answer).resolves.toBe(1);
  });

  it('reads how a server in its image is updated, and nothing when the refusal does not say it', () => {
    expect(
      serverUpdateOf({
        serverUpdate: { how: 'image', command: 'docker pull ghcr.io/x/escouade-server:2.3.0 && docker compose up -d' },
      }),
    ).toEqual({ how: 'image', command: 'docker pull ghcr.io/x/escouade-server:2.3.0 && docker compose up -d' });
    // On Coolify (ESC-1): said, for its button.
    expect(serverUpdateOf({ serverUpdate: { how: 'coolify', command: 'x' } })).toEqual({ how: 'coolify', command: 'x' });
    expect(serverUpdateOf({ update: 'client' })).toBeUndefined();
    expect(serverUpdateOf({ serverUpdate: { how: 'other', command: 'x' } })).toBeUndefined();
    expect(serverUpdateOf({ serverUpdate: { how: 'command', command: 3 } })).toBeUndefined();
  });

  it('sends a raw body in binary before its call, and puts an answer in parts together', async () => {
    welcome();
    const bytes = new Uint8Array([1, 2, 3, 4]);
    const written = transport.invoke('fs_write_bytes', bytes, { headers: { 'x-path': 'a.bin', 'x-expect': 'absent' } });
    const [frame] = socket().sent.filter((m): m is Uint8Array => typeof m !== 'string');
    const [call] = socket().calls();
    expect(frame[0]).toBe(5);
    expect(Number(new DataView(frame.buffer).getBigUint64(1))).toBe(call.id);
    expect([...frame.subarray(9)]).toEqual([1, 2, 3, 4]);
    expect(call).toMatchObject({ cmd: 'fs_write_bytes', args: {}, body: 4, headers: { 'x-path': 'a.bin', 'x-expect': 'absent' } });
    socket().json({ t: 'reply', id: call.id, ok: { mtime: 1, size: 4 } });
    await expect(written).resolves.toEqual({ mtime: 1, size: 4 });
    const read = transport.invoke<ArrayBuffer>('fs_read_bytes', { projectId: 'p', path: 'a.bin' });
    const id = socket().calls()[1].id;
    socket().binary(head(4, id, new Uint8Array([9, 8])));
    socket().binary(head(2, id, new Uint8Array([7])));
    expect([...new Uint8Array(await read)]).toEqual([9, 8, 7]);
  });

  it('reads the state again when the core let events go for a slow reading', () => {
    welcome();
    const stale = vi.fn();
    transport.onStale(stale);
    socket().json({ t: 'resync' });
    expect(stale).toHaveBeenCalledTimes(1);
  });
});

describe('the transport to a server through its tunnel (ESC-537)', () => {
  let sockets: FakeSocket[];
  const open = (url: string) => {
    const s = new FakeSocket(url);
    sockets.push(s);
    return s;
  };
  const server = { id: 's1', name: 'Travail', address: 'https://escouade.acme.internal', host: 'h', device: 'd', active: true };
  const link = (url: string, tunnel?: object) => ({ url, token: 'secret', version: '2.3.2', server, tunnel: tunnel as never });
  beforeEach(() => {
    setLang('fr');
    sockets = [];
    Object.assign(connection, {
      state: 'local',
      server: null,
      latency: null,
      refusal: null,
      problem: null,
      tries: 0,
      retryAt: null,
      lostAt: null,
    });
  });
  afterEach(() => {
    vi.useRealTimers();
    for (const s of sockets) s.onclose = null;
  });

  it('measures the way there and back by a ping, after the resume, and says the machine of the server', async () => {
    vi.useFakeTimers();
    const transport = new RemoteTransport(link('ws://127.0.0.1:4121/remote'), open, (async () => null) as never, [5]);
    expect(connection.server?.name).toBe('Travail');
    sockets[0].onopen?.();
    sockets[0].json({ t: 'welcome', session: 's', desk: [], machine: { host: 'vps', user: 'escouade' } });
    expect(connection.machine).toEqual({ host: 'vps', user: 'escouade' });
    const ping = sockets[0].texts().find((m) => m.t === 'ping')!;
    expect(ping).toBeTruthy();
    vi.advanceTimersByTime(38);
    sockets[0].json({ t: 'pong', id: ping.id });
    expect(connection.latency).toBe(38);
    // A ping that waits past its bound: the socket is said cut, and tried again.
    vi.advanceTimersByTime(10_000);
    vi.advanceTimersByTime(30_000);
    expect(sockets[0].closed).toBe(true);
    expect(connection.state).toBe('lost');
    expect(connection.lostAt).not.toBeNull();
    void transport;
  });

  it('hands what the host publishes to the window from its own connection alone, never from another space’s (ESC-539)', () => {
    const seen: unknown[] = [];
    const stop = onHostEvent((e) => seen.push(e));
    // Another space's connection (a pile, « Partout »), with its own state: its host's events are not the window's.
    const own = connectionOf();
    new RemoteTransport(link('ws://127.0.0.1:4121/remote'), open, (async () => null) as never, [5], null, own);
    sockets[0].onopen?.();
    sockets[0].json({ t: 'welcome', session: 's', desk: [] });
    expect(own.state).toBe('open');
    sockets[0].json({ t: 'host', event: { type: 'notify', id: 1, title: 'perso', body: 'x' } });
    expect(seen).toEqual([]);
    // The window's own: shown.
    new RemoteTransport(link('ws://127.0.0.1:4121/remote'), open, (async () => null) as never, [5]);
    sockets[1].onopen?.();
    sockets[1].json({ t: 'welcome', session: 's2', desk: [] });
    sockets[1].json({ t: 'host', event: { type: 'chime' } });
    expect(seen).toEqual([{ type: 'chime' }]);
    stop();
  });

  it('keeps a refusal whole: a revoked token says when and by whom, and the tries stop', () => {
    new RemoteTransport(link('ws://127.0.0.1:4121/remote'), open, (async () => null) as never, [5]);
    sockets[0].onopen?.();
    sockets[0].json({ t: 'refused', code: 'token', error: 'revoked', revoked: { device: 'Poste', at: 1, by: 'MacBook-Air' } });
    sockets[0].close(1008, 'token');
    expect(connection.state).toBe('refused');
    expect(connection.refusal).toMatchObject({ code: 'token', revoked: { by: 'MacBook-Air' }, clientVersion: '2.3.2' });
  });

  it('asks where to connect before each try: the tunnel’s new port, or its end for good', async () => {
    let next: ReturnType<typeof link> | null = link('ws://127.0.0.1:4125/remote');
    const refresh = vi.fn(async () => next);
    new RemoteTransport(link('ws://127.0.0.1:4121/remote'), open, (async () => null) as never, [1], refresh);
    sockets[0].onopen?.();
    sockets[0].json({ t: 'welcome', session: 's', desk: [] });
    sockets[0].close(1006, 'cut');
    await vi.waitFor(() => expect(sockets).toHaveLength(2));
    expect(sockets[1].url).toBe('ws://127.0.0.1:4125/remote');
    next = link('ws://127.0.0.1:4125/remote', {
      state: 'failed',
      problem: { kind: 'hostKey', changed: true, output: 'REMOTE HOST IDENTIFICATION HAS CHANGED', command: 'ssh' },
    });
    sockets[1].close(1006, 'cut');
    await vi.waitFor(() => expect(connection.state).toBe('refused'));
    expect(connection.problem).toMatchObject({ kind: 'hostKey', changed: true });
    expect(sockets).toHaveLength(2);
  });
});
