// The facts of a station for the team's audit (AU-4) with two clients on the real app, against a real
// `escouade-team-server` started by the test. Alice (an administrator: the team has no machine, so her device emits the
// audit) switches the team's audit on; Bob (a member), on his project of the team, is refused a mode the policy of the
// device does not allow, then allows a command his agent asks for. Both facts go sealed: Alice's device takes them
// with Bob's signature (the command by its program and fingerprint, never its text), and Bob's Équipe › Réglages lists
// « Ce que l'audit de l'équipe reçoit de ce poste ». The server's disk holds neither the command nor the events' names.
//
// The policy of the device comes from ESCOUADE_TEST_POLICIES (a build of development alone, as `policies.spec.ts`).
// The server's port: the worktree's range (`ESCOUADE_PORT_BASE` + 5, as `team-plugins.spec.ts`: the specs run one at a
// time) when the run has one, else one the system gives. ESCOUADE_E2E_SHOTS=<folder> keeps the screenshots of the
// section, light and dark.

import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import { addProject, expect, send, test } from './fixture';
import { openTeam } from './team-window';
import { letIn } from './team-admit';
import { hasTestTeam } from './team-server-bin';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const SERVER = path.join(ROOT, 'src-tauri', 'target', 'debug', `escouade-team-server${process.platform === 'win32' ? '.exe' : ''}`);

let server: ChildProcess | null = null;
let host = '';
let token = '';
let dir = '';
let policies = '';

async function freePort(): Promise<number> {
  const base = Number(process.env.ESCOUADE_PORT_BASE ?? 0);
  if (base) return base + 5;
  return new Promise((resolve) => {
    const s = net.createServer();
    s.listen(0, '127.0.0.1', () => {
      const port = (s.address() as net.AddressInfo).port;
      s.close(() => resolve(port));
    });
  });
}

async function startServer() {
  server = spawn(SERVER, ['serve', '--data', dir, '--listen', host], { stdio: 'ignore' });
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
  test.setTimeout(600_000);
  if (!hasTestTeam(SERVER)) {
    execFileSync('cargo', ['build', '-p', 'escouade-team-server', '--features', 'test-support'], {
      cwd: path.join(ROOT, 'src-tauri'),
      stdio: 'inherit',
    });
  }
  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'team-audit-'));
  const out = execFileSync(SERVER, ['test-team', '--data', dir], { encoding: 'utf8' });
  token = /^\s{4}(\S+)\s*$/m.exec(out)![1];
  host = `127.0.0.1:${await freePort()}`;
  await startServer();
  // The modes this device's policy allows: « auto » refused by the core.
  policies = path.join(dir, '..', `${path.basename(dir)}-policies.json`);
  fs.writeFileSync(policies, JSON.stringify({ 'permissions.modes': ['plan', 'default', 'acceptEdits'] }));
});

test.afterAll(async () => {
  await stopServer();
  if (dir) fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
  if (policies) fs.rmSync(policies, { force: true });
});

// The team read every 1,5 s: often enough for the test, not so often the server refuses (429).
test.use({
  appEnv: async ({}, use) => {
    await use({ ESCOUADE_TEAMS_EVERY_MS: '1500', ESCOUADE_TEST_POLICIES: policies });
  },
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
    await page.waitForTimeout(200);
    await page.screenshot({ path: path.join(SHOTS, `${name}-${SIZE}-${t}.png`), animations: 'disabled' });
  }
  await page.evaluate(() => {
    delete document.documentElement.dataset.theme;
    document.documentElement.style.colorScheme = '';
  });
}

