// Réglages › Serveurs (MT-7, docs/TEAM-MULTI.md § 12.1, design/team-multi `serveurs`) on the real app: a real
// `escouade-team-server` started by the test, where Léa is in two teams (Acme, Bureau d'études) and waits to enter a
// third (Lab, made by Hugo, a second app, who invited her); and an `escouade-server` (its debug build, reached by its
// https address on the loopback), paired. The page shows the two blocks in one list: « Serveurs d'équipe », the server
// with its two teams, Léa's request waiting, « Créer une équipe » and « Rejoindre avec un code »; then « Serveurs
// d'exécution », Travail by its https address. « Ajouter un serveur » heads the page; « Rejoindre avec un code » opens in
// place, its crumb through the server. At both sizes (ESCOUADE_E2E_VIEWPORT=1024x728).
//
// Until a team is created without a token (MT-4), the teams are made with the tokens of `test-team`, one each. Its team
// server's port: the worktree's `ESCOUADE_PORT_BASE` + 8 (the specs run one at a time), else one the system gives. With
// ESCOUADE_E2E_SHOTS=<folder>, the screens are captured there, dark and light.

import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Locator, Page } from '@playwright/test';
import { expect, openSettingsPage, test } from './fixture';
import { knownOverHttps } from './server';
import { hasTestTeam } from './team-server-bin';
import { teamServer } from './team-window';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const TEAM_SERVER = path.join(ROOT, 'src-tauri', 'target', 'debug', `escouade-team-server${process.platform === 'win32' ? '.exe' : ''}`);
const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const SIZE = process.env.ESCOUADE_E2E_VIEWPORT ? `-${process.env.ESCOUADE_E2E_VIEWPORT.split('x')[0]}` : '';

const LEA = { userName: 'Léa Moreau', userId: '1ea0a0a0', nameAsked: true };
const HUGO = { userName: 'Hugo Lefèvre', userId: '4060f000', nameAsked: true };

let teamProcess: ChildProcess | null = null;
let host = '';
let tokens: string[] = [];
let dir = '';

async function freePort(): Promise<number> {
  const base = Number(process.env.ESCOUADE_PORT_BASE ?? 0);
  if (base) return base + 8;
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
  if (!hasTestTeam(TEAM_SERVER)) {
    execFileSync('cargo', ['build', '-p', 'escouade-team-server', '--features', 'test-support'], {
      cwd: path.join(ROOT, 'src-tauri'),
      stdio: 'inherit',
    });
  }
  dir = fs.mkdtempSync(path.join(process.env.TEMP ?? process.env.TMPDIR ?? '/tmp', 'team-servers-'));
  // Three teams' first tokens (Acme, Bureau d'études, Lab), the base made by the first.
  tokens = [0, 1, 2].map(() => /^\s{4}(\S+)\s*$/m.exec(execFileSync(TEAM_SERVER, ['test-team', '--data', dir], { encoding: 'utf8' }))![1]);
  host = `127.0.0.1:${await freePort()}`;
  teamProcess = spawn(TEAM_SERVER, ['serve', '--data', dir, '--listen', host], { stdio: 'ignore' });
  for (let i = 0; i < 100; i++) {
    try {
      if ((await fetch(`http://${host}/healthz`)).ok) return;
    } catch {
      // Not up yet.
    }
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`escouade-team-server did not answer on ${host}`);
});

test.afterAll(async () => {
  if (teamProcess?.pid) {
    const gone = new Promise((r) => teamProcess!.once('exit', r));
    if (process.platform === 'win32') {
      try {
        execFileSync('taskkill', ['/PID', String(teamProcess.pid), '/T', '/F'], { stdio: 'ignore' });
      } catch {
        // Already gone.
      }
    } else teamProcess.kill();
    await Promise.race([gone, new Promise((r) => setTimeout(r, 5000))]);
  }
  if (dir) fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
});

test.use({ runServer: true, appEnv: { ESCOUADE_TEAMS_EVERY_MS: '800' }, preStart: { run: () => LEA } });

/** A command of a window's own core. */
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

async function shot(page: Page, name: string, what?: Locator) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  await page.mouse.move(1, 1);
  for (const theme of ['dark', 'light']) {
    await page.evaluate((th) => (document.documentElement.dataset.theme = th), theme);
    await page.waitForTimeout(150);
    const file = path.join(SHOTS, `${name}${theme === 'light' ? '-clair' : ''}${SIZE}.png`);
    await (what ?? page).screenshot({ path: file, animations: 'disabled' });
  }
  await page.evaluate(() => delete document.documentElement.dataset.theme);
}

interface TeamRead {
  id: string;
  name: string;
  joined: boolean;
  invitations: { ready: boolean }[];
}

