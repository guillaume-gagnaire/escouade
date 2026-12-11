// A local space for the phone's page (MO-1), shared by its e2e (e2e/harness.ts) and `npm run dev:server`: the data
// folder of an `escouade-server` with the fake `claude`, the forward that stands for the phone's tunnel (MO-2, MO-3:
// a browser page's Origin taken off), a client of the API, and an agent stopped on a permission.

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const ROOT = fileURLToPath(new URL('../../..', import.meta.url));
/** The version the phone says in its handshake: the app's. */
export const VERSION = JSON.parse(fs.readFileSync(path.join(ROOT, 'package.json'), 'utf8')).version;
const FAKE = path.join(ROOT, 'tests', 'fixtures', process.platform === 'win32' ? 'fake-claude.cmd' : 'fake-claude');
const NO_STORE = 'http://127.0.0.1:9';

/** The address « Nouveau projet › Cloner un dépôt » clones in the e2e (MO-10): a repository of the test's, by `insteadOf`. */
export const CLONE_URL = 'https://git.example.test/acme/portail-v2.git';
/** An address the server has no access to (git reads nothing there). */
export const NO_ACCESS_URL = 'https://git.example.test/acme/secret.git';

/** `p` as a `file://` address: git's pack protocol, which says its progress (a plain path is copied without it). */
const fileUrl = (p) => {
  const s = p.split(path.sep).join('/');
  return s.startsWith('/') ? `file://${s}` : `file:///${s}`;
};

/** The server's home of the test (`fs_browse`), its `projets` folder made. */
export function serverHome(root) {
  const home = path.join(root, 'srv');
  fs.mkdirSync(path.join(home, 'projets'), { recursive: true });
  return home;
}

/** The bare repository behind `CLONE_URL`: a few files, enough for git to say its progress. */
function bareRepo(root) {
  const bare = path.join(root, 'depots', 'portail-v2.git');
  if (fs.existsSync(bare)) return bare;
  const work = makeRepo(path.join(root, 'depots'), 'portail-v2-src');
  for (let i = 0; i < 40; i++) fs.writeFileSync(path.join(work, 'src', `m${i}.ts`), `export const m${i} = ${i};\n`.repeat(400));
  git(work, 'add', '-A');
  git(work, 'commit', '-qm', 'modules');
  git(path.join(root, 'depots'), 'clone', '-q', '--bare', work, bare);
  return bare;
}

/** A data folder of a server under `root`: the settings of the tests, the fake `claude` and the environment it runs in. */
export function prepareServer(root) {
  const data = path.join(root, 'data');
  fs.mkdirSync(data, { recursive: true });
  fs.writeFileSync(
    path.join(data, 'settings.json'),
    JSON.stringify({
      claudePath: FAKE,
      sound: false,
      osNotifications: false,
      idleStopMinutes: 0,
      language: 'fr',
      telemetry: false,
      nameAsked: true,
      accountsVersion: 1,
      autoUpdate: false,
      midTurnDelaySecs: 0,
      // The box « À toi » (MO-5): the MCP server on, on a free port, as the agents' requests need it.
      mcpEnabled: true,
      accounts: [{ id: 'principal', name: 'Principal', engine: 'claude', configDir: '', claudePath: '', active: true }],
      // Every feature on, as the desktop's e2e have them (tests/e2e/fixture.ts): a settings file without them reads as
      // an update, which keeps on only what is in use, and leaves the Kanban off (MO-7).
      features: Object.fromEntries(
        ['kanban', 'editor', 'docs', 'cost', 'stats', 'workflows', 'scheduled', 'overseer', 'voice'].map((f) => [f, true]),
      ),
    }),
  );
  // Never the machine's own Claude, store, updates or harnesses.
  const env = {
    ...process.env,
    ESCOUADE_DATA_DIR: data,
    CLAUDE_CONFIG_DIR: path.join(root, 'claude'),
    FAKE_CLAUDE_HOME: path.join(root, 'home'),
    FAKE_CLAUDE_LOG: path.join(root, 'fake-claude.jsonl'),
    ESCOUADE_STORE_URL: NO_STORE,
    ESCOUADE_STORE_MIRROR_URL: NO_STORE,
    ESCOUADE_TEST_OPEN_VSX: NO_STORE,
    ESCOUADE_CODEX: 'none',
    ESCOUADE_OPENCODE: 'none',
    ESCOUADE_COPILOT: 'none',
    ESCOUADE_CURSOR: 'none',
    ESCOUADE_VIBE: 'none',
    ESCOUADE_AGY: 'none',
    ESCOUADE_GEMINI: 'none',
    CODEX_HOME: path.join(root, 'codex'),
    COPILOT_HOME: path.join(root, 'copilot'),
    XDG_CONFIG_HOME: path.join(root, 'xdg'),
    // « Nouveau projet » (MO-10): the server's home is the test's (its browser opens on `~/projets`), and an https
    // address of no network clones from a repository of the test's; another, from none (« pas accès »).
    ESCOUADE_BROWSE_HOME: serverHome(root),
    ESCOUADE_CLONE_CONFIG: [
      `url.${fileUrl(bareRepo(root))}.insteadOf=${CLONE_URL}`,
      `url.${fileUrl(path.join(root, 'nowhere.git'))}.insteadOf=${NO_ACCESS_URL}`,
    ].join('\n'),
  };
  for (const k of ['CLAUDE_SECURESTORAGE_CONFIG_DIR', 'CLAUDE_CODE_ENABLE_TODO_TOOLS', 'DISABLE_AUTOUPDATER', 'ESCOUADE_UPDATE_ENDPOINT'])
    delete env[k];
  return { data, env };
}

