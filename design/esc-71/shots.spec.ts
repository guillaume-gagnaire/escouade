// The captures of ESC-71 (see shots.config.ts): the conversation's header with « Ouvrir une PR », the sidebar, the board
// (its header and a card), the settings, a window (« Ouvrir une PR sur GitHub »), Git beside the conversation, a browser
// and a terminal, in the dark theme and in the light one, at 1440 × 900. The buttons of the conversation's header are
// measured too (measures-<theme>.json): their height, their font.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import type { Locator, Page } from '@playwright/test';
import { addProject, closeSettings, expect, openSettingsPage, test } from '../../tests/e2e/fixture';
import { startFakeTrackers } from '../../tests/fixtures/fake-trackers.mjs';

const OUT = path.join(import.meta.dirname, process.env.ESCOUADE_ESC71_OUT ?? 'apres');

const theme = (page: Page, t: 'dark' | 'light') =>
  page.evaluate((t) => {
    document.documentElement.dataset.theme = t;
    document.documentElement.style.colorScheme = t;
    if (!document.getElementById('still')) {
      const style = document.createElement('style');
      style.id = 'still';
      style.textContent = '*, *::before, *::after { transition: none !important; animation: none !important; caret-color: transparent !important; }';
      document.head.append(style);
    }
  }, t);

