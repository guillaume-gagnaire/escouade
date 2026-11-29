// The audit machine of the team (AU-5) on the real app: two clients (Alice the administrator, Bob a member) and a machine
// of the team (a real `escouade-server`, entered by `escouade-server team pair` under the role of service), against a real
// `escouade-team-server` started by the test with its own audit on (S1, `--audit-file`), and a syslog collector of the
// test's (TCP, RFC 5425's framing). `escouade-server team audit --audit-syslog …` switches the team's audit on: « l'audit
// est allumé » goes in the journal, which Alice sees in Réglages › Équipe › Audit with what goes out; Bob comes in, Alice
// imposes a setting and raises a circuit breaker; their events reach the collector named (A3-B: Bob, Alice, the
// setting's key, the breaker's reason, never a title); and `escouade-audit verify` checks the server's export and the
// machine's, with the keys and the checkpoints the machine exports: whole chains, the two sources cross-checked.
//
// Ports, the worktree's range when the run has one (`ESCOUADE_PORT_BASE`): the team server on + 5 (as team-audit), the
// collector on + 3, the machine's API on + 4; the specs run one at a time. ESCOUADE_E2E_SHOTS=<folder> keeps the
// screenshots of Réglages › Équipe › Audit, light and dark.

import { execFile, execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import { addProject, expect, openSettingsPage, test } from './fixture';
import { startBareServer, serverProgram, type BareServer } from './server';
import { letIn } from './team-admit';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const DEBUG = path.join(ROOT, 'src-tauri', 'target', 'debug');
const EXT = process.platform === 'win32' ? '.exe' : '';
const TEAM_SERVER = path.join(DEBUG, `escouade-team-server${EXT}`);
const AUDIT = path.join(DEBUG, `escouade-audit${EXT}`);
const EXE = process.env.ESCOUADE_E2E_EXE ?? path.join(DEBUG, `escouade${EXT}`);
const MACHINE = serverProgram(EXE);

const ALICE = { userName: 'Alice Martin', userId: 'a91f03c2', nameAsked: true };

let server: ChildProcess | null = null;
let host = '';
let token = '';
let dir = '';
let collector: net.Server | null = null;
let syslogPort = 0;
/** Every byte the collector received. */
let received = '';
/** The syslog messages the collector received, whole. */
const messages: string[] = [];

const base = Number(process.env.ESCOUADE_PORT_BASE ?? 0);

async function freePort(): Promise<number> {
  return new Promise((resolve) => {
    const s = net.createServer();
    s.listen(0, '127.0.0.1', () => {
      const port = (s.address() as net.AddressInfo).port;
      s.close(() => resolve(port));
    });
  });
}

async function startServer() {
  const out = path.join(dir, 's1');
  fs.mkdirSync(out, { recursive: true });
  server = spawn(TEAM_SERVER, ['serve', '--data', dir, '--listen', host, '--audit-file', path.join(out, 'audit.jsonl')], {
    stdio: 'ignore',
    env: { ...process.env, ESCOUADE_TEAM_TEST_ADDRESS_RATE: '600/2400' },
  });
  for (let i = 0; i < 100; i++) {
    try {
      if ((await fetch(`http://${host}/healthz`)).ok) return;
    } catch {
      // not yet
    }
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`escouade-team-server did not answer on ${host}`);
}

async function stopServer() {
  if (!server?.pid) return;
  const gone = new Promise((r) => server!.once('exit', r));
  if (process.platform === 'win32') {
    try {
      execFileSync('taskkill', ['/PID', String(server.pid), '/T', '/F'], { stdio: 'ignore' });
    } catch {
      // already gone
    }
  } else server.kill();
  await Promise.race([gone, new Promise((r) => setTimeout(r, 5000))]);
  server = null;
}

test.beforeAll(async () => {
  test.setTimeout(900_000);
  for (const [bin, args] of [
    [TEAM_SERVER, ['build', '-p', 'escouade-team-server']],
    [AUDIT, ['build', '-p', 'escouade-audit']],
  ] as const) {
    if (!fs.existsSync(bin)) execFileSync('cargo', [...args], { cwd: path.join(ROOT, 'src-tauri'), stdio: 'inherit' });
  }
  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'team-audit-machine-'));
  const out = execFileSync(TEAM_SERVER, ['init', '--data', dir], { encoding: 'utf8' });
  token = /^\s{4}(\S+)\s*$/m.exec(out)![1];
  host = `127.0.0.1:${base ? base + 5 : await freePort()}`;
  await startServer();
  // The syslog collector of the test: plain TCP (RFC 5425's octet counting, without TLS).
  collector = net.createServer((socket) => {
    let buf = Buffer.alloc(0);
    socket.on('error', () => {});
    socket.on('data', (b: Buffer) => {
      received += b.toString('utf8');
      buf = Buffer.concat([buf, b]);
      // RFC 5425: each message is « LENGTH SP MSG », LENGTH its bytes.
      for (;;) {
        const sp = buf.indexOf(0x20);
        if (sp < 0) break;
        const len = Number(buf.subarray(0, sp).toString());
        if (!Number.isFinite(len) || buf.length < sp + 1 + len) break;
        messages.push(buf.subarray(sp + 1, sp + 1 + len).toString('utf8'));
        buf = buf.subarray(sp + 1 + len);
      }
    });
  });
  await new Promise<void>((r) => collector!.listen(base ? base + 3 : 0, '127.0.0.1', () => r()));
  syslogPort = (collector.address() as net.AddressInfo).port;
});

