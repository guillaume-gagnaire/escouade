// The window of the team (TU-5, docs/TEAM-UX.md § 1 « L'équipe », direction C) on the real app, against a real
// `escouade-team-server` started by the test. Alice creates ACME and invites Bob; his request makes the pill of the team's
// tile in the rail; the tile opens the window with no project open. In « Membres » she lets him in, makes him an
// administrator and a member again, and is refused when she would leave the team without one. « Réglages » reads the
// team's settings in words, « Projets » lists the team's, « Administration » gathers the costs, the log and the circuit
// breaker. Bob, a member, has no « Administration ». « Avancé » no longer speaks of the team.
//
// The team is made and joined by the backend's commands (the screens of TS-3 are `team.spec.ts`'s). The server's port:
// the worktree's range (`ESCOUADE_PORT_BASE` + 4, as `team-projects.spec.ts`: the specs run one at a time) when the run
// has one, else one the system gives. `ESCOUADE_E2E_SHOTS=design/team-2-3/construit` writes the captures, light and dark,
// named after the window's width.

import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Locator, Page } from '@playwright/test';
import { expect, openSettingsPage, test } from './fixture';
import { openTeam, teamTab } from './team-window';
import { hasTestTeam } from './team-server-bin';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const SERVER = path.join(ROOT, 'src-tauri', 'target', 'debug', `escouade-team-server${process.platform === 'win32' ? '.exe' : ''}`);
const LAST_ADMIN = 'C’est le dernier administrateur de l’équipe : nomme d’abord quelqu’un d’autre administrateur.';

const YAML = `version: 1
enforced:
  permissions:
    modes: [plan, default]
  proxy.exclusions: ["*.acme.fr"]
reasons:
  permissions.modes: "Pas de mode auto sur les projets du client."
`;

let server: ChildProcess | null = null;
let host = '';
let token = '';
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
  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'team-window-'));
  const out = execFileSync(SERVER, ['test-team', '--data', dir], { encoding: 'utf8' });
  token = /^\s{4}(\S+)\s*$/m.exec(out)![1];
  host = `127.0.0.1:${await freePort()}`;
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
});

test.afterAll(async () => {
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
});

test.use({ appEnv: { ESCOUADE_TEAMS_EVERY_MS: '800' } });

const SHOTS = process.env.ESCOUADE_E2E_SHOTS;

/** The window in both themes (ESCOUADE_E2E_SHOTS=<folder>): `equipe-<name>-<width>-<clair|sombre>.png`. */
async function shots(page: Page, name: string) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  // The window's own width when no viewport is forced (1440 by default).
  const width = page.viewportSize()?.width ?? (await page.evaluate(() => window.innerWidth));
  for (const [t, word] of [
    ['light', 'clair'],
    ['dark', 'sombre'],
  ] as const) {
    await page.evaluate((t) => {
      document.documentElement.dataset.theme = t;
      document.documentElement.style.colorScheme = t;
    }, t);
    await page.waitForTimeout(200);
    await page.screenshot({ path: path.join(SHOTS, `equipe-${name}-${width}-${word}.png`), animations: 'disabled' });
  }
  await page.evaluate(() => {
    delete document.documentElement.dataset.theme;
    document.documentElement.style.colorScheme = '';
  });
}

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

