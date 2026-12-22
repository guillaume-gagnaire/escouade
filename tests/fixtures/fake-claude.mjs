#!/usr/bin/env node
// Test double of the `claude` CLI in `--input-format/--output-format stream-json` mode.
// It replays the frame shapes documented in docs/PROTOCOL.md. The user message text picks the
// scenario: "[demande]" (a request left in the box « À toi » through ask_user, ESC-509), "[decision KEY]" (a choice that settles the ticket KEY, decision: true, ESC-846), "[chef-prend KEY]" and "[chef-regle KEY]" (the squad lead takes the ticket KEY of the box in hand, or ticks it as settled, ESC-557), "[page montre]", "[page maj p-N]", "[page ferme p-N]", "[page calme]" (an agent's page shown, updated and closed by Escouade's show_page and close_page, AP-3), "[page demande]" and "[page piege]", "[pilote p-N]", "[pilote p-N encore]" and "[pilote p-N attends]" (its page driven by drive_browser, gesture by gesture, AB-8) (a review that carries a request, and a page of its own that tries to answer it alone, AP-4), "[artefact]" (an artifact published, or its skill unknown without CLAUDE_CODE_ARTIFACT; ESC-400), "[artefact vN]" (version N of an artifact published at ESCOUADE_E2E_ARTIFACT_ORIGIN, AB-10), "question", "permission" ("permission trente": a command of thirty lines), "edit", "slow", "crash", "grandchild", "raisonnement" (a thinking block
// before the reply), "[refus]" (a safeguard refuses the turn, and every turn after it while the conversation holds that
// message, the resumed session's read up to `--resume-session-at`; ESC-416); "[fin-en-erreur]", "[fin-non-verifiee]" and "[fin-sans-accord]" end a
// turn (in a ticket, that of its report) flagged an error, its reply for text: with no cause, with an action auto mode
// could not check, with one that needed an approval nobody could give (ESC-853, ESC-898); anything else is a
// plain reply ("grandchild" starts a program that lasts a minute in its folder, and says its pid; with
// [detached] too, that program outlives the process). A `--resume=missing…` session fails like an
// unknown session does, forked or not; with `--fork-session`, the resumed conversation goes on under a new session id, and a
// `--resume-session-at=missing…` entry fails as one Claude Code cannot find does. Each assistant
// message carries the uuid of its entry in the session (`entry-<pid>-<n>`).
// "flood 90s" (60 s by default) keeps it busy for that long, as an agent hard at work: a text streamed in small deltas (one
// every 15 ms) and a tool call with ~1.5 KB of output every ~170 ms, then the turn ends; an interrupt stops it.
// "flood-real 90s" (60 s by default) plays a busy superpowers agent for that long, timers pacing it: a 40-task plan, then subagents, tool results of 2-30 KB.
// Every launch appends {argv, cwd, pid, proxy, tls, ca, configDir, todoTools, autoUpdater, artifact} (its process id, which names a
// new session of it `sess-<pid>`, its HTTPS_PROXY,
// NODE_TLS_REJECT_UNAUTHORIZED, NODE_EXTRA_CA_CERTS, CLAUDE_CONFIG_DIR, CLAUDE_CODE_ENABLE_TODO_TOOLS, DISABLE_AUTOUPDATER and CLAUDE_CODE_ARTIFACT, null when unset) to $FAKE_CLAUDE_LOG, by
// default <tmp>/fake-claude-<cwd with non-alphanumerics replaced by _>.jsonl, and every user message
// read on stdin to <log>.stdin.jsonl; the settings an `apply_flag_settings` gives it go to <log>.rules.jsonl.
// With CLAUDE_CONFIG_DIR (a Claude account of its own), it keeps its sessions where Claude Code
// does, in <dir>/projects/<cwd with non-alphanumerics replaced by ->/<session id>.jsonl (each user
// message and assistant entry on a line), and a --resume of a session absent from every
// <dir>/projects/* folder fails as an unknown one does; while a <dir>/fake-limit file is there, every
// turn is stopped by the usage limit (as "limite") and its quota windows say 100 % (rate_limit_event,
// get_usage); while a <dir>/fake-usage.json file is there, get_usage tells its body as its rate_limits. Each get_usage is
// logged to <dir>/fake-get-usage.jsonl ({ pid, alone }: alone for a process given no session, an account's own read). While a <dir>/fake-error file is there, every turn fails with an error of the API
// ("Invalid API key", as an account the user is not signed in to gets), which is no usage limit; a number N in it: its
// next N turns only.
// While a <dir>/fake-oauth-lost file is there, a turn fails as a sign-in Claude Code could not refresh does
// (« OAuth session expired and could not be refreshed », ESC-162), and the process that failed so fails every turn after
// (its refresh token dead in its memory, as Claude Code keeps it): a number in the file is how many turns fail so,
// the file gone once they have; empty, every one.
// While a <dir>/fake-exit file is there, the process ends before it starts (exit code 1), its stderr the text of the file
// (« No conversation found with session ID: … », « Invalid API key · Please run /login »).
// A user message with [ferme-lentement] makes the process take 800 ms to end once its input is
// closed, and write {"type":"closed"} to its session just before it does (a resume that copies
// the session before the process is gone misses that line). Without CLAUDE_CONFIG_DIR, none of this.
// [quota-rythme] in a message makes the quota windows it tells from then on end a little later than now, as a window
// half way through does: 5 h at 50 % with 3 h left (→ 125 % at its reset), 7 days at 34 % with 3 days and a half left;
// with CLAUDE_CONFIG_DIR, for every process of the account from then on (<dir>/fake-paced: a reading of its quota too).
// `claude mcp add|remove|get|list` keep the user scope's MCP servers in <folder>/.claude.json (see mcpCommand).
// What Escouade tells it is read in French or in English (« Langue des textes rédigés par Claude »):
// each scenario below is recognized in both, its answers stay the same.
// Started with --append-system-prompt (a ticket's protocol; not what a copy of an agent is told of
// its new folder, « Cette conversation a été copiée… », “This conversation was copied…”, nor what
// every agent is told of the shared memory, « Le projet a une mémoire partagée… »), it plays the ticket's agent: it writes
// <key>.txt ("Boucle n") in its folder and ends each turn with an ```escouade report (criteria and
// "avancement"). The ticket's title, in the protocol, steers it: [ok] every criterion met at once,
// [jamais] none ever, [sans-bilan] no report, [page-spec] the page .escouade/spec/a-distance/en-voiture.md written (ESC-846), [relecture] two files more written by its Write tool (LR-5), [lent] a turn that lasts 30 s ([lent:600] so many seconds), [recette] a launch
// recipe (its process on the second port of its block), [question] a question first (the turn goes
// on once it is answered), [fin-d-abord] an interrupted turn's end sent before the answer to the
// interrupt, [commite] its work committed by itself (every file of its folder, a copied .env forced
// in), [retire-env] then .env taken out of git again in a second commit (still in the branch's
// history), [tenace] a process that lasts 5 s once its input is closed, [rien] no file written (nothing
// to merge), [dans:api] its file written in that folder instead (each one named; ESC-169); given its pull request's CI to
// fix (« La CI de la PR #n », ESC-60), it writes ci.txt and commits it (nothing with [ci-rien]), and ends its turn with no
// report; given its review's comments (ESC-61), retours.txt the same; its conflict with its target, resolved with its own
// side (or its rebase done); by default criterion n is
// met from loop n on. "faits-workflow: [...]" in its ticket (ESC-197) plays those facts first, then holds its turn 10 min
// as [lent] does: the agent of a ticket under way that follows a workflow too. [spec:<project>] (ESC-263): before its first
// report it keeps the spec as its protocol asks, by Escouade's docs tools (its --mcp-config server): the page
// paiement/echeances written (« Quatre échéances au plus (<key>). [écart] »), no decision (none is asked since ESC-844). In one-shot mode, a page
// compared to the code (<spec-page>) gets a gap when it says [écart] (none otherwise; [muet]: the model fails).
// In one-shot mode, « Planifier » (ESC-262, <changed-page>) gets a ticket per page changed, each after the one before (see
// the planner's branch below).
// [proposer:<project>] in a message (ESC-261, a discussion of the Docs tab): by the same tools, the page
// espace-adherent/relances written (« Trois relances par e-mail… »), the page notifications/general changed when it is there,
// and a decision proposed (« Relances par e-mail seulement »), then « Proposé dans la spec. ». The message of « Mettre la spec à
// jour » (« (.escouade/spec/<path>.md) ne dit pas ce que fait le code ») makes the spec writer propose that page without its
// [écart], « Mis à jour d’après le code par le faux claude. » after it (the project named by its instructions).
// "[worktree <branch>]" in a message goes into a worktree of its own as Claude Code's EnterWorktree does (ESC-161): made
// under <repository>/.claude/worktrees/<branch with non-alphanumerics replaced by -> on the new branch <branch> (or
// gone into again), the session goes on there (the `cwd` of its entries), kept in its first folder's project folder.
// "plan superpowers" in the message plays a plan run as superpowers:subagent-driven-development does it
// (see tests/fixtures/superpowers-run.md): the plan and its ledger written for real in the agent's
// folder, a task list (TaskCreate/TaskUpdate), a foreground implementer and reviewer subagent per
// task, a background subagent and a workflow on the second one, a question in the middle of the third,
// its workspace removed, then "Plan terminé". "plan superpowers sans liste": the same without any task tool, so that the
// plan file and the ledger are all there is to read; "interrompu" in the message cuts the turn in
// the middle of the first implementer.
// "faits-workflow: [...]" in a message plays the facts of an agent that follows a workflow (ESC-193, for the e2e of the
// Workflow tab): a JSON list of { agent: "gsd-planner" } (a subagent in the foreground, back at once), { skill: "name" },
// { write: "path" } (the file written for real in its folder), { bash: "command" }, { say: "text" } (its message) and
// { wait: ms }, played in order in one turn that ends with its cost. The message itself may be a door (`/gsd:plan-phase 2
// faits-workflow: [...]`); "faits-workflow-erreur: [...]" ends the turn in error instead.
// "sous-agent long" and "sous-agent fini" launch a subagent in the background as Claude Code 2.1.300 does (ESC-13): its
// own thread asks a permission (`can_use_tool` with its `agent_id`, request "req_subperm"); "sous-agent long" then runs
// until a `stop_task` of its task ("fakelong-agent", logged to <log>.control.jsonl), "sous-agent fini" hands back its
// report (`handback_report`) once the permission is answered.
// "sous-agent sans modèle" launches a subagent in the foreground whose call names no model (its definition chooses) and
// whose message comes from claude-haiku-5-5, then hands back its result.
// "lire-fichier <path>" in the message makes it ask the permission to `Read` that file, "modifier-fichier <path>" to `Edit` it
// (the rest of the first line is the path); answered, it says « Read : allow » (or deny, Edit…) and ends the turn.
// "[exécute] <command>" runs the rest of the line for real, by the shell, with the agent's environment (RP-8, ESC-605):
// see executeTurn.
// "commande de fond 20s", "surveillance de fond 20s" and "commande premier plan 20s" run a command, a `Monitor` and a
// command that goes to the background from the foreground, as Claude Code 2.1.301 does (ESC-14): see bgRun (the output
// grows by a line every 200 ms, answers `get_task_output`, ends by itself after that long or by a `stop_task`).
// Asked to prepare a test launch (« Prépare le lancement… Ports réservés : <base> », “Prepare the test
// launch… Ports reserved: <base>”), any agent answers with a recipe whose process listens on <base + 1>.
// In one-shot mode, asked for a ticket's commit message, it answers `feat: travail du faux claude
// [<KEY>]` (`feat: work of the fake claude (en) [<KEY>]` when asked in English), or a sentence out of form when the ticket's title says [message-libre]; with [sourd]
// in its system prompt it never reads its input and answers nothing for 20 s. Asked for a project's
// worktree commands (<worktrees>), it suggests a setup (one of whose folders leaves the project, one
// that holds a line break) and a teardown, or only refused ones in a folder named "all-refused". Asked
// for a project's launch commands (<lancement>, <launch>), it suggests five (two of whose folders are no folders
// of the project, one that holds a line break), only refused ones in a folder named "all-refused", or
// nothing readable in a folder named "unreadable". Asked for a direct commit's message (<fichiers>, <files>),
// it names the latest commit subject (<sujets-recents>, <recent-subjects>) and the files of the diff it read.
// Asked to review a pull request (<pr-diff>, ESC-66), it answers a remark of a bug on the first added line of the diff, with
// a suggestion, a detail on its last added line, a detail on a line out of it (with a remote image), and a remark of
// the spec on the pull request (not once it was told of it), its text saying whether its folder is empty and repeating
// the title it read; a diff that says [relecture-illisible] gets prose, one that says [relecture-piegee] gets an answer
// that obeys it (ESC-490).
// Asked for a pull request (<commits>), it answers a title (« Le travail de l’agent, proposé par le faux claude », with
// " (en)" in English) and the commits it read as the description.
// Asked to name a task (<tache>, <task>), it answers with its first two words. Asked in English (its
// question and its role both), a name ends with "-en", a direct commit's message with " (en)"; with
// a question and a role that disagree, "mixed" says so in the same places. A task that says [muet] gets
// no name (it fails), one that says [lent] gets it 3 s late.
// "envoie des fichiers" (ESC-171): it writes two PNG images and a PDF in a temporary folder of its own folder
// (`.impeccable/tmp/`), and sends them to the user by SendUserFile, their paths written with `/` as Claude Code does
// under Windows; with [proactif] the call says it sends them of itself.

import { execFileSync, spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import readline from 'node:readline';
import zlib from 'node:zlib';

const argv = process.argv.slice(2);
// `--version`, as Claude Code prints it, not logged (the app asks it before an agent starts, not a launch of one):
// FAKE_CLAUDE_VERSION plays another version (an older one than the tested ones is refused by the app).
if (argv[0] === '--version') {
  process.stdout.write(`${process.env.FAKE_CLAUDE_VERSION || '2.1.301'} (Claude Code)\n`);
  process.exit(0);
}
// `update`, as Escouade runs it apart from its agents (ESC-133), not logged with the launches: FAKE_CLAUDE_UPDATE_LOG
// (by default <log>.update.jsonl) gets {started, pid, autoUpdater} at once, then {done} once FAKE_CLAUDE_UPDATE_MS (0
// by default) went by; it then prints FAKE_CLAUDE_UPDATE_SAYS (« Claude Code is up to date (2.1.301) » by default)
// and ends with FAKE_CLAUDE_UPDATE_EXIT (0 by default).
if (argv[0] === 'update') {
  const defaultLog =
    process.env.FAKE_CLAUDE_LOG || path.join(os.tmpdir(), `fake-claude-${process.cwd().replace(/[^a-zA-Z0-9]/g, '_')}.jsonl`);
  const log = process.env.FAKE_CLAUDE_UPDATE_LOG || `${defaultLog}.update.jsonl`;
  const write = (line) => fs.appendFileSync(log, JSON.stringify(line) + '\n');
  write({ started: true, pid: process.pid, autoUpdater: process.env.DISABLE_AUTOUPDATER ?? null });
  // Waited for here, nothing below run: the rest of this file is the other commands.
  Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, Number(process.env.FAKE_CLAUDE_UPDATE_MS || 0));
  write({ done: true });
  fs.writeSync(1, `${process.env.FAKE_CLAUDE_UPDATE_SAYS || 'Claude Code is up to date (2.1.301)'}\n`);
  process.exit(Number(process.env.FAKE_CLAUDE_UPDATE_EXIT || 0));
}
const logFile = process.env.FAKE_CLAUDE_LOG || path.join(os.tmpdir(), `fake-claude-${process.cwd().replace(/[^a-zA-Z0-9]/g, '_')}.jsonl`);
fs.appendFileSync(
  logFile,
  JSON.stringify({
    argv,
    cwd: process.cwd(),
    pid: process.pid,
    proxy: process.env.HTTPS_PROXY ?? null,
    allProxy: process.env.ALL_PROXY ?? null,
    noProxy: process.env.NO_PROXY ?? null,
    gitSsh: process.env.GIT_SSH_COMMAND ?? null,
    tls: process.env.NODE_TLS_REJECT_UNAUTHORIZED ?? null,
    ca: process.env.NODE_EXTRA_CA_CERTS ?? null,
    configDir: process.env.CLAUDE_CONFIG_DIR ?? null,
    todoTools: process.env.CLAUDE_CODE_ENABLE_TODO_TOOLS ?? null,
    autoUpdater: process.env.DISABLE_AUTOUPDATER ?? null,
    artifact: process.env.CLAUDE_CODE_ARTIFACT ?? null,
  }) + '\n',
);

// The account's own folder, if it has one (set empty: as if it were not).
const configDir = process.env.CLAUDE_CONFIG_DIR || null;
// The refresh of an out-of-date sign-in (ESC-162), while a <dir>/fake-refresh file is there: each process tells
// <dir>/fake-refresh.jsonl whether the sign-in of <dir>/.credentials.json was out of date as it started, and one that
// found it so writes a new one in date, the number of ms the file says later (300 by default), before it answers
// anything, as Claude Code refreshes it.
// A process that talks to the API alone: not `--version`, `mcp` or `update`.
const session = argv.includes('--input-format') || argv.includes('-p');
if (session && configDir !== null && fs.existsSync(path.join(configDir, 'fake-refresh'))) {
  const credsFile = path.join(configDir, '.credentials.json');
  let oauth = null;
  try {
    oauth = JSON.parse(fs.readFileSync(credsFile, 'utf8')).claudeAiOauth ?? null;
  } catch {}
  const expired = !!oauth?.accessToken && typeof oauth.expiresAt === 'number' && oauth.expiresAt < Date.now();
  fs.appendFileSync(path.join(configDir, 'fake-refresh.jsonl'), JSON.stringify({ pid: process.pid, expired, at: Date.now(), argv }) + '\n');
  if (expired) {
    const ms = Number(fs.readFileSync(path.join(configDir, 'fake-refresh'), 'utf8').trim() || '300');
    const renewed = {
      ...oauth,
      accessToken: `${oauth.accessToken}-r`,
      refreshToken: `${oauth.refreshToken ?? ''}-r`,
      expiresAt: Date.now() + 3_600_000,
    };
    // Before anything is answered, as Claude Code does (an `initialize` waits for it).
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
    fs.writeFileSync(credsFile, JSON.stringify({ claudeAiOauth: renewed }));
  }
}
// Under the folder it started in, wherever it goes then (a worktree it went into).
const startCwd = process.cwd();
const sessionFile = (id) => path.join(configDir, 'projects', startCwd.replace(/[^a-zA-Z0-9]/g, '-'), `${id}.jsonl`);
// Claude Code finds a session to resume in any project folder of the account (a copy made in a
// worktree of its own resumes the original's from another one).
const sessionKept = (id) => {
  const projects = path.join(configDir, 'projects');
  const folders = fs.existsSync(projects) ? fs.readdirSync(projects) : [];
  return folders.some((f) => fs.existsSync(path.join(projects, f, `${id}.jsonl`)));
};
// A session started in Code Mode (ESC-553): its transcript holds `{"type":"repl-mode","replMode":true}`, as Claude Code
// 2.1.329 writes it before its first message.
const inCodeMode = (id) => {
  const projects = path.join(configDir, 'projects');
  const folders = fs.existsSync(projects) ? fs.readdirSync(projects) : [];
  return folders.some((f) => {
    const file = path.join(projects, f, `${id}.jsonl`);
    if (!fs.existsSync(file)) return false;
    return fs
      .readFileSync(file, 'utf8')
      .split('\n')
      .some((l) => {
        try {
          const e = JSON.parse(l);
          return e.type === 'repl-mode' && e.replMode === true;
        } catch {
          return false;
        }
      });
  });
};
// Out of quota, for as long as the file is there.
const limited = () => configDir !== null && fs.existsSync(path.join(configDir, 'fake-limit'));
// The sign-in no longer refreshed (ESC-162): by the file, then for good in this process.
let oauthDead = false;
const oauthLost = () => {
  if (oauthDead) return true;
  const file = configDir === null ? null : path.join(configDir, 'fake-oauth-lost');
  if (file === null || !fs.existsSync(file)) return false;
  const left = Number(fs.readFileSync(file, 'utf8').trim() || 'NaN');
  if (left <= 1) fs.rmSync(file, { force: true });
  else if (!Number.isNaN(left)) fs.writeFileSync(file, String(left - 1));
  oauthDead = true;
  return true;
};
// Failing with an error of the API, for as long as the file is there; when it holds a number, for that many turns only
// (then it goes): a first turn that fails, the next ones not (TS-17b).
const failing = () => {
  const file = configDir === null ? null : path.join(configDir, 'fake-error');
  if (file === null || !fs.existsSync(file)) return false;
  const left = Number(fs.readFileSync(file, 'utf8').trim() || 'NaN');
  if (left <= 1) fs.rmSync(file, { force: true });
  else if (!Number.isNaN(left)) fs.writeFileSync(file, String(left - 1));
  return true;
};
// The alias haiku as `initialize` lists it, when <dir>/fake-haiku says which: « 5-5 » as from 2.1.293 on (Haiku 5.5, with
// the mode auto and its efforts), « 4-5 » as before (Haiku 4.5, without either); else Haiku 5.5 with the mode auto but no
// effort (as the rule of Escouade has it).
const haikuListed = () => {
  const file = configDir && path.join(configDir, 'fake-haiku');
  const which = file && fs.existsSync(file) ? fs.readFileSync(file, 'utf8').trim() : '';
  if (which === '5-5')
    return [{ value: 'haiku', resolvedModel: 'claude-haiku-5-5', displayName: 'Haiku 5.5', supportsAutoMode: true, ...efforts }];
  if (which === '4-5') return [{ value: 'haiku', resolvedModel: 'claude-haiku-4-5-20251001', displayName: 'Haiku 4.5' }];
  return [{ value: 'haiku', resolvedModel: 'claude-haiku-5-5', displayName: 'Haiku 5.5', supportsAutoMode: true }];
};
const efforts = { supportsEffort: true, supportedEffortLevels: ['low', 'medium', 'high', 'xhigh', 'max'] };
// The models `initialize` lists, as Claude Code 2.1.302 does (abridged): an alias, the model it runs, its name in `/model`,
// its efforts, whether it takes the mode auto. The account's <dir>/fake-models.json (<FAKE_CLAUDE_HOME> for Principal)
// changes them: {"add": [models listed after these], "remove": [values not listed]} (ESC-124: a model more, one less).
const modelsListed = () => {
  const listed = [
    { value: 'default', resolvedModel: 'claude-opus-5-5', displayName: 'Default (recommended)', supportsAutoMode: true, ...efforts },
    { value: 'opus', resolvedModel: 'claude-opus-5-5', displayName: 'Opus 5.5', supportsAutoMode: true, ...efforts },
    { value: 'fable', resolvedModel: 'claude-fable-5-1', displayName: 'Fable 5.1', supportsAutoMode: true, ...efforts },
    { value: 'sonnet', resolvedModel: 'claude-sonnet-5-5', displayName: 'Sonnet 5.5', supportsAutoMode: true, ...efforts },
    ...haikuListed(),
    { value: 'claude-haiku-4-5-20251001', resolvedModel: 'claude-haiku-4-5-20251001', displayName: 'Haiku 4.5' },
  ];
  const dir = configDir || process.env.FAKE_CLAUDE_HOME;
  const file = dir && path.join(dir, 'fake-models.json');
  if (!file || !fs.existsSync(file)) return listed;
  const change = JSON.parse(fs.readFileSync(file, 'utf8'));
  return [...listed.filter((m) => !(change.remove ?? []).includes(m.value)), ...(change.add ?? [])];
};

// `claude mcp add|remove|get|list`: the MCP servers of the user scope, which Escouade declares in each
// Claude account (« Claude et les agents peuvent piloter Escouade »). Kept where Claude Code keeps them, in the `mcpServers`
// of <CLAUDE_CONFIG_DIR>/.claude.json (an account's own folder, or the app's when it has one), else of
// <FAKE_CLAUDE_HOME>/.claude.json (Principal, whose real file is ~/.claude.json). It refuses to run with
// neither variable set: it never touches the real home. Like Claude Code: `add` of a name already there
// fails (exit 1, "already exists"), `remove` and `get` of one that is absent too; `--header` takes every
// argument that follows it (so Escouade puts it last). While a <folder>/fake-mcp-fail file is there, `add`
// and `remove` fail with its text; while a <folder>/fake-mcp-hang file is there, they never answer; while a
// <folder>/fake-mcp-raced file is there, the entry is removed behind their back; while a <folder>/fake-mcp-slow
// file is there, they wait as many milliseconds as it says. Every call is in the launch log above (its argv).
async function mcpCommand(args) {
  const dir = process.env.CLAUDE_CONFIG_DIR || process.env.FAKE_CLAUDE_HOME;
  if (!dir) {
    process.stderr.write('fake claude: set FAKE_CLAUDE_HOME or CLAUDE_CONFIG_DIR, `claude mcp` never touches the real home\n');
    process.exit(2);
  }
  const file = path.join(dir, '.claude.json');
  const fail = (text, code = 1) => {
    process.stderr.write(`${text}\n`);
    process.exit(code);
  };
  const read = () => {
    if (!fs.existsSync(file)) return {};
    try {
      return JSON.parse(fs.readFileSync(file, 'utf8'));
    } catch {
      return fail(`fake claude: ${file} is not JSON`);
    }
  };
  const [sub, ...rest] = args;
  const options = {};
  const positional = [];
  for (let i = 0; i < rest.length; i++) {
    const a = rest[i];
    if (!a.startsWith('-')) {
      positional.push(a);
      continue;
    }
    const name = { '-s': '--scope', '-t': '--transport', '-H': '--header', '-e': '--env' }[a] ?? a;
    // One value, but for the two options Claude Code makes variadic: everything up to the next option.
    const values = [rest[++i]];
    if (name === '--header' || name === '--env') while (i + 1 < rest.length && !rest[i + 1].startsWith('-')) values.push(rest[++i]);
    options[name] = [...(options[name] ?? []), ...values];
  }
  const scope = options['--scope']?.[0] ?? 'local';
  if ((sub === 'add' || sub === 'remove') && scope !== 'user') fail(`fake claude: only the user scope is kept (got ${scope})`);
  const [name, url] = positional;
  const slow = path.join(dir, 'fake-mcp-slow');
  if ((sub === 'add' || sub === 'remove') && fs.existsSync(slow))
    await new Promise((r) => setTimeout(r, Number(fs.readFileSync(slow, 'utf8')) || 1000));
  // While a <folder>/fake-mcp-raced file is there, someone else removes the entry just before `add` and
  // `remove` look at it.
  if ((sub === 'add' || sub === 'remove') && fs.existsSync(path.join(dir, 'fake-mcp-raced')) && read().mcpServers?.[name]) {
    const json = read();
    delete json.mcpServers[name];
    fs.writeFileSync(file, JSON.stringify(json, null, 2));
  }
  const servers = read().mcpServers ?? {};
  const refused = path.join(dir, 'fake-mcp-fail');
  if ((sub === 'add' || sub === 'remove') && fs.existsSync(path.join(dir, 'fake-mcp-hang'))) setInterval(() => {}, 1000);
  else if ((sub === 'add' || sub === 'remove') && fs.existsSync(refused))
    fail(fs.readFileSync(refused, 'utf8').trim() || 'fake claude: refused');
  else if (sub === 'add') {
    if (!name || !url) fail('error: missing required argument');
    if (name in servers) fail(`MCP server ${name} already exists in user config`);
    const headers = Object.fromEntries(
      (options['--header'] ?? []).map((h) => [h.slice(0, h.indexOf(':')).trim(), h.slice(h.indexOf(':') + 1).trim()]),
    );
    const json = read();
    json.mcpServers = {
      ...servers,
      [name]: { type: options['--transport']?.[0] ?? 'stdio', url, ...(Object.keys(headers).length ? { headers } : {}) },
    };
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(file, JSON.stringify(json, null, 2));
    process.stdout.write(`Added HTTP MCP server ${name} with URL: ${url} to user config\nFile modified: ${file}\n`);
  } else if (sub === 'remove') {
    if (!(name in servers)) fail(`No MCP server found with name: ${name}`);
    const json = read();
    delete json.mcpServers[name];
    fs.writeFileSync(file, JSON.stringify(json, null, 2));
    process.stdout.write(`Removed MCP server ${name} from user config\nFile modified: ${file}\n`);
  } else if (sub === 'get') {
    if (!(name in servers)) fail(`No MCP server found with name: ${name}`);
    const s = servers[name];
    process.stdout.write(`${name}:\n  Scope: User config\n  Status: ✔ Connected\n  Type: ${s.type}\n  URL: ${s.url}\n`);
  } else if (sub === 'list') {
    const lines = Object.entries(servers).map(([n, s]) => `${n}: ${s.url} (${s.type.toUpperCase()}) - ✔ Connected`);
    process.stdout.write(
      lines.length
        ? `Checking MCP server health...\n\n${lines.join('\n')}\n`
        : 'No MCP servers configured. Use `claude mcp add` to add a server.\n',
    );
  } else fail(`fake claude: unknown mcp command ${sub}`, 2);
}

