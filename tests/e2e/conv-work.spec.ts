// ESC-12 (direction A): the work of the agent between two messages, gathered in a block above its answer. Turns played
// by the fake claude from tests/fixtures/conv-work-turns.json: a turn cut by a question (the question never folds), a
// file written then edited, a command; then a turn that asks a permission (it never folds). A block the user never
// touched is folded, under way as done (ESC-88): folded under way, its header says what the agent does now, on a line
// that keeps its height. The block remembers its state for the conversation, a file of the block
// says its state in the live review (LR-5, « à relire ») and opens in the review, Ctrl+Shift+E folds or unfolds them
// all, and the whole reads at 1440 × 900, 1024 × 728 and the CI's 1028 × 779, in both themes; the captures go to
// ESCOUADE_E2E_SHOTS when it is set.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import { addProject, expect, send, test } from './fixture';
import { vscodeTabs, workbench } from './vscode';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const TURNS = path.join(ROOT, 'tests', 'fixtures', 'conv-work-turns.json');
const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const SIZES = [
  { width: 1440, height: 900 },
  { width: 1024, height: 728 },
  { width: 1028, height: 779 },
];

const blocks = (page: Page) => page.locator('main.conv:not(.subview) [data-testid="work-block"]');
const head = (page: Page, n: number) => blocks(page).nth(n).locator('button.hd');
/** How far the conversation is from its bottom (px): the view follows it while the agent works. */
const fromBottom = (page: Page) =>
  page.locator('main.conv:not(.subview) .scroll').evaluate((el) => el.scrollHeight - el.scrollTop - el.clientHeight);

/** The theme of the app, set as « Thème » would (its effect without its dialog). */
const theme = (page: Page, t: 'dark' | 'light') =>
  page.evaluate((t) => {
    document.documentElement.dataset.theme = t;
    document.documentElement.style.colorScheme = t;
  }, t);

test.use({ appEnv: { FAKE_CLAUDE_DEMO: TURNS } });

