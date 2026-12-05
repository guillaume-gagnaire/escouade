// A pull request of Bitbucket Cloud read whole and written on (ESC-50, PR-9 for Bitbucket), on the real app in the window
// of the CI runner (1024 × 728), against the fake Bitbucket of tests/fixtures/fake-trackers.mjs (the app started with
// ESCOUADE_BITBUCKET_API): its description, its commits (one a page), its diffstat and its threads made from its comments
// (the deleted one left out), a line commented on the tip read, a thread resolved then opened again, and « Ta relecture »
// published in order: its text, each remark on its line, then the request for changes.

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import type { Locator, Page } from '@playwright/test';
import { addProject, expect, test, openSettingsPage, closeSettings } from './fixture';
import { startFakeTrackers } from '../fixtures/fake-trackers.mjs';

let fake: { url: string; close: () => Promise<void> };

const git = (cwd: string, ...args: string[]) => execFileSync('git', args, { cwd, encoding: 'utf8' }).trim();
const writes = async (): Promise<{ method: string; path: string; body: any }[]> => (await fetch(`${fake.url}/__writes`)).json();
const PR = '/bitbucket/2.0/repositories/acme/demo/pullrequests/22';

test.beforeAll(async () => {
  fake = await startFakeTrackers(0);
  // Read by the app the fixture starts next: bitbucket.org's API is the fake one, and the pull requests are read again
  // at each look.
  process.env.ESCOUADE_BITBUCKET_API = `${fake.url}/bitbucket/2.0`;
  process.env.ESCOUADE_PR_READ_EVERY_MS = '0';
});

test.beforeEach(async () => {
  await fetch(`${fake.url}/__reset`, { method: 'POST' });
});

test.afterAll(async () => {
  await fake?.close();
  delete process.env.ESCOUADE_BITBUCKET_API;
  delete process.env.ESCOUADE_PR_READ_EVERY_MS;
});

/** Connects bitbucket.org (the fake one's) with an e-mail and an API token, in Réglages › Services connectés. */
async function connectBitbucket(page: Page) {
  await page.getByRole('button', { name: 'Réglages (Ctrl+,)' }).click();
  const settings = page.getByRole('dialog', { name: 'Réglages' });
  await openSettingsPage(settings, 'Services connectés');
  await settings.getByRole('button', { name: 'Connecter un hébergeur…' }).click();
  const form = settings.getByRole('form', { name: 'Connexion à un hébergeur' });
  await form.getByLabel('Hébergeur').selectOption('bitbucket');
  await form.getByLabel('E-mail').fill('ada@acme.dev');
  await form.getByLabel(/^Jeton/).fill('ATATT-test');
  await form.getByRole('button', { name: 'Connecter' }).click();
  const row = settings.getByRole('group', { name: 'bitbucket.org' });
  await expect(row).toContainText('Connecté · @ada', { timeout: 30_000 });
  await closeSettings(settings);
  await expect(settings).toHaveCount(0);
}

/** « + » on line `n` of the tip (shown when the line is hovered), a remark written, « Ajouter à ma relecture ». */
async function addRemark(file: Locator, n: number, text: string) {
  await file.locator(`.row[data-new="${n}"]`).hover();
  await file.getByRole('button', { name: `Commenter la ligne ${n}` }).click();
  const box = file.getByRole('textbox', { name: /ligne/ });
  await box.fill(text);
  await file.getByRole('button', { name: 'Ajouter à ma relecture' }).click();
  await expect(box).toHaveCount(0, { timeout: 30_000 });
}

