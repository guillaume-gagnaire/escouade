// `escouade-server` for the e2e (ESC-514, docs/REMOTE.md « Le mode serveur »): the core without a window started on a
// data folder of its own, a device paired by `escouade-server pair`, and a local forward to its API (what `ssh -L` is
// for a client of a VPS), which the desktop app's window then speaks to (`ESCOUADE_REMOTE_URL`).

import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { endTree } from './proctree';

/**
 * Ends an `escouade-server` of the test and all it started (its agents' fake CLIs, their terminals, orphans included), by
 * their pids and never by a program's name, and waits until they are gone (ESC-522): what `taskkill /T` alone missed or
 * left dying could hold a port or a folder of the next test.
 */
async function endServer(child: ChildProcess, at: number, exitedAt: () => number | null) {
  const pid = child.pid;
  if (!pid) return;
  // Linux and macOS (the browser's e2e, ESC-717): SIGTERM, its clean stop that ends its agents and terminals, then
  // SIGKILL if it is still there after 30 s. Waited for, so that its port and its folder are free for the next test.
  if (process.platform !== 'win32') {
    if (exitedAt() !== null) return;
    child.kill('SIGTERM');
    for (const deadline = Date.now() + 30_000; exitedAt() === null && Date.now() < deadline;) await wait(100);
    if (exitedAt() === null) {
      console.warn(`escouade-server ${pid} still there 30 s after SIGTERM: SIGKILL`);
      child.kill('SIGKILL');
      for (const deadline = Date.now() + 10_000; exitedAt() === null && Date.now() < deadline;) await wait(100);
    }
    return;
  }
  const { left, said } = await endTree(
    () => ({ pid, at, exitedAt: exitedAt() }),
    () => false,
    120_000,
  );
  if (left.length) {
    console.warn(
      `processes of escouade-server still there 120 s after it was ended: ${left.map((p) => p.pid).join(', ')}; taskkill: ${said}`,
    );
  }
}

export interface Server {
  /** Its data folder. */
  data: string;
  /** Its port, on 127.0.0.1. */
  port: number;
  /** The port of the local forward to it. */
  forward: number;
  /** The address of its API, through the forward. */
  url: string;
  /** The token of the device paired for the test. */
  token: string;
  /** What it wrote on its standard output, its log. */
  log: () => string;
  /** Stops it (and the forward). */
  stop: () => Promise<void>;
}

/** The program, beside the app's. */
export function serverProgram(appExe: string): string {
  return path.join(path.dirname(appExe), `escouade-server${path.extname(appExe)}`);
}

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** `escouade-server <args>` run to its end: its standard output. */
export function serverCommand(program: string, args: string[], env: NodeJS.ProcessEnv): string {
  return execFileSync(program, args, { env, encoding: 'utf8', timeout: 60_000 });
}

/** A local forward of `listen` (0: a free port) to 127.0.0.1:`to`, as `ssh -L` gives: its port and its end. */
export function forward(listen: number, to: number): Promise<{ port: number; close: () => void }> {
  const sockets = new Set<net.Socket>();
  const server = net.createServer((client) => {
    const upstream = net.connect({ host: '127.0.0.1', port: to });
    for (const s of [client, upstream]) {
      sockets.add(s);
      s.on('close', () => sockets.delete(s));
      s.on('error', () => {
        client.destroy();
        upstream.destroy();
      });
    }
    client.pipe(upstream);
    upstream.pipe(client);
  });
  return new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(listen, '127.0.0.1', () => {
      const port = (server.address() as net.AddressInfo).port;
      resolve({
        port,
        close: () => {
          for (const s of sockets) s.destroy();
          server.close();
        },
      });
    });
  });
}

