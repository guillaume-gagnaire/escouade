// A data folder as a long use leaves it (ESC-829): ~200 agents kept, long conversations, one very long. To measure the
// window with it:
//   node scripts/bench/big-state.mjs <folder> [agents=216] [longMb=32] [restMb=1.4]
// then start the app with ESCOUADE_DATA_DIR=<folder>. Synthetic text only (no personal data). The folder is emptied
// first: never give it your own data folder. The projects' autopilot is off and their agents are at rest: nothing runs.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';

const dir = path.resolve(process.argv[2] ?? '');
if (!process.argv[2] || dir === path.join(os.homedir(), '.escouade')) {
  console.error('usage: node scripts/bench/big-state.mjs <a folder of its own, not ~/.escouade> [agents] [longMb] [restMb]');
  process.exit(1);
}
const AGENTS = Number(process.argv[3] ?? 216);
const LONG_MB = Number(process.argv[4] ?? 32);
const REST_MB = Number(process.argv[5] ?? 1.4);

fs.rmSync(dir, { recursive: true, force: true });
const convs = path.join(dir, 'conversations');
fs.mkdirSync(convs, { recursive: true });

// Two projects, each a git repository of its own in the folder.
const projects = ['alpha', 'beta'].map((name, i) => {
  const repo = path.join(dir, 'repos', name);
  fs.mkdirSync(repo, { recursive: true });
  const git = (...a) => execFileSync('git', a, { cwd: repo, stdio: 'ignore' });
  git('init', '-q', '-b', 'main');
  git('config', 'user.email', 'bench@test');
  git('config', 'user.name', 'bench');
  fs.writeFileSync(path.join(repo, 'README.md'), `# ${name}\n`);
  git('add', '-A');
  git('commit', '-qm', 'init');
  return {
    id: `bench${i}`,
    name,
    path: repo,
    color: i ? 'oklch(0.72 0.12 200)' : 'oklch(0.72 0.12 48)',
    board: { autopilot: false },
  };
});

const words =
  'le la les un une des agent ticket fichier test code rendu vue liste page état écrit lu fait reste chemin module fonction appel retour valeur erreur'.split(
    ' ',
  );
let seed = 7;
const rnd = (n) => (seed = (seed * 1103515245 + 12345) & 0x7fffffff) % n;
const sentence = (n) => Array.from({ length: n }, () => words[rnd(words.length)]).join(' ');
const paragraph = (bytes) => {
  let s = '';
  while (s.length < bytes) s += `${sentence(12 + rnd(10))}. `;
  return s;
};

/** One turn of a conversation: a request, a reply, tool calls with their results, the turn's end. */
function turn(n, ts) {
  const items = [];
  items.push({ kind: 'user', id: `u${n}`, text: paragraph(200), images: 0, ts, queued: false });
  items.push({ kind: 'text', id: `a${n}`, text: paragraph(1200), streaming: false });
  for (let k = 0; k < 4; k++) {
    items.push({
      kind: 'tool',
      id: `t${n}-${k}`,
      name: k % 2 ? 'Read' : 'Bash',
      input: k % 2 ? { file_path: `/src/mod${k}.rs` } : { command: `cargo test ${sentence(2)}` },
      status: 'ok',
      result: { text: paragraph(3000), isError: false },
      ts,
    });
  }
  items.push({ kind: 'text', id: `b${n}`, text: paragraph(800), streaming: false });
  items.push({
    kind: 'turn',
    id: `e${n}`,
    ts,
    durationMs: 60_000,
    cost: 0.1,
    tokens: 20_000,
    isError: false,
    interrupted: false,
    error: null,
  });
  return items;
}

function writeConversation(id, mb, t0) {
  const fd = fs.openSync(path.join(convs, `${id}.jsonl`), 'w');
  let written = 0;
  let n = 0;
  while (written < mb * 1024 * 1024) {
    let chunk = '';
    for (const item of turn(n, t0 + n * 60_000)) chunk += `${JSON.stringify({ op: 'append', item })}\n`;
    fs.writeSync(fd, chunk);
    written += Buffer.byteLength(chunk);
    n++;
  }
  fs.closeSync(fd);
  return n;
}

const now = Date.now();
const agents = [];
let total = 0;
for (let i = 0; i < AGENTS; i++) {
  const id = `agent${String(i).padStart(4, '0')}`;
  const p = projects[i % projects.length];
  const mb = i === 0 ? LONG_MB : REST_MB;
  const turns = writeConversation(id, mb, now - 30 * 86_400_000);
  total += mb;
  agents.push({
    id,
    projectId: p.id,
    name: i === 0 ? 'Assistant global' : `agent-${i}`,
    named: true,
    engine: 'claude',
    model: 'opus',
    effort: 'medium',
    mode: 'auto',
    sessionId: null,
    cwd: p.path,
    createdAt: Math.floor((now - (AGENTS - i) * 3_600_000) / 1000),
    archived: false,
    status: 'done',
    tokens: 20_000 * turns,
    cost: 0.1 * turns,
    activeMs: 60_000 * turns,
    touchedFiles: [`src/mod${i % 7}.rs`],
    lastActivity: Math.floor((now - i * 600_000) / 1000),
    prompts: turns,
  });
}

const state = {
  projects,
  agents,
  ui: { activeProject: projects[0].id, view: 'project', selectedAgent: { [projects[0].id]: agents[0].id } },
};
fs.writeFileSync(path.join(dir, 'state.json'), JSON.stringify(state, null, 2));
fs.writeFileSync(
  path.join(dir, 'settings.json'),
  JSON.stringify({ telemetry: false, nameAsked: true, agentMode: 'auto', onboarded: true }),
);
const size = fs.statSync(path.join(dir, 'state.json')).size;
console.log(`${dir}: ${AGENTS} agents, state.json ${(size / 1e6).toFixed(1)} Mo, conversations ${total.toFixed(0)} Mo`);
