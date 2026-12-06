// La relecture en direct, LR-2 (ESC-54; docs/LIVE-REVIEW.md § 2, maquette design/live-review-2-3 A): the editor follows
// an agent. Turns played by the fake claude ($FAKE_CLAUDE_DEMO, written here): nothing opens before the eye; the eye
// opens the editor on the right of the conversation (40 / 60); three writes and a new file followed in the diff of the
// turn, each at its block, a new file in a new tab marked « A » and « pas encore vu »; a pause by the wheel, the count
// of the changes since, the editor still; never again by itself during the turn; « Reprendre » and Ctrl+Alt+R; the end
// of the turn; the eye remembered per agent; one agent followed by the editor, the one of the active pane (an agent
// without a worktree, in the project's folder). ESCOUADE_E2E_SHOTS=<folder>: the paused editor at 1440 and 1024, dark
// and light, to compare with design/live-review-2-3/captures/a-refus*.png.

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import type { Locator, Page } from '@playwright/test';
import { addProject, expect, test } from './fixture';
import { vscodeTabs, workbench } from './vscode';

const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const TURNS = path.join(os.tmpdir(), `escouade-e2e-live-review-${process.pid}.json`);

const git = (cwd: string, ...args: string[]) =>
  execFileSync('git', ['-c', 'user.email=e2e@test', '-c', 'user.name=e2e', ...args], { cwd, encoding: 'utf8' }).trim();

/** pain008.ts: 60 lines, its line n says `const ligne<n> = n;`. */
const PAIN = Array.from({ length: 60 }, (_, i) => `export const ligne${i + 1} = ${i + 1};`).join('\n') + '\n';
const MANDATES = Array.from({ length: 12 }, (_, i) => `export const mandat${i + 1} = 'RUM-${i + 1}';`).join('\n') + '\n';
const TEST_FILE = Array.from({ length: 20 }, (_, i) => `// le test ${i + 1}`).join('\n') + '\n';

const DEMO = {
  'Prépare le lot.': [
    { text: 'Je prépare le lot.' },
    { tool: 'Edit', file: 'src/sepa/mandates.ts', old: "mandat3 = 'RUM-3'", new: "mandat3 = 'RUM-0003'" },
    { text: 'Lot prêt.' },
  ],
  'Ajoute le mandat.': [
    { text: 'Je modifie le générateur.' },
    { tool: 'Edit', file: 'src/sepa/mandates.ts', old: "mandat9 = 'RUM-9'", new: "mandat9 = 'RUM-0009'" },
    { tool: 'Edit', file: 'src/sepa/pain008.ts', old: 'ligne40 = 40;', new: 'ligne40 = 4000;\nexport const mandatLigne40 = true;' },
    { gate: 'pause' },
    { tool: 'Edit', file: 'src/sepa/pain008.ts', old: 'ligne5 = 5;', new: 'ligne5 = 500;' },
    { tool: 'Write', file: 'tests/sepa/pain008.test.ts', content: TEST_FILE },
    { gate: 'end' },
    { text: 'Le mandat est en place.' },
  ],
};

test.use({ appEnv: { FAKE_CLAUDE_DEMO: TURNS } });

const conv = (page: Page) => page.locator('main.conv').first();
const eye = (page: Page) => conv(page).getByTestId('live-review');
const chip = (page: Page) => page.getByTestId('follow-chip');

/** A message to the agent of the conversation shown (its composer, not a field of VS Code). */
async function say(page: Page, text: string) {
  const box = conv(page).getByRole('textbox').last();
  await box.fill(text);
  await box.press('Enter');
}

/** The tab of the view whose label is `name`. */
const tab = (page: Page, name: string) =>
  workbench(page)
    .locator('.tabs-container .tab')
    .filter({ has: page.locator('.label-name', { hasText: new RegExp(`^${name.replace(/\./g, '\\.')}$`) }) });

/** The badges VS Code draws after a tab's name (`::after` of its label): « A », « ● »… */
const badges = (t: Locator) =>
  t.evaluate((el) =>
    [el, ...el.querySelectorAll('*')]
      .map((n) => /^"(.+)"$/.exec(getComputedStyle(n, '::after').content)?.[1] ?? '')
      .filter((s) => s.trim())
      .join(' '),
  );

/** The diff editor on screen: its file's side (inline: the only one), its scroll. */
const diff = (page: Page) => workbench(page).locator('.editor-instance .monaco-diff-editor').first();
const fileSide = (page: Page) => diff(page).locator('.editor.modified .view-lines:not([monaco-view-zone])').first();
/** The text of the first line on screen of the file's side: the place read, which a write above it does not move (LR-6). */
const topLine = (page: Page) =>
  fileSide(page).evaluate((el) => {
    const top = el.closest('.monaco-scrollable-element')!.getBoundingClientRect().top;
    const lines = [...el.querySelectorAll('.view-line')]
      .map((l) => ({ y: l.getBoundingClientRect().top, t: l.textContent ?? '' }))
      .filter((x) => x.y >= top - 2)
      .sort((a, b) => a.y - b.y);
    return lines[0]?.t.replace(/ /g, ' ') ?? '';
  });