test('the work between two messages folds into a block above the answer; what is said to the user never folds', async ({ app }) => {
  test.setTimeout(360_000);
  const { page } = app;
  await page.setViewportSize(SIZES[0]);
  await addProject(page, app.repo);
  await send(page, 'Ajoute l’export CSV des adhérents.');

  // The question cuts the work: the block before it folded while the turn goes on (ESC-88), its header says what the
  // agent did last, the question out of every block.
  const question = page.getByTestId('question-pending');
  await expect(question).toContainText('Quel séparateur pour le CSV ?', { timeout: 60_000 });
  await expect(blocks(page)).toHaveCount(1);
  await expect(head(page, 0)).toHaveAttribute('aria-expanded', 'false');
  await expect(head(page, 0)).toHaveAccessibleName(/^Au travail, Bash git status --short, 2 étapes, 1 commande, 1 réflexion/);
  await expect(blocks(page).nth(0).getByTestId('work-now')).toBeVisible();
  await expect(page.getByText('Je regarde où la liste garde ses filtres')).toHaveCount(0);
  await expect(blocks(page).getByTestId('question-pending')).toHaveCount(0);
  await expect(page.getByText('Une question avant d’écrire :')).toBeVisible();
  await expect(blocks(page).getByText('Une question avant d’écrire :')).toHaveCount(0);
  await question.getByRole('button', { name: 'Point-virgule' }).click();

  // The turn ends: its two blocks fold, the answer below them, the question answered between them.
  const answer = page.getByText('L’export suit les filtres actifs de la liste');
  await expect(answer).toBeVisible();
  await expect(blocks(page)).toHaveCount(2);
  await expect(head(page, 0)).toHaveAttribute('aria-expanded', 'false');
  await expect(head(page, 1)).toHaveAttribute('aria-expanded', 'false');
  // LR-5: the live review says the state of each file of the turn on its chip, its header counts those to review.
  await expect(head(page, 1)).toHaveAccessibleName(
    /^Travail, 4 étapes, 1 fichier \(lignes : 6 en plus, 1 en moins\), 1 commande, 1 à relire, /,
  );
  await expect(blocks(page).nth(1).getByTestId('work-to-review')).toHaveText('1 à relire');
  await expect(blocks(page).nth(0).getByTestId('work-to-review')).toHaveCount(0);
  await expect(blocks(page).getByText('L’export suit les filtres actifs')).toHaveCount(0);
  // Folded, its thread is not drawn: the texts between its calls with it.
  await expect(page.getByText('J’ajoute l’en-tête UTF-8')).toHaveCount(0);
  const file = blocks(page).nth(1).getByTestId('work-file');
  await expect(file).toHaveText('csv.ts+6−1nouveauà relire');
  await expect(file).toHaveAttribute('data-review', 'toReview');
  await expect(file).toHaveAccessibleName('Relire src/export/csv.ts dans l’éditeur (à relire)');
  // The card of the turn counts the files without listing them again.
  await expect(page.getByTestId('turn-done')).toContainText('1 fichier modifié');
  await expect(page.getByTestId('turn-done').getByRole('list')).toHaveCount(0);

  // Unfolded at the keyboard: its thread as it came.
  await head(page, 1).focus();
  await page.keyboard.press('Enter');
  await expect(head(page, 1)).toHaveAttribute('aria-expanded', 'true');
  await expect(blocks(page).nth(1).getByText('J’ajoute l’en-tête UTF-8')).toBeVisible();
  await expect(blocks(page).nth(1).locator('.tool .row')).toHaveCount(3);

  // Ctrl+Shift+E: every block folded (one was open), then every one unfolded.
  await page.keyboard.press('Control+Shift+E');
  await expect(head(page, 0)).toHaveAttribute('aria-expanded', 'false');
  await expect(head(page, 1)).toHaveAttribute('aria-expanded', 'false');
  await page.keyboard.press('Control+Shift+E');
  await expect(head(page, 0)).toHaveAttribute('aria-expanded', 'true');
  await expect(head(page, 1)).toHaveAttribute('aria-expanded', 'true');
  await page.keyboard.press('Control+Shift+E');
  await head(page, 1).click();
  await expect(head(page, 1)).toHaveAttribute('aria-expanded', 'true');

  // The next turn asks a permission: it never folds; the work before it folded while the turn goes on, its header on
  // the command that waits, its ring turning (ESC-88).
  await send(page, 'Propose aussi le XLSX.');
  const permission = page.getByTestId('permission-pending');
  await expect(permission).toContainText('npm install exceljs');
  await expect(blocks(page)).toHaveCount(3);
  await expect(head(page, 2)).toHaveAttribute('aria-expanded', 'false');
  await expect(blocks(page).nth(2).getByTestId('work-now')).toContainText('npm install exceljs');
  await expect(blocks(page).nth(2).getByTestId('work-now-running')).toHaveClass(/(^|\s)on(\s|$)/);
  await expect(blocks(page).getByTestId('permission-pending')).toHaveCount(0);
  const liveHeight = (await blocks(page).nth(2).boundingBox())!.height;
  await permission
    .getByRole('button', { name: /^Autoriser/ })
    .first()
    .click();
  await expect(page.getByText('C’est installé')).toBeVisible();
  // Done, it stays folded, its summary back on the same line: nothing below it moves; the one opened by hand stays open.
  await expect(head(page, 2)).toHaveAttribute('aria-expanded', 'false');
  await expect(blocks(page).nth(2).getByTestId('work-now')).toHaveCount(0);
  await expect(head(page, 2)).toHaveAccessibleName(/^Travail, 3 étapes/);
  expect((await blocks(page).nth(2).boundingBox())!.height).toBe(liveHeight);
  await expect(head(page, 1)).toHaveAttribute('aria-expanded', 'true');

  // The state of the blocks is the conversation's: kept across a reload of the window.
  await page.reload();
  await expect(page.getByText('C’est installé')).toBeVisible();
  await expect(head(page, 1)).toHaveAttribute('aria-expanded', 'true');
  await expect(head(page, 2)).toHaveAttribute('aria-expanded', 'false');

  // A file of the block still to review opens in the review (LR-5): the live review turned on, the editor beside the
  // conversation, the file in the diff of its turn, from the turn's start (the project's tree is read first, slow on a
  // loaded machine).
  const csv = blocks(page).nth(1).getByTestId('work-file');
  await expect(csv).toHaveAttribute('data-review', 'toReview');
  await csv.click();
  await expect(page.locator('main.conv').first().getByTestId('live-review')).toHaveAttribute('aria-pressed', 'true');
  await expect(workbench(page)).toBeVisible({ timeout: 90_000 });
  await expect.poll(() => vscodeTabs(page), { timeout: 120_000 }).toContain('csv.ts');
  await expect(page.getByTestId('follow-base')).toHaveText('Depuis le début du tour');
});

