// Gitea as a code host on the real app, in the window of the CI runner (1024 × 728), against the fake Gitea of
// tests/fixtures/fake-trackers.mjs (an instance at its root, `/api/v1`, Gitea 1.27): its account connected with a token in
// Réglages › Services connectés, then a pull request read whole (ESC-51, PR-9 for Gitea and Forgejo): its description,
// its commits, its files and its reviews' conversations on lines (the tip's side and the base's, an answer, one resolved)
// with the conversation under it; a line commented in a review `COMMENT` on the commit read, a thread resolved then
// opened again; and no word of what Gitea would not give.

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { addProject, expect, test, openSettingsPage, closeSettings } from './fixture';
import { startFakeTrackers } from '../fixtures/fake-trackers.mjs';

let fake: { url: string; close: () => Promise<void> };

const git = (cwd: string, ...args: string[]) => execFileSync('git', args, { cwd, encoding: 'utf8' }).trim();
const writes = async (): Promise<{ method: string; path: string; body: any }[]> => (await fetch(`${fake.url}/__writes`)).json();
const PULL = '/api/v1/repos/acme/demo/pulls/7';

test.beforeAll(async () => {
  fake = await startFakeTrackers(0);
  process.env.ESCOUADE_PR_READ_EVERY_MS = '0';
});

test.beforeEach(async () => {
  await fetch(`${fake.url}/__reset`, { method: 'POST' });
});

test.afterAll(async () => {
  await fake?.close();
  delete process.env.ESCOUADE_PR_READ_EVERY_MS;
});

/** Connects the instance (the fake Gitea's address) with a token, in Réglages › Services connectés. */
async function connectGitea(page: Page) {
  await page.getByRole('button', { name: 'Réglages (Ctrl+,)' }).click();
  const settings = page.getByRole('dialog', { name: 'Réglages' });
  await openSettingsPage(settings, 'Services connectés');
  await settings.getByRole('button', { name: 'Connecter un hébergeur…' }).click();
  const form = settings.getByRole('form', { name: 'Connexion à un hébergeur' });
  await form.getByLabel('Hébergeur').selectOption('gitea');
  await form.getByLabel('Adresse').fill(fake.url);
  await form.getByLabel(/^Jeton/).fill('tok-gitea');
  await form.getByRole('button', { name: 'Connecter' }).click();
  const row = settings.getByRole('group', { name: new URL(fake.url).host });
  await expect(row).toContainText('Gitea / Forgejo');
  await expect(row).toContainText('Connecté');
  await closeSettings(settings);
  await expect(settings).toHaveCount(0);
}

