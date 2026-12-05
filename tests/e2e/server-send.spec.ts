// « Envoyer sur un serveur… » (ESC-8, docs/REMOTE.md « Envoyer un projet sur un serveur »), on an `escouade-server`
// reached through the fake `ssh` (tests/fixtures/fake-ssh.mjs), as ESC-537's e2e. A project of this computer with an
// `origin` (an https address of no one, which the server's git sends to a bare copy of the test's: ESCOUADE_CLONE_CONFIG)
// and two tickets: from the project's menu, its commit not pushed said with « Pousser d'abord », then sent with its
// Kanban, « Déplacer ». The server clones it on its branch with its settings; the tickets arrive by the remote API (no file
// of tickets in the repository), marked « Sur Travail » here, where they no longer start. Then « Ouvrir sur Travail »: the
// server's Kanban has them, and its autopilot starts the first on the server (the fake `claude`). « Déjà sur Travail »
// after. Journaled in the server's data. At both sizes (ESCOUADE_E2E_VIEWPORT=1028x779).

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { addProject, expect, openSettingsPage, test } from './fixture';

const ORIGIN = 'https://git.example.invalid/acme/demo-api.git';
// The bare copy the server clones from, in place of ORIGIN (its git alone is told so, a debug build only).
const forge = fs.mkdtempSync(path.join(os.tmpdir(), 'esc8-'));
const bare = path.join(forge, 'demo-api.git').replace(/\\/g, '/');

test.use({ sshServer: true, appEnv: { ESCOUADE_CLONE_CONFIG: `url.${bare}.insteadOf=${ORIGIN}` } });

const git = (cwd: string, ...args: string[]) => execFileSync('git', args, { cwd, encoding: 'utf8' });

/** « Se connecter à un serveur »: the host `travail`, the code got over SSH, the space « Travail »; the window on it. */
async function connect(page: Page) {
  const settings = await openSettingsPage(page, 'Serveurs');
  await settings.getByTestId('servers-connect').click();
  const dialog = page.getByRole('dialog', { name: 'Se connecter à un serveur' });
  await dialog.getByRole('radio').first().click();
  await dialog.getByRole('button', { name: /^Se connecter/ }).click();
  await expect(dialog.getByText('Appairer ce poste à travail')).toBeVisible({ timeout: 30_000 });
  await dialog.getByTestId('pair-over-ssh').click();
  const code = dialog.getByRole('group', { name: 'Code d’appairage, 8 caractères' });
  await expect(code.getByRole('textbox').last()).not.toHaveValue('', { timeout: 30_000 });
  await dialog.getByRole('textbox', { name: 'Nom de l’espace' }).fill('Travail');
  await dialog.getByRole('button', { name: /^Appairer/ }).click();
  await expect(page.getByTestId('title-machine')).toContainText('Travail', { timeout: 60_000 });
}

/** The window on a space, by the switcher of the title bar. */
async function goTo(page: Page, space: RegExp) {
  await page.getByTestId('title-machine').click();
  await page.getByRole('option', { name: space }).click();
}

async function board(page: Page) {
  await page.getByRole('button', { name: /^Kanban/ }).click();
  await expect(page.getByRole('region', { name: 'À faire' })).toBeVisible({ timeout: 30_000 });
}

async function newTicket(page: Page, title: string) {
  await page.getByRole('button', { name: 'Nouveau ticket' }).click();
  const form = page.getByRole('dialog', { name: 'Nouveau ticket' });
  await form.getByRole('textbox', { name: 'Titre du ticket' }).fill(title);
  await form.getByRole('button', { name: 'Ajouter', exact: true }).click();
  await expect(form).toBeHidden();
}

/** The dialog « Envoyer … sur un serveur », from the project's menu in the title bar. */
async function openSend(page: Page) {
  await page.getByRole('button', { name: 'Menu du projet demo-api' }).click();
  await page.getByRole('menuitem', { name: /Envoyer sur un serveur…/ }).click();
  const dialog = page.getByTestId('send-server');
  await expect(dialog).toBeVisible();
  return dialog;
}

