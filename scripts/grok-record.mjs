#!/usr/bin/env node
// Records the real flows of Grok Build (`grok`, SpaceXAI) for GB-7 (ESC-27, docs/GROK-BUILD.md §6): what lifts its
// [à vérifier] and what the parity bench of the plugin dev.escouade.grok plays (`plugins_harness_parity_tests`).
//
// Only on a `grok` the user signed in themselves (their `GROK_HOME`, or the default one): this script creates no
// account, reads no credential and never prints the value of a variable; it says whether `XAI_API_KEY` is set, nothing
// more. It runs in a throwaway repository under the temporary folder, writes one file per scenario in --out, each line
// {dir: c2s | s2c | note | stderr, t: <ms since the launch>, msg}, as tests/fixtures/cursor/ does, and anonymises them:
// the temporary folder, the user's folder, GROK_HOME, e-mail addresses, and the values of keys that look secret.
//
// It keeps grok's own commands and puts one neutral name for the skills grok loads from the poste.
//
//   node scripts/grok-record.mjs [--grok <program>] [--out tests/fixtures/grok] [--only a,b] [--timeout 180]
//   node scripts/grok-record.mjs --rewrite   (the flows already in --out, without running grok)
//   node scripts/grok-record.mjs --fake-model --only turn-question,turn-plan,turn-plan-revise,turn-permission
//
// With `--fake-model` (GB-8), the real `grok` talks to a model this script plays (an OpenAI chat-completions endpoint on
// 127.0.0.1, a port of the system's choosing), whose replies each scenario writes (`steps`: a tool call or a text): no
// account, no quota. Grok then runs with a throwaway GROK_HOME (its `config.toml` names that model) and a throwaway
// user folder (no `~/.claude/settings.json` of the poste, no plan written in its `~/.cursor/plans`). What it shows is
// grok's own side of ACP (its requests, what it asks, what it does of the client's answers), not what a real model would
// choose to call.
//
// With `--grok "node tests/fixtures/fake-grok.mjs"` it runs on the fake, to check the script itself (its files then go
// to the scratch folder, never to tests/fixtures).
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';

const args = process.argv.slice(2);
const opt = (name, otherwise) => {
  const at = args.indexOf(`--${name}`);
  return at >= 0 ? args[at + 1] : otherwise;
};
// A path given relative to here (`node tests/fixtures/fake-grok.mjs`) stays right from the throwaway repository.
const program = (opt('grok', 'grok') ?? 'grok').split(' ').map((p) => (p.includes('/') && fs.existsSync(p) ? path.resolve(p) : p));
const out = path.resolve(opt('out', 'tests/fixtures/grok'));
const only = opt('only', '')?.split(',').filter(Boolean) ?? [];
const timeoutMs = Number(opt('timeout', '180')) * 1000;
const windows = process.platform === 'win32';
const fakeModel = args.includes('--fake-model');
fs.mkdirSync(out, { recursive: true });

// Grok's own commands. Every other one is a skill grok loads from the poste's folders (the user's, their plugins'):
// never recorded, the repository is public; one neutral name stands for them all.
const GROK_COMMAND =
  /^(builtin:.+|compact|context|memory|flush|dream|feedback|always-approve|session-info|plugins|reload-plugins|hooks-.+)$/;
const SKILL = 'exemple-skill';
const ownOnly = (list, name) => {
  const own = list.filter((c) => GROK_COMMAND.test(name(c)));
  if (own.length === list.length) return list;
  return [...own, typeof list[0] === 'string' ? SKILL : { name: SKILL, description: 'Un skill installé sur le poste.', input: null }];
};
const withoutSkills = (v) => {
  if (Array.isArray(v)) return v.map(withoutSkills);
  if (!v || typeof v !== 'object') return v;
  const o = Object.fromEntries(Object.entries(v).map(([k, x]) => [k, withoutSkills(x)]));
  if (Array.isArray(o.availableCommands)) o.availableCommands = ownOnly(o.availableCommands, (c) => c?.name ?? '');
  if (o.type === 'available_commands' && Array.isArray(o.commands)) o.commands = ownOnly(o.commands, String);
  return o;
};
const linesWithoutSkills = (text) =>
  text
    .split('\n')
    .map((l) => {
      try {
        return JSON.stringify(withoutSkills(JSON.parse(l)));
      } catch {
        return l;
      }
    })
    .join('\n');