test('the blocks read at both sizes and at the CI’s, in both themes', async ({ app }) => {
  test.setTimeout(240_000);
  const { page } = app;
  await addProject(page, app.repo);
  await send(page, 'Ajoute l’export CSV des adhérents.');
  await page.getByTestId('question-pending').getByRole('button', { name: 'Point-virgule' }).click();
  await expect(page.getByText('L’export suit les filtres actifs de la liste')).toBeVisible();
  // The turn over before the next message: sent while it ends, it would be a note of that turn, not a new one.
  await expect(page.getByTestId('turn-done')).toBeVisible();
  await send(page, 'Propose aussi le XLSX.');
  await expect(page.getByTestId('permission-pending')).toBeVisible();
  // The block under way folded (ESC-88): the view that follows the bottom of the conversation stays there.
  await expect(head(page, 2)).toHaveAttribute('aria-expanded', 'false');
  await expect.poll(() => fromBottom(page)).toBeLessThan(24);
  if (SHOTS) fs.mkdirSync(SHOTS, { recursive: true });
  for (const size of SIZES)
    for (const t of ['dark', 'light'] as const) {
      await page.setViewportSize(size);
      await theme(page, t);
      await page.mouse.move(size.width / 2, 20);
      const where = `${t} ${size.width}×${size.height}`;
      // Nothing of a block goes past the thread's column, its summary on one line.
      const over = await blocks(page).evaluateAll((els) =>
        els.flatMap((el) => {
          const col = el.closest('.msgs')!.getBoundingClientRect();
          const r = el.getBoundingClientRect();
          const hd = el.querySelector('button.hd') as HTMLElement;
          const out = [];
          if (r.left < col.left - 0.5 || r.right > col.right + 0.5) out.push(`${el.getAttribute('data-work')} leaves the column`);
          if (hd.getBoundingClientRect().height > 40) out.push(`${el.getAttribute('data-work')}'s line wraps`);
          return out;
        }),
      );
      expect.soft(over, where).toEqual([]);
      const scroll = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
      expect.soft(scroll, `no page scroll across, ${where}`).toBeLessThanOrEqual(0);
      if (SHOTS) {
        // The last block under way, folded (ESC-88): what the agent does on its line.
        await blocks(page).last().scrollIntoViewIfNeeded();
        await page.screenshot({ path: path.join(SHOTS, `conv-work-${t}-${size.width}x${size.height}.png`) });
      }
    }
  // At the CI's size, the view at the bottom (a change of size leaves the place read where it was): the turn ends, the
  // block keeps its height (the summary on its line), and the view stays at the bottom.
  await page.locator('main.conv:not(.subview) .scroll').evaluate((el) => el.scrollTo({ top: el.scrollHeight }));
  await expect.poll(() => fromBottom(page)).toBeLessThan(24);
  const live = (await blocks(page).nth(2).boundingBox())!.height;
  await page
    .getByTestId('permission-pending')
    .getByRole('button', { name: /^Autoriser/ })
    .first()
    .click();
  await expect(page.getByText('C’est installé')).toBeVisible();
  await expect(head(page, 2)).toHaveAccessibleName(/^Travail, 3 étapes/);
  expect((await blocks(page).nth(2).boundingBox())!.height).toBe(live);
  await expect.poll(() => fromBottom(page)).toBeLessThan(24);
});
