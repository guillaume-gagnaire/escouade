#!/usr/bin/env node
// The three cases of a private network end to end, without a window (RP-8, ESC-605, docs/PRIVATE-NETWORK.md § 1.1,
// § 4.3, § 4.4, § 4.8): what the CI runs under Linux, and what a worktree runs locally, against nothing real.
//
//   - the fake private network of Acme (./network.mjs: a git host over SSH, a registry of npm, an API in TLS signed by an
//     authority of the test, names in *.acme.internal that only the connector resolves);
//   - an `escouade-server` of the test with its gate and its connectors' entry (in TLS, the same authority), a device
//     paired as a computer's window is, which speaks to it by the remote API (what the window does);
//   - the connector of the test (`e2e-connector`, the service of escouade-connector with the resolver of the test),
//     paired by a code of « Ajouter un connecteur », its ceiling in a connector.toml of the test;
//   - a project whose list holds the hosts of the three cases, and an agent of the fake `claude` that runs, without
//     knowing anything of the connector: `git clone` and `git push` over SSH (C1), `npm install` (C2), `npm test` (C3).
//
// Then the refusals and the life of a connector: a host of the ceiling out of the project's list, a cloud's metadata,
// a host the company takes out of the ceiling, the connector cut (refused at once, « injoignable depuis ») then started
// again (nothing to do again), a connector too old (refused, with what to do); each read at the gate (what the agent
// gets), in its journal, in the connector's journal and in the state the window shows.
//
//   node tests/private-network/e2e.mjs
//
// Built first (src-tauri): cargo build --bin escouade-server && cargo build -p escouade-connector --example e2e-connector
// and the plugins' modules (sh scripts/plugins-wasm.sh). ESCOUADE_SERVER_EXE and ESCOUADE_E2E_CONNECTOR name others;
// ESCOUADE_PORT_BASE gives the worktree's ports (server + 2, entry + 4, the network + 5, + 6, + 7), else free ones.
// ESCOUADE_E2E_KEEP=1 keeps its folder.

import { execFileSync, spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { mountNetwork } from './network.mjs';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const WIN = process.platform === 'win32';
const EXT = WIN ? '.exe' : '';
const TARGET = path.join(ROOT, 'src-tauri', 'target', 'debug');
const SERVER = process.env.ESCOUADE_SERVER_EXE || path.join(TARGET, `escouade-server${EXT}`);
const CONNECTOR = process.env.ESCOUADE_E2E_CONNECTOR || path.join(TARGET, 'examples', `e2e-connector${EXT}`);
const FAKE_CLAUDE = path.join(ROOT, 'tests', 'fixtures', WIN ? 'fake-claude.cmd' : 'fake-claude');
const BASE = Number(process.env.ESCOUADE_PORT_BASE || 0);
/** A closed port: what the fixture gives for the store, so that nothing is asked of a real one. */
const NOWHERE = 'http://127.0.0.1:9';

const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const say = (s) => console.log(`[rp-8] ${s}`);
let failures = 0;
function check(ok, what, detail = '') {
  if (ok) say(`ok   ${what}`);
  else {
    failures++;
    console.error(`[rp-8] FAIL ${what}${detail ? `\n${detail}` : ''}`);
  }
  return ok;
}
async function until(what, test, ms = 30_000) {
  const end = Date.now() + ms;
  let last;
  while (Date.now() < end) {
    last = await test();
    if (last) return last;
    await wait(250);
  }
  throw new Error(`${what}: not so after ${ms / 1000} s`);
}

/** A free port of 127.0.0.1, or the worktree's `base + n`. */
function portOf(n) {
  if (BASE) return Promise.resolve(BASE + n);
  return new Promise((resolve) => {
    const s = net.createServer();
    s.listen(0, '127.0.0.1', () => {
      const p = s.address().port;
      s.close(() => resolve(p));
    });
  });
}

/** A process started with its output in `file`; `end()` ends it and what it started. */
function start(program, args, env, file) {
  const fd = fs.openSync(file, 'a');
  const child = spawn(program, args, { env, stdio: ['ignore', fd, fd], detached: !WIN, windowsHide: true });
  fs.closeSync(fd);
  let exited = false;
  child.on('exit', () => (exited = true));
  return {
    child,
    exited: () => exited,
    end: async () => {
      if (exited || !child.pid) return;
      if (WIN) spawnSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], { stdio: 'ignore' });
      else {
        try {
          process.kill(-child.pid, 'SIGTERM');
        } catch {
          child.kill('SIGTERM');
        }
      }
      for (let i = 0; i < 100 && !exited; i++) await wait(100);
      if (!exited && !WIN) {
        try {
          process.kill(-child.pid, 'SIGKILL');
        } catch {
          // gone
        }
      }
    },
  };
}

