// The server enters the team as a machine, and its team's Overseer, without a terminal (ESC-34): a real
// `escouade-team-server` started by the test, Alice's app (a second app) makes the team and shows « Inscrire une machine
// de l'équipe »; the window, paired to an `escouade-server` (its debug build, through the fake `ssh`), types that code in
// Réglages › Général › « L'équipe de Travail » of the server's space, confirms, and shows the six words of the machine's
// request; Alice lets it in with those words. Then Réglages › Overseer › « Overseer d'équipe de Travail »: turned on,
// stopped, turned off, each confirmed, what it does read from the server. Every gesture is in the server's journal, never
// the code nor the words. At both sizes and at 1028 × 779 (ESCOUADE_E2E_VIEWPORT).
//
// Its team server's port: the worktree's `ESCOUADE_PORT_BASE` + 9 (the specs run one at a time), else one the system
// gives. With ESCOUADE_E2E_SHOTS=<folder>, the screens are captured there, dark and light.

import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import { expect, openSettingsPage, test } from './fixture';
import { letIn } from './team-admit';
import { openTeam } from './team-window';
import { hasTestTeam } from './team-server-bin';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const TEAM_SERVER = path.join(ROOT, 'src-tauri', 'target', 'debug', `escouade-team-server${process.platform === 'win32' ? '.exe' : ''}`);
const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const SIZE = process.env.ESCOUADE_E2E_VIEWPORT ? `-${process.env.ESCOUADE_E2E_VIEWPORT.split('x')[0]}` : '';

const ALICE = { userName: 'Alice Martin', userId: 'a91f03c2', nameAsked: true };

let teamServer: ChildProcess | null = null;
let host = '';
let token = '';
let dir = '';

async function freePort(): Promise<number> {
  const base = Number(process.env.ESCOUADE_PORT_BASE ?? 0);
  if (base) return base + 9;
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
  dir = fs.mkdtempSync(path.join(process.env.TEMP ?? process.env.TMPDIR ?? '/tmp', 'server-team-'));
  const out = execFileSync(TEAM_SERVER, ['test-team', '--data', dir], { encoding: 'utf8' });
  token = /^\s{4}(\S+)\s*$/m.exec(out)![1];
  host = `127.0.0.1:${await freePort()}`;
  teamServer = spawn(TEAM_SERVER, ['serve', '--data', dir, '--listen', host], { stdio: 'ignore' });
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
  if (teamServer?.pid) {
    const gone = new Promise((r) => teamServer!.once('exit', r));
    if (process.platform === 'win32') {
      try {
        execFileSync('taskkill', ['/PID', String(teamServer.pid), '/T', '/F'], { stdio: 'ignore' });
      } catch {
        // Already gone.
      }
    } else teamServer.kill();
    await Promise.race([gone, new Promise((r) => setTimeout(r, 5000))]);
  }
  if (dir) fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
});

// The server's env is the app's (fixture): its teams read often, its team's Overseer looks every second. The server of
// the tests is a copy of the desktop app run as a server: `ESCOUADE_TEAM_MACHINE` makes it a machine, as
// `escouade-server` is (a build of development only; the windows of the test have no Overseer of a team turned on).
test.use({
  sshServer: true,
  appEnv: { ESCOUADE_TEAMS_EVERY_MS: '800', ESCOUADE_TEAM_OVERSEER_EVERY_MS: '1000', ESCOUADE_TEAM_MACHINE: '1' },
});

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

async function shot(page: Page, name: string, what?: ReturnType<Page['locator']>) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  for (const theme of ['dark', 'light']) {
    await page.evaluate((th) => (document.documentElement.dataset.theme = th), theme);
    await page.waitForTimeout(150);
    const file = path.join(SHOTS, `${name}${theme === 'light' ? '-clair' : ''}${SIZE}.png`);
    await (what ?? page).screenshot({ path: file, animations: 'disabled' });
  }
  await page.evaluate(() => delete document.documentElement.dataset.theme);
}

