// The browser's e2e (BC-7, ESC-717, docs/REMOTE.md « Le client navigateur, BC-7 »): each test starts its own
// `escouade-server --browser` (its debug build, with the page: `ESCOUADE_WEB_DIST=dist-web`) on a new data folder, with
// the fake `claude`, and opens its page through a local forward in Node, which stands for `ssh -L`: the bytes as they
// come, nothing taken off (the page's Origin is that of the forward's address, as through a tunnel). The forward is what
// a test cuts and brings back. A client of the API of its own (a device paired by a token, as a program) sets the state
// the test needs on the server: a project, an agent.
//
// With ESCOUADE_E2E_PAGE (a build of the page, `dist-web`), the forward serves that page itself and relays the API's
// WebSocket alone to the server: today's page against a published server, whose own page is of its version (ESC-855,
// tests/compat). The page's Origin and Host stay the forward's, as through a tunnel.

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { expect, test as base, type Page } from '@playwright/test';
import net from 'node:net';
import { MIN_SERVER_PROTOCOL, PROTOCOL } from '../../src/lib/protocol';
import { forward, startBareServer, type BareServer } from '../e2e/server';
import { agentSaying, apiClient, makeProject, pairPhone, prepareServer, ROOT } from '../../apps/mobile/scripts/local-space.mjs';

const EXE = process.platform === 'win32' ? '.exe' : '';
/** The core without a window, with the page: `ESCOUADE_WEB_DIST=dist-web cargo build --bin escouade-server`. */
export const SERVER = process.env.ESCOUADE_E2E_SERVER ?? path.join(ROOT, 'src-tauri', 'target', 'debug', `escouade-server${EXE}`);

/** A build of the page the forward serves in place of the server's own (ESC-855); none: the server's. */
export const PAGE = process.env.ESCOUADE_E2E_PAGE ? path.resolve(process.env.ESCOUADE_E2E_PAGE) : null;

/** The worktree's ports (ESCOUADE_PORT_BASE): the server on base + 7, the forward on base + 8, a page of the test's on
 * base + 9. Without a base, free ones. */
const BASE = Number(process.env.ESCOUADE_PORT_BASE ?? 0);
export const PORTS = { server: BASE ? BASE + 7 : 0, forward: BASE ? BASE + 8 : 0, aside: BASE ? BASE + 9 : 0 };

/** A name of the tests' own, resolved to the loopback by both browsers (playwright.browser.config.ts): a link of an
 * agent that is not an address of the server. */
export const LINK_HOST = 'liens.escouade.test';

/** A device of `remote-devices.json`, as the server keeps it. */
export interface Device {
  id: string;
  name: string;
  scope?: string;
  browser?: { publicKey: string; name: string; origin: string };
}

/** A server of the test, its page through the forward. */
export interface BrowserSpace {
  server: BareServer;
  root: string;
  data: string;
  /** The page, through the forward: `http://127.0.0.1:<forward>/`. */
  url: string;
  /** Its origin, the one the page is paired from. */
  origin: string;
  /** A new pairing code (`escouade-server pair`), as the user reads it on the server. */
  pairCode(): string;
  /** What `escouade-server devices` says. */
  devicesSaid(): string;
  /** The devices the server keeps. */
  devices(): Device[];
  /** The device `id` revoked by `escouade-server devices revoke`. */
  revoke(id: string): string;
  /** A command of the core, as a client of the API of its own calls it. */
  call<T = unknown>(cmd: string, args?: Record<string, unknown>): Promise<T>;
  /** The server's `welcome` to that client: its version, its protocols, what it serves (ESC-834). */
  welcome: Record<string, any>;
  /** A project of the server, its repository in the test's folder. */
  project(name?: string): Promise<{ id: string; path: string }>;
  /** A repository in the test's folder, not a project yet. */
  repo(name: string): string;
  /** Cut: the forward closed, its connections with it (the server goes on), as a tunnel that falls. */
  cut(): void;
  /** Back after a cut: the forward listens again on its port. */
  restore(): Promise<void>;
  stop(): Promise<void>;
}