test.afterAll(async () => {
  await stopServer();
  await new Promise((r) => (collector ? collector.close(() => r(null)) : r(null)));
  if (dir) fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
  fs.rmSync(POLICIES, { force: true });
});

// The modes the devices' policy allows (a build of development alone, as team-audit): « auto » refused by the core, a
// fact of Bob's station.
const POLICIES = path.join(os.tmpdir(), `team-audit-machine-policies-${process.pid}.json`);
fs.writeFileSync(POLICIES, JSON.stringify({ 'permissions.modes': ['plan', 'default', 'acceptEdits'] }));

// The team read every 3 s on the clients (the server's 20 requests a second by device: three devices on 127.0.0.1).
test.use({
  preStart: { run: () => ALICE },
  appEnv: { ESCOUADE_TEAMS_EVERY_MS: '3000', ESCOUADE_TEST_POLICIES: POLICIES },
});

const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const SIZE = process.env.ESCOUADE_E2E_VIEWPORT ?? '1440x900';

/** Screenshots of the window in both themes, at the run's size. */
async function shots(page: Page, name: string) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  for (const t of ['light', 'dark'] as const) {
    await page.evaluate((t) => {
      document.documentElement.dataset.theme = t;
      document.documentElement.style.colorScheme = t;
    }, t);
    await page.waitForTimeout(250);
    await page.screenshot({ path: path.join(SHOTS, `${name}-${SIZE}-${t}.png`), animations: 'disabled' });
  }
  await page.evaluate(() => {
    delete document.documentElement.dataset.theme;
    document.documentElement.style.colorScheme = '';
  });
}