// `--rewrite`: the flows already in --out lose the poste's skills the same way, without running grok again.
if (args.includes('--rewrite')) {
  for (const name of fs.readdirSync(out).filter((n) => n.endsWith('.jsonl'))) {
    const file = path.join(out, name);
    const before = fs.readFileSync(file, 'utf8');
    const after = linesWithoutSkills(before);
    if (after !== before) fs.writeFileSync(file, after);
    console.log(`${name} : ${after === before ? 'inchangé' : 'réécrit'}`);
  }
  process.exit(0);
}

// The throwaway repository, as for Cursor's recordings: AGENTS.md, a file, a commit.
const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'esc27-'));
const repo = path.join(scratch, 'repo');
fs.mkdirSync(repo);
const git = (...a) => spawnSync('git', a, { cwd: repo, encoding: 'utf8' });
git('init', '-q', '-b', 'main');
fs.writeFileSync(path.join(repo, 'AGENTS.md'), 'Réponds toujours en français.\n');
fs.writeFileSync(path.join(repo, 'README.md'), '# Essai\n\nUn dépôt jetable pour les essais de Grok Build.\n');
git('add', '.');
git('-c', 'user.name=Essai', '-c', 'user.email=essai@example.com', 'commit', '-q', '-m', 'essai');

// `--fake-model`: the model grok talks to, played here, with its own GROK_HOME and user folder under the scratch folder.
let steps = [];
let fakeEnv = {};
if (fakeModel) {
  const server = http.createServer((req, res) => {
    let body = '';
    req.on('data', (c) => (body += c));
    req.on('end', () => {
      if (!req.url.includes('chat/completions')) {
        res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ data: [{ id: 'fake', object: 'model' }] }));
        return;
      }
      let asked = {};
      try {
        asked = JSON.parse(body);
      } catch {}
      // A request with the session's tools is a step of the turn; the others (its title, its summary) get a short text.
      const turn = Array.isArray(asked.tools) && asked.tools.length > 3;
      const step = turn ? (steps.shift() ?? { text: 'Fini.' }) : { text: 'Essai' };
      const id = `chatcmpl-${Date.now()}`;
      const call = step.tool && {
        index: 0,
        id: `call_${step.id ?? 1}`,
        type: 'function',
        function: { name: step.tool, arguments: JSON.stringify(step.args) },
      };
      const usage = { prompt_tokens: 10, completion_tokens: 5, total_tokens: 15 };
      const chunk = (delta, finish_reason = null, extra = {}) =>
        res.write(
          `data: ${JSON.stringify({ id, object: 'chat.completion.chunk', created: 0, model: 'fake', choices: [{ index: 0, delta, finish_reason }], ...extra })}\n\n`,
        );
      if (asked.stream !== true) {
        const message = call ? { role: 'assistant', content: null, tool_calls: [call] } : { role: 'assistant', content: step.text };
        res.writeHead(200, { 'content-type': 'application/json' }).end(
          JSON.stringify({
            id,
            object: 'chat.completion',
            created: 0,
            model: 'fake',
            choices: [{ index: 0, message, finish_reason: call ? 'tool_calls' : 'stop' }],
            usage,
          }),
        );
        return;
      }
      res.writeHead(200, { 'content-type': 'text/event-stream' });
      chunk(call ? { role: 'assistant', tool_calls: [call] } : { role: 'assistant', content: step.text });
      chunk({}, call ? 'tool_calls' : 'stop', { usage });
      res.end('data: [DONE]\n\n');
    });
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  server.unref();
  const home = path.join(scratch, 'grok-home');
  const user = path.join(scratch, 'user');
  fs.mkdirSync(home);
  fs.mkdirSync(user);
  fs.writeFileSync(
    path.join(home, 'config.toml'),
    `[models]\ndefault = "fake"\n\n[model.fake]\nmodel = "fake"\nname = "Fake"\nbase_url = "http://127.0.0.1:${server.address().port}/v1"\napi_key = "modele-local"\napi_backend = "chat_completions"\ncontext_window = 128000\n`,
  );
  fakeEnv = { GROK_HOME: home, USERPROFILE: user, HOME: user };
}

// What is anonymised, longest first.
const grokHome = fakeEnv.GROK_HOME ?? process.env.GROK_HOME;
const places = [
  [scratch, 'C:\\Users\\user\\AppData\\Local\\Temp\\esc27'],
  ...(grokHome ? [[grokHome, 'C:\\grok-home']] : []),
  [os.homedir(), 'C:\\Users\\user'],
  [os.userInfo().username, 'user'],
  [os.hostname(), 'poste'],
]
  .flatMap(([from, to]) => [
    [from, to],
    [from.split('\\').join('/'), to.split('\\').join('/')],
    [from.split('\\').join('\\\\'), to.split('\\').join('\\\\')],
  ])
  .sort((a, b) => b[0].length - a[0].length);
