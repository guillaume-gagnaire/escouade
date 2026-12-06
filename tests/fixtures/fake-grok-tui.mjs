// The fake `grok`'s interface (GB-4, docs/GROK-BUILD.md §3.6): what Grok Build's TUI does for Escouade's « Vue Grok Build »,
// as its documentation tells it (no account: never tried on a real turn). Run by `fake-grok.mjs` when it is given no
// command (`grok [--resume <id> | --session-id <uuid>] [-m <model>] [--effort <e>] [--plan | --permission-mode <m> |
// --always-approve] [--rules <text>] [--no-auto-update]`), in a pseudo-terminal:
// - Each launch is added to $GROK_HOME/fake-tui-launches.jsonl ({argv, cwd, grokHome, env, hooks, tokenGiven, keyGiven}):
//   what Escouade gave it in its variables (their names and those of its own, the key never) and its hook files.
// - Its session is `--resume <id>` when its GROK_HOME has it (the fake `grok agent stdio`'s, sessions/<id>.json); else it
//   says « Error: session <id> not found » and quits (code 1). `--session-id <id>` starts one under that id. It shows
//   `fake-grok-tui <id>`. Its sign-in first: $GROK_HOME/auth.json or $XAI_API_KEY, else « Not signed in » and code 1.
// - Each line it reads (pasted text, then Enter) is a prompt, kept in the session as the fake ACP keeps its own: the
//   answer « Fini : <prompt> ». "commande" runs `cargo test` first (Bash); "permission" asks its permission first (a
//   Notification) and waits for Enter; "lent" writes « esc to interrupt » and waits for Escape, which ends the turn
//   without a hook. A line read during a turn waits for its end. Ctrl+C twice out of a turn ends the process.
// - Its hooks are those of $GROK_HOME/hooks/*.json (personal: no trust asked) and of <cwd>/.grok/hooks/*.json only with
//   `--trust`. An `http` hook is a POST of the event to its `url`, its `headers` with `${VAR}` or `$VAR` of its
//   `allowedEnvVars` alone filled in; the payload as `grok` gives its hooks: hookEventName, sessionId, cwd, workspaceRoot,
//   toolName and toolInput for a tool. Each one posted goes to $GROK_HOME/fake-tui-hooks.jsonl ({event, url, status}).

import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

const readJson = (file) => {
  try {
    return JSON.parse(fs.readFileSync(file, 'utf8'));
  } catch {
    return null;
  }
};

const flagOf = (argv) => (name) => {
  const i = argv.indexOf(name);
  return i >= 0 ? argv[i + 1] : undefined;
};

/** The hooks of the folder `dir` (`*.json`), each with its file. */
function hooksIn(dir) {
  let names = [];
  try {
    names = fs.readdirSync(dir).filter((n) => n.endsWith('.json'));
  } catch {
    return [];
  }
  return names.map((n) => ({ file: path.join(dir, n), doc: readJson(path.join(dir, n)) ?? {} }));
}

/** `text` with the variables `allowed` names filled in, the others left empty. */
function expand(text, allowed) {
  return String(text).replace(/\$\{([A-Za-z_][A-Za-z0-9_]*)\}|\$([A-Za-z_][A-Za-z0-9_]*)/g, (_, a, b) => {
    const name = a ?? b;
    return allowed.includes(name) ? (process.env[name] ?? '') : '';
  });
}

