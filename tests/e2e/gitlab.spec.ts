// A merge request of GitLab read whole and written on (ESC-49, PR-9 for GitLab) on the real app, in the window of the
// CI runner (1024 × 728), against the self-hosted GitLab of tests/fixtures/fake-trackers.mjs: its description, its
// commits, its files and its discussions (GitLab's system notes left out), a line commented on its last version with
// its three commits, a discussion resolved then opened again; and no word of what GitLab would not give.

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { addProject, expect, test, openSettingsPage, closeSettings } from './fixture';
import { startFakeTrackers } from '../fixtures/fake-trackers.mjs';

let fake: { url: string; close: () => Promise<void> };

const git = (cwd: string, ...args: string[]) => execFileSync('git', args, { cwd, encoding: 'utf8' }).trim();
const writes = async (): Promise<{ method: string; path: string; body: any }[]> => (await fetch(`${fake.url}/__writes`)).json();
const MR = '/api/v4/projects/acme%2Fapi/merge_requests/12';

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

/** Connects the self-hosted GitLab (the fake one) with a token, in Réglages › Services connectés. */
async function connectGitlab(page: Page) {
  await page.getByRole('button', { name: 'Réglages (Ctrl+,)' }).click();
  const settings = page.getByRole('dialog', { name: 'Réglages' });
  await openSettingsPage(settings, 'Services connectés');
  await settings.getByRole('button', { name: 'Connecter un hébergeur…' }).click();
  const form = settings.getByRole('form', { name: 'Connexion à un hébergeur' });
  await form.getByLabel('Hébergeur').selectOption('gitlab');
  await form.getByLabel('Adresse').fill(fake.url);
  await form.getByLabel(/^Jeton/).fill('glpat-e2e');
  await form.getByRole('button', { name: 'Connecter' }).click();
  const host = new URL(fake.url).host;
  await expect(settings.getByText(`Connecté · @ada · ${host}`)).toBeVisible();
  await closeSettings(settings);
  await expect(settings).toHaveCount(0);
}