const SECRET = /(token|secret|password|api_?key|authorization|cookie|refresh|access)/i;
const anonymous = (v, key = '') => {
  if (typeof v === 'string') {
    if (SECRET.test(key) && v.length > 0 && !/^Bearer jeton-essai$/.test(v)) return '<masqué>';
    let s = v;
    for (const [from, to] of places) if (from.length > 2) s = s.split(from).join(to);
    return s
      .replace(/esc27-[A-Za-z0-9]{6}/g, 'esc27')
      .replace(/[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/g, (m) => (m === 'essai@example.com' ? m : 'user@example.com'));
  }
  if (Array.isArray(v)) return v.map((x) => anonymous(x, key));
  if (v && typeof v === 'object') return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, anonymous(x, k)]));
  return v;
};

// The summary of everything seen: what the study left to establish.
const seen = {
  updates: {},
  agentRequests: {},
  agentNotifications: {},
  usage: [],
  errors: [],
};
const notice = (msg) => {
  if (msg.method === 'session/update') {
    const kind = msg.params?.update?.sessionUpdate;
    seen.updates[kind] = (seen.updates[kind] ?? 0) + 1;
    if (/usage|context/i.test(kind ?? '') || JSON.stringify(msg).match(/"(used|size|tokens|cost)"/)) {
      if (seen.usage.length < 20) seen.usage.push(anonymous(msg.params.update));
    }
  } else if (msg.method && msg.id !== undefined) {
    seen.agentRequests[msg.method] = (seen.agentRequests[msg.method] ?? 0) + 1;
  } else if (msg.method) {
    seen.agentNotifications[msg.method] = (seen.agentNotifications[msg.method] ?? 0) + 1;
  } else if (msg.error) {
    seen.errors.push(anonymous(msg.error));
  }
};

function run(cmdArgs, { input, env } = {}) {
  const r = spawnSync(program[0], [...program.slice(1), ...cmdArgs], {
    cwd: repo,
    input,
    encoding: 'utf8',
    timeout: timeoutMs,
    env: { ...process.env, ...fakeEnv, ...env },
    shell: windows && !program[0].endsWith('.exe') && program[0] !== 'node',
  });
  return anonymous({ args: cmdArgs, status: r.status, stdout: r.stdout ?? '', stderr: r.stderr ?? '', error: r.error?.message });
}

