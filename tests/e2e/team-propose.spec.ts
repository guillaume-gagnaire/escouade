// « Proposer à Acme » in the bubble of « Partager » (TU-3's gesture in the window, given by TU-8), on the real app,
// against a real `escouade-team-server` started by the test. Bob is a member of Acme, Léa its administrator. Bob opens his
// clone of « facturation »: the bubble offers « Proposer à Acme » (no « Partager avec Acme »: only an administrator
// shares), and nothing goes but the proposal; it then says « Proposé à Acme · en attente ». Léa finds it in « À toi »
// (« Bob Durand propose « facturation » ») and accepts it. Bob's device then shares the project alone: the key `team`
// written in `.escouade.yml`, the button says « Acme ». Run at 1440 (the window's own size) and at 1024
// (`ESCOUADE_E2E_VIEWPORT=1024x728`).
//
// The second test puts the server far away (`SLOW_MS` before each send reaches it, ESC-919): a reading then holds the team
// nearly all the time, and the proposal must stay in « À toi » and be accepted all the same.
//
// The server's port: the worktree's range (`ESCOUADE_PORT_BASE` + 4, as `team-share.spec.ts`: the specs run one at a
// time) when the run has one, else one the system gives.

import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import { addProject, expect, test, type App } from './fixture';
import { letIn } from './team-admit';
import { hasTestTeam, slowRelay } from './team-server-bin';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const SERVER = path.join(ROOT, 'src-tauri', 'target', 'debug', `escouade-team-server${process.platform === 'win32' ? '.exe' : ''}`);

const URL = 'https://github.com/acme/facturation.git';
const ORIGIN = path.join(os.tmpdir(), `escouade-e2e-team-propose-${process.env.ESCOUADE_PORT_BASE ?? 'any'}`);
const BARE = path.join(ORIGIN, 'facturation.git');
const LEA = { userName: 'Léa Moreau', userId: '1ea0a0a0', nameAsked: true };
const BOB = { userName: 'Bob Durand', userId: '5d0e77b1', nameAsked: true };

const git = (cwd: string, ...args: string[]) =>
  execFileSync('git', ['-c', 'user.name=Test', '-c', 'user.email=test@example.com', ...args], { cwd, encoding: 'utf8' }).trim();

let server: ChildProcess | null = null;
let host = '';
/** The same server, far away. */
let slow: Awaited<ReturnType<typeof slowRelay>> | null = null;
const SLOW_MS = 60;
/** One to make a team with, for each test. */
let tokens: string[] = [];
let dir = '';

async function freePort(): Promise<number> {
  const base = Number(process.env.ESCOUADE_PORT_BASE ?? 0);
  if (base) return base + 4;
  return new Promise((resolve) => {
    const s = net.createServer();
    s.listen(0, '127.0.0.1', () => {
      const port = (s.address() as net.AddressInfo).port;
      s.close(() => resolve(port));
    });
  });
}

test.beforeAll(async () => {
  test.setTimeout(600_000);
  if (!hasTestTeam(SERVER)) {
    execFileSync('cargo', ['build', '-p', 'escouade-team-server', '--features', 'test-support'], {
      cwd: path.join(ROOT, 'src-tauri'),
      stdio: 'inherit',
    });
  }
  // « facturation » as its host serves it.
  fs.rmSync(ORIGIN, { recursive: true, force: true });
  const work = path.join(ORIGIN, 'work');
  fs.mkdirSync(work, { recursive: true });
  git(work, 'init', '-q', '-b', 'main');
  fs.writeFileSync(path.join(work, 'README.md'), '# facturation\n');
  git(work, 'add', '.');
  git(work, 'commit', '-q', '-m', 'init');
  git(ORIGIN, 'clone', '-q', '--bare', work, BARE);

  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'team-propose-'));
  tokens = [0, 1].map(() => /^\s{4}(\S+)\s*$/m.exec(execFileSync(SERVER, ['test-team', '--data', dir], { encoding: 'utf8' }))![1]);
  host = `127.0.0.1:${await freePort()}`;
  server = spawn(SERVER, ['serve', '--data', dir, '--listen', host], { stdio: 'ignore' });
  slow = await slowRelay(host, SLOW_MS);
  for (let i = 0; i < 100; i++) {
    try {
      if ((await fetch(`http://${host}/healthz`)).ok) return;
    } catch {
      // not yet
    }
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`escouade-team-server did not answer on ${host}`);
});

