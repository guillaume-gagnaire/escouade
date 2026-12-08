#!/usr/bin/env node
// A fake `grok` (Grok Build CLI 2.0.13, SpaceXAI) for the tests of the plugin dev.escouade.grok (GB-3, docs/GROK-BUILD.md
// §3.10), following the flows recorded on the real one (`tests/fixtures/grok/`, GB-7), without a network nor an account:
//   grok --version                         — `grok 2.0.13 (…) [unified]` ($FAKE_GROK_VERSION for another);
//   options of `grok` itself (`--no-auto-update`, `--sandbox`…) — before its subcommand: after `agent stdio` or
//                                            `models`, « error: unexpected argument », as 2.0.13 says it;
//   grok agent stdio | grok acp            — ACP v1, one message a line: `initialize` gives `authMethods` (`cached_token`,
//                                            `grok.com`; `xai.api_key` with $XAI_API_KEY) and no session opens before
//                                            `authenticate` (`cached_token` needs the sign-in kept in $GROK_HOME/auth.json);
//                                            `session/new` keeps its `mcpServers`, offers its modes (default « Agent »,
//                                            plan, ask), its models (grok-4.7) and its one option, `model` (no effort);
//                                            `session/load` replays a session kept in $GROK_HOME/sessions/; beside ACP,
//                                            `_x.ai/*` notifications (its models, its turn's end and usage);
//   grok -p [<prompt>] --output-format json — one object, `text`, `sessionId` and `stopReason`; the prompt read on its
//                                            input when `-p` has none;
//   grok models                            — its words: « You are logged in with cursor.com. », the default, the list;
//   grok usage --json                      — its plan's usage limit as 2.0.13 prints it (GB-9): a Free account half used,
//                                            reset the next month, or $GROK_HOME/fake-usage.json when there; « Error: Not
//                                            signed in. » and 1 with neither sign-in nor key; logged as {usage: {argv}};
//   grok login --device-auth               — a code to type, then the sign-in kept in $GROK_HOME/auth.json;
//   grok login                             — the browser's sign-in, as if made at once, kept there too (GB-4);
//   grok logout                            — that sign-in taken away;
//   grok [--resume <id> | --session-id <uuid>] … — its interface, in a terminal (`fake-grok-tui.mjs`, GB-4).
// The words of a prompt pick what it plays: bonjour (or anything else) — a reply; commande — `cargo test`, asked as
// ESC-92 found (none in « Ask »); écris — a write in the repository, asked as well; question — its question (GB-8):
// `_x.ai/ask_user_question` to a client that says it takes it (`clientCapabilities._meta["x.ai/ask_user_question"]`),
// `cursor/ask_question` to another, the answer read as 2.0.13 reads it; quota — the turn refused (`-32003`, « You've hit
// your usage limit »); plan — in its mode plan, its plan to approve (`_x.ai/exit_plan_mode`, then `cursor/create_plan`
// when the client does not know it: `approved` leaves the mode plan, anything else is « revise »), in another mode its
// tasks (`sessionUpdate: plan`); longtemps — a turn of ten minutes (ESC-96); mode — the mode it is in; modèle — its model; serveurs — the MCP servers its session
// was given (no token).
// What it was given goes to $FAKE_GROK_LOG when set: {launch: {argv, cwd, grokHome, env, keyGiven}} (the names of the
// variables Escouade sets, the presence of the key, never its value), then each message, as {dir, msg}.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import crypto from 'node:crypto';

const given = process.argv.slice(2);
// As 2.0.13 parses them: the options of `grok` itself (`--no-auto-update`, `--sandbox`…) come before its subcommand;
// `agent stdio` and `models` take none of them after (« error: unexpected argument »). `argv` is what follows those
// options, its subcommand first, with `--sandbox` and its profile kept for the sandbox below.
const SUBCOMMANDS = ['agent', 'acp', 'models', 'login', 'version', 'usage'];
const WITH_VALUE = ['--sandbox', '-m', '--model', '--effort', '--reasoning-effort', '--permission-mode', '--output-format'];
let sub = given.length;
for (let i = 0; i < given.length; i++) {
  if (SUBCOMMANDS.includes(given[i])) {
    sub = i;
    break;
  }
  if (WITH_VALUE.includes(given[i])) i++;
}
const tail = given.slice(sub);
// `agent` takes its own options before `stdio` (`--always-approve`), none after.
const after =
  tail[0] === 'agent'
    ? tail.slice(tail.indexOf('stdio') + 1)
    : tail[0] === 'models'
      ? tail.slice(1)
      : tail[0] === 'usage'
        ? tail.slice(1).filter((a) => a !== '--json')
        : [];
