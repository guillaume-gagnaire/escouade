/**
 * The way the window speaks to the core (ESC-495, docs/REMOTE.md « La fondation 2b »): Tauri's IPC, or the WebSocket
 * of the remote API (`src-tauri/src/remoteapi`). `ipc.ts` and the other modules that call the core take `invoke` and
 * `Channel` from here, with Tauri's signatures: no component knows which one it runs on.
 *
 * - **Chosen at the start**: the WebSocket when the page was given a link to it (`window.__ESCOUADE_REMOTE__`, which a
 *   build of development puts there when `ESCOUADE_REMOTE_API` and `ESCOUADE_REMOTE_API_TOKEN` say so: the e2e on the
 *   remote API), else the IPC. No setting shows it yet.
 * - **The same calls**: the commands by their names, their arguments, results and errors as the IPC gives them; the
 *   channels, in JSON (the events of `subscribe`) and in bytes (a terminal's output); a raw body (`fs_write_bytes`,
 *   `attach_chunk`) in binary frames, an answer in bytes in parts. The errors the API names (`desk-only`,
 *   `not-served-yet`, `policy`, `token`, `version`…) come as texts of the window's language. The desktop's own
 *   commands (`desk-only`) go to this window's IPC, as the client does them at home.
 * - **After a cut**: the socket is opened again (delays growing, bounded), the handshake gives the session back, each
 *   terminal is resumed from the end of the last bytes it received (no hole, no byte twice), and the state is read
 *   again whole (`onStale`). A call left without its answer is failed, never sent again by itself: a command is not
 *   idempotent. A token refused or another version stop the tries, and say why (`connection`).
 * - **The protocol** (ESC-834): the handshake says the one this build speaks (`protocol.ts`) beside the app's version,
 *   which is only shown; a server takes it by its protocol. Its `welcome` says its own (one too old for this client
 *   stops the tries, « mettre à jour le serveur ») and the commands it serves (`connection.served`): what it does not
 *   serve, the window hides (`serves`), and a call of it is answered here at once, never sent.
 * - **On a server** (ESC-537, EX-3): this computer's core says where the window connects (the local port of the door
 *   it keeps up to the server's https address, and the door's secret: `server_link`), at the start and before each try
 *   (the door may have taken another port, or stopped for good: a certificate refused). A ping every few seconds measures the
 *   way there and back (the status bar's latency) and finds a connection that went silent. The commands of this
 *   computer's servers (`servers_*`, `server_*`) always go to its own core (`local`).
 * - **A space in its own window** (ESC-539, S14): its page is told its space (`?space=<id>`, `here` for this
 *   computer), and asks that space's link. The other spaces the main window reads (the piles, « Partout ») each have a
 *   transport of their own (`spaces.svelte.ts`), with its own tries.
 * - **What the server's host publishes** (ESC-538: a chime, a notification, the count of what waits) is handed to
 *   `onHostEvent`'s listeners, which show it on this computer; a session taken again says how many events of the state
 *   it missed (`connection.missed`, « Reconnecté à Travail · 12 événements rattrapés »).
 * - **In the page `escouade-server --browser` serves** (BC-2, ESC-711): the mark the server put in it (`servedPage`),
 *   never the absence of Tauri, puts it on the WebSocket of `ws(s)://<location.host>/remote`. Its device is a key of
 *   WebCrypto (`poste/identity.ts`): the handshake is `prove`, the server's `challenge` signed (`RemoteLink.device`),
 *   never a token. The transport waits until the page is paired (`browser-client.svelte.ts` attaches it: `attachRemote`);
 *   the desktop's commands are refused there and said (`poste/browser.ts`).
 */

import { Channel as TauriChannel, invoke as tauriInvoke } from '@tauri-apps/api/core';
import { connection, type Connection, type Refusal, type ServerInfo, type ServerProblem, type ServerUpdate } from './connection.svelte';
import { DESK_COMMANDS } from './desk-commands';
import { fSize } from './format';
import { t } from './i18n';
import { servedPage } from './poste';
import { refuseDesk } from './poste/browser';
import type { Purpose } from './poste/identity';
import { MIN_SERVER_PROTOCOL, PROTOCOL, refusedBeforeProtocols, serverTooOld } from './protocol';

