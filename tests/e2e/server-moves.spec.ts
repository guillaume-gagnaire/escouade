// What changes machines in server mode (ESC-538, docs/REMOTE.md « Ce qui change de machine », docs/SERVER-UX.md § 4,
// S12, S13), on an `escouade-server` reached by its address (EX-6), as ESC-537's e2e:
// - « Nouveau projet » on the server: « Cloner un dépôt » first, then « Un dossier du serveur », its folders (a
//   repository and its branch), its disk; a project made in a folder of the server, nothing on this computer;
// - a file joined to a message: always a copy, sent through the remote API (it lands in the server's data);
// - the files an agent sent: downloaded to this computer when opened (`<root>/downloads/Escouade/Travail`), a script only
//   downloaded and shown in its folder, never opened; « Voir sur le serveur »;
// - a port of a server reached by its https address: not relayed to this computer yet (EX-6), said so;
// - a notification of the server shown here, named by its space;
// - the sign-in of a Codex account on the server: its page opened on this computer at a click, the account said kept
//   on the server.
// At both sizes (ESCOUADE_E2E_VIEWPORT=1024x728). With ESCOUADE_E2E_SHOTS=<folder>, the screens, dark and light.

import fs from 'node:fs';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { expect, FAKE_CODEX, openNewProject, openSettingsPage, send, test } from './fixture';
import { knownOverHttps } from './server';

test.use({ runServer: true, appEnv: { ESCOUADE_CODEX: FAKE_CODEX, FAKE_CODEX_LOGIN_RELAY: '1' } });

const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const SIZE = process.env.ESCOUADE_E2E_VIEWPORT ? `-${process.env.ESCOUADE_E2E_VIEWPORT.split('x')[0]}` : '';

/** The screen captured, dark then light (when asked). */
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

/** The server of the test, known by its address, the space « Travail »; the window on it. */
async function connect(page: Page, run: Parameters<typeof knownOverHttps>[1]) {
  // Known by its address, paired with a code of `escouade-server pair` (EX-6): the window on it.
  await knownOverHttps(page, run, 'Travail');
  await expect(page.getByTestId('title-machine')).toContainText('Travail', { timeout: 60_000 });
}

/** What this computer was asked to open (`ESCOUADE_OPEN_LOG`): never opened for real in the e2e. */
function opened(root: string): string[] {
  const file = path.join(root, 'opened.log');
  return fs.existsSync(file) ? fs.readFileSync(file, 'utf8').split(/\r?\n/).filter(Boolean) : [];
}

/**
 * The notifications this computer was asked to show (`ESCOUADE_ALERT_LOG`): its lines ended alone, the last one may be
 * read while the app writes it (ESC-72).
 */
function alerts(root: string): { kind: string; title?: string; body?: string }[] {
  const file = path.join(root, 'alerts.log');
  return fs.existsSync(file)
    ? fs
        .readFileSync(file, 'utf8')
        .split(/\r?\n/)
        .slice(0, -1)
        .filter(Boolean)
        .map((l) => JSON.parse(l))
    : [];
}

