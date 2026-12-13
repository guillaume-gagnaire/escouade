import { servedPage } from './poste';

/**
 * Where the window stands with the core (ESC-495): `local` on Tauri's IPC (it never loses it), else the remote API's
 * WebSocket, opening, open, lost (a new try is under way) or refused (the tries stopped: `reason` says why). The band
 * `ConnectionBand` reads it; `transport.ts` writes it.
 *
 * `secretsInFile` (ESC-514): the core the window speaks to keeps its secrets in a file of its data readable by its owner
 * alone, not in a keychain (an `escouade-server`, which its `welcome` says): where a secret is given, the window says so.
 *
 * On a server (ESC-537, « Se connecter à un serveur »): `server` is the one the window is on (its name, its SSH host,
 * its machine), `latency` the last way there and back, `lostAt` when the connection went, `tries` and `retryAt` the
 * tries since and when the next one comes, `refusal` what the server answered when it stopped them (a revoked token
 * says when and by whom; another version says which side to update), `problem` why the tunnel itself stopped.
 *
 * `serverUpdate` (ESC-515), in a refusal of the versions and its problem, when the server is the one to update: how to
 * put it at this window's version, `command` (`escouade-server update --to <version>`, run on it: it checks the
 * signature and waits for the turns) or `image` (a new image of its container), with what to run.
 */
export type ConnectionState = 'local' | 'connecting' | 'open' | 'lost' | 'refused';

/** The machine a core runs on (`remoteapi::proto::Machine`): its name, its account, its system (ESC-733; none from a server of before). */
export interface Machine {
  host: string;
  user: string;
  os?: 'windows' | 'mac' | 'linux';
}

/** A server the window may be on, as this computer knows it (`servers::ServerView`). */
export interface ServerInfo {
  id: string;
  name: string;
  /** The SSH host as typed back, or the https address of a server reached by it (EX-3). */
  ssh: string;
  /** A server reached by its https address (EX-3), not by SSH: its fingerprint pinned when it serves its own
   * certificate. */
  https?: { url: string; fingerprint?: string; deviceId?: string };
  host: string;
  remotePort: number;
  device: string;
  version?: string;
  machine?: Machine;
  lastSeen?: number;
  problem?: ServerProblem;
  active: boolean;
}

/** How to put a server at the client's version (`remoteapi::proto::ServerUpdate`, ESC-515). */
export interface ServerUpdate {
  /** `coolify` (ESC-1): a new image too, that Coolify's button pulls; no command. */
  how: 'command' | 'image' | 'coolify';
  command: string;
}

/**
 * The fallback when the server's SSH refuses a forward to a Unix socket (`AllowStreamLocalForwarding no`, ESC-706):
 * its service on a port, run on the server; the tunnel then goes to the port.
 */
export const SOCKET_FALLBACK = 'sh install.sh --port 46480';

/** What went wrong with a server (`servers::Problem`, `docs/SERVER-UX.md` § 3). */
export type ServerProblem =
  | { kind: 'policy'; message: string }
  | { kind: 'unreachable'; why: string; output: string; command: string }
  | { kind: 'hostKey'; changed: boolean; output: string; command: string }
  | { kind: 'noEscouade'; output: string; command: string }
  | { kind: 'code'; reason: string; message: string }
  | { kind: 'version'; server: string; client: string; update: string; serverUpdate?: ServerUpdate; beforeProtocols?: boolean }
  | { kind: 'revoked'; revoked?: { device: string; at: number; by?: string } }
  | { kind: 'refused'; code: string; message: string };

/** What the server answered when it stopped the tries. */
export interface Refusal {
  code: string;
  error: string;
  serverVersion?: string;
  update?: string;
  /** This window's version, as it said it. */
  clientVersion?: string;
  revoked?: { device: string; at: number; by?: string };
  /** For the server to update: how (ESC-515). */
  serverUpdate?: ServerUpdate;
  /** A refusal of the versions by a server of before the protocols (ESC-855): it is the one to update, once. */
  beforeProtocols?: boolean;
}

/** How a connection to a core stands: the window's (`connection`), or a space's own (ESC-539). */
export interface Connection {
  state: ConnectionState;
  reason: string;
  secretsInFile: boolean;
  server: ServerInfo | null;
  machine: Machine | null;
  latency: number | null;
  lostAt: number | null;
  tries: number;
  retryAt: number | null;
  refusal: Refusal | null;
  problem: ServerProblem | null;
  /** The events of the state the session missed during the last cut (ESC-538); null without one. */
  missed: number | null;
  /** The commands the core serves this connection, as its `welcome` said them (ESC-834); null: all of them (the IPC,
   * or a server of before, which does not say). What is not here, the window hides rather than fail on it. */
  served: string[] | null;
}

const fresh = (): Connection => ({
  state: 'local',
  reason: '',
  secretsInFile: false,
  server: null,
  machine: null,
  latency: null,
  lostAt: null,
  tries: 0,
  retryAt: null,
  refusal: null,
  problem: null,
  missed: null,
  served: null,
});

export const connection = $state<Connection>(fresh());

/** A connection of its own, for another space the window reads (its pile, « Partout »). */
export function connectionOf(): Connection {
  const c = $state<Connection>({ ...fresh(), state: 'connecting' });
  return c;
}

/** Whether the core of `conn` serves `cmd` (ESC-834): a gesture whose command it does not serve is hidden or disabled,
 * never offered to fail. Unknown (the IPC, a server of before): served. */
export function serves(conn: Pick<Connection, 'served'>, cmd: string): boolean {
  return !conn.served || conn.served.includes(cmd);
}

/** The window is on a server (not this computer's core). */
export const onServer = (): boolean => connection.server !== null;

/** This page is the one `escouade-server --browser` serves (BC-2): its core is the server's, from the start. */
let inPage = servedPage();

/**
 * The tests' own: the interface taken for the page a server serves (or not), its calls left on the test's IPC. What it
 * was, to put back.
 */
export function setInBrowserPage(on: boolean): boolean {
  const before = inPage;
  inPage = on;
  return before;
}

/** The interface is the page a server serves, in a browser (BC-3, ESC-714). */
export const inBrowserPage = (): boolean => inPage;

/**
 * The core is on another machine than the one the interface is shown on (BC-3, ESC-714): a server the window is on, or
 * the server whose page this is. What changes machines (the folders, the files sent and received, the clipboard, the
 * links, the notifications) goes by it.
 */
export const coreElsewhere = (): boolean => connection.server !== null || inPage;

/**
 * The machine of the core, as the interface names it where things change machines: the space of a server (its name,
 * its host), or, in the page, the server's machine its `welcome` said (its name, `user@host`), else the page's address.
 * Null when the core is this machine's.
 */
export function coreMachine(): { name: string; host: string } | null {
  if (connection.server) return { name: connection.server.name, host: connection.server.host };
  if (!inPage) return null;
  const m = connection.machine;
  const here = typeof location !== 'undefined' ? location.host : '';
  return { name: m?.host || here, host: m ? `${m.user}@${m.host}` : here };
}
