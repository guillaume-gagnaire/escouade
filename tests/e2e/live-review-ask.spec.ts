// La relecture en direct, LR-3 (ESC-55; docs/LIVE-REVIEW.md § 3.1, maquette design/live-review-2-3 A `#suivi`): a request
// to edit of the followed agent opens in the editor on the content proposed, before anything is written; the
// conversation's card and the editor answer the same request.
//
// - The fake claude ($FAKE_CLAUDE_DEMO, written here) asks to edit pain008.ts (an `Edit` of two blocks): the file opens
//   « Proposé · rien n'est écrit », the amber band and a line per block; a block left out, « Accepter 1 bloc »: Claude
//   Code gets `allow` with its `new_string` made again (read in $FAKE_CLAUDE_DEMO.answers.jsonl, the file written
//   without the block) and the note, queued (its stdin); the card says « Autorisé sans 1 bloc ». A second request is
//   answered on the card: the editor closes it.
// - The fake codex asks to apply a patch on three files: their tabs open together (« 1 demande, 3 fichiers »); a block
//   left out, « Lui demander de refaire sans ce bloc »: Codex gets `decline`, then a `turn/steer` that says what to keep
//   (read in its log), nothing is written, and the card says it.
// ESCOUADE_E2E_SHOTS=<folder>: the request in the editor, at 1440 and 1024, dark and light (design/live-review-2-3/
// captures/a-suivi*.png).

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { addProject, expect, FAKE_CODEX, test, type App } from './fixture';
import { vscodeTabs, workbench } from './vscode';

const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const TURNS = path.join(os.tmpdir(), `escouade-e2e-live-review-ask-${process.pid}.json`);

const git = (cwd: string, ...args: string[]) =>
  execFileSync('git', ['-c', 'user.email=e2e@test', '-c', 'user.name=e2e', ...args], { cwd, encoding: 'utf8' }).trim();

/** pain008.ts: 30 lines, its line n says `export const ligne<n> = n;`. */
const PAIN = Array.from({ length: 30 }, (_, i) => `export const ligne${i + 1} = ${i + 1};`).join('\n') + '\n';
const OLD = 'export const ligne4 = 4;\nexport const ligne5 = 5;\nexport const ligne6 = 6;\nexport const ligne7 = 7;';
// Two blocks: line 4 changed, a line added after line 7 (the mandate).
const NEW =
  "export const ligne4 = 'quatre';\nexport const ligne5 = 5;\nexport const ligne6 = 6;\nexport const ligne7 = 7;\nexport const mandat = 'RUM-1';";
const NOTE = '# Le lot\n\nUne note.\n';

const DEMO = {
  'Modifie le générateur.': [
    { text: 'Je modifie le générateur.' },
    { tool: 'Edit', ask: true, file: 'src/sepa/pain008.ts', old: OLD, new: NEW },
    // Held at work until the note is there: read at the next step, as Claude Code reads a message queued in its turn.
    { gate: 'note' },
    { text: 'Générateur modifié.' },
  ],
  'Écris la note.': [{ tool: 'Write', ask: true, file: 'docs/lot.md', content: NOTE }, { text: 'Note écrite.' }],
};

const conv = (page: Page) => page.locator('main.conv').first();
/** A message to the agent of the conversation shown (its composer, not a field of VS Code). */
async function say(page: Page, text: string) {
  const box = conv(page).getByRole('textbox').last();
  await box.fill(text);
  await box.press('Enter');
}
const eye = (page: Page) => conv(page).getByTestId('live-review');
const band = (page: Page) => workbench(page).getByTestId('proposal-band');
const blocks = (page: Page) => workbench(page).getByTestId('proposal-block');
const activeTab = (page: Page) => workbench(page).locator('.tabs-container .tab.active .label-name').first().textContent();

const lines = (file: string) =>
  fs.existsSync(file)
    ? fs
        .readFileSync(file, 'utf8')
        .split('\n')
        .filter(Boolean)
        .map((l) => JSON.parse(l))
    : [];

const theme = (page: Page, t: 'dark' | 'light') =>
  page.evaluate((t) => {
    document.documentElement.dataset.theme = t;
    document.documentElement.style.colorScheme = t;
  }, t);

async function shots(page: Page, name: string) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  for (const size of [
    { width: 1440, height: 900, name: '' },
    { width: 1024, height: 728, name: '-1024' },
  ]) {
    await page.setViewportSize(size);
    for (const t of ['dark', 'light'] as const) {
      await theme(page, t);
      await page.waitForTimeout(1000);
      await page.screenshot({ path: path.join(SHOTS, `${name}${t === 'light' ? '-clair' : ''}${size.name}.png`) });
    }
  }
  await theme(page, 'dark');
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.waitForTimeout(600);
}

