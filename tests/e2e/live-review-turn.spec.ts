// La relecture en direct, LR-5 (ESC-57; docs/LIVE-REVIEW.md § 4, maquette design/live-review-2-3 A `#fin`): the review of
// the turn. With the fake Claude Code (its turns in $FAKE_CLAUDE_DEMO): at the end of a turn, the view « Relecture du
// tour » of VS Code's side bar lists each file with its state and +N −M, its icon a badge; the floating bar
// « ‹ 1 sur 3 › · 3 à relire · Tout garder »; ‹ ›, Alt+↓ and a row of the list go to the files to review; a block kept
// marks its file « relu », in the list, the bar and the block « Travail » of the conversation (« · 2 à relire » in its
// header, the state on each chip); « Tout garder » reviews it all; a write the agent waits on makes it « Tout accepter
// (1 demande) », which accepts it and says so. Then « Valider » of a ticket « À tester » whose agent wrote two files:
// « 0 fichier sur 2 relu », each file opens in the review, and with « Relire avant de valider » on, a confirmation that
// never blocks.
// ESCOUADE_E2E_SHOTS=<folder>: the end of the turn in both themes at 1440 and 1024, to compare with
// design/live-review-2-3/captures/a-fin*.png.

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { addProject, closeSettings, expect, openSettingsPage, test } from './fixture';
import { vscodeTabs, workbench } from './vscode';

const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const TURNS = path.join(os.tmpdir(), `escouade-e2e-live-turn-${process.pid}.json`);

const git = (cwd: string, ...args: string[]) =>
  execFileSync('git', ['-c', 'user.email=e2e@test', '-c', 'user.name=e2e', ...args], { cwd, encoding: 'utf8' }).trim();

const PAIN = Array.from({ length: 60 }, (_, i) => `export const ligne${i + 1} = ${i + 1};`).join('\n') + '\n';
const MANDATES = Array.from({ length: 12 }, (_, i) => `export const mandat${i + 1} = 'RUM-${i + 1}';`).join('\n') + '\n';
const TEST_FILE = Array.from({ length: 20 }, (_, i) => `// le test ${i + 1}`).join('\n') + '\n';

const DEMO = {
  'Ajoute le mandat.': [
    { text: 'Je modifie le générateur.' },
    { tool: 'Edit', file: 'src/sepa/mandates.ts', old: "mandat3 = 'RUM-3'", new: "mandat3 = 'RUM-0003'" },
    { tool: 'Edit', file: 'src/sepa/pain008.ts', old: 'ligne40 = 40;', new: 'ligne40 = 4000;\nexport const mandatLigne40 = true;' },
    { tool: 'Write', file: 'tests/sepa/pain008.test.ts', content: TEST_FILE },
    { text: 'C’est fait : chaque transaction porte son mandat.' },
  ],
  'Écris le lot.': [
    { tool: 'Edit', file: 'src/sepa/mandates.ts', old: "mandat9 = 'RUM-9'", new: "mandat9 = 'RUM-0009'" },
    { tool: 'Write', file: 'tests/fixtures/lot-12.xml', content: '<lot n="12"/>\n', ask: true },
    { text: 'Le lot est écrit.' },
  ],
};

const conv = (page: Page) => page.locator('main.conv').first();
const eye = (page: Page) => conv(page).getByTestId('live-review');

async function say(page: Page, text: string) {
  const box = conv(page).getByRole('textbox').last();
  await box.fill(text);
  await box.press('Enter');
}

/** A row of the view « Relecture du tour »: its name, then its state (« pain008.ts, à relire, +2 −1 »). */
const row = (page: Page, name: string) => workbench(page).getByRole('treeitem', { name: new RegExp(`^${name.replace(/\./g, '\\.')}, `) });
const rows = (page: Page) => workbench(page).locator('.tree-explorer-viewlet-tree-view .monaco-list-row');
/** The title of the view: « 1 sur 3 relus ». */
const message = (page: Page) => workbench(page).locator('.tree-explorer-viewlet-tree-view .message');
/** The badge of its icon in the activity bar. */
const badge = (page: Page) => workbench(page).locator('.activitybar .action-item:has(.codicon-checklist) .badge-content');
const turnBar = (page: Page) => page.getByTestId('turn-bar');
const activeTab = (page: Page) => workbench(page).locator('.tabs-container .tab.active .label-name').first().textContent();
const fileSide = (page: Page) =>
  workbench(page).locator('.editor-instance .monaco-diff-editor').first().locator('.editor.modified .view-lines').first();