/** The remote API of the server, as the window speaks it: a call and its answer. */
async function remote(port, version, token) {
  const ws = new WebSocket(`ws://127.0.0.1:${port}/remote`);
  const queue = [];
  const waiting = [];
  ws.onmessage = (e) => {
    const m = JSON.parse(String(e.data));
    // Events of the core (`t: 'event'`) are not answers.
    if (m.t === 'event') return;
    const w = waiting.shift();
    if (w) w(m);
    else queue.push(m);
  };
  await new Promise((resolve, reject) => {
    ws.onopen = resolve;
    ws.onerror = () => reject(new Error('the WebSocket of the remote API failed'));
  });
  const next = () =>
    new Promise((resolve, reject) => {
      if (queue.length) return resolve(queue.shift());
      const timer = setTimeout(() => reject(new Error('no answer of the remote API in 60 s')), 60_000);
      waiting.push((m) => {
        clearTimeout(timer);
        resolve(m);
      });
    });
  ws.send(JSON.stringify({ t: 'hello', version, token }));
  const first = await next();
  if (first.t !== 'welcome') throw new Error(`the handshake was refused: ${JSON.stringify(first)}`);
  let id = 0;
  return {
    async call(cmd, args = {}) {
      const me = ++id;
      ws.send(JSON.stringify({ t: 'call', id: me, cmd, args }));
      for (;;) {
        const m = await next();
        if (m.t === 'reply' && m.id === me) {
          if (m.error !== undefined) throw new Error(`${cmd}: ${JSON.stringify(m.error)}`);
          return m.ok;
        }
      }
    },
    close: () => ws.close(),
  };
}