/** Nothing of the window goes out of it: no horizontal scroll in the panel of a tab. */
async function fits(dialog: Locator) {
  const panel = dialog.getByRole('tabpanel');
  expect(await panel.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
}

test('the team’s window: its tile and pill, members and roles, settings in words, projects, administration for the administrators', async ({
  app,
}) => {
  test.setTimeout(420_000);
  let page = app.page;

  const created = await ipc<{ team: { id: string } }>(page, 'team_create', {
    server: host,
    token,
    name: 'ACME',
    escrowPublic: null,
    escrowHolder: null,
  });
  const team = created.team.id;
  const invite = await ipc<{ url: string }>(page, 'team_invite', { team, role: 'member', hours: 72 });

  // « Avancé » no longer speaks of the team.
  await page.getByRole('button', { name: 'Réglages (Ctrl+,)' }).click();
  const settings = page.getByRole('dialog', { name: 'Réglages' });
  await openSettingsPage(settings, 'Avancé');
  await expect(settings.getByText('Dossier', { exact: true }).first()).toBeVisible();
  await expect(settings.getByText(/Serveur d’équipe|Ouvrir les équipes/)).toHaveCount(0);
  await page.keyboard.press('Escape');

  // Bob asks to join, from a data folder of his own.
  const bobData = path.join(app.root, 'bob-data');
  fs.mkdirSync(bobData);
  fs.writeFileSync(path.join(bobData, 'settings.json'), fs.readFileSync(path.join(app.data, 'settings.json')));
  page = await app.restartAs(bobData);
  await ipc(page, 'team_join', { link: invite.url, name: 'ACME' });

  // Alice: no project open, the team's tile says his request; it opens the window at « Membres ».
  page = await app.restartAs(app.data);
  const tile = page.getByTestId('team-tile');
  await expect(tile).toHaveAccessibleName('ACME, 1 en attente', { timeout: 60_000 });
  await expect(page.getByTestId('team-tile-count')).toHaveText('1');
  await tile.click();
  const dialog = page.getByRole('dialog', { name: 'ACME' });
  await expect(dialog.getByRole('tab', { name: /^Membres/ })).toHaveAttribute('aria-selected', 'true');
  await expect(dialog.getByRole('tab')).toHaveText(['Membres1', 'Projets', 'Réglages', 'Administration']);
  const request = dialog.getByRole('group', { name: 'Demandes d’entrée' });
  await expect(request).toContainText('Nouveau membre · Membre');
  await expect(dialog.getByTestId('team-member')).toHaveCount(1);
  await expect(dialog.getByTestId('team-member').first()).toContainText('· toi');
  await expect(dialog.getByTestId('team-member').first()).toContainText('· ce poste');
  await fits(dialog);
  await shots(page, 'membres-demande');

  // She lets him in from the window: two cards, the pill goes.
  await request.getByRole('button', { name: 'Faire entrer' }).click();
  await expect(dialog.getByTestId('team-member')).toHaveCount(2, { timeout: 60_000 });
  await expect(dialog.getByRole('region', { name: 'ACME' })).toContainText('2 membres, ');
  await expect(page.getByTestId('team-tile-count')).toHaveCount(0);

  // Bob made an administrator, then a member again: an entry of the journal each time.
  const bob = dialog.getByTestId('team-member').nth(1);
  await bob.getByRole('combobox').selectOption('admin');
  await expect(dialog.getByRole('status')).toContainText('est maintenant Administrateur.', { timeout: 30_000 });
  await expect.poll(async () => (await ipc<{ admins: number }[]>(page, 'team_list'))[0].admins, { timeout: 30_000 }).toBe(2);
  await expect(dialog.getByTestId('team-member').nth(1).getByRole('combobox')).toHaveValue('admin');
  await shots(page, 'membres');
  await dialog.getByTestId('team-member').nth(1).getByRole('combobox').selectOption('member');
  await expect(dialog.getByRole('status')).toContainText('est maintenant Membre.', { timeout: 30_000 });
  await expect.poll(async () => (await ipc<{ admins: number }[]>(page, 'team_list'))[0].admins, { timeout: 30_000 }).toBe(1);
  // The last administrator keeps their role, and the window says why.
  const alice = dialog.getByTestId('team-member').first();
  await alice.getByRole('combobox').selectOption('member');
  await expect(alice.getByRole('alert')).toHaveText(LAST_ADMIN);
  await expect(alice.getByRole('combobox')).toHaveValue('admin');

  // « Réglages », in words: the version and who wrote it, what is imposed with its reason, what waits for this device.
  await ipc(page, 'team_settings_propose', { team, yaml: YAML, note: 'Les modes du contrat.', by: 'Claire Martin' });
  await teamTab(dialog, 'Réglages');
  const read = dialog.getByTestId('team-settings-read');
  await expect(read.getByTestId('team-settings-version')).toContainText('Version 1, écrite par Claire Martin', { timeout: 30_000 });
  const imposed = read.getByRole('region', { name: 'Imposé' });
  await expect(imposed).toContainText('« Pas de mode auto sur les projets du client. » · Claire Martin');
  await expect(read).toContainText('Attend ton accord');
  await expect(read).toContainText('Adresses sans proxy');
  await fits(dialog);
  await shots(page, 'reglages');
  // « Modifier… » opens the full screen in place; « Retour » comes back to the tab.
  await read.getByRole('button', { name: 'Modifier…' }).click();
  await expect(dialog.getByTestId('team-settings-force')).toContainText('Version 1');
  await dialog.getByRole('button', { name: 'Retour' }).click();
  await expect(read).toBeVisible();

  // « Projets »: the team's list, the way to share one of this device's.
  await ipc(page, 'team_project_put', {
    team,
    project: null,
    listed: {
      name: 'facturation',
      color: '',
      logo: null,
      repos: [{ url: 'https://github.com/acme/facturation.git', folder: '' }],
      branch: '',
      access: { kind: 'team' },
      board: '',
    },
  });
  await teamTab(dialog, 'Projets');
  await expect(dialog.getByRole('tabpanel')).toContainText('facturation', { timeout: 30_000 });
  await expect(dialog.getByRole('tabpanel')).toContainText('le bouton « Partager » de sa barre de titre');
  await fits(dialog);
  await shots(page, 'projets');

  // « Administration »: the costs, the log, the circuit breaker, side by side.
  await teamTab(dialog, 'Administration');
  const admin = dialog.getByTestId('team-admin');
  const parts = admin.getByRole('group', { name: 'Parties de l’administration' });
  await expect(parts.getByRole('button', { name: 'Coûts' })).toHaveAttribute('aria-pressed', 'true');
  await expect(admin.getByTestId('team-costs')).toBeVisible({ timeout: 15_000 });
  await fits(dialog);
  await shots(page, 'administration');
  await parts.getByRole('button', { name: 'Journal' }).click();
  await expect(admin.getByTestId('team-audit-machine')).toBeVisible();
  await parts.getByRole('button', { name: 'Coupe-circuit' }).click();
  await expect(admin.getByTestId('team-breakers')).toBeVisible();
  await shots(page, 'administration-coupe-circuit');
  // The keyboard: the arrows move between the tabs.
  await dialog.getByRole('tab', { name: 'Administration' }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(dialog.getByRole('tab', { name: /^Membres/ })).toHaveAttribute('aria-selected', 'true');
  await expect(dialog.getByRole('tab', { name: /^Membres/ })).toBeFocused();
  await page.keyboard.press('Escape');

  // Bob, a member: no « Administration », the roles read; his costs and the breakers in « Réglages ».
  page = await app.restartAs(bobData);
  const mine = await openTeam(page);
  await expect(mine.getByRole('tab')).toHaveText(['Membres', 'Projets', 'Réglages']);
  await expect(mine.getByTestId('team-member')).toHaveCount(2, { timeout: 30_000 });
  await expect(mine.getByRole('combobox')).toHaveCount(0);
  await expect(mine.getByRole('button', { name: 'Inviter…' })).toHaveCount(0);
  await shots(page, 'membres-membre');
  await teamTab(mine, 'Réglages');
  await expect(mine.getByRole('button', { name: /^Tes coûts/ })).toBeVisible();
  await expect(mine.getByRole('button', { name: 'Historique' })).toBeVisible();
  await shots(page, 'reglages-membre');
  await page.keyboard.press('Escape');

  // The keychain keeps nothing of the test.
  await ipc(page, 'team_forget', { team });
  page = await app.restartAs(app.data);
  await ipc(page, 'team_forget', { team });
});