test('a team server with two teams and a request waiting, and an execution server, in one list', async ({ app }) => {
  test.setTimeout(420_000);
  const { page } = app;

  // Hugo, a second app, makes Lab and invites Léa.
  const hugoData = path.join(app.root, 'hugo-data');
  fs.mkdirSync(hugoData);
  const settings = JSON.parse(fs.readFileSync(path.join(app.data, 'settings.json'), 'utf8'));
  fs.writeFileSync(path.join(hugoData, 'settings.json'), JSON.stringify({ ...settings, ...HUGO }));
  const hugo = await app.second(hugoData);
  const lab = await ipc<{ team: TeamRead }>(hugo, 'team_create', {
    server: host,
    token: tokens[2],
    name: 'Lab',
    escrowPublic: null,
    escrowHolder: null,
  });
  const invite = await ipc<{ url: string }>(hugo, 'team_invite', { team: lab.team.id, role: 'member', hours: 24 });
  // The invitation registered on the server by Hugo's device, before Léa uses it.
  await expect
    .poll(async () => (await ipc<TeamRead[]>(hugo, 'team_list')).find((t) => t.id === lab.team.id)?.invitations[0]?.ready, {
      timeout: 60_000,
    })
    .toBe(true);

  // Léa: Acme and Bureau d'études, an administrator of both; then her request to enter Lab, waiting.
  for (const [i, name] of [
    [0, 'Acme'],
    [1, 'Bureau d’études'],
  ] as const)
    await ipc(page, 'team_create', { server: host, token: tokens[i], name, escrowPublic: null, escrowHolder: null });
  const waiting = await ipc<TeamRead>(page, 'team_join', { link: invite.url, name: 'Lab' });
  expect(waiting.joined).toBe(false);

  // Travail, an execution server known by its https address; the window stays on this computer.
  await knownOverHttps(page, app.run!, 'Travail', { open: false });

  // Réglages › Serveurs: « Ajouter un serveur » at its head, then the two blocks.
  const dialog = await openSettingsPage(page, 'Serveurs');
  await expect(dialog.getByRole('heading', { name: 'Serveurs', level: 1 })).toBeVisible();
  await expect(dialog.getByText('Les serveurs d’équipe et d’exécution que ce poste connaît.')).toBeVisible();
  await expect(dialog.getByTestId('servers-add')).toHaveText('Ajouter un serveur');

  const teamBlock = dialog.getByTestId('team-servers-group');
  await expect(teamBlock.getByRole('heading', { name: 'Serveurs d’équipe' })).toBeVisible();
  const server = teamServer(dialog, host);
  await expect(server).toContainText('Connecté', { timeout: 30_000 });
  await expect(server).toContainText('Serveur d’équipe · 2 équipes sur ce poste');
  const rows = server.getByTestId('server-team');
  await expect(rows).toHaveCount(2);
  await expect(rows.nth(0)).toContainText('Acme');
  await expect(rows.nth(0)).toContainText('Administrateur · 1 membre');
  await expect(rows.nth(1)).toContainText('Bureau d’études');
  await expect(rows.nth(0).getByRole('button', { name: 'Ouvrir' })).toBeVisible();
  const request = server.getByTestId('server-request');
  await expect(request).toHaveCount(1);
  await expect(request).toContainText('Lab');
  await expect(request).toContainText('En attente');
  await expect(request).toContainText('Ta demande attend un administrateur');
  await expect(server.getByRole('button', { name: 'Créer une équipe' })).toBeVisible();
  await expect(server.getByRole('button', { name: 'Rejoindre avec un code' })).toBeVisible();

  const runBlock = dialog.getByTestId('servers-group');
  await expect(runBlock.getByRole('heading', { name: 'Serveurs d’exécution' })).toBeVisible();
  const travail = runBlock.getByTestId('server-row');
  await expect(travail).toHaveCount(1);
  await expect(travail).toContainText('Travail');
  await expect(travail).toContainText(app.run!.url);
  // One list: the team servers first, then the execution servers.
  expect(
    await teamBlock.evaluate(
      (a, b) => !!(a.compareDocumentPosition(b as Node) & Node.DOCUMENT_POSITION_FOLLOWING),
      await runBlock.elementHandle(),
    ),
  ).toBe(true);
  // Nothing goes out of the page at this size.
  const panel = dialog.locator('#settings-panel');
  expect(await panel.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
  await shot(page, 'serveurs', dialog);

  // « Ouvrir » on a team: its window.
  await rows.nth(1).getByRole('button', { name: 'Ouvrir' }).click();
  await expect(page.getByRole('dialog', { name: 'Bureau d’études' })).toBeVisible();
  // « Toutes les équipes »: back to Réglages › Serveurs.
  await page.getByRole('dialog', { name: 'Bureau d’études' }).getByRole('button', { name: 'Toutes les équipes' }).click();
  await expect(teamServer(dialog, host)).toBeVisible();

  // « Rejoindre avec un code », in place, its crumb through the server.
  await teamServer(dialog, host).getByRole('button', { name: 'Rejoindre avec un code' }).click();
  await expect(dialog.getByRole('heading', { name: 'Rejoindre avec un code', level: 1 })).toBeVisible();
  await expect(dialog.getByTestId('join-back')).toContainText(host);
  await expect(dialog.getByTestId('join-code-field')).toBeFocused();
  await shot(page, 'rejoindre', dialog);
  await dialog.getByTestId('join-back').click();
  await expect(teamServer(dialog, host)).toBeVisible();

  // The keychain keeps nothing of the test.
  for (const p of [page, hugo]) for (const t of await ipc<TeamRead[]>(p, 'team_list')) await ipc(p, 'team_forget', { team: t.id });
});
