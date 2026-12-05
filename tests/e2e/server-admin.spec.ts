// The server without a terminal (ESC-1): the desktop app on an `escouade-server` (its debug build) through the fake
// `ssh`. Once paired, nothing more on the server's command line: Réglages › Général of its space says its state and the
// end of its log; Réglages › Appareils makes a code for a new device after a confirmation, the device pairs with it, and
// is removed after a confirmation; each gesture is in the server's journal (server-admin.jsonl) and its log. At both
// sizes and at 1028 × 779 (ESCOUADE_E2E_VIEWPORT).
//
// With ESCOUADE_E2E_SHOTS=<folder>, the screens are captured there, dark and light, at the window's size.

import fs from 'node:fs';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { expect, openSettingsPage, test } from './fixture';
import { firstAnswer } from './server';

const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const SIZE = process.env.ESCOUADE_E2E_VIEWPORT ? `-${process.env.ESCOUADE_E2E_VIEWPORT.split('x')[0]}` : '';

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

test.use({ sshServer: true });

test('the server without a terminal: its state, its log, a code, a device paired then removed, each gesture journaled', async ({ app }) => {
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

  // Réglages › Général of the space: its state and the end of its log.
  const general = await openSettingsPage(page, 'Général');
  const state = general.getByTestId('server-state');
  await expect(state).toContainText('État de Travail', { timeout: 30_000 });
  await expect(state).toContainText('En marche depuis le');
  await expect(state).toContainText('API : ');
  await expect(state).toContainText('1 appareil appairé');
  const logs = general.getByTestId('server-logs');
  await expect(logs.getByTestId('server-log')).toContainText('ready: remote API', { timeout: 30_000 });
  await state.scrollIntoViewIfNeeded();
  await shot(page, 'serveur-etat');
  await page.keyboard.press('Escape');

  // Réglages › Appareils: a code for a new device, after a confirmation.
  const devices = await openSettingsPage(page, 'Appareils');
  await devices.getByRole('button', { name: 'Créer un code' }).click();
  const ask = devices.getByRole('alertdialog', { name: 'Créer un code d’appairage ?' });
  await expect(ask).toContainText('Il remplace le code en attente.');
  await shot(page, 'serveur-code-confirmer');
  await ask.getByRole('button', { name: 'Créer le code' }).click();
  const shown = devices.getByTestId('device-code');
  await expect(shown).toContainText(/Code : [A-Z2-9]{4}-?[A-Z2-9]{4} · valable jusqu’à/, { timeout: 30_000 });
  const typed = /([A-Z2-9]{4}-?[A-Z2-9]{4})/.exec((await shown.textContent()) ?? '')?.[1];
  expect(typed).toBeTruthy();

  // A new device pairs with it, as « Se connecter à un serveur » would on another computer.
  const paired = await firstAnswer(`ws://127.0.0.1:${ssh.server.port}/remote`, { t: 'pair', code: typed, name: 'Tablette' });
  expect(paired.t).toBe('paired');
  await page.keyboard.press('Escape');

  // Then removed, after a confirmation.
  const again = await openSettingsPage(page, 'Appareils');
  const row = again.getByTestId('device-row').filter({ hasText: 'Tablette' });
  await expect(row).toBeVisible({ timeout: 30_000 });
  await row.getByRole('button', { name: 'Retirer' }).click();
  const confirm = again.getByRole('alertdialog', { name: /^Retirer Tablette de Travail/ });
  await shot(page, 'serveur-retirer');
  await confirm.getByRole('button', { name: 'Retirer' }).click();
  await expect(again.getByTestId('device-row').filter({ hasText: 'Tablette' })).toHaveCount(0, { timeout: 30_000 });
  await page.keyboard.press('Escape');

  // Each gesture journaled, with who asked and never the code; and said in the server's log, read from Escouade.
  const journal = path.join(ssh.server.data, 'server-admin.jsonl');
  await expect
    .poll(() => (fs.existsSync(journal) ? fs.readFileSync(journal, 'utf8') : ''), { timeout: 20_000 })
    .toContain('"event":"revoke"');
  const lines = fs.readFileSync(journal, 'utf8');
  expect(lines).toContain('"event":"pair-code"');
  expect(lines).toContain('"name":"Tablette"');
  expect(lines).not.toContain(typed!);
  const later = await openSettingsPage(page, 'Général');
  await later.getByTestId('server-logs').getByRole('button', { name: 'Actualiser' }).click();
  await expect(later.getByTestId('server-log')).toContainText('server admin: revoke', { timeout: 30_000 });
  await later.getByTestId('server-logs').scrollIntoViewIfNeeded();
  await shot(page, 'serveur-journal');
});
