// The Docs tab and its spaces left the window (ESC-847, Docs B1, direction B « Fondu dans le travail »): on a project
// with a spec and decisions, and a `features.docs` still on in the settings as an installation of before wrote it, the
// window shows no Docs tab, no switch of it in Réglages › Fonctionnalités nor in the parts of the project, no « Branche
// des docs », no Docs station on the map « À découvrir », and Ctrl+B opens no discussion. The settings are read as they
// are: `features.docs` stays written, untouched. The spec is still found by Ctrl+K (B3). ESCOUADE_E2E_SHOTS=<folder>:
// the window, its settings and the map, in the light and the dark theme.

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { addProject, closeSettings, expect, openSettingsPage, test } from './fixture';

const SHOTS = process.env.ESCOUADE_E2E_SHOTS;

/** Every feature on, Docs included: the settings of an installation that had it on. */
test.use({
  preStart: {
    run: () => ({
      features: Object.fromEntries(
        ['kanban', 'editor', 'docs', 'cost', 'stats', 'workflows', 'scheduled', 'overseer', 'voice'].map((f) => [f, true]),
      ),
    }),
  },
});

function writeSpec(repo: string) {
  const write = (file: string, data: string) => {
    fs.mkdirSync(path.dirname(path.join(repo, file)), { recursive: true });
    fs.writeFileSync(path.join(repo, file), data);
  };
  write(
    '.escouade/spec/paiement/echeances.md',
    '---\ntitle: "Échéances"\nsubject: "Paiement"\n---\n\n# Échéances\n\nTrois échéances au plus, jamais une quatrième.\n',
  );
  write(
    '.escouade/decisions/0001-trois-echeances.md',
    '---\nnumber: 1\ntitle: "Trois échéances"\ndate: "2026-10-30"\nstate: "accepted"\n---\n\n## Décision\n\nTrois échéances au plus.\n',
  );
  const git = (...args: string[]) => execFileSync('git', args, { cwd: repo });
  git('add', '-A');
  git('commit', '-qm', 'La spec et les décisions');
}

async function theme(page: Page, scheme: 'light' | 'dark') {
  await page.evaluate((t) => {
    document.documentElement.dataset.theme = t;
    document.documentElement.style.colorScheme = t;
  }, scheme);
}

/** The page shot in both themes, out of the way of the mouse. */
async function shoot(page: Page, name: string) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  await page.mouse.move(0, 0);
  for (const scheme of ['light', 'dark'] as const) {
    await theme(page, scheme);
    await page.waitForTimeout(300);
    await page.screenshot({ path: path.join(SHOTS, `docs-gone-${name}-${scheme === 'light' ? 'clair' : 'sombre'}.png`) });
  }
  await theme(page, 'dark');
}

test('no Docs tab nor any of its spaces, its setting still on read as it is, the spec still found by Ctrl+K', async ({ app }) => {
  test.setTimeout(240_000);
  const { page } = app;
  await page.setViewportSize({ width: 1440, height: 900 });
  const settingsFile = path.join(app.data, 'settings.json');
  const written = fs.readFileSync(settingsFile, 'utf8');
  expect(JSON.parse(written).features.docs).toBe(true);
  writeSpec(app.repo);
  await addProject(page, app.repo);
  await expect(page.locator('aside.side .agent')).toHaveCount(1, { timeout: 30_000 });

  // The view of the project: Agents and Kanban, never Docs.
  const tabs = page.getByRole('group', { name: 'Vue du projet' });
  await expect(tabs.getByRole('button')).toHaveText([/^Agents/, /^Kanban/]);
  await expect(page.getByRole('button', { name: /^Docs/ })).toHaveCount(0);
  await expect(page.getByTestId('docs-badge')).toHaveCount(0);
  // Ctrl+B, which opened « Nouvelle discussion » on the Docs tab: nothing.
  await page.locator('.composer textarea').click();
  await page.keyboard.press('Control+B');
  await expect(page.getByRole('dialog', { name: 'Nouvelle discussion' })).toHaveCount(0);
  await shoot(page, 'fenetre');

  // Réglages › Fonctionnalités: no Docs switch; the Kanban's is there.
  const dialog = await openSettingsPage(page, 'Fonctionnalités');
  await expect(dialog.getByRole('switch', { name: 'Kanban', exact: true })).toBeVisible();
  await expect(dialog.getByRole('switch', { name: /Docs/ })).toHaveCount(0);
  await expect(dialog.locator('[data-feature="docs"]')).toHaveCount(0);
  await shoot(page, 'fonctionnalites');
  // Parties du projet: memory, Kanban, launch; no Docs.
  await openSettingsPage(dialog, 'Parties du projet', { project: 'demo-api' });
  await expect(dialog.getByRole('switch', { name: 'Kanban', exact: true })).toBeVisible();
  await expect(dialog.getByRole('switch', { name: 'Docs', exact: true })).toHaveCount(0);
  await expect(dialog.locator('[data-part="docs"]')).toHaveCount(0);
  await shoot(page, 'parties');
  // Git et worktrees: no « Branche des docs ».
  await openSettingsPage(dialog, 'Git et worktrees', { project: 'demo-api' });
  await expect(dialog.getByRole('heading', { level: 1, name: 'Git et worktrees' })).toBeVisible();
  await expect(dialog.getByText('Branche des docs')).toHaveCount(0);
  await closeSettings(dialog);

  // Aide › À découvrir: no station of the Docs tab.
  await page.getByTestId('rail-help').click();
  await page.getByRole('menuitem', { name: /À découvrir/ }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'À découvrir' })).toBeVisible();
  await expect(page.locator('[data-stop="ticket"]')).toBeVisible();
  await expect(page.locator('[data-stop="docs"]')).toHaveCount(0);
  await expect(page.getByText('La spec et les décisions')).toHaveCount(0);
  await shoot(page, 'a-decouvrir');
  await page.keyboard.press('Escape');

  // The spec is still found where it went (B3): Ctrl+K.
  await page.getByTestId('rail-help').waitFor();
  await page.getByRole('button', { name: /^Rechercher dans les conversations, la spec et les décisions/ }).click();
  const palette = page.getByRole('dialog', { name: 'Rechercher dans les conversations, la spec et les décisions' });
  await expect(palette).toBeVisible();
  await page.keyboard.type('jamais une quatrième');
  await expect(palette.getByRole('group', { name: 'Spec de demo-api' }).getByRole('option')).toContainText('Échéances');
  await page.keyboard.press('Escape');

  // The settings read as they were written: `features.docs` still on, never rewritten by the window.
  expect(JSON.parse(fs.readFileSync(settingsFile, 'utf8')).features.docs).toBe(true);
});