type Args = Record<string, unknown> | Uint8Array | ArrayBuffer | number[];
type Options = Parameters<typeof tauriInvoke>[2];

let nextChannel = 1;

/** Who shows what the server's host publishes (`server-moves.svelte.ts`). */
const hostListeners: ((event: any) => void)[] = [];

/** `f` gets what the host of the core the window speaks to publishes (a server's: its notifications, ESC-538). */
export function onHostEvent(f: (event: any) => void): () => void {
  hostListeners.push(f);
  return () => {
    const i = hostListeners.indexOf(f);
    if (i >= 0) hostListeners.splice(i, 1);
  };
}

/** A channel the core sends messages on, given as an argument of a call (`__CHANNEL__:<id>`, as Tauri's). */
export class Channel<T = unknown> {
  readonly id = nextChannel++;
  onmessage: (message: T) => void = () => {};

  toJSON(): string {
    return `__CHANNEL__:${this.id}`;
  }
}

/** What a page is given to speak to the core by its remote API: its address, the device's token, the app's version. */
export interface RemoteLink {
  url: string;
  token: string;
  version: string;
  /** A browser's device (BC-2): its id, and what signs the challenge of a connection; the token is then empty. */
  device?: DeviceLink;
  /** The server it is, as this computer knows it (ESC-537); none for a build of development's link. */
  server?: ServerInfo;
  /** How its tunnel stands (`servers::TunnelState`). */
  tunnel?: { state: 'starting' | 'up' | 'failed'; tries?: number; since?: number; problem?: ServerProblem };
}

/** A browser's device, as the transport proves it (BC-2): its id, and the signature of a challenge for a purpose. */
export interface DeviceLink {
  id: string;
  prove(purpose: Purpose, challenge: string): Promise<string>;
}

/** How often the way to the server and back is measured, and how long a ping may wait before the socket is said cut. */
export const PING_EVERY = 10_000;
export const PING_WAIT = 20_000;

/** The socket the transport opens: the browser's `WebSocket`, or a test's. */
export interface Socket {
  binaryType: string;
  onopen: (() => void) | null;
  onmessage: ((e: { data: unknown }) => void) | null;
  onclose: ((e: { code: number; reason: string }) => void) | null;
  onerror: (() => void) | null;
  send(data: string | ArrayBuffer | Uint8Array): void;
  close(code?: number, reason?: string): void;
}

// ---------- Tauri's IPC ----------

/** The arguments for Tauri: each of our channels given as one of Tauri's, which hands its messages over. */
function forTauri(args?: Args): Args | undefined {
  if (!args || args instanceof ArrayBuffer || ArrayBuffer.isView(args) || Array.isArray(args)) return args;
  let out: Record<string, unknown> = args;
  for (const [key, value] of Object.entries(args)) {
    if (value instanceof Channel) {
      if (out === args) out = { ...args };
      const tauri = new TauriChannel<unknown>();
      tauri.onmessage = (m) => value.onmessage(m);
      out[key] = tauri;
    }
  }
  return out;
}

function ipcInvoke<T>(cmd: string, args?: Args, options?: Options): Promise<T> {
  return tauriInvoke<T>(cmd, forTauri(args) as Parameters<typeof tauriInvoke>[1], options);
}

// ---------- the remote API ----------

/** The kinds of the binary frames (`remoteapi::proto::Frame`). */
const FRAME = { channel: 1, reply: 2, term: 3, replyPart: 4, body: 5 } as const;
const HEAD = 9;
/** The largest message the core reads (`proto::MAX_MESSAGE`). */
const MAX_MESSAGE = 16 << 20;
/** The delays between two tries, growing to their bound. */
export const RETRY_DELAYS = [250, 500, 1000, 2000, 4000, 5000];
/** The refusals that stop the tries: nothing changes by trying again. */
const FINAL = new Set(['token', 'version', 'policy']);

/** How a refusal of the versions says to put the server at the client's version (ESC-515), when it says it. */
export function serverUpdateOf(m: Record<string, any>): ServerUpdate | undefined {
  const how = m.serverUpdate?.how;
  const command = m.serverUpdate?.command;
  if ((how !== 'command' && how !== 'image' && how !== 'coolify') || typeof command !== 'string' || !command) return undefined;
  return { how, command };
}