async function main() {
  for (const [what, file] of [
    ['escouade-server (cargo build --bin escouade-server)', SERVER],
    ['the connector of the test (cargo build -p escouade-connector --example e2e-connector)', CONNECTOR],
  ]) {
    if (!fs.existsSync(file)) throw new Error(`build ${what} first: ${file} is missing`);
  }
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'escouade-rp8-'));
  say(`folder ${root}`);
  const ends = [];
  try {
    // ---------- the fake network ----------
    const net0 = await mountNetwork(path.join(root, 'acme'), {
      ssh: BASE ? BASE + 5 : 0,
      npm: BASE ? BASE + 6 : 0,
      api: BASE ? BASE + 7 : 0,
    });
    ends.push(() => net0.close());
    const acme = net0.info;
    say(`the fake network of Acme: ${JSON.stringify(acme.ports)}`);

    // ---------- the server ----------
    const data = path.join(root, 'server-data');
    fs.mkdirSync(data);
    fs.writeFileSync(
      path.join(data, 'settings.json'),
      JSON.stringify({
        claudePath: FAKE_CLAUDE,
        accountsVersion: 1,
        accounts: [{ id: 'principal', name: 'Principal', engine: 'claude' }],
        language: 'fr',
        telemetry: false,
        nameAsked: true,
        autoUpdate: false,
        idleStopMinutes: 0,
        midTurnDelaySecs: 0,
        pluginsVerifiedSettled: true,
        // The box « À toi » is the MCP server's: on, as for a user whose agents pilot Escouade.
        mcpEnabled: true,
      }),
    );
    const entryPort = await portOf(4);
    const entry = `wss://127.0.0.1:${entryPort}/connector`;
    const env = { ...process.env };
    // No proxy of this machine: the gate is the agents' one.
    for (const k of Object.keys(env)) if (/^(https?|all|no)_proxy$/i.test(k)) delete env[k];
    Object.assign(env, {
      ESCOUADE_SERVER_CONNECTOR_LISTEN: `127.0.0.1:${entryPort}`,
      ESCOUADE_SERVER_CONNECTOR_CERT: acme.tls.entry.cert,
      ESCOUADE_SERVER_CONNECTOR_KEY: acme.tls.entry.key,
      ESCOUADE_SERVER_CONNECTOR_URL: entry,
      // What the user of the server set up for its agents, as on a real server: their ssh (the key of the git host,
      // which the gate keeps and puts its ProxyCommand on), Acme's authority (as a company's installed), the proxy of
      // the environment followed by Node's fetch (§ 4.3), git's identity.
      GIT_SSH_COMMAND: acme.ssh.command,
      NODE_EXTRA_CA_CERTS: acme.tls.ca,
      NODE_USE_ENV_PROXY: '1',
      GIT_AUTHOR_NAME: 'Agent',
      GIT_AUTHOR_EMAIL: 'agent@escouade.test',
      GIT_COMMITTER_NAME: 'Agent',
      GIT_COMMITTER_EMAIL: 'agent@escouade.test',
      npm_config_cache: path.join(root, 'npm-cache'),
      // The fake claude and its folders; nothing of the machine's user, nothing real asked.
      FAKE_CLAUDE_LOG: path.join(root, 'fake-claude.jsonl'),
      FAKE_CLAUDE_HOME: path.join(root, 'home'),
      CLAUDE_CONFIG_DIR: path.join(root, 'claude'),
      ESCOUADE_STORE_URL: NOWHERE,
      ESCOUADE_STORE_MIRROR_URL: NOWHERE,
      ESCOUADE_TEST_OPEN_VSX: NOWHERE,
      ESCOUADE_PHONE_NET: 'off',
      ESCOUADE_CODEX: 'none',
      ESCOUADE_OPENCODE: 'none',
      ESCOUADE_COPILOT: 'none',
      ESCOUADE_CURSOR: 'none',
      ESCOUADE_VIBE: 'none',
      ESCOUADE_AGY: 'none',
      ESCOUADE_GEMINI: 'none',
      ESCOUADE_TEST_DOWN_ASK_MS: '3000',
    });
    for (const k of [
      'ESCOUADE_UPDATE_ENDPOINT',
      'ESCOUADE_REMOTE_API',
      'ESCOUADE_REMOTE_URL',
      'CLAUDE_CODE_ENABLE_TODO_TOOLS',
      'DISABLE_AUTOUPDATER',
    ])
      delete env[k];
    const serverLog = path.join(root, 'server.log');
    const server = start(SERVER, ['run', '--data-dir', data, '--port', String(await portOf(2))], env, serverLog);
    ends.push(server.end);
    const port = Number(
      (
        await until(
          'the server ready',
          () => {
            if (server.exited()) throw new Error(`escouade-server stopped:\n${fs.readFileSync(serverLog, 'utf8')}`);
            return /ready: remote API on ws:\/\/127\.0\.0\.1:(\d+)\//.exec(fs.readFileSync(serverLog, 'utf8'));
          },
          120_000,
        )
      )[1],
    );
    const version = execFileSync(SERVER, ['--version'], { env, encoding: 'utf8' })
      .trim()
      .replace(/^escouade-server /, '');
    const code = /([A-Z2-9]{4}-[A-Z2-9]{4})/.exec(execFileSync(SERVER, ['pair', '--data-dir', data], { env, encoding: 'utf8' }))?.[1];
    const token = await new Promise((resolve, reject) => {
      const ws = new WebSocket(`ws://127.0.0.1:${port}/remote`);
      ws.onopen = () => ws.send(JSON.stringify({ t: 'pair', code, name: 'Poste de l’e2e' }));
      ws.onmessage = (e) => {
        const m = JSON.parse(String(e.data));
        ws.close();
        m.t === 'paired' ? resolve(m.token) : reject(new Error(JSON.stringify(m)));
      };
      ws.onerror = () => reject(new Error('pairing the device failed'));
    });
    const api = await remote(port, version, token);
    ends.push(() => api.close());
    say(`escouade-server ${version} on ${port}, its entry ${entry}`);

    // ---------- the connector: « Ajouter un connecteur », its code, then its service ----------
    const paired = await api.call('private_network_pair', { name: 'Acme' });
    const config = path.join(root, 'connector.toml');
    const ceiling = (rules) => fs.writeFileSync(config, `authorities = ${JSON.stringify(acme.tls.ca)}\nallow = ${JSON.stringify(rules)}\n`);
    const allRules = [acme.rules.git, acme.rules.npm, acme.rules.api, acme.rules.wiki, acme.rules.metadata];
    ceiling(allRules);
    const state = path.join(root, 'connector-state');
    const connectorArgs = ['--config', config, '--state', state, '--hosts', acme.hostsFile];
    const said = execFileSync(CONNECTOR, [...connectorArgs, 'pair', entry, paired.code], { env, encoding: 'utf8', timeout: 60_000 });
    check(!said.includes(paired.code), 'the connector paired by its code, which it does not repeat');
    const connectorLog = path.join(root, 'connector.jsonl');
    let connector = start(CONNECTOR, [...connectorArgs, 'run'], env, connectorLog);
    ends.push(() => connector.end());
    const status = () => api.call('private_network_status');
    const acmeView = async () => (await status()).connectors.find((c) => c.name === 'Acme');
    // The ceiling comes in a frame of its own, after the channel opens: a status read in between says « connected » with
    // none yet (the CI of the beta 10, 2026-12-05). Wait for both, from one reading.
    const connected = await until('the connector connected, with its ceiling', async () => {
      const view = await acmeView();
      return view?.state === 'connected' && view.ceiling.length > 0 && view;
    });
    check(
      ['git', 'npm', 'api', 'wiki', 'metadata'].every((k) => connected.ceiling.includes(acme.rules[k])),
      'its ceiling as the window shows it',
      JSON.stringify(connected.ceiling),
    );
    const connectorEvents = () =>
      fs
        .readFileSync(connectorLog, 'utf8')
        .split('\n')
        .filter((l) => l.startsWith('{'))
        .map((l) => JSON.parse(l));
    check(!fs.readFileSync(connectorLog, 'utf8').includes(paired.code), 'no code in the connector’s journal');

    // ---------- a project and its list: the three cases' hosts and the metadata, not the wiki ----------
    const repo = path.join(root, 'projects', 'acme-work');
    fs.mkdirSync(repo, { recursive: true });
    execFileSync('git', ['init', '-q', '-b', 'main'], { cwd: repo });
    // What the agent uses to look at the gate as a client of a proxy sees it: CONNECT, its answer, nothing more.
    fs.copyFileSync(path.join(path.dirname(fileURLToPath(import.meta.url)), 'probe.mjs'), path.join(repo, 'probe.mjs'));
    execFileSync('git', ['add', '-A'], { cwd: repo });
    execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-qm', 'probe'], { cwd: repo });
    const project = await api.call('create_project', {
      path: repo,
      name: 'acme-work',
      color: 'oklch(0.72 0.12 48)',
      worktreePerAgent: false,
    });
    const host = (rule) => {
      const [h, p] = rule.split(':');
      return { host: h, port: Number(p), connector: connected.id };
    };
    const list = await api.call('private_network_set_project', {
      project: project.id,
      hosts: [host(acme.rules.git), host(acme.rules.npm), host(acme.rules.api), host(acme.rules.metadata)],
    });
    check(list.hosts.length === 4, 'the project’s list written, within the ceiling', JSON.stringify(list));

    // ---------- the agent ----------
    const agent = await api.call('create_agent', { projectId: project.id });
    const execLog = `${env.FAKE_CLAUDE_LOG}.exec.jsonl`;
    const runs = () =>
      fs.existsSync(execLog)
        ? fs
            .readFileSync(execLog, 'utf8')
            .trim()
            .split('\n')
            .filter(Boolean)
            .map((l) => JSON.parse(l))
        : [];
    /** The agent asked to run `command`: what it got back. */
    const run = async (command, ms = 180_000) => {
      const before = runs().length;
      const t0 = Date.now();
      await api.call('send_message', { id: agent.id, text: `[exécute] ${command}`, attachments: [] });
      const got = await until(`the agent's « ${command} »`, () => runs()[before], ms);
      // Its turn ends with the run: the next message is a new turn.
      await wait(800);
      return { ...got, ms: Date.now() - t0 };
    };
    const probe = (rule) => run(`node probe.mjs ${rule.replace(':', ' ')}`);
    const shown = (r) => `${r.command} → ${r.code}\n${r.output}`;

    // C1: clone over SSH, through ssh's ProxyCommand (escouade-server via), the connector, the git host.
    let r = await run(`git clone ${acme.url.git} app`);
    check(
      r.code === 0 && fs.existsSync(path.join(repo, 'app', 'package.json')),
      'C1 git clone git@gitlab.acme.internal:acme/app.git',
      shown(r),
    );
    // C2: npm install from the registry of the company (its .npmrc), through HTTPS_PROXY.
    r = await run('cd app && npm install');
    check(
      r.code === 0 && fs.existsSync(path.join(repo, 'app', 'node_modules', '@acme', 'hello', 'index.js')),
      'C2 npm install from npm.acme.internal',
      shown(r),
    );
    // C3: the tests, which call the API of the company.
    r = await run('cd app && npm test');
    check(
      r.code === 0 && r.output.includes('API OK api-recette') && r.output.includes("Bonjour agent, de la part d'Acme"),
      'C3 npm test calls api.acme.internal',
      shown(r),
    );
    // C1 again: a branch pushed.
    r = await run(
      'cd app && git checkout -q -b agent/rp-8 && echo fait> fait.txt && git add fait.txt && git commit -qm agent-rp-8 && git push -q origin agent/rp-8',
    );
    const pushed = spawnSync('git', ['log', '--format=%s', '-1', 'agent/rp-8'], { cwd: acme.repository, encoding: 'utf8' }).stdout.trim();
    check(r.code === 0 && pushed === 'agent-rp-8', 'C1 git push over SSH', shown(r));
    const served = fs.readFileSync(acme.journal, 'utf8');
    check(
      served.includes('"git-upload-pack"') &&
        served.includes('"git-receive-pack"') &&
        served.includes('hello-1.0.0.tgz') &&
        served.includes('"/health"'),
      'the hosts of Acme served the agent',
    );

    // ---------- refusals ----------
    // A host of the ceiling out of the project's list: refused by the gate, never asked of the connector.
    r = await probe(acme.rules.wiki);
    check(
      r.code !== 0 && /403/.test(r.output) && /liste du projet/.test(r.output),
      'a host out of the project’s list refused at the gate',
      shown(r),
    );
    // A cloud's metadata: in the list and the ceiling, refused by the connector once resolved (169.254.169.254).
    r = await probe(acme.rules.metadata);
    check(
      r.code !== 0 && /403|502/.test(r.output) && /m[ée]tadonn[ée]es|metadata/i.test(r.output),
      'a cloud’s metadata refused by the connector',
      shown(r),
    );
    // The company takes the API out of its ceiling (read again by the connector within 2 s, sent again to the server):
    // refused at the gate, as « not permitted by the connector of Acme ».
    ceiling([acme.rules.git, acme.rules.npm, acme.rules.wiki, acme.rules.metadata]);
    await until('the ceiling read again', () => connectorEvents().some((e) => e.event === 'config-reloaded'), 15_000);
    await until('the narrower ceiling at the server', async () => !(await acmeView()).ceiling.includes(acme.rules.api), 15_000);
    r = await probe(acme.rules.api);
    check(
      r.code !== 0 && /403|502/.test(r.output) && /n.est pas permis par le connecteur d.Acme/.test(r.output),
      'a host the company took out of its ceiling refused: « n’est pas permis par le connecteur d’Acme »',
      shown(r),
    );
    ceiling(allRules);

    // ---------- the journals ----------
    const journal = await api.call('private_network_journal');
    const of = (rule) => journal.filter((e) => `${e.host}:${e.port}` === rule);
    check(
      of(acme.rules.git).some((e) => e.allowed && e.connector === connected.id && e.agent === agent.id && e.project === project.id),
      'the gate’s journal: the clone, by the agent of the project, through Acme',
    );
    check(
      of(acme.rules.npm).some((e) => e.allowed) && of(acme.rules.api).some((e) => e.allowed),
      'the gate’s journal: the registry and the API',
    );
    check(
      of(acme.rules.wiki).some((e) => !e.allowed && e.refusal === 'not-in-list'),
      'the gate’s journal: the wiki refused, not in the list',
      JSON.stringify(of(acme.rules.wiki)),
    );
    check(
      of(acme.rules.metadata).some((e) => !e.allowed && e.reason),
      'the gate’s journal: the metadata refused, with its reason',
      JSON.stringify(of(acme.rules.metadata)),
    );
    const events = connectorEvents();
    const atConnector = (name, host) => events.filter((e) => e.event === name && String(e.host ?? '').startsWith(host));
    check(
      atConnector('allowed', acme.names.git).length > 0 && atConnector('allowed', acme.names.npm).length > 0,
      'the connector’s journal: what it let through',
    );
    check(
      atConnector('refused', acme.names.metadata).length > 0,
      'the connector’s journal: the metadata refused',
      JSON.stringify(events.filter((e) => e.event === 'refused')),
    );
    check(atConnector('refused', acme.names.wiki).length === 0, 'the connector never heard of the wiki (refused before it)');
    // Out of the ceiling the connector sent: refused by the gate already, as the connector's refusal.
    check(
      of(acme.rules.api).some((e) => !e.allowed && e.refusal === 'not-in-ceiling' && /connecteur d.Acme/.test(e.reason)),
      'the gate’s journal: the API refused once out of Acme’s ceiling',
      JSON.stringify(of(acme.rules.api).filter((e) => !e.allowed)),
    );
    check(!JSON.stringify(journal).includes(token) && !fs.readFileSync(connectorLog, 'utf8').includes(token), 'no token in the journals');

    // ---------- the connector cut, then started again ----------
    await connector.end();
    const down = await until('the connector seen cut', async () => {
      const v = await acmeView();
      return v.state === 'down' && v;
    });
    check(Boolean(down.since), 'cut, since when the window says');
    r = await probe(acme.rules.git);
    check(
      r.code !== 0 && /injoignable depuis/.test(r.output) && r.ms < 15_000,
      'refused at once while it is cut: « injoignable depuis »',
      shown(r),
    );
    const box = await until(
      'the box « À toi » asks for it',
      async () => {
        const { views } = await api.call('inbox_views', { projectId: null });
        return views.find((v) => v.source === 'connector' && v.connector?.name === 'Acme');
      },
      40_000,
    ).catch(() => null);
    check(
      Boolean(box) && box.connector.projects.includes(project.id) && box.projectId === project.id,
      'the box « À toi »: a connector a project needs is cut',
      JSON.stringify(box),
    );
    connector = start(CONNECTOR, [...connectorArgs, 'run'], env, connectorLog);
    await until('the connector back, without a new pairing', async () => (await acmeView()).state === 'connected', 60_000);
    r = await run(`git ls-remote ${acme.url.git}`);
    check(
      r.code === 0 && r.output.includes('refs/heads/agent/rp-8'),
      'started again: the git host reached again, nothing done again',
      shown(r),
    );

    // ---------- a connector too old ----------
    await connector.end();
    await until('cut before the old one', async () => (await acmeView()).state === 'down');
    const [major] = version.split('.').map(Number);
    const old = `${major}.0.0`;
    connector = start(CONNECTOR, [...connectorArgs, '--version', old, 'run'], env, connectorLog);
    const tooOld = await until(
      'the old connector refused',
      async () => {
        const v = await acmeView();
        return v.versionState === 'tooOld' && v;
      },
      60_000,
    );
    check(
      tooOld.state !== 'connected' && tooOld.version === old && /update|mettre à jour/i.test(tooOld.advice ?? ''),
      `a connector ${old} too old: refused, with what to do`,
      JSON.stringify(tooOld),
    );
    check(
      connectorEvents().some((e) => e.event === 'version-refused'),
      'the connector’s journal says its version is refused',
    );
    r = await probe(acme.rules.git);
    check(r.code !== 0 && /injoignable/.test(r.output), 'nothing goes through a connector too old', shown(r));
  } finally {
    for (const end of ends.reverse()) {
      try {
        await end();
      } catch {
        // the next one
      }
    }
    if (process.env.ESCOUADE_E2E_KEEP) say(`kept: ${root}`);
    else fs.rmSync(root, { recursive: true, force: true, maxRetries: 10, retryDelay: 500 });
  }
  if (failures) throw new Error(`${failures} check(s) failed`);
  say('the three cases, the refusals and the life of a connector: all passed');
}

main().catch((e) => {
  console.error(`[rp-8] ${e?.stack ?? e}`);
  process.exit(1);
});