/** The worktree's path and the fake harness's, said in the page: masked, as a reader would not see them. */
const mask = (page: Page) =>
  page.evaluate(() => {
    const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let n = walk.nextNode(); n; n = walk.nextNode())
      if (/[A-Z]:\\(Users|escouade)/i.test(n.textContent ?? '')) n.textContent = (n.textContent ?? '').replace(/[A-Z]:\\[^\s"']+/gi, 'C:\\…');
  });

async function shot(page: Page, el: Locator, name: string, t: string, top = 0) {
  await mask(page);
  await page.mouse.move(2, 2);
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  const file = path.join(OUT, `${name}-${t === 'dark' ? 'sombre' : 'clair'}.png`);
  const box = top ? await el.boundingBox() : null;
  if (box) await page.screenshot({ path: file, animations: 'disabled', clip: { ...box, height: top } });
  else await el.screenshot({ path: file, animations: 'disabled' });
}

let github: { url: string; close: () => Promise<void> };
let site: http.Server;
test.beforeAll(async () => {
  github = await startFakeTrackers(0);
  process.env.ESCOUADE_GITHUB_API = `${github.url}/github`;
  process.env.ESCOUADE_PR_READ_EVERY_MS = '0';
  site = http.createServer((_q, res) => {
    res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' });
    res.end('<!doctype html><title>Démo</title><body style="font:16px system-ui;padding:40px"><h1>Démo</h1><p>Une page servie en local.</p>');
  });
  const port = Number(process.env.ESCOUADE_PORT_BASE ?? 0) ? Number(process.env.ESCOUADE_PORT_BASE) + 2 : 0;
  await new Promise<void>((ok) => site.listen(port, '127.0.0.1', () => ok()));
});
test.afterAll(async () => {
  await github?.close();
  site?.close();
});

test('captures', async ({ app }) => {
  fs.mkdirSync(OUT, { recursive: true });
  const { page } = app;
  await page.setViewportSize({ width: 1440, height: 900 });
  const git = (cwd: string, ...args: string[]) => execFileSync('git', args, { cwd, encoding: 'utf8' }).trim();
  const bare = path.join(app.root, 'origin.git');
  git(app.root, 'init', '-q', '--bare', bare);
  const url = 'https://github.com/acme/demo.git';
  git(app.repo, 'remote', 'add', 'origin', url);
  git(app.repo, 'config', `url.${bare.replace(/\\/g, '/')}.insteadOf`, url);
  git(app.repo, 'push', '-q', 'origin', 'main');
  await addProject(page, app.repo, { worktrees: true, firstAgent: false });
  await page.getByRole('button', { name: 'Nouvel agent', exact: true }).first().click();
  await expect(page.locator('.side .card')).toHaveCount(1, { timeout: 60_000 });
  await page.getByRole('button', { name: 'Réglages (Ctrl+,)' }).click();
  const settings = page.getByRole('dialog', { name: 'Réglages' });
  await openSettingsPage(settings, 'Services connectés');
  await settings.getByRole('button', { name: 'Connecter…' }).nth(2).click();
  const form = settings.getByRole('form', { name: 'Connexion à GitHub Issues' });
  await form.getByLabel(/Jeton/).fill('ghp_jeton');
  await form.getByRole('button', { name: 'Connecter' }).click();
  await expect(settings.getByText('Connecté · @ada').first()).toBeVisible();
  await closeSettings(settings);

  // A ticket on the board.
  await page.getByRole('button', { name: /^Kanban/ }).click();
  await page.getByRole('button', { name: 'Nouveau ticket' }).click();
  const tdialog = page.getByRole('dialog', { name: 'Nouveau ticket' });
  await tdialog.getByRole('textbox', { name: 'Titre du ticket' }).fill('Réinitialisation du mot de passe');
  await tdialog.getByRole('button', { name: 'Ajouter', exact: true }).click();
  await expect(tdialog).toBeHidden();
  await page.getByRole('button', { name: 'Agents', exact: true }).click();

  // The agent's branch: a commit without a pull request (« Ouvrir une PR »), two files not committed (Git).
  await page.locator('.side .card').first().click();
  const worktrees = () =>
    git(app.repo, 'worktree', 'list', '--porcelain')
      .split('\n')
      .filter((l) => l.startsWith('worktree '))
      .map((l) => l.slice('worktree '.length))
      .slice(1);
  await expect.poll(() => worktrees().length).toBe(1);
  const wt = worktrees()[0];
  fs.writeFileSync(path.join(wt, 'login.ts'), 'export const login = 1;\n');
  git(wt, 'add', '-A');
  git(wt, 'commit', '-qm', 'feat: connexion par jeton');
  fs.writeFileSync(path.join(wt, 'login.ts'), 'export const login = 2;\nexport const token = true;\n');
  fs.writeFileSync(path.join(wt, 'b.ts'), '2\n');
  const openPr = page.getByRole('button', { name: 'Ouvrir une PR' });
  await expect(openPr).toBeVisible();

  // A browser and a terminal, in the sidebar.
  const browsers = page.getByRole('region', { name: 'Navigateurs' });
  await browsers.getByRole('button', { name: 'Nouveau navigateur' }).click();
  const field = browsers.getByRole('textbox', { name: 'Adresse du nouveau navigateur' });
  await field.fill(`http://127.0.0.1:${(site.address() as { port: number }).port}/`);
  await field.press('Enter');
  const browserRow = browsers.locator('.row-item.browser').first();
  await expect(browserRow).toBeVisible({ timeout: 30_000 });
  await page.getByRole('button', { name: 'Nouveau terminal' }).click();
  await page.getByRole('menuitem', { name: /PowerShell/ }).click();
  await expect(page.locator('main.tv .xterm')).toBeVisible();

  for (const t of ['dark', 'light'] as const) {
    await theme(page, t);
    await page.evaluate(() => document.fonts.ready);

    // The conversation's header, and its buttons measured.
    await page.locator('.side .card').first().click();
    const head = page.locator('main.conv header.head').first();
    await expect(head.getByRole('button', { name: 'Ouvrir une PR' })).toBeVisible();
    await shot(page, head, 'en-tete-conversation', t);
    const measures = await head.locator('.actions > *').evaluateAll((els) =>
      els.map((el) => {
        const r = el.getBoundingClientRect();
        const s = getComputedStyle(el.matches('button') ? el : (el.querySelector('button') ?? el));
        return {
          what: el.getAttribute('aria-label') ?? el.className,
          height: Math.round(r.height * 10) / 10,
          top: Math.round(r.top * 10) / 10,
          font: `${s.fontWeight} ${s.fontSize}`,
          radius: getComputedStyle(el).borderRadius,
        };
      }),
    );
    fs.writeFileSync(path.join(OUT, `mesures-${t === 'dark' ? 'sombre' : 'clair'}.json`), JSON.stringify(measures, null, 2));

    await shot(page, page.locator('aside.side').first(), 'barre-laterale', t);

    // A window: « Ouvrir une PR sur GitHub ».
    await head.getByRole('button', { name: 'Ouvrir une PR' }).click();
    const prDialog = page.getByRole('dialog', { name: 'Ouvrir une PR sur GitHub' });
    await expect(prDialog.getByRole('textbox', { name: 'Titre' })).toHaveValue(/.+/);
    await shot(page, prDialog, 'modale-pr', t);
    await page.keyboard.press('Escape');
    await expect(prDialog).toBeHidden();

    // Git beside the conversation.
    await page.getByRole('button', { name: 'Conversation et fichiers côte à côte' }).click();
    const side = page.locator('aside.git-side.docked');
    await expect(side.locator('.file').first()).toBeVisible();
    await expect(side.getByText('Chargement…')).toHaveCount(0);
    await expect(side.getByText('Chargement...')).toHaveCount(0);
    await shot(page, side, 'panneau-git', t);
    await page.keyboard.press('Control+Shift+L');
    await expect(side).toBeHidden();

    // The board.
    await page.getByRole('button', { name: /^Kanban/ }).click();
    await expect(page.getByText('Réinitialisation du mot de passe').first()).toBeVisible();
    await shot(page, page.locator('.work').first(), 'kanban', t);
    await page.getByRole('button', { name: 'Agents', exact: true }).click();

    // The settings.
    await page.getByRole('button', { name: 'Réglages (Ctrl+,)' }).click();
    await expect(settings).toBeVisible();
    await shot(page, settings, 'reglages', t);
    await closeSettings(settings);

    // A browser, then a terminal.
    await browserRow.click();
    await page.waitForTimeout(1500);
    await shot(page, page.locator('.work').first(), 'navigateur', t, 64);
    await page.locator('.side .row-item').filter({ hasText: /pwsh/ }).first().click();
    await expect(page.locator('main.tv .xterm')).toBeVisible();
    await shot(page, page.locator('main.tv').first(), 'terminal', t);
  }
});