/** The text the window shows for an error the remote API named, in its own language (the core's text else). */
export function namedError(code: string, command: string, fallback: unknown): unknown {
  switch (code) {
    case 'desk-only':
      return t('remote.error.deskOnly', { command });
    case 'not-served-yet':
      return t('remote.error.notServedYet', { command });
    case 'policy':
      return t('remote.error.policy');
    case 'token':
      return t('remote.error.token');
    case 'version':
      return typeof fallback === 'string' && fallback ? fallback : t('remote.error.version');
    case 'too-many-connections':
      return t('remote.error.tooMany');
    case 'busy':
      return t('remote.error.busy');
    case 'too-large':
      return t('remote.error.tooLarge');
    case 'challenge':
      return t('remote.error.challenge');
    case 'not-served':
    case 'unknown-command':
      return command ? t('remote.error.notServed', { command }) : fallback;
    default:
      return fallback;
  }
}

interface Pending {
  cmd: string;
  resolve: (v: unknown) => void;
  reject: (e: unknown) => void;
  parts: Uint8Array[];
}

/** A channel of the transport, and where its terminal's output stands. */
interface Open {
  channel: Channel<unknown>;
  /** It carried events of the state (JSON): a new subscription takes its place after a cut, it is not resumed. */
  json: boolean;
  /** The end of the last numbered byte received. */
  last?: number;
  /** A resume asked, its replay not over: what comes past a hole waits for it. */
  resuming: boolean;
}

function bytesOf(data: unknown): Uint8Array | null {
  if (data instanceof ArrayBuffer) return new Uint8Array(data);
  if (ArrayBuffer.isView(data)) return new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
  return null;
}

/** `bytes` as a buffer of their own (what a channel of bytes hands over, as Tauri's does). */
function own(bytes: Uint8Array): ArrayBuffer {
  return bytes.slice().buffer;
}

export class RemoteTransport {
  private socket: Socket | null = null;
  private next = 1;
  private pending = new Map<number, Pending>();
  private channels = new Map<number, Open>();
  private session: string | null = null;
  private desk = new Set<string>();
  /** What the server serves this connection (its `welcome`, ESC-834); null: it does not say (a server of before). */
  private served: Set<string> | null = null;
  private ready = false;
  private everOpen = false;
  private stopped = false;
  private tries = 0;
  private waiting: (() => void)[] = [];
  private stale: (() => void)[] = [];
  private timer: ReturnType<typeof setTimeout> | null = null;
  private holdUntil = 0;
  private pinger: ReturnType<typeof setInterval> | null = null;
  private pingId = 0;
  private pingSent = new Map<number, number>();

  constructor(
    private link: RemoteLink,
    private open: (url: string) => Socket = (url) => new WebSocket(url) as unknown as Socket,
    private local: <T>(cmd: string, args?: Args, options?: Options) => Promise<T> = ipcInvoke,
    private delays: number[] = RETRY_DELAYS,
    /** Where to connect now, asked before each try (on a server: this computer's core, `server_link`). */
    private refresh: (() => Promise<RemoteLink | null>) | null = null,
    /** Where it says how it stands: the window's `connection`, or a space's own (ESC-539, the piles and « Partout »). */
    private conn: Connection = connection,
    /** Told when the tries stop on a refusal (the browser's page: a device revoked, another version, BC-2). */
    private onRefused: ((refusal: Refusal) => void) | null = null,
  ) {
    this.conn.state = 'connecting';
    this.conn.server = link.server ?? null;
    if (link.tunnel?.state === 'failed' && link.tunnel.problem) {
      this.stopFor(link.tunnel.problem);
      return;
    }
    this.connect();
  }

  /** The tries stopped: the tunnel can no longer be made (a host key, an account refused). */
  private stopFor(problem: ServerProblem): void {
    this.stopped = true;
    this.conn.problem = problem;
    this.conn.state = 'refused';
    this.conn.retryAt = null;
    this.conn.reason = 'output' in problem ? problem.output : '';
    for (const go of this.waiting.splice(0)) go();
  }