/** A command of the backend, as the window calls it; again a moment later when the server asked to wait (429). */
async function ipc<T>(page: Page, cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  for (let i = 0; ; i++) {
    try {
      return (await page.evaluate(
        ([c, a]) =>
          (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__.invoke(
            c as string,
            a,
          ),
        [cmd, args] as const,
      )) as T;
    } catch (e) {
      if (i >= 10 || !String(e).includes('429')) throw e;
      await new Promise((r) => setTimeout(r, 2000));
    }
  }
}

/** A program run to its end without holding the test's loop (a window steps the pairing meanwhile): its output. */
function run(program: string, args: string[], env: NodeJS.ProcessEnv): Promise<{ code: number; out: string }> {
  return new Promise((resolve) => {
    execFile(program, args, { env, encoding: 'utf8', timeout: 120_000 }, (e, stdout, stderr) =>
      resolve({ code: e ? ((e as { code?: number }).code ?? 1) : 0, out: `${stdout}${stderr}` }),
    );
  });
}

/** Every line of the JSON lines files of `folder`. */
function jsonl(folder: string): string[] {
  if (!fs.existsSync(folder)) return [];
  return fs
    .readdirSync(folder)
    .filter((f) => f.endsWith('.jsonl'))
    .sort()
    .flatMap((f) => fs.readFileSync(path.join(folder, f), 'utf8').split('\n'))
    .filter((l) => l.trim());
}

async function openTeams(page: Page) {
  await page.getByRole('button', { name: 'Réglages (Ctrl+,)' }).click();
  const settings = page.getByRole('dialog', { name: 'Réglages' });
  await openSettingsPage(settings, 'Avancé');
  await settings.getByRole('button', { name: 'Ouvrir les équipes…' }).click();
  return page.getByRole('dialog', { name: 'Équipes' });
}

interface Saved {
  id: string;
  path: string;
}

/** The project of `repo` in the data folder `data`, once saved. */
async function saved(data: string, repo: string): Promise<string> {
  const same = (a: string) => path.resolve(a).toLowerCase() === path.resolve(repo).toLowerCase();
  let id = '';
  await expect
    .poll(
      () => {
        try {
          const state = JSON.parse(fs.readFileSync(path.join(data, 'state.json'), 'utf8')) as { projects?: Saved[] };
          id = state.projects?.find((p) => same(p.path))?.id ?? '';
        } catch {
          id = '';
        }
        return id;
      },
      { timeout: 30_000 },
    )
    .not.toBe('');
  return id;
}

interface MachineView {
  screen: { on: boolean; switchedBy: string | null; emitter: boolean; machine: boolean; serverKeys: string[] };
}

test('the audit machine switched on names the team’s facts to a syslog collector, and verify cross-checks it with the server', async ({
  app,
}) => {
  test.setTimeout(600_000);
  const alice = app.page;
  let machine: BareServer | null = null;
  try {
    // Alice makes the team.
    const created = await ipc<{ team: { id: string } }>(alice, 'team_create', {
      server: host,
      token,
      name: 'ACME',
      escrowPublic: null,
      escrowHolder: null,
    });
    const team = created.team.id;

    // The machine: a real escouade-server on a data folder of its own, entered by `team pair` under the role of service.
    const machineData = path.join(app.root, 'machine-data');
    fs.mkdirSync(machineData);
    fs.copyFileSync(path.join(app.data, 'settings.json'), path.join(machineData, 'settings.json'));
    const env: NodeJS.ProcessEnv = {
      ...process.env,
      ESCOUADE_DATA_DIR: machineData,
      ESCOUADE_TEAMS_EVERY_MS: '3000',
      ESCOUADE_TEAM_AUDIT_EVERY_MS: '2000',
      ESCOUADE_TEAM_AUDIT_CHECKPOINT_MS: '4000',
    };
    machine = await startBareServer(MACHINE, machineData, env, base ? base + 4 : 0);
    const pairing = await ipc<{ code: string }>(alice, 'team_pair_start', { team, service: true });
    const typed = run(MACHINE, ['team', 'pair', host, pairing.code, '--data-dir', machineData], env);
    let words: string[] = [];
    let ended: { code: number; out: string } | null = null;
    void typed.then((a) => (ended = a));
    await expect
      .poll(
        async () => {
          const end = ended as { code: number; out: string } | null;
          if (end) return end.code === 0 ? 'sent' : `the command ended: ${JSON.stringify(end)}\n${machine!.log().slice(-3000)}`;
          const s = await ipc<{ state: string }>(alice, 'team_pair_step', { team }).catch((e) => ({ state: `gone: ${e}` }));
          return s.state === 'sent' || s.state.startsWith('gone') ? 'sent' : `${s.state}\n${machine!.log().slice(-3000)}`;
        },
        { timeout: 60_000, intervals: [500] },
      )
      .toBe('sent');
    const answer = await typed;
    expect(answer.code, answer.out).toBe(0);
    // « Les six mots de cette machine : … » (or « This machine's six words: … »): the words after the last colon.
    const line = answer.out.split('\n').find((l) => /six/i.test(l)) ?? '';
    words = line
      .slice(line.lastIndexOf(':') + 1)
      .trim()
      .split(/\s+/)
      .filter(Boolean);
    expect(words, answer.out).toHaveLength(6);
    await letIn(alice, words);
    await expect
      .poll(() => ipc<{ machines: unknown[] }>(alice, 'team_sync', { team }).then((t) => t.machines.length), { timeout: 60_000 })
      .toBe(1);

    // `escouade-server team audit`: to the collector, to a file, the server's audit key inscribed (`audit-key`).
    const keyOut = execFileSync(TEAM_SERVER, ['audit-key', '--data', dir], { encoding: 'utf8' });
    const emitter = /emitter:\s+(\S+)/.exec(keyOut)![1];
    const pub = /public key:\s+(\S+)/.exec(keyOut)![1];
    const machineOut = path.join(app.root, 'machine-audit');
    fs.mkdirSync(machineOut);
    const on = await run(
      MACHINE,
      [
        'team',
        'audit',
        '--data-dir',
        machineData,
        '--audit-syslog',
        `tcp://127.0.0.1:${syslogPort}`,
        '--audit-file',
        path.join(machineOut, 'audit.jsonl'),
        '--server-key',
        `${emitter}:${pub}`,
      ],
      env,
    );
    expect(on.code, on.out).toBe(0);
    expect(on.out).toContain('l’audit est allumé');

    // « L'audit est allumé », in the journal: Alice sees it, held by the machine.
    await expect
      .poll(() => ipc<MachineView>(alice, 'team_audit_machine', { team }).then((v) => v.screen.on), { timeout: 90_000 })
      .toBe(true);
    const shown = await ipc<MachineView>(alice, 'team_audit_machine', { team });
    expect(shown.screen).toMatchObject({ emitter: false, machine: true, serverKeys: [emitter] });

    // Bob comes in, a second app at the same time.
    const invite = await ipc<{ url: string }>(alice, 'team_invite', { team, role: 'member', hours: 72 });
    const bobRepo = path.join(app.root, 'bob-repo');
    execFileSync('git', ['clone', '-q', app.repo, bobRepo]);
    const bobData = path.join(app.root, 'bob-data');
    fs.mkdirSync(bobData);
    const settings = JSON.parse(fs.readFileSync(path.join(app.data, 'settings.json'), 'utf8'));
    fs.writeFileSync(
      path.join(bobData, 'settings.json'),
      JSON.stringify({ ...settings, mcpEnabled: false, userName: 'Bob Durand', userId: '5d0e77b1', nameAsked: true }),
    );
    const bob = await app.second(bobData);
    const asked = await ipc<{ joinWords: string[] }>(bob, 'team_join', { link: invite.url, name: 'ACME' });
    await letIn(alice, asked.joinWords);
    await expect.poll(async () => (await ipc<{ joined: boolean }[]>(bob, 'team_list'))[0]?.joined, { timeout: 60_000 }).toBe(true);

    // Their project, the team's, on one journal, in the team's catalog: the machine follows it and reads its names.
    await addProject(alice, app.repo, { name: 'paiements', firstAgent: false });
    await addProject(bob, bobRepo, { name: 'paiements', firstAgent: false });
    const a = await saved(app.data, app.repo);
    const b = await saved(bobData, bobRepo);
    await ipc(alice, 'project_set_team', { project: a, team });
    await ipc(bob, 'project_set_team', { project: b, team });
    const docs = await ipc<{ journal: string }>(alice, 'team_docs_choose', { id: a, server: true, journal: null });
    await ipc(bob, 'team_docs_choose', { id: b, server: true, journal: docs.journal });
    const listed = {
      name: 'paiements',
      color: '',
      logo: null,
      repos: [{ url: 'git@github.com:acme/paiements.git', folder: 'paiements' }],
      branch: '',
      access: { kind: 'team' },
      board: docs.journal,
    };
    // The names are the directory's: each device writes its member's in the project at its next reading of the team.
    // The catalog's entry, Alice's, goes named once the machine read them (written again until then).
    await expect
      .poll(
        async () => {
          if (!received.includes('Alice Martin')) await ipc(alice, 'team_project_put', { team, project: null, listed });
          return received.includes('Alice Martin');
        },
        { timeout: 120_000, intervals: [8000] },
      )
      .toBe(true);

    // A setting imposed, a circuit breaker raised.
    await ipc(alice, 'team_settings_propose', {
      team,
      yaml: 'version: 1\nenforced:\n  telemetry:\n    enabled: false\n',
      note: 'Pas de télémétrie chez nous',
      by: 'Alice Martin',
    });
    await ipc(alice, 'team_breaker_set', {
      team,
      ask: { scope: { kind: 'team' }, what: { kind: 'model', id: 'claude-test-1' }, reason: 'Modèle en essai retiré', by: 'Alice Martin' },
    });

    // A fact of Bob's station: « auto » refused by the core, sealed for the machine alone, opened and named by it.
    await expect.poll(async () => (await ipc<{ on: boolean }>(bob, 'team_audit', { team })).on, { timeout: 60_000 }).toBe(true);
    const mine = JSON.parse(fs.readFileSync(path.join(bobData, 'state.json'), 'utf8')).projects.find((p: Saved) => p.id === b);
    const refused = await ipc(bob, 'update_project', { project: { ...mine, board: { ...mine.board, mode: 'auto' } } }).then(
      () => '',
      (e: unknown) => String(e),
    );
    expect(refused).toContain('auto');

    // At the collector, named: Bob's arrival (by his member), the setting by its key, the breaker by its reason, Alice as
    // their actor, Bob's station fact with his name.
    const records = () =>
      // Each record whole, after syslog's header and structured data (RFC 5424).
      messages.map(
        (m) =>
          JSON.parse(m.slice(m.indexOf('{"'))) as {
            event: string;
            source: string;
            actor: { name?: string };
            anchor?: { stream: string };
          },
      );
    await expect
      .poll(
        () => {
          const got = records();
          const has = (event: string, name?: string) => got.some((r) => r.event === event && (!name || r.actor.name === name));
          return [
            has('member.added') || 'member.added',
            has('settings.changed', 'Alice Martin') || 'settings.changed by Alice',
            has('killswitch.raised', 'Alice Martin') || 'killswitch.raised by Alice',
            has('lock.refused', 'Bob Durand') || 'lock.refused by Bob',
            received.includes('telemetry.enabled') || 'the key',
            received.includes('Modèle en essai retiré') || 'the reason',
          ].filter((x) => x !== true);
        },
        { timeout: 180_000, intervals: [2000] },
      )
      .toEqual([]);
    const got = records();
    // syslog's header names the app and the event (MSGID); each event of an entry carries its anchor.
    expect(received).toMatch(/escouade \S+ member\.added/);
    expect(got.find((r) => r.event === 'member.added')!.anchor?.stream).toBe('team');
    const station = got.find((r) => r.event === 'lock.refused')!;
    expect(station.source).toBe('device');
    expect(station.anchor?.stream).toBe('escouade.audit.f');

    // Réglages › Équipe › Audit on Alice's window: on, held by the machine, what goes out, the server's key inscribed.
    const teamsDialog = await openTeams(alice);
    await teamsDialog.getByRole('region', { name: 'ACME' }).getByRole('button', { name: 'Audit', exact: true }).click();
    const screen = alice.getByTestId('team-audit-machine');
    await expect(screen.getByTestId('audit-state')).toContainText(
      'Cette équipe envoie un journal d’audit à son outil de sécurité. Allumé par la machine de l’équipe.',
    );
    await expect(screen).toContainText('Il est tenu par la machine de l’équipe');
    await expect(screen.getByTestId('audit-kinds')).toContainText('settings.changed');
    await expect(screen.getByTestId('audit-server-keys')).toContainText(emitter);
    await shots(alice, 'team-audit-machine');
    await alice.keyboard.press('Escape');

    // verify: the server's export (S1) and the machine's (S2), the keys and the checkpoints the machine exports.
    const exported = path.join(app.root, 'exported');
    await expect
      .poll(
        async () => {
          const done = await run(MACHINE, ['team', 'audit', 'export', exported, '--data-dir', machineData], env);
          if (done.code !== 0) return done.out;
          const keys = path.join(exported, `${team}-keys.json`);
          const heads = path.join(exported, `${team}-checkpoints.jsonl`);
          if (!fs.existsSync(heads) || !fs.readFileSync(heads, 'utf8').trim()) return 'no checkpoint yet';
          const s1 = path.join(app.root, 's1.jsonl');
          const s2 = path.join(app.root, 's2.jsonl');
          fs.writeFileSync(s1, jsonl(path.join(dir, 's1')).join('\n') + '\n');
          fs.writeFileSync(s2, jsonl(machineOut).join('\n') + '\n');
          const checked = await run(AUDIT, ['verify', '--keys', keys, '--checkpoints', heads, s1, s2], process.env);
          return checked.code === 0 ? 'green' : checked.out;
        },
        { timeout: 120_000, intervals: [3000] },
      )
      .toBe('green');
    const s1 = path.join(app.root, 's1.jsonl');
    const s2 = path.join(app.root, 's2.jsonl');
    const report = await run(AUDIT, ['verify', '--keys', path.join(exported, `${team}-keys.json`), s1, s2], process.env);
    expect(report.out).toContain('whole chains');
    expect(report.out).toMatch(/\d+ entries cross-checked between the server and the machine/);
    expect(report.out).toContain('What this check does not prove');

    // Nothing of a ticket's title, a prompt nor a token at the collector.
    expect(received).not.toContain(token);

    // The keychain keeps nothing of the test: each client forgets the team.
    const forget = (p: Page) =>
      p.evaluate(async () => {
        const ipc = (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } })
          .__TAURI_INTERNALS__;
        const list = (await ipc.invoke('team_list')) as { id: string }[];
        for (const t of list) await ipc.invoke('team_forget', { team: t.id });
      });
    await forget(bob);
    await forget(alice);
  } finally {
    await machine?.stop();
  }
});