test.describe('with Claude Code', () => {
  test.use({ appEnv: { FAKE_CLAUDE_DEMO: TURNS } });

  test('a request to edit read in the editor: a block left out, Claude Code writes the rest and gets the note', async ({ app }) => {
    test.skip(process.platform !== 'win32', 'WebView2: driven by its DevTools protocol');
    test.setTimeout(600_000);
    const { page } = app;
    fs.writeFileSync(TURNS, JSON.stringify(DEMO));
    const answers = `${TURNS}.answers.jsonl`;
    fs.rmSync(answers, { force: true });
    fs.rmSync(`${TURNS}.note`, { force: true });
    page.on('pageerror', (e) => console.log(`pageerror: ${e.stack ?? e}`.slice(0, 1500)));
    const pain = path.join(app.repo, 'src', 'sepa', 'pain008.ts');
    fs.mkdirSync(path.dirname(pain), { recursive: true });
    fs.writeFileSync(pain, PAIN);
    git(app.repo, 'add', '-A');
    git(app.repo, 'commit', '-qm', 'Le générateur SEPA');
    await page.setViewportSize({ width: 1440, height: 900 });
    await addProject(page, app.repo);
    await expect(eye(page)).toBeVisible();
    // The eye: the editor follows the agent.
    await eye(page).click();
    await expect(workbench(page)).toBeVisible({ timeout: 90_000 });

    // 1. Its request to edit opens in the editor on the content proposed, nothing written.
    await say(page, 'Modifie le générateur.');
    await expect(band(page)).toBeVisible({ timeout: 60_000 });
    await expect(band(page)).toContainText('veut modifier ce fichier');
    await expect.poll(() => activeTab(page)).toBe('pain008.ts');
    await expect(page.getByTestId('follow-proposed')).toHaveText('Proposé · rien n’est écrit');
    expect(fs.readFileSync(pain, 'utf8')).toBe(PAIN);
    // The card of the conversation is the same request: it says where it is open.
    const card = conv(page).getByTestId('permission-pending');
    await expect(card).toBeVisible();
    await expect(card.getByTestId('permission-in-editor')).toHaveText('Ouverte dans l’éditeur, à côté');
    // Its two blocks, each on a line of its own, included.
    await expect(blocks(page)).toHaveCount(2);
    await expect(blocks(page).first()).toContainText('Bloc 1 sur 2');
    await expect(blocks(page).nth(1)).toHaveAttribute('data-state', 'in');
    await expect(band(page).getByTestId('proposal-accept')).toContainText('Accepter');

    // 2. The second block left out: struck, « Accepter 1 bloc », the agent will be told.
    await blocks(page).nth(1).getByTestId('proposal-leave-out').click();
    await expect(blocks(page).nth(1)).toHaveAttribute('data-state', 'out');
    await expect(band(page).getByTestId('proposal-accept')).toContainText('Accepter 1 bloc');
    await expect(band(page).getByTestId('proposal-said')).toHaveText('le bloc écarté lui sera dit');
    await band(page).getByTestId('proposal-why').fill('le mandat vient au ticket suivant');
    await shots(page, 'live-review-ask');
    await band(page).getByTestId('proposal-accept').click();

    // 3. What Claude Code got: `allow`, its new_string made again without the block; the file written without it.
    await expect.poll(() => lines(answers).length, { timeout: 30_000 }).toBe(1);
    const [edit] = lines(answers);
    expect(edit.tool).toBe('Edit');
    expect(edit.response.behavior).toBe('allow');
    expect(edit.response.updatedInput.old_string).toBe(OLD);
    expect(edit.response.updatedInput.new_string).toBe(
      "export const ligne4 = 'quatre';\nexport const ligne5 = 5;\nexport const ligne6 = 6;\nexport const ligne7 = 7;",
    );
    await expect.poll(() => fs.readFileSync(pain, 'utf8')).toBe(PAIN.replace('ligne4 = 4;', "ligne4 = 'quatre';"));
    // And the note, sent during its turn (queued, read at its next step): which block, and why.
    const stdin = path.join(path.dirname(app.repo), 'fake-claude.stdin.jsonl');
    const said = () =>
      lines(stdin)
        .map((m) => (typeof m.message?.content === 'string' ? m.message.content : JSON.stringify(m.message?.content ?? '')))
        .find((t) => t.includes('Relecture')) ?? '';
    await expect
      .poll(said, { timeout: 30_000 })
      .toContain("j'ai accepté ta modification sans le bloc l. 8 (`export const mandat = 'RUM-1';`)");
    expect(said()).toContain('`src/sepa/pain008.ts`');
    expect(said()).toContain('le mandat vient au ticket suivant');
    fs.writeFileSync(`${TURNS}.note`, '');
    await expect(
      conv(page)
        .getByText(/Note reçue en cours de tour : Relecture/)
        .first(),
    ).toBeVisible({ timeout: 30_000 });
    // The card says it; the request is gone from the editor.
    await expect(conv(page).getByText('Autorisé sans 1 bloc')).toBeVisible();
    await expect(band(page)).toHaveCount(0);
    await expect(conv(page).getByText('Générateur modifié.')).toBeVisible({ timeout: 30_000 });

    // 4. A request answered on the card: the editor lets it go too (one request).
    await say(page, 'Écris la note.');
    await expect(band(page)).toBeVisible({ timeout: 60_000 });
    await expect.poll(() => activeTab(page)).toBe('lot.md');
    await expect(blocks(page)).toHaveCount(1);
    const card2 = conv(page).getByTestId('permission-pending');
    await expect(card2.getByTestId('permission-in-editor')).toBeVisible();
    await card2.getByRole('button', { name: 'Autoriser', exact: false }).first().click();
    await expect(band(page)).toHaveCount(0, { timeout: 30_000 });
    // Its proposed tab gone (the file written then opens in the diff of the turn, LR-2).
    await expect(page.getByTestId('follow-proposed')).toHaveCount(0);
    await expect.poll(() => lines(answers).length).toBe(2);
    expect(lines(answers)[1].response.behavior).toBe('allow');
    expect(lines(answers)[1].response.updatedInput.content).toBe(NOTE);
    await expect.poll(() => fs.readFileSync(path.join(app.repo, 'docs', 'lot.md'), 'utf8')).toBe(NOTE);
    for (const f of [TURNS, answers, `${TURNS}.note`]) fs.rmSync(f, { force: true });
  });
});