  /** Closed for good: no more tries (a space the window no longer reads, ESC-539). */
  close(): void {
    this.stopped = true;
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    this.stopPinging();
    const socket = this.socket;
    this.socket = null;
    this.ready = false;
    for (const [, p] of this.pending) p.reject(t('remote.error.lost', { command: p.cmd }));
    this.pending.clear();
    socket?.close(1000, 'closed');
  }

  /** It is open: its calls go at once. */
  get isOpen(): boolean {
    return this.ready;
  }

  /** « Réessayer »: the next try now. */
  retryNow(): void {
    if (this.stopped || this.ready) return;
    if (this.timer) clearTimeout(this.timer);
    this.tries = 0;
    this.timer = null;
    this.holdUntil = 0;
    this.socket?.close(4000, 'retry');
    if (!this.socket) void this.tryAgain();
  }

  /** The link asked again, then a new socket (or the tries stopped, the tunnel down for good). */
  private async tryAgain(): Promise<void> {
    this.timer = null;
    if (this.refresh) {
      try {
        const link = await this.refresh();
        if (!link) {
          // No longer on a server (the window goes back on this computer).
          this.stopped = true;
          return;
        }
        this.link = link;
        this.conn.server = link.server ?? this.conn.server;
        if (link.tunnel?.state === 'failed' && link.tunnel.problem) {
          this.stopFor(link.tunnel.problem);
          return;
        }
      } catch {
        // This computer's core did not answer: the link as it was.
      }
    }
    if (this.stopped) return;
    this.connect();
  }

  /** `f` is called when the state the window holds is to be read again whole: after a cut, or a queue that overflowed. */
  onStale(f: () => void): () => void {
    this.stale.push(f);
    return () => (this.stale = this.stale.filter((g) => g !== f));
  }

  /** The socket closed as a cut would (the e2e of the cut), the next try held off `holdMs` at least. */
  drop(holdMs = 0): void {
    this.holdUntil = Date.now() + holdMs;
    this.socket?.close(4000, 'dropped');
  }

  /** Whether the server serves `cmd` to this connection (ESC-834): unknown before its `welcome`, or from a server of
   * before, which does not say: served. */
  serves(cmd: string): boolean {
    return this.served === null || this.served.has(cmd) || this.desk.has(cmd);
  }

  invoke<T>(cmd: string, args?: Args, options?: Options): Promise<T> {
    if (this.ready && this.desk.has(cmd)) return this.local<T>(cmd, args, options);
    // A command this server does not serve (an older protocol, a scope): answered here, never sent (ESC-834).
    if (this.ready && !this.serves(cmd)) return Promise.reject(namedError('not-served', cmd, ''));
    if (!this.ready) {
      // Before the first connection, the call waits for it; after a cut, it fails at once (the band says why).
      if (this.everOpen || this.stopped) {
        return Promise.reject(this.stopped ? this.conn.reason : t('remote.error.offline', { command: cmd }));
      }
      return new Promise<void>((go) => this.waiting.push(go)).then(() => this.invoke<T>(cmd, args, options));
    }
    const id = this.next++;
    return new Promise<T>((resolve, reject) => {
      this.pending.set(id, { cmd, resolve: resolve as (v: unknown) => void, reject, parts: [] });
      const call: Record<string, unknown> = { t: 'call', id, cmd };
      const body = bytesOf(args) ?? (Array.isArray(args) ? new Uint8Array(args) : null);
      if (body) {
        // The raw body first, in parts, then the call that says its length and its headers.
        const piece = MAX_MESSAGE - HEAD - 1;
        for (let at = 0; at < body.length; at += piece) this.send(frame(FRAME.body, id, body.subarray(at, at + piece)));
        call.args = {};
        call.body = body.length;
        call.headers = headersOf(options?.headers);
      } else {
        call.args = this.withChannels((args as Record<string, unknown>) ?? {});
      }
      this.send(JSON.stringify(call));
    });
  }