test('a merge request of GitLab read whole: description, commits, files, threads; a line commented, a thread reopened (1024 × 728)', async ({
  app,
}) => {
  test.setTimeout(300_000);
  const { page } = app;
  await page.setViewportSize({ width: 1024, height: 728 });
  // The project acme/api of the instance, whose pushes land in a bare repository of the test.
  const bare = path.join(app.root, 'origin.git');
  git(app.root, 'init', '-q', '--bare', bare);
  const url = `${fake.url}/acme/api.git`;
  git(app.repo, 'remote', 'add', 'origin', url);
  git(app.repo, 'config', `url.${bare.replace(/\\/g, '/')}.insteadOf`, url);
  git(app.repo, 'push', '-q', 'origin', 'main');
  const base = git(app.repo, 'rev-parse', 'HEAD');
  // Its branch, two commits.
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

  const note = (id: number, who: string, body: string, over: object = {}) => ({
    id,
    type: null,
    body,
    author: { username: who },
    created_at: '2026-12-01T10:00:00.000Z',
    updated_at: '2026-12-01T10:00:00.000Z',
    system: false,
    resolvable: false,
    ...over,
  });
  const on = (line: number, resolved: boolean) => ({
    type: 'DiffNote',
    resolvable: true,
    resolved,
    position: {
      base_sha: base,
      start_sha: base,
      head_sha: tip,
      old_path: 'src/app.ts',
      new_path: 'src/app.ts',
      position_type: 'text',
      old_line: null,
      new_line: line,
    },
  });
  const APP = '@@ -0,0 +1,3 @@\n+export const a = 1;\n+export const b = 2;\n+export const c = 3;\n';
  await fetch(`${fake.url}/__gitlab/mrs/12`, {
    method: 'POST',
    body: JSON.stringify({
      title: 'Connexion par jeton',
      description: 'Le jeton **expire** après une heure.',
      head: 'feat/jeton',
      sha: tip,
      base,
      labels: ['sécurité'],
      commits: [
        { sha: first, message: 'feat: le jeton', author: 'Bob Martin', date: '2026-12-01T09:10:00Z' },
        { sha: tip, message: 'feat: les outils', author: 'Bob Martin', date: '2026-12-01T09:20:00Z' },
      ],
      diffs: [
        { old_path: 'src/app.ts', new_path: 'src/app.ts', new_file: true, renamed_file: false, deleted_file: false, diff: APP },
        {
          old_path: 'src/util.ts',
          new_path: 'src/util.ts',
          new_file: true,
          renamed_file: false,
          deleted_file: false,
          diff: '@@ -0,0 +1 @@\n+export const util = true;\n',
        },
      ],
      discussions: [
        { id: 'a1'.padEnd(40, '0'), individual_note: false, notes: [note(101, 'bob', 'Pourquoi deux constantes ?', on(2, false))] },
        {
          id: 'b2'.padEnd(40, '0'),
          individual_note: false,
          notes: [note(102, 'bob', 'Le nom a.', on(1, true)), note(103, 'ada', 'Gardé.', on(1, true))],
        },
        { id: 'c3'.padEnd(40, '0'), individual_note: true, notes: [note(104, 'bob', 'Merci pour la MR !')] },
        // GitLab's own: not shown.
        { id: 'e4'.padEnd(40, '0'), individual_note: true, notes: [note(105, 'bob', 'added 1 commit', { system: true })] },
      ],
    }),
  });

  await addProject(page, app.repo, { firstAgent: false });
  await connectGitlab(page);
  await page.locator('.side .seg').getByRole('button', { name: 'MR', exact: true }).click();
  await page
    .locator('main.prs')
    .getByRole('listitem')
    .filter({ hasText: '#12' })
    .getByRole('button', { name: /MR #12/ })
    .click();
  const view = page.getByRole('main', { name: 'La MR #12' });
  await expect(view.getByRole('tabpanel')).toBeVisible({ timeout: 60_000 });

  // Read whole: its description and its label, its threads counted, nothing said missing.
  await expect(view).toContainText('expire', { timeout: 30_000 });
  await expect(view.locator('strong').filter({ hasText: 'expire' })).toHaveCount(1);
  await expect(view).toContainText('sécurité');
  await expect(view).toContainText('1 fil ouvert · 1 résolu');
  await expect(view).toContainText('Merci pour la MR !');
  await expect(view).not.toContainText('ne donne pas à Escouade');
  await expect(view).not.toContainText('added 1 commit');
  // Its two commits.
  await view.getByRole('tab', { name: /^Commits/ }).click();
  await expect(view).toContainText('feat: le jeton');
  await expect(view).toContainText('feat: les outils');

  // Its files, its threads under their line.
  await view.getByRole('tab', { name: /^Fichiers/ }).click();
  const file = view.getByRole('region', { name: 'src/app.ts' });
  await expect(file.getByRole('table')).toContainText('export const c = 3;', { timeout: 30_000 });
  await expect(view.getByRole('region', { name: 'src/util.ts' })).toBeVisible();
  const open = file.getByRole('article', { name: 'Fil sur src/app.ts:2' });
  await expect(open).toContainText('Pourquoi deux constantes ?');

  // A comment on line 3: on the last version, with its three commits.
  const before = (await writes()).length;
  await file.locator('.row[data-new="3"]').hover();
  await file.getByRole('button', { name: 'Commenter la ligne 3' }).click();
  await file.getByRole('textbox', { name: /ligne 3/ }).fill('Et **c** ?');
  await file.getByRole('button', { name: 'Commenter maintenant', exact: true }).click();
  await expect(file.locator('.row[data-new="3"] + .under').getByRole('article')).toContainText('Et', { timeout: 120_000 });
  const posted = (await writes()).slice(before).filter((w) => w.method === 'POST');
  expect(posted.map((w) => w.path)).toEqual([`${MR}/discussions`]);
  expect(posted[0].body).toEqual({
    body: 'Et **c** ?',
    position: {
      position_type: 'text',
      base_sha: base,
      start_sha: base,
      head_sha: tip,
      old_path: 'src/app.ts',
      new_path: 'src/app.ts',
      new_line: 3,
    },
  });

  // Bob's thread resolved, then opened again: each a PUT of its discussion.
  await open.getByRole('button', { name: 'Résoudre' }).click();
  const folded = file.locator(`[data-thread-key="${'a1'.padEnd(40, '0')}"]`);
  await expect(folded).toContainText('résolu', { timeout: 120_000 });
  await folded.getByRole('button', { name: 'Rouvrir' }).click();
  await expect(file.getByRole('article', { name: 'Fil sur src/app.ts:2' })).toContainText('Pourquoi deux constantes ?', {
    timeout: 120_000,
  });
  const put = (await writes())
    .filter((w) => w.method === 'PUT' && w.path === `${MR}/discussions/${'a1'.padEnd(40, '0')}`)
    .map((w) => w.body);
  expect(put).toEqual([{ resolved: true }, { resolved: false }]);
});