test('a pull request of Gitea read whole: description, commits, files, threads on both sides; a line commented, a thread reopened (1024 × 728)', async ({
  app,
}) => {
  test.setTimeout(300_000);
  const { page } = app;
  await page.setViewportSize({ width: 1024, height: 728 });
  // acme/demo on the instance, whose pushes land in a bare repository of the test.
  const bare = path.join(app.root, 'origin.git');
  git(app.root, 'init', '-q', '--bare', bare);
  const url = `${fake.url}/acme/demo.git`;
  fs.mkdirSync(path.join(app.repo, 'src'), { recursive: true });
  fs.writeFileSync(path.join(app.repo, 'src/old.ts'), 'export const x = 1;\nexport const y = 2;\n');
  git(app.repo, 'add', '-A');
  git(app.repo, 'commit', '-qm', 'chore: old');
  git(app.repo, 'remote', 'add', 'origin', url);
  git(app.repo, 'config', `url.${bare.replace(/\\/g, '/')}.insteadOf`, url);
  git(app.repo, 'push', '-q', 'origin', 'main');
  // Its branch, two commits: a file added, a line removed from another. Gitea keeps its tip under refs/pull/7/head.
  git(app.repo, 'checkout', '-qb', 'feat/jeton');
  fs.writeFileSync(path.join(app.repo, 'src/app.ts'), 'export const a = 1;\nexport const b = 2;\nexport const c = 3;\n');
  git(app.repo, 'add', '-A');
  git(app.repo, 'commit', '-qm', 'feat: le jeton');
  const first = git(app.repo, 'rev-parse', 'HEAD');
  fs.writeFileSync(path.join(app.repo, 'src/old.ts'), 'export const x = 1;\n');
  git(app.repo, 'add', '-A');
  git(app.repo, 'commit', '-qm', 'feat: sans y');
  const tip = git(app.repo, 'rev-parse', 'HEAD');
  git(app.repo, 'checkout', '-q', 'main');
  git(app.repo, 'push', '-q', 'origin', 'feat/jeton', `${tip}:refs/pull/7/head`);
  const base = git(app.repo, 'rev-parse', 'main');
  await fetch(`${fake.url}/__gitea/pulls/7`, {
    method: 'POST',
    body: JSON.stringify({
      title: 'Connexion par jeton',
      body: 'Le jeton **expire** après une heure.',
      head: 'feat/jeton',
      sha: tip,
      baseSha: base,
      labels: ['sécurité'],
      commits: [
        { sha: first, message: 'feat: le jeton', author: 'Bob Martin', login: 'bob', date: '2026-12-01T09:10:00Z' },
        { sha: tip, message: 'feat: sans y', author: 'Bob Martin', date: '2026-12-01T09:20:00Z' },
      ],
      files: [
        { path: 'src/app.ts', status: 'added', additions: 3 },
        { path: 'src/old.ts', status: 'changed', deletions: 1 },
      ],
      reviews: [
        {
          id: 11,
          user: 'bob',
          state: 'REQUEST_CHANGES',
          body: 'Deux points.',
          commit: tip,
          comments: [
            { id: 201, path: 'src/app.ts', position: 2, body: 'Pourquoi deux constantes ?' },
            // A line removed: on the base's side.
            { id: 202, path: 'src/old.ts', original_position: 2, body: 'Pourquoi enlever y ?' },
          ],
        },
        {
          id: 12,
          user: 'bob',
          state: 'COMMENT',
          commit: tip,
          at: '2026-12-01T10:05:00Z',
          comments: [{ id: 203, path: 'src/app.ts', position: 1, body: 'Le nom a.', resolved: true }],
        },
        // Ada's answer, a review of its own on the same line.
        {
          id: 13,
          user: 'ada',
          state: 'COMMENT',
          commit: tip,
          at: '2026-12-01T10:10:00Z',
          comments: [{ id: 204, path: 'src/app.ts', position: 1, body: 'Gardé.' }],
        },
      ],
      talk: [{ id: 301, user: 'bob', body: 'Merci pour la PR !' }],
    }),
  });

  await addProject(page, app.repo, { firstAgent: false });
  await connectGitea(page);
  await page.locator('.side .seg').getByRole('button', { name: 'PR', exact: true }).click();
  await page.locator('main.prs').getByRole('listitem').filter({ hasText: '#7' }).getByRole('button', { name: /PR #7/ }).click();
  const view = page.getByRole('main', { name: 'La PR #7' });
  await expect(view.getByRole('tabpanel')).toBeVisible({ timeout: 60_000 });

  // Read whole: its description and its label, its threads counted, the conversation, nothing said missing.
  await expect(view).toContainText('expire', { timeout: 30_000 });
  await expect(view.locator('strong').filter({ hasText: 'expire' })).toHaveCount(1);
  await expect(view).toContainText('sécurité');
  await expect(view).toContainText('2 fils ouverts · 1 résolu');
  await expect(view).toContainText('Merci pour la PR !');
  await expect(view).not.toContainText('ne donne pas à Escouade');
  // Its two commits.
  await view.getByRole('tab', { name: /^Commits/ }).click();
  await expect(view).toContainText('feat: le jeton');
  await expect(view).toContainText('feat: sans y');

  // Its files, its threads under their line: the tip's side, and the base's for the line removed.
  await view.getByRole('tab', { name: /^Fichiers/ }).click();
  const file = view.getByRole('region', { name: 'src/app.ts' });
  await expect(file.getByRole('table')).toContainText('export const c = 3;', { timeout: 30_000 });
  const open = file.getByRole('article', { name: 'Fil sur src/app.ts:2' });
  await expect(open).toContainText('Pourquoi deux constantes ?');
  const removed = view.getByRole('region', { name: 'src/old.ts' });
  await expect(removed.locator('.row[data-old="2"] + .under').getByRole('article')).toContainText('Pourquoi enlever y ?');
  // The resolved one folded, its answer kept with it.
  const folded = file.locator('[data-thread-key="203"]');
  await expect(folded).toContainText('résolu');

  // A comment on line 3: a review `COMMENT` that carries it, on the commit read.
  const before = (await writes()).length;
  await file.locator('.row[data-new="3"]').hover();
  await file.getByRole('button', { name: 'Commenter la ligne 3' }).click();
  await file.getByRole('textbox', { name: /ligne 3/ }).fill('Et **c** ?');
  await file.getByRole('button', { name: 'Commenter maintenant', exact: true }).click();
  await expect(file.locator('.row[data-new="3"] + .under').getByRole('article')).toContainText('Et', { timeout: 120_000 });
  const posted = (await writes()).slice(before).filter((w) => w.method === 'POST');
  expect(posted.map((w) => w.path)).toEqual([`${PULL}/reviews`]);
  expect(posted[0].body).toEqual({
    event: 'COMMENT',
    body: '',
    commit_id: tip,
    comments: [{ path: 'src/app.ts', body: 'Et **c** ?', new_position: 3 }],
  });

  // Bob's thread resolved, then opened again: by its first comment.
  await open.getByRole('button', { name: 'Résoudre' }).click();
  const resolved = file.locator('[data-thread-key="201"]');
  await expect(resolved).toContainText('résolu', { timeout: 120_000 });
  await resolved.getByRole('button', { name: 'Rouvrir' }).click();
  await expect(file.getByRole('article', { name: 'Fil sur src/app.ts:2' })).toContainText('Pourquoi deux constantes ?', {
    timeout: 120_000,
  });
  const marked = (await writes()).filter((w) => w.path.startsWith('/api/v1/repos/acme/demo/pulls/comments/')).map((w) => w.path);
  expect(marked).toEqual(['/api/v1/repos/acme/demo/pulls/comments/201/resolve', '/api/v1/repos/acme/demo/pulls/comments/201/unresolve']);
});