/** The active tab's label. */
const activeTab = (page: Page) => workbench(page).locator('.tabs-container .tab.active .label-name').first().textContent();

const theme = (page: Page, t: 'dark' | 'light') =>
  page.evaluate((t) => {
    document.documentElement.dataset.theme = t;
    document.documentElement.style.colorScheme = t;
  }, t);

test('the editor follows the agent: the eye, the diff of the turn, a tab per file, the pause and the resume', async ({ app }) => {
  test.skip(process.platform !== 'win32', 'WebView2: driven by its DevTools protocol');
  test.setTimeout(600_000);
  const { page } = app;
  fs.writeFileSync(TURNS, JSON.stringify(DEMO));
  for (const g of ['pause', 'end']) fs.rmSync(`${TURNS}.${g}`, { force: true });
  page.on('pageerror', (e) => console.log(`pageerror: ${e.stack ?? e}`.slice(0, 1500)));
  fs.mkdirSync(path.join(app.repo, 'src', 'sepa'), { recursive: true });
  fs.writeFileSync(path.join(app.repo, 'src', 'sepa', 'pain008.ts'), PAIN);
  fs.writeFileSync(path.join(app.repo, 'src', 'sepa', 'mandates.ts'), MANDATES);
  git(app.repo, 'add', '-A');
  git(app.repo, 'commit', '-qm', 'Le générateur SEPA');
  await page.setViewportSize({ width: 1440, height: 900 });
  // No worktree: the agent writes in the project's folder, followed there (LR6).
  await addProject(page, app.repo);
  const card = page.locator('aside.side .agent.card').first();
  const agentId = (await card.getAttribute('data-agent'))!;

  // 1. Without the eye, an agent's writes open nothing.
  await say(page, 'Prépare le lot.');
  await expect(conv(page).getByText('Lot prêt.')).toBeVisible({ timeout: 60_000 });
  await page.waitForTimeout(1500);
  await expect(page.getByTestId('vscode-view')).toHaveCount(0);
  await expect(eye(page)).toHaveAttribute('aria-pressed', 'false');
  // Its name, given by its first message.
  await expect(conv(page).locator('h1')).not.toHaveText('agent-1', { timeout: 30_000 });
  const name = ((await conv(page).locator('h1').textContent()) ?? '').trim();

  // 2. The eye: the editor on the right of the conversation (40 / 60), the follow on, the card's small eye.
  await eye(page).click();
  await expect(eye(page)).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByTestId('vscode-view')).toBeVisible();
  await expect(workbench(page)).toBeVisible({ timeout: 90_000 });
  const left = await page.locator(`[data-pane-key="agent:${agentId}"]`).boundingBox();
  const right = await page.locator('[data-pane-key="editor"]').boundingBox();
  expect(left && right && right.x > left.x).toBe(true);
  const share = right!.width / (left!.width + right!.width);
  expect(share, 'the editor takes 60 %').toBeGreaterThan(0.55);
  expect(share).toBeLessThan(0.65);
  await expect(page.locator(`[data-pane-key="agent:${agentId}"]`)).toHaveAttribute('data-pane-active', 'true');
  await expect(card.getByTestId('card-live-review')).toBeVisible();
  // Its turn is over: nothing to follow until the next one.
  await expect(chip(page)).toHaveAttribute('data-state', 'done');
  await expect(chip(page)).toContainText('Tour fini');

  // 3. A turn: each file written opens in the diff of the turn, in a tab of its own, at its block.
  await say(page, 'Ajoute le mandat.');
  await expect(chip(page)).toHaveAttribute('data-state', 'follows', { timeout: 60_000 });
  await expect(chip(page)).toContainText(`Suit ${name}`);
  await expect.poll(() => vscodeTabs(page), { timeout: 60_000 }).toEqual(expect.arrayContaining(['mandates.ts', 'pain008.ts']));
  await expect.poll(() => activeTab(page)).toBe('pain008.ts');
  // The diff of the turn, inline by default, at its block: line 40 of 60 is on screen.
  await expect(diff(page)).toBeVisible();
  await expect(diff(page)).not.toHaveClass(/side-by-side/);
  await expect(fileSide(page)).toContainText('ligne40 = 4000;');
  await expect(fileSide(page)).toContainText('mandatLigne40');
  await expect(fileSide(page)).not.toContainText('ligne1 = 1;');
  await expect(page.getByTestId('follow-base')).toHaveText('Depuis le début du tour');
  await expect(tab(page, 'pain008.ts')).toHaveCount(1);

  // 4. The wheel over the editor takes the hand: paused, the editor still.
  await diff(page).hover();
  await page.mouse.wheel(0, 120);
  await expect(chip(page)).toHaveAttribute('data-state', 'paused');
  await expect(chip(page)).toContainText('En pause');
  await page.waitForTimeout(500);
  const still = await topLine(page);

  // Two more changes while paused: counted, opened behind, the editor unmoved; the new file marked « A » and unseen.
  fs.writeFileSync(`${TURNS}.pause`, '');
  await expect(page.getByTestId('follow-since')).toHaveText('2', { timeout: 60_000 });
  await expect.poll(() => vscodeTabs(page)).toContain('pain008.test.ts');
  expect(await activeTab(page)).toBe('pain008.ts');
  // The block written above it (line 5) pushes the text down: the place read stays on screen (LR-6, ESC-58).
  await expect.poll(() => topLine(page), { timeout: 5_000 }).toBe(still);
  await expect.poll(() => badges(tab(page, 'pain008.test.ts'))).toMatch(/A/);
  expect(await badges(tab(page, 'pain008.test.ts'))).toContain('●');
  // Never again by itself during the turn.
  await page.waitForTimeout(3000);
  await expect(chip(page)).toHaveAttribute('data-state', 'paused');
  expect(await activeTab(page)).toBe('pain008.ts');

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
        await page.screenshot({ path: path.join(SHOTS, `live-review-pause${t === 'light' ? '-clair' : ''}${size.name}.png`) });
      }
    }
    await theme(page, 'dark');
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.waitForTimeout(800);
    await expect(chip(page)).toHaveAttribute('data-state', 'paused');
  }

  // 5. « Reprendre »: the last change shown (the new file), seen.
  await page.getByTestId('follow-resume').click();
  await expect(chip(page)).toHaveAttribute('data-state', 'follows');
  await expect.poll(() => activeTab(page)).toBe('pain008.test.ts');
  await expect(fileSide(page)).toContainText('le test 1');
  await expect.poll(() => badges(tab(page, 'pain008.test.ts'))).not.toContain('●');
  if (SHOTS) await page.screenshot({ path: path.join(SHOTS, 'live-review-suit.png') });

  // A press in the text takes the hand too; Ctrl+Alt+R gives it back.
  await fileSide(page).click();
  await expect(chip(page)).toHaveAttribute('data-state', 'paused');
  await page.keyboard.press('Control+Alt+r');
  await expect(chip(page)).toHaveAttribute('data-state', 'follows');

  // 6. The end of the turn.
  fs.writeFileSync(`${TURNS}.end`, '');
  await expect(conv(page).getByText('Le mandat est en place.')).toBeVisible({ timeout: 60_000 });
  await expect(chip(page)).toHaveAttribute('data-state', 'done');

  // 7. The eye is the agent's: another agent has it off; the first one keeps it, across a reload of the window. The new
  // agent comes in the active pane: the conversation's, not the editor's.
  await conv(page).locator('h1').click();
  await expect(page.locator(`[data-pane-key="agent:${agentId}"]`)).toHaveAttribute('data-pane-active', 'true');
  await page.keyboard.press('Control+N');
  await expect(page.locator('aside.side .agent.card')).toHaveCount(2);
  const other = page.locator('aside.side .agent.card').nth(1);
  const otherId = (await other.getAttribute('data-agent'))!;
  await other.click();
  await expect(conv(page).locator('h1')).toHaveText('agent-2');
  await expect(eye(page)).toHaveAttribute('aria-pressed', 'false');
  await expect(other.getByTestId('card-live-review')).toHaveCount(0);
  await expect(card.getByTestId('card-live-review')).toBeVisible();
  // Not followed: the editor stays on the first one.
  await expect(chip(page)).toContainText(name);

  // 8. One agent per editor, the one of the active pane: the second one's eye on, it is followed; the first one's
  // conversation active again, the editor follows it again.
  await eye(page).click();
  await expect(eye(page)).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator(`[data-pane-key="agent:${otherId}"]`)).toBeVisible();
  await expect(chip(page)).not.toContainText(name);
  await expect(chip(page)).toContainText('agent-2');
  await card.click();
  await expect(conv(page).locator('h1')).toHaveText(name);
  await expect(chip(page)).toContainText(name);
  await expect(page.locator('[data-pane-key="editor"]')).toHaveCount(1);

  await page.reload();
  await expect(page.locator('aside.side .agent.card').first().getByTestId('card-live-review')).toBeVisible({ timeout: 60_000 });
  await card.click();
  await expect(eye(page)).toHaveAttribute('aria-pressed', 'true');
  fs.rmSync(TURNS, { force: true });
  for (const g of ['pause', 'end']) fs.rmSync(`${TURNS}.${g}`, { force: true });
});