const toast = (page: Page, text: string | RegExp) => page.locator('.toasts .toast').filter({ hasText: text });
const work = (page: Page) => conv(page).getByTestId('work-block').last();
const chipOf = (page: Page, name: string) => work(page).getByTestId('work-file').filter({ hasText: name });

const theme = (page: Page, t: 'dark' | 'light') =>
  page.evaluate((t) => {
    document.documentElement.dataset.theme = t;
    document.documentElement.style.colorScheme = t;
  }, t);

test.describe('the review of the turn', () => {
  test.use({ appEnv: { FAKE_CLAUDE_DEMO: TURNS } });

  test('the end of a turn: the list, ‹ ›, a file kept, Tout garder, then Tout accepter (1 demande)', async ({ app }) => {
    test.skip(process.platform !== 'win32', 'WebView2: driven by its DevTools protocol');
    test.setTimeout(600_000);
    const { page } = app;
    fs.writeFileSync(TURNS, JSON.stringify(DEMO));
    page.on('pageerror', (e) => console.log(`pageerror: ${e.stack ?? e}`.slice(0, 1500)));
    fs.mkdirSync(path.join(app.repo, 'src', 'sepa'), { recursive: true });
    fs.writeFileSync(path.join(app.repo, 'src', 'sepa', 'pain008.ts'), PAIN);
    fs.writeFileSync(path.join(app.repo, 'src', 'sepa', 'mandates.ts'), MANDATES);
    git(app.repo, 'add', '-A');
    git(app.repo, 'commit', '-qm', 'Le générateur SEPA');
    await page.setViewportSize({ width: 1440, height: 900 });
    await addProject(page, app.repo);

    await eye(page).click();
    await expect(workbench(page)).toBeVisible({ timeout: 90_000 });
    await say(page, 'Ajoute le mandat.');
    await expect(conv(page).getByText('C’est fait : chaque transaction porte son mandat.')).toBeVisible({ timeout: 60_000 });

    // 1. The end of the turn: the view opens by itself (1440 px), each file with its state and its counts.
    await expect(rows(page)).toHaveCount(3, { timeout: 60_000 });
    await expect(row(page, 'mandates.ts')).toHaveAccessibleName('mandates.ts, à relire, +1 −1');
    await expect(row(page, 'pain008.ts')).toHaveAccessibleName('pain008.ts, à relire, +2 −1');
    await expect(row(page, 'pain008.test.ts')).toHaveAccessibleName('pain008.test.ts, à relire, +20 −0');
    await expect(message(page)).toHaveText('0 sur 3 relu');
    await expect(badge(page)).toHaveText('3');
    await expect(turnBar(page).getByTestId('turn-left')).toHaveText('3 à relire');
    await expect(turnBar(page).getByTestId('turn-keep-all')).toHaveText('Tout garder');
    // The block « Travail » of the conversation: « · 3 à relire », each chip « à relire ».
    await expect(work(page).getByTestId('work-to-review')).toHaveText('3 à relire');
    await expect(work(page).locator('[data-testid="work-file"][data-review="toReview"]')).toHaveCount(3);

    // 2. A row opens its file; › goes round to the first file to review, Alt+↓ to the next, ‹ back.
    await row(page, 'pain008.test.ts').click();
    await expect.poll(() => activeTab(page)).toBe('pain008.test.ts');
    await expect(turnBar(page).getByTestId('turn-at')).toHaveText('3 sur 3');
    await turnBar(page).getByTestId('turn-next').click();
    await expect.poll(() => activeTab(page)).toBe('mandates.ts');
    await expect(turnBar(page).getByTestId('turn-at')).toHaveText('1 sur 3');
    await fileSide(page).click();
    await page.keyboard.press('Alt+ArrowDown');
    await expect.poll(() => activeTab(page)).toBe('pain008.ts');
    await expect(turnBar(page).getByTestId('turn-at')).toHaveText('2 sur 3');
    await turnBar(page).getByTestId('turn-prev').click();
    await expect.poll(() => activeTab(page)).toBe('mandates.ts');
    await row(page, 'pain008.test.ts').click();
    await expect.poll(() => activeTab(page)).toBe('pain008.test.ts');

    // 3. A file kept (« Garder » on its only block, LR-4): « relu » in the list, the bar, the chip and the header.
    await row(page, 'mandates.ts').click();
    await expect.poll(() => activeTab(page)).toBe('mandates.ts');
    await workbench(page).getByTestId('review-keep').first().click();
    await expect(row(page, 'mandates.ts')).toHaveAccessibleName('mandates.ts, relu, +1 −1');
    await expect(message(page)).toHaveText('1 sur 3 relu');
    await expect(badge(page)).toHaveText('2');
    await expect(turnBar(page).getByTestId('turn-left')).toHaveText('2 à relire');
    await expect(chipOf(page, 'mandates.ts')).toHaveAttribute('data-review', 'reviewed');
    await expect(work(page).getByTestId('work-to-review')).toHaveText('2 à relire');
    // ‹ › now skip it: from pain008.test.ts, › is pain008.ts, and › again pain008.test.ts.
    await row(page, 'pain008.test.ts').click();
    await turnBar(page).getByTestId('turn-next').click();
    await expect.poll(() => activeTab(page)).toBe('pain008.ts');
    await turnBar(page).getByTestId('turn-next').click();
    await expect.poll(() => activeTab(page)).toBe('pain008.test.ts');

    if (SHOTS) {
      fs.mkdirSync(SHOTS, { recursive: true });
      for (const size of [
        { width: 1440, height: 900, name: '' },
        { width: 1024, height: 728, name: '-1024' },
      ]) {
        await page.setViewportSize(size);
        for (const t of ['dark', 'light'] as const) {
          await theme(page, t);
          await page.waitForTimeout(1200);
          await page.screenshot({ path: path.join(SHOTS, `live-review-fin${t === 'light' ? '-clair' : ''}${size.name}.png`) });
        }
      }
      await theme(page, 'dark');
      await page.setViewportSize({ width: 1440, height: 900 });
      await page.waitForTimeout(800);
    }

    // 4. « Tout garder »: everything reviewed, nothing changed on the disk; the turn over and all reviewed, its review
    // is erased: no bar, no badge, no state on the chips.
    const pain = fs.readFileSync(path.join(app.repo, 'src', 'sepa', 'pain008.ts'), 'utf8');
    await turnBar(page).getByTestId('turn-keep-all').click();
    await expect(toast(page, '2 fichiers gardés').last()).toBeVisible();
    await expect(turnBar(page)).toHaveCount(0);
    await expect(badge(page)).toBeHidden();
    await expect(rows(page)).toHaveCount(0);
    await expect(work(page).getByTestId('work-to-review')).toHaveCount(0);
    await expect(work(page).locator('[data-testid="work-file"][data-review]')).toHaveCount(0);
    expect(fs.readFileSync(path.join(app.repo, 'src', 'sepa', 'pain008.ts'), 'utf8')).toBe(pain);

    // 5. A write the agent waits on: « Tout accepter (1 demande) » accepts it and says so; what it writes then is to review.
    await say(page, 'Écris le lot.');
    await expect(turnBar(page).getByTestId('turn-keep-all')).toHaveText('Tout accepter (1 demande)', { timeout: 60_000 });
    await expect(row(page, 'mandates.ts')).toHaveAccessibleName('mandates.ts, à relire, +1 −1');
    await turnBar(page).getByTestId('turn-keep-all').click();
    await expect(toast(page, /1 fichier gardé · 1 demande acceptée/).last()).toBeVisible();
    await expect(conv(page).getByText('Le lot est écrit.')).toBeVisible({ timeout: 60_000 });
    await expect(fs.existsSync(path.join(app.repo, 'tests', 'fixtures', 'lot-12.xml'))).toBe(true);
    await expect(row(page, 'lot-12.xml')).toHaveAccessibleName(/^lot-12\.xml, à relire/);
    await expect(row(page, 'mandates.ts')).toHaveAccessibleName(/^mandates\.ts, relu/);
    await expect(turnBar(page).getByTestId('turn-keep-all')).toHaveText('Tout garder');
    await expect(turnBar(page).getByTestId('turn-left')).toHaveText('1 à relire');
    fs.rmSync(TURNS, { force: true });
  });
});

