// La relecture en direct, LR-4 (ESC-56; docs/LIVE-REVIEW.md § 3.2 to 3.4, maquette design/live-review-2-3 A `#refus`):
// after a write, a block kept or refused in the diff of the turn, in Édits auto. With the fake Claude Code (its turns in
// $FAKE_CLAUDE_DEMO, gated): « Garder » marks the block, « Refuser… » undoes it on the disk without touching its
// neighbours and holds the note in the outbox (the delay of 4 s), its line in the work of the turn, the note read by the
// fake (its stdin); a refusal whose hash changed (the agent wrote the file while the reason was typed) refused, the reason
// kept; a kept block the agent changes back « à relire »; « Annuler » puts the block back and takes the note out;
// « Refuser le fichier… » gives back its start. With the fake Codex: the note goes into its turn (turn/steer), said back.
// ESCOUADE_E2E_SHOTS=<folder>: the editor with a reason open, to compare with design/live-review-2-3/captures/a-refus.png.

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { addProject, expect, FAKE_CODEX, seeInWork, test, type App } from './fixture';
import { vscodeTabs, workbench } from './vscode';

const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const TURNS = path.join(os.tmpdir(), `escouade-e2e-live-refuse-${process.pid}.json`);

const git = (cwd: string, ...args: string[]) =>
  execFileSync('git', ['-c', 'user.email=e2e@test', '-c', 'user.name=e2e', ...args], { cwd, encoding: 'utf8' }).trim();

/** pain008.ts: 60 lines, its line n says `export const ligne<n> = n;`. */
const PAIN = Array.from({ length: 60 }, (_, i) => `export const ligne${i + 1} = ${i + 1};`).join('\n') + '\n';

const DEMO = {
  'Corrige le générateur.': [
    { text: 'Je corrige le générateur.' },
    { tool: 'Edit', file: 'src/sepa/pain008.ts', old: 'ligne5 = 5;', new: 'ligne5 = 500;' },
    { tool: 'Edit', file: 'src/sepa/pain008.ts', old: 'ligne40 = 40;', new: 'ligne40 = 4000;\nexport const mandatLigne40 = true;' },
    { tool: 'Edit', file: 'src/sepa/pain008.ts', old: 'ligne50 = 50;', new: 'ligne50 = 5000;' },
    { gate: 'a' },
    // The kept block changed after the decision; the file changed while a reason is typed.
    { tool: 'Edit', file: 'src/sepa/pain008.ts', old: 'ligne5 = 500;', new: 'ligne5 = 5000;' },
    { gate: 'b' },
    { text: 'Le générateur est corrigé.' },
  ],
};

const conv = (page: Page) => page.locator('main.conv').first();
const eye = (page: Page) => conv(page).getByTestId('live-review');

async function say(page: Page, text: string) {
  const box = conv(page).getByRole('textbox').last();
  await box.fill(text);
  await box.press('Enter');
}

/** The line laid above the block that starts at `line` of the file (its rank among the blocks, from 1). */
const bar = (page: Page, n: number) =>
  workbench(page)
    .getByTestId('review-block')
    .nth(n - 1);
const bars = (page: Page) => workbench(page).getByTestId('review-block');
/**
 * Monaco draws only the zones in its view (the others `display: none`), and its scrollbar lies over its last line: its
 * editor scrolled until the whole line shows, away from its edges.
 */
async function reveal(page: Page, n: number) {
  const b = bar(page, n);
  const editor = b.locator('xpath=ancestor::div[contains(concat(" ", @class, " "), " monaco-editor ")][1]');
  for (let i = 0; i < 40; i++) {
    const box = await editor.boundingBox();
    if (!box) break;
    const at = (await b.isVisible()) ? await b.boundingBox() : null;
    if (at && at.y >= box.y + 4 && at.y + at.height <= box.y + box.height - 24) break;
    // Hidden: up first, then down; drawn: towards it.
    const dy = at ? (at.y < box.y + 4 ? -200 : 200) : i < 20 ? -300 : 300;
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.wheel(0, dy);
    await page.waitForTimeout(80);
  }
  await expect(b).toBeVisible();
  return b;
}
const toast = (page: Page, text: string | RegExp) => page.locator('.toasts .toast').filter({ hasText: text });

