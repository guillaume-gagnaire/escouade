// Les limites de la relecture en direct, LR-6 (ESC-58; docs/LIVE-REVIEW.md § 5), with the fake Claude Code (its turns in
// $FAKE_CLAUDE_DEMO, gated):
// - a file of 2 Mo is not opened by the follow, which says so (« Trop gros pour le suivre en direct · Comparer »); a
//   package-lock.json is listed, reviewed by itself, refused whole (back to its start); an image opens before / after;
// - a write of the agent while the user reviews keeps the place read (anchored on the text) and the decisions of the
//   blocks it did not change;
// - on an escouade-server (server mode): a block kept and one refused through the remote API, on the server's disk.

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import zlib from 'node:zlib';
import type { Page } from '@playwright/test';
import { addProject, expect, test } from './fixture';
import { vscodeTabs, workbench } from './vscode';

const TURNS = path.join(os.tmpdir(), `escouade-e2e-live-limits-${process.pid}.json`);

const git = (cwd: string, ...args: string[]) =>
  execFileSync('git', ['-c', 'user.email=e2e@test', '-c', 'user.name=e2e', ...args], { cwd, encoding: 'utf8' }).trim();

/** pain008.ts: 60 lines, its line n says `export const ligne<n> = n;`. */
const PAIN = Array.from({ length: 60 }, (_, i) => `export const ligne${i + 1} = ${i + 1};`).join('\n') + '\n';