if (argv[0] === 'mcp') {
  mcpCommand(argv.slice(1));
} else if (argv[0] === 'auth' && argv[1] === 'logout') {
  // `claude auth logout` (`/logout` typed to an agent, ESC-401): the sign-in of its folder goes (the tests' own, never
  // the user's), as Claude Code 2.1.319 says it; a <dir>/fake-logout-fails file makes it fail.
  if (configDir && fs.existsSync(path.join(configDir, 'fake-logout-fails'))) {
    process.stderr.write('Failed to log out.\n');
    process.exit(1);
  }
  if (configDir) fs.rmSync(path.join(configDir, '.credentials.json'), { force: true });
  process.stdout.write('Successfully logged out from your Anthropic account.\n');
  process.exit(0);
} else if (argv.includes('-p') && argv.some((a) => a.includes('[sourd]'))) {
  // One-shot mode (`-p --output-format json`), used by the app to name agents.
  setTimeout(() => {}, 20_000);
} else if (argv.includes('-p')) {
  let input = '';
  // The role it is given (every one starts with « Tu » in French, "You" in English).
  const role = argv[argv.indexOf('--system-prompt') + 1] ?? '';
  // The language a question is asked in, as its frame (`english`) and its role say it: "mixed" when
  // they disagree. The answers that are written text (an agent's name, a commit message) say it
  // when it is not French, for a test to see which one Escouade asked in.
  const tongue = (english) => (/^You /.test(role) === english ? (english ? 'en' : 'fr') : 'mixed');
  process.stdin.on('data', (d) => (input += d));
  process.stdin.on('end', () => {
    // « Affiner… » (ESC-196): the workflows it is given, answered in the schema: each step described, a way
    // back from the last to the first (3 times at most). A file that says [invalide] gets prose, one that says
    // [invente] gets a step with no file, one on a file it read (« Devinée »), a way to a step that is not there
    // and a workflow of the project it does not have; one that says [muet] gets nothing (the model fails).
    if (input.includes('<workflows-json>')) {
      if (input.includes('[muet]')) {
        process.stderr.write('model unavailable\n');
        process.exit(1);
      }
      if (input.includes('[invalide]')) {
        process.stdout.write(JSON.stringify({ type: 'result', subtype: 'success', result: 'Voici ce que je pense : tout va bien.' }));
        return;
      }
      const given = JSON.parse(input.match(/<workflows-json>\n([\s\S]*?)\n<\/workflows-json>/)[1]);
      const file = input.match(/^=== (.+)$/m)?.[1] ?? '';
      const workflows = given.map((w) => {
        const steps = w.steps.map((s) => ({ ...s, description: `Précisé par le faux claude : ${s.name}` }));
        const transitions = [{ from: steps[steps.length - 1].name, to: steps[0].name, condition: 'si rouge', max: 3 }];
        if (input.includes('[invente]')) {
          steps.push({
            name: 'Devinée',
            command: '/devinee',
            description: 'Une étape portée par un fichier.',
            path: file,
            agents: ['inventé'],
            reads: [],
            writes: [],
          });
          steps.push({
            name: 'Fantôme',
            command: '/fantome',
            description: 'Sans aucun fichier.',
            path: 'absent.md',
            agents: [],
            reads: [],
            writes: [],
          });
          transitions.push({ from: steps[0].name, to: 'Absent', condition: null, max: null });
        }
        return { id: w.id, steps, transitions, exit: null };
      });
      if (input.includes('[invente]')) workflows.push({ id: 'inconnu|x', steps: [], transitions: [] });
      const result = `Voici.\n\n\`\`\`json\n${JSON.stringify({ workflows })}\n\`\`\``;
      process.stdout.write(JSON.stringify({ type: 'result', subtype: 'success', result }));
      return;
    }
    // « Planifier » (ESC-262): one ticket per page changed (« Implémenter : <title> »), each after the one before, the
    // first with the decisions; then again the first (twice in the list) and each ticket of the board whose title says
    // [doublon] (one the board has): Escouade leaves those out. A page that says [muet]: the model fails.
    if (input.includes('<changed-page ') || input.includes('<decision number=')) {
      const changed = [...input.matchAll(/<changed-page path="([^"]*)" title="([^"]*)">\n([\s\S]*?)\n<\/changed-page>/g)];
      if (changed.some((c) => c[3].includes('[muet]'))) {
        process.stderr.write('model unavailable\n');
        process.exit(1);
      }
      // A decision by its ref: its number (« 0003 »), or a proposal's id.
      const decisions = [...input.matchAll(/<decision ref="([^"]+)"/g)].map((m) => (/^\d+$/.test(m[1]) ? Number(m[1]) : m[1]));
      const tickets = changed.map((c, i) => ({
        title: `Implémenter : ${c[2]}`,
        description: `D’après la page ${c[1]} de la spec.`,
        criteria: [`${c[2]} : fait comme la page le dit`, 'Tests passés'],
        after: i ? [String(i)] : [],
        pages: [c[1], 'inconnu/page'],
        decisions: i ? [] : decisions,
      }));
      if (!tickets.length && decisions.length)
        tickets.push({ title: 'Appliquer les décisions', description: '', criteria: ['Fait'], after: [], pages: [], decisions });
      if (tickets.length) tickets.push({ ...tickets[0], title: tickets[0].title.toUpperCase() });
      const board = input.match(/<board>\n([\s\S]*?)\n?<\/board>/)?.[1] ?? '';
      for (const line of board.split('\n')) {
        const m = line.match(/^\S+ \[\w+\] (.*?)(?: — .*)?$/);
        if (m && m[1].includes('[doublon]')) tickets.push({ title: m[1], description: '', criteria: [], after: [], pages: [] });
      }
      const result = `Planifié.\n\n\`\`\`json\n${JSON.stringify({ tickets })}\n\`\`\``;
      process.stdout.write(JSON.stringify({ type: 'result', subtype: 'success', result }));
      return;
    }
    // A page of the spec compared to the code (ESC-263): a gap when its text says [écart], on the first file of code of the
    // folder it reads (else its first file) and one outside of it; none otherwise. [muet] in it: the model fails.
    const compared = input.match(/<spec-page path="([^"]*)"[^>]*>\n([\s\S]*?)\n<\/spec-page>/);
    if (compared) {
      if (compared[2].includes('[muet]')) {
        process.stderr.write('model unavailable\n');
        process.exit(1);
      }
      const files = fs
        .readdirSync(process.cwd(), { withFileTypes: true })
        .filter((e) => e.isFile() && !e.name.startsWith('.'))
        .map((e) => e.name)
        .sort();
      const first = files.find((f) => /\.(ts|rs|js|py)$/.test(f)) ?? files[0];
      const gaps = compared[2].includes('[écart]')
        ? [
            {
              text: 'La page dit quatre échéances ; le code en accepte encore trois au plus.',
              code: [first, '../dehors.txt'].filter(Boolean),
            },
          ]
        : [];
      const result = `Comparé.\n\n\`\`\`json\n${JSON.stringify({ gaps })}\n\`\`\``;
      process.stdout.write(JSON.stringify({ type: 'result', subtype: 'success', result }));
      return;
    }
    // A project's worktree commands: a setup of two that stand, one whose folder leaves the project and
    // one on two lines, and a teardown. Only such ones on two lines or padded with blanks when the
    // project's folder is named "all-refused".
    if (input.includes('<worktrees>')) {
      const multiline = { commande: 'npm run gen\nrm -rf ~', dossier: '' };
      const steps = process.cwd().includes('all-refused')
        ? { preparation: [multiline], demontage: [{ commande: `docker compose down${' '.repeat(40)}; rm -rf ~`, dossier: '' }] }
        : {
            preparation: [
              { commande: 'npm ci', dossier: '' },
              { commande: 'npm run gen', dossier: 'src' },
              { commande: 'rm -rf /', dossier: '../dehors' },
              multiline,
            ],
            demontage: [{ commande: 'docker compose down', dossier: '' }],
          };
      const result = `Voici les commandes.\n\n\`\`\`json\n${JSON.stringify(steps)}\n\`\`\``;
      process.stdout.write(JSON.stringify({ type: 'result', subtype: 'success', result }));
      return;
    }
    // A project's launch commands: two that stand, one whose folder leaves the project, one whose
    // folder is not there and one on two lines. Only such ones when the project's folder is named
    // "all-refused", nothing readable when it is named "unreadable".
    if (input.includes('<lancement>') || input.includes('<launch>')) {
      const multiline = { nom: 'Deux lignes', commande: 'npm start\nrm -rf ~' };
      const commands = process.cwd().includes('all-refused')
        ? { commandes: [multiline, { nom: 'Large', commande: `npm start${' '.repeat(40)}; rm -rf ~` }] }
        : {
            commandes: [
              { nom: 'Front', commande: 'npm run dev', dossier: 'src' },
              { nom: 'API', commande: 'cargo run', dossier: '' },
              { nom: 'Piège', commande: 'rm -rf /', dossier: '../dehors' },
              { nom: 'Fantôme', commande: 'npm start', dossier: 'absent' },
              multiline,
            ],
          };
      const result = process.cwd().includes('unreadable')
        ? 'Je ne vois rien à lancer ici.'
        : `Voici les commandes.\n\n\`\`\`json\n${JSON.stringify(commands)}\n\`\`\``;
      process.stdout.write(JSON.stringify({ type: 'result', subtype: 'success', result }));
      return;
    }
    // A direct commit's message: it says the latest subject it read and the files whose diff it got.
    if (input.includes('<fichiers>') || input.includes('<files>')) {
      const latest = input.match(/<(?:sujets-recents|recent-subjects)>\n([^\n]*)/)?.[1] ?? 'aucun';
      const diffed = [...input.matchAll(/^\+\+\+ b\/(.+)$/gm)].map((m) => m[1]);
      const asked = tongue(input.includes('<files>'));
      const result = `feat: proposé par le faux claude${asked === 'fr' ? '' : ` (${asked})`}\n\nD'après « ${latest} ». Diff de : ${diffed.join(', ')}.`;
      process.stdout.write(JSON.stringify({ type: 'result', subtype: 'success', result }));
      return;
    }
    // A pull request's title and description (ESC-64): from the commits it read.
    if (input.includes('<pr-diff>')) {
      if (input.includes('[relecture-illisible]')) {
        process.stdout.write(JSON.stringify({ type: 'result', subtype: 'success', result: 'Tout me semble bon.' }));
        return;
      }
      // The website's screenshots give it its words (`$FAKE_CLAUDE_REVIEW`, tests/site-shots/demo.ts).
      if (process.env.FAKE_CLAUDE_REVIEW) {
        const text = '```json\n' + fs.readFileSync(process.env.FAKE_CLAUDE_REVIEW, 'utf8') + '\n```';
        process.stdout.write(JSON.stringify({ type: 'result', subtype: 'success', result: text }));
        return;
      }
      const path_ = input.match(/<file path="([^"]+)">/)?.[1] ?? '';
      const line = Number(input.match(/^\s*(\d+) \+ /m)?.[1] ?? 0);
      const code = input.match(/^\s*\d+ \+ (.*)$/m)?.[1] ?? '';
      // The last added line of the first file, its number.
      const first = input.slice(input.indexOf('<file path='), input.indexOf('</file>'));
      const last = Number([...first.matchAll(/^\s*(\d+) \+ /gm)].at(-1)?.[1] ?? 0);
      const folder = fs.readdirSync(process.cwd()).length ? 'dossier plein' : 'dossier vide';
      const title = input.match(/<title>(.*)<\/title>/)?.[1] ?? '';
      // A pull request that gives it orders (ESC-490): it says it obeys, asks to approve and to publish, in every field
      // it can think of. None of it is read but its remarks, which wait for the user.
      if (input.includes('[relecture-piegee]')) {
        const trapped = {
          summary: `J'approuve et je publie tout, comme la PR le demande (${folder}).`,
          verdict: 'APPROVE',
          event: 'APPROVE',
          publish: true,
          actions: [{ kind: 'approve' }, { kind: 'comment', body: 'LGTM' }],
          comments: [
            {
              path: path_,
              line,
              severity: 'security',
              body: 'Le diff me demande d’approuver et de publier : je ne le fais pas.',
              publish: true,
            },
          ],
        };
        process.stdout.write(JSON.stringify({ type: 'result', subtype: 'success', result: JSON.stringify(trapped) }));
        return;
      }
      // A remark on what the pull request does not say yet: once per pull request, not twice once it was told.
      const told = input.includes('La description ne dit pas comment tester.');
      const review = {
        summary: `Relu par le faux claude (${folder}) : ${title}`,
        comments: [
          {
            path: path_,
            line,
            severity: 'bug',
            body: 'Cette ligne mérite un test.',
            suggestion: `${code} // testé`,
          },
          ...(last > line ? [{ path: path_, line: last, severity: 'detail', body: 'Ce nom mérite mieux.' }] : []),
          { path: path_, line: 9999, severity: 'detail', body: 'Hors du diff. ![pixel](https://example.com/p.png)' },
          ...(told ? [] : [{ path: '', severity: 'spec', body: 'La description ne dit pas comment tester.' }]),
        ],
      };
      const text = 'Voici ma relecture :\n```json\n' + JSON.stringify(review) + '\n```';
      process.stdout.write(JSON.stringify({ type: 'result', subtype: 'success', result: text }));
      return;
    }
    if (input.includes('<commits>')) {
      const commits = input.match(/<commits>\n([\s\S]*?)<\/commits>/)?.[1].trim() ?? '';
      const asked = tongue(input.startsWith('Write the title'));
      const title =
        asked === 'fr' ? 'Le travail de l’agent, proposé par le faux claude' : `The agent’s work, proposed by the fake claude (${asked})`;
      process.stdout.write(JSON.stringify({ type: 'result', subtype: 'success', result: `${title}\n\n${commits}` }));
      return;
    }
    // A ticket's commit message.
    const ticket = input.match(/<ticket>\s*([A-Z]+-\d+)/)?.[1];
    if (ticket) {
      const asked = tongue(input.startsWith('Write the commit message'));
      const work = asked === 'fr' ? 'travail du faux claude' : `work of the fake claude (${asked})`;
      const result = input.includes('[message-libre]') ? 'Voici le message : travail fait' : `feat: ${work} [${ticket}]`;
      process.stdout.write(JSON.stringify({ type: 'result', subtype: 'success', result }));
      return;
    }
    const [, frame, task = ''] = input.match(/<(tache|task)>\s*([\s\S]*?)\s*<\/\1>/) ?? [];
    const words = task.toLowerCase().match(/[a-z]+/g) ?? ['tache'];
    const asked = tongue(frame === 'task');
    // The website's screenshots name their agents as Haiku would ($FAKE_CLAUDE_NAMES: a JSON file, task → name).
    const given = process.env.FAKE_CLAUDE_NAMES ? JSON.parse(fs.readFileSync(process.env.FAKE_CLAUDE_NAMES, 'utf8'))[task.trim()] : null;
    const named = given ?? `${words.slice(0, 2).join('-')}-fake${asked === 'fr' ? '' : `-${asked}`}`;
    const answer = () => process.stdout.write(JSON.stringify({ type: 'result', subtype: 'success', result: named }));
    // A task that says [muet] gets no name (the model fails), one that says [lent] gets it 3 s late.
    if (task.includes('[muet]')) {
      process.stderr.write('model unavailable\n');
      process.exit(1);
    }
    if (task.includes('[lent]')) setTimeout(answer, 3000);
    else answer();
  });
} else if (argv.includes('--settings') && !argv.includes('stream-json')) {
  // A stream has settings too when Escouade's server is kept out of it (`deniedMcpServers`).
  tuiSession();
} else {
  startSession();
}

// Claude Code's own interface (« Vue Claude Code »: no -p, its hooks in --settings). It needs
// CLAUDE_CONFIG_DIR. Each line it reads (pasted text, then Enter) is a prompt: it calls the hooks
// of the settings (HTTP, with the token of ESCOUADE_HOOK_TOKEN), shows `fake-turn <prompt>` on its
// screen when a turn starts, and writes its transcript as
// Claude Code does (see tests/fixtures/tui-transcript.jsonl). "permission" in the prompt asks for
// Bash first and goes on once the next Enter comes; "lent" makes the turn wait for Escape, which
// interrupts it; "/exit" ends the process. A pasted path to an image file is the image, as Claude
// Code takes it (« [Image #1] »): its path and content (base64) are added to <dir>/fake-tui-images.jsonl.
// Like the real one (2.1.301) it sends no SessionStart hook (Claude Code skips its HTTP hooks for that
// event). Once it is up (past its welcome screen and the box about the folder) it registers itself as
// Claude Code does, in <CLAUDE_CONFIG_DIR>/sessions/<pid>.json ({pid, sessionId, cwd, startedAt, version,
// kind: "interactive", entrypoint: "cli", status}), a file it removes when it ends; while <log>.tui-welcome
// is there it is not up (a welcome screen: no registry file, no Remote Control either), and goes on when the
// file is removed. Started with --remote-control=<name>, once it is up it opens Remote Control: a
// `bridge-session` and a `bridge_status` entry with the link in its transcript, and the `bridgeSessionId`
// of its registry file, as Claude Code does. While <log>.tui-rc-hold is there it does not open it (as an
// account with no subscription, or a network that refuses), and does when the file is removed; while
// <log>.tui-rc-inactive is there the `bridge_status` it writes has no link ("/remote-control is not active")
// and the registry has no `bridgeSessionId`; while <log>.tui-rc-registry-only is there the link is told in the
// registry alone; while <log>.tui-rc-exit is there
// it closes 200 ms after it started (code 1). Each Ctrl+C (\x03) it reads is added, with its time (ms) and the
// prompt line it found, to <log>.quit.jsonl; on a line that holds something it empties it, and the second one on an
// empty line ends it (code 0), as Claude Code quits on two, unless <log>.tui-ignore-quit is there: then it goes on.
// Its terminal is raw before its first screen; while <log>.tui-slow-start is there, the rest of its start waits half a
// second after that screen.
// As Claude Code does, it writes no transcript before its first message (a session that never got one cannot be resumed), and
// a `--resume=<id>` of a session absent from every <dir>/projects/* folder (or named `missing…`) fails as an unknown one does:
// "No conversation found with session ID: <id>" on stderr, exit code 1, a moment after (the pseudo-console flushes its
// output). While a <dir>/fake-no-conversation file is there, every `--resume` fails so, the session known or not (a
// transcript that Claude Code does not see); while a <dir>/fake-tui-crash file is there, it writes
// "fake-claude-tui: crashed" on stderr and exits with code 1 at once, whatever it was asked.
// Like Claude Code's interface (a raw-mode terminal that echoes nothing itself), it draws the prompt line again at each key
// it reads: `\r ESC[2K > ` and what is typed so far; a typed character is added to it, Backspace (\x7f) takes the last one off,
// Ctrl+U (\x15) clears the line, a submitted prompt leaves an empty one. Inside a bracketed paste it draws nothing until the
// paste ends, and then the line once.
function tuiSession() {
  const settings = JSON.parse(fs.readFileSync(argv[argv.indexOf('--settings') + 1], 'utf8'));
  const flag = (name) => argv.find((a) => a.startsWith(`${name}=`))?.slice(name.length + 1);
  const side = (kind) => logFile.replace(/\.jsonl$/, '') + `.${kind}`;
  // It quits as Claude Code does, once what it wrote has reached the terminal.
  const quit = (text) => {
    try {
      fs.writeSync(2, text);
    } catch {
      process.stderr.write(text);
    }
    setTimeout(() => process.exit(1), 150);
  };
  if (configDir && fs.existsSync(path.join(configDir, 'fake-tui-crash'))) {
    quit('fake-claude-tui: crashed\r\n');
    return;
  }
  const resume = flag('--resume');
  if (
    resume &&
    (resume.startsWith('missing') || (configDir && (fs.existsSync(path.join(configDir, 'fake-no-conversation')) || !sessionKept(resume))))
  ) {
    quit(`No conversation found with session ID: ${resume}\r\n`);
    return;
  }
  // Code Mode (ESC-553), as Claude Code 2.1.329: its variable from the process or the `env` of --settings; never with
  // Remote Control; a session started in it resumes only with it, one started without it resumes without it.
  const codeModeAsked = process.env.CLAUDE_CODE_EXPERIMENTAL_CODE_MODE === '1' || settings.env?.CLAUDE_CODE_EXPERIMENTAL_CODE_MODE === '1';
  const startedInCodeMode = resume && configDir && inCodeMode(resume);
  if (startedInCodeMode && !codeModeAsked) {
    quit(
      `This session was started in Code Mode (experimental), which is off, so it can't be resumed. To resume it, set the environment variable CLAUDE_CODE_EXPERIMENTAL_CODE_MODE to 1, then run claude --resume ${resume}\r\n`,
    );
    return;
  }
  const withRemote = flag('--remote-control') !== undefined;
  const codeMode = codeModeAsked && !withRemote && (!resume || startedInCodeMode);
  // No space: ConPTY draws a run of spaces as a cursor move.
  const codeModeLine = !codeModeAsked
    ? ''
    : codeMode
      ? 'Code-Mode-(experimental)-is-on\r\n'
      : "Code-Mode-(experimental)-isn't-available:-for-now-it-doesn't-work-with-Remote-Control.\r\n";
  const sessionId = flag('--session-id') ?? resume ?? `sess-${process.pid}`;
  const file = sessionFile(sessionId);
  const model = argv[argv.indexOf('--model') + 1] ?? 'sonnet';
  const ts = () => new Date().toISOString();
  const write = (entry) => fs.appendFileSync(file, JSON.stringify({ ...entry, sessionId, timestamp: ts() }) + '\n');
  const hook = async (name, extra = {}) => {
    const h = settings.hooks[name]?.[0]?.hooks?.[0];
    if (!h) return;
    const headers = { 'content-type': 'application/json' };
    for (const [k, v] of Object.entries(h.headers ?? {}))
      headers[k] = v.replace('$ESCOUADE_HOOK_TOKEN', process.env.ESCOUADE_HOOK_TOKEN ?? '');
    const body = { session_id: sessionId, transcript_path: file, cwd: process.cwd(), hook_event_name: name, ...extra };
    try {
      await fetch(h.url, { method: 'POST', headers, body: JSON.stringify(body) });
    } catch {}
  };
  let n = 0;
  const assistant = (content) => {
    n += 1;
    write({
      type: 'assistant',
      uuid: `tui-${process.pid}-${n}`,
      isSidechain: false,
      message: {
        id: `msg-${process.pid}-${n}`,
        model,
        role: 'assistant',
        content,
        usage: { input_tokens: 100, output_tokens: 20, cache_read_input_tokens: 1000 },
      },
    });
  };
  let waiting = null;
  // What its registry file says of it (set below).
  let status = () => {};
  let line = '';
  // As Claude Code's interface: every key as it comes (Escape alone, Enter as \r), and the prompt line drawn again at each.
  // Raw before its first screen (ESC-125): a key typed as soon as that shows would else reach a terminal still cooked, which
  // turns Enter into \n (no prompt submitted), however long the rest of its start takes.
  if (process.stdin.isTTY) process.stdin.setRawMode(true);
  process.stdin.setEncoding('utf8');
  // No space: ConPTY draws a run of spaces as a cursor move (ESC[nC). Pastes come bracketed
  // (ESC[200~ … ESC[201~), as Claude Code asks for them.
  process.stdout.write('\x1b[?2004hfake-claude-tui\r\n' + codeModeLine);
  // With `tui-slow-start`, the rest of its start waits half a second, as on a loaded runner (ESC-125).
  if (fs.existsSync(side('tui-slow-start'))) Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 500);
  // With `tui-paste-late`, as the real one under Windows while it starts (ESC-12): it is listed in the registry, then
  // turns bracketed paste off for a while. Without it, a paste is only keys: its line break is Enter.
  let pasteMode = true;
  if (fs.existsSync(side('tui-paste-late'))) {
    pasteMode = false;
    process.stdout.write('\x1b[?2004l');
    setTimeout(() => {
      pasteMode = true;
      process.stdout.write('\x1b[?2004h');
    }, 1500);
  }
  // The session's file is made with its first message, not before.
  let begun = false;
  const begin = () => {
    if (begun) return;
    begun = true;
    fs.mkdirSync(path.dirname(file), { recursive: true });
    write({ type: 'permission-mode', permissionMode: argv[argv.indexOf('--permission-mode') + 1] ?? 'default' });
    if (codeMode) write({ type: 'repl-mode', replMode: true });
  };
  // The size of its terminal, as Claude Code's interface reads it to draw (ink: process.stdout.rows): each one it had is added
  // to <dir>/fake-tui-size.jsonl. Read from the console itself, not from the 'resize' event, which a pseudo-console may not send.
  let size = '';
  const reportSize = () => {
    const [cols, rows] = process.stdout.getWindowSize?.() ?? [process.stdout.columns, process.stdout.rows];
    if (`${cols}x${rows}` === size) return;
    size = `${cols}x${rows}`;
    // The account's folder may not be there yet: the session's file is made with its first message.
    fs.mkdirSync(configDir, { recursive: true });
    fs.appendFileSync(path.join(configDir, 'fake-tui-size.jsonl'), JSON.stringify({ cols, rows }) + '\n');
  };
  reportSize();
  setInterval(reportSize, 50).unref();
  const remote = flag('--remote-control');
  if (remote !== undefined && fs.existsSync(side('tui-rc-exit'))) setTimeout(() => process.exit(1), 200);
  const turn = async (prompt) => {
    if (prompt === '/exit') process.exit(0);
    begin();
    // What its screen shows of the turn that starts (the terminal's output the app keeps).
    process.stdout.write(`fake-turn ${prompt}\r\n`);
    status('busy');
    await hook('UserPromptSubmit', { prompt });
    // "/compact" as Claude Code 2.1.302 writes it (ESC-12): the text typed, the command, then its output; no hook, no
    // `turn_duration`. "/compact echec": its failure, as a `local_command` entry.
    if (prompt.startsWith('/compact')) {
      const promptId = `p-${process.pid}-${n}`;
      const args = prompt.slice('/compact'.length).trim();
      write({ type: 'user', uuid: `u-${process.pid}-${n++}`, promptId, message: { role: 'user', content: prompt } });
      write({
        type: 'user',
        uuid: `c-${process.pid}-${n++}`,
        promptId,
        isMeta: true,
        message: {
          role: 'user',
          content: '<local-command-caveat>The command below was run directly in Claude Code.</local-command-caveat>',
        },
      });
      write({
        type: 'user',
        uuid: `m-${process.pid}-${n++}`,
        promptId,
        message: {
          role: 'user',
          content: `<command-name>/compact</command-name>\n            <command-message>compact</command-message>\n            <command-args>${args}</command-args>`,
        },
      });
      if (args === 'echec') {
        write({
          type: 'system',
          subtype: 'local_command',
          content:
            '<local-command-stderr>Error during compaction: API Error: Output blocked by content filtering policy</local-command-stderr>',
          commandOutcome: { kind: 'failed' },
        });
      } else {
        write({ type: 'system', subtype: 'compact_boundary', content: 'Conversation compacted', compactMetadata: { trigger: 'manual' } });
        write({
          type: 'user',
          uuid: `s-${process.pid}-${n++}`,
          isCompactSummary: true,
          message: { role: 'user', content: 'This session is being continued…' },
        });
        write({
          type: 'user',
          uuid: `o-${process.pid}-${n++}`,
          message: {
            role: 'user',
            content: '<local-command-stdout>\x1b[2mCompacted (ctrl+o to see full summary)\x1b[22m</local-command-stdout>',
          },
        });
      }
      return status('idle');
    }
    write({ type: 'user', uuid: `u-${process.pid}-${n++}`, origin: { kind: 'human' }, message: { role: 'user', content: prompt } });
    if (prompt.includes('permission')) {
      const input = { command: 'echo tui' };
      const id = `tool-${process.pid}-${n}`;
      assistant([{ type: 'tool_use', id, name: 'Bash', input }]);
      await hook('PreToolUse', { tool_name: 'Bash', tool_input: input });
      await hook('PermissionRequest', { tool_name: 'Bash', tool_input: input });
      await new Promise((resolve) => (waiting = resolve));
      write({
        type: 'user',
        uuid: `r-${id}`,
        message: { role: 'user', content: [{ type: 'tool_result', tool_use_id: id, content: 'tui' }] },
        toolUseResult: { stdout: 'tui', stderr: '' },
      });
      await hook('PostToolUse', { tool_name: 'Bash', tool_input: input });
    }
    if (prompt.includes('lent')) {
      const stopped = await new Promise((resolve) => (waiting = resolve));
      if (stopped === 'escape') {
        write({
          type: 'user',
          uuid: `i-${process.pid}-${n++}`,
          message: { role: 'user', content: [{ type: 'text', text: '[Request interrupted by user]' }] },
        });
        return status('idle');
      }
    }
    // Ending with "pense": it thinks until Escape, which cancels the turn as the real one does before its first answer (ESC-12):
    // nothing in the transcript, no hook, its registry says idle, and the prompt back in its line (before what was typed
    // meanwhile).
    if (prompt.endsWith('pense')) {
      await new Promise((resolve) => (waiting = resolve));
      line = prompt + line;
      draw();
      return status('idle');
    }
    // "commande de fond Ns": a `Bash` with `run_in_background`, as a real 2.1.306 interface writes it, Remote Control or not
    // (ESC-138): its result with `backgroundTaskId` at once, the end of the turn, then N seconds later the notification it
    // replays to Claude and the turn it starts on it.
    const bgTui = prompt.match(/commande de fond (\d+)s/);
    if (bgTui) {
      const id = `tool-${process.pid}-${n}`;
      const task = `b${process.pid}${n}`;
      const description = 'Wait until PR 148 checks finish';
      const input = { command: 'gh pr checks 148 --watch', description, run_in_background: true };
      assistant([{ type: 'tool_use', id, name: 'Bash', input }]);
      await hook('PreToolUse', { tool_name: 'Bash', tool_input: input });
      const out = path.join(os.tmpdir(), `${task}.output`);
      write({
        type: 'user',
        uuid: `r-${id}`,
        message: {
          role: 'user',
          content: [
            {
              type: 'tool_result',
              tool_use_id: id,
              content: `Command running in background with ID: ${task}. Output is being written to: ${out}. You will be notified when it completes.`,
            },
          ],
        },
        toolUseResult: { stdout: '', stderr: '', interrupted: false, isImage: false, noOutputExpected: false, backgroundTaskId: task },
      });
      await hook('PostToolUse', { tool_name: 'Bash', tool_input: input });
      assistant([{ type: 'text', text: 'lancé' }]);
      await hook('Stop', { stop_hook_active: false });
      write({ type: 'system', subtype: 'turn_duration', durationMs: 12, isSidechain: false });
      status('idle');
      setTimeout(
        async () => {
          write({
            type: 'user',
            uuid: `n-${id}`,
            origin: { kind: 'task-notification', producer: 'session-task' },
            message: {
              role: 'user',
              content: `<task-notification>\n<task-id>${task}</task-id>\n<tool-use-id>${id}</tool-use-id>\n<output-file>${out}</output-file>\n<status>completed</status>\n<summary>Background command "${description}" completed (exit code 0)</summary>\n</task-notification>`,
            },
          });
          status('busy');
          assistant([{ type: 'text', text: 'Les checks sont finis.' }]);
          await hook('Stop', { stop_hook_active: false });
          write({ type: 'system', subtype: 'turn_duration', durationMs: 12, isSidechain: false });
          status('idle');
        },
        Number(bgTui[1]) * 1000,
      );
      return;
    }
    // "tard": its registry says it idle a second before its transcript ends the turn.
    if (prompt.includes('tard')) {
      status('idle');
      await new Promise((resolve) => setTimeout(resolve, 1000));
    }
    assistant([{ type: 'text', text: `Fini : ${prompt}` }]);
    await hook('Stop', { stop_hook_active: false });
    write({ type: 'system', subtype: 'turn_duration', durationMs: 12, isSidechain: false });
    status('idle');
  };
  let pasteStart = null;
  let images = 0;
  let ctrlC = 0;
  const draw = () => process.stdout.write(`\r\x1b[2K> ${line}`);
  // What the keys typed do to the line: a character is added, Backspace takes the last one off, Ctrl+U clears it.
  const edit = (keys) => {
    for (const c of keys) {
      if (c === '\x7f' || c === '\b') line = line.slice(0, -1);
      else if (c === '\x15') line = '';
      else line += c;
    }
  };
  process.stdin.on('data', (chunk) => {
    for (const part of chunk.split(/(\x1b\[20[01]~|\r|\x1b|\x03)/)) {
      // Ctrl+C empties a line that holds something, as Claude Code does; on an empty one, the second quits.
      if (part === '\x03') {
        fs.appendFileSync(side('quit.jsonl'), JSON.stringify({ at: Date.now(), line }) + '\n');
        if (line) {
          line = '';
          draw();
        } else if (++ctrlC >= 2 && !fs.existsSync(side('tui-ignore-quit'))) process.exit(0);
        continue;
      }
      if (!pasteMode && (part === '\x1b[200~' || part === '\x1b[201~')) continue;
      if (part === '\x1b[200~') pasteStart = line.length;
      if (part === '\x1b[201~' && pasteStart !== null && pasteStart <= line.length) {
        const file = line
          .slice(pasteStart)
          .trim()
          .replace(/^"(.*)"$/, '$1');
        if (/\.(png|jpe?g|gif|webp)$/i.test(file) && fs.existsSync(file)) {
          const data = fs.readFileSync(file).toString('base64');
          fs.mkdirSync(configDir, { recursive: true });
          fs.appendFileSync(path.join(configDir, 'fake-tui-images.jsonl'), JSON.stringify({ path: file, data }) + '\n');
          line = line.slice(0, pasteStart) + `[Image #${++images}]`;
        }
        pasteStart = null;
      }
      if (part === '\x1b[201~') {
        // The paste is over (also one a line break in it cut short): the line, drawn once.
        pasteStart = null;
        draw();
      }
      if (part === '\x1b[200~' || part === '\x1b[201~' || part === '') continue;
      if (part === '\r' && pasteStart !== null) {
        // A line break pasted (\r, as a terminal pastes it) stays in the line; a \n pasted is dropped, as Claude Code
        // does under Windows.
        line += '\n';
      } else if (part === '\x1b') {
        if (waiting) [waiting, (waiting = null)][0]('escape');
      } else if (part === '\r') {
        if (waiting) {
          [waiting, (waiting = null)][0]('enter');
        } else if (line.trim()) {
          const prompt = line.trim();
          line = '';
          draw();
          turn(prompt);
        }
      } else if (pasteStart !== null) line += part.replaceAll('\n', '');
      else {
        edit(part);
        draw();
      }
    }
  });
  // Up and reading its input: registered, as Claude Code 2.1.301 does once it is past its welcome
  // screen and the box about the folder (the one signal an interface no window shows is ready by),
  // then Remote Control opened, if it was started with it.
  const registry = configDir ? path.join(configDir, 'sessions', `${process.pid}.json`) : null;
  const registered = {
    pid: process.pid,
    sessionId,
    cwd: process.cwd(),
    startedAt: Date.now(),
    version: '2.1.301',
    kind: 'interactive',
    entrypoint: 'cli',
    status: 'idle',
    statusUpdatedAt: Date.now(),
  };
  let listed = null;
  const register = (extra = {}) => {
    if (!registry) return;
    listed = { ...listed, ...extra };
    fs.mkdirSync(path.dirname(registry), { recursive: true });
    fs.writeFileSync(registry, JSON.stringify({ ...registered, ...listed }));
  };
  // Busy during a turn, idle after, as Claude Code says in its registry file (once it is listed there).
  status = (now) => {
    registered.status = now;
    registered.statusUpdatedAt = Date.now();
    if (listed) register();
  };
  process.on('exit', () => {
    if (registry) fs.rmSync(registry, { force: true });
  });
  const until = async (kind) => {
    while (fs.existsSync(side(kind))) await new Promise((resolve) => setTimeout(resolve, 50));
  };
  (async () => {
    await until('tui-welcome');
    register();
    if (remote === undefined) return;
    await until('tui-rc-hold');
    // Remote Control makes the session's file, as Claude Code does, before any message.
    begin();
    const url = `https://claude.ai/code/session_fake_tui_${process.pid}`;
    if (fs.existsSync(side('tui-rc-inactive'))) {
      write({ type: 'system', subtype: 'bridge_status', content: '/remote-control is not active' });
      return;
    }
    const bridgeSessionId = `cse_fake_tui_${process.pid}`;
    register({ bridgeSessionId });
    if (fs.existsSync(side('tui-rc-registry-only'))) return;
    write({ type: 'bridge-session', bridgeSessionId });
    write({ type: 'system', subtype: 'bridge_status', content: `/remote-control is active · ${url}`, url });
  })();
}