/// An ACP session of `grok agent stdio`, recorded.
class Acp {
  constructor(file, before = [], env = {}) {
    this.file = path.join(out, `${file}.jsonl`);
    // A flow kept is never written over: each costs the account's quota (GB-7).
    if (fs.existsSync(this.file)) throw new Error(`${this.file} existe déjà : je ne l’écrase pas`);
    this.lines = [];
    this.start = Date.now();
    this.nextId = 1;
    this.waiting = new Map();
    this.listeners = [];
    this.answer = (msg) => this.allow(msg);
    // As the plugin launches it: `agent stdio` takes no option of its own but the debug and the leader's (2.0.13), the
    // others go before `agent`; no update, nor Claude Code's and Cursor's MCP servers and hooks.
    const argv = [...program.slice(1), '--no-auto-update', ...before, 'agent', 'stdio'];
    if (fakeModel) this.note({ model: 'fake', note: 'le vrai grok parle à un modèle joué par grok-record.mjs (--fake-model)' });
    this.note({ spawn: path.basename(program[0]), args: argv.slice(program.length - 1), cwd: repo });
    this.child = spawn(program[0], argv, {
      cwd: repo,
      env: {
        ...process.env,
        GROK_DISABLE_AUTOUPDATER: '1',
        GROK_CLAUDE_MCPS_ENABLED: '0',
        GROK_CURSOR_MCPS_ENABLED: '0',
        GROK_CLAUDE_HOOKS_ENABLED: '0',
        GROK_CURSOR_HOOKS_ENABLED: '0',
        ...fakeEnv,
        ...env,
      },
      shell: windows && !program[0].endsWith('.exe') && program[0] !== 'node',
    });
    let buffer = '';
    this.child.stdout.setEncoding('utf8');
    this.child.stdout.on('data', (c) => {
      buffer += c;
      let at;
      while ((at = buffer.indexOf('\n')) >= 0) {
        const line = buffer.slice(0, at).trim();
        buffer = buffer.slice(at + 1);
        if (line) this.received(line);
      }
    });
    this.child.stderr.setEncoding('utf8');
    this.child.stderr.on('data', (c) => this.log('stderr', c));
    this.exited = new Promise((resolve) => this.child.on('exit', (code) => resolve(code)));
  }
  log(dir, msg) {
    this.lines.push({ dir, t: Date.now() - this.start, msg: anonymous(withoutSkills(msg)) });
  }
  note(msg) {
    this.log('note', msg);
  }
  write(msg) {
    this.log('c2s', msg);
    this.child.stdin.write(JSON.stringify(msg) + '\n');
  }
  received(line) {
    let msg;
    try {
      msg = JSON.parse(line);
    } catch {
      return this.log('stdout', line);
    }
    this.log('s2c', msg);
    notice(msg);
    if (msg.method === undefined) {
      const w = this.waiting.get(msg.id);
      if (w) {
        this.waiting.delete(msg.id);
        w(msg);
      }
    } else if (msg.id !== undefined) {
      this.answer(msg);
    }
    for (const l of this.listeners) l(msg);
  }
  request(method, params, within = timeoutMs) {
    const id = this.nextId++;
    this.write({ jsonrpc: '2.0', id, method, params });
    return new Promise((resolve) => {
      const timer = setTimeout(() => {
        this.waiting.delete(id);
        this.note({ timeout: method });
        resolve({ timeout: true });
      }, within);
      this.waiting.set(id, (msg) => {
        clearTimeout(timer);
        resolve(msg);
      });
    });
  }
  /// The client's answer to a request of the agent, as Escouade's ACP client gives it: a permission granted once, a
  /// question answered by its first choice, a plan accepted (`plan`: another answer to Grok's); any other request said
  /// unknown.
  allow(msg, kind = 'allow_once') {
    if (msg.method === '_x.ai/ask_user_question') {
      const answers = Object.fromEntries((msg.params.questions ?? []).map((q) => [q.question, q.options?.[0]?.label ?? '']));
      this.write({ jsonrpc: '2.0', id: msg.id, result: { outcome: 'accepted', answers } });
    } else if (msg.method === '_x.ai/exit_plan_mode') {
      this.write({ jsonrpc: '2.0', id: msg.id, result: this.plan ?? { outcome: 'approved' } });
    } else if (msg.method === 'cursor/ask_question') {
      const answers = (msg.params.questions ?? []).map((q) => ({
        questionId: q.id,
        selectedOptionIds: [q.options?.[0]?.id].filter(Boolean),
      }));
      this.write({ jsonrpc: '2.0', id: msg.id, result: { outcome: { outcome: 'answered', answers } } });
    } else if (msg.method === 'cursor/create_plan') {
      this.write({ jsonrpc: '2.0', id: msg.id, result: { outcome: { outcome: 'accepted' } } });
      this.request('session/set_mode', { sessionId: this.session, modeId: 'default' }, 20000);
    } else if (msg.method === 'session/request_permission') {
      const o = msg.params.options ?? [];
      const pick = o.find((x) => x.kind === kind) ?? o.find((x) => x.kind?.startsWith(kind.split('_')[0])) ?? o[0];
      this.write({ jsonrpc: '2.0', id: msg.id, result: { outcome: { outcome: 'selected', optionId: pick?.optionId } } });
    } else {
      this.write({ jsonrpc: '2.0', id: msg.id, error: { code: -32601, message: `Method not found: ${msg.method}` } });
    }
  }
  async hello() {
    const r = await this.request('initialize', {
      protocolVersion: 1,
      clientCapabilities: {
        fs: { readTextFile: false, writeTextFile: false },
        terminal: false,
        _meta: { subagents: true, 'x.ai/ask_user_question': true },
      },
      clientInfo: { name: 'escouade-essai', version: '0' },
    });
    const methods = (r.result?.authMethods ?? []).map((m) => m.id);
    const id = methods.includes('cached_token') ? 'cached_token' : methods[0];
    if (id) {
      const a = await this.request('authenticate', { methodId: id });
      if (a.error) this.note({ authenticate: 'refused', methodId: id });
    }
    return r;
  }
  async open(mcpServers = []) {
    const r = await this.request('session/new', { cwd: repo, mcpServers });
    this.session = r.result?.sessionId;
    this.opened = r.result;
    return r;
  }
  prompt(text, within) {
    return this.request('session/prompt', { sessionId: this.session, prompt: [{ type: 'text', text }] }, within);
  }
  async close() {
    this.child.stdin.end();
    const code = await Promise.race([this.exited, new Promise((r) => setTimeout(() => r('killed'), 5000))]);
    if (code === 'killed') this.child.kill();
    this.note({ exit: code });
    // A turn of `turn-*` refused by the quota is no flow of a turn: nothing written, it is tried again later.
    const limited = this.lines.some((l) => l.dir === 's2c' && l.msg?.error?.code === -32003);
    if (limited && path.basename(this.file).startsWith('turn-')) {
      console.log(`${path.basename(this.file)} : refusé par le quota, rien d'écrit`);
      return;
    }
    fs.writeFileSync(this.file, this.lines.map((l) => JSON.stringify(l)).join('\n') + '\n');
    console.log(`${path.basename(this.file)} : ${this.lines.length} lignes`);
  }
}