test('what changes machines on a server: its folders, the files sent and received, a port not relayed yet, a notification, a sign-in opened here', async ({
  app,
}) => {
  test.setTimeout(360_000);
  const { page } = app;
  await connect(page, app.run!);

  // ---------- « Nouveau projet » on the server ----------
  await openNewProject(page);
  const wizard = page.getByRole('dialog', { name: 'Nouveau projet' });
  await expect(wizard.getByTestId('server-lead')).toContainText('Les dossiers sont ceux de Travail (127.0.0.1), pas de ce poste');
  // « Cloner un dépôt » first, and chosen; the system's picker never there.
  const tabs = wizard.getByRole('tab');
  await expect(tabs.first()).toHaveText('Cloner un dépôt');
  await expect(tabs.first()).toHaveAttribute('aria-selected', 'true');
  await expect(wizard.getByTestId('clone-repo')).toContainText('Le serveur clone avec ses propres clés');
  await expect(wizard.getByRole('button', { name: 'Parcourir' })).toHaveCount(0);
  // « Un dossier du serveur »: the server's folders (its home is the test's root here), the repository and its branch.
  await wizard.getByRole('tab', { name: 'Un dossier du serveur' }).click();
  const folders = wizard.getByTestId('server-folders');
  const repo = folders.getByRole('button', { name: /^demo-api/ });
  await expect(repo).toContainText(/git · (main|master)/, { timeout: 30_000 });
  await expect(folders).toContainText(/Le disque du serveur : .* libres sur /);
  await repo.click();
  await expect(wizard.getByRole('textbox', { name: 'Dossier' })).toHaveValue(app.repo);
  await shot(page, 'projet');
  await wizard.getByRole('button', { name: 'Créer sans l’assistant' }).click();
  await expect(wizard).toBeHidden();
  // The project is the server's: in its state, not in this computer's.
  await expect
    .poll(() => fs.readFileSync(path.join(app.run!.server.data, 'state.json'), 'utf8'), { timeout: 20_000 })
    .toContain('demo-api');
  const own = path.join(app.data, 'state.json');
  expect(fs.existsSync(own) ? fs.readFileSync(own, 'utf8') : '').not.toContain('demo-api');
  // Back in the browser, it is a project already.
  await openNewProject(page);
  await wizard.getByRole('tab', { name: 'Un dossier du serveur' }).click();
  await expect(wizard.getByTestId('server-folders').getByRole('button', { name: /^demo-api/ })).toContainText('Déjà un projet', {
    timeout: 20_000,
  });
  await page.keyboard.press('Escape');
  await expect(wizard).toBeHidden();

  // ---------- a file joined: a copy, sent ----------
  const composer = page.locator('textarea').first();
  await expect(composer).toBeVisible({ timeout: 30_000 });
  await page
    .locator('input[type="file"]')
    .first()
    .setInputFiles({
      name: 'export-du-poste.zip',
      mimeType: 'application/zip',
      buffer: Buffer.from([0x50, 0x4b, 0x05, 0x06, ...new Array(18).fill(0)]),
    });
  await expect(page.getByText('export-du-poste.zip').first()).toBeVisible({ timeout: 20_000 });
  await send(page, 'lis ce fichier');
  // The agent of the server reads the copy, in the server's data.
  await expect(page.getByText('Lu : export-du-poste.zip=22')).toBeVisible({ timeout: 30_000 });
  // The copy is in the server's data, never a path of this computer.
  const copies = (dir: string): string[] =>
    fs.existsSync(dir)
      ? fs
          .readdirSync(dir, { recursive: true })
          .map(String)
          .filter((f) => f.endsWith('export-du-poste.zip'))
      : [];
  await expect.poll(() => copies(path.join(app.run!.server.data, 'attachments')).length, { timeout: 20_000 }).toBeGreaterThan(0);
  expect(copies(path.join(app.data, 'attachments'))).toEqual([]);

  // ---------- a notification of the server, named by its space ----------
  const notifications = await openSettingsPage(page, 'Notifications');
  await notifications.getByRole('switch', { name: 'Notifications système' }).click();
  await page.keyboard.press('Escape');
  await send(page, 'bonjour');
  await expect(page.getByText('Bonjour, tu as dit : bonjour')).toBeVisible({ timeout: 30_000 });
  await expect
    .poll(
      () =>
        alerts(app.root)
          .filter((a) => a.kind === 'notify')
          .map((a) => a.title),
      { timeout: 30_000 },
    )
    .toContainEqual(expect.stringMatching(/^Travail · /));

  // ---------- the files an agent sent: downloaded, a script never opened ----------
  await send(page, 'envoie des fichiers [script]');
  const card = page.locator('[data-sent]');
  await expect(card).toBeVisible({ timeout: 30_000 });
  const pdf = card.locator('.row').filter({ hasText: 'contrat.pdf' });
  const script = card.locator('.row').filter({ hasText: 'rejouer.sh' });
  await expect(script).toContainText('un script ne s’ouvre pas d’Escouade : il se télécharge seulement');
  await expect(script.getByRole('button', { name: /Ouvrir/ })).toHaveCount(0);
  await pdf.getByRole('button', { name: 'Ouvrir contrat.pdf' }).click();
  const downloads = path.join(app.root, 'downloads', 'Escouade', 'Travail');
  await expect.poll(() => fs.existsSync(path.join(downloads, 'contrat.pdf')), { timeout: 20_000 }).toBe(true);
  await expect(pdf).toContainText(`envoyé depuis Travail · copié sur ce poste dans ${downloads}`);
  expect(opened(app.root)).toContain(`path ${path.join(downloads, 'contrat.pdf')}`);
  // The script: downloaded, shown in its folder, never opened.
  await script.getByRole('button', { name: 'Télécharger sur ce poste' }).click();
  await expect.poll(() => fs.existsSync(path.join(downloads, 'rejouer.sh')), { timeout: 20_000 }).toBe(true);
  await expect.poll(() => opened(app.root)).toContain(`reveal ${path.join(downloads, 'rejouer.sh')}`);
  expect(opened(app.root)).not.toContain(`path ${path.join(downloads, 'rejouer.sh')}`);
  // A file of no type Escouade opens (ESC-629): no « Ouvrir », the card says why; downloaded, shown in its folder only.
  const other = card.locator('.row').filter({ hasText: 'etude.docx' });
  await expect(other).toContainText('Escouade n’ouvre que les images, les PDF et les textes');
  await expect(other.getByRole('button', { name: /Ouvrir/ })).toHaveCount(0);
  await other.getByRole('button', { name: 'Télécharger sur ce poste' }).click();
  await expect.poll(() => fs.existsSync(path.join(downloads, 'etude.docx')), { timeout: 20_000 }).toBe(true);
  await expect.poll(() => opened(app.root)).toContain(`reveal ${path.join(downloads, 'etude.docx')}`);
  expect(opened(app.root)).not.toContain(`path ${path.join(downloads, 'etude.docx')}`);
  await shot(page, 'fichier');

  // ---------- a test server of the server: not relayed to this computer (EX-6) ----------
  // The ports of a server reached by its https address are not relayed yet: a link to its loopback opens nothing here.
  const relayed = (await page.evaluate(() =>
    (window as any).__TAURI_INTERNALS__.invoke('server_relay', { port: 5173, same: false }),
  )) as any;
  expect(relayed.outcome).toBe('problem');
  expect(relayed.problem.message).toContain('ne se relaient pas encore');

  // ---------- the sign-in of a Codex account on the server ----------
  const accounts = await openSettingsPage(page, 'Comptes et harness');
  // The secrets of the server: in a file of its data, not this computer's keychain.
  await accounts.getByRole('button', { name: 'Ajouter un compte Codex…' }).click();
  const add = page.getByRole('dialog', { name: 'Ajouter un compte Codex' });
  await add.getByRole('textbox', { name: 'Nom' }).fill('Serveur');
  await add.getByRole('button', { name: 'Créer et se connecter' }).click();
  const signIn = page.getByRole('dialog', { name: 'Se connecter au compte « Serveur »' });
  const band = signIn.getByTestId('server-signin');
  await expect(band).toContainText('La page de connexion est prête', { timeout: 30_000 });
  await shot(page, 'compte');
  // The page opens on this computer, at the user's click; the account is the server's.
  await band.getByRole('button', { name: 'Ouvrir la page sur ce poste' }).click();
  await expect(band).toContainText('La page de connexion s’est ouverte sur ce poste.');
  await expect(band).toContainText('Le compte sera gardé sur Travail, pas sur ce poste.');
  await expect.poll(() => opened(app.root).some((l) => l.startsWith('url https://auth.openai.com/')), { timeout: 30_000 }).toBe(true);
  // Not signed in here (the return to localhost is not relayed yet): only its × closes it, the account stays.
  await signIn.getByRole('button', { name: 'Fermer' }).click();
  await expect(signIn).toHaveCount(0);
});