test.describe('« Valider » and the review', () => {
  test('« 0 fichier sur 2 relu », a file opened in the review, « Relire avant de valider » asks without blocking', async ({ app }) => {
    test.skip(process.platform !== 'win32', 'WebView2: driven by its DevTools protocol');
    test.setTimeout(600_000);
    const { page } = app;
    page.on('pageerror', (e) => console.log(`pageerror: ${e.stack ?? e}`.slice(0, 1500)));
    await page.setViewportSize({ width: 1440, height: 900 });
    await addProject(page, app.repo);

    // « Relire avant de valider », in the Kanban's settings: off by default.
    await page.getByRole('button', { name: 'Réglages (Ctrl+,)' }).click();
    const settings = page.getByRole('dialog', { name: 'Réglages' });
    await openSettingsPage(settings, 'Kanban');
    const setting = settings.getByRole('switch', { name: 'Relire avant de valider' });
    await expect(setting).toHaveAttribute('aria-checked', 'false');
    await setting.click();
    await expect(setting).toHaveAttribute('aria-checked', 'true');
    await closeSettings(settings);

    // A ticket whose agent writes two files by its Write tool: to test once its criteria are met.
    await page.getByRole('button', { name: /^Kanban/ }).click();
    const col = (name: string) => page.getByRole('region', { name });
    await page.getByRole('button', { name: 'Nouveau ticket' }).click();
    const dialog = page.getByRole('dialog', { name: 'Nouveau ticket' });
    await dialog.getByRole('textbox', { name: 'Titre du ticket' }).fill('Mandat SEPA [ok] [relecture]');
    await dialog.getByRole('button', { name: 'Ajouter', exact: true }).click();
    const card = col('À tester').locator('.card');
    await expect(card).toHaveCount(1, { timeout: 120_000 });

    // « 0 fichier sur 2 relu », each file not reviewed listed.
    const count = card.getByTestId('review-count');
    await expect(count).toContainText('0 fichier sur 2 relu', { timeout: 60_000 });
    await expect(count.getByTestId('review-count-file')).toHaveText([/-a\.ts$/, /-b\.ts$/]);
    if (SHOTS) {
      fs.mkdirSync(SHOTS, { recursive: true });
      await card.screenshot({ path: path.join(SHOTS, 'live-review-valider.png') });
    }

    // « Valider »: the confirmation, which never blocks: cancelled, the ticket stays to test.
    const approve = card.getByRole('button', { name: 'Valider et merger' });
    await approve.click();
    const confirm = page.getByRole('dialog', { name: /^Valider DEM-\d+ sans tout relire \?$/ });
    await expect(confirm).toContainText('2 fichiers ne sont pas relus. Valider quand même ?');
    if (SHOTS) {
      await page.waitForTimeout(600);
      await page.screenshot({ path: path.join(SHOTS, 'live-review-valider-confirmer.png') });
    }
    await confirm.getByRole('button', { name: 'Annuler' }).click();
    await expect(confirm).toBeHidden();
    await expect(card).toHaveCount(1);

    // A file not reviewed opens in the review: the editor beside its agent's conversation, the follow on.
    await count.getByTestId('review-count-file').first().click();
    await expect(workbench(page)).toBeVisible({ timeout: 90_000 });
    await expect.poll(() => vscodeTabs(page), { timeout: 60_000 }).toEqual(expect.arrayContaining([expect.stringMatching(/-a\.ts$/)]));
    await expect(eye(page)).toHaveAttribute('aria-pressed', 'true');
    await expect(turnBar(page).getByTestId('turn-left')).toHaveText('2 à relire');

    // Back to the Kanban: « Valider quand même » validates.
    await page.getByRole('button', { name: /^Kanban/ }).click();
    await col('À tester').getByRole('button', { name: 'Valider et merger' }).click();
    await page
      .getByRole('dialog', { name: /sans tout relire/ })
      .getByRole('button', { name: 'Valider quand même' })
      .click();
    await expect(col('Terminé').locator('.card')).toHaveCount(1, { timeout: 60_000 });
  });
});
