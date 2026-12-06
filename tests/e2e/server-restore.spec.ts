// A backup restored on a new server without a terminal (ESC-78): the desktop app on an `escouade-server` (its debug
// build) through the fake `ssh`. Paired, the server is backed up from Réglages › Général (ESC-35), then changed (an
// account's file rewritten, another added). « Restaurer une sauvegarde… »: the server says it is new, the passphrase
// and the file confirm it; the blocks opened on this computer go through the space's connection; the server checks
// the archive, writes it apart and stops. Started again (here the test plays Docker's part), it switches, serves, and
// removes the folders of before; this computer reconnects with its token and says what was put back. At both sizes
// and at 1028 × 779 (ESCOUADE_E2E_VIEWPORT).
//
// With ESCOUADE_E2E_SHOTS=<folder>, the screens are captured there, dark and light, at the window's size.

import fs from 'node:fs';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { expect, openSettingsPage, test } from './fixture';
import { startBareServer, type BareServer } from './server';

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

/** The system's dialogs answered in the page, on the `fetch` of Tauri's IPC, one answer per call and per kind. */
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

test('a backup restored on a new server from this computer: checked, written apart, switched at its restart', async ({ app }, testInfo) => {
  test.setTimeout(420_000);
  const ssh = app.ssh!;
  const { page } = app;
  // The server's home (ESCOUADE_BROWSE_HOME): the test's root, its data folder in it.
  const home = path.dirname(ssh.server.data);
  const account = path.join(home, '.claude', 'restore-marker.json');
  fs.mkdirSync(path.dirname(account), { recursive: true });
  fs.writeFileSync(account, '{"compte":"avant"}');

  // Paired to « Travail », its code got over SSH.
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
  await dialogsAnswer(page, { open: [sealed], save: [sealed] });

  // Backed up first (ESC-35).
  const general = await openSettingsPage(page, 'Général');
  const group = general.getByTestId('server-backup');
  await expect(group).toContainText('Sauvegarde de Travail', { timeout: 30_000 });
  await group.scrollIntoViewIfNeeded();
  await group.getByTestId('backup-start').click();
  await group.getByTestId('backup-passphrase').fill(PASSPHRASE);
  await group.getByTestId('backup-again').fill(PASSPHRASE);
  await group.getByTestId('backup-confirm').click();
  await expect(group.getByTestId('backup-done')).toContainText('Sauvegarde enregistrée : ', { timeout: 120_000 });

  // The server changes after its backup: what the restoration must undo.
  fs.writeFileSync(account, '{"compte":"apres"}');
  fs.writeFileSync(path.join(home, '.claude', 'later.txt'), 'later');

  // « Restaurer une sauvegarde… »: a new server (no project, no agent), the passphrase, then the file.
  await group.getByTestId('restore-start').click();
  const form = group.getByRole('alertdialog', { name: 'Restaurer une sauvegarde sur Travail' });
  await expect(form).toContainText('Son état d’avant est gardé jusqu’à ce qu’il redémarre bien', { timeout: 30_000 });
  // Nothing restarts the server of the test by itself: said before the gesture.
  await expect(form.getByTestId('restore-no-supervisor')).toBeVisible();
  const confirm = form.getByTestId('restore-confirm');
  await expect(confirm).toBeDisabled();
  await form.getByTestId('restore-passphrase').fill(PASSPHRASE);
  await form.scrollIntoViewIfNeeded();
  await shot(page, 'serveur-restaurer-confirmer');
  await confirm.click();

  // Checked and written apart, then the server stops for its supervisor.
  await expect(group.getByTestId('restore-restarting')).toContainText('Archive vérifiée et écrite à part', { timeout: 120_000 });
  await shot(page, 'serveur-restaurer-redemarre');
  const stage = `${ssh.server.data}.restore`;
  expect(fs.existsSync(path.join(stage, 'tree'))).toBe(true);
  // Nothing live touched before the restart.
  expect(fs.readFileSync(account, 'utf8')).toBe('{"compte":"apres"}');
  await expect.poll(() => ssh.server.log(), { timeout: 60_000 }).toMatch(/restore: stopping/);

  // Started again, as Docker or systemd would: it switches, serves, and this computer reconnects with its token.
  await ssh.server.stop();
  let again: BareServer | null = null;
  try {
    again = await startBareServer(ssh.program, ssh.server.data, ssh.env, ssh.server.port);
    expect(again.log()).toMatch(/server restore: switched/);
    const done = group.getByTestId('restore-done');
    await expect(done).toContainText('Serveur restauré le', { timeout: 120_000 });
    await expect(done).toContainText('Dossiers et comptes remis : .claude');
    await expect(done).toContainText('« Installer », dans Comptes et harness, les remet.');
    await done.scrollIntoViewIfNeeded();
    await shot(page, 'serveur-restaurer-fait');

    // The backup's state is back, the changes after it gone; the folders of before removed once it served.
    expect(fs.readFileSync(account, 'utf8')).toBe('{"compte":"avant"}');
    expect(fs.existsSync(path.join(home, '.claude', 'later.txt'))).toBe(false);
    await expect.poll(() => fs.existsSync(`${ssh.server.data}.before-restore`) || fs.existsSync(stage), { timeout: 30_000 }).toBe(false);
    await expect(page.getByTestId('title-machine')).toContainText('Travail');

    // Journaled: who asked, the archive checked, the restoration made.
    const journal = fs.readFileSync(path.join(ssh.server.data, 'server-admin.jsonl'), 'utf8');
    const events = journal
      .trim()
      .split('\n')
      .map((l) => JSON.parse(l) as { event: string; who: string });
    const start = events.find((e) => e.event === 'restore-start');
    expect(start).toBeTruthy();
    expect(events.find((e) => e.event === 'restore-ready')?.who).toBe(start?.who);
    expect(events.find((e) => e.event === 'restore')?.who).toBe(start?.who);
    expect(journal).not.toContain(PASSPHRASE);
  } finally {
    await again?.stop();
  }
});