/** The test's folder removed: under Windows, a process just stopped holds its files a moment longer (15 s at most). */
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

export interface SpaceOptions {
  /** The page served (`ESCOUADE_SERVER_BROWSER`): on by default. */
  browser?: boolean;
  /** Settings of the server over those of the tests. */
  settings?: Record<string, unknown>;
  /** The environment of the server over the tests' one (the fake store's address, its key). */
  env?: Record<string, string>;
}

/** A server of the test started, a client of its own API paired, the forward to it. */
export async function startBrowserSpace(opts: SpaceOptions = {}): Promise<BrowserSpace> {
  if (!fs.existsSync(SERVER))
    throw new Error(
      `build the server first: npm run build:web, then (cd src-tauri && ESCOUADE_WEB_DIST=dist-web cargo build --bin escouade-server) (missing ${SERVER})`,
    );
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'escouade-browser-e2e-'));
  const prepared = prepareServer(root);
  const data: string = prepared.data;
  if (opts.settings) {
    const file = path.join(data, 'settings.json');
    fs.writeFileSync(file, JSON.stringify({ ...JSON.parse(fs.readFileSync(file, 'utf8')), ...opts.settings }));
  }
  const env: NodeJS.ProcessEnv = { ...prepared.env, ...opts.env };
  if (opts.browser !== false) env.ESCOUADE_SERVER_BROWSER = '1';
  else delete env.ESCOUADE_SERVER_BROWSER;
  const server = await startBareServer(SERVER, data, env, PORTS.server);
  let tunnel: Awaited<ReturnType<typeof forward>> | null = null;
  let api: Awaited<ReturnType<typeof apiClient>> | null = null;
  try {
    const through = (listen: number) => (PAGE ? pageForward(listen, server.port, PAGE) : forward(listen, server.port));
    tunnel = await through(PORTS.forward);
    const token = await pairPhone(SERVER, data, env, server.port);
    // Its protocols said (ESC-834): a server of another version takes it by them.
    api = await apiClient(`ws://127.0.0.1:${server.port}/remote`, token, { protocol: PROTOCOL, minProtocol: MIN_SERVER_PROTOCOL });
    const own = api;
    let fwd = tunnel;
    const origin = `http://127.0.0.1:${fwd.port}`;
    const run = (...args: string[]) => execFileSync(SERVER, [...args, '--data-dir', data], { env, encoding: 'utf8', timeout: 60_000 });
    return {
      server,
      root,
      data,
      url: `${origin}/`,
      origin,
      pairCode: () => {
        const printed = run('pair');
        const code = /([A-Z2-9]{4}-[A-Z2-9]{4})/.exec(printed)?.[1];
        if (!code) throw new Error(`escouade-server pair printed no code:\n${printed}`);
        return code;
      },
      devicesSaid: () => run('devices'),
      devices: () => {
        const file = path.join(data, 'remote-devices.json');
        if (!fs.existsSync(file)) return [];
        const kept = JSON.parse(fs.readFileSync(file, 'utf8'));
        return Array.isArray(kept) ? kept : (kept.devices ?? []);
      },
      revoke: (id) => run('devices', 'revoke', id),
      call: own.call,
      welcome: own.welcome,
      project: async (name = 'facturation') => {
        const p = await makeProject(own.call, root, name);
        return { id: p.id, path: p.path };
      },
      repo: (name) => {
        const repo = path.join(root, 'srv', 'projets', name);
        fs.mkdirSync(path.join(repo, 'src'), { recursive: true });
        const git = (...args: string[]) => execFileSync('git', args, { cwd: repo, stdio: 'ignore' });
        git('init', '-q', '-b', 'main');
        git('config', 'user.email', 'e2e@test');
        git('config', 'user.name', 'e2e');
        fs.writeFileSync(path.join(repo, 'src', 'app.ts'), 'const a = 1;\n');
        git('add', '-A');
        git('commit', '-qm', 'init');
        return repo;
      },
      cut: () => fwd.close(),
      restore: async () => {
        fwd = await through(fwd.port);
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
    tunnel?.close();
    await server.stop();
    await removeLater(root);
    throw e;
  }
}

/** The types of the files of the page a forward serves (ESC-855). */
const TYPES: Record<string, string> = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.webp': 'image/webp',
  '.woff2': 'font/woff2',
  '.wasm': 'application/wasm',
  '.webmanifest': 'application/manifest+json',
};