const refused = after.find((a) => a.startsWith('-') && a !== '--debug');
if (refused) {
  console.error(`error: unexpected argument '${refused}' found\n\nUsage: grok ${tail[0]} [OPTIONS]`);
  process.exit(2);
}
const sandboxGiven = given.slice(0, sub).indexOf('--sandbox');
const argv = sub < given.length ? [...tail, ...(sandboxGiven >= 0 ? ['--sandbox', given[sandboxGiven + 1]] : [])] : given;
// What it asks (ESC-92 on the real 2.0.13): with its Auto on (seeded from Claude Code's `permissions.defaultMode`),
// nothing; with `GROK_AUTO_PERMISSION_MODE=0`, « Agent » asks each write and each command that does more than read, a
// write in the repository goes without asking under `--permission-mode acceptEdits`, and `agent --always-approve` asks
// nothing.
const autoOff = process.env.GROK_AUTO_PERMISSION_MODE === '0';
const alwaysApprove = tail[0] === 'agent' && tail.includes('--always-approve');
const permissionMode = given.slice(0, sub).indexOf('--permission-mode');
const acceptEdits = permissionMode >= 0 && given[permissionMode + 1] === 'acceptEdits';
const logFile = process.env.FAKE_GROK_LOG;
const log = (entry) => logFile && fs.appendFileSync(logFile, JSON.stringify(entry) + '\n');
const home = process.env.GROK_HOME || path.join(os.homedir(), '.grok');
const WATCHED = [
  'GROK_DISABLE_AUTOUPDATER',
  'GROK_CLAUDE_MCPS_ENABLED',
  'GROK_CURSOR_MCPS_ENABLED',
  'GROK_CLAUDE_HOOKS_ENABLED',
  'GROK_CURSOR_HOOKS_ENABLED',
  'GROK_SANDBOX',
  'GROK_AUTO_PERMISSION_MODE',
];
const env = Object.fromEntries(WATCHED.filter((k) => process.env[k] !== undefined).map((k) => [k, process.env[k]]));
log({
  launch: {
    argv: given,
    cwd: process.cwd(),
    grokHome: process.env.GROK_HOME ?? null,
    env,
    keyGiven: Boolean(process.env.XAI_API_KEY),
  },
});