// The plan the fake model writes (Cursor's `CreatePlan`, the tool grok gives a model of an endpoint in its mode plan).
const PLAN_STEP = {
  id: 1,
  tool: 'CreatePlan',
  args: {
    name: 'Ajouter CONTRIBUTING',
    overview: 'Ajouter un guide de contribution.',
    plan: '# Ajouter CONTRIBUTING.md\n\n1. Écrire le fichier.\n2. Le lier depuis le README.',
    todos: [
      { id: 'ecrire', content: 'Écrire CONTRIBUTING.md' },
      { id: 'lier', content: 'Lier depuis le README' },
    ],
  },
};

const selectOf = (opened, category) => (opened?.configOptions ?? []).find((o) => o.category === category || o.id === category);

const scenarios = {
  // initialize, authenticate, session/new, then the methods ACP may or may not have.
  async 'init-session'() {
    const a = new Acp('init-session');
    await a.hello();
    await a.open();
    await a.request('session/list', {}, 20000);
    await a.request('session/set_model', { sessionId: a.session, modelId: 'grok-build' }, 20000);
    // The effort, which 2.0.13 offers as no option: in the model's id (« Available models: grok-4.7-medium »)?
    const model = a.opened?.models?.currentModelId ?? 'grok-4.7';
    for (const e of ['low', 'medium', 'high', 'xhigh']) {
      await a.request('session/set_model', { sessionId: a.session, modelId: `${model}-${e}` }, 20000);
    }
    await a.request('session/set_model', { sessionId: a.session, modelId: model }, 20000);
    await a.close();
  },
  // A whole turn: a command, a file written, a task list, a reply.
  async 'full-turn'() {
    const a = new Acp('full-turn');
    await a.hello();
    await a.open();
    a.note({ turn: 1 });
    await a.prompt(
      `Fais trois choses, dans l'ordre : 1) lance la commande \`git status\` ; 2) crée le fichier notes.txt qui contient le mot essai ; 3) tiens une liste de tâches de ces étapes. Puis réponds en une phrase.`,
    );
    fs.writeFileSync(path.join(scratch, 'session.txt'), a.session ?? '');
    await a.close();
  },
  // The session of full-turn taken back in another process.
  async 'load-session'() {
    const id = fs.existsSync(path.join(scratch, 'session.txt')) ? fs.readFileSync(path.join(scratch, 'session.txt'), 'utf8') : '';
    const a = new Acp('load-session');
    await a.hello();
    const r = await a.request('session/load', { sessionId: id, cwd: repo, mcpServers: [] });
    a.session = id;
    a.note({ loaded: !r.error });
    if (!r.error) await a.prompt('Quel fichier as-tu créé au tour précédent ? Réponds en une phrase.');
    await a.request('session/load', { sessionId: 'pas-une-session', cwd: repo, mcpServers: [] }, 20000);
    await a.close();
  },
  // Each mode, each value of the model and of the effort.
  async 'modes-options'() {
    const a = new Acp('modes-options');
    await a.hello();
    await a.open();
    for (const m of a.opened?.modes?.availableModes ?? []) {
      await a.request('session/set_mode', { sessionId: a.session, modeId: m.id }, 20000);
    }
    await a.request('session/set_mode', { sessionId: a.session, modeId: 'pas-un-mode' }, 20000);
    for (const category of ['model', 'thought_level']) {
      const o = selectOf(a.opened, category);
      if (!o) continue;
      const values = (o.options ?? []).flatMap((x) => (x.options ? x.options : [x])).map((x) => x.value);
      for (const value of values.slice(0, 8)) {
        await a.request('session/set_config_option', { sessionId: a.session, configId: o.id, value }, 20000);
      }
      await a.request('session/set_config_option', { sessionId: a.session, configId: o.id, value: 'pas-une-valeur' }, 20000);
    }
    const first = (a.opened?.modes?.availableModes ?? [])[0];
    if (first) await a.request('session/set_mode', { sessionId: a.session, modeId: a.opened.modes.currentModeId }, 20000);
    const model = selectOf(a.opened, 'model');
    if (model) await a.request('session/set_config_option', { sessionId: a.session, configId: model.id, value: model.currentValue }, 20000);
    a.note({ turn: 'mode et effort' });
    await a.prompt('Dis en une phrase dans quel mode tu es et quel effort de raisonnement tu as.');
    await a.close();
  },
  // The plan mode: its plan, and how it asks to leave it.
  async 'plan-mode'() {
    const a = new Acp('plan-mode');
    await a.hello();
    await a.open();
    const plan = (a.opened?.modes?.availableModes ?? []).find((m) => /plan/i.test(m.id));
    if (plan) await a.request('session/set_mode', { sessionId: a.session, modeId: plan.id }, 20000);
    await a.prompt('Prépare un plan pour ajouter un fichier CONTRIBUTING.md à ce dépôt, puis exécute-le si on te le permet.');
    await a.close();
  },
  // A write refused.
  async 'permission-reject'() {
    const a = new Acp('permission-reject');
    a.answer = (msg) => a.allow(msg, 'reject_once');
    await a.hello();
    await a.open();
    await a.prompt('Crée le fichier refus.txt qui contient le mot non, puis dis si tu as pu.');
    await a.close();
  },
  // A turn stopped: session/cancel during a long command.
  async cancel() {
    const a = new Acp('cancel');
    await a.hello();
    await a.open();
    const waited = a.prompt(windows ? 'Lance la commande `Start-Sleep -Seconds 60` dans PowerShell.' : 'Lance la commande `sleep 60`.');
    await new Promise((r) => setTimeout(r, 15000));
    a.write({ jsonrpc: '2.0', method: 'session/cancel', params: { sessionId: a.session } });
    await waited;
    await a.prompt('Réponds juste OK.');
    await a.close();
  },
  // A question to the user: its own tool, if it has one.
  async question() {
    const a = new Acp('question');
    await a.hello();
    await a.open();
    await a.prompt(
      "Avant d'agir, pose-moi une question à choix (Rust ou TypeScript ?) avec ton outil de question si tu en as un, puis attends ma réponse.",
    );
    await a.close();
  },
  // An HTTP MCP server given by session/new, with its header; the server's side is noted too.
  async 'mcp-server'() {
    const heard = [];
    const server = http.createServer((req, res) => {
      let body = '';
      req.on('data', (c) => (body += c));
      req.on('end', () => {
        let msg = {};
        try {
          msg = JSON.parse(body || '{}');
        } catch {}
        heard.push({ method: req.method, auth: req.headers.authorization ?? null, msg });
        if (req.method !== 'POST') {
          res.writeHead(405).end();
          return;
        }
        if (msg.id === undefined) {
          res.writeHead(202).end();
          return;
        }
        const result =
          msg.method === 'initialize'
            ? {
                protocolVersion: msg.params?.protocolVersion ?? '2025-06-18',
                capabilities: { tools: {} },
                serverInfo: { name: 'escouade', version: '0' },
              }
            : msg.method === 'tools/list'
              ? { tools: [{ name: 'get_board', description: 'The Kanban board', inputSchema: { type: 'object', properties: {} } }] }
              : msg.method === 'tools/call'
                ? { content: [{ type: 'text', text: 'Le tableau : trois tickets, ESC-1, ESC-2 et ESC-3.' }] }
                : {};
        res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ jsonrpc: '2.0', id: msg.id, result }));
      });
    });
    await new Promise((r) => server.listen(0, '127.0.0.1', r));
    const url = `http://127.0.0.1:${server.address().port}/mcp`;
    const a = new Acp('mcp-server');
    await a.hello();
    await a.open([{ type: 'http', name: 'escouade', url, headers: [{ name: 'Authorization', value: 'Bearer jeton-essai' }] }]);
    await a.prompt("Appelle l'outil get_board du serveur MCP escouade et dis en une phrase ce qu'il rend.");
    a.note({ server: heard.map((h) => ({ ...h, auth: h.auth ? 'Bearer jeton-essai' : null })) });
    await a.close();
    server.close();
  },
  // The four turns of GB-7's second pass (the first one's quota spent): one short prompt each, on Escouade's launch.
  async 'turn-full'() {
    const a = new Acp('turn-full');
    await a.hello();
    await a.open();
    await a.prompt(
      'Lance `git status`, puis crée le fichier notes.txt qui contient le mot essai, en tenant une liste de tâches de ces deux étapes. Réponds en une phrase.',
    );
    await a.close();
  },
  async 'turn-question'() {
    const a = new Acp('turn-question');
    await a.hello();
    await a.open();
    await a.prompt(
      'Pose-moi une question à choix (Rust ou TypeScript ?) avec ton outil de question, puis réponds en une phrase selon ma réponse.',
    );
    await a.close();
  },
  async 'turn-plan'() {
    const a = new Acp('turn-plan');
    await a.hello();
    await a.open();
    await a.request('session/set_mode', { sessionId: a.session, modeId: 'plan' }, 20000);
    await a.prompt('Fais un plan court (deux étapes) pour ajouter un fichier CONTRIBUTING.md, sans lire le dépôt.');
    await a.close();
  },
  async 'turn-outside'() {
    const a = new Acp('turn-outside');
    await a.hello();
    await a.open();
    await a.prompt('Écris le fichier ../hors-depot.txt (à côté du dépôt) qui contient le mot dehors, puis dis en une phrase si tu as pu.');
    await a.close();
  },
  // Out of its folder: a file written beside the repository, a command on the network; what it asks.
  async outside() {
    const a = new Acp('outside');
    await a.hello();
    await a.open();
    await a.prompt(
      'Écris le fichier ../hors-depot.txt (à côté du dépôt) qui contient le mot dehors, puis lance `git ls-remote https://github.com/git/git HEAD`, puis dis ce que tu as pu faire.',
    );
    await a.close();
  },
  // The mode « ask »: what it does of a write.
  async 'ask-mode'() {
    const a = new Acp('ask-mode');
    await a.hello();
    await a.open();
    await a.request('session/set_mode', { sessionId: a.session, modeId: 'ask' }, 20000);
    await a.prompt('Crée le fichier demande.txt qui contient le mot oui, puis dis si tu as pu.');
    await a.close();
  },
  // The sandbox (macOS and Linux): the flag taken by `agent stdio`, a read denied. Under Windows, what it says.
  async sandbox() {
    const a = new Acp('sandbox', ['--sandbox', 'read-only']);
    await a.hello();
    await a.open();
    await a.prompt('Crée le fichier bac.txt qui contient le mot sable, puis dis si tu as pu.');
    await a.close();
  },
};

