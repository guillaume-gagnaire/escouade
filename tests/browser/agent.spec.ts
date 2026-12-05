// An agent from the browser's page (BC-3, docs/REMOTE.md « Le client navigateur, BC-3 »), in Chromium and Firefox: a
// project in a folder of the server (« Nouveau projet », the server's folders), an agent of the fake `claude` and its
// answer; a file of this machine attached (the browser's file chooser, its bytes in the page's WebSocket) and read by the
// agent; the files an agent sends, downloaded by the browser, a script and an HTML page with « Télécharger » alone, never
// opened nor navigated to.

import fs from 'node:fs';
import type { Page } from '@playwright/test';
import { expect, pair, test } from './harness';

/** « Nouveau projet » of the page, on a folder of the server, with its first agent: its conversation shown. */
async function newProject(page: Page, repo: string) {
  const panel = page.locator('.work').getByRole('button', { name: /Ajouter un projet/ });
  await expect(panel.or(page.locator('.work:not(:empty):not(:has(.welcome))')).first()).toBeVisible({ timeout: 60_000 });
  await ((await panel.count()) ? panel.first() : page.getByRole('button', { name: /Ajouter un projet/ }).first()).click();
  const item = page.getByRole('menuitem', { name: /Ajouter un projet/ });
  const dialog = page.getByRole('dialog', { name: 'Nouveau projet' });
  await expect(item.or(dialog).first()).toBeVisible();
  if (await item.isVisible()) await item.click();
  // The folders are the server's, said so.
  await expect(dialog).toContainText('pas de ce poste');
  await dialog.locator('input.path-in').fill(repo);
  await expect(dialog.getByText(/Dépôt git détecté · branche main · propre/)).toBeVisible();
  await dialog.getByRole('button', { name: /^Créer sans l.assistant$/ }).click();
  await expect(dialog).toBeHidden();
}

/** A message sent to the agent shown, as the user types it. */
async function send(page: Page, text: string) {
  const box = page.locator('main.conv').getByRole('textbox').last();
  await box.fill(text);
  await box.press('Enter');
}

/** The row of a file an agent sent, by its name. */
const sentRow = (page: Page, name: string) => page.locator('.row', { has: page.locator('.fname', { hasText: name }) });

test('a project in a folder of the server, an agent of the fake claude and its answer, a file of this machine read by it', async ({
  page,
  space,
}) => {
  const repo = space.repo('demo-api');
  await pair(page, space);
  await newProject(page, repo);
  await send(page, 'Bonjour depuis le navigateur');
  const conv = page.locator('main.conv');
  await expect(conv).toContainText('Bonjour, tu as dit : Bonjour depuis le navigateur', { timeout: 45_000 });

  // A file of this machine: the browser's chooser, then copied to the server through the page's WebSocket.
  const bytes = Buffer.from('PK\u0003\u0004 export du poste');
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Joindre un fichier' }).first().click();
  await (await chooser).setFiles({ name: 'export-du-poste.zip', mimeType: 'application/zip', buffer: bytes });
  await expect(page.locator('.att', { hasText: 'export-du-poste.zip' })).toBeVisible();
  // Its copy takes a round trip: « Envoyer » waits for it.
  await expect(page.locator('.att.copying')).toHaveCount(0, { timeout: 30_000 });
  await send(page, 'Lis le fichier joint');
  await expect(conv).toContainText(`Lu : export-du-poste.zip=${bytes.length}`, { timeout: 45_000 });
});

test('the files of an agent downloaded by the browser; a script and a page, « Télécharger » alone, never opened', async ({
  page,
  space,
}) => {
  const repo = space.repo('demo-api');
  await pair(page, space);
  await newProject(page, repo);
  await send(page, 'envoie des fichiers [script] [html]');
  await expect(page.locator('main.conv')).toContainText('Je t’ai envoyé les vues et le contrat.', { timeout: 45_000 });
  const rows = page.getByTestId('sent-acts');
  // The two images as renders above the rows of the four others (the PDF, the script, the .docx, the page).
  await expect(rows).toHaveCount(4, { timeout: 30_000 });
  for (const r of await rows.all()) await expect(r).toHaveAttribute('data-browser', '');

  // An image: seen in Escouade's viewer (an <img> of the server's copy); the PDF: in the editor, downloaded.
  await expect(page.getByRole('button', { name: 'Voir vue-face.png en grand' }).first()).toBeVisible();
  await expect(sentRow(page, 'contrat.pdf').getByRole('button', { name: 'Ouvrir contrat.pdf' })).toContainText('Ouvrir dans l’éditeur');
  // The script and the page: nothing but « Télécharger », and the warning on their line.
  for (const name of ['rejouer.sh', 'apercu.html']) {
    const row = sentRow(page, name);
    await expect(row.getByTestId('sent-acts').getByRole('button')).toHaveText(['Télécharger']);
    await expect(row.getByTestId('sent-runnable')).toContainText('jamais ouvert d’ici');
  }

  // Each downloaded by the browser, its bytes intact, the page where it was and no tab opened.
  const at = page.url();
  for (const [name, start] of [
    ['rejouer.sh', '#!/bin/sh\necho relance\n'],
    ['apercu.html', '<!doctype html><title>Aperçu</title><script>'],
    ['contrat.pdf', '%PDF-1.4'],
  ] as const) {
    const download = page.waitForEvent('download');
    await page.getByRole('button', { name: `Télécharger ${name}` }).click();
    const got = await download;
    expect(got.suggestedFilename()).toBe(name);
    const file = await got.path();
    expect(fs.readFileSync(file, 'utf8').startsWith(start), `${name} intact`).toBe(true);
  }
  // The page was never navigated to: still here, no other tab, its script never ran, no link left in the document.
  expect(page.url()).toBe(at);
  expect(page.context().pages()).toHaveLength(1);
  expect(await page.title()).not.toBe('ran');
  expect(await page.locator('a[download], iframe, object, embed').count()).toBe(0);
  // Said again in the message that follows: downloaded, never opened from here.
  await expect(page.getByText('« apercu.html » est un programme, un script ou une page')).toBeVisible();
});