test('the server enters the team as a machine and its team’s Overseer turns on, stops and off, from Escouade', async ({ app }) => {
  test.setTimeout(420_000);
  const ssh = app.ssh!;
  const { page } = app;

  // Alice, a second app, makes the team.
  const aliceData = path.join(app.root, 'alice-data');
  fs.mkdirSync(aliceData);
  const settings = JSON.parse(fs.readFileSync(path.join(app.data, 'settings.json'), 'utf8'));
  fs.writeFileSync(path.join(aliceData, 'settings.json'), JSON.stringify({ ...settings, ...ALICE }));
  const alice = await app.second(aliceData);
  await alice.setViewportSize({ width: 1024, height: 728 });
  await ipc(alice, 'team_create', { server: host, token, name: 'ACME', escrowPublic: null, escrowHolder: null });

  // The window, paired to « Travail » (the setup, the last gesture in its terminal).
  const servers = await openSettingsPage(page, 'Serveurs');
  await servers.getByTestId('servers-connect').click();
  const dialog = page.getByRole('dialog', { name: 'Se connecter à un serveur' });
  await dialog.getByRole('radio').first().click();
  await dialog.getByRole('button', { name: /^Se connecter/ }).click();
  await expect(dialog.getByText('Appairer ce poste à travail')).toBeVisible({ timeout: 30_000 });
  await dialog.getByTestId('pair-over-ssh').click();
  const pairCode = dialog.getByRole('group', { name: 'Code d’appairage, 8 caractères' });
  await expect(pairCode.getByRole('textbox').last()).not.toHaveValue('', { timeout: 30_000 });
  await dialog.getByRole('textbox', { name: 'Nom de l’espace' }).fill('Travail');
  await dialog.getByRole('button', { name: /^Appairer/ }).click();
  await expect(page.getByTestId('title-machine')).toContainText('Travail', { timeout: 60_000 });

  // Alice, in the team's window: « Inscrire une machine de l'équipe » shows the code.
  await openTeam(alice);
  const machines = alice.getByRole('region', { name: 'ACME' }).getByRole('group', { name: 'Machines de l’équipe' });
  await machines.getByRole('button', { name: 'Inscrire une machine de l’équipe' }).click();
  const code = (await alice.getByTestId('machine-code').textContent())!.trim();
  expect(code).toMatch(/^[0-9A-Z]{5}-[0-9A-Z]{5}$/);

  // The window, on the server's space: Réglages › Général › « L'équipe de Travail ».
  const general = await openSettingsPage(page, 'Général');
  const team = general.getByTestId('server-team');
  await expect(team).toContainText('L’équipe de Travail', { timeout: 30_000 });
  await team.getByRole('textbox', { name: 'Serveur d’équipe' }).fill(host);
  await team.getByRole('textbox', { name: 'Code' }).fill(code);
  await team.getByRole('textbox', { name: 'Nom de l’équipe sur ce serveur' }).fill('ACME');
  await team.getByRole('button', { name: 'Entrer dans l’équipe…' }).click();
  const confirm = team.getByRole('alertdialog', { name: 'Faire entrer Travail dans l’équipe ?' });
  await expect(confirm).toContainText(host);
  await team.scrollIntoViewIfNeeded();
  await shot(page, 'serveur-equipe-confirmer');
  await confirm.getByRole('button', { name: 'Entrer' }).click();

  // The server plays the code while Alice's window steps the PAKE; the window shows the six words of its request.
  await expect(alice.getByText(/Compare les six mots affichés par la machine/)).toBeVisible({ timeout: 60_000 });
  const shown = team.getByTestId('server-team-words');
  await expect(shown).toContainText('Demande envoyée à l’équipe « ACME ».', { timeout: 60_000 });
  const words = ((await shown.locator('.six').textContent()) ?? '').trim().split(/\s+/);
  expect(words).toHaveLength(6);
  await shot(page, 'serveur-equipe-mots', team);
  // Alice compares them with her screen's, and lets it in.
  await letIn(alice, words);
  await alice.keyboard.press('Escape');
  await page.keyboard.press('Escape');

  // Réglages › Overseer › « Overseer d'équipe de Travail »: off, then turned on after a confirmation.
  const overseerPage = await openSettingsPage(page, 'Overseer');
  const overseer = overseerPage.getByTestId('server-team-overseer');
  await expect(overseer).toContainText('Overseer d’équipe de Travail', { timeout: 30_000 });
  await expect(overseer.getByTestId('team-overseer-state')).toHaveText('Éteint');
  await overseer.getByRole('button', { name: 'Allumer…' }).click();
  const on = overseer.getByRole('alertdialog', { name: 'Allumer l’Overseer d’équipe sur Travail ?' });
  await expect(on).toContainText('haiku');
  await overseer.scrollIntoViewIfNeeded();
  await shot(page, 'serveur-overseer-allumer');
  await on.getByRole('button', { name: 'Allumer' }).click();
  await expect(overseer.getByTestId('team-overseer-state')).toHaveText('Allumé', { timeout: 30_000 });
  // What it does, as the server says it at its pass: the team, as a machine of the team (the role of service).
  const said = overseer.getByTestId('team-overseer-text');
  await expect(said).toContainText('Overseer d’équipe : allumé.');
  await expect(said).toContainText('ACME', { timeout: 60_000 });
  await expect(said).not.toContainText('n’est pas une machine de l’équipe');
  await expect(said).not.toContainText('escouade-server');
  await shot(page, 'serveur-overseer-allume', overseer);

  // Stopped without the server, then off: each confirmed.
  await overseer.getByRole('button', { name: 'Arrêter…' }).click();
  await overseer.getByRole('alertdialog', { name: 'Arrêter l’Overseer d’équipe ?' }).getByRole('button', { name: 'Arrêter' }).click();
  await expect(overseer.getByTestId('team-overseer-state')).toHaveText('Arrêté', { timeout: 30_000 });
  await overseer.getByRole('button', { name: 'Éteindre…' }).click();
  await overseer.getByRole('alertdialog', { name: 'Éteindre l’Overseer d’équipe ?' }).getByRole('button', { name: 'Éteindre' }).click();
  await expect(overseer.getByTestId('team-overseer-state')).toHaveText('Éteint', { timeout: 30_000 });
  await expect(overseer.getByRole('button', { name: 'Allumer…' })).toBeVisible();

  // The server's own setting, as `escouade-server team overseer` writes it; every gesture journaled, never the code nor
  // the words.
  const config = JSON.parse(fs.readFileSync(path.join(ssh.server.data, 'teams', 'overseer.json'), 'utf8'));
  expect(config).toMatchObject({ enabled: false, stopped: true });
  const journal = fs.readFileSync(path.join(ssh.server.data, 'server-admin.jsonl'), 'utf8');
  for (const event of ['team-pair', 'team-pair-answer', 'team-overseer']) expect(journal).toContain(`"event":"${event}"`);
  expect(journal).toContain('"team":"ACME"');
  expect(journal).not.toContain(code);
  expect(journal).not.toContain(words.join(' '));
  expect(journal.split('\n').filter((l) => l.includes('"event":"team-overseer"'))).toHaveLength(3);
});