/** What the fake claude read on its input (every user message, as JSON lines). */
const stdinOf = (app: App) => {
  const file = path.join(app.root, 'fake-claude.stdin.jsonl');
  return fs.existsSync(file) ? fs.readFileSync(file, 'utf8') : '';
};

const open = (gate: string) => fs.writeFileSync(`${TURNS}.${gate}`, '');

test.describe('refusing a block written, with Claude Code', () => {
  test.use({
    appEnv: { FAKE_CLAUDE_DEMO: TURNS },
    // Édits auto, and a delay before a message goes during a turn (the fixture's is 0).
    preStart: { run: () => ({ agentMode: 'acceptEdits', midTurnDelaySecs: 4 }) },
  });

  test('keeps a block, refuses one, the note held then read by the agent during its turn, Annuler, the file refused', async ({ app }) => {
    test.skip(process.platform !== 'win32', 'WebView2: driven by its DevTools protocol');
    test.setTimeout(600_000);
    const { page } = app;
    fs.writeFileSync(TURNS, JSON.stringify(DEMO));
    for (const g of ['a', 'b']) fs.rmSync(`${TURNS}.${g}`, { force: true });
    page.on('pageerror', (e) => console.log(`pageerror: ${e.stack ?? e}`.slice(0, 1500)));
    const pain = path.join(app.repo, 'src', 'sepa', 'pain008.ts');
    fs.mkdirSync(path.dirname(pain), { recursive: true });
    fs.writeFileSync(pain, PAIN);
    git(app.repo, 'add', '-A');
    git(app.repo, 'commit', '-qm', 'Le générateur SEPA');
    const disk = () => fs.readFileSync(pain, 'utf8');
    await page.setViewportSize({ width: 1440, height: 900 });
    await addProject(page, app.repo);

    await eye(page).click();
    await expect(workbench(page)).toBeVisible({ timeout: 90_000 });
    await say(page, 'Corrige le générateur.');
    await expect.poll(() => vscodeTabs(page), { timeout: 60_000 }).toContain('pain008.ts');
    // Three blocks written, each with its line: « Bloc n sur 3 », Garder, Refuser…
    await expect(bars(page)).toHaveCount(3, { timeout: 60_000 });
    await expect(bar(page, 1)).toContainText('Bloc 1 sur 3');
    await expect(bar(page, 2)).toHaveAttribute('data-state', 'toReview');

    // 1. « Garder »: the block reviewed, nothing changes on the disk.
    const before = disk();
    await (await reveal(page, 1)).getByTestId('review-keep').click();
    await expect(bar(page, 1)).toHaveAttribute('data-state', 'kept');
    await expect(bar(page, 1)).toContainText('Gardé');
    expect(disk()).toBe(before);

    // 2. « Refuser… » the second block, its reason, Ctrl+Entrée: undone on the disk, its neighbours untouched.
    await (await reveal(page, 2)).getByTestId('review-refuse').click();
    const reason = workbench(page).getByTestId('review-reason').locator('textarea');
    await expect(reason).toBeFocused();
    await reason.fill('Garde la ligne 40 telle quelle');
    if (SHOTS) {
      fs.mkdirSync(SHOTS, { recursive: true });
      await page.screenshot({ path: path.join(SHOTS, 'live-review-refus.png') });
    }
    await reason.press('Control+Enter');
    await expect.poll(disk).toContain('ligne40 = 40;');
    expect(disk()).not.toContain('mandatLigne40');
    expect(disk()).toContain('ligne5 = 500;');
    expect(disk()).toContain('ligne50 = 5000;');
    await expect(toast(page, 'Bloc de pain008.ts défait').last()).toBeVisible();
    // The block keeps its line, refused; the others keep their state.
    const refused = workbench(page).locator('[data-testid="review-block"][data-state="refused"]');
    await expect(refused).toHaveCount(1);
    await expect(bar(page, 1)).toHaveAttribute('data-state', 'kept');

    // 3. The note held in the outbox (4 s), its line in the conversation, then read by the agent, its turn going on.
    const held = conv(page).locator('[data-testid="review-line"][data-status="held"]');
    await expect(held).toBeVisible();
    await expect(held).toContainText('Tu as refusé un bloc de pain008.ts');
    await expect(held.getByTestId('review-note')).toContainText('l. 40-41');
    await expect(held.getByTestId('review-note')).toContainText('Garde la ligne 40 telle quelle');
    await expect.poll(() => stdinOf(app), { timeout: 30_000 }).toContain('Garde la ligne 40 telle quelle');
    expect(stdinOf(app)).toContain("Relecture de l'utilisateur : j'ai défait ton changement de `src/sepa/pain008.ts`, l. 40-41");
    await expect(held).toHaveCount(0);
    // A line of the turn's work, not a bubble; the turn still at work (never interrupted).
    // The block of the work folded while the turn goes on (ESC-88): unfolded by its header to read it.
    const line = conv(page).locator('.work-item [data-testid="review-line"]');
    await seeInWork(page, line);
    await expect(line).toContainText('« Garde la ligne 40 telle quelle »');
    await expect(conv(page).locator('.msg .bubble').filter({ hasText: 'Relecture de l' })).toHaveCount(0);
    await expect(page.getByTestId('follow-chip')).not.toHaveAttribute('data-state', 'done');

    // 4. A refusal whose hash changed: the reason typed, the agent writes the file meanwhile (and changes the kept
    // block: to review again); the refusal is refused, nothing touched, the reason kept; sent again, it goes.
    await (await reveal(page, 3)).getByTestId('review-refuse').click();
    await reason.fill('Pas 5000');
    open('a');
    // The agent reads the note at its next step, in the same turn.
    await seeInWork(page, conv(page).getByText(/Note reçue en cours de tour : Relecture de l'utilisateur/));
    await expect(bar(page, 1)).toHaveAttribute('data-state', 'toReview', { timeout: 30_000 });
    expect(disk()).toContain('ligne5 = 5000;');
    await reason.press('Control+Enter');
    await expect(toast(page, 'Le bloc a changé depuis')).toBeVisible();
    expect(disk()).toContain('ligne50 = 5000;');
    await expect(reason).toHaveValue('Pas 5000');
    // The notification of the refusal of step 2 may still be there (the timers of a window behind are slowed).
    const refusedToasts = toast(page, 'Bloc de pain008.ts défait');
    const shown = await refusedToasts.count();
    // The refusal is said before the file is read again: sent before that, it would go against the old hash.
    await expect(workbench(page).getByTestId('review-send')).toBeEnabled();
    await reason.press('Control+Enter');
    await expect.poll(disk).toContain('ligne50 = 50;');

    // 5. « Annuler » (its notification): the block back on the disk, the note taken out before it went.
    await expect(refusedToasts).toHaveCount(shown + 1);
    await refusedToasts.last().getByRole('button', { name: 'Annuler' }).click();
    await expect.poll(disk).toContain('ligne50 = 5000;');
    await expect(conv(page).locator('[data-testid="review-line"][data-status="held"]')).toHaveCount(0);
    await page.waitForTimeout(6000);
    expect(stdinOf(app)).not.toContain('Pas 5000');

    // Ctrl+Z in the editor while the note is held: the same.
    await (await reveal(page, 3)).getByTestId('review-refuse').click();
    await reason.fill('Encore non');
    await reason.press('Control+Enter');
    await expect.poll(disk).toContain('ligne50 = 50;');
    // The disk is written first, the note held after: Ctrl+Z puts back a refusal whose note is held.
    await expect(conv(page).locator('[data-testid="review-line"][data-status="held"]')).toBeVisible();
    // The focus in the text (where the editor takes its keys), not on a line laid in it.
    await workbench(page)
      .locator('.editor-instance .monaco-diff-editor .editor.modified')
      .locator('.native-edit-context, textarea.inputarea')
      .first()
      .focus();
    await page.keyboard.press('Control+z');
    await expect.poll(disk).toContain('ligne50 = 5000;');
    await expect(conv(page).locator('[data-testid="review-line"][data-status="held"]')).toHaveCount(0);

    // 6. « Refuser le fichier… » (the menu of its tab): back to its content at the start of the turn.
    const fileTab = workbench(page).locator('.tabs-container .tab').filter({ hasText: 'pain008.ts' }).first();
    await fileTab.click({ button: 'right' });
    const entry = workbench(page).locator('.context-view .action-item', { hasText: 'Refuser le fichier…' });
    await expect(entry).toBeVisible();
    await page.waitForTimeout(300);
    await entry.click();
    const input = workbench(page).locator('.quick-input-widget input');
    await expect(input).toBeVisible();
    await input.fill('Je reprends ce fichier');
    await input.press('Enter');
    await expect.poll(disk).toBe(PAIN);
    await expect(toast(page, 'pain008.ts remis à son début du tour')).toBeVisible();
    await expect.poll(() => stdinOf(app), { timeout: 30_000 }).toContain('tel qu');

    open('b');
    await expect(conv(page).getByText('Le générateur est corrigé.')).toBeVisible({ timeout: 60_000 });
    fs.rmSync(TURNS, { force: true });
    for (const g of ['a', 'b']) fs.rmSync(`${TURNS}.${g}`, { force: true });
  });
});

test.describe('refusing a block written, with Codex', () => {
  test.use({
    appEnv: { ESCOUADE_CODEX: FAKE_CODEX },
    preStart: { run: () => ({ agentMode: 'acceptEdits', midTurnDelaySecs: 3 }) },
  });

  test('the note goes into its turn at once once its delay is over (turn/steer), and Codex says it back', async ({ app }) => {
    test.skip(process.platform !== 'win32', 'WebView2: driven by its DevTools protocol');
    test.setTimeout(600_000);
    const { page } = app;
    page.on('pageerror', (e) => console.log(`pageerror: ${e.stack ?? e}`.slice(0, 1500)));
    const file = path.join(app.repo, 'src', 'app.ts');
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, 'const a = 1;\nconst b = 1;\nconst c = 1;\n');
    git(app.repo, 'add', '-A');
    git(app.repo, 'commit', '-qm', 'app');
    await page.setViewportSize({ width: 1440, height: 900 });
    await addProject(page, app.repo);
    await page.getByRole('button', { name: 'Autres façons de créer un agent' }).click();
    await page.getByRole('menuitemradio', { name: 'Codex' }).click();
    await expect(page.locator('main.conv header.head')).toContainText('Codex');

    await eye(page).click();
    await expect(workbench(page)).toBeVisible({ timeout: 90_000 });
    await say(page, 'relis en route');
    await expect.poll(() => vscodeTabs(page), { timeout: 60_000 }).toContain('app.ts');
    await expect(bars(page)).toHaveCount(1, { timeout: 60_000 });
    await (await reveal(page, 1)).getByTestId('review-refuse').click();
    const reason = workbench(page).getByTestId('review-reason').locator('textarea');
    await reason.fill('b reste à 1');
    await reason.press('Control+Enter');
    await expect.poll(() => fs.readFileSync(file, 'utf8')).toBe('const a = 1;\nconst b = 1;\nconst c = 1;\n');
    await expect(conv(page).locator('[data-testid="review-line"][data-status="held"]')).toBeVisible();
    // Steered into the turn under way, never an interruption: Codex says it back and ends its turn.
    const said = conv(page).getByText(
      /J'ai bien reçu en cours de route : Relecture de l'utilisateur : j'ai défait ton changement de src\/app\.ts, l\. 2/,
    );
    await expect(said).toBeVisible({ timeout: 60_000 });
    await expect(
      conv(page)
        .getByText(/Raison : « b reste à 1 »/)
        .first(),
    ).toBeVisible();
    const log = fs.readFileSync(path.join(app.root, 'fake-codex.jsonl'), 'utf8');
    expect(log).toContain('"method":"turn/steer"');
    expect(log).not.toContain('"method":"turn/interrupt"');
    await expect(conv(page).locator('[data-testid="review-line"]')).toHaveCount(1);
  });
});