/** The mark that tells the page it is served (`remoteapi::page::SERVED_MARK`), before the nonce's `<style>`. */
const SERVED_MARK = '<meta name="escouade-served" content="escouade-server" />';

/**
 * A forward of `listen` that serves the page of `dir` itself (`GET`, `HEAD`: `index.html` at `/`, marked as
 * served) and relays the requests that open a WebSocket to 127.0.0.1:`to`, their bytes as they come (ESC-855): today's
 * page on a published server's API. Nothing outside `dir`.
 */
export function pageForward(listen: number, to: number, dir: string): Promise<{ port: number; close: () => void }> {
  const sockets = new Set<net.Socket>();
  const server = http.createServer((req, res) => {
    const url = new URL(req.url ?? '/', 'http://page');
    const name = url.pathname === '/' ? 'index.html' : decodeURIComponent(url.pathname.slice(1));
    const file = path.resolve(dir, name);
    if (
      (req.method !== 'GET' && req.method !== 'HEAD') ||
      !file.startsWith(dir + path.sep) ||
      !fs.statSync(file, { throwIfNoEntry: false })?.isFile()
    ) {
      res.writeHead(404);
      res.end();
      return;
    }
    let body = fs.readFileSync(file);
    if (name === 'index.html') {
      const text = body.toString('utf8');
      const at = text.indexOf('<style id="escouade-style-nonce">');
      body = Buffer.from(
        at < 0 ? text.replace('</head>', `${SERVED_MARK}</head>`) : `${text.slice(0, at)}${SERVED_MARK}\n    ${text.slice(at)}`,
      );
    }
    res.writeHead(200, { 'content-type': TYPES[path.extname(file)] ?? 'application/octet-stream', 'cache-control': 'no-store' });
    res.end(req.method === 'HEAD' ? undefined : body);
  });
  server.on('connection', (s) => {
    sockets.add(s);
    s.on('close', () => sockets.delete(s));
  });
  // The WebSocket's request, as the browser wrote it, to the server; then the bytes both ways.
  server.on('upgrade', (req, client: net.Socket, head: Buffer) => {
    const upstream = net.connect({ host: '127.0.0.1', port: to });
    sockets.add(upstream);
    upstream.on('close', () => sockets.delete(upstream));
    const end = () => {
      client.destroy();
      upstream.destroy();
    };
    client.on('error', end);
    upstream.on('error', end);
    const lines = [`${req.method} ${req.url} HTTP/${req.httpVersion}`];
    for (let i = 0; i < req.rawHeaders.length; i += 2) lines.push(`${req.rawHeaders[i]}: ${req.rawHeaders[i + 1]}`);
    upstream.write(`${lines.join('\r\n')}\r\n\r\n`);
    if (head.length) upstream.write(head);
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

/** An agent of `project` told `text` by the test's own client (the fake `claude` plays what it names). */
export const agentTold = (space: BrowserSpace, project: { id: string }, text: string): Promise<{ id: string }> =>
  agentSaying(space.call, project, text);

/** A page of the test's own (its HTML), on another port of the loopback: what it was asked is kept. */
export interface AsidePage {
  url: string;
  port: number;
  /** The requests it was asked, with their headers. */
  asked: { path: string; headers: http.IncomingHttpHeaders }[];
  close(): Promise<void>;
}

/** A small server of the test's on `PORTS.aside`: `html` at every path, each request noted with its headers. */
export function asidePage(html: string): Promise<AsidePage> {
  const asked: AsidePage['asked'] = [];
  const server = http.createServer((req, res) => {
    asked.push({ path: req.url ?? '/', headers: req.headers });
    res.writeHead(200, { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store' });
    res.end(html);
  });
  return new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(PORTS.aside, '127.0.0.1', () => {
      const port = (server.address() as { port: number }).port;
      resolve({
        url: `http://127.0.0.1:${port}/`,
        port,
        asked,
        close: () =>
          new Promise<void>((done) => {
            server.closeAllConnections();
            server.close(() => done());
          }),
      });
    });
  });
}

/**
 * Before the page's own scripts: what the tests read of it. `__escouadeReadTerminals` (src/lib/terminals.ts) gives
 * what each terminal shows; `WebSocket.prototype.send` noted (`__e2eSent`, its text frames); `Notification` kept as it
 * is, each one made noted (`__e2eNotes`); `document.hasFocus` answered by `__e2eFocused` (true until a test says not:
 * the tab not watched).
 */
export async function watchPage(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const w = window as unknown as Record<string, unknown>;
    w.__escouadeReadTerminals = true;
    w.__e2eSent = [] as string[];
    w.__e2eFocused = true;
    const send = WebSocket.prototype.send;
    WebSocket.prototype.send = function (data) {
      if (typeof data === 'string') (w.__e2eSent as string[]).push(data);
      return send.call(this, data);
    };
    const focus = Document.prototype.hasFocus;
    Document.prototype.hasFocus = function () {
      return w.__e2eFocused === false ? false : focus.call(this);
    };
    if ('Notification' in window) {
      const Real = window.Notification;
      w.__e2eNotes = [] as Notification[];
      class Noted extends Real {
        constructor(title: string, options?: NotificationOptions) {
          super(title, options);
          (w.__e2eNotes as Notification[]).push(this);
        }
      }
      Object.defineProperty(Noted, 'permission', { get: () => Real.permission });
      Object.defineProperty(Noted, 'requestPermission', { value: Real.requestPermission.bind(Real) });
      Object.defineProperty(window, 'Notification', { value: Noted, configurable: true, writable: true });
    }
  });
}

/** The text frames the page sent on its WebSockets, read as JSON (the calls of its commands among them). */
export const sentFrames = (page: Page): Promise<Record<string, unknown>[]> =>
  page.evaluate(() =>
    ((window as unknown as { __e2eSent: string[] }).__e2eSent ?? []).flatMap((s) => {
      try {
        return [JSON.parse(s)];
      } catch {
        return [];
      }
    }),
  );

/** The page's interface ready: its bands are there (hidden while there is nothing to say). */
export async function ready(page: Page): Promise<void> {
  await expect(page.locator('div.bands')).toBeAttached({ timeout: 60_000 });
}

/** The page paired as the user does: the code of `escouade-server pair`, a name; then its interface. */
export async function pair(page: Page, space: BrowserSpace, name = 'Navigateur de test'): Promise<void> {
  await page.goto(space.url);
  await expect(page.getByRole('heading', { name: 'Appairer ce navigateur' })).toBeVisible({ timeout: 30_000 });
  await page.getByTestId('browser-pair-code').fill(space.pairCode());
  await page.getByTestId('browser-pair-name').fill(name);
  await page.getByRole('button', { name: 'Appairer', exact: true }).click();
  await expect(page.getByTestId('browser-pairing')).toHaveCount(0, { timeout: 30_000 });
  await ready(page);
}

/** The browser's device among those the server keeps (the only one paired by a key). */
export function browserDevice(space: BrowserSpace): Device {
  const d = space.devices().find((x) => x.browser);
  if (!d) throw new Error(`no browser's device: ${JSON.stringify(space.devices())}`);
  return d;
}

/** Each test on a server of its own, its page watched. */
export const test = base.extend<{ space: BrowserSpace; spaceOptions: SpaceOptions }>({
  spaceOptions: [{}, { option: true }],
  space: async ({ spaceOptions }, use) => {
    const space = await startBrowserSpace(spaceOptions);
    await use(space);
    await space.stop();
  },
  page: async ({ page }, use) => {
    await watchPage(page);
    await use(page);
  },
});

export { expect };
