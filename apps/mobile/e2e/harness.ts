// The phone's e2e (MO-1): an `escouade-server` (its debug build) started on a data folder of the test's, with the fake
// `claude`, a device paired as the phone will be (`escouade-server pair`, then its code); and a local forward to its API
// that stands for the phone's tunnel (`127.0.0.1:<port>`, octet for octet) while the WebView is a browser's page. It
// takes the page's Origin off (`http://127.0.0.1:<port>`): on the loopback the core refuses every page's Origin but
// its own window's, the phone's WebView's included (`remoteapi::proto::PHONE_ORIGINS`, taken through the tunnel alone).

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { startBareServer, type BareServer } from '../../../tests/e2e/server';
import {
  agentSaying,
  apiClient,
  demoSpace,
  makeProject,
  pairPhone,
  phoneForward,
  prepareServer,
  ROOT,
  stoppedAgent as stopAgent,
} from '../scripts/local-space.mjs';

export { ROOT };
const EXE = process.platform === 'win32' ? '.exe' : '';
/** The core without a window: built before the e2e (`cargo build --bin escouade-server`). */
export const SERVER = process.env.ESCOUADE_E2E_SERVER ?? path.join(ROOT, 'src-tauri', 'target', 'debug', `escouade-server${EXE}`);

/** The ports of this worktree (ESCOUADE_PORT_BASE): the page on base + 5. */
export const BASE = Number(process.env.ESCOUADE_PORT_BASE ?? 0);
export const PAGE_PORT = BASE ? BASE + 5 : 4174;

/** A space of the test: its server, the address the phone speaks to and its token. */
export interface TestSpace {
  server: BareServer;
  /** The phone's address of its API: through the forward that stands for the tunnel. */
  url: string;
  token: string;
  /** A folder of the test's: its repository, its fake `claude`'s files. */
  root: string;
  /** The forward's address, as the phone types it with a code (`127.0.0.1:<port>`, MO-4). */
  address: string;
  /** A new pairing code of the server (`escouade-server pair`), as the user reads it on the server. */
  pairCode(): string;
  /** A command of the core, as a client of the API of its own calls it. */
  call<T = unknown>(cmd: string, args?: Record<string, unknown>): Promise<T>;
  /** Cut: the forward closed (the server goes on), as a tunnel that falls. */
  cut(): void;
  /** Back after a cut: the forward listens again on its port (MO-5). */
  restore(): Promise<void>;
  stop(): Promise<void>;
}

/**
 * The test's folder removed: under Windows, a process just stopped (the server, its fake `claude`) holds its files a
 * moment longer. Tried for 15 s; left for the system's cleaning after that, never a failure of the test.
 */
async function removeLater(dir: string): Promise<void> {
  for (const deadline = Date.now() + 15_000; ;) {
    try {
      fs.rmSync(dir, { recursive: true, force: true });
      return;
    } catch (e) {
      if (Date.now() > deadline) {
        console.warn(`left behind: ${dir} (${String(e)})`);
        return;
      }
      await new Promise((r) => setTimeout(r, 500));
    }
  }
}

/** What a test asks of its space: `policies`, those of the server's machine (the debug build's `ESCOUADE_TEST_POLICIES`). */
export interface SpaceOptions {
  policies?: Record<string, unknown>;
}

/** A space of the test: its server started, a phone paired, its forward. */
export async function startSpace(o: SpaceOptions = {}): Promise<TestSpace> {
  if (!fs.existsSync(SERVER)) throw new Error(`build the server first: cargo build --bin escouade-server (missing ${SERVER})`);
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'escouade-mobile-e2e-'));
  const { data, env } = prepareServer(root);
  if (o.policies) {
    const file = path.join(root, 'policies.json');
    fs.writeFileSync(file, JSON.stringify(o.policies));
    (env as Record<string, string>).ESCOUADE_TEST_POLICIES = file;
  }
  const server = await startBareServer(SERVER, data, env, 0);
  let forward: Awaited<ReturnType<typeof phoneForward>> | null = null;
  let api: Awaited<ReturnType<typeof apiClient>> | null = null;
  try {
    forward = await phoneForward(0, server.port);
    const token = await pairPhone(SERVER, data, env, server.port);
    api = await apiClient(`ws://127.0.0.1:${server.port}/remote`, token);
    let fwd = forward;
    const own = api;
    return {
      server,
      url: `ws://127.0.0.1:${fwd.port}/remote`,
      token,
      address: `127.0.0.1:${fwd.port}`,
      pairCode: () => {
        const printed = execFileSync(SERVER, ['pair', '--data-dir', data], { env, encoding: 'utf8', timeout: 60_000 });
        const code = /([A-Z2-9]{4}-[A-Z2-9]{4})/.exec(printed)?.[1];
        if (!code)
          throw new Error(`escouade-server pair printed no code:
${printed}`);
        return code;
      },
      root,
      call: own.call,
      cut: () => fwd.close(),
      restore: async () => {
        fwd = await phoneForward(fwd.port, server.port);
      },
      stop: async () => {
        own.close();
        fwd.close();
        await server.stop();
        await removeLater(root);
      },
    };
  } catch (e) {
    api?.close();
    forward?.close();
    await server.stop();
    throw e;
  }
}