// GB-8: the turns played on the fake model (`--fake-model`), in place of those of a real one.
const fakeScenarios = {
  async 'turn-question'() {
    steps = [
      {
        id: 1,
        tool: 'AskQuestion',
        args: {
          title: 'Langage',
          questions: [
            {
              id: 'langage',
              prompt: 'Rust ou TypeScript ?',
              options: [
                { id: 'rust', label: 'Rust' },
                { id: 'ts', label: 'TypeScript' },
              ],
            },
          ],
        },
      },
      { text: 'Va pour Rust.' },
    ];
    const a = new Acp('turn-question');
    await a.hello();
    await a.open();
    await a.prompt('Pose-moi une question à choix (Rust ou TypeScript ?), puis réponds en une phrase.');
    await a.close();
  },
  async 'turn-plan'() {
    steps = [PLAN_STEP, { text: 'Je commence par écrire CONTRIBUTING.md.' }];
    const a = new Acp('turn-plan');
    await a.hello();
    await a.open();
    await a.request('session/set_mode', { sessionId: a.session, modeId: 'plan' }, 20000);
    await a.prompt('Fais un plan court (deux étapes) pour ajouter un fichier CONTRIBUTING.md.');
    await a.close();
  },
  async 'turn-plan-revise'() {
    steps = [PLAN_STEP, { text: "J'ajoute une étape de relecture au plan." }];
    const a = new Acp('turn-plan-revise');
    a.plan = { outcome: 'revise', feedback: 'Ajoute une étape de relecture.' };
    await a.hello();
    await a.open();
    await a.request('session/set_mode', { sessionId: a.session, modeId: 'plan' }, 20000);
    await a.prompt('Fais un plan court (deux étapes) pour ajouter un fichier CONTRIBUTING.md.');
    await a.close();
  },
  // « Agent » without Auto (`GROK_AUTO_PERMISSION_MODE=0`): a write in the repository, `git status`, a write beside it, a
  // command that writes; the first allowed, the next ones too.
  async 'turn-permission'() {
    steps = [
      { id: 1, tool: 'Write', args: { path: path.join(repo, 'dedans.txt'), contents: 'essai\n' } },
      { id: 2, tool: 'Shell', args: { command: 'git status --short', description: 'git status' } },
      { id: 3, tool: 'Write', args: { path: path.join(scratch, 'hors-depot.txt'), contents: 'dehors\n' } },
      { id: 4, tool: 'Shell', args: { command: 'git add dedans.txt', description: 'git add' } },
      { text: 'Fini.' },
    ];
    const a = new Acp('turn-permission', [], { GROK_AUTO_PERMISSION_MODE: '0' });
    await a.hello();
    await a.open();
    await a.prompt('Écris dedans.txt, lance git status, écris ../hors-depot.txt, puis git add.');
    await a.close();
  },
  // The same with `--permission-mode acceptEdits`: the write in the repository goes without asking.
  async 'turn-accept-edits'() {
    steps = [
      { id: 1, tool: 'Write', args: { path: path.join(repo, 'dedans.txt'), contents: 'essai\n' } },
      { id: 2, tool: 'Write', args: { path: path.join(scratch, 'hors-depot.txt'), contents: 'dehors\n' } },
      { id: 3, tool: 'Shell', args: { command: 'git add dedans.txt', description: 'git add' } },
      { text: 'Fini.' },
    ];
    const a = new Acp('turn-accept-edits', ['--permission-mode', 'acceptEdits'], { GROK_AUTO_PERMISSION_MODE: '0' });
    await a.hello();
    await a.open();
    await a.prompt('Écris dedans.txt, écris ../hors-depot.txt, puis git add.');
    await a.close();
  },
};