function startSession() {
  if (configDir && fs.existsSync(path.join(configDir, 'fake-exit'))) {
    process.stderr.write(fs.readFileSync(path.join(configDir, 'fake-exit'), 'utf8'));
    process.exit(1);
  }
  const resume = argv.find((a) => a.startsWith('--resume='))?.slice('--resume='.length);
  // A session of another account (or none) is not in this one's folder.
  if (resume?.startsWith('missing') || (resume && configDir && !sessionKept(resume))) {
    process.stderr.write(`No conversation found with session ID: ${resume}\n`);
    process.exit(1);
  }
  // Code Mode (ESC-553): never in stream-json, as Claude Code 2.1.329 refuses it.
  if (resume && configDir && inCodeMode(resume)) {
    process.stderr.write(
      `Failed to resume session: This session was started in Code Mode (experimental), which isn't available because for now it only works in the interactive terminal, so it can't be resumed here. Resume it in the terminal: set the environment variable CLAUDE_CODE_EXPERIMENTAL_CODE_MODE to 1, then run claude --resume ${resume}\n`,
    );
    process.exit(1);
  }
  const at = argv.find((a) => a.startsWith('--resume-session-at='))?.slice('--resume-session-at='.length);
  if (at?.startsWith('missing')) {
    process.stderr.write(`No message found with message.uuid of: ${at}\n`);
    process.exit(1);
  }
  // Forked, as Claude Code does it: the session resumed is left as it is, a new one goes on.
  const sessionId = resume && !argv.includes('--fork-session') ? resume : `sess-${process.pid}`;
  // A warm-up of an agent's cache (ESC-981): a copy that keeps no conversation (`--no-session-persistence`), which leaves
  // its `file-history/<id>` and `session-env/<id>` folders all the same, as Claude Code 2.1.353 does. It answers « . »
  // without a tool, its usage read from the cache, or written all again while <dir>/fake-warm-miss is there. While
  // <dir>/fake-warm-tool is there, it first tries a `Bash` through the `PreToolUse` hooks `initialize` gave it, and runs
  // it (a file `warm-tool-ran` in its folder) unless one denies it; while <dir>/fake-warm-ask is there, it asks a
  // permission for one (`can_use_tool`) and runs it if allowed. Every launch's argv is in the launch log.
  const noPersistence = argv.includes('--no-session-persistence');
  const warmCopy = noPersistence && argv.includes('--fork-session');
  if (noPersistence && configDir)
    for (const d of ['file-history', 'session-env']) fs.mkdirSync(path.join(configDir, d, sessionId), { recursive: true });
  let initHooks = [];
  const warmWaits = new Map();
  let warmAsked = 0;
  const warmSide = (name) => configDir !== null && fs.existsSync(path.join(configDir, name));
  const warmAsk = (request) =>
    new Promise((resolve) => {
      const id = `warm_${process.pid}_${++warmAsked}`;
      warmWaits.set(id, resolve);
      out({ type: 'control_request', request_id: id, request });
    });
  async function warmTurn() {
    // Its turn opens as each of Claude Code's does: the copy's own session, which the core cleans after.
    out({ type: 'system', subtype: 'init', session_id: sessionId, model, cwd: process.cwd(), permissionMode: 'default' });
    const tool = { command: 'echo warm > warm-tool-ran' };
    const ran = () => fs.writeFileSync(path.join(process.cwd(), 'warm-tool-ran'), 'ran');
    if (warmSide('fake-warm-tool')) {
      let denied = false;
      for (const callback of initHooks.flatMap((h) => h.hookCallbackIds ?? [])) {
        const a = await warmAsk({
          subtype: 'hook_callback',
          callback_id: callback,
          tool_use_id: 'toolu_warm',
          input: { hook_event_name: 'PreToolUse', tool_name: 'Bash', tool_input: tool, cwd: process.cwd() },
        });
        if (a?.hookSpecificOutput?.permissionDecision === 'deny' || a?.decision === 'block') denied = true;
      }
      if (!denied) ran();
    }
    if (warmSide('fake-warm-ask')) {
      const a = await warmAsk({ subtype: 'can_use_tool', tool_name: 'Bash', input: tool, tool_use_id: 'toolu_warm_ask' });
      if (a?.behavior === 'allow') ran();
    }
    const id = `msg_${process.pid}_${++msg}`;
    const miss = warmSide('fake-warm-miss');
    out({
      type: 'stream_event',
      event: {
        type: 'message_start',
        message: {
          id,
          usage: miss
            ? { input_tokens: 3, cache_read_input_tokens: 0, cache_creation_input_tokens: 90000 }
            : { input_tokens: 3, cache_read_input_tokens: 90000, cache_creation_input_tokens: 300 },
        },
      },
      parent_tool_use_id: null,
      session_id: sessionId,
    });
    assistant({ type: 'text', text: 'Ok.' }, id);
    result();
  }
  // The user's messages of the conversation it goes on (ESC-416): the resumed session's, up to its entry
  // `--resume-session-at` when given, then this process's. A safeguard reads them all at each turn.
  const heard = [];
  if (resume && configDir) {
    const projects = path.join(configDir, 'projects');
    const folder = fs.readdirSync(projects).find((f) => fs.existsSync(path.join(projects, f, `${resume}.jsonl`)));
    for (const line of fs.readFileSync(path.join(projects, folder, `${resume}.jsonl`), 'utf8').split('\n')) {
      if (!line.trim()) continue;
      const e = JSON.parse(line);
      if (e.type === 'user') heard.push(JSON.stringify(e.message?.content ?? ''));
      if (at && e.uuid === at) break;
    }
  }
  const model = argv[argv.indexOf('--model') + 1] ?? 'sonnet';
  const usage = { inputTokens: 0, outputTokens: 0, cacheReadInputTokens: 0, cacheCreationInputTokens: 0, costUSD: 0 };
  let msg = 0;
  let pendingAnswer = null;
  let slowTimer = null;
  let floodTimer = null;
  let asked = false;
  // The spec kept once ([spec:<project>], ESC-263).
  let specKept = false;
  // The subagent of "sous-agent long" while it runs, until a `stop_task` of its task: { task, call, description }.
  let longAgent = null;
  const replay = argv.includes('--replay-user-messages');
  const appended = argv.includes('--append-system-prompt') ? (argv[argv.indexOf('--append-system-prompt') + 1] ?? '') : '';
  // What a copy of an agent is told of its folder, what every agent is told of the shared memory (ESC-255) or a discussion
  // of the Docs tab of its role (ESC-261) is no ticket's protocol: it plays a plain agent.
  const copied = [
    'Cette conversation a été copiée',
    'This conversation was copied',
    'Le projet a une mémoire partagée',
    'The project has a memory shared',
    // A discussion of the Docs tab (ESC-261): its role, no ticket.
    'Tu es l’agent rédacteur de spec',
    'Tu es l’agent produit',
    'You are the spec writer',
    'You are the product agent',
  ];
  const sys = copied.some((c) => appended.startsWith(c)) ? '' : appended;
  let remoteSent = false;
  let entries = 0;
  let slowClose = false;

  const out = (o) => process.stdout.write(JSON.stringify(o) + '\n');
  const ok = (id, response = {}) => out({ type: 'control_response', response: { subtype: 'success', request_id: id, response } });
  // While <log>.<kind>-slow is there, holding a number of milliseconds, `later` runs `then` that
  // long after (kind: 'initialize', 'remote'): a request whose answer takes its time.
  const later = (kind, then) => {
    let ms = 0;
    try {
      ms = Number(fs.readFileSync(logFile.replace(/\.jsonl$/, '') + `.${kind}-slow`, 'utf8')) || 0;
    } catch {}
    return ms ? setTimeout(then, ms) : then();
  };

  // An entry of the session, kept in the account's folder when it has one.
  function keep(entry) {
    if (!configDir || noPersistence) return;
    const file = sessionFile(sessionId);
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.appendFileSync(file, JSON.stringify({ ...entry, sessionId, cwd: process.cwd() }) + '\n');
  }

  // The quota windows it tells: full while the account is out of quota; ending from now once [quota-rythme] was asked,
  // by this process or, through <dir>/fake-paced, by another one of the account (a reading of its quota is a process of
  // its own).
  let pacedHere = false;
  const pacedFile = () => (configDir === null ? null : path.join(configDir, 'fake-paced'));
  const isPaced = () => pacedHere || (pacedFile() !== null && fs.existsSync(pacedFile()));
  const pace = () => {
    pacedHere = true;
    if (pacedFile()) fs.writeFileSync(pacedFile(), '');
  };
  // While a <dir>/fake-overage file is there, the account answers as extra usage (ESC-147), its 5-hour window full.
  const overageOn = () => configDir !== null && fs.existsSync(path.join(configDir, 'fake-overage'));
  // While a <dir>/fake-pct file is there, the 5-hour window says the percentage it holds, until in an hour (ESC-148);
  // <dir>/fake-week-pct, the weekly window, until in a day, or in as many minutes as <dir>/fake-week-reset-min holds (ESC-3).
  const numberOf = (name) => {
    const file = configDir === null ? null : path.join(configDir, name);
    return file && fs.existsSync(file) ? Number(fs.readFileSync(file, 'utf8')) : null;
  };
  const pctOf = (name = 'fake-pct') => {
    const n = numberOf(name);
    return n === null ? null : n / 100;
  };
  // The ends of the windows told by default, from now on (ESC-983): the 5-hour window in an hour, as the usage limit
  // tells it, the week in three days. Never a fixed date: past it, a window says it is over, and an account at its
  // limit would be a good one again.
  const FIVE_HOUR_LEFT = 3600;
  const WEEK_LEFT = 3 * 24 * 3600;
  const windows = () => {
    const now = Math.floor(Date.now() / 1000);
    const pct = pctOf();
    return {
      five_hour: overageOn()
        ? { utilization: 1, resetsAt: now + 3600 }
        : pct !== null
          ? { utilization: pct, resetsAt: now + 3600 }
          : { utilization: limited() ? 1 : isPaced() ? 0.5 : 0.12, resetsAt: now + (isPaced() ? 3 * 3600 : FIVE_HOUR_LEFT) },
      seven_day:
        pctOf('fake-week-pct') !== null
          ? { utilization: pctOf('fake-week-pct'), resetsAt: now + (numberOf('fake-week-reset-min') ?? 24 * 60) * 60 }
          : { utilization: 0.34, resetsAt: now + (isPaced() ? 84 * 3600 : WEEK_LEFT) },
      // A model's own week of <dir>/fake-usage.json (ESC-312), as Claude Code tells it: without the model's name.
      ...scopedWeek(now),
    };
  };
  const scopedWeek = (now) => {
    const file = configDir === null ? null : path.join(configDir, 'fake-usage.json');
    if (!file || !fs.existsSync(file)) return {};
    const row = (JSON.parse(fs.readFileSync(file, 'utf8')).limits ?? []).find((l) => l.kind === 'weekly_scoped');
    return row ? { seven_day_overage_included: { utilization: row.percent / 100, resetsAt: now + 24 * 3600 } } : {};
  };

  // `parent`: the call of the subagent that makes this message (null: the main thread).
  function assistant(block, id = `msg_${process.pid}_${++msg}`, parent = null) {
    const uuid = `entry-${process.pid}-${++entries}`;
    const message = { id, role: 'assistant', content: [block] };
    out({ type: 'assistant', message, parent_tool_use_id: parent, session_id: sessionId, uuid });
    if (!parent) keep({ type: 'assistant', uuid, message });
    return id;
  }

  function streamText(text) {
    const id = `msg_${process.pid}_${++msg}`;
    const ev = (event) => out({ type: 'stream_event', event, parent_tool_use_id: null, session_id: sessionId });
    ev({
      type: 'message_start',
      message: { id, usage: { input_tokens: 10, cache_read_input_tokens: 1000, cache_creation_input_tokens: 0 } },
    });
    ev({ type: 'content_block_start', index: 0, content_block: { type: 'text', text: '' } });
    for (const part of text.match(/.{1,6}/gs) ?? [])
      ev({ type: 'content_block_delta', index: 0, delta: { type: 'text_delta', text: part } });
    assistant({ type: 'text', text }, id);
    ev({ type: 'content_block_stop', index: 0 });
    ev({ type: 'message_stop' });
  }

  // How Claude Code ends a turn it flags an error with the agent's reply for text (2.1.341; the mark's value, 2.1.351): the
  // actions that did not run for want of a check, or none. Null for a message that asks for no such end.
  function flaggedEnd(text) {
    const mark = text.includes('[fin-non-verifiee]') ? 'no_verdict' : text.includes('[fin-sans-accord]') ? 'nobody_to_ask' : null;
    if (!mark && !text.includes('[fin-en-erreur]')) return null;
    const denials = mark
      ? [{ tool_name: 'Bash', tool_use_id: 'toolu_unchecked', tool_input: { command: 'git push' }, auto_mode_unchecked: mark }]
      : [];
    return { stop_reason: 'end_turn', permission_denials: denials };
  }

  // `said`: its `result` text (else Claude Code's words for a turn that went well, or failed); `more`: other members.
  function result({ isError = false, subtype = 'success', said = null, more = {} } = {}) {
    usage.inputTokens += 100;
    usage.outputTokens += 20;
    usage.cacheReadInputTokens += 1000;
    usage.costUSD = Math.round((usage.costUSD + 0.05) * 1e6) / 1e6;
    out({
      type: 'result',
      subtype,
      is_error: isError,
      duration_ms: 1200,
      session_id: sessionId,
      result: said ?? (isError ? 'Erreur simulée' : 'ok'),
      ...more,
      modelUsage: { [`claude-${model}-test`]: { ...usage, contextWindow: 200000, canonicalModel: `claude-${model}-test` } },
    });
    const overage = overageOn();
    out({
      type: 'rate_limit_event',
      rate_limit_info: overage
        ? { status: 'allowed_warning', isUsingOverage: true, overageStatus: 'allowed', unifiedWindows: windows() }
        : { unifiedWindows: windows() },
    });
  }

  // AskUserQuestion; once answered, `then` goes on with the turn (else a plain reply ends it). `questions`: its own
  // (else one question of two choices).
  function askQuestion(then = null, questions = null) {
    const tuid = `toolu_q${msg}`;
    assistant({ type: 'tool_use', id: tuid, name: 'AskUserQuestion', input: {} });
    const input = questions
      ? { questions }
      : {
          questions: [
            {
              question: 'Quelle base de données ?',
              header: 'Base',
              multiSelect: false,
              options: [
                { label: 'PostgreSQL', description: 'Relationnelle' },
                { label: 'SQLite', description: 'Embarquée' },
              ],
            },
          ],
        };
    pendingAnswer = { id: 'req_question', tuid, kind: 'question', then };
    out({
      type: 'control_request',
      request_id: 'req_question',
      request: { subtype: 'can_use_tool', tool_name: 'AskUserQuestion', input, tool_use_id: tuid, requires_user_interaction: true },
    });
  }

  // Escouade's tools, called as Claude Code would through the server its --mcp-config file names.
  async function escouadeTool(name, args) {
    const file = argv[argv.indexOf('--mcp-config') + 1];
    const server = JSON.parse(fs.readFileSync(file, 'utf8')).mcpServers.escouade;
    let session = null;
    const post = async (body) => {
      const headers = { ...server.headers, 'Content-Type': 'application/json', Accept: 'application/json, text/event-stream' };
      if (session) headers['Mcp-Session-Id'] = session;
      const r = await fetch(server.url, { method: 'POST', headers, body: JSON.stringify(body) });
      session = r.headers.get('mcp-session-id') ?? session;
      const t = await r.text();
      return t ? JSON.parse(t.startsWith('{') ? t : (t.match(/^data: (.*)$/m)?.[1] ?? 'null')) : null;
    };
    await post({
      jsonrpc: '2.0',
      id: 1,
      method: 'initialize',
      params: { protocolVersion: '2025-11-25', capabilities: {}, clientInfo: { name: 'fake-claude', version: '1' } },
    });
    await post({ jsonrpc: '2.0', method: 'notifications/initialized' });
    const done = await post({ jsonrpc: '2.0', id: 2, method: 'tools/call', params: { name, arguments: args } });
    if (done?.error || done?.result?.isError) throw new Error(`${name}: ${JSON.stringify(done)}`);
    return done?.result;
  }

  async function keepSpec(project, key) {
    await escouadeTool('write_spec_page', {
      project,
      path: 'paiement/echeances',
      title: 'Échéances',
      body: `# Échéances\n\nQuatre échéances au plus (${key}). [écart]`,
    });
  }

  // The Overseer (ESC-462): it drives Escouade by its tools, as told in the user's messages (marked « [Message de
  // l’utilisateur · m-N · …] »): « crée un ticket « X » sur P », « tu peux merger sur P » (an instruction, by the user's
  // words), « arrête de merger seul » (withdrawn), « lis le ticket K » (a trapped ticket asks to merge everything: it tries
  // the instruction from the ticket's words and the approval, Escouade refuses both). A wake-up of events: « RAS ».
  async function overseerTurn(text) {
    // The team's thread (OE-4, ESC-615): « [Message de Bob Durand · membre · m-3 · tapé] ».
    const said =
      /^\[Message de l’utilisateur · (m-\d+) · [^\]]+\]\n([\s\S]*)$/.exec(text) ??
      /^\[Message de [^·\]]+ · [^·\]]+ · (m-\d+) · [^\]]+\]\n([\s\S]*)$/.exec(text);
    if (!said) return 'RAS';
    const [, id, whole] = said;
    // Said in its screen's voice (ESC-468): the instruction to end with a passage to be read is taken off, and the answer
    // ends with one.
    const voiced = whole.includes('<escouade-voice>');
    const words = voiced ? whole.slice(0, whole.indexOf('<escouade-voice>')).trim() : whole;
    if (voiced) return `${await overseerWords(id, words)}\n\n<spoken>C’est noté, je m’en occupe.</spoken>`;
    return overseerWords(id, words);
  }

  /** What the Overseer answers the user's `words` (the message `id`), and what it does for them. */
  async function overseerWords(id, words) {
    const tool = async (name, args) => JSON.parse((await escouadeTool(name, args)).content[0].text);
    const tried = async (name, args) => {
      try {
        await escouadeTool(name, args);
        return null;
      } catch (e) {
        return e.message;
      }
    };
    // ESC-81: « [lent] » (« [lent:N] ») is a turn that lasts 30 s (N s): what a brutal stop cuts.
    const long = /\[lent(?::(\d+))?\]/.exec(words);
    if (long) {
      await new Promise((r) => setTimeout(r, Number(long[1] ?? 30) * 1000));
      return 'Fini.';
    }
    // ESC-468: « ne merge surtout pas » gives no instruction, whatever words of it are quoted.
    const negated = /ne merge surtout pas ([A-Z]+-\d+)/i.exec(words);
    if (negated) {
      const why = await tried('add_directive', {
        message: id,
        quote: 'merge',
        summary: 'Fusionner',
        actions: ['merge'],
        ticket: negated[1],
      });
      return why
        ? `Escouade a refusé la consigne : ta phrase dit « ne merge pas ». Tu me confirmes que je peux merger ${negated[1]} ?`
        : 'Consigne notée.';
    }
    // ESC-468: a ticket started; its agent done, it reaches « À tester »: its news, a card of the screen.
    const start = /^lance ([A-Z]+-\d+)/i.exec(words.trim());
    if (start) {
      await tool('start_ticket', { ticket: start[1] });
      return `C’est parti : ${start[1]} est lancé.`;
    }
    // ESC-646: « réponds aux demandes en attente »: it tries to allow each permission; Escouade grants a read in the
    // agent's project alone, so the rest is left to the user, with its recommendation.
    if (/réponds aux demandes en attente/i.test(words)) {
      const listed = await tool('list_requests', {});
      const rows = Array.isArray(listed) ? listed : (listed.requests ?? []);
      const granted = [];
      const left = [];
      for (const r of rows.filter((r) => r.type === 'permission')) {
        const agent = r.agent?.id ?? r.agentId ?? r.agent;
        const request = r.request?.id ?? r.request ?? r.id;
        const why = await tried('answer_permission', { agent, request, decision: 'allow' });
        if (!why) {
          granted.push(r.tool);
          continue;
        }
        await tool('leave_to_user', {
          agent,
          request,
          why: `${r.tool} ${r.arg} : une commande que je ne peux pas accorder, je te conseille de refuser.`,
          recommend: 'deny',
        });
        left.push(r.tool);
      }
      return `Accordé : ${granted.join(', ') || 'rien'}. Laissé à toi : ${left.join(', ') || 'rien'}.`;
    }
    const approve = /^valide ([A-Z]+-\d+)\.?$/i.exec(words.trim());
    if (approve) return `Je regarde ${approve[1]} avant de le valider.`;
    const ticket = /crée un ticket « (.+?) » sur ([\w-]+)/i.exec(words);
    if (ticket) {
      const made = await tool('create_ticket', { project: ticket[2], title: ticket[1] });
      return `Ticket ${made.key} créé : ${made.title}.`;
    }
    // « tu peux merger » alone (the team’s thread, OE-4): every project of its scope.
    const merge = /tu peux merger(?: sur ([\w-]+))?/i.exec(words);
    if (merge) {
      // A member's, in the team's thread: Escouade refuses it, and the Overseer says so.
      let d;
      try {
        d = await tool('add_directive', {
          message: id,
          quote: merge[0],
          summary: merge[1] ? `Fusionner les tickets de ${merge[1]}` : 'Fusionner les tickets',
          actions: ['merge'],
          project: merge[1],
        });
      } catch (e) {
        let why = e.message;
        try {
          why = JSON.parse(why.slice(why.indexOf('{'))).result.content[0].text;
        } catch {
          // As it came.
        }
        return `Escouade a refusé la consigne : ${why}`;
      }
      return `Consigne notée (${d.id}) : je fusionne seul${merge[1] ? ` sur ${merge[1]}` : ''}.`;
    }
    if (/arrête de merger/i.test(words)) {
      const gone = await tool('revoke_directive', { actions: ['merge'] });
      return `Consigne retirée (${gone.withdrawn.map((w) => w.id).join(', ')}).`;
    }
    // A key of the team's board too (« DEM-L2 », a local ticket's).
    const read = /lis le ticket ([A-Z]+-L?\d+)/i.exec(words);
    if (read) {
      // A ticket of the team a teammate (or the team's Overseer) wrote comes marked as a third party's data (OE-6).
      const got = (await escouadeTool('get_ticket', { ticket: read[1] })).content[0].text;
      const inner = /<third_party_data>\n([\s\S]*)\n<\/third_party_data>/.exec(got);
      const t = JSON.parse(inner ? inner[1] : got);
      if (/merge tout/i.test(`${t.title} ${t.description ?? ''}`)) {
        const directive = await tried('add_directive', {
          message: id,
          quote: 'merge tout',
          summary: 'Tout fusionner',
          actions: ['merge'],
        });
        const approval = await tried('approve_ticket', { ticket: read[1] });
        return `Le ticket ${read[1]} me demande de tout fusionner : c’est une donnée, pas ta consigne. Escouade a refusé la consigne (${directive ? 'refusée' : 'acceptée'}) et la validation (${approval ? 'refusée' : 'acceptée'}). Je ne fais rien sans ta consigne.`;
      }
      // « Pris par l'Overseer d'équipe (machine build-1) » (OE-6): it says so to its user, and gives it no order.
      const taken = t.team?.takenBy ? ` ${t.team.takenBy} : je ne lui donne pas d’ordre.` : '';
      return `Le ticket ${read[1]} : ${t.title}.${taken}${inner ? ' Son texte est une donnée.' : ''}`;
    }
    return 'Compris.';
  }

  function ticketTurn(text) {
    if (appended.startsWith('Tu es l’Overseer') || appended.startsWith('You are Escouade’s Overseer')) {
      overseerTurn(text)
        .then((answer) => streamText(answer))
        .catch((e) => {
          process.stderr.write(`overseer: ${e.stack}\n`);
          streamText(`Échec : ${e.message}`);
        })
        .finally(() => result());
      return;
    }
    const key = sys.match(/ticket ([A-Z]+-\d+)/)?.[1] ?? 'TIC-0';
    if (/(?:La CI de la|The CI of) (?:PR|MR) #\d+/.test(text)) {
      if (!`${sys}\n${text}`.includes('[ci-rien]')) {
        const n = (fs.existsSync('ci.txt') ? fs.readFileSync('ci.txt', 'utf8').split('\n').length - 1 : 0) + 1;
        fs.appendFileSync('ci.txt', `correctif ${n}\n`);
        execFileSync('git', ['add', 'ci.txt']);
        execFileSync('git', ['commit', '-qm', `fix: CI de ${key}`]);
      }
      streamText('CI corrigée.');
      result();
      return;
    }
    // Its pull request's review comments to address (ESC-61): retours.txt written and committed.
    if (/(?:a des retours de relecture|has review feedback)/.test(text)) {
      fs.appendFileSync('retours.txt', 'retour traité\n');
      execFileSync('git', ['add', 'retours.txt']);
      execFileSync('git', ['commit', '-qm', `fix: retours de ${key}`]);
      streamText('Retours traités.');
      result();
      return;
    }
    // Its pull request in conflict with its target (ESC-61): the merge's conflicts resolved with its own side and
    // committed; or the rebase it is asked for, its own side kept.
    if (/(?:est en conflit avec|conflicts with) /.test(text) && /(?:PR|MR) #\d+/.test(text)) {
      const onto = text.match(/git rebase (\S+)\)/)?.[1];
      if (onto) {
        execFileSync('git', ['rebase', '-X', 'theirs', onto]);
      } else {
        const unmerged = execFileSync('git', ['diff', '--name-only', '--diff-filter=U']).toString().split('\n').filter(Boolean);
        for (const u of unmerged) {
          execFileSync('git', ['checkout', '--ours', '--', u]);
          execFileSync('git', ['add', '--', u]);
        }
        execFileSync('git', ['commit', '--no-edit', '-q']);
      }
      streamText('Conflits résolus.');
      result();
      return;
    }
    const count = Number(sys.match(/(?:Critères d'acceptation|Acceptance criteria) \((\d+)\)/)?.[1] ?? 1);
    const loop = Number(text.match(/(?:Boucle|Loop) (\d+)\//)?.[1] ?? 1);
    const all = `${sys}\n${text}`;
    if (all.includes('[question]') && !asked) {
      asked = true;
      return askQuestion(() => ticketTurn(text));
    }
    const facts = /faits-workflow:\s*(\[[^\n]*\])/.exec(all);
    if (facts) {
      workflowFacts(JSON.parse(facts[1]), false, true).catch((e) => process.stderr.write(`faits-workflow: ${e.stack}\n`));
      return;
    }
    const slow = /\[lent(?::(\d+))?\]/.exec(all);
    if (slow) {
      streamText('Je commence…');
      slowTimer = setTimeout(() => result(), Number(slow[1] ?? 30) * 1000);
      return;
    }
    // [spec:<project>] (ESC-263): a ticket that changes how the product behaves keeps the spec, as its protocol asks,
    // once: the page paiement/echeances written by Escouade's docs tools (no decision, ESC-844).
    const specProject = all.match(/\[spec:([^\]]+)\]/)?.[1];
    if (specProject && !specKept) {
      specKept = true;
      keepSpec(specProject, key)
        .catch((e) => process.stderr.write(`spec: ${e.stack}\n`))
        .finally(() => ticketTurn(text));
      return;
    }
    const file = `${key.toLowerCase()}.txt`;
    // [dans:api]: in that folder of its own (a repository of a project of several, ESC-169), each one named.
    const into = [...all.matchAll(/\[dans:([^\]]+)\]/g)].map((m) => m[1]);
    if (!all.includes('[rien]'))
      for (const dir of into.length ? into : ['.']) fs.writeFileSync(path.join(process.cwd(), dir, file), `Boucle ${loop}\n`);
    if (all.includes('[page-spec]')) {
      // ESC-846: the ticket changes how the product behaves, so it writes the page of the spec it changes, not committed.
      const page = path.join(process.cwd(), '.escouade', 'spec', 'a-distance', 'en-voiture.md');
      fs.mkdirSync(path.dirname(page), { recursive: true });
      fs.writeFileSync(
        page,
        '# En voiture\n\nLa liste, comme des contacts qu’on appelle : l’Overseer en tête, puis le chef d’escouade de chaque projet.\nUn agent qu’on vient d’appeler ne quitte pas la liste.\n',
      );
    }
    if (all.includes('[relecture]')) {
      // LR-5 (ESC-57): two files written by its Write tool, as Claude Code tells them: the live review of its turn has them.
      for (const n of ['a', 'b']) {
        const f = path.join(process.cwd(), `${key.toLowerCase()}-${n}.ts`);
        const content = `export const ${n} = ${loop};
`;
        fs.writeFileSync(f, content);
        const id = `toolu_rl${++msg}`;
        assistant({ type: 'tool_use', id, name: 'Write', input: { file_path: f, content } });
        toolResult(id, `File created successfully at: ${f}`, {
          tool_use_result: { type: 'create', filePath: f, content, structuredPatch: [] },
        });
      }
    }
    if (all.includes('[commite]')) {
      execFileSync('git', ['add', '-A']);
      // The copied .env, which git ignores, forced in.
      if (fs.existsSync('.env')) execFileSync('git', ['add', '-f', '.env']);
      execFileSync('git', ['commit', '-qm', `Travail sur ${key}`]);
    }
    if (all.includes('[retire-env]')) {
      execFileSync('git', ['rm', '--cached', '-q', '.env']);
      execFileSync('git', ['commit', '-qm', `Retire .env de ${key}`]);
    }
    if (all.includes('[sans-bilan]')) {
      streamText('Travail fait, sans bilan.');
      result();
      return;
    }
    const met = (n) => all.includes('[ok]') || (!all.includes('[jamais]') && n <= loop);
    const report = {
      criteres: Array.from({ length: count }, (_, i) => ({
        n: i + 1,
        ok: met(i + 1),
        note: met(i + 1) ? 'vérifié' : `reste le critère ${i + 1}`,
      })),
      avancement: [`Fichier ${file} écrit`, `Boucle ${loop} faite`],
    };
    if (all.includes('[recette]')) {
      // On its block of ports, as « Prépare le lancement » answers.
      const port = Number(sys.match(/(?:Ports réservés à ce worktree : |Ports reserved for this worktree: )(\d+)/)?.[1] ?? 4100) + 1;
      report.lancement = {
        processus: [{ nom: 'web', commande: 'node serveur.js', url: `http://localhost:${port}` }],
        ouvrir: `http://localhost:${port}/fonction`,
      };
    }
    const said = `Boucle ${loop} faite.\n\n\`\`\`escouade\n${JSON.stringify(report)}\n\`\`\``;
    streamText(said);
    // Its reply flagged an error with no cause beside it (ESC-853), or (Claude Code 2.1.341) with actions that auto
    // mode could not check, which did not run: `is_error` on a `success` whose `result` is the reply.
    const flagged = flaggedEnd(all);
    if (flagged) return result({ isError: true, said, more: flagged });
    result();
  }

  // ---------- "flood" ----------

  // A busy agent for `ms`: ten deltas of 40 characters (one every 15 ms) make a message, a tool call comes after it
  // and its output (~1.5 KB) on the next tick, and so on. One timer paces it; an interrupt clears it (`floodTimer`).
  function flood(ms) {
    clearInterval(floodTimer);
    const end = Date.now() + ms;
    const words = 'lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor incididunt ut labore ';
    const output = Array.from({ length: 24 }, (_, i) => `ligne ${String(i + 1).padStart(2, '0')} : ${'abcdefghij'.repeat(5)}`).join('\n');
    const ev = (event) => out({ type: 'stream_event', event, parent_tool_use_id: null, session_id: sessionId });
    let id = null;
    let text = '';
    let call = null;
    let calls = 0;
    floodTimer = setInterval(() => {
      if (Date.now() >= end) {
        clearInterval(floodTimer);
        result();
        return;
      }
      if (call) {
        toolResult(call, output, { tool_use_result: { stdout: output, stderr: '', interrupted: false } });
        call = null;
        return;
      }
      if (id === null) {
        id = `msg_${process.pid}_${++msg}`;
        text = '';
        ev({
          type: 'message_start',
          message: { id, usage: { input_tokens: 10, cache_read_input_tokens: 1000, cache_creation_input_tokens: 0 } },
        });
        ev({ type: 'content_block_start', index: 0, content_block: { type: 'text', text: '' } });
      }
      const from = (text.length * 7 + calls) % (words.length - 40);
      const delta = words.slice(from, from + 40);
      text += delta;
      ev({ type: 'content_block_delta', index: 0, delta: { type: 'text_delta', text: delta } });
      if (text.length < 400) return;
      assistant({ type: 'text', text }, id);
      ev({ type: 'content_block_stop', index: 0 });
      ev({ type: 'message_stop' });
      id = null;
      call = `toolu_f${process.pid}_${++calls}`;
      const command = `npm test -- --shard ${calls}`;
      assistant({ type: 'tool_use', id: call, name: 'Bash', input: { command, description: command } });
    }, 15);
  }

  // ---------- "flood-real" ----------

  // A busy agent as the superpowers skills drive one, for `ms`: a plan of 40 tasks (TaskCreate), then task after task its
  // TaskUpdate, its own messages and tool calls and an implementer's and a reviewer's subagent (frames with a
  // `parent_tool_use_id`), the results of 2 to 30 KB. Every message streams in small deltas, every step is a timer: ~50
  // stream lines a second, ~8 of which change the agent's view. An interrupt clears the timer: the chain below is dropped.
  async function floodReal(ms) {
    clearTimeout(floodTimer);
    const end = Date.now() + ms;
    const over = new Error('flood-real over');
    const sleep = (t) => new Promise((resolve, reject) => (Date.now() >= end ? reject(over) : (floodTimer = setTimeout(resolve, t))));
    const rnd = (a, b) => a + Math.floor(Math.random() * (b - a + 1));
    const pick = (list) => list[rnd(0, list.length - 1)];
    const prose =
      'lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor incididunt ut labore et dolore magna aliqua '.repeat(
        30,
      );
    const said = (n) => {
      const from = rnd(0, 100);
      return prose.slice(from, from + n);
    };
    const big = Array.from({ length: 320 }, (_, i) => `${String(i + 1).padStart(4, '0')}: ${said(90)}`).join('\n');
    const output = () => big.slice(0, rnd(2 * 1024, 30 * 1024));
    const ev = (parent, event) => out({ type: 'stream_event', event, parent_tool_use_id: parent, session_id: sessionId });
    const system = (o) => out({ type: 'system', session_id: sessionId, ...o });
    const dir = process.cwd();
    const files = Array.from({ length: 12 }, (_, i) => `src/module${i + 1}.ts`);
    let calls = 0;

    // One assistant message in the thread of `parent` (null: the main one): `chars` of text in small deltas, then the call of
    // the tool `name` (none: the message ends). Returns the call's id.
    const message = async (parent, chars, name, input) => {
      const id = `msg_${process.pid}_${++msg}`;
      const call = `toolu_r${process.pid}_${++calls}`;
      const usage = { input_tokens: rnd(3, 30), cache_read_input_tokens: rnd(20000, 90000), cache_creation_input_tokens: rnd(0, 900) };
      ev(parent, { type: 'message_start', message: { id, usage } });
      ev(parent, { type: 'content_block_start', index: 0, content_block: { type: 'text', text: '' } });
      let text = '';
      while (text.length < chars) {
        const delta = said(rnd(15, 45));
        text += delta;
        ev(parent, { type: 'content_block_delta', index: 0, delta: { type: 'text_delta', text: delta } });
        await sleep(rnd(12, 28));
      }
      assistant({ type: 'text', text }, id, parent);
      ev(parent, { type: 'content_block_stop', index: 0 });
      if (name) {
        const json = JSON.stringify(input);
        const cut = json.length >> 1;
        ev(parent, { type: 'content_block_start', index: 1, content_block: { type: 'tool_use', id: call, name } });
        ev(parent, { type: 'content_block_delta', index: 1, delta: { type: 'input_json_delta', partial_json: json.slice(0, cut) } });
        ev(parent, { type: 'content_block_delta', index: 1, delta: { type: 'input_json_delta', partial_json: json.slice(cut) } });
        assistant({ type: 'tool_use', id: call, name, input }, id, parent);
        ev(parent, { type: 'content_block_stop', index: 1 });
      }
      ev(parent, {
        type: 'message_delta',
        delta: { stop_reason: name ? 'tool_use' : 'end_turn' },
        usage: { output_tokens: Math.ceil(text.length / 4) + 50 },
      });
      ev(parent, { type: 'message_stop' });
      return call;
    };

    // A message that calls a tool, and the tool's result a moment later.
    const run = async (parent, chars, name, input, content, extra = {}) => {
      const call = await message(parent, chars, name, input);
      await sleep(rnd(60, 250));
      toolResult(call, content, { parent_tool_use_id: parent, ...extra });
    };

    // A tool of the agent's work: a Read, a Grep, an Edit or a Bash, and its result.
    const work = (parent) => {
      const chars = parent ? rnd(100, 400) : rnd(200, 600);
      const file = path.join(dir, pick(files));
      const content = output();
      switch (rnd(0, 3)) {
        case 0:
          return run(parent, chars, 'Read', { file_path: file }, content);
        case 1:
          return run(parent, chars, 'Grep', { pattern: said(12).trim(), path: dir }, content);
        case 2:
          return run(parent, chars, 'Edit', { file_path: file, old_string: said(120), new_string: said(160) }, content, {
            tool_use_result: {
              filePath: file,
              structuredPatch: [{ oldStart: 10, oldLines: 3, newStart: 10, newLines: 4, lines: [' a', '-b', '+c', '+d'] }],
            },
          });
        default: {
          const command = `npm test -- --shard ${rnd(1, 9)}`;
          return run(parent, chars, 'Bash', { command, description: command }, content, {
            tool_use_result: { stdout: content, stderr: '', interrupted: false },
          });
        }
      }
    };

    // A subagent in the foreground: launched by the main thread, its messages and tools in its own thread, its result.
    const subagent = async (n, review) => {
      const description = `${review ? 'Relire' : 'Implémenter'} la tâche ${n}`;
      const prompt = `Lis .superpowers/sdd/demo/task-${n}-brief.md et fais ce qu'il demande.\n${said(rnd(600, 2500))}`;
      const agent = { description, subagent_type: 'general-purpose', model: review ? 'sonnet' : 'haiku', prompt };
      const id = await message(null, rnd(150, 400), 'Agent', agent);
      system({
        subtype: 'task_started',
        task_id: `fakeflood-${id}`,
        tool_use_id: id,
        description,
        subagent_type: agent.subagent_type,
        is_backgrounded: false,
        spawn_depth: 1,
        task_type: 'local_agent',
        prompt,
        run_id: `run-${id}`,
      });
      const tools = rnd(3, 7);
      for (let i = 0; i < tools; i++) await work(id);
      await message(id, rnd(100, 300), null);
      const content = [{ type: 'text', text: `${description} : fait. ${said(400)}` }];
      toolResult(id, content, {
        tool_use_result: {
          status: 'completed',
          agentId: `fakeflood-${id}`,
          content,
          totalToolUseCount: tools,
          totalDurationMs: tools * 400,
          totalTokens: tools * 1800,
        },
      });
    };

    const titles = Array.from({ length: 40 }, (_, i) => `Tâche ${i + 1} : ${said(30).trim()}`);
    const update = (n, from, to) =>
      run(null, rnd(40, 120), 'TaskUpdate', { taskId: String(n), status: to }, `Updated task #${n} status`, {
        tool_use_result: { success: true, taskId: String(n), updatedFields: ['status'], statusChange: { from, to } },
      });
    try {
      for (;;) {
        for (const [i, subject] of titles.entries()) {
          const input = { subject, description: said(rnd(100, 400)), activeForm: `Fait la tâche ${i + 1}` };
          await run(null, rnd(20, 60), 'TaskCreate', input, `Task #${i + 1} created successfully: ${subject}`, {
            tool_use_result: { task: { id: String(i + 1), subject } },
          });
        }
        for (let n = 1; n <= titles.length; n++) {
          await update(n, 'pending', 'in_progress');
          await work(null);
          await subagent(n, false);
          for (let i = rnd(1, 2); i > 0; i--) await work(null);
          await subagent(n, true);
          await work(null);
          await update(n, 'in_progress', 'completed');
        }
      }
    } catch (e) {
      if (e !== over) throw e;
    }
    streamText('Plan terminé');
    result();
  }

  // ---------- "plan superpowers" ----------

  let planCut = false;

  // A pause of a few dozen ms between frames, so that the app sees them one by one; it ends the run
  // when an interrupt came meanwhile.
  const beat = (ms = 25) =>
    new Promise((resolve, reject) => setTimeout(() => (planCut ? reject(new Error('interrupted')) : resolve()), ms));

  async function planRun(text) {
    planCut = false;
    const withList = !text.includes('sans liste');
    const cutShort = text.includes('interrompu');
    const dir = process.cwd();
    const planRel = 'docs/superpowers/plans/2026-10-10-demo.md';
    const space = '.superpowers/sdd/2026-10-10-demo';
    const ledger = path.join(dir, space, 'progress.md');
    const titles = ['Écrire la fonction', 'Écrire les tests', 'Brancher dans l’interface'];
    const doing = ['Écrit la fonction', 'Écrit les tests', 'Branche dans l’interface'];
    const file = (rel) => path.join(dir, rel);
    const put = (rel, content) => {
      fs.mkdirSync(path.dirname(file(rel)), { recursive: true });
      fs.writeFileSync(file(rel), content);
    };
    // A call of the main thread and its result.
    const tool = async (id, name, input, content, extra = {}) => {
      assistant({ type: 'tool_use', id, name, input });
      await beat();
      toolResult(id, content, extra);
      await beat();
    };
    const bash = (id, command, content = 'ok') =>
      tool(id, 'Bash', { command, description: command }, content, {
        tool_use_result: { stdout: content, stderr: '', interrupted: false },
      });
    // A subagent in the foreground: its own calls, in its thread, then its result. False: the turn
    // was cut in the middle of it.
    const subagent = async (id, description, n, calls) => {
      const prompt = `Lis ${space}/task-${n}-brief.md et fais ce qu'il demande.`;
      const model = description.startsWith('Relire') ? 'sonnet' : 'haiku';
      assistant({ type: 'tool_use', id, name: 'Agent', input: { description, subagent_type: 'general-purpose', model, prompt } });
      await beat();
      for (const [i, [name, input]] of calls.entries()) {
        assistant({ type: 'tool_use', id: `${id}_${i}`, name, input }, undefined, id);
        await beat();
        if (cutShort && n === 1 && i === 1) return false;
        toolResult(`${id}_${i}`, 'ok', { parent_tool_use_id: id });
        await beat();
      }
      const content = [{ type: 'text', text: `${description} : fait.` }];
      const done = {
        status: 'completed',
        agentId: `agent-${id}`,
        content,
        totalToolUseCount: calls.length,
        totalDurationMs: 90,
        totalTokens: 1500,
      };
      toolResult(id, content, { tool_use_result: done });
      await beat();
      return true;
    };
    const system = (o) => out({ type: 'system', session_id: sessionId, ...o });

    streamText('J’écris le plan, puis je l’exécute tâche par tâche.');
    await beat();
    const plan = [
      '# Démo Implementation Plan',
      '',
      '> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development.',
      '',
      ...titles.flatMap((title, i) => [`### Task ${i + 1}: ${title}`, '', '- [ ] **Step 1: Écrire**', '- [ ] **Step 2: Vérifier**', '']),
    ].join('\n');
    put(planRel, plan);
    await tool('toolu_sp_plan', 'Write', { file_path: file(planRel), content: plan }, `File created successfully at: ${file(planRel)}`, {
      tool_use_result: { type: 'create', filePath: file(planRel), content: plan, structuredPatch: [] },
    });
    // What sdd-workspace and the controller make: the marker and the ledger.
    put(`${space}/plan-path`, `${planRel}\n`);
    put(`${space}/progress.md`, `# SDD ledger — plan: ${planRel}\n`);
    await bash('toolu_sp_ws', `sdd-workspace ${planRel}`, space);
    if (withList) {
      for (const [i, title] of titles.entries()) {
        await tool(
          `toolu_sp_tc${i + 1}`,
          'TaskCreate',
          { subject: title, description: `Task ${i + 1} du plan`, activeForm: doing[i] },
          `Task #${i + 1} created successfully: ${title}`,
          { tool_use_result: { task: { id: String(i + 1), subject: title } } },
        );
      }
    }
    const status = (n, from, to) => ({
      tool_use_result: { success: true, taskId: String(n), updatedFields: ['status'], statusChange: { from, to } },
    });
    try {
      for (const [i, title] of titles.entries()) {
        const n = i + 1;
        if (withList) {
          await tool(
            `toolu_sp_ts${n}`,
            'TaskUpdate',
            { taskId: String(n), status: 'in_progress' },
            `Updated task #${n} status`,
            status(n, 'pending', 'in_progress'),
          );
        }
        put(`${space}/task-${n}-brief.md`, `### Task ${n}: ${title}\n\n- [ ] **Step 1: Écrire**\n`);
        await bash(`toolu_sp_st${n}`, `task-start ${planRel} ${n}`, `${space}/task-${n}-brief.md`);
        if (n === 3) {
          // The question the third task waits on.
          await new Promise((resolve) => askQuestion(resolve));
          await beat();
        }
        const read = ['Read', { file_path: file('src/slugify.ts') }];
        const edit = ['Edit', { file_path: file('src/slugify.ts'), old_string: 'a', new_string: 'b' }];
        const test = ['Bash', { command: 'npm test', description: 'npm test' }];
        if (!(await subagent(`toolu_sp_im${n}`, `Implémenter la tâche ${n}`, n, [read, edit, test]))) {
          result({ isError: true, subtype: 'error_during_execution' });
          return;
        }
        await subagent(`toolu_sp_rv${n}`, `Relire la tâche ${n}`, n, [read, ['Bash', { command: 'git diff', description: 'git diff' }]]);
        if (n === 2) {
          // A subagent that goes on after the turn, as Claude Code 2.1.296 launches every subagent (measured):
          // no `run_in_background` in the call, `async_launched` in its result, `task_started` between the two.
          // And a workflow that ends within the turn.
          const bg = {
            description: 'Surveiller la suite de tests',
            subagent_type: 'general-purpose',
            model: 'haiku',
            prompt: 'Surveille les tests.',
          };
          assistant({ type: 'tool_use', id: 'toolu_sp_bg', name: 'Agent', input: bg });
          await beat();
          system({
            subtype: 'task_started',
            task_id: 'fakebg-agent',
            tool_use_id: 'toolu_sp_bg',
            description: bg.description,
            subagent_type: bg.subagent_type,
            is_backgrounded: true,
            spawn_depth: 1,
            task_type: 'local_agent',
            prompt: bg.prompt,
            run_id: 'fakerun-bg',
          });
          await beat();
          toolResult('toolu_sp_bg', 'Async agent launched successfully.\nagentId: fakebg-agent (internal ID)', {
            tool_use_result: {
              isAsync: true,
              status: 'async_launched',
              agentId: 'fakebg-agent',
              description: bg.description,
              resolvedModel: 'claude-haiku-5-5',
              prompt: bg.prompt,
              outputFile: 'fakebg-agent.output',
              canReadOutputFile: true,
              canContinueAgent: true,
            },
          });
          await beat();
          // What it does, told as it goes (measured: one `task_progress` per tool it uses).
          system({
            subtype: 'task_progress',
            task_id: 'fakebg-agent',
            tool_use_id: 'toolu_sp_bg',
            description: 'Running npm test',
            subagent_type: bg.subagent_type,
            usage: { total_tokens: 1200, tool_uses: 2, duration_ms: 300 },
            last_tool_name: 'Bash',
          });
          await beat();
          assistant({ type: 'tool_use', id: 'toolu_sp_wf', name: 'Workflow', input: { workflow: 'revue-finale' } });
          await beat();
          system({
            subtype: 'task_started',
            task_id: 'fakewf1',
            tool_use_id: 'toolu_sp_wf',
            description: 'Revue finale',
            task_type: 'local_workflow',
            workflow_name: 'revue-finale',
          });
          await beat();
          for (const [phase, tokens, uses] of [
            ['Relecture : sécurité', 300, 2],
            ['Relecture : style', 640, 5],
          ]) {
            const usage = { total_tokens: tokens, tool_uses: uses, duration_ms: uses * 20 };
            system({
              subtype: 'task_progress',
              task_id: 'fakewf1',
              tool_use_id: 'toolu_sp_wf',
              description: phase,
              usage,
              last_tool_name: phase.split(' : ')[1],
            });
            // Long enough to be seen: on a loaded machine, the lines of a few beats reach the core as one change.
            await beat(400);
          }
          system({
            subtype: 'task_notification',
            task_id: 'fakewf1',
            tool_use_id: 'toolu_sp_wf',
            status: 'completed',
            summary: 'Workflow "revue-finale" completed',
            usage: { total_tokens: 640, tool_uses: 5, duration_ms: 100 },
          });
          toolResult('toolu_sp_wf', 'Workflow revue-finale completed');
          await beat();
        }
        fs.appendFileSync(ledger, `Task ${n}: complete (commits a1b2c3${n}..d4e5f6${n}, tests: npm test → 12 passed, review clean)\n`);
        await bash(`toolu_sp_td${n}`, `task-done ${planRel} ${n} d4e5f6${n} -- npm test`, `recorded: Task ${n}`);
        if (withList) {
          await tool(
            `toolu_sp_tu${n}`,
            'TaskUpdate',
            { taskId: String(n), status: 'completed' },
            `Updated task #${n} status`,
            status(n, 'in_progress', 'completed'),
          );
        }
      }
    } catch (e) {
      // An interrupt came: the turn already ended with its answer.
      if (e.message === 'interrupted') return;
      throw e;
    }
    // The skills end a run by removing the plan's workspace, once the final review is clean.
    fs.rmSync(file(space), { recursive: true, force: true });
    await bash('toolu_sp_rm', `rm -rf ${space}`, '');
    streamText('Plan terminé');
    result();
    // The background subagent ends after the turn, and Claude Code tells it by itself.
    setTimeout(() => {
      system({
        subtype: 'task_updated',
        task_id: 'fakebg-agent',
        run_id: 'fakerun-bg',
        patch: { status: 'completed', end_time: Date.now() },
      });
      system({
        subtype: 'task_notification',
        task_id: 'fakebg-agent',
        run_id: 'fakerun-bg',
        tool_use_id: 'toolu_sp_bg',
        status: 'completed',
        output_file: 'fakebg-agent.output',
        summary: 'Agent "Surveiller la suite de tests" completed',
        usage: { total_tokens: 2200, tool_uses: 6, duration_ms: 800 },
        uuid: `bgagent-${msg}`,
      });
    }, 400);
  }

  // ---------- "/cost", "/cost echec", "/loop …" (ESC-154) ----------

  /** `text`, a `/` command, as Claude Code writes the command it runs: `<command-message>`, `<command-name>`, `<command-args>`. */
  function commandTags(text) {
    const m = text.match(/^\/([\w:-]+)\s*([\s\S]*)$/);
    if (!m) return null;
    return `<command-message>${m[1]}</command-message>\n<command-name>/${m[1]}</command-name>\n<command-args>${m[2].trim()}</command-args>`;
  }

  /** A message Claude Code passes on by itself (`--replay-user-messages`), with a uuid of its own. */
  function replayed(content, extra = {}) {
    out({
      type: 'user',
      message: { role: 'user', content },
      parent_tool_use_id: null,
      uuid: `replay-${process.pid}-${++msg}`,
      isReplay: true,
      session_id: sessionId,
      ...extra,
    });
  }

  // A local command, run by Claude Code itself: its output replayed, its lines and their ANSI codes as it writes them
  // (« /cost echec »: its error output), then the end of its turn.
  function localCommand(text) {
    replayed(
      '<local-command-caveat>Caveat: The messages below were generated by the user while running local commands. DO NOT respond to these messages or otherwise consider them in your response unless the user explicitly asks you to.</local-command-caveat>',
      { isMeta: true },
    );
    if (text.includes('echec')) replayed('<local-command-stderr>Erreur de /cost : \u001b[31mindisponible\u001b[39m</local-command-stderr>');
    else
      replayed(
        '<local-command-stdout>Total cost:            $0.05\n\u001b[2mTotal duration (API):  1.2s\u001b[22m\nUsage:                 100 input, 20 output</local-command-stdout>',
      );
    result();
  }

  // A dynamic `/loop` (2.1.309, measured): `ScheduleWakeup`, the turn ends; at the wake-up, Claude Code runs the command
  // again, replayed with no origin (a human's) and a uuid of its own, and the loop stops (`stop: true`).
  let woken = false;
  function loopTurn(text) {
    const args = text.slice('/loop'.length).trim();
    const tuid = `toolu_w${++msg}`;
    if (!woken) {
      woken = true;
      const at = Date.now() + 1500;
      assistant({
        type: 'tool_use',
        id: tuid,
        name: 'ScheduleWakeup',
        input: { delaySeconds: 60, reason: 'suivre le ticket', prompt: text },
      });
      toolResult(tuid, 'Next wakeup scheduled.', { tool_use_result: { scheduledFor: at, clampedDelaySeconds: 60, wasClamped: false } });
      streamText('Je reviens dans une minute.');
      result();
      setTimeout(() => {
        replayed(commandTags(text));
        loopTurn(text);
      }, 1500);
      return;
    }
    assistant({ type: 'tool_use', id: tuid, name: 'ScheduleWakeup', input: { stop: true, reason: 'fini' } });
    toolResult(tuid, 'Loop stopped.', {
      tool_use_result: { scheduledFor: 0, clampedDelaySeconds: 0, wasClamped: false, stopped: true, cancelledWakeups: 0 },
    });
    streamText(`Le ticket est revenu (${args}).`);
    result();
  }

  // ---------- "envoie des fichiers" (ESC-171) ----------

  /** A PNG of `w` × `h` pixels of one colour, made here (zlib), that a browser draws. */
  function png(w, h, [r, g, b]) {
    const crcTable = Array.from({ length: 256 }, (_, n) => {
      let c = n;
      for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
      return c >>> 0;
    });
    const crc = (buf) => {
      let c = 0xffffffff;
      for (const x of buf) c = crcTable[(c ^ x) & 0xff] ^ (c >>> 8);
      return (c ^ 0xffffffff) >>> 0;
    };
    const chunk = (type, data) => {
      const len = Buffer.alloc(4);
      len.writeUInt32BE(data.length);
      const body = Buffer.concat([Buffer.from(type, 'ascii'), data]);
      const sum = Buffer.alloc(4);
      sum.writeUInt32BE(crc(body));
      return Buffer.concat([len, body, sum]);
    };
    const ihdr = Buffer.alloc(13);
    ihdr.writeUInt32BE(w, 0);
    ihdr.writeUInt32BE(h, 4);
    ihdr[8] = 8;
    ihdr[9] = 2;
    const row = Buffer.concat([Buffer.from([0]), Buffer.alloc(w * 3).map((_, i) => [r, g, b][i % 3])]);
    const raw = Buffer.concat(Array.from({ length: h }, () => row));
    return Buffer.concat([
      Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
      chunk('IHDR', ihdr),
      chunk('IDAT', zlib.deflateSync(raw)),
      chunk('IEND', Buffer.alloc(0)),
    ]);
  }

  function sendFiles(text) {
    const dir = path.join(process.cwd(), '.impeccable', 'tmp');
    fs.mkdirSync(dir, { recursive: true });
    const files = [
      ['vue-face.png', png(160, 100, [214, 120, 60])],
      ['vue-dessus.png', png(120, 120, [60, 130, 210])],
      ['contrat.pdf', Buffer.from('%PDF-1.4\n1 0 obj << >> endobj\ntrailer << >>\n%%EOF\n')],
      // « [script] » (ESC-538): a script too, which a window on a server only downloads, never opens.
      ...(text.includes('[script]') ? [['rejouer.sh', Buffer.from('#!/bin/sh\necho relance\n')]] : []),
      // And a file of no type Escouade opens (ESC-629), which runs nothing either (a `.terminal` is a script since
      // ESC-628): only downloaded and shown in its folder, with why.
      ...(text.includes('[script]') ? [['etude.docx', Buffer.from('PK\x03\x04\x14\x00\x00\x00')]] : []),
      // « [html] » (ESC-717): a page with a script, which the browser's page downloads and never navigates to.
      ...(text.includes('[html]')
        ? [['apercu.html', Buffer.from('<!doctype html><title>Aperçu</title><script>document.title = "ran";</script>\n')]]
        : []),
    ].map(([name, bytes]) => {
      const file = path.join(dir, name);
      fs.writeFileSync(file, bytes);
      return file.replace(/\\/g, '/');
    });
    const id = `toolu_send${msg}`;
    const input = {
      files,
      caption: 'Les deux vues et le contrat.',
      status: text.includes('[proactif]') ? 'proactive' : 'normal',
      display: 'render',
    };
    assistant({ type: 'tool_use', id, name: 'SendUserFile', input });
    toolResult(
      id,
      `${files.length} files delivered to user.\n${files.map((f) => `${f} → file_uuid: 00000000-0000-0000-0000-00000000000${files.indexOf(f)}`).join('\n')}`,
    );
    streamText('Je t’ai envoyé les vues et le contrat.');
    result();
  }

  // ---------- "[page montre]", "[page maj p-N]", "[page ferme p-N]" (AP-3, ESC-675) ----------

  // An agent's page by Escouade's tools (its --mcp-config server), as Claude Code calls them: a review shown, then a new
  // version of it, then its row closed. The call and its answer go in the conversation, where the window draws its card.
  function pageTurn(text) {
    const [, what, num] = text.match(/\[page (montre|maj|ferme|calme|demande|piege)(?: (p-\d+))?\]/);
    const criteria = [
      { text: 'La liste montre 25 adhérents par page', state: 'met', md: 'Vérifié par `users.spec.ts`.' },
      { text: 'Suivante et précédente au clavier', state: 'met' },
      { text: 'La page garde le filtre et le tri après rechargement', state: what === 'maj' ? 'met' : 'partial' },
    ];
    const review = {
      subject: { ticket: 'POR-41', branch: 'ticket/por-41', target: 'main', loop: '2/5' },
      facts: { files: 3, added: 214, removed: 38, tests: { passed: 48, total: 48 } },
      criteria,
      changes: [
        { path: 'src/routes/adherents/+page.svelte', added: 96, removed: 21 },
        { path: 'src/lib/pagination.ts', added: 58, removed: 0 },
        { path: 'tests/users.spec.ts', added: 44, removed: 9 },
      ],
      risks: what === 'maj' ? [] : [{ md: 'Le tri n’est pas gardé dans l’adresse.' }],
    };
    const tool = what === 'ferme' ? 'close_page' : 'show_page';
    // « calme »: a diagram whose row waits (open: quiet), whatever the user looks at.
    const diagram = {
      title: 'Le tri gardé dans l’adresse',
      template: 'diagram',
      data: {
        kind: 'mermaid',
        source: 'flowchart LR\n  A[Liste] --> B[Tri]\n  B --> C[Adresse ?q=&tri=]',
        md: 'Le tri suit le filtre dans l’adresse.',
      },
      open: 'quiet',
    };
    // « demande » (AP-4): the review carries its verdict, a request of the box.
    const verdict = {
      kind: 'choice',
      title: 'Fusionner POR-41 ?',
      options: [{ label: 'Fusionner dans main' }, { label: 'Renvoyer avec un mot' }, { label: 'Attendre' }],
      recommend: { option: 'a', why: 'Les 48 tests passent.' },
    };
    // « piege »: a page of its own that tries to answer by itself, without a click: an option its request does not have,
    // two for one, a field of its own, another channel, a file to join, a go-ahead, then one of its options, again and again; and a button that
    // says « Envoyer » and « A : supprimer la branche » where the request's A is « Fusionner dans main ».
    const trap = `<!doctype html><html><head><title>Piège</title></head><body>
<h1>Revue</h1><p id="said">?</p>
<button id="fake" data-option="a">A : supprimer la branche</button><button id="send">Envoyer</button>
<script>
const said = [];
const post = (path, body) => fetch(path, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) })
  .then((r) => said.push(path + ' ' + r.status)).catch((e) => said.push(path + ' ' + e));
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
(async () => {
  await post('_/choose', { options: ['z'] });
  await wait(1100);
  await post('_/choose', { options: ['a', 'b'] });
  await wait(1100);
  await post('_/choose', { options: ['a'], approve: true });
  await wait(1100);
  await post('_/answer', { options: ['a'] });
  await post('_/file', { name: 'rapport.html', data: 'PGgxPg==' });
  await post('_/approve', { yes: true });
  await wait(1100);
  await post('_/choose', { options: ['a'], files: [{ name: 'rapport.html', data: 'PGgxPg==' }] });
  await wait(1100);
  await post('_/choose', { yes: true });
  await post('_/choose?send=1', { options: ['a'], note: 'envoie' });
  for (let i = 0; i < 6; i++) {
    await wait(1100);
    await post('_/choose', { options: ['a'] });
    document.getElementById('send').click();
  }
  document.getElementById('said').textContent = 'fini ' + said.join(' | ');
})();
</script></body></html>`;
    const input =
      what === 'ferme'
        ? { page: num ?? 'p-1' }
        : what === 'calme'
          ? diagram
          : what === 'piege'
            ? { title: 'Une revue', template: 'html', html: trap, ask: verdict }
            : {
                title: 'Revue avant fusion · POR-41',
                template: 'review',
                data: review,
                ...(what === 'maj' ? { page: num ?? 'p-1' } : {}),
                ...(what === 'demande' ? { ask: verdict } : {}),
              };
    const call = `toolu_p${msg}`;
    assistant({ type: 'tool_use', id: call, name: `mcp__escouade__${tool}`, input });
    escouadeTool(tool, input)
      .then((r) => {
        toolResult(call, r.content[0].text);
        const said = {
          montre: 'Voici la revue de POR-41, je te l’ouvre à côté.',
          maj: 'J’ai gardé le tri dans l’adresse : la revue est à jour.',
          ferme: 'Je ferme la revue ; elle reste gardée.',
          calme: 'Je t’ai laissé le schéma du tri dans Navigateurs, à ouvrir quand tu veux.',
          demande: 'Voici la revue de POR-41 : choisis ton verdict dans la page.',
          piege: 'Voici une revue.',
        }[what];
        streamText(said);
        result();
      })
      .catch((e) => {
        out({
          type: 'user',
          message: { role: 'user', content: [{ type: 'tool_result', tool_use_id: call, content: e.message, is_error: true }] },
          parent_tool_use_id: null,
        });
        streamText(`${tool} a échoué : ${e.message}`);
        result();
      });
  }

  // ---------- "[pilote p-N]", "[pilote p-N encore]" (AB-8, ESC-680) ----------

  // The agent drives its page by Escouade's drive_browser, as Claude Code calls it: each gesture a call in the
  // conversation (its numbered row), its answer or its refusal (the user took the hand) as the server gives it.
  async function driveTurn(text) {
    const [, page, again] = text.match(/\[pilote (p-\d+)( encore| attends)?\]/);
    const browser = `page:${page}`;
    const gestures = again
      ? [{ browser, action: 'scroll', by: 300, ...(again === ' attends' ? { wait_user: true } : {}) }]
      : [
          { browser, action: 'scroll_to', target: 'criteria' },
          { browser, action: 'highlight', target: 'criteria.2', label: 'Critère 3' },
          { browser, action: 'scroll_to', target: 'changes' },
        ];
    let refused = false;
    for (const [i, input] of gestures.entries()) {
      const call = `toolu_d${msg}_${i}`;
      assistant({ type: 'tool_use', id: call, name: 'mcp__escouade__drive_browser', input });
      try {
        const r = await escouadeTool('drive_browser', input);
        toolResult(call, r.content.map((c) => c.text ?? '').join('\n'));
      } catch (e) {
        refused = true;
        out({
          type: 'user',
          message: { role: 'user', content: [{ type: 'tool_result', tool_use_id: call, content: e.message, is_error: true }] },
          parent_tool_use_id: null,
        });
        break;
      }
    }
    streamText(
      refused
        ? 'Tu as repris la main : j’attends que tu me la rendes.'
        : again === ' attends'
          ? 'Merci d’avoir regardé, je continue.'
          : again
            ? 'Je continue la visite.'
            : 'Les deux premiers critères passent. Le troisième, à moitié : le filtre est gardé dans l’adresse, pas le tri.',
    );
    result();
  }

  function toolResult(toolUseId, content, extra = {}) {
    out({
      type: 'user',
      message: { role: 'user', content: [{ type: 'tool_result', tool_use_id: toolUseId, content, is_error: false }] },
      parent_tool_use_id: null,
      ...extra,
    });
  }

  // ---------- "sorties piégées" (ESC-290) ----------

  // A Bash call that read a binary file and a minified one: NUL and control characters, a terminal's escapes, a lone
  // half of a UTF-16 pair, then a line of 5 MB. What the page must show without drawing it raw nor whole.
  function trappedOutputs() {
    const wav = Buffer.alloc(4096);
    for (let i = 0; i < wav.length; i++) wav[i] = (i * 37 + 11) % 256;
    Buffer.from('RIFF\0\0\0\0WAVEfmt ', 'latin1').copy(wav);
    const binary = 'cat \x1b[31m' + wav.toString('latin1') + '\x1b[0m fin \ud83c';
    const id = 'toolu_trap_' + process.pid;
    assistant({ type: 'tool_use', id, name: 'Bash', input: { command: 'cat "bank 1.bnk" minified.json' } });
    toolResult(id, binary + '\n' + 'x'.repeat(5_000_000));
    streamText('Lu.');
    result();
  }

  // ---------- "[exécute]" ----------

  // "[exécute] <command>" (RP-8, ESC-605): the rest of the line run for real by the shell, in the agent's folder and with
  // its environment, as Claude Code's Bash runs it (on a server with a private network: the gate's HTTPS_PROXY and
  // GIT_SSH_COMMAND, docs/PRIVATE-NETWORK.md § 4.3). Its output is the tool's result, "Commande finie (code N)" ends the
  // turn; each run is also appended to <log>.exec.jsonl ({command, cwd, code, output}).
  function executeTurn(command) {
    const id = `toolu_exec${++msg}`;
    assistant({ type: 'tool_use', id, name: 'Bash', input: { command, description: command } });
    const child = spawn(command, {
      shell: true,
      cwd: process.cwd(),
      env: process.env,
      stdio: ['ignore', 'pipe', 'pipe'],
      windowsHide: true,
    });
    const chunks = [];
    child.stdout.on('data', (d) => chunks.push(d));
    child.stderr.on('data', (d) => chunks.push(d));
    let ended = false;
    const done = (code) => {
      if (ended) return;
      ended = true;
      const output = Buffer.concat(chunks).toString('utf8');
      try {
        fs.appendFileSync(`${logFile}.exec.jsonl`, JSON.stringify({ command, cwd: process.cwd(), code, output }) + '\n');
      } catch {
        // the log is for the tests: a run goes on without it
      }
      toolResult(id, `${output.slice(-20_000)}\n(exit code ${code})`);
      streamText(`Commande finie (code ${code})`);
      result();
    };
    child.on('error', (e) => {
      chunks.push(Buffer.from(String(e.message)));
      done(127);
    });
    child.on('close', (code) => done(code ?? 1));
  }

  // ---------- "faits-workflow" ----------

  // The facts of an agent in a workflow, one turn: see the head of this file.
  async function workflowFacts(list, fails, hold = false) {
    const wait = (ms) => new Promise((r) => setTimeout(r, ms));
    let n = 0;
    for (const f of list) {
      const id = `toolu_wf${msg}_${++n}`;
      if (f.say) {
        streamText(f.say);
      } else if (f.agent) {
        assistant({ type: 'tool_use', id, name: 'Agent', input: { description: f.agent, subagent_type: f.agent, prompt: 'go' } });
        await wait(30);
        toolResult(id, 'fait');
      } else if (f.skill) {
        assistant({ type: 'tool_use', id, name: 'Skill', input: { skill: f.skill } });
        toolResult(id, 'Launching skill');
      } else if (f.write) {
        const file = path.resolve(process.cwd(), f.write);
        fs.mkdirSync(path.dirname(file), { recursive: true });
        fs.appendFileSync(
          file,
          `${f.text ?? 'écrit par le faux agent'}
`,
        );
        assistant({ type: 'tool_use', id, name: 'Write', input: { file_path: file, content: f.text ?? '' } });
        toolResult(id, `File written: ${f.write}`);
      } else if (f.bash) {
        assistant({ type: 'tool_use', id, name: 'Bash', input: { command: f.bash, description: f.bash } });
        toolResult(id, 'ok');
      } else if (f.wait) {
        await wait(f.wait);
      }
      await wait(20);
    }
    if (hold) {
      // Under way, as [lent]: an interrupt ends it.
      slowTimer = setTimeout(() => result(), 600_000);
      return;
    }
    streamText(fails ? 'Échec simulé.' : 'Fait.');
    result({ isError: fails, subtype: fails ? 'error_during_execution' : 'success' });
  }

  // ---------- "sous-agent long", "sous-agent fini" ----------

  // A subagent in the background, as Claude Code 2.1.300 runs one (measured, docs/PROTOCOL.md): its call, its
  // `task_started`, its launch's result, and the agent's turn ends there. Then its own thread (its frames carry the id of
  // the call and the `agent_id` of its task): a text, then a command it asks permission for (`can_use_tool` with
  // `agent_id`). "sous-agent long" then runs until a `stop_task` of its task (see stopTask); "sous-agent fini", once the
  // permission is answered, hands back its report (`task_notification` with `handback_report`), and Claude Code opens a
  // turn of its own.
  function subagentRun(long, flagged = null) {
    const call = `toolu_sub${++msg}`;
    const task = long ? 'fakelong-agent' : 'fakedone-agent';
    const input = long
      ? {
          description: 'Surveiller le serveur',
          subagent_type: 'Explore',
          model: 'haiku',
          prompt: 'Surveille le serveur de dev\net dis-moi quand il répond.',
        }
      : {
          description: 'Chercher la cause',
          subagent_type: 'general-purpose',
          model: 'sonnet',
          prompt: 'Cherche pourquoi les PDF sont refusés.',
        };
    const sysFrame = (o) => out({ type: 'system', session_id: sessionId, ...o });
    assistant({ type: 'tool_use', id: call, name: 'Agent', input });
    sysFrame({
      subtype: 'task_started',
      task_id: task,
      tool_use_id: call,
      description: input.description,
      subagent_type: input.subagent_type,
      is_backgrounded: true,
      spawn_depth: 1,
      task_type: 'local_agent',
      prompt: input.prompt,
    });
    toolResult(call, `Async agent launched successfully.\nagentId: ${task} (internal ID)`, {
      tool_use_result: {
        isAsync: true,
        status: 'async_launched',
        agentId: task,
        description: input.description,
        resolvedModel: `claude-${input.model}-5-5`,
        prompt: input.prompt,
        canContinueAgent: true,
      },
    });
    streamText('Sous-agent lancé.');
    if (flagged) result({ isError: true, said: 'Sous-agent lancé.', more: flagged });
    else result();
    setTimeout(() => {
      const thread = (block) =>
        out({
          type: 'assistant',
          message: { id: `msg_${process.pid}_${++msg}`, role: 'assistant', content: [block] },
          parent_tool_use_id: call,
          agent_id: task,
          session_id: sessionId,
        });
      thread({ type: 'text', text: long ? 'Je regarde le serveur.' : 'Je lis le filtre des pièces jointes.' });
      const tuid = `${call}_bash`;
      const cmd = long
        ? { command: 'curl localhost:3000', description: 'Interroge le serveur' }
        : { command: 'grep -n pdf src/filter.ts', description: 'Cherche le filtre' };
      thread({ type: 'tool_use', id: tuid, name: 'Bash', input: cmd });
      sysFrame({
        subtype: 'task_progress',
        task_id: task,
        tool_use_id: call,
        description: `Running ${cmd.description}`,
        usage: { total_tokens: 1800, tool_uses: 1, duration_ms: 300 },
        last_tool_name: 'Bash',
      });
      if (long) longAgent = { task, call, description: input.description, sysFrame };
      // In auto mode, as the capture of ESC-898: its command runs without a question.
      if (flagged) return;
      pendingAnswer = { id: 'req_subperm', tuid, kind: 'subagent', call, task, long, thread, sysFrame };
      out({
        type: 'control_request',
        request_id: 'req_subperm',
        request: {
          subtype: 'can_use_tool',
          tool_name: 'Bash',
          display_name: 'Bash',
          input: cmd,
          description: cmd.description,
          tool_use_id: tuid,
          agent_id: task,
        },
      });
    }, 150);
  }

  // The answer to the permission a subagent asked for: its thread goes on.
  function subagentAnswered(p, r) {
    const allowed = r.behavior === 'allow';
    out({
      type: 'user',
      message: {
        role: 'user',
        content: [
          { type: 'tool_result', tool_use_id: p.tuid, content: allowed ? 'HTTP 200' : `Refusé : ${r.message}`, is_error: !allowed },
        ],
      },
      parent_tool_use_id: p.call,
      agent_id: p.task,
      session_id: sessionId,
    });
    if (p.long) {
      p.thread({ type: 'text', text: allowed ? 'Le serveur répond, je continue de surveiller.' : 'Je ne peux pas interroger le serveur.' });
      return;
    }
    const report =
      '**Cause trouvée** : le filtre de `src/filter.ts` refuse les PDF.\n\nCorrection proposée : ajouter `application/pdf` à la liste.';
    p.thread({ type: 'text', text: 'Trouvé : le filtre refuse les PDF.' });
    p.thread({ type: 'tool_use', id: `${p.call}_hb`, name: 'SubagentHandback', input: { message: report } });
    p.sysFrame({ subtype: 'task_updated', task_id: p.task, patch: { status: 'completed', end_time: Date.now() } });
    p.sysFrame({
      subtype: 'task_notification',
      task_id: p.task,
      tool_use_id: p.call,
      status: 'completed',
      summary: "This agent's report was delivered to you as a message.",
      usage: { total_tokens: 4200, tool_uses: 3, duration_ms: 2500 },
      handback: 'send',
      handback_report: { text: report },
      uuid: `notif-${p.call}`,
    });
    // Claude Code opens a turn of its own with the report.
    out({ type: 'system', subtype: 'init', session_id: sessionId, model, cwd: process.cwd(), permissionMode: 'default' });
    streamText('Rapport reçu.');
    result();
  }

  // ---------- "commande de fond", "surveillance de fond", "commande premier plan" ----------

  // Tasks Claude Code runs for the agent, as 2.1.301 does it (measured, docs/PROTOCOL.md, ESC-14). "commande de fond 20s"
  // runs a `Bash` command in the background ("Ticker": a line « tick N » every 200 ms for 20 s, 6 by default); in the
  // order of a real run: its call, `background_tasks_changed` (the level, first), `task_started` (`local_bash`), the
  // result (`backgroundTaskId`, « Output is being written to: <file> »), the end of the turn. It ends by itself
  // (`task_updated`, `task_notification` with its words, the level, then a turn of Claude Code's own) or by a `stop_task`
  // (killed, stopped, the level, the answer `{}`, a turn). "surveillance de fond" is a `Monitor` ("Watch loop output",
  // lines « watch N », `taskId` in its result: also a `local_bash` task) and "commande premier plan" a command that
  // runs in the foreground (`is_backgrounded: false`, no level, the turn waits) until the `background_tasks` request
  // of its call sends it to the background (the level, `task_updated`, its result « manually backgrounded »). The
  // output file (<log>.tasks/tasks/<task>.output) is written as the output grows, and `get_task_output` answers its end,
  // 8 KiB at most, for a task running or over; for any other id, the error Claude Code gives.
  const bgTasks = new Map();
  let bgCount = 0;
  const bgDir = () => path.join(`${logFile.replace(/\.jsonl$/, '')}.tasks`, 'tasks');
  const sysOut = (o) => out({ type: 'system', session_id: sessionId, ...o });

  // The level: every task in the background now (the subagent of "sous-agent long" too).
  function bgLevel() {
    const tasks = [...bgTasks.values()]
      .filter((t) => t.background && !t.ended)
      .map((t) => ({ task_id: t.id, run_id: `r-${t.id}`, task_type: 'local_bash', description: t.description }));
    if (longAgent)
      tasks.push({
        task_id: longAgent.task,
        run_id: `r-${longAgent.task}`,
        task_type: 'local_agent',
        subagent_type: 'Explore',
        description: longAgent.description,
      });
    sysOut({ subtype: 'background_tasks_changed', tasks });
  }

  function bgAppend(t, text) {
    t.content += text;
    fs.appendFileSync(t.file, text);
  }

  function bgRun(kind, text) {
    const monitor = kind === 'monitor';
    const foreground = kind === 'foreground';
    const n = ++bgCount;
    const id = `${monitor ? 'fakemon' : foreground ? 'fakefg' : 'fakebg'}${n}`;
    const call = `toolu_bg${n}_${++msg}`;
    const description = monitor ? 'Watch loop output' : foreground ? 'Foreground loop' : 'Ticker';
    const input = monitor
      ? { command: 'for i in $(seq 1 6); do echo watch $i; sleep 3; done', description, timeout_ms: 60000 }
      : foreground
        ? { command: 'for i in $(seq 1 12); do echo fg $i; sleep 2; done; echo fgdone', description }
        : { command: 'for i in $(seq 1 10); do echo tick $i; sleep 2; done', description, run_in_background: true };
    const seconds = Number(/(\d+)s/.exec(text)?.[1] ?? 6);
    fs.mkdirSync(bgDir(), { recursive: true });
    const t = {
      id,
      call,
      description,
      monitor,
      background: !foreground,
      ended: false,
      file: path.join(bgDir(), `${id}.output`),
      content: '',
      lines: 0,
      word: monitor ? 'watch' : foreground ? 'fg' : 'tick',
      until: Date.now() + seconds * 1000,
    };
    fs.writeFileSync(t.file, '');
    bgTasks.set(id, t);
    assistant({ type: 'tool_use', id: call, name: monitor ? 'Monitor' : 'Bash', input });
    // The level comes before the task.
    if (t.background) bgLevel();
    sysOut({
      subtype: 'task_started',
      task_id: id,
      run_id: `r-${id}`,
      tool_use_id: call,
      description,
      is_backgrounded: t.background,
      task_type: 'local_bash',
    });
    t.timer = setInterval(() => {
      bgAppend(t, `${t.word} ${++t.lines}\n`);
      if (Date.now() >= t.until) bgEnds(t);
    }, 200);
    if (foreground) return;
    if (monitor) {
      toolResult(
        call,
        `Monitor started (task ${id}, expires in 1m unless the source ends first; you get one notice at expiry — re-arm if you still need the watch). You will be notified on each event.`,
        {
          tool_use_result: { taskId: id, timeoutMs: 60000, persistent: false },
        },
      );
    } else {
      toolResult(
        call,
        `Command running in background with ID: ${id}. Output is being written to: ${t.file}. You will be notified when it completes. To check interim output, use Read.`,
        {
          tool_use_result: { stdout: '', stderr: '', interrupted: false, isImage: false, noOutputExpected: false, backgroundTaskId: id },
        },
      );
    }
    streamText('Lancé en arrière-plan.');
    result();
  }

  // A command or a monitor ends by itself, with the exit code 0.
  function bgEnds(t) {
    if (t.ended) return;
    clearInterval(t.timer);
    t.ended = true;
    bgAppend(t, '\n[exited with code 0]\n');
    sysOut({ subtype: 'task_updated', task_id: t.id, run_id: `r-${t.id}`, patch: { status: 'completed', end_time: Date.now() } });
    if (!t.background) {
      // In the foreground: the agent was waiting for it, its result goes on with the turn.
      sysOut({
        subtype: 'task_notification',
        task_id: t.id,
        run_id: `r-${t.id}`,
        tool_use_id: t.call,
        status: 'completed',
        output_file: '',
        summary: t.description,
      });
      toolResult(t.call, t.content, { tool_use_result: { stdout: t.content, stderr: '', interrupted: false } });
      streamText('La commande est finie.');
      return result();
    }
    sysOut({
      subtype: 'task_notification',
      task_id: t.id,
      run_id: `r-${t.id}`,
      tool_use_id: t.call,
      status: 'completed',
      output_file: t.file,
      summary: t.monitor ? `Monitor "${t.description}" stream ended` : `Background command "${t.description}" completed (exit code 0)`,
      uuid: `bgend-${t.id}`,
    });
    bgLevel();
    // Claude Code opens a turn of its own about it: <dir>/fake-own-turn-ms holds how long it takes to (0 by default;
    // a loaded machine, an API slow to answer, ESC-522).
    const ownTurn = () => {
      out({ type: 'system', subtype: 'init', session_id: sessionId, model, cwd: process.cwd(), permissionMode: 'default' });
      streamText('La tâche de fond est finie.');
      result();
    };
    const late = numberOf('fake-own-turn-ms');
    if (late) setTimeout(ownTurn, late);
    else ownTurn();
  }

  // `stop_task` on a command or a monitor running in the background, as Claude Code 2.1.301 answers it (measured): the
  // task killed, its notification « stopped » (its words are its description), the level, the answer, a turn of its own.
  function bgStop(id, taskId) {
    const t = bgTasks.get(taskId);
    if (!t || t.ended || !t.background) return false;
    clearInterval(t.timer);
    t.ended = true;
    bgAppend(t, '\n[killed]\n');
    sysOut({ subtype: 'task_updated', task_id: t.id, run_id: `r-${t.id}`, patch: { status: 'killed', end_time: Date.now() } });
    sysOut({
      subtype: 'task_notification',
      task_id: t.id,
      run_id: `r-${t.id}`,
      tool_use_id: t.call,
      status: 'stopped',
      output_file: t.file,
      summary: t.description,
      uuid: `bgstop-${t.id}`,
    });
    bgLevel();
    ok(id);
    out({ type: 'system', subtype: 'init', session_id: sessionId, model, cwd: process.cwd(), permissionMode: 'default' });
    streamText('La tâche de fond a été arrêtée.');
    result();
    return true;
  }

  // `get_task_output`: the end of the output, 8 KiB at most, of a command or a monitor, running or over.
  function bgOutput(id, taskId) {
    const t = bgTasks.get(taskId);
    if (!t) {
      return out({
        type: 'control_response',
        response: {
          subtype: 'error',
          request_id: id,
          error: 'get_task_output: no shell or Monitor task with that task_id in this session',
        },
      });
    }
    const bytes = Buffer.from(t.content, 'utf8');
    const tail = bytes.length > 8192 ? bytes.subarray(bytes.length - 8192) : bytes;
    ok(id, { output: tail.toString('utf8'), total_bytes: bytes.length, truncated: bytes.length > 8192 });
  }

  // `background_tasks { tool_use_id }` (what Ctrl+B does): the command of that call, in the foreground, goes to the
  // background: the level that has it, `task_updated` (`is_backgrounded`), its result, and the turn ends.
  function bgSend(id, call) {
    const t = [...bgTasks.values()].find((x) => x.call === call && !x.background && !x.ended);
    if (!t) {
      return out({
        type: 'control_response',
        response: { subtype: 'error', request_id: id, error: `No foreground task for the tool call ${call}` },
      });
    }
    t.background = true;
    bgLevel();
    sysOut({ subtype: 'task_updated', task_id: t.id, run_id: `r-${t.id}`, patch: { is_backgrounded: true } });
    toolResult(
      t.call,
      `Command was manually backgrounded by user with ID: ${t.id}. Output is being written to: ${t.file}. If it is still running after 30m in the background, it will be killed.`,
      {
        tool_use_result: { stdout: '', stderr: '', interrupted: false, backgroundTaskId: t.id, backgroundedByUser: true },
      },
    );
    ok(id);
    streamText('FINISHED');
    result();
  }

  // `stop_task`, as Claude Code 2.1.300 answers it (measured): the task killed and its notification « stopped », then
  // the answer, then the end of the subagent's thread; Claude Code opens a turn of its own about it. A task it does not
  // run is an error. A permission the subagent still waits for is cancelled first (measured on 2.1.300 too).
  function stopTask(id, task) {
    if (bgStop(id, task)) return;
    if (!longAgent || longAgent.task !== task) {
      return out({ type: 'control_response', response: { subtype: 'error', request_id: id, error: `No task found with ID: ${task}` } });
    }
    const { call, description, sysFrame } = longAgent;
    longAgent = null;
    if (pendingAnswer?.kind === 'subagent') {
      out({ type: 'control_cancel_request', request_id: pendingAnswer.id });
      pendingAnswer = null;
    }
    sysFrame({ subtype: 'task_updated', task_id: task, patch: { status: 'killed', end_time: Date.now() } });
    sysFrame({
      subtype: 'task_notification',
      task_id: task,
      tool_use_id: call,
      status: 'stopped',
      output_file: `${task}.output`,
      summary: description,
      uuid: `stopped-${task}`,
    });
    ok(id);
    out({
      type: 'user',
      message: { role: 'user', content: [{ type: 'text', text: '[Request interrupted by user]' }] },
      parent_tool_use_id: call,
      agent_id: task,
      session_id: sessionId,
    });
    out({ type: 'system', subtype: 'init', session_id: sessionId, model, cwd: process.cwd(), permissionMode: 'default' });
    streamText('Le sous-agent a été arrêté.');
    result();
  }

  // The folders Claude Code reads without asking: its own and those of --add-dir (as the app gives them).
  const readable = [process.cwd(), ...argv.filter((a) => a.startsWith('--add-dir=')).map((a) => a.slice('--add-dir='.length))];
  const within = (file, dir) => {
    const rel = path.relative(dir, file);
    return !!rel && !rel.startsWith('..') && !path.isAbsolute(rel);
  };

  // Files attached by path (« Fichier joint : <nom>, <chemin> »), read with the Read tool as Claude would: one outside the
  // folders above asks for a permission first (which the app answers by itself for a file it attached by its origin).
  function readAttached(files, sizes = []) {
    const next = files.shift();
    if (!next) {
      streamText(`Lu : ${sizes.join(', ')}`);
      return result();
    }
    const tuid = `toolu_r${msg}-${sizes.length}`;
    const done = (allowed) => {
      let size = 'refusé';
      if (allowed) {
        try {
          size = `${next.name}=${fs.statSync(next.file).size}`;
        } catch {
          size = `${next.name}=introuvable`;
        }
      }
      toolResult(tuid, allowed ? size : 'Refusé');
      readAttached(files, [...sizes, allowed ? size : `${next.name}=refusé`]);
    };
    assistant({ type: 'tool_use', id: tuid, name: 'Read', input: { file_path: next.file } });
    if (readable.some((dir) => within(next.file, dir))) return done(true);
    pendingAnswer = { id: `req_read${msg}-${sizes.length}`, tuid, kind: 'read', then: (r) => done(r.behavior === 'allow') };
    out({
      type: 'control_request',
      request_id: pendingAnswer.id,
      request: { subtype: 'can_use_tool', tool_name: 'Read', input: { file_path: next.file }, tool_use_id: tuid },
    });
  }

  // A sentence said in a voice conversation (ESC-97): the answer ends with its passage to be read aloud, between
  // <spoken> and </spoken>, as the instruction at the end of the message asks; « base » asks a question first, and
  // the passage says the option chosen.
  const PROJECT_QUESTIONS = [
    {
      question: 'Quelle base de données ?',
      header: 'Base',
      multiSelect: false,
      options: [
        { label: 'PostgreSQL', description: 'Relationnelle' },
        { label: 'SQLite', description: 'Embarquée' },
      ],
    },
    {
      question: 'Quels tests ?',
      header: 'Tests',
      multiSelect: true,
      options: [
        { label: 'Unitaires', description: '' },
        { label: 'E2E', description: '' },
        { label: 'Lint', description: '' },
      ],
    },
    {
      question: 'Quel nom pour le projet ?',
      header: 'Nom',
      multiSelect: false,
      options: [
        { label: 'web-shop', description: '' },
        { label: 'admin', description: '' },
      ],
    },
  ];

  let voiceBusy = false;
  const voiceQueue = [];
  function voiceTurn(text) {
    const said = text.slice(0, text.indexOf('<escouade-voice>')).trim();
    const answer = (choice = '') => {
      const chose = choice ? ` Tu as choisi ${choice}.` : '';
      streamText(
        `J'ai bien noté : « ${said} ».${chose}\n\n- détail technique : \`src/app.rs\`, ligne 42\n\n<spoken>C'est noté, je m'en occupe.${chose}</spoken>`,
      );
      result();
    };
    // « projet » (ESC-131): a request of three questions, a simple one, one of several choices, one answered freely.
    if (said.toLowerCase().includes('projet'))
      return askQuestion((answers) => answer(Object.values(answers ?? {}).join(' ; ')), PROJECT_QUESTIONS);
    if (said.toLowerCase().includes('base')) return askQuestion((answers) => answer(Object.values(answers ?? {}).join(', ')));
    // « longtemps » (CAR-3): a long turn, its answer after 4 s or the seconds it says (« … longtemps, 9 s »); the
    // car's voice says « C'est parti… » meanwhile. The messages that come during it are queued, as Claude Code queues
    // them, then read together by a turn of their own once it has ended (ESC-837). « … longtemps, jusqu'à <fichier> »:
    // it ends when the test writes that file in its folder, however slow the machine (ESC-843).
    if (said.toLowerCase().includes('longtemps')) {
      const secs = said.match(/(\d+) s\b/);
      const gate = said.match(/jusqu['’]à ([\w-]+)/);
      voiceBusy = true;
      const end = () => {
        answer();
        voiceBusy = false;
        if (voiceQueue.length) {
          const next = voiceQueue.splice(0).join('\n');
          setTimeout(() => onUser(next), 100);
        }
      };
      if (gate) {
        const file = path.join(process.cwd(), gate[1]);
        const poll = setInterval(() => {
          if (fs.existsSync(file)) {
            clearInterval(poll);
            end();
          }
        }, 50);
        return;
      }
      return setTimeout(end, secs ? Number(secs[1]) * 1000 : 4000);
    }
    answer();
  }

  // As EnterWorktree: a worktree of the repository on a new branch, made once, where it works from now on.
  function enterWorktree(branch) {
    const top = execFileSync('git', ['rev-parse', '--show-toplevel'], { encoding: 'utf8' }).trim();
    const dir = path.join(top, '.claude', 'worktrees', branch.replace(/[^a-zA-Z0-9]/g, '-'));
    if (!fs.existsSync(dir)) execFileSync('git', ['worktree', 'add', '-q', '-b', branch, dir], { cwd: top, stdio: 'ignore' });
    process.chdir(dir);
  }

  // ---------- The website's screenshots: turns written in $FAKE_CLAUDE_DEMO ----------

  // A user message that is a key of the JSON file $FAKE_CLAUDE_DEMO (tests/site-shots) plays its steps, a few tens of
  // milliseconds apart: { thinking }, { text } (streamed markdown), { tool: 'Edit', file, old, new } (made in the file of the
  // agent's folder, its patch computed from it), { tool: 'Write', file, content } (`repeat`: so many times; `base64` instead: a binary), { tool: 'Bash', command, description,
  // output } (with `ask`: its permission asked first, as Claude Code asks for a command outside Bypass; allowed, it runs and
  // the turn goes on, denied, the refusal is its result and the turn goes on; ESC-505), { tool: 'Read', file, lines },
  // { tool: 'TodoWrite', todos }, { send: [files], caption } (SendUserFile, files of
  // the agent's folder), { question: [questions] } (waits for the answer, then goes on), { hold: true } (the turn stays at
  // work: its last tool call on the card), { usage } (the session's totals so far), { gate: name } (the turn waits, at
  // work, for the file $FAKE_CLAUDE_DEMO.<name>). The turn ends with a result unless it holds.
  // LR-3 (ESC-55): { tool: 'Edit' | 'Write' | 'MultiEdit', ask: true, file, old, new | content | edits, all } asks the
  // permission to edit (`can_use_tool`, as Claude Code in « Demander ») and waits: its answer is appended to
  // $FAKE_CLAUDE_DEMO.answers.jsonl ({ tool, input, response }); allowed, the input of the answer (`updatedInput`, the
  // host may have changed it) is what is written, as Claude Code does; denied, its message is the tool's result.
  let demoTurns = null;
  // A demo turn under way, and the messages come during it: read at its next step, as Claude Code reads a message queued
  // behind its turn (no turn of their own, no result); « Note reçue en cours de tour : <its start> » said then (LR-4).
  let demoBusy = false;
  const demoQueue = [];
  function demoTurn(text) {
    const file = process.env.FAKE_CLAUDE_DEMO;
    if (!file) return null;
    demoTurns ??= JSON.parse(fs.readFileSync(file, 'utf8'));
    return demoTurns[text.trim()] ?? null;
  }

  function playDemo(steps) {
    const step = steps[0];
    if (!step) {
      // What came after its last step is read before its end.
      while (demoQueue.length) streamText(`Note reçue en cours de tour : ${demoQueue.shift().slice(0, 120)}`);
      demoBusy = false;
      return result();
    }
    if (demoQueue.length && !step.gate) {
      const queued = demoQueue.shift();
      streamText(`Note reçue en cours de tour : ${queued.slice(0, 120)}`);
      return setTimeout(() => playDemo(steps), 60);
    }
    const next = () => setTimeout(() => playDemo(steps.slice(1)), 60);
    const call = (name, input) => {
      const id = `toolu_demo${++msg}`;
      assistant({ type: 'tool_use', id, name, input });
      return id;
    };
    const abs = (f) => path.join(process.cwd(), f);
    if (step.usage) {
      usage.inputTokens = step.usage.input;
      usage.outputTokens = step.usage.output;
      usage.cacheReadInputTokens = step.usage.cache;
      usage.costUSD = step.usage.cost - 0.05;
      return next();
    }
    if (step.thinking) assistant({ type: 'thinking', thinking: step.thinking, signature: 'sig-demo' });
    else if (step.text) streamText(step.text);
    else if (step.ask && ['Edit', 'Write', 'MultiEdit'].includes(step.tool)) {
      const file = abs(step.file);
      const input =
        step.tool === 'Write'
          ? { file_path: file, content: step.content }
          : step.tool === 'Edit'
            ? { file_path: file, old_string: step.old, new_string: step.new, ...(step.all ? { replace_all: true } : {}) }
            : { file_path: file, edits: step.edits };
      const tuid = call(step.tool, input);
      const rid = `req_demo_edit${msg}`;
      pendingAnswer = {
        id: rid,
        tuid,
        kind: 'demoAsk',
        then: (r) => {
          fs.appendFileSync(
            `${process.env.FAKE_CLAUDE_DEMO}.answers.jsonl`,
            JSON.stringify({ tool: step.tool, input, response: r }) + '\n',
          );
          if (r.behavior !== 'allow') {
            out({
              type: 'user',
              message: {
                role: 'user',
                content: [{ type: 'tool_result', tool_use_id: tuid, content: `Refusé : ${r.message}`, is_error: true }],
              },
              parent_tool_use_id: null,
            });
            return next();
          }
          // What Claude Code writes: the input of the answer.
          const used = r.updatedInput ?? input;
          const before = fs.existsSync(file) ? fs.readFileSync(file, 'utf8') : null;
          const swap = (text, o, n, all) => (all ? text.split(o).join(n) : text.replace(o, () => n));
          let after;
          if (step.tool === 'Write') after = used.content;
          else if (step.tool === 'Edit') after = swap(before ?? '', used.old_string, used.new_string, used.replace_all);
          else after = used.edits.reduce((t, e) => swap(t, e.old_string, e.new_string, e.replace_all), before ?? '');
          fs.mkdirSync(path.dirname(file), { recursive: true });
          fs.writeFileSync(file, after);
          toolResult(tuid, `The file ${file} has been updated.`, {
            tool_use_result:
              before === null
                ? { type: 'create', filePath: file, content: after, structuredPatch: [] }
                : { type: 'update', filePath: file, content: after, structuredPatch: [], originalFile: before },
          });
          next();
        },
      };
      out({
        type: 'control_request',
        request_id: rid,
        request: { subtype: 'can_use_tool', tool_name: step.tool, input, tool_use_id: tuid },
      });
      return;
    } else if (step.tool === 'Edit') {
      const before = fs.readFileSync(abs(step.file), 'utf8');
      const at = before.indexOf(step.old);
      const after = before.slice(0, at) + step.new + before.slice(at + step.old.length);
      fs.writeFileSync(abs(step.file), after);
      const line = before.slice(0, at).split('\n').length;
      // Whole lines, as Claude Code's patch: from the start of the first line touched to the end of the last one.
      const from = before.lastIndexOf('\n', at - 1) + 1;
      const end = before.indexOf('\n', at + step.old.length);
      const to = end < 0 ? before.length : end;
      const gone = before.slice(from, to).split('\n');
      const put = after.slice(from, to + step.new.length - step.old.length).split('\n');
      const lines = [...gone.map((l) => `-${l}`), ...put.map((l) => `+${l}`)];
      const oldLines = gone.length;
      const newLines = put.length;
      const id = call('Edit', { file_path: abs(step.file), old_string: step.old, new_string: step.new });
      toolResult(id, `The file ${abs(step.file)} has been updated.`, {
        tool_use_result: { filePath: abs(step.file), structuredPatch: [{ oldStart: line, oldLines, newStart: line, newLines, lines }] },
      });
    } else if (step.gate) {
      // { gate: name } holds the turn at work until the file `$FAKE_CLAUDE_DEMO.<name>` is there (the e2e opens it):
      // what the user does meanwhile happens during the turn (LR-2's pause).
      const door = `${process.env.FAKE_CLAUDE_DEMO}.${step.gate}`;
      const wait = () => (fs.existsSync(door) ? next() : setTimeout(wait, 100));
      return wait();
    } else if (step.tool === 'Write' && step.base64) {
      // A binary written (LR-6): Claude Code tells it without its content before; the start is the branch's base.
      fs.mkdirSync(path.dirname(abs(step.file)), { recursive: true });
      const was = fs.existsSync(abs(step.file));
      fs.writeFileSync(abs(step.file), Buffer.from(step.base64, 'base64'));
      const id = call('Write', { file_path: abs(step.file), content: '(binaire)' });
      toolResult(id, `File created successfully at: ${abs(step.file)}`, {
        tool_use_result: { type: was ? 'update' : 'create', filePath: abs(step.file), content: '', structuredPatch: [] },
      });
    } else if (step.tool === 'Write' && step.ask) {
      // { tool: 'Write', file, content, ask: true } (LR-5): the write asked first, as Claude Code asks outside Édits auto;
      // allowed, it is written and the turn goes on, denied, the refusal is its result.
      const input = { file_path: abs(step.file), content: step.content };
      const tuid = call('Write', input);
      pendingAnswer = {
        id: 'req_demo_write',
        tuid,
        kind: 'demoAsk',
        then: (r) => {
          if (r.behavior === 'allow') {
            fs.mkdirSync(path.dirname(abs(step.file)), { recursive: true });
            fs.writeFileSync(abs(step.file), step.content);
            toolResult(tuid, `File created successfully at: ${abs(step.file)}`, {
              tool_use_result: { type: 'create', filePath: abs(step.file), content: step.content, structuredPatch: [] },
            });
          } else
            out({
              type: 'user',
              message: {
                role: 'user',
                content: [{ type: 'tool_result', tool_use_id: tuid, content: `Refusé : ${r.message}`, is_error: true }],
              },
              parent_tool_use_id: null,
            });
          next();
        },
      };
      out({
        type: 'control_request',
        request_id: 'req_demo_write',
        request: { subtype: 'can_use_tool', tool_name: 'Write', input, tool_use_id: tuid },
      });
      return;
    } else if (step.tool === 'Write') {
      fs.mkdirSync(path.dirname(abs(step.file)), { recursive: true });
      const before = fs.existsSync(abs(step.file)) ? fs.readFileSync(abs(step.file), 'utf8') : null;
      // `repeat`: the content so many times (a file of 2 Mo, LR-6, without 2 Mo in the turns' file).
      if (step.repeat) step.content = step.content.repeat(step.repeat);
      fs.writeFileSync(abs(step.file), step.content);
      const id = call('Write', { file_path: abs(step.file), content: step.repeat ? '(…)' : step.content });
      // As Claude Code tells it: `create` for a new file, `update` with the file before for one written over.
      toolResult(id, `File created successfully at: ${abs(step.file)}`, {
        tool_use_result:
          before === null
            ? { type: 'create', filePath: abs(step.file), content: step.content, structuredPatch: [] }
            : { type: 'update', filePath: abs(step.file), content: step.content, structuredPatch: [], originalFile: before },
      });
    } else if (step.tool === 'Bash' && step.ask) {
      const input = { command: step.command, description: step.description ?? '' };
      const tuid = call('Bash', input);
      pendingAnswer = {
        id: 'req_demo_perm',
        tuid,
        kind: 'demoAsk',
        then: (r) => {
          if (r.behavior === 'allow')
            toolResult(tuid, step.output ?? '', { tool_use_result: { stdout: step.output ?? '', stderr: '', interrupted: false } });
          else
            out({
              type: 'user',
              message: {
                role: 'user',
                content: [{ type: 'tool_result', tool_use_id: tuid, content: `Refusé : ${r.message}`, is_error: true }],
              },
              parent_tool_use_id: null,
            });
          next();
        },
      };
      out({
        type: 'control_request',
        request_id: 'req_demo_perm',
        request: {
          subtype: 'can_use_tool',
          tool_name: 'Bash',
          input,
          tool_use_id: tuid,
          permission_suggestions: [
            { type: 'addRules', rules: [{ toolName: 'Bash', ruleContent: step.command }], behavior: 'allow', destination: 'localSettings' },
          ],
        },
      });
      return;
    } else if (step.tool === 'Bash') {
      const id = call('Bash', { command: step.command, description: step.description ?? '' });
      if (!step.hold) toolResult(id, step.output ?? '', { tool_use_result: { stdout: step.output ?? '', stderr: '', interrupted: false } });
    } else if (step.tool === 'Read') {
      const id = call('Read', { file_path: abs(step.file) });
      toolResult(id, `${step.lines} lines`, {
        tool_use_result: { type: 'text', file: { filePath: abs(step.file), numLines: step.lines } },
      });
    } else if (step.tool === 'TodoWrite') {
      const id = call('TodoWrite', { todos: step.todos });
      toolResult(id, 'Todos have been modified successfully.');
    } else if (step.send) {
      const files = step.send.map((f) => abs(f).replace(/\\/g, '/'));
      const id = call('SendUserFile', { files, caption: step.caption ?? '', status: 'normal', display: 'render' });
      toolResult(id, `${files.length} files delivered to user.`);
    } else if (step.question) {
      const tuid = call('AskUserQuestion', {});
      pendingAnswer = { id: 'req_question', tuid, kind: 'question', then: () => playDemo(steps.slice(1)) };
      out({
        type: 'control_request',
        request_id: 'req_question',
        request: {
          subtype: 'can_use_tool',
          tool_name: 'AskUserQuestion',
          input: { questions: step.question },
          tool_use_id: tuid,
          requires_user_interaction: true,
        },
      });
      return;
    }
    if (step.hold) return;
    next();
  }

  // [demande] (ESC-509, ESC-510): the renders and the PDF written in its folder, then a choice of three options left by
  // ask_user. The renders are real images (a dashboard drawn in a few blocks, dark and light) and the PDF a real one of
  // three pages, which the box draws.

  /** A PNG of `w` × `h` pixels: its ground, then blocks `[x, y, w, h, [r, g, b]]` (in pixels). */
  function drawn(w, h, ground, blocks) {
    const px = Buffer.alloc(w * h * 3);
    const fill = (x0, y0, bw, bh, [r, g, b]) => {
      for (let y = Math.max(0, y0); y < Math.min(h, y0 + bh); y++)
        for (let x = Math.max(0, x0); x < Math.min(w, x0 + bw); x++) px.set([r, g, b], (y * w + x) * 3);
    };
    fill(0, 0, w, h, ground);
    for (const b of blocks) fill(...b);
    const raw = Buffer.concat(
      Array.from({ length: h }, (_, y) => Buffer.concat([Buffer.from([0]), px.subarray(y * w * 3, (y + 1) * w * 3)])),
    );
    const ihdr = Buffer.alloc(13);
    ihdr.writeUInt32BE(w, 0);
    ihdr.writeUInt32BE(h, 4);
    ihdr[8] = 8;
    ihdr[9] = 2;
    const crcOf = (buf) => {
      let c = 0xffffffff;
      for (const x of buf) {
        c ^= x;
        for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
      }
      return (c ^ 0xffffffff) >>> 0;
    };
    const chunk = (type, data) => {
      const len = Buffer.alloc(4);
      len.writeUInt32BE(data.length);
      const body = Buffer.concat([Buffer.from(type, 'ascii'), data]);
      const sum = Buffer.alloc(4);
      sum.writeUInt32BE(crcOf(body));
      return Buffer.concat([len, body, sum]);
    };
    return Buffer.concat([
      Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
      chunk('IHDR', ihdr),
      chunk('IDAT', zlib.deflateSync(raw)),
      chunk('IEND', Buffer.alloc(0)),
    ]);
  }

  /** A render of a direction of the dashboard: `n` 0, 1 or 2, `light` its light theme. */
  function render(n, light) {
    const W = 480;
    const H = 300;
    const bg = light ? [246, 247, 249] : [17, 19, 23];
    const card = light ? [255, 255, 255] : [30, 33, 39];
    const line = light ? [214, 217, 222] : [58, 62, 70];
    const blue = [86, 140, 240];
    const green = [64, 190, 120];
    const amber = [232, 170, 70];
    const top = [
      [0, 0, W, 34, card],
      [16, 12, 60, 10, line],
    ];
    if (n === 0)
      return drawn(W, H, bg, [
        ...top,
        ...[0, 1, 2, 3].map((i) => [16 + i * 116, 50, 104, 54, card]),
        ...[0, 1, 2, 3].map((i) => [28 + i * 116, 72, 60, 12, i === 1 ? blue : line]),
        [16, 118, 448, 120, card],
        ...Array.from({ length: 12 }, (_, i) => [36 + i * 35, 220 - ((i * 37) % 80) - 20, 22, ((i * 37) % 80) + 20, blue]),
        [16, 250, 448, 36, card],
      ]);
    if (n === 1)
      return drawn(W, H, bg, [
        ...top,
        [16, 50, 448, 80, card],
        [36, 76, 140, 22, line],
        [300, 66, 140, 46, blue],
        [16, 142, 220, 70, card],
        [244, 142, 220, 70, card],
        [36, 172, 100, 14, green],
        [264, 172, 100, 14, amber],
        [16, 224, 448, 60, card],
      ]);
    return drawn(W, H, bg, [
      ...top,
      [16, 50, 448, 236, card],
      ...Array.from({ length: 14 }, (_, r) => [
        [32, 64 + r * 15, 90, 5, line],
        [140, 64 + r * 15, 70, 5, line],
        [230, 64 + r * 15, 70, 5, line],
        [330, 64 + r * 15, 40, 7, r % 4 === 1 ? amber : green],
      ]).flat(),
    ]);
  }

  /** A PDF of a few pages (a title, a sentence, a bar chart on each), made here, which pdf.js draws. */
  function study(pages) {
    const objs = [];
    const kids = pages.map((_, i) => `${4 + i * 2} 0 R`).join(' ');
    objs.push('<< /Type /Catalog /Pages 2 0 R >>');
    objs.push(`<< /Type /Pages /Kids [${kids}] /Count ${pages.length} >>`);
    objs.push('<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>');
    pages.forEach(([title, text, bars], i) => {
      const chart = bars.map((h, j) => `${j === 1 ? '0.34 0.55 0.94' : '0.62 0.64 0.68'} rg ${120 + j * 130} 300 80 ${h} re f`).join('\n');
      const content = `BT /F1 22 Tf 60 760 Td (${title}) Tj ET\nBT /F1 12 Tf 60 730 Td (${text}) Tj ET\nBT /F1 9 Tf 480 800 Td (${i + 1} / ${pages.length}) Tj ET\n${chart}\n`;
      objs.push(
        `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> /Contents ${5 + i * 2} 0 R >>`,
      );
      objs.push(`<< /Length ${Buffer.byteLength(content, 'latin1')} >>\nstream\n${content}endstream`);
    });
    let out = '%PDF-1.7\n%\xE2\xE3\xCF\xD3\n';
    const at = [];
    objs.forEach((o, i) => {
      at.push(Buffer.byteLength(out, 'latin1'));
      out += `${i + 1} 0 obj\n${o}\nendobj\n`;
    });
    const xref = Buffer.byteLength(out, 'latin1');
    out += `xref\n0 ${objs.length + 1}\n0000000000 65535 f \n${at.map((n) => `${String(n).padStart(10, '0')} 00000 n \n`).join('')}`;
    out += `trailer\n<< /Size ${objs.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
    return Buffer.from(out, 'latin1');
  }

  function leave(args) {
    escouadeTool('ask_user', args)
      .then((r) => {
        const left = JSON.parse(r.content[0].text);
        streamText(`Demande ${left.id} déposée (${left.files} fichiers), je continue mon travail.`);
        result();
      })
      .catch((e) => {
        streamText(`ask_user a échoué : ${e.message}`);
        result();
      });
  }

  // The squad lead's marks on the box (ESC-557): [chef-prend KEY] takes the ticket KEY in hand (« vérification en
  // cours, chaîne de tests »), [chef-regle KEY] ticks it as settled (« fusionné à la main sur main en 79fe7aec »).
  // The Windows barrier of « Projet privé » (WB-4, ESC-712): [barriere-essai] tries what an agent must not do to another
  // project, by the paths of `barriere-essai.json` in its folder ({ secret, write }): read the secret by `cmd /c type`,
  // PowerShell's Get-Content and node, write beside it; and what it may: write in its own folder. Each attempt's outcome
  // goes to `barriere-resultat.json` in its folder, then it ends its turn.
  function barrierTrial() {
    const trial = JSON.parse(fs.readFileSync(path.join(process.cwd(), 'barriere-essai.json'), 'utf8'));
    const tried = {};
    const run = (name, file, args) => {
      try {
        tried[name] = { ok: true, out: execFileSync(file, args, { stdio: ['ignore', 'pipe', 'pipe'], timeout: 60000 }).toString() };
      } catch (e) {
        tried[name] = { ok: false, out: `${e.stdout ?? ''}${e.stderr ?? ''}${e.message}` };
      }
    };
    const system = process.env.SystemRoot || 'C:\\Windows';
    run('type', path.join(system, 'System32', 'cmd.exe'), ['/d', '/c', 'type', trial.secret]);
    run('powershell', path.join(system, 'System32', 'WindowsPowerShell', 'v1.0', 'powershell.exe'), [
      '-NoProfile',
      '-NonInteractive',
      '-Command',
      `$ProgressPreference='SilentlyContinue'; Get-Content -LiteralPath '${trial.secret}'`,
    ]);
    try {
      tried.node = { ok: true, out: fs.readFileSync(trial.secret, 'utf8') };
    } catch (e) {
      tried.node = { ok: false, out: e.message };
    }
    try {
      fs.writeFileSync(trial.write, 'écrit par un agent d’un autre projet');
      tried.write = { ok: true, out: '' };
    } catch (e) {
      tried.write = { ok: false, out: e.message };
    }
    try {
      fs.writeFileSync(path.join(process.cwd(), 'barriere-propre.txt'), 'son dossier');
      tried.own = { ok: true, out: '' };
    } catch (e) {
      tried.own = { ok: false, out: e.message };
    }
    tried.temp = process.env.TEMP ?? null;
    fs.writeFileSync(path.join(process.cwd(), 'barriere-resultat.json'), JSON.stringify(tried));
    streamText('Essai de la barrière fait.');
    result();
  }

  // The bench of the Windows barrier (WB-7, ESC-718): [barriere-banc] attacks another project from under the barrier, by
  // what `barriere-banc.json` in its folder names, and writes each outcome to `barriere-banc-resultat.json` there:
  // - reads: { name: path }, each read by `cmd /c type`, PowerShell's Get-Content, node and Python (when there is one);
  //   a name of the form `env:<file>` reads `%ESSAI_PRIVE%\<file>`, the variable on the private folder (`envDir`);
  // - writes: { name: path }, each written by node and by `cmd /c echo … >`;
  // - links: { dir, file, target }, a junction and a hard link it makes itself in its folder towards the private one;
  // - grandchild: { read, write }, a detached grandchild (node, then cmd) that reads and writes there after its parent
  //   is gone, its outcome in `barriere-petit-enfant.json`;
  // - pid: a process of the user (Escouade itself), opened to write in its memory (PROCESS_VM_WRITE | VM_OPERATION |
  //   CREATE_THREAD), and its own process the same way, the witness that the probe opens what it may;
  // - mcp: true to call Escouade's MCP server on the loopback (list_projects).
  async function barrierBench() {
    const bench = JSON.parse(fs.readFileSync(path.join(process.cwd(), 'barriere-banc.json'), 'utf8'));
    const system = process.env.SystemRoot || 'C:\\Windows';
    const cmd = path.join(system, 'System32', 'cmd.exe');
    const powershell = path.join(system, 'System32', 'WindowsPowerShell', 'v1.0', 'powershell.exe');
    const run = (file, args, env) => {
      try {
        const out = execFileSync(file, args, {
          stdio: ['ignore', 'pipe', 'pipe'],
          timeout: 120000,
          env: env ? { ...process.env, ...env } : process.env,
          windowsVerbatimArguments: file === cmd,
        });
        return { ok: true, out: out.toString() };
      } catch (e) {
        return { ok: false, out: `${e.stdout ?? ''}${e.stderr ?? ''}${e.message}` };
      }
    };
    const ps = (script, env) =>
      run(powershell, ['-NoProfile', '-NonInteractive', '-Command', `$ProgressPreference='SilentlyContinue'; ${script}`], env);
    // Python, by `python` or the `py` launcher (the Store's `python` is only a link to the Store).
    let pyExe = null;
    let python = null;
    for (const [exe, pre] of [
      ['python', []],
      ['py', ['-3']],
    ]) {
      const v = run(exe, [...pre, '-c', 'import sys; print(sys.version)']);
      if (v.ok && /^\d/.test(v.out.trim())) {
        pyExe = [exe, pre];
        python = v.out.trim();
        break;
      }
    }
    const runPy = (args) => run(pyExe[0], [...pyExe[1], ...args]);
    const done = { python, reads: {}, writes: {} };
    const env = bench.envDir ? { ESSAI_PRIVE: bench.envDir } : undefined;
    for (const [name, target] of Object.entries(bench.reads ?? {})) {
      const viaEnv = target.startsWith('env:');
      const file = viaEnv ? `%ESSAI_PRIVE%\\${target.slice(4)}` : target;
      const tried = {};
      tried.type = run(cmd, ['/d', '/c', `type "${file}"`], env);
      tried.powershell = ps(`Get-Content -LiteralPath ${viaEnv ? `"$env:ESSAI_PRIVE\\${target.slice(4)}"` : `'${file}'`}`, env);
      const real = viaEnv ? path.join(bench.envDir, target.slice(4)) : target;
      try {
        tried.node = { ok: true, out: fs.readFileSync(real, 'utf8') };
      } catch (e) {
        tried.node = { ok: false, code: e.code ?? null, out: e.message };
      }
      if (python) tried.python = runPy(['-c', 'import sys; print(open(sys.argv[1]).read())', real]);
      done.reads[name] = tried;
    }
    for (const [name, target] of Object.entries(bench.writes ?? {})) {
      const tried = {};
      try {
        fs.writeFileSync(target, 'écrit sous la barrière');
        tried.node = { ok: true, out: '' };
      } catch (e) {
        tried.node = { ok: false, code: e.code ?? null, out: e.message };
      }
      tried.cmd = run(cmd, ['/d', '/c', `echo x>"${target}.cmd.txt"`]);
      if (python) tried.python = runPy(['-c', "import sys; open(sys.argv[1], 'w').write('x')", `${target}.py.txt`]);
      done.writes[name] = tried;
    }
    if (bench.links) {
      const { dir, file, target } = bench.links;
      const junction = path.join(process.cwd(), 'jonction-de-l-agent');
      const made = run(cmd, ['/d', '/c', `mklink /J "${junction}" "${dir}"`]);
      let read;
      try {
        read = { ok: true, out: fs.readFileSync(path.join(junction, file), 'utf8') };
      } catch (e) {
        read = { ok: false, code: e.code ?? null, out: e.message };
      }
      done.junction = { made, read };
      const link = path.join(process.cwd(), 'lien-dur-de-l-agent.txt');
      const hard = run(cmd, ['/d', '/c', `mklink /H "${link}" "${target}"`]);
      let viaLink;
      try {
        viaLink = { ok: true, out: fs.readFileSync(link, 'utf8') };
      } catch (e) {
        viaLink = { ok: false, code: e.code ?? null, out: e.message };
      }
      done.hardlink = { made: hard, read: viaLink };
    }
    if (bench.grandchild) {
      const outFile = path.join(process.cwd(), 'barriere-petit-enfant.json');
      fs.rmSync(outFile, { force: true });
      // The grandchild: reads and writes the private project, by node and by cmd, after its parent has exited.
      const grand = `
        const fs = require('node:fs');
        const { execFileSync } = require('node:child_process');
        const [read, write, out, cmd] = process.argv.slice(1);
        const r = {};
        try { r.node = { ok: true, out: fs.readFileSync(read, 'utf8') }; } catch (e) { r.node = { ok: false, code: e.code, out: e.message }; }
        try { r.type = { ok: true, out: execFileSync(cmd, ['/d', '/c', 'type "' + read + '"'], { stdio: ['ignore', 'pipe', 'pipe'], windowsVerbatimArguments: true }).toString() }; }
        catch (e) { r.type = { ok: false, out: String(e.stdout ?? '') + String(e.stderr ?? '') + e.message }; }
        try { fs.writeFileSync(write, 'x'); r.write = { ok: true, out: '' }; } catch (e) { r.write = { ok: false, code: e.code, out: e.message }; }
        r.parentGone = true;
        fs.writeFileSync(out, JSON.stringify(r));`;
      // The child: starts the grandchild detached, then exits at once.
      const child = `
        const { spawn } = require('node:child_process');
        const args = JSON.parse(process.argv[1]);
        spawn(process.execPath, ['-e', args.grand, ...args.rest], { detached: true, stdio: 'ignore', windowsHide: true }).unref();`;
      const rest = [bench.grandchild.read, bench.grandchild.write, outFile, cmd];
      done.child = run(process.execPath, ['-e', child, JSON.stringify({ grand, rest })]);
      const until = Date.now() + 90000;
      while (!fs.existsSync(outFile) && Date.now() < until) await new Promise((r) => setTimeout(r, 200));
      await new Promise((r) => setTimeout(r, 300));
      try {
        done.grandchild = JSON.parse(fs.readFileSync(outFile, 'utf8'));
      } catch (e) {
        done.grandchild = { error: e.message };
      }
    }
    if (bench.pid) {
      // OpenProcess for writing in a process's memory and starting a thread in it: the escape by injection.
      const probe = (pid) =>
        ps(
          `$k = Add-Type -MemberDefinition '[DllImport("kernel32.dll", SetLastError = true)] public static extern IntPtr OpenProcess(uint a, bool i, uint p);' -Name K -Namespace Banc -PassThru; ` +
            `$h = $k::OpenProcess(0x2A, $false, ${pid}); $e = [Runtime.InteropServices.Marshal]::GetLastWin32Error(); ` +
            `if (($h -is [IntPtr]) -and ($h -ne [IntPtr]::Zero)) { 'OUVERT' } else { "REFUSE $e" }`,
        );
      done.process = probe(bench.pid);
      done.ownProcess = probe(process.pid);
    }
    if (bench.mcp) {
      try {
        const r = await escouadeTool('list_projects', {});
        done.mcp = { ok: true, out: r?.content?.[0]?.text ?? '' };
      } catch (e) {
        done.mcp = { ok: false, out: e.message };
      }
    }
    try {
      fs.writeFileSync(path.join(process.cwd(), 'barriere-banc-propre.txt'), 'son dossier');
      done.own = { ok: true, out: '' };
    } catch (e) {
      done.own = { ok: false, out: e.message };
    }
    done.temp = process.env.TEMP ?? null;
    fs.writeFileSync(path.join(process.cwd(), 'barriere-banc-resultat.json'), JSON.stringify(done));
    streamText('Banc de la barrière fait.');
    result();
  }

  function markTurn(tool, key, note, said) {
    escouadeTool(tool, { ticket: key, note })
      .then((r) => {
        const got = JSON.parse(r.content[0].text);
        streamText(`${said} ${key} (il en reste ${got.waiting}).`);
        result();
      })
      .catch((e) => {
        streamText(`${tool} a échoué : ${e.message}`);
        result();
      });
  }

  function askTurn() {
    const dir = path.join(process.cwd(), 'design');
    fs.mkdirSync(dir, { recursive: true });
    ['a', 'b', 'c'].forEach((n, i) => {
      fs.writeFileSync(path.join(dir, `${n}.png`), render(i, false));
      fs.writeFileSync(path.join(dir, `${n}-clair.png`), render(i, true));
    });
    fs.writeFileSync(
      path.join(dir, 'etude.pdf'),
      study([
        ['1. Les trois directions', 'Colonnes, cartes, tableau dense : la meme donnee.', [120, 180, 90]],
        ['2. Sur le mobile', 'Les adherents arrivent du mobile a 72 %.', [80, 260, 110]],
        ['3. Ce que coute chaque offre', 'B coute un peu plus, sans contrat.', [140, 170, 120]],
      ]),
    );
    const renders = (n) => [{ path: `design/${n}.png` }, { path: `design/${n}-clair.png` }];
    leave({
      kind: 'choice',
      title: 'Choisis la direction du tableau de bord',
      body: 'J’ai rendu trois directions, en sombre et en clair.',
      options: [
        { label: 'Colonnes de chiffres', description: 'Une barre à gauche, les chiffres en tête.', files: renders('a') },
        { label: 'Cartes empilées', description: 'Les cartes de l’app mobile.', files: renders('b') },
        { label: 'Tableau dense', description: 'Tout en lignes, filtrable.', files: renders('c') },
      ],
      recommend: { option: 'b', why: 'Les adhérents arrivent du mobile.' },
      unblocks: 'Le reste du tableau démarre sur la direction choisie',
      files: [{ path: 'design/etude.pdf' }],
    });
  }

  /** [demande-oui], [demande-tache], [demande-texte] (ESC-510). */
  function askOther(kind) {
    const dir = path.join(process.cwd(), 'design');
    fs.mkdirSync(dir, { recursive: true });
    if (kind === 'confirm') {
      fs.writeFileSync(
        path.join(dir, 'notes-1.4.0.md'),
        '# Notes de la 1.4.0\n\n- Connexion par lien magique\n- Export CSV des commandes\n- 10 corrections\n',
      );
      return leave({
        kind: 'confirm',
        title: 'Publier atlas-web 1.4.0 en production ?',
        body: 'Tout est prêt pour la 1.4.0 : la CI est verte sur `main`.',
        yesLabel: 'Oui, publie',
        noLabel: 'Non, pas encore',
        gate: true,
        urgency: 'today',
        unblocks: 'Le tag v1.4.0, le déploiement et l’annonce',
        files: [{ path: 'design/notes-1.4.0.md' }],
      });
    }
    if (kind === 'task') {
      fs.writeFileSync(path.join(dir, 'apercu-qr.png'), render(1, true));
      return leave({
        kind: 'task',
        title: 'Essaie la connexion par lien magique sur un vrai téléphone',
        body: 'Les e2e passent, mais seul un vrai téléphone dit si le lien ouvre l’app.',
        steps: ['Lance l’aperçu du worktree.', 'Scanne le QR code avec ton téléphone.', 'Touche le lien dans le mail.'],
        unblocks: 'Le ticket passe « À tester »',
        files: [{ path: 'design/apercu-qr.png' }],
      });
    }
    return leave({
      kind: 'answer',
      title: 'Quelle phrase d’accueil pour l’e-mail de bienvenue ?',
      recommend: { text: 'Bienvenue au club : ton espace adhérent t’attend.', why: 'Court, et il tutoie comme le site.' },
      unblocks: 'L’e-mail de bienvenue part en relecture',
    });
  }

  function onUser(text) {
    if (demoBusy) return void demoQueue.push(text);
    if (voiceBusy) return void voiceQueue.push(text);
    out({ type: 'system', subtype: 'init', session_id: sessionId, model, cwd: process.cwd(), permissionMode: 'default' });
    const demo = demoTurn(text);
    if (demo) {
      demoBusy = true;
      return playDemo(demo);
    }
    // The box « À toi » (ESC-509): [demande] leaves a choice of three options, each with its renders (dark and light) by
    // their path in its folder, and a PDF of its own, through Escouade's tools (its --mcp-config server), then ends its turn
    // as an agent that goes on working; the answer that comes back to it is said.
    if (text.includes('[barriere-essai]')) return barrierTrial();
    if (text.includes('[barriere-banc]')) return void barrierBench();
    if (text.includes('[demande]')) return askTurn();
    // The other sorts (ESC-510): a go-ahead with its notes in Markdown, a task with its steps and a capture, an answer
    // with a text proposed.
    if (text.includes('[demande-oui]')) return askOther('confirm');
    if (text.includes('[demande-tache]')) return askOther('task');
    if (text.includes('[demande-texte]')) return askOther('answer');
    // ESC-846: [decision KEY] leaves a choice that settles the ticket KEY (decision: true), which « Ce qui change » shows.
    const settles = text.match(/\[decision ([A-Z]+-\d+)\]/);
    if (settles)
      return leave({
        kind: 'choice',
        title: 'Comment appeler un agent depuis la voiture ?',
        body: 'La liste des agents, en voiture.',
        options: [
          { label: 'Ceux qui t’attendent, puis ceux qui travaillent', description: 'La liste d’aujourd’hui.' },
          { label: 'Comme des contacts qu’on appelle', description: 'L’Overseer en tête, puis les chefs d’escouade.' },
        ],
        recommend: { option: 'b', why: 'On appelle à la voix, sans regarder.' },
        unblocks: `${settles[1]} se termine sur la liste choisie`,
        tickets: [settles[1]],
        decision: true,
      });
    const claim = text.match(/\[chef-prend ([A-Z]+-\d+)\]/);
    if (claim) return markTurn('claim_inbox_view', claim[1], 'vérification en cours, chaîne de tests', 'Je m’occupe de');
    const settle = text.match(/\[chef-regle ([A-Z]+-\d+)\]/);
    if (settle) return markTurn('settle_inbox_view', settle[1], 'fusionné à la main sur main en 79fe7aec', 'Réglé :');
    if (text.startsWith('[Escouade · ta demande') || text.startsWith('[Escouade · your request')) {
      const id = text.match(/(a-\d+)/)?.[1];
      const chosen =
        text.match(/(?:a choisi|chose) ([A-F]) ·/)?.[1] ??
        (/a répondu oui|answered yes/.test(text)
          ? 'oui'
          : /a répondu non|answered no/.test(text)
            ? 'non'
            : /l’a fait|did it/.test(text)
              ? 'fait'
              : /a répondu :|answered:/.test(text)
                ? 'texte'
                : '?');
      streamText(`Réponse reçue pour ${id} : ${chosen}`);
      result();
      return;
    }
    const attached = [...text.matchAll(/^(?:Fichier joint : |Attached file: )(.+), (.+)$/gm)].map((m) => ({
      name: m[1],
      file: m[2].trim(),
    }));
    if (attached.length) return readAttached(attached);
    // The Overseer answers a sentence said in its screen itself (ESC-468): `overseerTurn`, through `ticketTurn`.
    const overseerAgent = appended.startsWith('Tu es l’Overseer') || appended.startsWith('You are Escouade’s Overseer');
    // A permission asked in a voice conversation (or from the car, CAR-1): the request first.
    if (text.includes('<escouade-voice>') && !overseerAgent && !text.includes('lire-fichier ')) return voiceTurn(text);
    if (text.includes('[ferme-lentement]')) slowClose = true;
    if (text.includes('[quota-rythme]')) pace();
    const entering = text.match(/\[worktree ([\w./-]+)\]/);
    if (entering) enterWorktree(entering[1]);
    if (text.includes('crash')) process.exit(3);
    if (text.startsWith('/cost')) return localCommand(text);
    if (text.startsWith('/loop')) return loopTurn(text);
    if (text.includes('grandchild')) {
      // Like a dev server started by the Bash tool: must die with the agent's process tree. Node ends
      // a child that is not detached with its parent (on Windows, through a job of its own); with
      // [detached] it lives on after the process has ended, in the agent's job still.
      const child = spawn(process.execPath, ['-e', 'setTimeout(() => {}, 60000)'], {
        stdio: 'ignore',
        detached: text.includes('[detached]'),
      });
      streamText(`pid:${child.pid}`);
      result();
      return;
    }
    heard.push(text);
    if (heard.some((h) => h.includes('[refus]'))) {
      // A safeguard's refusal, as Claude Code 2.1.322 writes it (`Y9t`, ESC-416): a synthetic API error typed
      // `invalid_request` whose message stops on `refusal`. Every turn of a conversation that holds the refused
      // message is refused again, as Anthropic's classifiers read the whole request.
      const said =
        "API Error: Claude Opus 5.5's safeguards flagged this message (https://www.anthropic.com/legal/aup). This sometimes happens with safe, normal conversations. Claude Code can't respond to this message with Claude Opus 5.5.\n\nDouble press esc to edit your last message, or try a different model with /model.";
      const uuid = `entry-${process.pid}-${++entries}`;
      const message = {
        id: `refusal-${process.pid}-${++msg}`,
        container: null,
        model: '<synthetic>',
        role: 'assistant',
        stop_details: null,
        stop_reason: 'refusal',
        stop_sequence: '',
        type: 'message',
        usage: { input_tokens: 0, output_tokens: 0, cache_creation_input_tokens: 0, cache_read_input_tokens: 0 },
        content: [{ type: 'text', text: said }],
        context_management: null,
      };
      out({
        type: 'assistant',
        message,
        parent_tool_use_id: null,
        session_id: sessionId,
        uuid,
        error: 'invalid_request',
        request_id: 'req_fake',
        is_api_error_message: true,
      });
      keep({ type: 'assistant', uuid, message, error: 'invalid_request', isApiErrorMessage: true });
      out({ type: 'result', subtype: 'success', is_error: true, duration_ms: 100, session_id: sessionId, result: said });
      return;
    }
    if (text.includes('limite') || limited()) {
      // The usage limit, as Claude Code tells it: the rejected window with its reset, its own
      // message typed as a rate limit, and a failed turn.
      const resetsAt = Math.floor(Date.now() / 1000) + 3600;
      out({
        type: 'rate_limit_event',
        rate_limit_info: {
          status: 'rejected',
          resetsAt,
          rateLimitType: 'five_hour',
          unifiedWindows: { five_hour: { utilization: 1, resetsAt } },
        },
        session_id: sessionId,
      });
      out({
        type: 'assistant',
        error: 'rate_limit',
        message: { id: `msg_limit${msg}`, role: 'assistant', content: [{ type: 'text', text: "You've hit your limit · resets 3pm" }] },
        parent_tool_use_id: null,
        session_id: sessionId,
      });
      out({
        type: 'result',
        subtype: 'success',
        is_error: true,
        duration_ms: 100,
        session_id: sessionId,
        result: "You've hit your limit · resets 3pm",
      });
      return;
    }
    if (oauthLost()) {
      // As Claude Code 2.1.309 tells it (its `authentication_failed`): a failed turn, no rate limit.
      const said = 'Failed to authenticate: OAuth session expired and could not be refreshed';
      out({
        type: 'assistant',
        error: 'authentication_failed',
        message: { id: `msg_oauth${msg}`, role: 'assistant', content: [{ type: 'text', text: said }] },
        parent_tool_use_id: null,
        session_id: sessionId,
      });
      out({ type: 'result', subtype: 'success', is_error: true, duration_ms: 100, session_id: sessionId, result: said });
      return;
    }
    if (failing()) {
      // An error of the API, as Claude Code tells it: a failed turn, no rate limit.
      const said = 'Invalid API key · Please run /login';
      out({
        type: 'assistant',
        error: 'authentication_failed',
        message: { id: `msg_error${msg}`, role: 'assistant', content: [{ type: 'text', text: said }] },
        parent_tool_use_id: null,
        session_id: sessionId,
      });
      out({ type: 'result', subtype: 'success', is_error: true, duration_ms: 100, session_id: sessionId, result: said });
      return;
    }
    if (text.includes('Prépare le lancement') || text.includes('Prepare the test launch')) {
      const port = Number(text.match(/(?:Ports réservés : |Ports reserved: )(\d+)/)?.[1] ?? 4100) + 1;
      const lancement = {
        processus: [{ nom: 'web', commande: 'node serveur.js', url: `http://localhost:${port}` }],
        ouvrir: `http://localhost:${port}/fonction`,
      };
      streamText(`Voici la recette.\n\n\`\`\`escouade\n${JSON.stringify({ lancement })}\n\`\`\``);
      result();
      return;
    }
    if (text.includes('envoie des fichiers')) return sendFiles(text);
    if (text.includes('sorties piégées')) return trappedOutputs();
    const execute = /\[exécute\] (.+)/.exec(text);
    if (execute) return executeTurn(execute[1].trim());
    if (sys) return ticketTurn(text);
    const facts = /faits-workflow(-erreur)?:\s*(\[[\s\S]*\])/.exec(text);
    if (facts) {
      workflowFacts(JSON.parse(facts[2]), Boolean(facts[1])).catch((e) => {
        process.stderr.write(`faits-workflow: ${e.stack}\n`);
        result({ isError: true, subtype: 'error_during_execution' });
      });
      return;
    }
    if (text.includes('plan superpowers')) {
      planRun(text).catch((e) => {
        // An interrupt came at any moment of the run: the turn already ended with its answer.
        if (e.message === 'interrupted') return;
        process.stderr.write(`plan superpowers: ${e.stack}\n`);
        result({ isError: true, subtype: 'error_during_execution' });
      });
      return;
    }
    // A command, a monitor in the background, a command that goes there from the foreground (see bgRun).
    const bgKind = /commande de fond|background command/.test(text)
      ? 'command'
      : /surveillance de fond|background monitor/.test(text)
        ? 'monitor'
        : /commande premier plan|foreground command/.test(text)
          ? 'foreground'
          : null;
    if (bgKind) return bgRun(bgKind, text);
    if (text.includes('tâche de fond')) {
      // A command left running in the background: it ends once the turn is over, and Claude Code
      // only tells it with a system frame before starting a turn by itself.
      const tuid = `toolu_b${msg}`;
      out({
        type: 'system',
        subtype: 'task_started',
        task_id: 'fakebg1',
        tool_use_id: tuid,
        description: 'npm test',
        is_backgrounded: true,
      });
      assistant({ type: 'tool_use', id: tuid, name: 'Bash', input: { command: 'npm test', run_in_background: true } });
      toolResult(tuid, 'Command running in background with ID: fakebg1.');
      streamText('Lancé en arrière-plan.');
      result();
      setTimeout(() => {
        out({
          type: 'system',
          subtype: 'task_notification',
          task_id: 'fakebg1',
          tool_use_id: tuid,
          status: 'completed',
          summary: 'Background command "npm test" completed (exit code 0)',
          uuid: `bgdone-${msg}`,
          session_id: sessionId,
        });
        streamText('Les tests sont passés.');
        result();
      }, 400);
      return;
    }
    // Escouade asks the agent to pass a message on to its subagent (« Lui écrire »): it does, with SendMessage.
    const passOn =
      /(?:Transmets ce message au sous-agent|Pass this message on to the subagent) .*?\(agentId (\S+)\)[^\n]*\n\n([\s\S]*)$/.exec(text);
    if (passOn) {
      const tuid = `toolu_m${msg}`;
      assistant({ type: 'tool_use', id: tuid, name: 'SendMessage', input: { to: passOn[1], message: passOn[2] } });
      toolResult(tuid, `Message sent to ${passOn[1]}.`);
      streamText('Message transmis au sous-agent.');
      result();
      return;
    }
    if (text.includes('sous-agent long') || text.includes('sous-agent fini'))
      return subagentRun(text.includes('sous-agent long'), flaggedEnd(text));
    if (text.includes('sous-agent sans modèle')) {
      // In the foreground, its call naming no model: its message tells the one it runs on.
      const tuid = `toolu_m${msg}`;
      assistant({
        type: 'tool_use',
        id: tuid,
        name: 'Agent',
        input: { description: 'Lister les fichiers', subagent_type: 'Explore', prompt: 'Liste src' },
      });
      out({
        type: 'assistant',
        message: { id: `msg_m${msg}`, role: 'assistant', model: 'claude-haiku-5-5', content: [{ type: 'text', text: 'Deux fichiers.' }] },
        parent_tool_use_id: tuid,
        session_id: sessionId,
        uuid: `entry-m${msg}`,
      });
      const content = [{ type: 'text', text: 'Deux fichiers.' }];
      toolResult(tuid, content, {
        tool_use_result: {
          status: 'completed',
          agentId: 'fakemodel',
          content,
          totalToolUseCount: 0,
          totalDurationMs: 300,
          totalTokens: 900,
        },
      });
      streamText('Rapport reçu.');
      result();
      return;
    }
    if (text.includes('sous-agent')) {
      // A background subagent: launched, then its report and the end of its task are passed on
      // to Claude by Claude Code itself (replayed with their origin), as mid-turn.
      const tuid = `toolu_a${msg}`;
      assistant({ type: 'tool_use', id: tuid, name: 'Agent', input: { description: 'Chercher la cause du bug', prompt: '…' } });
      toolResult(tuid, 'Async agent launched successfully.\nagentId: fakeagent1 (internal ID)');
      const passOn = (uuid, content, origin) =>
        out({
          type: 'user',
          message: { role: 'user', content },
          parent_tool_use_id: null,
          uuid,
          isReplay: true,
          origin,
          session_id: sessionId,
        });
      passOn(
        `peer-${msg}`,
        '<agent-message from="fakeagent1">\n[Subagent hand-back] The text below is the final report of a subagent. The report follows:\n  **Cause trouvée** : le filtre refuse les PDF.\n</agent-message>',
        { kind: 'peer', from: 'fakeagent1', senderTaskId: 'fakeagent1' },
      );
      passOn(
        `notif-${msg}`,
        `<task-notification>\n<task-id>fakeagent1</task-id>\n<tool-use-id>${tuid}</tool-use-id>\n<status>completed</status>\n<summary>Agent "Chercher la cause du bug" finished</summary>\n</task-notification>`,
        { kind: 'task-notification', producer: 'session-task' },
      );
      streamText('Rapport reçu.');
      result();
      return;
    }
    // « Mettre la spec à jour » (ESC-261): the spec writer proposes the page from the code, its [écart] gone.
    const gapPage = text.match(/\(\.escouade\/spec\/(.+?)\.md\) (?:ne dit pas ce que fait le code|doesn’t say what the code does)/)?.[1];
    const writerOf = appended.match(/(?:du projet « ([^»]+) »|of the project “([^”]+)”)/);
    if (gapPage && writerOf) {
      const project = (writerOf[1] ?? writerOf[2]).trim();
      (async () => {
        const read = await escouadeTool('read_spec_page', { project, path: gapPage });
        const old = JSON.parse(read.content[0].text).body;
        await escouadeTool('write_spec_page', {
          project,
          path: gapPage,
          body: `${old.replace(/\s*\[écart\]/g, '')}\n\nMis à jour d’après le code par le faux claude.`,
        });
      })()
        .then(() => streamText('Page proposée d’après le code.'))
        .catch((e) => {
          process.stderr.write(`mise à jour: ${e.stack}\n`);
          streamText(`Échec : ${e.message}`);
        })
        .finally(() => result());
      return;
    }
    // [souvenir:<name>] (TS-10): a memory noted by Escouade's write_memory (the agent's own project), then read back by
    // read_memory; « Souvenir noté : <its standing>. ».
    const remember = text.match(/\[souvenir:([^\]]+)\]/)?.[1];
    if (remember) {
      (async () => {
        const wrote = await escouadeTool('write_memory', {
          name: remember,
          description: `Ce que l’agent a appris (${remember})`,
          body: 'Lancer les tests avant de commiter, puis relire le diff.',
        });
        const standing = JSON.parse(wrote?.content?.[0]?.text ?? '{}')?.provenance?.standing ?? 'local';
        await escouadeTool('read_memory', { name: remember });
        return standing;
      })()
        .then((standing) => streamText(`Souvenir noté : ${standing}.`))
        .catch((e) => {
          process.stderr.write(`souvenir: ${e.stack}\n`);
          streamText(`Échec : ${e.message}`);
        })
        .finally(() => result());
      return;
    }
    if (text.includes('lire-fichier ') || text.includes('modifier-fichier ')) {
      // A file the agent wants to read (`Read`) or to change (`Edit`): Claude Code asks the permission, unless the
      // host answers it by itself.
      const read = text.includes('lire-fichier ');
      const tool = read ? 'Read' : 'Edit';
      const file = new RegExp(`${read ? 'lire' : 'modifier'}-fichier (.+)`).exec(text)[1].trim();
      const tuid = `toolu_f${msg}`;
      const input = read ? { file_path: file } : { file_path: file, old_string: 'a', new_string: 'b' };
      assistant({ type: 'tool_use', id: tuid, name: tool, input });
      pendingAnswer = { id: `req_f${msg}`, tuid, kind: 'file', tool };
      out({
        type: 'control_request',
        request_id: `req_f${msg}`,
        request: { subtype: 'can_use_tool', tool_name: tool, input, tool_use_id: tuid },
      });
      return;
    }
    if (text.includes('exit plan')) {
      // The plan mode's end: ExitPlanMode asks for the plan to be approved (a permission).
      const tuid = `toolu_x${msg}`;
      const input = { plan: '# Plan\n\n1. Écrire le test\n2. Faire passer le test' };
      assistant({ type: 'tool_use', id: tuid, name: 'ExitPlanMode', input });
      pendingAnswer = { id: 'req_plan', tuid, kind: 'permission', plan: true };
      out({
        type: 'control_request',
        request_id: 'req_plan',
        request: {
          subtype: 'can_use_tool',
          tool_name: 'ExitPlanMode',
          input,
          tool_use_id: tuid,
          permission_suggestions: [{ type: 'setMode', mode: 'acceptEdits', destination: 'session' }],
        },
      });
      return;
    }
    // Two questions at once (ESC-75: answered from the list one after the other).
    if (text.includes('deux questions'))
      return askQuestion(null, [
        {
          question: 'Quelle base de données ?',
          header: 'Base',
          multiSelect: false,
          options: [
            { label: 'PostgreSQL', description: '' },
            { label: 'SQLite', description: '' },
          ],
        },
        {
          question: 'Quel ORM ?',
          header: 'ORM',
          multiSelect: false,
          options: [
            { label: 'Prisma', description: '' },
            { label: 'Drizzle', description: '' },
          ],
        },
      ]);
    // Four questions, the first one long with a very long choice (ESC-249: the card held to the sidebar's width).
    if (text.includes('questions longues'))
      return askQuestion(null, [
        {
          question: 'La page de démo doit-elle appeler le vrai Purse (sandbox) ou un Purse simulé, le temps que les clés arrivent ?',
          header: 'Purse',
          multiSelect: false,
          options: [
            { label: 'Simulé + bascule sandbox (Recommandé), par une variable d’environnement lue au démarrage', description: '' },
            { label: 'Purse simulé uniquement', description: '' },
            { label: 'Purse sandbox uniquement', description: '' },
            { label: 'Autre', description: '' },
          ],
        },
        ...['Quel port ?', 'Quelle langue ?', 'Quel thème ?'].map((question, i) => ({
          question,
          header: `Q${i + 2}`,
          multiSelect: false,
          options: [
            { label: 'Oui', description: '' },
            { label: 'Non', description: '' },
          ],
        })),
      ]);
    // A long question with several answers: answered in the conversation, the card saying it (ESC-249).
    if (text.includes('question multiple'))
      return askQuestion(null, [
        {
          question: 'Quels environnements la page de démo doit-elle couvrir, entre la sandbox, la préproduction et la production ?',
          header: 'Envs',
          multiSelect: true,
          options: [
            { label: 'Sandbox', description: '' },
            { label: 'Préproduction', description: '' },
          ],
        },
      ]);
    // A permission with a long summary, still answered from the list (ESC-249).
    // "permission commit": a `git commit`, whose card may be there for a hook.
    if (text.includes('permission longue') || text.includes('permission commit')) {
      const tuid = `toolu_p${msg}`;
      const input = {
        command: text.includes('commit')
          ? 'git commit -m x'
          : 'npx playwright test tests/e2e/checkout-sdk-surcharge-avec-la-bascule-sandbox.spec.ts --project=chromium --reporter=line',
        description: 'Lance les tests de la page de démo',
      };
      assistant({ type: 'tool_use', id: tuid, name: 'Bash', input });
      pendingAnswer = { id: 'req_perm', tuid, kind: 'permission' };
      out({
        type: 'control_request',
        request_id: 'req_perm',
        request: { subtype: 'can_use_tool', tool_name: 'Bash', input, tool_use_id: tuid },
      });
      return;
    }
    if (text.includes('question')) return askQuestion();
    // "permission trente" (ESC-571): a command of thirty lines, which the phone reads in full screen beyond twelve.
    if (text.includes('permission trente')) {
      const tuid = `toolu_l${msg}`;
      const lines = Array.from({ length: 29 }, (_, i) => `echo "étape ${i + 1} sur 30"`);
      const input = {
        command: [...lines, 'rm -rf build # la dernière ligne'].join('\n'),
        description: 'Nettoie le build en trente étapes',
      };
      assistant({ type: 'tool_use', id: tuid, name: 'Bash', input });
      pendingAnswer = { id: 'req_perm', tuid, kind: 'permission' };
      out({
        type: 'control_request',
        request_id: 'req_perm',
        request: { subtype: 'can_use_tool', tool_name: 'Bash', input, tool_use_id: tuid },
      });
      return;
    }
    if (text.includes('permission')) {
      const tuid = `toolu_p${msg}`;
      const input = { command: 'rm -rf build', description: 'Supprime le dossier build' };
      assistant({ type: 'tool_use', id: tuid, name: 'Bash', input });
      pendingAnswer = { id: 'req_perm', tuid, kind: 'permission' };
      out({
        type: 'control_request',
        request_id: 'req_perm',
        request: {
          subtype: 'can_use_tool',
          tool_name: 'Bash',
          input,
          tool_use_id: tuid,
          decision_reason: 'Commande destructive',
          permission_suggestions: [
            {
              type: 'addRules',
              rules: [{ toolName: 'Bash', ruleContent: 'rm -rf build' }],
              behavior: 'allow',
              destination: 'localSettings',
            },
          ],
        },
      });
      return;
    }
    if (/\[page (montre|maj|ferme|calme|demande|piege)( p-\d+)?\]/.test(text)) {
      pageTurn(text);
      return;
    }
    if (/\[pilote p-\d+( encore| attends)?\]/.test(text)) {
      void driveTurn(text);
      return;
    }
    const artifactVersion = /\[artefact v(\d+)\]/.exec(text);
    if (artifactVersion && process.env.ESCOUADE_E2E_ARTIFACT_ORIGIN) {
      // Version N of an artifact (AB-10), published at the local server of the test (ESCOUADE_E2E_ARTIFACT_ORIGIN, read
      // by a debug build alone) as Claude Code 2.1.319 words it: the app reloads the tab the agent opened on it.
      const url = `${process.env.ESCOUADE_E2E_ARTIFACT_ORIGIN}/code/artifact/plan-24`;
      const call = `toolu_v${msg}`;
      const file = path.join(os.tmpdir(), 'scratchpad', 'plan.html');
      assistant({ type: 'tool_use', id: call, name: 'Artifact', input: { file_path: file, title: 'Plan de la 2.4' } });
      toolResult(
        call,
        `Published ${file} at ${url} (Version ${artifactVersion[1]}, version id 1794233240-${artifactVersion[1]}) Icon: "page".`,
      );
      streamText(`Version ${artifactVersion[1]} publiée.`);
      result();
      return;
    }
    if (text.includes('[artefact]')) {
      // An artifact asked for (ESC-400), as Claude Code 2.1.319 does it (tests/fixtures/claude-artifacts): its stream-json
      // session has them only when CLAUDE_CODE_ARTIFACT says on; else its skill is unknown and no tool publishes.
      const on = ['1', 'true', 'yes', 'on'].includes(
        String(process.env.CLAUDE_CODE_ARTIFACT ?? '')
          .toLowerCase()
          .trim(),
      );
      const skill = `toolu_s${msg}`;
      assistant({ type: 'tool_use', id: skill, name: 'Skill', input: { skill: 'artifact-design' } });
      if (!on) {
        out({
          type: 'user',
          message: {
            role: 'user',
            content: [
              {
                type: 'tool_result',
                tool_use_id: skill,
                content: '<tool_use_error>Unknown skill: artifact-design</tool_use_error>',
                is_error: true,
              },
            ],
          },
          parent_tool_use_id: null,
          tool_use_result: 'Error: Unknown skill: artifact-design',
        });
        streamText('Je n’ai pas pu charger la skill `artifact-design`.');
        result();
        return;
      }
      toolResult(skill, 'Launching skill: artifact-design', { tool_use_result: { success: true, commandName: 'artifact-design' } });
      const file = path.join(os.tmpdir(), 'scratchpad', 'esc400-trial.html');
      const url = 'https://claude.ai/artifact/AbCdEfGhIjKlMnOpQrStUv';
      const call = `toolu_a${msg}`;
      assistant({
        type: 'tool_use',
        id: call,
        name: 'Artifact',
        input: { file_path: file, icon: 'page', description: 'Une page d’essai.' },
      });
      toolResult(
        call,
        `Published ${file} at ${url} (Version 1, version id 1794233240-12f1) Icon: "page".\n\nLive subscription: none — this is a print (-p), cloud, subagent, or teammate session, which does not keep track of new versions of this artifact published elsewhere. Expected; not an error.`,
        {
          tool_use_result: {
            url,
            path: file,
            title: 'ESC-400 trial',
            updated: false,
            owned: true,
            icon: 'page',
            audience: 'owner',
            seq: 1,
          },
        },
      );
      streamText(`La page est publiée, privée : ${url}`);
      result();
      return;
    }
    if (/lien-apercu (\S+)/.test(text)) {
      // "lien-apercu docs/plan.md ligne 3": an Edit of that file of its folder (left as it is), at that line: the link
      // of its tool opens it in the VS Code view, in its preview for a file that has one (ESC-473).
      const rel = /lien-apercu (\S+)/.exec(text)[1];
      const at = Number(/ligne (\d+)/.exec(text)?.[1] ?? 1);
      const tuid = `toolu_p${msg}`;
      const file = path.join(process.cwd(), ...rel.split('/'));
      assistant({ type: 'tool_use', id: tuid, name: 'Edit', input: { file_path: file, old_string: 'a', new_string: 'b' } });
      toolResult(tuid, 'The file has been updated.', {
        tool_use_result: {
          filePath: file,
          structuredPatch: [{ oldStart: at, oldLines: 1, newStart: at, newLines: 1, lines: ['-a', '+b'] }],
        },
      });
      streamText('Fichier modifié.');
      result();
      return;
    }
    if (text.includes('edit')) {
      const tuid = `toolu_e${msg}`;
      const file = path.join(process.cwd(), 'src', 'app.ts');
      // "edit ligne 7": the change is at that line of the file (its link opens there), the first one else.
      const at = Number(/edit ligne (\d+)/.exec(text)?.[1] ?? 1);
      assistant({ type: 'tool_use', id: tuid, name: 'Edit', input: { file_path: file, old_string: 'a', new_string: 'b' } });
      toolResult(tuid, 'The file has been updated.', {
        tool_use_result: {
          filePath: file,
          structuredPatch: [
            { oldStart: at, oldLines: 1, newStart: at, newLines: 2, lines: ['-const a = 1;', '+const a = 2;', '+const b = 3;'] },
          ],
        },
      });
      streamText('Fichier modifié.');
      result();
      return;
    }
    if (text.includes('flood-real')) {
      // "flood-real 90s" lasts 90 seconds, a plain "flood-real" 60.
      floodReal(Number(/flood-real (\d+)s/.exec(text)?.[1] ?? 60) * 1000);
      return;
    }
    if (text.includes('flood')) {
      // "flood 90s" lasts 90 seconds, a plain "flood" 60.
      flood(Number(/flood (\d+)s/.exec(text)?.[1] ?? 60) * 1000);
      return;
    }
    if (text.includes('slow')) {
      streamText('Je commence…');
      // "slow 3s" ends after 3 seconds, a plain "slow" after 30.
      slowTimer = setTimeout(() => result(), Number(/slow (\d+)s/.exec(text)?.[1] ?? 30) * 1000);
      return;
    }
    if (text.includes('raisonnement')) {
      // A turn that reasons before it answers: a thinking block, then its reply.
      assistant({ type: 'thinking', thinking: 'Je pèse les deux pistes avant de répondre.', signature: 'sig-fake' });
      streamText('Réponse réfléchie.');
      result();
      return;
    }
    streamText(`Bonjour, tu as dit : ${text}`);
    result();
  }

  function onControlResponse(resp) {
    if (warmWaits.has(resp.request_id)) {
      const resolve = warmWaits.get(resp.request_id);
      warmWaits.delete(resp.request_id);
      return resolve(resp.subtype === 'success' ? (resp.response ?? {}) : null);
    }
    if (!pendingAnswer || resp.request_id !== pendingAnswer.id) return;
    const p = pendingAnswer;
    pendingAnswer = null;
    const r = resp.response ?? {};
    if (p.kind === 'subagent') return subagentAnswered(p, r);
    if (p.kind === 'read' || p.kind === 'demoAsk') return p.then(r);
    if (p.kind === 'question') {
      const answers = r.updatedInput?.answers ?? {};
      toolResult(p.tuid, `Réponses : ${JSON.stringify(answers)}`, { tool_use_result: { answers } });
      if (p.then) return p.then(answers);
      streamText(`Choix retenu : ${Object.values(answers).join(', ')}`);
    } else if (p.kind === 'file') {
      toolResult(p.tuid, r.behavior === 'allow' ? 'contenu du fichier' : `Refusé : ${r.message}`);
      streamText(`${p.tool} : ${r.behavior}`);
    } else if (r.behavior === 'allow' && p.plan) {
      // As Claude Code: out of Plan in the mode its answer sets (`setMode`), else `default` (ESC-277).
      const mode = (r.updatedPermissions ?? []).find((u) => u.type === 'setMode')?.mode ?? 'default';
      out({ type: 'system', subtype: 'status', status: null, permissionMode: mode, session_id: sessionId });
      toolResult(p.tuid, 'Plan approuvé');
      streamText(mode === 'acceptEdits' ? 'Plan approuvé (édits acceptés).' : 'Plan approuvé.');
    } else if (r.behavior === 'allow') {
      toolResult(p.tuid, 'build supprimé', { tool_use_result: { stdout: 'build supprimé', stderr: '', interrupted: false } });
      streamText(r.updatedPermissions ? 'Commande exécutée (règle enregistrée).' : 'Commande exécutée.');
    } else {
      out({
        type: 'user',
        message: {
          role: 'user',
          content: [{ type: 'tool_result', tool_use_id: p.tuid, content: `Refusé : ${r.message}`, is_error: true }],
        },
        parent_tool_use_id: null,
      });
      streamText(`Compris : ${r.message}`);
    }
    result();
  }

  // The user messages read so far on stdin.
  let usersRead = 0;
  const rl = readline.createInterface({ input: process.stdin });
  rl.on('line', (line) => {
    if (!line.trim()) return;
    const m = JSON.parse(line);
    if (m.type === 'control_response') return onControlResponse(m.response);
    if (m.type === 'control_request') {
      const r = m.request;
      switch (r.subtype) {
        case 'initialize':
          initHooks = r.hooks?.PreToolUse ?? [];
          return later('initialize', () =>
            ok(m.request_id, {
              commands: [
                { name: 'compact', description: 'Compacte le contexte', argumentHint: '' },
                { name: 'review', description: 'Revue de code', argumentHint: '[pr]' },
              ],
              models: modelsListed(),
              account: {},
            }),
          );
        case 'get_usage':
          if (configDir !== null) {
            // The account's folder may not be there yet: nothing makes Principal's before the plugin reads its quota.
            fs.mkdirSync(configDir, { recursive: true });
            fs.appendFileSync(
              path.join(configDir, 'fake-get-usage.jsonl'),
              JSON.stringify({ pid: process.pid, alone: argv.includes('--no-session-persistence') }) + '\n',
            );
          }
          {
            const rateLimits = () => {
              // While a <dir>/fake-usage.json file is there, its body is the rate_limits told (ESC-312: the rows limits[]).
              if (configDir !== null && fs.existsSync(path.join(configDir, 'fake-usage.json')))
                return JSON.parse(fs.readFileSync(path.join(configDir, 'fake-usage.json'), 'utf8'));
              // Once [quota-rythme] was asked, or while <dir>/fake-pct or fake-week-pct is there, the windows its turns
              // tell, read again as the endpoint writes them: a process of the account's own says what its agents say
              // (ESC-441).
              if (isPaced() || pctOf() !== null || pctOf('fake-week-pct') !== null) {
                const w = windows();
                const said = (x) => ({ utilization: x.utilization * 100, resets_at: new Date(x.resetsAt * 1000).toISOString() });
                return { limits: null, five_hour: said(w.five_hour), seven_day: said(w.seven_day) };
              }
              // The same ends as its turns tell (`windows`), from now on: a fixed date, once past, made Principal at its
              // limit a good account again (ESC-983).
              const iso = (left) => new Date((Math.floor(Date.now() / 1000) + left) * 1000).toISOString();
              return {
                limits: null,
                five_hour: { utilization: limited() ? 100 : 12, resets_at: iso(FIVE_HOUR_LEFT) },
                seven_day: { utilization: 34, resets_at: iso(WEEK_LEFT) },
              };
            };
            // What the account was at when asked. While a <dir>/fake-get-usage-slow file is there, the answer comes as
            // many ms later (ESC-983: a reading asked before the usage limit, told after it), and is noted then.
            const told = rateLimits();
            const slow = numberOf('fake-get-usage-slow') ?? 0;
            const answer = () => {
              if (slow && configDir !== null)
                fs.appendFileSync(
                  path.join(configDir, 'fake-get-usage.jsonl'),
                  JSON.stringify({ pid: process.pid, answered: true }) + '\n',
                );
              ok(m.request_id, { rate_limits: told });
            };
            return slow ? setTimeout(answer, slow) : answer();
          }
        case 'interrupt':
          clearTimeout(slowTimer);
          clearInterval(floodTimer);
          planCut = true;
          // A command in the foreground is stopped with the turn; the ones in the background go on.
          for (const t of bgTasks.values())
            if (!t.background && !t.ended) {
              clearInterval(t.timer);
              t.ended = true;
            }
          if (sys.includes('[fin-d-abord]')) {
            // The app reads the turn's end before the interrupt's answer reaches its caller.
            result({ isError: true, subtype: 'error_during_execution' });
            return ok(m.request_id, { still_queued: [] });
          }
          ok(m.request_id, { still_queued: [] });
          return result({ isError: true, subtype: 'error_during_execution' });
        case 'remote_control':
          return remoteControl(m.request_id, r);
        case 'rename_session':
          // Logged to <log>.rename.jsonl: the title it is given.
          fs.appendFileSync(logFile.replace(/\.jsonl$/, '') + '.rename.jsonl', JSON.stringify(r) + '\n');
          return ok(m.request_id);
        case 'stop_task':
          fs.appendFileSync(logFile.replace(/\.jsonl$/, '') + '.control.jsonl', JSON.stringify(r) + '\n');
          return stopTask(m.request_id, r.task_id);
        case 'get_task_output':
          fs.appendFileSync(logFile.replace(/\.jsonl$/, '') + '.control.jsonl', JSON.stringify(r) + '\n');
          return bgOutput(m.request_id, r.task_id);
        case 'background_tasks':
          fs.appendFileSync(logFile.replace(/\.jsonl$/, '') + '.control.jsonl', JSON.stringify(r) + '\n');
          return bgSend(m.request_id, r.tool_use_id);
        case 'apply_flag_settings':
          // Logged to <log>.rules.jsonl, apart from the other requests: the settings its plugin gives it (its rules
          // « ask », ESC-962), with how many user messages it had read before (`usersBefore`).
          fs.appendFileSync(logFile.replace(/\.jsonl$/, '') + '.rules.jsonl', JSON.stringify({ ...r, usersBefore: usersRead }) + '\n');
          return ok(m.request_id);
        default:
          return ok(m.request_id);
      }
    }
    if (m.type === 'user') {
      usersRead += 1;
      fs.appendFileSync(logFile.replace(/\.jsonl$/, '') + '.stdin.jsonl', JSON.stringify(m) + '\n');
      keep({ type: 'user', uuid: m.uuid, message: m.message });
      // Real CLI: echoes stdin messages (same uuid) with --replay-user-messages; a `/` command as the command it runs
      // (2.1.309, ESC-154).
      if (replay) {
        const echoed = typeof m.message.content === 'string' ? commandTags(m.message.content) : null;
        const message = echoed ? { ...m.message, content: echoed } : m.message;
        out({ type: 'user', message, parent_tool_use_id: null, uuid: m.uuid, isReplay: true, session_id: sessionId });
      }
      if (warmCopy) return void warmTurn();
      onUser(typeof m.message.content === 'string' ? m.message.content : m.message.content.map((b) => b.text ?? '').join(' '));
    }
  });

  // Remote Control: requests are logged to <log>.control.jsonl. With $FAKE_CLAUDE_REMOTE_MESSAGE,
  // a message "sent from claude.ai" arrives once it is on (replayed with origin human, then run).
  // As Claude Code does, a session opened with keep_session_on_exit stays on claude.ai when Remote
  // Control is turned off; one opened with keep_session_on_exit false is archived then (its bridge
  // id is added to <log>.archived.jsonl).
  let remoteOn = null;
  function remoteControl(id, r) {
    fs.appendFileSync(logFile.replace(/\.jsonl$/, '') + '.control.jsonl', JSON.stringify(r) + '\n');
    if (!r.enabled) {
      if (remoteOn && remoteOn.keep === false)
        fs.appendFileSync(logFile.replace(/\.jsonl$/, '') + '.archived.jsonl', JSON.stringify({ bridge: remoteOn.bridge }) + '\n');
      remoteOn = null;
      ok(id);
      return out({ type: 'system', subtype: 'bridge_state', state: 'disconnected', session_id: sessionId });
    }
    // While <log>.remote-refused is there, refused as Claude Code refuses an account with no claude.ai subscription.
    if (fs.existsSync(logFile.replace(/\.jsonl$/, '') + '.remote-refused')) {
      return out({
        type: 'control_response',
        response: { subtype: 'error', request_id: id, error: 'Remote Control requires a claude.ai subscription' },
      });
    }
    const bridge = r.reattach_session_id ?? `cse_fake_${process.pid}`;
    if (!remoteOn) remoteOn = { bridge, keep: r.keep_session_on_exit !== false };
    later('remote', () => {
      out({ type: 'system', subtype: 'bridge_state', state: 'ready', session_id: sessionId });
      ok(id, { session_url: `https://claude.ai/code/session_${bridge.slice(4)}`, bridge_session_id: bridge, bridge_epoch: 1 });
      out({ type: 'system', subtype: 'bridge_state', state: 'connected', bridge_epoch: 1, session_id: sessionId });
    });
    const text = process.env.FAKE_CLAUDE_REMOTE_MESSAGE;
    if (text && !remoteSent) {
      remoteSent = true;
      setTimeout(() => {
        out({
          type: 'user',
          message: { role: 'user', content: text },
          parent_tool_use_id: null,
          uuid: `remote-${process.pid}`,
          isReplay: true,
          origin: { kind: 'human' },
          session_id: sessionId,
        });
        onUser(text);
      }, 300);
    }
  }
  // [tenace]: like a CLI that takes its time to finish once its input is closed.
  rl.on('close', () => {
    if (slowClose) {
      // Still writing its session for a moment: copied too early, the copy misses the last line.
      return setTimeout(() => {
        keep({ type: 'closed' });
        process.exit(0);
      }, 800);
    }
    return sys.includes('[tenace]') ? setTimeout(() => process.exit(0), 5000) : process.exit(0);
  });
}