/** A PNG of `w` × `h` pixels of one colour. */
function png(w: number, h: number, rgb: [number, number, number]): Buffer {
  const chunk = (type: string, data: Buffer) => {
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length);
    const td = Buffer.concat([Buffer.from(type), data]);
    const crc = Buffer.alloc(4);
    crc.writeUInt32BE(zlib.crc32(td) >>> 0);
    return Buffer.concat([len, td, crc]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8;
  ihdr[9] = 2;
  const row = Buffer.concat([Buffer.from([0]), Buffer.from(Array.from({ length: w }, () => rgb).flat())]);
  const raw = Buffer.concat(Array.from({ length: h }, () => row));
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', zlib.deflateSync(raw)),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

const LOCK_START = '{\n  "name": "demo-api",\n  "lockfileVersion": 3\n}\n';
const LOCK_AFTER = '{\n  "name": "demo-api",\n  "lockfileVersion": 3,\n  "packages": {}\n}\n';

const DEMO = {
  'Mets les dépendances à jour.': [
    { text: 'Je mets les dépendances à jour.' },
    // 2 Mo of text: past the threshold of 1 Mo.
    { tool: 'Write', file: 'data/export.csv', content: 'ligne;montant;0123456789\n', repeat: 90_000 },
    { tool: 'Write', file: 'package-lock.json', content: LOCK_AFTER },
    { tool: 'Write', file: 'public/logo.png', base64: png(24, 12, [40, 90, 220]).toString('base64') },
    // A block of 450 lines: folded under its line.
    { tool: 'Write', file: 'src/table.ts', content: 'export const taux = 1;\n', repeat: 450 },
    // The turn held while the e2e reads it: the follow shows a write during its turn only.
    { gate: 'a' },
    { text: 'Les dépendances sont à jour.' },
  ],
  'Retouche le générateur.': [
    { tool: 'Edit', file: 'src/sepa/pain008.ts', old: 'ligne10 = 10;', new: 'ligne10 = 1000;' },
    { tool: 'Edit', file: 'src/sepa/pain008.ts', old: 'ligne40 = 40;', new: 'ligne40 = 4000;' },
    { gate: 'a' },
    // While the user reads: five lines written above, the first block written again; the second untouched.
    {
      tool: 'Edit',
      file: 'src/sepa/pain008.ts',
      old: 'ligne2 = 2;',
      new: 'ligne2 = 2;\n// un\n// deux\n// trois\n// quatre\n// cinq',
    },
    { tool: 'Edit', file: 'src/sepa/pain008.ts', old: 'ligne10 = 1000;', new: 'ligne10 = 10000;' },
    { gate: 'b' },
    { text: 'Le générateur est retouché.' },
  ],
  'Corrige le générateur.': [
    { tool: 'Edit', file: 'src/sepa/pain008.ts', old: 'ligne5 = 5;', new: 'ligne5 = 500;' },
    { tool: 'Edit', file: 'src/sepa/pain008.ts', old: 'ligne40 = 40;', new: 'ligne40 = 4000;' },
    { gate: 'a' },
    { text: 'Le générateur est corrigé.' },
  ],
};

const conv = (page: Page) => page.locator('main.conv').first();
const eye = (page: Page) => conv(page).getByTestId('live-review');
const chip = (page: Page) => page.getByTestId('follow-chip');
const aside = (page: Page, file: string) => page.locator(`[data-testid="follow-aside"][data-path="${file}"]`);
const bars = (page: Page) => workbench(page).getByTestId('review-block');
const bar = (page: Page, n: number) => bars(page).nth(n - 1);
const diff = (page: Page) => workbench(page).locator('.editor-instance .monaco-diff-editor').first();
const fileSide = (page: Page) => diff(page).locator('.editor.modified .view-lines:not([monaco-view-zone])').first();
const open = (gate: string) => fs.writeFileSync(`${TURNS}.${gate}`, '');

/** The text of the first line on screen of the file's side of the diff. */
const topLine = (page: Page) =>
  fileSide(page).evaluate((el) => {
    const top = el.closest('.monaco-scrollable-element')!.getBoundingClientRect().top;
    const lines = [...el.querySelectorAll('.view-line')]
      .map((l) => ({ y: l.getBoundingClientRect().top, t: l.textContent ?? '' }))
      .filter((x) => x.y >= top - 2)
      .sort((a, b) => a.y - b.y);
    return lines[0]?.t.replace(/ /g, ' ') ?? '';
  });

async function say(page: Page, text: string) {
  const box = conv(page).getByRole('textbox').last();
  await box.fill(text);
  await box.press('Enter');
}

/** The block's line scrolled into the editor's view, away from its edges (monaco draws only the zones in its view). */
async function reveal(page: Page, n: number) {
  const b = bar(page, n);
  await expect(b, `the line of block ${n}`).toBeAttached();
  const editor = b.locator('xpath=ancestor::div[contains(concat(" ", @class, " "), " monaco-editor ")][1]');
  for (let i = 0; i < 40; i++) {
    const box = await editor.boundingBox({ timeout: 5000 });
    if (!box) break;
    const at = (await b.isVisible()) ? await b.boundingBox({ timeout: 5000 }) : null;
    if (at && at.y >= box.y + 4 && at.y + at.height <= box.y + box.height - 24) break;
    const dy = at ? (at.y < box.y + 4 ? -200 : 200) : i < 20 ? -300 : 300;
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.wheel(0, dy);
    await page.waitForTimeout(80);
  }
  await expect(b).toBeVisible();
  return b;
}

/** The repository's files before the turn, committed: the generator, a lock file, a logo. */
function seed(repo: string) {
  fs.mkdirSync(path.join(repo, 'src', 'sepa'), { recursive: true });
  fs.writeFileSync(path.join(repo, 'src', 'sepa', 'pain008.ts'), PAIN);
  fs.writeFileSync(path.join(repo, 'package-lock.json'), LOCK_START);
  fs.mkdirSync(path.join(repo, 'public'), { recursive: true });
  fs.writeFileSync(path.join(repo, 'public', 'logo.png'), png(12, 12, [220, 60, 40]));
  git(repo, 'add', '-A');
  git(repo, 'commit', '-qm', 'Le générateur, le verrou, le logo');
}

function reset() {
  fs.writeFileSync(TURNS, JSON.stringify(DEMO));
  for (const g of ['a', 'b']) fs.rmSync(`${TURNS}.${g}`, { force: true });
}

test.describe('the limits of the live review', () => {
  test.use({ appEnv: { FAKE_CLAUDE_DEMO: TURNS } });

  test('a file of 2 Mo not followed and said, a lock file reviewed by itself and refused whole, an image before / after', async ({
    app,
  }) => {
    test.skip(process.platform !== 'win32', 'WebView2: driven by its DevTools protocol');
    test.setTimeout(600_000);
    const { page } = app;
    reset();
    page.on('pageerror', (e) => console.log(`pageerror: ${e.stack ?? e}`.slice(0, 1500)));
    seed(app.repo);
    await page.setViewportSize({ width: 1440, height: 900 });
    await addProject(page, app.repo);
    await eye(page).click();
    await expect(workbench(page)).toBeVisible({ timeout: 90_000 });
    await say(page, 'Mets les dépendances à jour.');

    // Listed under the bar, none opened by the follow.
    const big = aside(page, 'data/export.csv');
    const lock = aside(page, 'package-lock.json');
    const logo = aside(page, 'public/logo.png');
    await expect(big).toBeVisible({ timeout: 30_000 });
    await expect(big).toHaveAttribute('data-kind', 'tooLarge');
    await expect(big).toContainText('Trop gros pour le suivre en direct');
    await expect(lock).toHaveAttribute('data-kind', 'generated');
    await expect(lock).toHaveAttribute('data-state', 'generated');
    await expect(lock).toContainText('Généré · relu d’office');
    await expect(logo).toHaveAttribute('data-kind', 'image');
    await page.waitForTimeout(1500);
    const tabs = await vscodeTabs(page);
    expect(tabs).not.toContain('export.csv');
    expect(tabs).not.toContain('package-lock.json');
    expect(tabs).not.toContain('logo.png');
    // The lock file counts as reviewed by itself: the core says so.
    const agentId = (await page.locator('aside.side .agent.card').first().getAttribute('data-agent'))!;
    const turn = await page.evaluate(
      (a) =>
        (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__.invoke(
          'review_turn',
          { agent: a },
        ),
      agentId,
    );
    const files = (turn as { files: { path: string; state: string; mark: string | null }[] }).files;
    expect(files.find((f) => f.path === 'package-lock.json')).toMatchObject({ state: 'generated', mark: 'generated' });
    expect(files.find((f) => f.path === 'data/export.csv')).toMatchObject({ state: 'toReview', mark: 'tooLarge' });

    // The image, before / after side by side.
    // Its bytes at the start of the turn (the branch's base, read after the write) and now, served by the core.
    const bytes = (now: boolean) =>
      page.evaluate(
        ([a, n]) =>
          (
            window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<ArrayBuffer | number[]> } }
          ).__TAURI_INTERNALS__
            .invoke('review_bytes', { agent: a, file: 'public/logo.png', now: n })
            .then((b) => (b instanceof ArrayBuffer ? b.byteLength : b.length)),
        [agentId, now] as const,
      );
    await expect.poll(() => bytes(false), { timeout: 20_000 }).toBeGreaterThan(0);
    await expect.poll(() => bytes(true)).toBeGreaterThan(0);
    await logo.getByTestId('follow-aside-images').click();
    const pair = page.getByTestId('turn-images');
    await expect(pair).toBeVisible();
    for (const side of ['turn-image-before', 'turn-image-after']) {
      const img = pair.getByTestId(side).locator('img');
      await expect.poll(() => img.evaluate((i: HTMLImageElement) => i.naturalWidth)).toBeGreaterThan(0);
    }
    expect(
      await pair
        .getByTestId('turn-image-before')
        .locator('img')
        .evaluate((i: HTMLImageElement) => i.naturalWidth),
    ).toBe(12);
    expect(
      await pair
        .getByTestId('turn-image-after')
        .locator('img')
        .evaluate((i: HTMLImageElement) => i.naturalWidth),
    ).toBe(24);
    await page.keyboard.press('Escape');
    await expect(pair).toBeHidden();

    // The block of 450 lines, folded under its line; « Déplier » shows it.
    await expect.poll(() => vscodeTabs(page), { timeout: 60_000 }).toContain('table.ts');
    const folded = workbench(page).getByTestId('review-folded');
    await expect(folded).toHaveText('450 lignes ajoutées');
    await expect(fileSide(page)).not.toContainText('export const taux');
    await workbench(page).getByTestId('review-unfold').click();
    await expect(folded).toHaveCount(0);
    await expect(fileSide(page)).toContainText('export const taux = 1;');

    // The lock file refused whole: back to its start on the disk, the note to the agent.
    await lock.getByTestId('follow-aside-refuse').click();
    await page.getByTestId('follow-aside-reason').locator('input').fill('Pas de mise à jour du verrou');
    await page.getByTestId('follow-aside-send').click();
    await expect.poll(() => fs.readFileSync(path.join(app.repo, 'package-lock.json'), 'utf8')).toBe(LOCK_START);
    await expect(lock).toHaveAttribute('data-state', 'refused');
    await expect(lock).toContainText('Refusé');

    // « Comparer »: the diff of the file too large opened on demand.
    await big.getByTestId('follow-aside-compare').click();
    await expect.poll(() => vscodeTabs(page), { timeout: 60_000 }).toContain('export.csv');
    open('a');
    await expect(conv(page).getByText('Les dépendances sont à jour.')).toBeVisible({ timeout: 60_000 });
  });

  test('a write of the agent during the review keeps the place read and the decisions of the blocks it left', async ({ app }) => {
    test.skip(process.platform !== 'win32', 'WebView2: driven by its DevTools protocol');
    test.setTimeout(600_000);
    const { page } = app;
    reset();
    page.on('pageerror', (e) => console.log(`pageerror: ${e.stack ?? e}`.slice(0, 1500)));
    seed(app.repo);
    await page.setViewportSize({ width: 1440, height: 900 });
    await addProject(page, app.repo);
    await eye(page).click();
    await expect(workbench(page)).toBeVisible({ timeout: 90_000 });
    await say(page, 'Retouche le générateur.');
    await expect.poll(() => vscodeTabs(page), { timeout: 60_000 }).toContain('pain008.ts');
    await expect(bars(page)).toHaveCount(2, { timeout: 60_000 });

    // The second block kept; the first left to review.
    await (await reveal(page, 2)).getByTestId('review-keep').click();
    await expect(bar(page, 2)).toHaveAttribute('data-state', 'kept');
    // The user reads around line 30: the follow paused.
    await expect(chip(page)).toHaveAttribute('data-state', 'paused');
    const box = (await diff(page).boundingBox())!;
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    for (let i = 0; i < 40; i++) {
      const n = Number(/ligne(\d+) =/.exec(await topLine(page))?.[1] ?? 0);
      if (n >= 24 && n <= 29) break;
      await page.mouse.wheel(0, n > 29 ? -40 : 40);
      await page.waitForTimeout(80);
    }
    await page.waitForTimeout(400);
    const read = await topLine(page);
    expect(read).toMatch(/ligne2[4-9] =/);

    // The agent writes five lines above and its first block again, while the user reads.
    open('a');
    await expect(bars(page)).toHaveCount(3, { timeout: 60_000 });
    await expect.poll(() => fs.readFileSync(path.join(app.repo, 'src', 'sepa', 'pain008.ts'), 'utf8')).toContain('ligne10 = 10000;');
    await page.waitForTimeout(1000);
    // The place read is still on screen at the top, the same text.
    await expect.poll(() => topLine(page), { timeout: 10_000 }).toBe(read);
    // The block it left is still kept; the one it wrote again and the new one are to review.
    const states = await bars(page).evaluateAll((els) => els.map((e) => e.getAttribute('data-state')));
    expect(states).toEqual(['toReview', 'toReview', 'kept']);
    open('b');
    await expect(conv(page).getByText('Le générateur est retouché.')).toBeVisible({ timeout: 60_000 });
  });
});

test.describe('the live review on an escouade-server', () => {
  test.use({ server: true, appEnv: { FAKE_CLAUDE_DEMO: TURNS } });

  test('a block kept and one refused through the remote API, on the server’s disk', async ({ app }) => {
    test.skip(process.platform !== 'win32', 'WebView2: driven by its DevTools protocol');
    test.setTimeout(600_000);
    const { page } = app;
    reset();
    page.on('pageerror', (e) => console.log(`pageerror: ${e.stack ?? e}`.slice(0, 1500)));
    seed(app.repo);
    const server = app.server!;
    await expect.poll(() => server.log(), { timeout: 30_000 }).toContain('« Poste de test » connected');
    await page.setViewportSize({ width: 1440, height: 900 });
    await addProject(page, app.repo);
    await eye(page).click();
    await expect(workbench(page)).toBeVisible({ timeout: 90_000 });
    await say(page, 'Corrige le générateur.');
    await expect.poll(() => vscodeTabs(page), { timeout: 60_000 }).toContain('pain008.ts');
    await expect(bars(page)).toHaveCount(2, { timeout: 60_000 });
    const pain = path.join(app.repo, 'src', 'sepa', 'pain008.ts');
    const before = fs.readFileSync(pain, 'utf8');

    await (await reveal(page, 1)).getByTestId('review-keep').click();
    await expect(bar(page, 1)).toHaveAttribute('data-state', 'kept');
    expect(fs.readFileSync(pain, 'utf8')).toBe(before);

    // The editor's scrollbar may lie over the end of the line: the button pressed itself.
    await (await reveal(page, 2)).getByTestId('review-refuse').dispatchEvent('click');
    const reason = workbench(page).getByTestId('review-reason').locator('textarea');
    await reason.fill('Garde la ligne 40');
    await reason.press('Control+Enter');
    await expect.poll(() => fs.readFileSync(pain, 'utf8')).toContain('ligne40 = 40;');
    expect(fs.readFileSync(pain, 'utf8')).toContain('ligne5 = 500;');
    await expect(workbench(page).locator('[data-testid="review-block"][data-state="refused"]')).toHaveCount(1);
    // The server's core did it: its review says so, the app's own core knows nothing of it.
    const reviews = path.join(server.data, 'review');
    expect(fs.existsSync(reviews)).toBe(true);
    expect(fs.existsSync(path.join(app.data, 'review'))).toBe(false);
    open('a');
    await expect(conv(page).getByText('Le générateur est corrigé.')).toBeVisible({ timeout: 60_000 });
  });
});