test('sends a project of this computer and its Kanban to a server: cloned there, the tickets moved, started by its autopilot', async ({
  app,
}) => {
  test.setTimeout(300_000);
  const ssh = app.ssh!;
  const { page } = app;
  // The repository's origin: pushed to the bare copy, then a commit not pushed.
  git(forge, 'clone', '-q', '--bare', app.repo, bare);
  git(app.repo, 'config', `url.${bare}.insteadOf`, ORIGIN);
  git(app.repo, 'remote', 'add', 'origin', ORIGIN);
  git(app.repo, 'push', '-q', '-u', 'origin', 'main');
  fs.writeFileSync(path.join(app.repo, 'src', 'factures.ts'), 'export const total = 0;\n');
  git(app.repo, 'add', '-A');
  git(app.repo, 'commit', '-qm', 'feat: factures');

  // A server known, the window back on this computer.
  await connect(page);
  await goTo(page, /^Ce poste,/);
  await expect(page.getByTestId('title-machine')).toContainText('Ce poste', { timeout: 30_000 });

  // The project on this computer, its autopilot off, two tickets waiting.
  await addProject(page, app.repo, { firstAgent: false });
  await board(page);
  await page.getByRole('switch', { name: 'Pilote auto' }).click();
  await expect(page.getByRole('switch', { name: 'Pilote auto' })).toHaveAttribute('aria-checked', 'false');
  await newTicket(page, 'Exporter les factures');
  await newTicket(page, 'Relancer les impayés');
  const todo = page.getByRole('region', { name: 'À faire' });
  await expect(todo.getByRole('button', { name: /DEM-1 Exporter les factures/ })).toBeVisible();
  await expect(todo.getByRole('button', { name: /DEM-2 Relancer les impayés/ })).toBeVisible();

  // « Envoyer sur un serveur… »: what is not pushed said, « Pousser d'abord ».
  let dialog = await openSend(page);
  await expect(dialog).toContainText('Travail');
  await expect(dialog).toContainText(ORIGIN, { timeout: 30_000 });
  const unpushed = dialog.getByTestId('send-unpushed');
  await expect(unpushed).toContainText('1 commit pas poussé');
  await unpushed.getByRole('button', { name: 'Pousser d’abord' }).click();
  await expect(dialog.getByTestId('send-unpushed')).toHaveCount(0, { timeout: 30_000 });
  expect(git(bare, 'log', '--oneline', 'main')).toContain('feat: factures');
  await expect(dialog.getByTestId('send-not-following')).toContainText('les comptes et les secrets');
  await expect(dialog.getByRole('radio', { name: 'Déplacer' })).toBeChecked();
  await dialog.getByTestId('send-go').click();
  await expect(dialog).toContainText('Envoyé sur Travail', { timeout: 90_000 });
  await expect(dialog).toContainText('2 tickets créés');

  // Here: « Sur Travail », not started again by the autopilot nor « Lancer ».
  const sent = todo.locator('[data-sent-mark]');
  await expect(sent).toHaveCount(2);
  await expect(sent.first()).toContainText('Sur Travail');

  // On the server: its clone on `main` with the last commit, no file of tickets in it; journaled.
  const journal = () =>
    fs
      .readFileSync(path.join(ssh.server.data, 'received-projects.jsonl'), 'utf8')
      .trim()
      .split('\n')
      .map((l) => JSON.parse(l));
  const made = journal().find((e) => e.event === 'project');
  expect(made.what.origin).toBe(ORIGIN);
  expect(made.who).toBeTruthy();
  expect(journal().some((e) => e.event === 'board' && e.what.made === 2)).toBe(true);
  const clones = fs
    .readdirSync(app.root)
    .map((d) => path.join(app.root, d))
    .filter((d) => d !== app.repo && path.basename(d).startsWith('demo-api') && fs.existsSync(path.join(d, '.git')));
  expect(clones).toHaveLength(1);
  expect(git(clones[0], 'log', '--oneline', '-1')).toContain('feat: factures');
  expect(git(clones[0], 'remote', 'get-url', 'origin').trim()).toBe(ORIGIN);
  expect(fs.existsSync(path.join(clones[0], '.escouade', 'tickets'))).toBe(false);
  expect(fs.existsSync(path.join(app.repo, '.escouade', 'tickets'))).toBe(false);

  // « Ouvrir sur Travail »: the server's Kanban has them; its autopilot (off, as here) switched on starts the first there.
  await dialog.getByRole('button', { name: 'Ouvrir sur Travail' }).click();
  await expect(page.getByTestId('title-machine')).toContainText('Travail', { timeout: 30_000 });
  await board(page);
  const there = page.getByRole('region', { name: 'À faire' });
  await expect(there.getByRole('button', { name: /DEM-1 Exporter les factures/ })).toBeVisible({ timeout: 30_000 });
  await expect(there.locator('[data-sent-mark]')).toHaveCount(0);
  await page.getByRole('switch', { name: 'Pilote auto' }).click();
  const doing = page.getByRole('region', { name: 'En cours' });
  await expect(doing.getByRole('button', { name: /DEM-1 Exporter les factures/ })).toBeVisible({ timeout: 60_000 });

  // Back here: « Déjà sur Travail », « L'ouvrir » or the Kanban only.
  await goTo(page, /^Ce poste,/);
  await expect(page.getByTestId('title-machine')).toContainText('Ce poste', { timeout: 30_000 });
  dialog = await openSend(page);
  await expect(dialog.getByTestId('send-already')).toContainText('Déjà sur Travail', { timeout: 30_000 });
  await expect(dialog.getByRole('button', { name: 'L’ouvrir' })).toBeVisible();
  await page.keyboard.press('Escape');
  // Nothing of it ran on this computer: the tickets still « À faire », marked.
  await expect(dialog).toBeHidden();
  await board(page);
  await expect(todo.locator('[data-sent-mark]')).toHaveCount(2);
  await expect(page.getByRole('region', { name: 'En cours' }).getByRole('button', { name: /DEM-1/ })).toHaveCount(0);
});