  /** The arguments, our channels given by their ids (`toJSON`), each one noted to hand its messages over. */
  private withChannels(args: Record<string, unknown>): Record<string, unknown> {
    for (const value of Object.values(args)) {
      if (value instanceof Channel && !this.channels.has(value.id)) {
        this.channels.set(value.id, { channel: value, json: false, resuming: false });
      }
    }
    return args;
  }

  private send(data: string | Uint8Array): void {
    this.socket?.send(data);
  }

  private connect(): void {
    this.timer = null;
    const socket = this.open(this.link.url);
    this.socket = socket;
    socket.binaryType = 'arraybuffer';
    let welcomed = false;
    let refusal: string | null = null;
    this.conn.retryAt = null;
    const device = this.link.device;
    socket.onopen = () => {
      // A browser's device proves itself (BC-2): never a token.
      // The protocol this build speaks, and the oldest server it speaks to (ESC-834): the server takes it by them.
      const spoken = { protocol: PROTOCOL, minProtocol: MIN_SERVER_PROTOCOL };
      if (device)
        socket.send(
          JSON.stringify({ t: 'prove', version: this.link.version, device: device.id, session: this.session ?? undefined, ...spoken }),
        );
      else
        socket.send(
          JSON.stringify({ t: 'hello', version: this.link.version, token: this.link.token, session: this.session ?? undefined, ...spoken }),
        );
    };
    socket.onmessage = (e) => {
      if (this.socket !== socket) return;
      const bytes = bytesOf(e.data);
      if (bytes) return this.binary(bytes);
      let m: Record<string, any>;
      try {
        m = JSON.parse(String(e.data));
      } catch {
        return;
      }
      if (!welcomed) {
        if (m.t === 'welcome' && serverTooOld(m.protocol)) {
          // A server too old for this client's protocol (ESC-834): refused here, as a server refuses a client too old.
          refusal = 'version';
          const serverVersion = typeof m.version === 'string' ? m.version : undefined;
          this.conn.reason = t('remote.error.serverTooOld', { server: serverVersion ?? '?', client: this.link.version });
          this.conn.refusal = {
            code: 'version',
            error: this.conn.reason,
            serverVersion,
            update: 'server',
            clientVersion: this.link.version,
          };
          socket.close(4004, 'protocol');
        } else if (m.t === 'welcome') {
          welcomed = true;
          this.welcome(m);
        } else if (m.t === 'challenge' && device && typeof m.challenge === 'string') {
          // The challenge of this connection signed by the device's key, once; a key that cannot sign closes it.
          const challenge = m.challenge;
          device.prove('connect', challenge).then(
            (signature) => {
              if (this.socket === socket) socket.send(JSON.stringify({ t: 'proof', challenge, signature }));
            },
            () => socket.close(4003, 'no proof'),
          );
        } else if (m.t === 'refused') {
          refusal = String(m.code ?? '');
          const serverVersion = typeof m.serverVersion === 'string' ? m.serverVersion : undefined;
          // A server of before the protocols (ESC-855) took a client at its exact version alone: it is the one to
          // update, once, whatever it says; this client is never told to update itself for it.
          const before = refusedBeforeProtocols(m);
          this.conn.reason = before
            ? t('remote.error.serverBeforeProtocols', { server: serverVersion ?? '?', client: this.link.version })
            : String(namedError(refusal, '', m.error ?? refusal));
          this.conn.refusal = {
            code: refusal,
            error: before ? this.conn.reason : String(m.error ?? ''),
            serverVersion,
            update: before ? 'server' : typeof m.update === 'string' ? m.update : undefined,
            clientVersion: this.link.version,
            revoked: m.revoked && typeof m.revoked === 'object' ? m.revoked : undefined,
            serverUpdate: serverUpdateOf(m),
            ...(before ? { beforeProtocols: true } : {}),
          };
        }
        return;
      }
      if (m.t === 'pong') return this.pong(Number(m.id));
      this.message(m);
    };
    socket.onerror = () => {};
    socket.onclose = () => {
      if (this.socket !== socket) return;
      this.socket = null;
      this.ready = false;
      this.stopPinging();
      if (this.everOpen && this.conn.lostAt === null) this.conn.lostAt = Date.now();
      // Every call left without its answer fails: never sent again (a command is not idempotent).
      for (const [, p] of this.pending) p.reject(t('remote.error.lost', { command: p.cmd }));
      this.pending.clear();
      for (const open of this.channels.values()) open.resuming = false;
      if (refusal && FINAL.has(refusal)) {
        this.stopped = true;
        this.conn.state = 'refused';
        for (const go of this.waiting.splice(0)) go();
        if (this.onRefused && this.conn.refusal) this.onRefused(this.conn.refusal);
        return;
      }
      this.conn.state = this.everOpen ? 'lost' : 'connecting';
      const delay = Math.max(this.delays[Math.min(this.tries, this.delays.length - 1)], this.holdUntil - Date.now());
      this.tries++;
      this.conn.tries = this.tries;
      this.conn.retryAt = Date.now() + delay;
      this.timer = setTimeout(() => void this.tryAgain(), delay);
    };
  }