/**
 * A forward of `listen` (0: a free port) to 127.0.0.1:`to`, standing for the phone's tunnel: the bytes as they come,
 * but the `Origin` of the request that opens the WebSocket taken off. Through the real tunnel, the core takes the
 * WebView's Origin (`proto::PHONE_ORIGINS`, MO-2); on the loopback, where the test reaches it, it refuses every page's
 * Origin but its own window's, and takes a client without one as a program of its own. The token is asked all the same.
 * @returns {Promise<{ port: number, close: () => void }>}
 */
export function phoneForward(listen, to) {
  const sockets = new Set();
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
    // The request's head, until its blank line, then the rest as it comes.
    let head = Buffer.alloc(0);
    const onHead = (chunk) => {
      head = Buffer.concat([head, chunk]);
      const end = head.indexOf('\r\n\r\n');
      if (end < 0) return;
      client.off('data', onHead);
      const text = head
        .subarray(0, end)
        .toString('latin1')
        .replace(/\r\nOrigin: [^\r\n]*/i, '');
      upstream.write(Buffer.concat([Buffer.from(text, 'latin1'), head.subarray(end)]));
      client.pipe(upstream);
    };
    client.on('data', onHead);
    upstream.pipe(client);
  });
  return new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(listen, '127.0.0.1', () => {
      let open = true;
      resolve({
        port: server.address().port,
        close: () => {
          for (const s of sockets) s.destroy();
          if (open) server.close();
          open = false;
        },
      });
    });
  });
}

/** The first message of the server to `message`, sent first on a new WebSocket to `url`. */
function firstAnswer(url, message) {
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

/** A phone paired with the server of `data` on `port`, as the user does it (`escouade-server pair`, then its code): its token. */
export async function pairPhone(program, data, env, port) {
  const printed = execFileSync(program, ['pair', '--data-dir', data], { env, encoding: 'utf8', timeout: 60_000 });
  const code = /([A-Z2-9]{4}-[A-Z2-9]{4})/.exec(printed)?.[1];
  if (!code) throw new Error(`escouade-server pair printed no code:\n${printed}`);
  const paired = await firstAnswer(`ws://127.0.0.1:${port}/remote`, { t: 'pair', code, name: 'Téléphone de test' });
  if (paired.t !== 'paired' || typeof paired.token !== 'string') throw new Error(`the pairing was refused: ${JSON.stringify(paired)}`);
  return paired.token;
}

/**
 * A client of the API of its own (no Origin, as a program): the handshake, then `call(cmd, args)`. `spoken`: what
 * its `hello` says besides (its protocols, ESC-834: a server of another version takes it by them, ESC-855).
 * `welcome` is the server's answer to it.
 * @returns {Promise<{ call: (cmd: string, args?: Record<string, unknown>) => Promise<any>, close: () => void, welcome: Record<string, any> }>}
 */
export async function apiClient(url, token, spoken = {}) {
  const ws = new WebSocket(url);
  let next = 1;
  const waiting = new Map();
  const welcome = await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`no welcome from ${url} in 20 s`)), 20_000);
    ws.onopen = () => ws.send(JSON.stringify({ t: 'hello', version: VERSION, token, ...spoken }));
    ws.onerror = () => reject(new Error(`the WebSocket to ${url} failed`));
    ws.onmessage = (e) => {
      if (typeof e.data !== 'string') return;
      const m = JSON.parse(e.data);
      if (m.t === 'welcome') {
        clearTimeout(timer);
        resolve(m);
      } else if (m.t === 'refused') reject(new Error(`refused: ${e.data}`));
      else if (m.t === 'reply') {
        const p = waiting.get(m.id);
        waiting.delete(m.id);
        if (m.error !== undefined) p?.reject(new Error(String(m.error)));
        else p?.resolve(m.ok ?? null);
      }
    };
  });
  return {
    call: (cmd, args = {}) =>
      new Promise((resolve, reject) => {
        const id = next++;
        waiting.set(id, { resolve, reject });
        ws.send(JSON.stringify({ t: 'call', id, cmd, args }));
      }),
    close: () => ws.close(),
    welcome,
  };
}