test.afterAll(async () => {
  slow?.close();
  if (server?.pid) {
    const gone = new Promise((r) => server!.once('exit', r));
    if (process.platform === 'win32') {
      try {
        execFileSync('taskkill', ['/PID', String(server.pid), '/T', '/F'], { stdio: 'ignore' });
      } catch {
        // already gone
      }
    } else server.kill();
    await Promise.race([gone, new Promise((r) => setTimeout(r, 5000))]);
  }
  if (dir) fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
  fs.rmSync(ORIGIN, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
});

// git, for the app alone: the address of the origin reaches the local repository. « À toi » opens with the MCP server.
test.use({
  preStart: { run: () => ({ mcpEnabled: true }) },
  appEnv: {
    ESCOUADE_TEAMS_EVERY_MS: '800',
    GIT_CONFIG_COUNT: '1',
    GIT_CONFIG_KEY_0: `url.${BARE.replace(/\\/g, '/')}.insteadOf`,
    GIT_CONFIG_VALUE_0: URL,
  },
});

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

function withSettings(data: string, over: Record<string, unknown>, from = data) {
  const settings = JSON.parse(fs.readFileSync(path.join(from, 'settings.json'), 'utf8'));
  fs.mkdirSync(data, { recursive: true });
  fs.writeFileSync(path.join(data, 'settings.json'), JSON.stringify({ ...settings, ...over }));
}

/** A team of Léa's on the server `at`, Bob let in as a member, his app open on his clone of « facturation ». */
async function bobInTheTeam(app: App, at: string, token: string) {
  let page = app.page;

  const created = await ipc<{ team: { id: string } }>(page, 'team_create', {
    server: at,
    token,
    name: 'Acme',
    escrowPublic: null,
    escrowHolder: null,
  });
  const team = created.team.id;
  const invite = await ipc<{ url: string }>(page, 'team_invite', { team, role: 'member', hours: 72 });

  // Bob asks to join, from a data folder of his own; Léa lets him in.
  const bobData = path.join(app.root, 'bob-data');
  withSettings(bobData, BOB, app.data);
  page = await app.restartAs(bobData);
  const asked = await ipc<{ joinWords: string[] }>(page, 'team_join', { link: invite.url, name: 'Acme' });
  withSettings(app.data, LEA);
  page = await app.restartAs(app.data);
  await letIn(page, asked.joinWords);
  await expect.poll(async () => (await ipc<{ members: number }[]>(page, 'team_list'))[0]?.members, { timeout: 60_000 }).toBe(2);

  // Bob, a member, opens his clone of « facturation ».
  page = await app.restartAs(bobData);
  await expect.poll(async () => (await ipc<{ role: string }[]>(page, 'team_list'))[0]?.role, { timeout: 60_000 }).toBe('member');
  const repo = path.join(app.root, 'facturation');
  git(app.root, 'clone', '-q', BARE, repo);
  git(repo, 'remote', 'set-url', 'origin', URL);
  await addProject(page, repo, { name: 'facturation', firstAgent: false });
  return { page, team, bobData, repo };
}

/** Léa's app open on the proposal, in « À toi »: the box's tile is in the rail, with a project of hers. */
async function leaReadsIt(app: App) {
  const page = await app.restartAs(app.data);
  const notes = path.join(app.root, 'notes');
  fs.mkdirSync(notes, { recursive: true });
  git(notes, 'init', '-q', '-b', 'main');
  git(notes, 'commit', '-q', '--allow-empty', '-m', 'init');
  await addProject(page, notes, { name: 'notes', firstAgent: false });
  await expect
    .poll(
      async () =>
        (await ipc<{ views: { source: string }[] }>(page, 'inbox_views', { projectId: null })).views.filter(
          (v) => v.source === 'teamProject',
        ).length,
      { timeout: 60_000 },
    )
    .toBe(1);
  await page.getByTestId('inbox-tile').click();
  const row = page.getByTestId('inbox-queue').locator('[data-testid="ivw-row"][data-source="teamProject"]');
  await expect(row).toContainText('Bob Durand propose « facturation »', { timeout: 30_000 });
  await row.click();
  const pane = page.getByTestId('ivw-pane');
  await expect(pane).toContainText(URL);
  return { page, row, pane };
}

/** The keychain keeps nothing of the test: the teams of both devices forgotten. */
async function forgetTeams(app: App, bobData: string) {
  const forget = (p: Page) =>
    p.evaluate(async () => {
      const ipc = (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__;
      const list = (await ipc.invoke('team_list')) as { id: string }[];
      for (const t of list) await ipc.invoke('team_forget', { team: t.id });
    });
  await forget(await app.restartAs(bobData));
  await forget(await app.restartAs(app.data));
}

test('a member proposes the project open with « Proposer à Acme »; accepted in « À toi », their device shares it alone', async ({
  app,
}) => {
  test.setTimeout(600_000);
  const bob = await bobInTheTeam(app, host, tokens[0]);
  const { team, bobData, repo } = bob;
  let page = bob.page;

  // The bubble: « Proposer à Acme », and no « Partager avec Acme ».
  const button = page.getByTestId('share-button');
  await expect(button).toHaveAttribute('data-state', 'share', { timeout: 30_000 });
  await button.click();
  const bubble = page.getByRole('dialog', { name: 'Partager facturation' });
  const propose = bubble.getByRole('button', { name: 'Proposer à Acme' });
  await expect(propose).toBeEnabled({ timeout: 30_000 });
  await expect(bubble.getByRole('button', { name: 'Partager avec Acme' })).toHaveCount(0);
  await expect(bubble.getByTestId('share-blocks')).toHaveCount(0);
  await bubble.getByTestId('share-detail').click();
  const detail = page.getByRole('dialog', { name: 'Partager facturation : le détail' });
  await expect(detail).toContainText('Rien ne part avant la réponse d’un administrateur.');
  await detail.getByRole('button', { name: 'Proposer à Acme' }).click();
  await expect(page.getByTestId('share-proposal')).toHaveText('Proposé à Acme · en attente', { timeout: 30_000 });
  // Nothing written: no key `team`, the project still this device's.
  expect(fs.existsSync(path.join(repo, '.escouade.yml'))).toBe(false);
  await page.keyboard.press('Escape');
  await expect(button).toHaveAttribute('data-state', 'share');

  const lea = await leaReadsIt(app);
  const { row, pane } = lea;
  page = lea.page;
  await pane.getByRole('button', { name: 'Accepter' }).click();
  await expect(row).toHaveCount(0, { timeout: 60_000 });
  await page.keyboard.press('Escape');

  // Bob's device shares it alone, at its next reading of the team.
  page = await app.restartAs(bobData);
  await expect
    .poll(() => fs.existsSync(path.join(repo, '.escouade.yml')) && fs.readFileSync(path.join(repo, '.escouade.yml'), 'utf8'), {
      timeout: 120_000,
    })
    .toContain(`id: ${team}`);
  const shared = page.getByTestId('share-button');
  await expect(shared).toHaveAttribute('data-state', 'shared', { timeout: 60_000 });
  await expect(shared).toContainText('Acme');

  await forgetTeams(app, bobData);
});

test('with a server far away, the proposal stays in « À toi » while the team is read, and « Accepter » accepts it', async ({ app }) => {
  test.setTimeout(600_000);
  const { page: bobs, team, bobData } = await bobInTheTeam(app, slow!.host, tokens[1]);
  let project = '';
  await expect
    .poll(() => {
      const state = JSON.parse(fs.readFileSync(path.join(bobData, 'state.json'), 'utf8')) as { projects: { id: string }[] };
      return (project = state.projects[0]?.id ?? '');
    })
    .not.toBe('');
  await ipc(bobs, 'team_share_propose', { project, team, choice: null });

  const { page, row, pane } = await leaReadsIt(app);
  // Read again and again (every 800 ms here): it never goes.
  const missing = await page.evaluate(async () => {
    const ipc = (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__;
    let gone = 0;
    for (let i = 0; i < 60; i++) {
      if (((await ipc.invoke('team_project_asks')) as unknown[]).length !== 1) gone++;
      await new Promise((r) => setTimeout(r, 50));
    }
    return gone;
  });
  expect(missing).toBe(0);
  await pane.getByRole('button', { name: 'Accepter' }).click();
  await expect(row).toHaveCount(0, { timeout: 60_000 });
  // Accepted, not merely gone: the project is in the team's list.
  const listed = await ipc<{ projects: { name: string }[] }>(page, 'team_projects', { team });
  expect(listed.projects.map((p) => p.name)).toEqual(['facturation']);
  await expect.poll(async () => (await ipc<unknown[]>(page, 'team_project_asks')).length).toBe(0);

  await forgetTeams(app, bobData);
});
