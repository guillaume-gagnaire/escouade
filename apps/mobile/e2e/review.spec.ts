// La relecture en direct on the phone (LR-6, ESC-58, docs/LIVE-REVIEW.md § 5), at 360 × 780 and 430 × 932, against an
// `escouade-server` of the test's and its fake `claude` (its turns in $FAKE_CLAUDE_DEMO): the agent's conversation
// shows « Relecture du tour », read only: each file with its state (a lock file generated, reviewed by itself), a file's
// diff unfolded (the lines of PatchView), « À relire sur le poste », no block kept nor refused. A request to write a
// file is answered whole, as every permission.

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { expect, test as base, type Page } from '@playwright/test';
import { agentTold, projectOf, startSpace, type TestSpace } from './harness';
import { open, tab, travail } from './page';

// The server inherits the test's environment: its fake `claude` plays the turns written here.
const TURNS = path.join(os.tmpdir(), `escouade-mobile-e2e-review-${process.pid}.json`);
const DEMO = {
  'Corrige la facture.': [
    { text: 'Je corrige la facture.' },
    { tool: 'Edit', file: 'src/app.ts', old: 'const a = 1;', new: 'const a = 2;\nconst b = 3;' },
    { tool: 'Write', file: 'package-lock.json', content: '{\n  "lockfileVersion": 3\n}\n' },
    { text: 'La facture est corrigée.' },
  ],
};

const test = base.extend<{ space: TestSpace }>({
  space: async ({}, use) => {
    fs.writeFileSync(TURNS, JSON.stringify(DEMO));
    process.env.FAKE_CLAUDE_DEMO = TURNS;
    const space = await startSpace().finally(() => delete process.env.FAKE_CLAUDE_DEMO);
    await use(space);
    await space.stop();
  },
});

interface Lock {
  __ESCOUADE_LOCK__?: 'ok' | 'cancel' | 'none';
}

const line = (page: Page, text: string | RegExp) => page.getByTestId('line').filter({ hasText: text });

test('the review of the turn read on the phone: its files, a diff, nothing refused here', async ({ page, space }) => {
  const p = await projectOf(space);
  const agent = await agentTold(space, p, 'Corrige la facture.');
  await expect
    .poll(async () => (await space.call<{ files: unknown[] }>('review_turn', { agent: agent.id })).files.length, { timeout: 45_000 })
    .toBe(2);
  await open(page, travail(space));
  await tab(page, 'Agents').click();
  await page.getByRole('button', { name: /corrige-la/ }).click();
  const talk = page.getByRole('dialog', { name: /corrige-la/ });
  await expect(talk.getByTestId('conversation')).toContainText('La facture est corrigée.');

  const fold = talk.getByTestId('turn-fold');
  await expect(fold).toContainText('Relecture du tour');
  await expect(fold).toContainText('2 fichiers · 1 à relire');
  await fold.getByTestId('turn-head').click();
  await expect(fold.getByTestId('turn-at-computer')).toHaveText('À relire sur le poste');
  const files = fold.getByTestId('turn-file');
  await expect(files).toHaveCount(2);
  const app = files.filter({ hasText: 'app.ts' });
  const lock = files.filter({ hasText: 'package-lock.json' });
  await expect(app).toHaveAttribute('data-state', 'toReview');
  await expect(app).toContainText('+2 −1');
  await expect(lock).toHaveAttribute('data-state', 'generated');
  await expect(lock).toContainText('généré, relu d’office');

  // A file's diff, read: its lines signed, numbered.
  await app.getByRole('button', { name: 'Voir le diff de src/app.ts' }).click();
  const diff = app.getByTestId('turn-diff');
  await expect(diff).toContainText('const a = 1;');
  await expect(diff).toContainText('const b = 3;');
  await expect(diff.locator('.l.add')).toHaveCount(2);
  await expect(diff.locator('.l.del')).toHaveCount(1);
  // A lock file has no diff here.
  await lock.getByRole('button').click();
  await expect(lock.getByTestId('turn-diff')).toContainText('Rien à montrer');

  // Nothing to keep or refuse on the phone.
  await expect(fold.getByRole('button', { name: /Garder|Refuser/ })).toHaveCount(0);
});

test('a request to write a file answered whole from the phone', async ({ page, space }) => {
  const p = await projectOf(space);
  const agent = await agentTold(space, p, 'modifier-fichier src/app.ts');
  await page.addInitScript(() => ((window as Lock).__ESCOUADE_LOCK__ = 'ok'));
  await open(page, travail(space));
  const l = line(page, 'app.ts');
  await expect(l).toBeVisible({ timeout: 45_000 });
  const head = l.getByTestId('line-head');
  if ((await head.getAttribute('aria-expanded')) !== 'true') await head.click();
  // Allowed or refused whole: no block to choose.
  await expect(l.getByRole('button', { name: /Garder|bloc/i })).toHaveCount(0);
  await l.getByRole('button', { name: 'Autoriser' }).click();
  await expect
    .poll(
      async () => {
        const items = await space.call<{ kind: string; text?: string }[]>('get_conversation', { id: agent.id });
        return items.some((i) => i.kind === 'text' && i.text?.includes('Edit : allow'));
      },
      { timeout: 30_000 },
    )
    .toBe(true);
});