// `--sandbox <profile>`: its profile read in $GROK_HOME/sandbox.toml as the real one reads it (a built-in name, or a
// table `[profiles.<name>]` with `extends`, `deny`, `read_write`), logged as {sandbox: {profile, extends, deny,
// readWrite}}; a profile it does not find, and it does not start. Its `deny` is held on the files the prompts
// `lis <path>` read: a path and what it holds, or a glob (`*`, `**`, `?`, `[`).
const BUILT_IN = ['off', 'workspace', 'devbox', 'read-only', 'strict'];
const sandboxAt = argv.indexOf('--sandbox');
let sandbox = null;
if (sandboxAt >= 0) {
  const profile = argv[sandboxAt + 1];
  if (BUILT_IN.includes(profile)) {
    sandbox = { profile, extends: profile, deny: [], readWrite: [] };
  } else {
    let text = '';
    try {
      text = fs.readFileSync(path.join(home, 'sandbox.toml'), 'utf8');
    } catch {}
    const header = `[profiles.${profile}]`;
    const table = [];
    let inside = false;
    for (const line of text.split('\n')) {
      const t = line.trim();
      if (t.startsWith('[')) inside = t === header;
      else if (inside) table.push(t);
    }
    if (!text.split('\n').some((l) => l.trim() === header)) {
      log({ sandbox: { profile, missing: true } });
      console.error(`Error: unknown sandbox profile ${profile}`);
      process.exit(2);
    }
    const value = (key, otherwise) => {
      const l = table.find((t) => t.startsWith(`${key} =`));
      return l === undefined ? otherwise : JSON.parse(l.slice(l.indexOf('=') + 1).trim());
    };
    sandbox = {
      profile,
      extends: value('extends', 'workspace'),
      deny: value('deny', []),
      readWrite: value('read_write', []),
    };
  }
  log({ sandbox });
}
const special = new Set(['.', '+', '^', '$', '(', ')', '{', '}', '|', '\\', ']']);
const globRe = (g) => {
  let re = '^';
  for (let i = 0; i < g.length; i++) {
    const c = g[i];
    if (c === '*' && g[i + 1] === '*') {
      re += '.*';
      i++;
    } else if (c === '*') re += '[^/]*';
    else if (c === '?') re += '.';
    else if (c === '[') re += '\\[';
    else re += special.has(c) ? `\\${c}` : c;
  }
  return new RegExp(`${re}$`);
};
const denied = (file) => {
  const f = file.split('\\').join('/');
  return (sandbox?.deny ?? []).some((d) => {
    if (/[*?[]/.test(d)) return globRe(d).test(f);
    const dir = d.replace(/\/+$/, '');
    return f === dir || f.startsWith(`${dir}/`);
  });
};

if (argv.includes('--version') || argv[0] === 'version') {
  // As 2.0.13 says it (GB-7); $FAKE_GROK_VERSION for another.
  console.log(
    process.env.FAKE_GROK_VERSION ? `grok ${process.env.FAKE_GROK_VERSION}` : 'grok 2.0.13 (c886b8920efa, public 1.0.104) [unified]',
  );
  process.exit(0);
}

// What a Free account signed in by Cursor is offered (2.0.13, GB-7): Grok 4.7 alone, with no effort level.
const MODELS = ['grok-4.7'];
const authFile = path.join(home, 'auth.json');

if (argv[0] === 'models') {
  // Its words, as 2.0.13 prints them.
  console.log(`You are logged in with cursor.com.\n\nDefault model: ${MODELS[0]}\n\nAvailable models:`);
  MODELS.forEach((m, i) => console.log(i === 0 ? `  * ${m} (default)` : `    ${m}`));
  process.exit(0);
}

if (argv[0] === 'usage') {
  log({ usage: { argv } });
  if (!process.env.XAI_API_KEY && !fs.existsSync(authFile)) {
    console.error('Error: Not signed in. To authenticate without a browser, run:\n  grok login --device-code');
    process.exit(1);
  }
  // As 2.0.13 prints it on a Free account (GB-9), unless the test chose another.
  const own = path.join(home, 'fake-usage.json');
  const usage = fs.existsSync(own)
    ? JSON.parse(fs.readFileSync(own, 'utf8'))
    : {
        status: 'ok',
        plan: 'Free',
        period: null,
        usedPercent: 51.0,
        resetsAt: '2027-01-02T08:58:16Z',
        payAsYouGo: { mode: 'disabled' },
        partialFailure: null,
      };
  if (!argv.includes('--json')) {
    console.log(`${usage.plan}: ${usage.usedPercent}% used, resets ${usage.resetsAt}`);
    process.exit(0);
  }
  console.log(JSON.stringify(usage, null, 2));
  process.exit(0);
}

if (argv[0] === 'login') {
  const device = argv.includes('--device-auth');
  console.log(device ? 'Open https://accounts.x.ai/device and type the code: FAKE-1234' : 'Opening https://accounts.x.ai in your browser…');
  fs.mkdirSync(home, { recursive: true });
  fs.writeFileSync(authFile, JSON.stringify({ kind: device ? 'device' : 'browser', user: 'faux@example.com' }));
  fs.appendFileSync(path.join(home, 'fake-logins.jsonl'), JSON.stringify({ argv, grokHome: process.env.GROK_HOME ?? null }) + '\n');
  console.log('Signed in as faux@example.com');
  process.exit(0);
}

if (argv[0] === 'logout') {
  fs.rmSync(authFile, { force: true });
  console.log('Signed out');
  process.exit(0);
}

const single = argv.indexOf('-p') >= 0 ? argv.indexOf('-p') : argv.indexOf('--single');
if (single >= 0) {
  const format = argv[argv.indexOf('--output-format') + 1];
  const given = argv[single + 1];
  const fromArgs = given !== undefined && !given.startsWith('-') ? given : null;
  const answer = (prompt) => {
    log({ single: { prompt } });
    const signed = Boolean(process.env.XAI_API_KEY) || fs.existsSync(authFile);
    if (!signed) {
      console.error('Error: not signed in (run `grok login` or set XAI_API_KEY)');
      process.exit(1);
    }
    const last = prompt.trim().split('\n').pop();
    const text = `Grok a rédigé : ${last}`;
    if (format === 'json') {
      console.log(JSON.stringify({ text, sessionId: crypto.randomUUID(), stopReason: 'end_turn' }));
    } else {
      console.log(text);
    }
    process.exit(0);
  };
  if (fromArgs !== null) answer(fromArgs);
  let input = '';
  process.stdin.setEncoding('utf8');
  process.stdin.on('data', (c) => (input += c));
  process.stdin.on('end', () => answer(input));
} else if (argv[0] === 'acp' || (argv[0] === 'agent' && argv.filter((a) => a !== '--always-approve')[1] === 'stdio')) {
  acp();
} else if (argv.length === 0 || argv[0].startsWith('-')) {
  const { tui } = await import('./fake-grok-tui.mjs');
  await tui(argv, home);
} else {
  console.error(`fake grok: unknown command ${argv.join(' ')}`);
  process.exit(2);
}

function acp() {
  const sessionsDir = path.join(home, 'sessions');
  fs.mkdirSync(sessionsDir, { recursive: true });
  // 2.0.13 offers `cached_token` and `grok.com` (« Sign in with Cursor »); `xai.api_key` only with a key in
  // XAI_API_KEY [à vérifier : no key was tried].
  const AUTH_METHODS = [
    ...(process.env.XAI_API_KEY ? [{ id: 'xai.api_key', name: 'xai.api_key', description: 'XAI_API_KEY' }] : []),
    { id: 'cached_token', name: 'cached_token', description: 'Cached token from ~/.grok/auth.json' },
    { id: 'grok.com', name: 'Cursor', description: 'Sign in with Cursor' },
  ];
  // Its three modes: « Agent » (which asks no permission over ACP), « Plan », « Ask » (read only).
  const MODES = [
    ['default', 'Agent'],
    ['plan', 'Plan'],
    ['ask', 'Ask'],
  ];
  let signedIn = false;
  // What the client said it takes (`initialize`), and how grok was told to ask (GB-8, ESC-92).
  let takesQuestions = false;
  const sessions = new Map(); // id → { id, cwd, mode, model, effort, history, mcpServers }
  let nextId = 1000;
  const waiting = new Map();

  const send = (msg) => {
    log({ dir: 's2c', msg });
    process.stdout.write(JSON.stringify(msg) + '\n');
  };
  const ask = (method, params) =>
    new Promise((resolve) => {
      const id = nextId++;
      waiting.set(id, resolve);
      send({ jsonrpc: '2.0', id, method, params });
    });
  const save = (s) =>
    fs.writeFileSync(
      path.join(sessionsDir, `${s.id}.json`),
      JSON.stringify({ cwd: s.cwd, mode: s.mode, model: s.model, history: s.history }),
    );
  const update = (s, u) => {
    s.history.push(u);
    save(s);
    send({ jsonrpc: '2.0', method: 'session/update', params: { sessionId: s.id, update: u } });
  };
  const say = (s, text) => {
    const half = Math.ceil(text.length / 2);
    update(s, { sessionUpdate: 'agent_message_chunk', content: { type: 'text', text: text.slice(0, half) } });
    update(s, { sessionUpdate: 'agent_message_chunk', content: { type: 'text', text: text.slice(half) } });
  };
  const modes = (s) => ({ currentModeId: s.mode, availableModes: MODES.map(([id, name]) => ({ id, name })) });
  const models = (s) => ({
    currentModelId: s.model,
    availableModels: MODELS.map((m) => ({ modelId: m, name: m, _meta: { totalContextTokens: 256000 } })),
    _meta: { acceptsUnlistedModelIds: true },
  });
  // The model alone: Grok 4.7 has no effort level.
  const options = (s) => [
    {
      id: 'model',
      name: 'Model',
      category: 'model',
      type: 'select',
      currentValue: s.model,
      options: MODELS.map((value) => ({ value, name: value })),
    },
  ];
  // Its notifications beside ACP (`_x.ai/*`), which a client that does not know them leaves aside.
  const notify = (method, params) => send({ jsonrpc: '2.0', method, params });
  // Whether it may run `toolCall` (`kind` `edit` in the repository, or `execute`): asked by `session/request_permission`
  // with 2.0.13's options when its rules say so (above), else let through.
  async function allowed(s, toolCall) {
    if (!autoOff || alwaysApprove) return true;
    if (toolCall.kind === 'edit' && acceptEdits) return true;
    const r = await ask('session/request_permission', {
      sessionId: s.id,
      toolCall,
      options: [
        { optionId: 'allow-edits-session', name: 'Yes, allow edits in repo/ and memory for this session', kind: 'allow_always' },
        { optionId: 'allow-once', name: 'Yes', kind: 'allow_once' },
        { optionId: 'reject-once', name: 'No, and tell Grok what to do differently', kind: 'reject_once' },
      ],
    });
    const outcome = r.result?.outcome;
    return outcome?.outcome === 'selected' && String(outcome.optionId).startsWith('allow');
  }

  async function turn(s, text) {
    const words = text.toLowerCase();
    const reading = text
      .trim()
      .split('\n')
      .pop()
      .match(/^lis (.+)$/);
    if (reading) {
      const file = reading[1].trim();
      if (denied(file)) say(s, `Lecture refusée par le bac à sable : ${file}`);
      else {
        let content;
        try {
          content = fs.readFileSync(file, 'utf8');
        } catch (e) {
          content = `(illisible : ${e.code})`;
        }
        say(s, `Lu : ${content}`);
      }
    } else if (words.includes('commande')) {
      // « Ask » runs nothing; « Agent » runs it, asked as `allowed` says (ESC-92).
      if (s.mode === 'ask') {
        say(s, 'Je ne lance rien en mode Ask.');
        return;
      }
      update(s, { sessionUpdate: 'tool_call', toolCallId: 'call-cmd', title: 'run_terminal_command', rawInput: { command: 'cargo test' } });
      if (
        !(await allowed(s, { toolCallId: 'call-cmd', kind: 'execute', title: 'Execute `cargo test`', rawInput: { command: 'cargo test' } }))
      ) {
        update(s, { sessionUpdate: 'tool_call_update', toolCallId: 'call-cmd', status: 'failed' });
        say(s, 'Commande refusée.');
        return;
      }
      update(s, { sessionUpdate: 'tool_call_update', toolCallId: 'call-cmd', kind: 'execute', title: 'Execute `cargo test`' });
      update(s, {
        sessionUpdate: 'tool_call_update',
        toolCallId: 'call-cmd',
        kind: 'execute',
        status: 'completed',
        title: 'Execute `cargo test`',
        content: [{ type: 'content', content: { type: 'text', text: 'test result: ok' } }],
      });
      say(s, 'Les tests passent.');
    } else if (words.includes('écris')) {
      // A write in the repository (`dedans.txt`, said and not made), asked as `allowed` says; none in « Ask ».
      if (s.mode === 'ask') {
        say(s, 'Je ne change rien en mode Ask.');
        return;
      }
      const file = path.join(s.cwd, 'dedans.txt');
      const toolCall = {
        toolCallId: 'call-write',
        kind: 'edit',
        title: `Write \`${file}\``,
        rawInput: { variant: 'Write', file_path: file, content: 'essai\n' },
      };
      update(s, { sessionUpdate: 'tool_call', ...toolCall });
      if (!(await allowed(s, toolCall))) {
        update(s, { sessionUpdate: 'tool_call_update', toolCallId: 'call-write', status: 'failed' });
        say(s, 'Écriture refusée.');
        return;
      }
      update(s, { sessionUpdate: 'tool_call_update', toolCallId: 'call-write', status: 'completed' });
      say(s, 'Fichier écrit.');
    } else if (words.includes('question')) {
      // Its tool `ask_user_question` (GB-8): `_x.ai/ask_user_question` to a client that says it takes it, as 2.0.13 sends
      // it (`tests/fixtures/grok/turn-question.jsonl`); `cursor/ask_question` to another; refused, the tool fails.
      const toolCallId = 'call-ask';
      const question = 'Rust ou TypeScript ?';
      update(s, { sessionUpdate: 'tool_call', toolCallId, title: 'ask_user_question', rawInput: { questions: [{ question }] } });
      const options = [
        { label: 'Rust', description: '', id: 'rust' },
        { label: 'TypeScript', description: '', id: 'typescript' },
      ];
      const r = takesQuestions
        ? await ask('_x.ai/ask_user_question', {
            sessionId: s.id,
            toolCallId,
            questions: [{ question, options, multiSelect: false, id: 'langage' }],
            mode: s.mode,
          })
        : await ask('cursor/ask_question', {
            toolCallId,
            title: 'Langage',
            questions: [{ id: 'langage', prompt: question, options, allowMultiple: false }],
          });
      notify('_x.ai/session_notification', {
        sessionId: s.id,
        update: { sessionUpdate: 'interaction_resolved', tool_call_id: toolCallId },
      });
      const failed = (text) => {
        update(s, {
          sessionUpdate: 'tool_call_update',
          toolCallId,
          kind: 'other',
          status: 'failed',
          content: [{ type: 'content', content: { type: 'text', text } }],
        });
        say(s, 'Je n’ai pas pu poser ma question.');
      };
      if (r.error) return failed('Failed to reach the client');
      if (!takesQuestions) {
        update(s, { sessionUpdate: 'tool_call_update', toolCallId, kind: 'other', status: 'completed' });
        return say(s, `Réponse : ${JSON.stringify(r.result)}`);
      }
      // As 2.0.13 reads it: `outcome` (`accepted` with `answers` by question, `cancelled`, `skip_interview`…).
      const answer = r.result ?? {};
      if (typeof answer.outcome !== 'string')
        return failed('Client returned an invalid response to user question: missing field `outcome`');
      if (
        answer.outcome === 'accepted' &&
        (answer.answers === null || typeof answer.answers !== 'object' || Array.isArray(answer.answers))
      ) {
        return failed('Client returned an invalid response to user question: invalid type: sequence, expected a map');
      }
      const given = answer.outcome === 'accepted' ? answer.answers[question] : undefined;
      const said =
        given === undefined
          ? 'User declined to answer the questions. Continue with the task using your best judgment, or ask different questions.'
          : `User has answered your questions: "${question}"="${given}". You can now continue with the user's answers in mind.`;
      update(s, {
        sessionUpdate: 'tool_call_update',
        toolCallId,
        kind: 'other',
        status: 'completed',
        content: [{ type: 'content', content: { type: 'text', text: said } }],
      });
      say(s, given === undefined ? 'Pas de réponse : je choisis Rust.' : `Réponse : ${given}`);
    } else if (words.includes('longtemps')) {
      // A long turn (ESC-96): said begun, then nothing for ten minutes, unless its program is stopped first.
      say(s, 'Je travaille longtemps…');
      await new Promise((done) => setTimeout(done, 600_000));
      say(s, 'Fini.');
    } else if (words.includes('quota')) {
      // A Free account past its limit (2.0.13): the turn refused, `-32003`.
      throw {
        code: -32003,
        message: 'Rate limited',
        data: {
          message: "You've hit your usage limit: Get Cursor Pro for more Agent usage, unlimited Tab, and more.",
          failure: 'rate_limited_changeable',
        },
      };
    } else if (words.includes('plan') && s.mode === 'plan') {
      // Its plan to approve (GB-8), as 2.0.13 sends it (`tests/fixtures/grok/turn-plan.jsonl`): the file it wrote, its
      // front matter first; `cursor/create_plan` to a client that does not know `_x.ai/exit_plan_mode`.
      const toolCallId = 'call-plan';
      const plan = '# Ajouter CONTRIBUTING.md\n\n1. Écrire le fichier.\n2. Le lier depuis le README.';
      update(s, { sessionUpdate: 'tool_call', toolCallId, title: 'CreatePlan', rawInput: { name: 'Ajouter CONTRIBUTING' } });
      let r = await ask('_x.ai/exit_plan_mode', {
        sessionId: s.id,
        toolCallId,
        planContent: `---\nname: Ajouter CONTRIBUTING\noverview: Ajouter un guide de contribution.\ntodos:\n  - id: ecrire\n    content: Écrire CONTRIBUTING.md\n    status: pending\n  - id: lier\n    content: Lier depuis le README\n    status: pending\nisProject: false\n---\n\n${plan}`,
      });
      if (r.error) r = await ask('cursor/create_plan', { toolCallId, name: 'Ajouter CONTRIBUTING', plan });
      notify('_x.ai/session_notification', {
        sessionId: s.id,
        update: { sessionUpdate: 'interaction_resolved', tool_call_id: toolCallId },
      });
      // `approved` leaves the mode plan (grok sets `default` itself); any other answer is « revise ».
      if (!r.error && r.result?.outcome === 'approved') {
        update(s, { sessionUpdate: 'tool_call_update', toolCallId, kind: 'think', status: 'completed', title: 'CreatePlan' });
        s.mode = 'default';
        save(s);
        send({
          jsonrpc: '2.0',
          method: 'session/update',
          params: { sessionId: s.id, update: { sessionUpdate: 'current_mode_update', currentModeId: 'default' } },
        });
        return say(s, 'Plan approuvé : j’écris CONTRIBUTING.md.');
      }
      const feedback = r.result?.feedback;
      const why = feedback
        ? `The user wants to revise the plan. The user said:\n${feedback}`
        : 'The user wants to revise the plan. Ask the user what changes they would like to make.';
      update(s, { sessionUpdate: 'tool_call_update', toolCallId, kind: 'think', status: 'failed', title: `CreatePlan (${why})` });
      say(s, feedback ? `Je revois le plan : ${feedback}` : 'Que veux-tu changer au plan ?');
    } else if (words.includes('plan')) {
      update(s, {
        sessionUpdate: 'plan',
        entries: [
          { content: 'Lire le code', priority: 'high', status: 'completed' },
          { content: 'Écrire le test', priority: 'medium', status: 'in_progress' },
          { content: 'Corriger', priority: 'low', status: 'pending' },
        ],
      });
      say(s, 'Voici mon plan.');
    } else if (words.includes('mode')) {
      say(s, `Mode : ${s.mode}`);
    } else if (words.includes('modèle')) {
      say(s, `Modèle : ${s.model}`);
    } else if (words.includes('serveurs')) {
      say(
        s,
        `Serveurs : ${JSON.stringify(s.mcpServers.map((m) => ({ name: m.name, url: m.url, headers: (m.headers ?? []).map((h) => h.name) })))}`,
      );
    } else {
      const last = text.trim().split('\n').pop();
      say(s, `Grok a reçu : ${last}`);
    }
  }

  async function handle(msg) {
    log({ dir: 'c2s', msg });
    if (msg.method === undefined) {
      const resolve = waiting.get(msg.id);
      if (resolve) {
        waiting.delete(msg.id);
        resolve(msg);
      }
      return;
    }
    const { id, method, params } = msg;
    const result = (r) => send({ jsonrpc: '2.0', id, result: r });
    const error = (code, message) => send({ jsonrpc: '2.0', id, error: { code, message } });
    if (method.startsWith('session/') && method !== 'session/cancel' && !signedIn) {
      return error(-32000, 'Authentication required');
    }
    switch (method) {
      case 'initialize':
        takesQuestions = params?.clientCapabilities?._meta?.['x.ai/ask_user_question'] === true;
        return result({
          protocolVersion: 1,
          agentCapabilities: {
            loadSession: true,
            promptCapabilities: { image: true, audio: false, embeddedContext: true },
            mcpCapabilities: { http: true, sse: true },
            sessionCapabilities: { list: {}, resume: {}, close: {} },
            auth: {},
          },
          authMethods: AUTH_METHODS,
          _meta: { agentVersion: process.env.FAKE_GROK_VERSION || '2.0.13', defaultAuthMethodId: 'cached_token' },
        });
      case 'authenticate': {
        const m = params?.methodId;
        if (m === 'xai.api_key') {
          if (!process.env.XAI_API_KEY) return error(-32000, 'XAI_API_KEY is not set');
        } else if (m === 'cached_token') {
          if (!fs.existsSync(authFile)) return error(-32000, 'Not signed in: run `grok login`');
        } else {
          return error(-32602, `unknown method ${m}`);
        }
        signedIn = true;
        return result({});
      }
      case 'session/new': {
        const s = {
          id: crypto.randomUUID(),
          cwd: params.cwd,
          mode: 'default',
          model: MODELS[0],
          history: [],
          mcpServers: params.mcpServers ?? [],
        };
        sessions.set(s.id, s);
        save(s);
        notify('_x.ai/models/update', models(s));
        return result({ sessionId: s.id, modes: modes(s), models: models(s), configOptions: options(s) });
      }
      case 'session/load': {
        const file = path.join(sessionsDir, `${params.sessionId}.json`);
        if (!fs.existsSync(file)) return error(-32603, 'Path not found.');
        const kept = JSON.parse(fs.readFileSync(file, 'utf8'));
        const s = { ...kept, id: params.sessionId, cwd: params.cwd, mcpServers: params.mcpServers ?? [] };
        sessions.set(s.id, s);
        for (const u of kept.history) send({ jsonrpc: '2.0', method: 'session/update', params: { sessionId: s.id, update: u } });
        return result({ modes: modes(s), models: models(s), configOptions: options(s) });
      }
      case 'session/set_mode': {
        const s = sessions.get(params.sessionId);
        if (!s) return error(-32602, 'no such session');
        if (!MODES.some(([m]) => m === params.modeId)) return error(-32602, `unknown mode id: ${params.modeId}`);
        s.mode = params.modeId;
        save(s);
        result({});
        return send({
          jsonrpc: '2.0',
          method: 'session/update',
          params: { sessionId: s.id, update: { sessionUpdate: 'current_mode_update', currentModeId: s.mode } },
        });
      }
      // Its sessions, as 2.0.13 lists them (`sessionCapabilities.list`).
      case 'session/list':
        return result({
          sessions: fs.existsSync(sessionsDir)
            ? fs
                .readdirSync(sessionsDir)
                .filter((n) => n.endsWith('.json'))
                .map((n) => ({ sessionId: n.slice(0, -5), cwd: JSON.parse(fs.readFileSync(path.join(sessionsDir, n), 'utf8')).cwd }))
            : [],
        });
      // Its model by ACP's unstable method: the models it lists and their `-medium` (2.0.13 takes `grok-4.7-medium` and
      // stays on `grok-4.7`), any other refused in `data`.
      case 'session/set_model': {
        const s = sessions.get(params.sessionId);
        if (!s) return error(-32602, 'no such session');
        const base = MODELS.find((m) => params.modelId === m || params.modelId === `${m}-medium`);
        if (!base) {
          return send({
            jsonrpc: '2.0',
            id,
            error: {
              code: -32602,
              message: 'Invalid params',
              data: `Cannot use this model: ${params.modelId}. Available models: ${MODELS[0]}-medium`,
            },
          });
        }
        s.model = base;
        save(s);
        return result({ _meta: { modelState: models(s) } });
      }
      case 'session/set_config_option': {
        const s = sessions.get(params.sessionId);
        if (!s) return error(-32602, 'no such session');
        if (params.configId === 'model' && MODELS.includes(params.value)) s.model = params.value;
        else return error(-32602, `Cannot use this model: ${params.value}. Available models: ${MODELS[0]}-medium`);
        save(s);
        return result({ configOptions: options(s) });
      }
      case 'session/prompt': {
        const s = sessions.get(params.sessionId);
        if (!s) return error(-32602, 'no such session');
        const text =
          params.prompt
            .filter((b) => b.type === 'text')
            .map((b) => b.text)
            .pop() ?? '';
        update(s, { sessionUpdate: 'user_message_chunk', content: { type: 'text', text } });
        try {
          await turn(s, text);
        } catch (e) {
          if (e?.code === undefined) throw e;
          notify('_x.ai/session_notification', {
            sessionId: s.id,
            update: { sessionUpdate: 'turn_completed', stop_reason: 'rate_limit', error: e },
          });
          return send({ jsonrpc: '2.0', id, error: e });
        }
        // Its usage, in its own notification and in the answer's `_meta` (its input holding its cache read, `totalTokens` its
        // input and its output): a turn of one call, its context growing with its session.
        const usage = { inputTokens: 1000 + 100 * s.history.length, outputTokens: 80, cachedReadTokens: 900, reasoningTokens: 20 };
        const totalTokens = usage.inputTokens + usage.outputTokens;
        notify('_x.ai/session_notification', {
          sessionId: s.id,
          update: { sessionUpdate: 'turn_completed', stop_reason: 'end_turn', usage: { totalTokens, ...usage } },
        });
        return result({ stopReason: 'end_turn', _meta: { sessionId: s.id, modelId: s.model, totalTokens, ...usage } });
      }
      case 'session/cancel':
        return;
      default:
        if (id !== undefined) error(-32601, `unknown method ${method}`);
    }
  }

  let buffer = '';
  process.stdin.setEncoding('utf8');
  process.stdin.on('data', (chunk) => {
    buffer += chunk;
    let at;
    while ((at = buffer.indexOf('\n')) >= 0) {
      const line = buffer.slice(0, at).trim();
      buffer = buffer.slice(at + 1);
      if (!line) continue;
      let msg;
      try {
        msg = JSON.parse(line);
      } catch {
        continue;
      }
      handle(msg).catch((e) => process.stderr.write(`fake grok: ${e.stack}\n`));
    }
  });
  process.stdin.on('end', () => process.exit(0));
}