/** The first message of the server to `message`, sent first on a new WebSocket to `url`. */
export function firstAnswer(url: string, message: unknown): Promise<Record<string, any>> {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(url);
    const timer = setTimeout(() => {
      ws.close();
      reject(new Error(`no answer from ${url} in 20 s`));
    }, 20_000);
    ws.onopen = () => ws.send(JSON.stringify(message));
    ws.onmessage = (e) => {
      clearTimeout(timer);
      ws.close();
      resolve(JSON.parse(String(e.data)));
    };
    ws.onerror = () => {
      clearTimeout(timer);
      reject(new Error(`the WebSocket to ${url} failed`));
    };
  });
}

/** The log `out` from its byte `from` on: what the process started then wrote. */
function ownLog(out: string, from: number): () => string {
  return () => (fs.existsSync(out) ? fs.readFileSync(out).subarray(from).toString('utf8') : '');
}

/** An `escouade-server` started, not paired yet (ESC-537: the client pairs it itself, through a fake `ssh`). */
export interface BareServer {
  data: string;
  port: number;
  log: () => string;
  stop: () => Promise<void>;
}

/**
 * `escouade-server` started on `data` (its settings.json written already) with `env`, on `port` (0: a free one), ready.
 * With `socket` (ESC-706, Unix only), on that Unix socket instead: `port` is then 0.
 */
export async function startBareServer(
  program: string,
  data: string,
  env: NodeJS.ProcessEnv,
  port: number,
  socket?: string,
): Promise<BareServer> {
  if (!fs.existsSync(program)) throw new Error(`build the server first: cargo build --bin escouade-server (missing ${program})`);
  // Its own log (ESC-539: two servers of one test each read their own « ready » line).
  const out = path.join(data, '..', `${path.basename(data)}-stdout.log`);
  // Its own part of the file: a server started again on the same data appends to it, and the « ready » line of the one
  // before is not this one's (ESC-703: read as ready before it was, or when it did not start at all).
  const from = fs.existsSync(out) ? fs.statSync(out).size : 0;
  const fd = fs.openSync(out, 'a');
  const at = Date.now();
  const listen = socket ? ['--socket', socket] : ['--port', String(port)];
  const child: ChildProcess = spawn(program, ['run', '--data-dir', data, ...listen], { env, stdio: ['ignore', fd, fd] });
  fs.closeSync(fd);
  let exited: string | null = null;
  let exitedAt: number | null = null;
  child.on('exit', (code) => {
    exited = `exit code ${code}`;
    exitedAt = Date.now();
  });
  const log = ownLog(out, from);
  const stop = async () => {
    await endServer(child, at, () => exitedAt);
  };
  for (const deadline = Date.now() + 90_000; Date.now() < deadline;) {
    const ready = /ready: remote API on wss?:\/\/127\.0\.0\.1:(\d+)\//.exec(log());
    if (ready) return { data, port: Number(ready[1]), log, stop };
    if (socket && /ready: remote API on the socket /.test(log())) return { data, port: 0, log, stop };
    if (exited) throw new Error(`escouade-server stopped as it started (${exited}):\n${log()}`);
    await wait(200);
  }
  await stop();
  throw new Error(`escouade-server not ready in 90 s:\n${log()}`);
}

/**
 * `escouade-server` started on `data` (its settings.json written already) with `env`, ready; a device paired through a
 * local forward to it. `ports`: its own and the forward's (0: free ones).
 */