/** What the fake codex was sent: the app's messages. */
function codexIn(app: App): { method?: string; id?: number; params?: any; result?: any }[] {
  return lines(path.join(app.root, 'fake-codex.jsonl'))
    .map((e) => e.in)
    .filter(Boolean);
}

test.describe('with Codex', () => {
  test.use({ appEnv: { ESCOUADE_CODEX: FAKE_CODEX } });

  test('a patch on three files read whole: a block left out, Codex is refused and told what to keep', async ({ app }) => {
    test.skip(process.platform !== 'win32', 'WebView2: driven by its DevTools protocol');
    test.setTimeout(600_000);
    const { page } = app;
    page.on('pageerror', (e) => console.log(`pageerror: ${e.stack ?? e}`.slice(0, 1500)));
    const APP = Array.from({ length: 12 }, (_, i) => `const v${i + 1} = ${i + 1};`).join('\n') + '\n';
    const UTIL = 'export const u = 1;\nexport const w = 3;\n';
    fs.mkdirSync(path.join(app.repo, 'src'), { recursive: true });
    fs.writeFileSync(path.join(app.repo, 'src', 'app.ts'), APP);
    fs.writeFileSync(path.join(app.repo, 'src', 'util.ts'), UTIL);
    git(app.repo, 'add', '-A');
    git(app.repo, 'commit', '-qm', 'Le code');
    await page.setViewportSize({ width: 1440, height: 900 });
    await addProject(page, app.repo);
    await page.getByRole('button', { name: 'Autres façons de créer un agent' }).click();
    await page.getByRole('menuitemradio', { name: 'Codex' }).click();
    await expect(conv(page).locator('header.head')).toContainText('Codex');
    await eye(page).click();
    await expect(workbench(page)).toBeVisible({ timeout: 90_000 });

    // 1. The patch: its three files open together, the first in front; the band says one request, three files.
    await say(page, 'patch à relire');
    await expect(band(page)).toBeVisible({ timeout: 60_000 });
    await expect(band(page).getByTestId('proposal-many')).toHaveText('1 demande, 3 fichiers');
    await expect.poll(() => vscodeTabs(page), { timeout: 30_000 }).toEqual(expect.arrayContaining(['app.ts', 'util.ts', 'new.ts']));
    await expect.poll(() => activeTab(page)).toBe('app.ts');
    await expect(blocks(page)).toHaveCount(2);
    await expect(conv(page).getByTestId('permission-in-editor')).toBeVisible();

    // 2. A block left out: Codex answers the whole patch, so the button says it asks it to redo it.
    await blocks(page).nth(1).getByTestId('proposal-leave-out').click();
    const accept = band(page).getByTestId('proposal-accept');
    await expect(accept).toContainText('Lui demander de refaire sans ce bloc');
    await expect(band(page).getByTestId('proposal-said')).toContainText('sa demande est refusée');
    await shots(page, 'live-review-ask-codex');
    await accept.click();

    // 3. What Codex got: `decline`, then a steer that says what to keep; nothing written.
    await expect.poll(() => codexIn(app).some((m) => m.result?.decision === 'decline'), { timeout: 30_000 }).toBe(true);
    const steer = () =>
      codexIn(app)
        .filter((m) => m.method === 'turn/steer')
        .map((m) => (m.params?.input ?? []).map((i: { text?: string }) => i.text ?? '').join('\n'))
        .join('\n');
    await expect
      .poll(steer, { timeout: 30_000 })
      .toContain('refais cette modification sans le bloc l. 10-11 (`const v10 = 100;`) de `src/app.ts`');
    expect(steer()).toContain('garde tout le reste');
    await expect(conv(page).getByText(/reçu en cours de route : Relecture : refais/)).toBeVisible({ timeout: 30_000 });
    expect(fs.readFileSync(path.join(app.repo, 'src', 'app.ts'), 'utf8')).toBe(APP);
    expect(fs.existsSync(path.join(app.repo, 'src', 'new.ts'))).toBe(false);
    // The screen says it: the card, and the editor let the request go.
    await expect(conv(page).getByText('Refusé : à refaire sans 1 bloc')).toBeVisible();
    await expect(band(page)).toHaveCount(0);
  });
});