/** A command of the backend, as the window calls it. */
function ipc<T>(page: Page, cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  return page.evaluate(
    ([c, a]) =>
      (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__.invoke(
        c as string,
        a,
      ),
    [cmd, args] as const,
  ) as Promise<T>;
}

interface Saved {
  id: string;
  path: string;
  board: { mode: string };
}

/** The project of `repo` in the data folder `data`, as last saved. */
async function saved(data: string, repo: string): Promise<Saved> {
  let found: Saved | undefined;
  await expect
    .poll(
      () => {
        try {
          const state = JSON.parse(fs.readFileSync(path.join(data, 'state.json'), 'utf8')) as { projects?: Saved[] };
          const same = (a: string) => path.resolve(a).toLowerCase() === path.resolve(repo).toLowerCase();
          found = state.projects?.find((p) => same(p.path));
        } catch {
          found = undefined;
        }
        return found?.id ?? '';
      },
      { timeout: 30_000 },
    )
    .not.toBe('');
  return found!;
}

interface Audit {
  on: boolean;
  kinds: string[];
  pending: number;
  sent: { event: string; target: Record<string, unknown>; detail: Record<string, unknown> }[];
}

test('a refusal of the core and a permission on a member’s device go sealed to the team’s audit, and the member sees them', async ({
  app,
}) => {
  test.setTimeout(400_000);
  const alice = app.page;

  // Alice makes the team and invites; Bob, a second app at the same time on a clone of the repository, joins.
  const created = await ipc<{ team: { id: string } }>(alice, 'team_create', {
    server: host,
    token,
    name: 'ACME',
    escrowPublic: null,
    escrowHolder: null,
  });
  const team = created.team.id;
  const invite = await ipc<{ url: string }>(alice, 'team_invite', { team, role: 'member', hours: 72 });
  const bobRepo = path.join(app.root, 'bob-repo');
  execFileSync('git', ['clone', '-q', app.repo, bobRepo]);
  const bobData = path.join(app.root, 'bob-data');
  fs.mkdirSync(bobData);
  const settings = JSON.parse(fs.readFileSync(path.join(app.data, 'settings.json'), 'utf8'));
  fs.writeFileSync(path.join(bobData, 'settings.json'), JSON.stringify({ ...settings, mcpEnabled: false, userName: 'Bob' }));
  const bob = await app.second(bobData);
  const asked = await ipc<{ joinWords: string[] }>(bob, 'team_join', { link: invite.url, name: 'ACME' });
  await letIn(alice, asked.joinWords);
  await expect.poll(async () => (await ipc<{ joined: boolean }[]>(bob, 'team_list'))[0]?.joined, { timeout: 60_000 }).toBe(true);

  // Their projects, the team's, on one journal.
  await addProject(alice, app.repo, { name: 'paiements', firstAgent: false });
  await addProject(bob, bobRepo, { name: 'paiements', firstAgent: false });
  const a = (await saved(app.data, app.repo)).id;
  const b = (await saved(bobData, bobRepo)).id;
  await ipc(alice, 'project_set_team', { project: a, team });
  await ipc(bob, 'project_set_team', { project: b, team });
  const view = await ipc<{ journal: string }>(alice, 'team_docs_choose', { id: a, server: true, journal: null });
  await ipc(bob, 'team_docs_choose', { id: b, server: true, journal: view.journal });

  // Off: Bob's section says so, and nothing goes.
  // Équipe › Réglages › « Sur ce poste » (TU-5): no longer in Réglages › Équipe of the project.
  await openTeam(bob, { tab: 'Réglages' });
  await expect(bob.getByTestId('team-audit-off')).toBeVisible({ timeout: 15_000 });
  await bob.keyboard.press('Escape');

  // Alice's device, the emitter, switches it on; Bob's reads it at its next reading of the team.
  await expect
    .poll(() => ipc<Audit>(alice, 'team_audit_switch', { team, on: true }).then((v) => v.on, String), {
      timeout: 60_000,
      intervals: [2000],
    })
    .toBe(true);
  await expect.poll(async () => (await ipc<Audit>(bob, 'team_audit', { team })).on, { timeout: 60_000 }).toBe(true);

  // A refusal of the core: « auto » is not a mode this device allows.
  const mine = JSON.parse(fs.readFileSync(path.join(bobData, 'state.json'), 'utf8')).projects.find((p: Saved) => p.id === b);
  const refused = await ipc(bob, 'update_project', { project: { ...mine, board: { ...mine.board, mode: 'auto' } } }).then(
    () => '',
    (e: unknown) => String(e),
  );
  expect(refused).toContain('auto');

  // A permission his agent asks for, allowed by Bob in the window.
  await ipc(bob, 'create_agent', { projectId: b, model: null, engine: null, isolated: false, base: null });
  await send(bob, 'permission');
  const card = bob.getByTestId('permission-pending');
  await expect(card).toContainText('rm -rf build', { timeout: 30_000 });
  await card.getByRole('button', { name: 'Autoriser', exact: true }).click();

  // Both went from Bob's device, the command by its program and fingerprint.
  await expect
    .poll(async () => (await ipc<Audit>(bob, 'team_audit', { team })).sent.map((f) => f.event).sort(), { timeout: 60_000 })
    .toEqual(['lock.refused', 'permission.answered']);
  const went = await ipc<Audit>(bob, 'team_audit', { team });
  const lock = went.sent.find((f) => f.event === 'lock.refused')!;
  expect(lock.target).toEqual({ keys: ['permissions.modes'] });
  expect(lock.detail).toEqual({ via: 'window' });
  const perm = went.sent.find((f) => f.event === 'permission.answered')!;
  expect(perm.detail).toMatchObject({ by: 'member', tool: 'Bash', answer: 'allow_once', command: { program: 'rm' } });
  expect(JSON.stringify(went.sent)).not.toContain('build');

  // Bob's Réglages › Équipe lists them, with the kinds of events.
  // Équipe › Réglages › « Sur ce poste » (TU-5): no longer in Réglages › Équipe of the project.
  await openTeam(bob, { tab: 'Réglages' });
  const section = bob.getByTestId('team-audit');
  await expect(section).toContainText('Ce que l’audit de l’équipe reçoit de ce poste');
  await expect(section.getByRole('list', { name: 'Les sortes d’événements' })).toContainText('Réglage verrouillé refusé');
  const last = section.getByRole('list', { name: 'Les derniers partis' });
  await expect(last).toContainText('Autorisation donnée ou refusée', { timeout: 15_000 });
  await expect(last).toContainText('Réglage verrouillé refusé');
  await expect(last).toContainText('"program":"rm"');
  await section.scrollIntoViewIfNeeded();
  await shots(bob, 'team-audit-member');
  await bob.keyboard.press('Escape');

  // The server holds neither the command nor an event's name; nothing of it in the clear.
  const disk = fs
    .readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((e) => e.isFile())
    .map((e) => fs.readFileSync(path.join(e.parentPath, e.name)).toString('latin1'))
    .join('');
  for (const clear of ['rm -rf build', 'lock.refused', 'permission.answered', 'permissions.modes']) expect(disk).not.toContain(clear);

  // The keychain keeps nothing of the test: each client forgets the team.
  const forget = (p: Page) =>
    p.evaluate(async () => {
      const ipc = (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__;
      const list = (await ipc.invoke('team_list')) as { id: string }[];
      for (const t of list) await ipc.invoke('team_forget', { team: t.id });
    });
  await forget(bob);
  await forget(alice);
});