  private welcome(m: Record<string, any>): void {
    const again = this.everOpen;
    this.session = typeof m.session === 'string' ? m.session : null;
    // This computer's only: a server does not choose what the window has its core play.
    this.desk = new Set(Array.isArray(m.desk) ? m.desk.filter((c: unknown) => typeof c === 'string' && DESK_COMMANDS.has(c)) : []);
    // What it serves this connection (ESC-834): what it does not, the window hides.
    const served = Array.isArray(m.served) ? m.served.filter((c: unknown): c is string => typeof c === 'string') : null;
    this.served = served ? new Set(served) : null;
    this.conn.served = served;
    this.ready = true;
    this.everOpen = true;
    this.tries = 0;
    this.conn.state = 'open';
    this.conn.reason = '';
    this.conn.refusal = null;
    this.conn.problem = null;
    this.conn.tries = 0;
    this.conn.retryAt = null;
    this.conn.lostAt = null;
    this.conn.machine = m.machine && typeof m.machine === 'object' ? m.machine : null;
    // A server's secrets are in a file of its data, not in a keychain (ESC-514).
    this.conn.secretsInFile = m.secretsInFile === true;
    // A session taken again: the events of the state it missed (ESC-538).
    this.conn.missed = again && typeof m.missed === 'number' ? m.missed : null;
    if (again) {
      // The terminals from where they stopped (the channels of the state are not resumed: it is read again).
      const channels = [...this.channels.entries()]
        .filter(([, open]) => !open.json)
        .map(([id, open]) => {
          open.resuming = true;
          return { channel: id, after: open.last ?? null };
        });
      if (channels.length) this.send(JSON.stringify({ t: 'resume', channels }));
      this.tellStale();
    }
    for (const go of this.waiting.splice(0)) go();
    this.startPinging();
  }

  /** The way there and back measured every `PING_EVERY`; a socket whose ping waits past `PING_WAIT` is closed (cut). */
  private startPinging(): void {
    this.stopPinging();
    const ping = () => {
      const now = Date.now();
      for (const sent of this.pingSent.values()) {
        if (now - sent > PING_WAIT) {
          this.socket?.close(4001, 'silent');
          return;
        }
      }
      const id = ++this.pingId;
      this.pingSent.set(id, now);
      this.send(JSON.stringify({ t: 'ping', id }));
    };
    ping();
    this.pinger = setInterval(ping, PING_EVERY);
  }

  private stopPinging(): void {
    if (this.pinger) clearInterval(this.pinger);
    this.pinger = null;
    this.pingSent.clear();
  }

  private pong(id: number): void {
    const sent = this.pingSent.get(id);
    if (sent === undefined) return;
    this.pingSent.delete(id);
    this.conn.latency = Date.now() - sent;
  }

  private tellStale(): void {
    for (const f of this.stale) {
      try {
        f();
      } catch (e) {
        console.error(e);
      }
    }
  }