export async function tui(argv, home) {
  const cwd = process.cwd();
  const flag = flagOf(argv);
  const personal = hooksIn(path.join(home, 'hooks'));
  const project = argv.includes('--trust') ? hooksIn(path.join(cwd, '.grok', 'hooks')) : [];
  const files = [...personal, ...project];
  fs.mkdirSync(home, { recursive: true });
  const named = Object.keys(process.env).filter((k) => k.startsWith('GROK_') || k.startsWith('ESCOUADE_HOOK_URL'));
  fs.appendFileSync(
    path.join(home, 'fake-tui-launches.jsonl'),
    JSON.stringify({
      argv,
      cwd,
      grokHome: process.env.GROK_HOME ?? null,
      env: Object.fromEntries(named.map((k) => [k, process.env[k]])),
      hooks: Object.fromEntries(files.map((f) => [f.file, f.doc])),
      tokenGiven: Boolean(process.env.ESCOUADE_HOOK_TOKEN),
      keyGiven: Boolean(process.env.XAI_API_KEY),
    }) + '\n',
  );
  if (!process.env.XAI_API_KEY && !fs.existsSync(path.join(home, 'auth.json'))) {
    process.stdout.write('Not signed in: run `grok login` or set XAI_API_KEY\r\n');
    process.exit(1);
  }
  const sessions = path.join(home, 'sessions');
  fs.mkdirSync(sessions, { recursive: true });
  const resume = flag('--resume');
  if (resume && !fs.existsSync(path.join(sessions, `${resume}.json`))) {
    process.stdout.write(`Error: session ${resume} not found\r\n`);
    process.exit(1);
  }
  const id = resume ?? flag('--session-id') ?? crypto.randomUUID();
  const kept = path.join(sessions, `${id}.json`);
  const conv = readJson(kept) ?? { cwd, mode: 'ask', model: flag('-m') ?? 'grok-build', effort: 'medium', history: [] };
  const save = () => fs.writeFileSync(kept, JSON.stringify(conv));
  save();

  const hooks = (event) => files.flatMap((f) => (f.doc.hooks?.[event] ?? []).flatMap((d) => d.hooks ?? []));
  const post = async (event, more = {}) => {
    for (const h of hooks(event)) {
      if (h.type !== 'http') continue;
      const allowed = h.allowedEnvVars ?? [];
      const headers = { 'content-type': 'application/json' };
      for (const [k, v] of Object.entries(h.headers ?? {})) headers[k] = expand(v, allowed);
      let status = 0;
      try {
        const r = await fetch(h.url, {
          method: 'POST',
          headers,
          body: JSON.stringify({ hookEventName: event, sessionId: id, cwd, workspaceRoot: cwd, ...more }),
          signal: AbortSignal.timeout((h.timeout ?? 5) * 1000),
        });
        status = r.status;
      } catch {
        status = -1;
      }
      fs.appendFileSync(path.join(home, 'fake-tui-hooks.jsonl'), JSON.stringify({ event, url: h.url, status }) + '\n');
    }
  };

  // Raw before its first screen: a key typed as soon as that shows would else reach a terminal still cooked.
  if (process.stdin.isTTY) process.stdin.setRawMode(true);
  process.stdin.setEncoding('utf8');
  process.stdout.write(`\x1b[?2004hfake-grok-tui ${id}\r\n`);
  await post('SessionStart', { source: resume ? 'resume' : 'startup' });

  let waiting = null;
  let queue = Promise.resolve();
  let ctrlC = 0;
  const wait = (kind) => new Promise((resolve) => (waiting = { resolve, kind }));
  const turn = async (prompt) => {
    await post('UserPromptSubmit', { prompt });
    conv.history.push({ sessionUpdate: 'user_message_chunk', content: { type: 'text', text: prompt } });
    save();
    process.stdout.write(`fake-turn ${prompt}\r\n`);
    if (prompt.includes('commande') || prompt.includes('permission')) {
      const toolInput = { command: 'cargo test', description: 'Runs the tests' };
      if (prompt.includes('permission')) {
        await post('Notification', {
          notificationType: 'permission_prompt',
          message: 'Grok needs your permission to use Bash',
        });
        process.stdout.write('Allow Bash: cargo test? (Enter)\r\n');
        await wait('permission');
      }
      await post('PreToolUse', { toolName: 'Bash', toolInput });
      await post('PostToolUse', { toolName: 'Bash', toolInput, toolResponse: { stdout: 'test result: ok', exitCode: 0 } });
    }
    if (prompt.includes('lent')) {
      process.stdout.write('esc to interrupt\r\n');
      await wait('turn');
      return;
    }
    const answer = `Fini : ${prompt}`;
    conv.history.push({ sessionUpdate: 'agent_message_chunk', content: { type: 'text', text: answer } });
    save();
    await post('Stop', { lastAssistantMessage: answer, stopHookActive: false });
  };

  let line = '';
  let pasting = false;
  const draw = () => process.stdout.write(`\r\x1b[2K> ${line}`);
  process.stdin.on('data', async (chunk) => {
    for (const _ of chunk.matchAll(/\x03/g)) {
      if (waiting) continue;
      if (++ctrlC >= 2) {
        await post('SessionEnd', { reason: 'exit' });
        process.exit(0);
      }
      process.stdout.write('\r\nPress Ctrl+C again to exit.\r\n');
    }
    chunk = chunk.replaceAll('\x03', '');
    for (const part of chunk.split(/(\x1b\[20[01]~|\r)/)) {
      if (part === '\x1b[200~') pasting = true;
      else if (part === '\x1b[201~') {
        pasting = false;
        draw();
      } else if (part === '') continue;
      else if (part === '\x1b' && !pasting) {
        if (waiting?.kind === 'turn') {
          const w = waiting;
          waiting = null;
          w.resolve();
        }
      } else if (part === '\r') {
        if (waiting?.kind === 'permission') {
          const w = waiting;
          waiting = null;
          w.resolve();
        } else if (line.trim() && !waiting) {
          const prompt = line.trim();
          line = '';
          ctrlC = 0;
          draw();
          // A message typed during a turn waits for its end.
          queue = queue.then(() => turn(prompt));
        }
      } else {
        for (const c of part) {
          if (c === '\x7f' || c === '\b') line = line.slice(0, -1);
          else if (c === '\x15') line = '';
          else line += c;
        }
        if (!pasting) draw();
      }
    }
  });
  // Its terminal keeps it up until it quits.
  await new Promise(() => {});
}
