// The team server the end-to-end tests start: `escouade-team-server` built with the feature `test-support`, whose hidden
// command `test-team` makes their team (ESC-862). A binary without it is built again: the app's `tauri build` makes one,
// the server being a default member of the workspace.

import { execFileSync, spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

/** Whether `bin` is a team server the tests can make a team with (`test-team` known to it). */
export function hasTestTeam(bin: string): boolean {
  return fs.existsSync(bin) && spawnSync(bin, ['help', 'test-team'], { stdio: 'ignore' }).status === 0;
}

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const BIN = path.join(ROOT, 'src-tauri', 'target', 'debug', `escouade-team-server${process.platform === 'win32' ? '.exe' : ''}`);

async function freePort(): Promise<number> {
  const base = Number(process.env.ESCOUADE_PORT_BASE ?? 0);
  if (base) return base + 8;
  return new Promise((resolve) => {
    const s = net.createServer();
    s.listen(0, '127.0.0.1', () => {
      const port = (s.address() as net.AddressInfo).port;
      s.close(() => resolve(port));
    });
  });
}

export interface RunningTeamServer {
  host: string;
  /** Its data folder: the base, the files. */
  dir: string;
  /** The line of its log that takes it, while it has no owner (MT-2). */
  claimLine(): string;
  stop(): Promise<void>;
}

/**
 * A new team server, with no team and no owner, on this machine: its binary built when it is not there. `args` are options
 * of `serve` (its bounds, MT-9). `anyoneCreates`: its policy lets every account create a team, set before it starts by the
 * hidden command `test-open`.
 */
export async function startTeamServer(
  prefix: string,
  { args = [], anyoneCreates = false }: { args?: string[]; anyoneCreates?: boolean } = {},
): Promise<RunningTeamServer> {
  if (!fs.existsSync(BIN) || (anyoneCreates && !hasTestTeam(BIN))) {
    execFileSync('cargo', ['build', '-p', 'escouade-team-server', '--features', 'test-support'], {
      cwd: path.join(ROOT, 'src-tauri'),
      stdio: 'inherit',
    });
  }
  const dir = fs.mkdtempSync(path.join(process.env.TEMP ?? process.env.TMPDIR ?? '/tmp', prefix));
  const host = `127.0.0.1:${await freePort()}`;
  if (anyoneCreates) execFileSync(BIN, ['test-open', '--data', dir], { stdio: 'pipe' });
  const child = spawn(BIN, ['serve', '--data', dir, '--listen', host, ...args], { stdio: ['ignore', 'pipe', 'pipe'] });
  let said = '';
  for (const out of [child.stdout, child.stderr]) out?.on('data', (d: Buffer) => (said += d.toString()));
  const stop = async () => {
    if (child.pid && child.exitCode === null) {
      const gone = new Promise((r) => child.once('exit', r));
      child.kill();
      await Promise.race([gone, new Promise((r) => setTimeout(r, 5000))]);
    }
    fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
  };
  for (let i = 0; i < 100; i++) {
    try {
      if ((await fetch(`http://${host}/healthz`)).ok)
        // eslint-disable-next-line no-control-regex
        return { host, dir, stop, claimLine: () => /Code de prise : [A-Z0-9-]+/.exec(said.replace(/\x1b\[[0-9;]*m/g, ''))?.[0] ?? '' };
    } catch {
      // Not up yet.
    }
    await new Promise((r) => setTimeout(r, 100));
  }
  await stop();
  throw new Error(`escouade-team-server did not answer on ${host}`);
}

/** `host` as a far server: a relay on this machine that holds each send to it `ms` back, in order; its answers come at once. */
export async function slowRelay(host: string, ms: number): Promise<{ host: string; close(): void }> {
  const [address, port] = host.split(':');
  const relay = net.createServer((from) => {
    const to = net.connect(Number(port), address);
    from.on('data', (sent) => setTimeout(() => to.writable && to.write(sent), ms));
    to.pipe(from);
    for (const [one, other] of [
      [from, to],
      [to, from],
    ]) {
      one.on('close', () => other.destroy());
      one.on('error', () => other.destroy());
    }
  });
  await new Promise<void>((up) => relay.listen(0, '127.0.0.1', up));
  return { host: `127.0.0.1:${(relay.address() as net.AddressInfo).port}`, close: () => void relay.close() };
}