const git = (cwd, ...args) => execFileSync('git', args, { cwd, stdio: 'ignore' });

/** A repository under `root`, with one commit. */
export function makeRepo(root, name = 'facturation') {
  const repo = path.join(root, name);
  fs.mkdirSync(path.join(repo, 'src'), { recursive: true });
  git(repo, 'init', '-q', '-b', 'main');
  git(repo, 'config', 'user.email', 'e2e@test');
  git(repo, 'config', 'user.name', 'e2e');
  git(repo, 'config', 'core.autocrlf', 'false');
  fs.writeFileSync(path.join(repo, 'src', 'app.ts'), 'const a = 1;\n');
  git(repo, 'add', '-A');
  git(repo, 'commit', '-qm', 'init');
  return repo;
}

/** A project of the server (its repository under `root`). */
export async function makeProject(call, root, name = 'facturation', color = 'oklch(0.72 0.12 250)') {
  const repo = makeRepo(root, name);
  return call('create_project', {
    path: repo,
    name,
    color,
    worktreePerAgent: false,
    firstAgent: null,
    restore: false,
  });
}

/** An agent of `project` told `text` (the fake `claude` plays the scenario it names). */
export async function agentSaying(call, project, text) {
  const agent = await call('create_agent', { projectId: project.id, model: null, engine: null, isolated: null, base: null });
  await call('send_message', { id: agent.id, text, attachments: [], files: [] });
  return agent;
}

/**
 * What waits on a demo's space (MO-5): an agent stopped on a permission, one on a command of thirty lines, one on a
 * question, one on a plan; and, in a second project, a request of the box with its renders and its PDF.
 */
export async function demoSpace(call, root) {
  const fac = await makeProject(call, root);
  await agentSaying(call, fac, 'Lance les tests, permission');
  await agentSaying(call, fac, 'Nettoie tout, permission trente');
  await agentSaying(call, fac, 'Quelle base ? question');
  await agentSaying(call, fac, 'Prépare le travail, exit plan');
  const portail = await makeProject(call, root, 'portail-adherents', 'oklch(0.72 0.15 45)');
  await agentSaying(call, portail, '[demande] rends les trois directions du tableau de bord');
}

/** A project of the server and its agent, stopped on a permission (the fake `claude` asks one for « permission »). */
export async function stoppedAgent(call, root) {
  const repo = makeRepo(root);
  const project = await call('create_project', {
    path: repo,
    name: 'facturation',
    color: 'oklch(0.72 0.12 250)',
    worktreePerAgent: false,
    firstAgent: null,
    restore: false,
  });
  const agent = await call('create_agent', { projectId: project.id, model: null, engine: null, isolated: null, base: null });
  await call('send_message', { id: agent.id, text: 'Lance les tests, permission', attachments: [], files: [] });
}

/**
 * A project of the server for its Kanban (MO-7): its autopilot off (nothing starts before « Lancer »), three tickets
 * the fake `claude` meets at once (`[ok]`), the first two started and brought to « À tester », the third left to do.
 * @returns {Promise<{ project: { id: string }, tickets: { id: string, key: string }[] }>}
 */
export async function kanbanProject(call, root, name = 'facturation') {
  const repo = makeRepo(root, name);
  const project = await call('create_project', {
    path: repo,
    name,
    color: 'oklch(0.72 0.12 250)',
    worktreePerAgent: true,
    firstAgent: null,
    restore: false,
  });
  await call('board_set', { projectId: project.id, settings: { ...project.board, autopilot: false } });
  const tickets = [];
  for (const title of [
    'Avoirs partiels sur une facture payée [ok]',
    'Export comptable au format FEC [ok]',
    'Relances automatiques à J+15 [ok]',
  ])
    tickets.push(
      await call('ticket_create', {
        projectId: project.id,
        draft: { title, description: '', criteria: ['Le fichier est écrit'], maxLoops: 5, after: [], branch: '' },
      }),
    );
  for (const t of tickets.slice(0, 2)) await call('ticket_start', { id: t.id });
  for (const deadline = Date.now() + 60_000; ;) {
    const board = await call('board_glance', { projectId: project.id });
    if (board.tickets.filter((t) => t.column === 'review').length >= 2) break;
    if (Date.now() > deadline) throw new Error(`the tickets never came to « À tester »: ${JSON.stringify(board.tickets)}`);
    await new Promise((r) => setTimeout(r, 300));
  }
  return { project, tickets };
}