  private message(m: Record<string, any>): void {
    switch (m.t) {
      case 'reply': {
        const p = this.pending.get(m.id);
        if (!p) return;
        this.pending.delete(m.id);
        if (m.error !== undefined) p.reject(m.code ? namedError(m.code, p.cmd, m.error) : m.error);
        else p.resolve(m.ok ?? null);
        return;
      }
      case 'channel': {
        const open = this.channels.get(m.channel);
        if (!open) return;
        open.json = true;
        open.channel.onmessage(m.data);
        return;
      }
      case 'mark': {
        const open = this.channels.get(m.channel);
        if (open) open.last = Number(m.end);
        return;
      }
      case 'lost': {
        const open = this.channels.get(m.channel);
        if (!open) return;
        const lost = Number(m.bytes);
        if (open.last !== undefined) open.last += lost;
        const text = `\r\n\x1b[2m${t('remote.term.lost', { size: fSize(lost) })}\x1b[0m\r\n`;
        open.channel.onmessage(own(new TextEncoder().encode(text)));
        return;
      }
      case 'resumed': {
        const open = this.channels.get(m.channel);
        if (!open) return;
        open.resuming = false;
        if (m.gone) this.channels.delete(m.channel);
        return;
      }
      case 'gap':
        return this.resume(m.channel);
      case 'resync':
        return this.tellStale();
      case 'host':
        // The window's own connection alone: another space's (a pile, « Partout », ESC-539) is told by its glance,
        // named by its space, never as the space the window is on.
        if (this.conn !== connection) return;
        for (const f of hostListeners) {
          try {
            f(m.event);
          } catch (e) {
            console.error(e);
          }
        }
        return;
      default:
        return;
    }
  }

  /** The terminal of `channel` asked again from the end of the last bytes received. */
  private resume(channel: number): void {
    const open = this.channels.get(channel);
    if (!open || open.resuming) return;
    open.resuming = true;
    this.send(JSON.stringify({ t: 'resume', channels: [{ channel, after: open.last ?? null }] }));
  }

  private binary(bytes: Uint8Array): void {
    if (bytes.length < HEAD) return;
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const kind = bytes[0];
    const id = Number(view.getBigUint64(1));
    const rest = bytes.subarray(HEAD);
    if (kind === FRAME.reply || kind === FRAME.replyPart) {
      const p = this.pending.get(id);
      if (!p) return;
      p.parts.push(rest.slice());
      if (kind === FRAME.replyPart) return;
      this.pending.delete(id);
      const size = p.parts.reduce((n, b) => n + b.length, 0);
      const all = new Uint8Array(size);
      let at = 0;
      for (const b of p.parts) {
        all.set(b, at);
        at += b.length;
      }
      p.resolve(all.buffer);
      return;
    }
    const open = this.channels.get(id);
    if (!open) return;
    if (kind === FRAME.channel) {
      open.channel.onmessage(own(rest));
      return;
    }
    if (kind !== FRAME.term || rest.length < 8) return;
    const end = Number(new DataView(rest.buffer, rest.byteOffset, 8).getBigUint64(0));
    const data = rest.subarray(8);
    const start = end - data.length;
    const last = open.last ?? start;
    if (end <= last) {
      // Had already: a resume overlapping what came.
      open.last = last;
      return;
    }
    if (start > last) {
      // A hole (the core dropped some for a slow reading): resumed from where it stands; nothing shown out of order.
      if (!open.resuming) this.resume(id);
      return;
    }
    open.last = end;
    open.channel.onmessage(own(data.subarray(last - start)));
  }
}

function frame(kind: number, id: number, bytes: Uint8Array): Uint8Array {
  const out = new Uint8Array(HEAD + bytes.length);
  out[0] = kind;
  new DataView(out.buffer).setBigUint64(1, BigInt(id));
  out.set(bytes, HEAD);
  return out;
}

function headersOf(headers?: HeadersInit): Record<string, string> {
  if (!headers) return {};
  if (typeof Headers !== 'undefined' && headers instanceof Headers) return Object.fromEntries(headers.entries());
  if (Array.isArray(headers)) return Object.fromEntries(headers);
  return { ...(headers as Record<string, string>) };
}

// ---------- the one this window runs on ----------

declare global {
  interface Window {
    __ESCOUADE_REMOTE__?: RemoteLink;
  }
}

/** The page `escouade-server --browser` serves (BC-2): its mark, put there by the server; never Tauri's absence. */
export const served = servedPage();

/** A command of this computer's own core, whichever core the window speaks to (its servers, its tunnel). In the
 * browser's page there is no such core: refused, and said (BC-2). */