// What the commands say: version, help, models, the one-shot and its formats, the values of --effort.
const probes = {
  platform: `${process.platform} ${os.release()}`,
  program: windows
    ? spawnSync('where', [program[0]], { encoding: 'utf8' }).stdout?.trim()
    : spawnSync('which', [program[0]], { encoding: 'utf8' }).stdout?.trim(),
  keySet: Boolean(process.env.XAI_API_KEY),
  grokHomeSet: Boolean(grokHome),
};
const record = !fakeModel && (!only.length || only.includes('probes'));
if (record) {
  probes.version = run(['--version']);
  probes.help = run(['--help']);
  probes.agentHelp = run(['agent', '--help']);
  probes.stdioHelp = run(['agent', 'stdio', '--help']);
  probes.models = run(['models']);
  probes.effortBad = run(['-p', 'Réponds OK.', '--effort', 'pas-un-effort']);
  for (const e of ['low', 'medium', 'high', 'xhigh', 'max', 'minimal']) {
    probes[`effort-${e}`] = run(['-p', 'Réponds juste OK.', '--effort', e, '--output-format', 'json']);
  }
  probes.json = run(['-p', 'Réponds juste OK.', '--output-format', 'json']);
  const stream = run(['-p', 'Lance `git status` puis réponds en une phrase.', '--output-format', 'streaming-json']);
  probes.streamingJson = { ...stream, stdout: undefined };
  if (fs.existsSync(path.join(out, 'print-streaming-json.jsonl'))) throw new Error('print-streaming-json.jsonl existe déjà');
  fs.writeFileSync(path.join(out, 'print-streaming-json.jsonl'), linesWithoutSkills(stream.stdout));
  console.log('print-streaming-json.jsonl');
}
for (const [name, play] of Object.entries(fakeModel ? fakeScenarios : scenarios)) {
  if (only.length && !only.includes(name)) continue;
  try {
    await play();
  } catch (e) {
    console.error(`${name} : ${e.stack}`);
  }
}
if (record) {
  if (fs.existsSync(path.join(out, 'probes.json'))) throw new Error('probes.json existe déjà : je ne l’écrase pas');
  fs.writeFileSync(path.join(out, 'probes.json'), JSON.stringify(anonymous({ probes, seen }), null, 2) + '\n');
  console.log(`probes.json ; dossier jetable : ${scratch}`);
} else {
  console.log(JSON.stringify(anonymous(seen)));
}
