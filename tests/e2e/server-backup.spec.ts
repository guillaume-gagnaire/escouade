// The server backed up without a terminal (ESC-35): the desktop app on an `escouade-server` (its debug build) through
// the fake `ssh`. Once paired, Réglages › Général of its space backs it up while it runs: a passphrase typed twice, the
// confirmation, the file chosen on this computer (the dialog « Enregistrer sous » answered in the page); the archive
// comes through the space's connection and is sealed here, never written on the server; the server journals who asked.
// « Ouvrir une sauvegarde… » opens it again into its `tar.gz`, which holds the server's state. At both sizes and at
// 1028 × 779 (ESCOUADE_E2E_VIEWPORT).
//
// With ESCOUADE_E2E_SHOTS=<folder>, the screens are captured there, dark and light, at the window's size.

import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import type { Page } from '@playwright/test';
import { expect, openSettingsPage, test } from './fixture';

const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const SIZE = process.env.ESCOUADE_E2E_VIEWPORT ? `-${process.env.ESCOUADE_E2E_VIEWPORT.split('x')[0]}` : '';
const PASSPHRASE = 'une phrase de passe assez longue';

async function shot(page: Page, name: string) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  for (const theme of ['dark', 'light']) {
    await page.evaluate((th) => (document.documentElement.dataset.theme = th), theme);
    await page.waitForTimeout(150);
    await page.screenshot({ path: path.join(SHOTS, `${name}${theme === 'light' ? '-clair' : ''}${SIZE}.png`), animations: 'disabled' });
  }
  await page.evaluate(() => delete document.documentElement.dataset.theme);
}

/**
 * The system's dialogs answered in the page, on the `fetch` of Tauri's IPC (as project-tile.spec.ts does), one answer
 * per call and per kind: no native window opens.
 */
async function dialogsAnswer(page: Page, answers: { open: string[]; save: string[] }) {
  await page.evaluate((given) => {
    const left = { open: [...given.open], save: [...given.save] };
    const fetch = window.fetch.bind(window);
    window.fetch = (input, init) => {
      const command = decodeURIComponent(String(input instanceof Request ? input.url : input));
      const kind = command.includes('plugin:dialog|save') ? 'save' : command.includes('plugin:dialog|open') ? 'open' : null;
      if (kind)
        return Promise.resolve(
          new Response(JSON.stringify(left[kind].shift() ?? null), {
            headers: { 'Content-Type': 'application/json', 'Tauri-Response': 'ok' },
          }),
        );
      return fetch(input, init);
    };
  }, answers);
}

test.use({ sshServer: true });

test('the server backed up from this computer while it runs, sealed here, journaled, then opened again', async ({ app }, testInfo) => {
  test.setTimeout(240_000);
  const ssh = app.ssh!;
  const { page } = app;

  // Paired to « Travail », its code got over SSH: the setup, the last gesture on the server.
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

  const out = testInfo.outputPath('poste');
  fs.mkdirSync(out, { recursive: true });
  const sealed = path.join(out, 'escouade-travail.escouade-backup');
  const opened = path.join(out, 'escouade-travail.tar.gz');
  await dialogsAnswer(page, { open: [sealed], save: [sealed, opened] });

  // Réglages › Général of the space: « Sauvegarder… », its passphrase twice, then its confirmation.
  const general = await openSettingsPage(page, 'Général');
  const group = general.getByTestId('server-backup');
  await expect(group).toContainText('Sauvegarde de Travail', { timeout: 30_000 });
  await group.scrollIntoViewIfNeeded();
  await group.getByTestId('backup-start').click();
  const form = group.getByRole('alertdialog', { name: 'Sauvegarder Travail' });
  await expect(form).toContainText('Elle contient les comptes connectés et les secrets du serveur.');
  const confirm = form.getByTestId('backup-confirm');
  await expect(confirm).toBeDisabled();
  await form.getByTestId('backup-passphrase').fill(PASSPHRASE);
  await form.getByTestId('backup-again').fill(PASSPHRASE);
  await expect(confirm).toBeEnabled();
  await shot(page, 'serveur-sauvegarde-confirmer');
  await confirm.click();

  const done = group.getByTestId('backup-done');
  await expect(done).toContainText('Sauvegarde enregistrée : ', { timeout: 120_000 });
  await expect(done).toContainText('escouade-travail.escouade-backup');
  await expect(done).toContainText(/\d+ fichiers? archivés?\./);
  await done.scrollIntoViewIfNeeded();
  await shot(page, 'serveur-sauvegarde-faite');

  // Sealed on this computer: its head, nothing beside it, no state of the server in the clear.
  const bytes = fs.readFileSync(sealed);
  expect(bytes.subarray(0, 17).toString()).toBe('ESCOUADE-BACKUP 1');
  expect(fs.existsSync(`${sealed}.part`)).toBe(false);
  expect(bytes.includes(Buffer.from('"projects"'))).toBe(false);
  // Nothing of it on the server.
  expect(fs.existsSync(path.join(ssh.server.data, 'backup-temp'))).toBe(false);

  // Journaled on the server, with who asked.
  const journal = path.join(ssh.server.data, 'server-admin.jsonl');
  await expect
    .poll(() => (fs.existsSync(journal) ? fs.readFileSync(journal, 'utf8') : ''), { timeout: 20_000 })
    .toContain('"event":"backup"');
  const lines = fs
    .readFileSync(journal, 'utf8')
    .trim()
    .split('\n')
    .map((l) => JSON.parse(l) as { event: string; who: string; what: Record<string, unknown> });
  const start = lines.find((l) => l.event === 'backup-start');
  expect(start?.what.projects).toBe(true);
  const end = lines.find((l) => l.event === 'backup');
  expect(end?.who).toBe(start?.who);
  expect(Number(end?.what.sent)).toBeGreaterThan(0);
  expect(fs.readFileSync(journal, 'utf8')).not.toContain(PASSPHRASE);

  // « Ouvrir une sauvegarde… »: the server's archive, its state in it.
  await group.getByTestId('backup-open').click();
  await group.getByTestId('backup-open-passphrase').fill(PASSPHRASE);
  await shot(page, 'serveur-sauvegarde-ouvrir');
  await group.getByTestId('backup-open-passphrase').press('Enter');
  await expect(group.getByTestId('backup-opened')).toContainText('Archive ouverte : ', { timeout: 60_000 });
  const tar = zlib.gunzipSync(fs.readFileSync(opened));
  expect(tar.includes(Buffer.from('state.json'))).toBe(true);
});