export function local<T>(cmd: string, args?: Args, options?: Options): Promise<T> {
  if (served) return refuseDesk<T>(cmd);
  return ipcInvoke<T>(cmd, args, options);
}

/** The WebSocket of the API the page was served by (BC-2): the same host, `wss` under https. */
export function pageSocketUrl(loc: Pick<Location, 'protocol' | 'host'> = location): string {
  return `${loc.protocol === 'https:' ? 'wss' : 'ws'}://${loc.host}/remote`;
}

const given = typeof window !== 'undefined' && !served ? window.__ESCOUADE_REMOTE__ : undefined;
/** In Escouade's window (not in the tests of the components, which have no Tauri; never in the browser's build). */
const inTauri = !import.meta.env.ESCOUADE_WEB && typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

let remote: RemoteTransport | null = given ? new RemoteTransport(given) : null;
/** The transport is chosen: calls go straight to it, without waiting. In the browser's page, once it is paired. */
let decided = !served && (!!given || !inTauri);
const stale: (() => void)[] = [];

/** The space this window was opened on (ESC-539: a space's own window), none for the main window. */
export const windowSpace: string | null =
  typeof window !== 'undefined' && typeof location !== 'undefined' ? new URLSearchParams(location.search).get('space') : null;

/** The link of a server the window is on, asked of this computer's core (ESC-537). */
async function serverLink(): Promise<RemoteLink | null> {
  return (await ipcInvoke<RemoteLink | null>('server_link', windowSpace ? { space: windowSpace } : undefined)) ?? null;
}

/** The e2e of the cut close the socket as a cut would. */
function exposeDrop(): void {
  (window as unknown as { __escouadeRemote?: { drop(holdMs?: number): void } }).__escouadeRemote = {
    drop: (holdMs?: number) => remote?.drop(holdMs),
  };
}

/** The browser's page, once paired: what puts its transport in place (`attachRemote`). */
let attached: ((t: RemoteTransport) => void) | null = null;

/** Settled once the window knows which core it speaks to: this computer's, or a server's through its tunnel; in the
 * browser's page, its server's once the page is paired. */
const started: Promise<void> = served
  ? new Promise<void>((resolve) => {
      attached = (t) => {
        remote = t;
        decided = true;
        for (const f of stale) t.onStale(f);
        exposeDrop();
        resolve();
      };
    })
  : given || !inTauri
    ? Promise.resolve()
    : serverLink()
        .then((link) => {
          decided = true;
          if (!link) return;
          remote = new RemoteTransport(link, undefined, undefined, undefined, serverLink);
          for (const f of stale) remote.onStale(f);
          exposeDrop();
        })
        .catch((e) => {
          decided = true;
          console.error('server_link', e);
        });

/**
 * The browser's page puts its transport in place, once paired (`browser-client.svelte.ts`): the calls that waited go.
 * A second time (paired again after a revocation), the page is read again from the server instead: its state is
 * another device's.
 */
export function attachRemote(t: RemoteTransport): boolean {
  if (!attached) return false;
  const go = attached;
  attached = null;
  go(t);
  return true;
}

/** Calls the command `cmd` of the core, as Tauri's `invoke` does, on the transport of this window. */
export function invoke<T>(cmd: string, args?: Args, options?: Options): Promise<T> {
  if (remote) return remote.invoke<T>(cmd, args, options);
  if (decided) return ipcInvoke<T>(cmd, args, options);
  return started.then(() => (remote ? remote.invoke<T>(cmd, args, options) : ipcInvoke<T>(cmd, args, options)));
}

/** `f` is called when the state the window holds is to be read again whole (never on the IPC, which loses nothing). */
export function onStale(f: () => void): () => void {
  if (remote) return remote.onStale(f);
  stale.push(f);
  return () => {
    const i = stale.indexOf(f);
    if (i >= 0) stale.splice(i, 1);
  };
}

/** Whether this window runs on the remote API (the e2e of the cut close its socket: `drop`). */
export function remoteTransport(): RemoteTransport | null {
  return remote;
}

/** Settled once the transport is chosen. */
export const transportReady = started;

if (remote) exposeDrop();