test('a pull request of Bitbucket read whole: description, commits, files, threads; a line commented, a thread reopened, a review published in order (1024 × 728)', async ({
  app,
}) => {
  test.setTimeout(300_000);
  const { page } = app;
  await page.setViewportSize({ width: 1024, height: 728 });
  // bitbucket.org/acme/demo, whose pushes land in a bare repository of the test.
  const bare = path.join(app.root, 'origin.git');
  git(app.root, 'init', '-q', '--bare', bare);
  const url = 'https://bitbucket.org/acme/demo.git';
  git(app.repo, 'remote', 'add', 'origin', url);
  git(app.repo, 'config', `url.${bare.replace(/\\/g, '/')}.insteadOf`, url);
  git(app.repo, 'push', '-q', 'origin', 'main');
  // Its branch, two commits, pushed: Bitbucket's pull request is read from the branch itself.
  git(app.repo, 'checkout', '-qb', 'feat/jeton');
  fs.mkdirSync(path.join(app.repo, 'src'), { recursive: true });
  fs.writeFileSync(path.join(app.repo, 'src/app.ts'), 'export const a = 1;\nexport const b = 2;\nexport const c = 3;\n');
  git(app.repo, 'add', '-A');
  git(app.repo, 'commit', '-qm', 'feat: le jeton');
  const first = git(app.repo, 'rev-parse', 'HEAD');
  fs.writeFileSync(path.join(app.repo, 'src/util.ts'), 'export const util = true;\n');
  git(app.repo, 'add', '-A');
  git(app.repo, 'commit', '-qm', 'feat: les outils');
  const tip = git(app.repo, 'rev-parse', 'HEAD');
  git(app.repo, 'push', '-q', 'origin', 'feat/jeton');
  git(app.repo, 'checkout', '-q', 'main');

  const comment = (id: number, who: string, raw: string, over: object = {}) => ({
    type: 'pullrequest_comment',
    id,
    content: { raw },
    user: { type: 'user', nickname: who, display_name: who },
    created_on: '2026-12-01T10:00:00+00:00',
    updated_on: '2026-12-01T10:00:00+00:00',
    deleted: false,
    inline: null,
    parent: null,
    resolution: null,
    ...over,
  });
  await fetch(`${fake.url}/__bitbucket/pulls/22`, {
    method: 'POST',
    body: JSON.stringify({
      title: 'Connexion par jeton',
      description: 'Le jeton **expire** après une heure.',
      head: 'feat/jeton',
      sha: tip,
      commits: [
        { sha: first, message: 'feat: le jeton', author: 'Bob Martin', date: '2026-12-01T09:10:00+00:00' },
        { sha: tip, message: 'feat: les outils', author: 'Bob Martin', date: '2026-12-01T09:20:00+00:00' },
      ],
      files: [
        { path: 'src/app.ts', status: 'added', added: 3 },
        { path: 'src/util.ts', status: 'added', added: 1 },
      ],
      comments: [
        comment(301, 'bob', 'Pourquoi deux constantes ?', { inline: { path: 'src/app.ts', from: null, to: 2 } }),
        comment(302, 'ada', 'Pour les tests.', { inline: { path: 'src/app.ts', from: null, to: 2 }, parent: { id: 301 } }),
        comment(303, 'bob', 'Le nom a.', {
          inline: { path: 'src/app.ts', from: null, to: 1 },
          resolution: { type: 'comment_resolution', user: { nickname: 'ada' } },
        }),
        comment(305, 'bob', 'Merci pour la PR !'),
        // Deleted: not shown.
        comment(307, 'bob', 'Message effacé', { deleted: true, inline: { path: 'src/app.ts', from: null, to: 3 } }),
      ],
    }),
  });

  await addProject(page, app.repo, { firstAgent: false });
  await connectBitbucket(page);
  await page.locator('.side .seg').getByRole('button', { name: 'PR', exact: true }).click();
  await page
    .locator('main.prs')
    .getByRole('listitem')
    .filter({ hasText: '#22' })
    .getByRole('button', { name: /PR #22/ })
    .click();
  const view = page.getByRole('main', { name: 'La PR #22' });
  await expect(view.getByRole('tabpanel')).toBeVisible({ timeout: 60_000 });

  // Read whole: its description, its threads counted, nothing said missing.
  await expect(view).toContainText('expire', { timeout: 30_000 });
  await expect(view.locator('strong').filter({ hasText: 'expire' })).toHaveCount(1);
  await expect(view).toContainText('1 fil ouvert · 1 résolu');
  await expect(view).toContainText('Merci pour la PR !');
  await expect(view).not.toContainText('ne donne pas à Escouade');
  await expect(view).not.toContainText('Message effacé');
  // Its two commits, one a page on the fake.
  await view.getByRole('tab', { name: /^Commits/ }).click();
  await expect(view).toContainText('feat: le jeton');
  await expect(view).toContainText('feat: les outils');

  // Its files, its threads under their line, with their reply.
  await view.getByRole('tab', { name: /^Fichiers/ }).click();
  const file = view.getByRole('region', { name: 'src/app.ts' });
  await expect(file.getByRole('table')).toContainText('export const c = 3;', { timeout: 30_000 });
  await expect(view.getByRole('region', { name: 'src/util.ts' })).toBeVisible();
  const open = file.getByRole('article', { name: 'Fil sur src/app.ts:2' });
  await expect(open).toContainText('Pourquoi deux constantes ?');
  await expect(open).toContainText('Pour les tests.');

  // A comment on line 3, on the tip read: `inline.to`.
  const before = (await writes()).length;
  await file.locator('.row[data-new="3"]').hover();
  await file.getByRole('button', { name: 'Commenter la ligne 3' }).click();
  await file.getByRole('textbox', { name: /ligne 3/ }).fill('Et **c** ?');
  await file.getByRole('button', { name: 'Commenter maintenant', exact: true }).click();
  await expect(file.locator('.row[data-new="3"] + .under').getByRole('article')).toContainText('Et', { timeout: 120_000 });
  const posted = (await writes()).slice(before);
  expect(posted.map((w) => `${w.method} ${w.path}`)).toEqual([`POST ${PR}/comments`]);
  expect(posted[0].body).toEqual({ content: { raw: 'Et **c** ?' }, inline: { path: 'src/app.ts', to: 3 } });

  // Bob's thread resolved, then opened again: POST then DELETE of its first comment's resolution.
  await open.getByRole('button', { name: 'Résoudre' }).click();
  const folded = file.locator('[data-thread-key="301"]');
  await expect(folded).toContainText('résolu', { timeout: 120_000 });
  await folded.getByRole('button', { name: 'Rouvrir' }).click();
  await expect(file.getByRole('article', { name: 'Fil sur src/app.ts:2' })).toContainText('Pourquoi deux constantes ?', {
    timeout: 120_000,
  });
  const resolutions = (await writes()).filter((w) => w.path === `${PR}/comments/301/resolve`).map((w) => w.method);
  expect(resolutions).toEqual(['POST', 'DELETE']);

  // « Ta relecture »: two remarks on their lines, a text, changes asked; published in order.
  await addRemark(file, 1, 'Ce **nom** est peu clair.');
  await addRemark(file, 3, 'Un test pour ce cas ?');
  const button = view.getByRole('button', { name: 'Ta relecture, 2 remarques en attente' });
  await button.click();
  const panel = view.getByRole('dialog', { name: 'Ta relecture de la PR #22' });
  await panel.getByRole('radio', { name: /Demander des changements/ }).check();
  await panel.getByRole('textbox', { name: 'Texte de ta relecture' }).fill('Deux points avant le merge.');
  const sentFrom = (await writes()).length;
  await panel.getByRole('button', { name: 'Publier sur Bitbucket' }).click();
  await expect(panel).toHaveCount(0, { timeout: 60_000 });
  const review = (await writes()).slice(sentFrom);
  expect(review.map((w) => `${w.method} ${w.path}`)).toEqual([
    `POST ${PR}/comments`,
    `POST ${PR}/comments`,
    `POST ${PR}/comments`,
    `POST ${PR}/request-changes`,
  ]);
  expect(review.slice(0, 3).map((w) => w.body)).toEqual([
    { content: { raw: 'Deux points avant le merge.' } },
    { content: { raw: 'Ce **nom** est peu clair.' }, inline: { path: 'src/app.ts', to: 1 } },
    { content: { raw: 'Un test pour ce cas ?' }, inline: { path: 'src/app.ts', to: 3 } },
  ]);
  await expect(view.getByRole('button', { name: /remarques? en attente/ })).toHaveCount(0);
});