export async function startServer(
  program: string,
  data: string,
  env: NodeJS.ProcessEnv,
  ports: { server: number; forward: number },
): Promise<Server> {
  if (!fs.existsSync(program)) throw new Error(`build the server first: cargo build --bin escouade-server (missing ${program})`);
  const out = path.join(data, '..', 'server-stdout.log');
  // Its own part of the file: a server started again on the same data appends to it, and the « ready » line of the one
  // before is not this one's (ESC-703: read as ready before it was, or when it did not start at all).
  const from = fs.existsSync(out) ? fs.statSync(out).size : 0;
  const fd = fs.openSync(out, 'a');
  const at = Date.now();
  const child: ChildProcess = spawn(program, ['run', '--data-dir', data, '--port', String(ports.server)], {
    env,
    stdio: ['ignore', fd, fd],
  });
  fs.closeSync(fd);
  let exited: string | null = null;
  let exitedAt: number | null = null;
  child.on('exit', (code) => {
    exited = `exit code ${code}`;
    exitedAt = Date.now();
  });
  const log = ownLog(out, from);
  const kill = async () => {
    await endServer(child, at, () => exitedAt);
  };
  let tunnel: { port: number; close: () => void } | null = null;
  try {
    // Ready when its log says where its API is.
    let port = 0;
    for (const deadline = Date.now() + 90_000; Date.now() < deadline;) {
      const ready = /ready: remote API on wss?:\/\/127\.0\.0\.1:(\d+)\//.exec(log());
      if (ready) {
        port = Number(ready[1]);
        break;
      }
      if (exited) throw new Error(`escouade-server stopped as it started (${exited}):\n${log()}`);
      await wait(200);
    }
    if (!port) throw new Error(`escouade-server not ready in 90 s:\n${log()}`);
    tunnel = await forward(ports.forward, port);
    const url = `ws://127.0.0.1:${tunnel.port}/remote`;
    // A device paired as the user does: the code `pair` prints, given through the forward.
    const printed = serverCommand(program, ['pair', '--data-dir', data], env);
    const code = /([A-Z2-9]{4}-[A-Z2-9]{4})/.exec(printed)?.[1];
    if (!code) throw new Error(`escouade-server pair printed no code:\n${printed}`);
    const paired = await firstAnswer(url, { t: 'pair', code, name: 'Poste de test' });
    if (paired.t !== 'paired' || typeof paired.token !== 'string') {
      throw new Error(`the pairing was refused: ${JSON.stringify(paired)}`);
    }
    const opened = tunnel;
    return {
      data,
      port,
      forward: opened.port,
      url,
      token: paired.token,
      log,
      stop: async () => {
        opened.close();
        await kill();
      },
    };
  } catch (e) {
    tunnel?.close();
    await kill();
    throw e;
  }
}

/**
 * A server known by SSH, as a version before EX-1 (ESC-873) added it through « Se connecter à un serveur » (its SSH
 * host, then the code typed or got by « le lancer d'ici par SSH »): the core's commands of that dialog, which stay until
 * EX-6 for the servers known that way, called from the page; then the window on it, as the dialog did. « Ajouter un
 * serveur » no longer takes an SSH host: this is how the e2e of the servers keep one known by SSH.
 */
export async function knownOverSsh(
  page: import('@playwright/test').Page,
  host: string,
  name: string,
  opts: { port?: number; code?: () => string; open?: boolean } = {},
): Promise<string> {
  const code = opts.code?.();
  const id = await page.evaluate(
    async ({ host, name, port, code }) => {
      const invoke = (window as any).__TAURI_INTERNALS__.invoke;
      const attempt = await invoke('server_attempt', { host, remotePort: port ?? null, existing: null });
      if (attempt.outcome !== 'ok') throw new Error(`server_attempt: ${JSON.stringify(attempt.problem)}`);
      let typed = code;
      if (!typed) {
        const got = await invoke('server_code_over_ssh', { attempt: attempt.value.attempt });
        if (got.outcome !== 'ok') throw new Error(`server_code_over_ssh: ${JSON.stringify(got.problem)}`);
        typed = got.value as string;
      }
      const paired = await invoke('server_pair', { attempt: attempt.value.attempt, code: typed, name, device: attempt.value.device });
      if (paired.outcome !== 'ok') throw new Error(`server_pair: ${JSON.stringify(paired.problem)}`);
      return paired.value as string;
    },
    { host, name, port: opts.port, code },
  );
  if (opts.open !== false) {
    const opened = await page.evaluate((id) => (window as any).__TAURI_INTERNALS__.invoke('server_open', { id }), id);
    if (opened.outcome !== 'ok') throw new Error(`server_open: ${JSON.stringify(opened.problem)}`);
    await page.evaluate(() => setTimeout(() => location.reload(), 0));
  }
  return id;
}