/** An agent of `space` stopped on a permission. */
export const stoppedAgent = (space: TestSpace): Promise<void> => stopAgent(space.call, space.root);

/** A project of the space (its repository in the test's folder). */
export const projectOf = (space: Pick<TestSpace, 'call' | 'root'>, name?: string, color?: string): Promise<{ id: string }> =>
  makeProject(space.call, space.root, name, color);

/** An agent of the project told the text: the fake claude plays what it names (« permission », « question »…). */
export const agentTold = (space: Pick<TestSpace, 'call' | 'root'>, project: { id: string }, text: string): Promise<{ id: string }> =>
  agentSaying(space.call, project, text);

/**
 * Its account's sign-in lost (ESC-162, ESC-7): the fake `claude` fails every turn as « OAuth session expired and could not
 * be refreshed », and no sign-in is on disk: the agent waits for the account to sign in again.
 */
export function loseSignIn(space: Pick<TestSpace, 'root'>): void {
  const dir = path.join(space.root, 'claude');
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, 'fake-oauth-lost'), '');
}

/** What waits on a demo's space (MO-5): a permission, thirty lines, a question, a plan, a request with renders and a PDF. */
export const demo = (space: TestSpace): Promise<void> => demoSpace(space.call, space.root);

/** The PWA's server (ESC-5): an `escouade-server --browser` of the test's, which serves the app at /m/. */
export interface PwaSpace {
  server: BareServer;
  /** The app's address: `http://localhost:<port>/m/` (a domain: WebAuthn takes no IP address as its `rpId`). */
  url: string;
  root: string;
  data: string;
  pairCode(): string;
  /** The device `id` revoked by `escouade-server devices revoke` (ESC-6: its push subscription with it). */
  revoke(id: string): string;
  call<T = unknown>(cmd: string, args?: Record<string, unknown>): Promise<T>;
  stop(): Promise<void>;
}

/** The server of the PWA's e2e, on the worktree's port (base + 6), its browser's page on (`ESCOUADE_SERVER_BROWSER`). */
export async function startPwaSpace(): Promise<PwaSpace> {
  if (!fs.existsSync(SERVER))
    throw new Error(
      `build the server first: npm run build:web, then cargo build --bin escouade-server with ESCOUADE_WEB_DIST=dist-web (missing ${SERVER})`,
    );
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'escouade-pwa-e2e-'));
  const prepared = prepareServer(root);
  const data: string = prepared.data;
  const env = { ...prepared.env, ESCOUADE_SERVER_BROWSER: '1' };
  const server = await startBareServer(SERVER, data, env, PWA_PORT);
  let api: Awaited<ReturnType<typeof apiClient>> | null = null;
  try {
    const token = await pairPhone(SERVER, data, env, server.port);
    api = await apiClient(`ws://127.0.0.1:${server.port}/remote`, token);
    const own = api;
    return {
      server,
      url: `http://localhost:${server.port}/m/`,
      root,
      data,
      pairCode: () => {
        const printed = execFileSync(SERVER, ['pair', '--data-dir', data], { env, encoding: 'utf8', timeout: 60_000 });
        const code = /([A-Z2-9]{4}-[A-Z2-9]{4})/.exec(printed)?.[1];
        if (!code) throw new Error(`escouade-server pair printed no code:\n${printed}`);
        return code;
      },
      revoke: (id) => execFileSync(SERVER, ['devices', 'revoke', id, '--data-dir', data], { env, encoding: 'utf8', timeout: 60_000 }),
      call: own.call,
      stop: async () => {
        own.close();
        await server.stop();
        await removeLater(root);
      },
    };
  } catch (e) {
    api?.close();
    await server.stop();
    throw e;
  }
}

/** The port of the PWA's server: base + 6 (0, a free one, without a base). */
export const PWA_PORT = BASE ? BASE + 6 : 0;
