// The spec and the decisions in Ctrl+K (ESC-845, Docs B3), with the Docs space off as at the user's: a decision found by
// its number, a sentence of a page found by its words, each opened in the editor's reading of its Markdown at the line
// found, its block lit. ESCOUADE_E2E_SHOTS=<folder>: the palette and the reading, in the light and the dark theme.

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { addProject, expect, test } from './fixture';
import { workbench } from './vscode';

test.skip(process.platform !== 'win32', 'WebView2: driven by its DevTools protocol');

const SHOTS = process.env.ESCOUADE_E2E_SHOTS;

const PHRASE = 'comme un contact du téléphone';

function writeProject(repo: string) {
  const write = (file: string, data: string) => {
    fs.mkdirSync(path.dirname(path.join(repo, file)), { recursive: true });
    fs.writeFileSync(path.join(repo, file), data);
  };
  // A page long enough for the sentence to be far below its top.
  const filler = Array.from(
    { length: 24 },
    (_, i) =>
      `Paragraphe ${i + 1}. La voiture garde la liste des agents à jour, ceux qui attendent d’abord, puis ceux qui travaillent, sans rien montrer à l’écran.`,
  ).join('\n\n');
  write(
    '.escouade/spec/a-distance/en-voiture.md',
    `---\ntitle: "Escouade en voiture"\nsubject: "a-distance"\n---\n\n# Escouade en voiture\n\n${filler}\n\n## Appeler un agent\n\nOn appelle un agent à la voix, **${PHRASE}** : il répond, puis raccroche quand il a fini.\n\n## La suite\n\nRien d’autre ne change.\n`,
  );
  write('.escouade/spec/kanban/tableau.md', '---\ntitle: "Le Kanban"\n---\n\nLes colonnes : À faire, En cours, À tester.\n');
  const titles = [
    'Le store garde sa file de revue',
    'Le store s’annonce sur Discord',
    'Les plugins décident de leurs autorisations',
    'Un nom d’agent ne se réutilise pas',
    'La recherche de l’index du code suit tokensave',
    'Les worktrees vivent hors du dépôt',
    'Le Kanban se partage par fichiers',
    'Les décisions de la voiture se prennent à la voix',
  ];
  titles.forEach((title, i) => {
    const n = i + 1;
    write(
      `.escouade/decisions/${String(n).padStart(4, '0')}-decision-${n}.md`,
      `---\nnumber: ${n}\ntitle: ${JSON.stringify(title)}\ndate: "2026-10-30"\nstate: "accepted"\n---\n\n## Contexte\n\nLe contexte de la décision ${n}.\n\n## Décision\n\nCe que la décision ${n} tranche, en une phrase.\n\n## Conséquences\n\nRien de plus.\n`,
    );
  });
  const git = (...args: string[]) => execFileSync('git', args, { cwd: repo });
  git('add', '-A');
  git('commit', '-qm', 'La spec et les décisions');
}

/** The Docs space off, as at the user's; every other feature on, the editor included. */
test.use({
  preStart: {
    run: () => ({
      features: Object.fromEntries(
        ['kanban', 'editor', 'docs', 'cost', 'stats', 'workflows', 'scheduled', 'overseer', 'voice'].map((f) => [f, f !== 'docs']),
      ),
    }),
  },
});

async function theme(page: Page, scheme: 'light' | 'dark') {
  await page.evaluate((t) => {
    document.documentElement.dataset.theme = t;
    document.documentElement.style.colorScheme = t;
  }, scheme);
}

async function shot(page: Page, name: string) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(SHOTS, `${name}.png`) });
}

const palette = (page: Page) => page.getByRole('dialog', { name: 'Rechercher dans les conversations, la spec et les décisions' });
/** The Markdown read in the editor (its preview), the one on screen. */
const reading = (page: Page) => workbench(page).locator('.escouade-preview[data-kind="markdown"]').locator('visible=true').first();

for (const scheme of ['light', 'dark'] as const) {
  test(`Ctrl+K finds a decision by its number and a sentence of a page, Docs off (${scheme})`, async ({ app }) => {
    test.setTimeout(300_000);
    const { page } = app;
    writeProject(app.repo);
    await addProject(page, app.repo);
    await expect(page.locator('aside.side .agent')).toHaveCount(1, { timeout: 30_000 });
    // The theme before the editor starts: it reads it then.
    await theme(page, scheme);

    // Ctrl+K, « 5 »: decision 5 alone, before any conversation.
    await page.locator('.composer textarea').click();
    await page.keyboard.press('Control+K');
    await expect(palette(page)).toBeVisible();
    await page.keyboard.type('5');
    const decisions = palette(page).getByRole('group', { name: 'Décisions de demo-api' });
    await expect(decisions.getByRole('option')).toHaveCount(1);
    await expect(decisions.getByRole('option')).toContainText('n° 5');
    await expect(decisions.getByRole('option')).toContainText('La recherche de l’index du code suit tokensave');
    await expect(decisions.getByRole('option')).toContainText('Ce que la décision 5 tranche, en une phrase.');
    await expect(palette(page).getByRole('status')).toHaveText('1 page ou décision');
    // « #5 » as well.
    await page.keyboard.press('Backspace');
    await page.keyboard.type('#5');
    await expect(decisions.getByRole('option')).toContainText('n° 5');
    await shot(page, `ctrl-k-decision-${scheme}`);

    // Enter: the decision read in the editor, at its « Décision », lit.
    await page.keyboard.press('Enter');
    await expect(palette(page)).toBeHidden();
    await expect(workbench(page)).toBeVisible({ timeout: 60_000 });
    await expect(reading(page).locator('h2', { hasText: 'Décision' }).first()).toBeVisible({ timeout: 30_000 });
    const litDecision = reading(page).locator('.pv-lit');
    await expect(litDecision).toHaveText('Ce que la décision 5 tranche, en une phrase.');
    await expect(litDecision).toBeInViewport();
    await shot(page, `lecture-decision-${scheme}`);

    // The search of the title bar (the editor keeps Ctrl+K for its own chords): a sentence of a page.
    await page.getByRole('button', { name: /^Rechercher dans les conversations, la spec et les décisions/ }).click();
    await expect(palette(page)).toBeVisible();
    await page.keyboard.type(PHRASE);
    const spec = palette(page).getByRole('group', { name: 'Spec de demo-api' });
    const page1 = spec.getByRole('option');
    await expect(page1).toHaveCount(1);
    await expect(page1).toContainText('Escouade en voiture');
    await expect(page1).toContainText('a-distance/en-voiture');
    await expect(page1.locator('mark')).toHaveText(PHRASE);
    await shot(page, `ctrl-k-phrase-${scheme}`);

    // Enter: the page read at the sentence, far below its top, its paragraph lit.
    await page.keyboard.press('Enter');
    await expect(palette(page)).toBeHidden();
    const lit = reading(page).locator('.pv-lit');
    await expect(lit).toContainText(`On appelle un agent à la voix, ${PHRASE}`, { timeout: 30_000 });
    await expect(lit).toBeInViewport();
    await expect(reading(page).locator('h1', { hasText: 'Escouade en voiture' })).not.toBeInViewport();
    await shot(page, `lecture-phrase-${scheme}`);
  });
}
