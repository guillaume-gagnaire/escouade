// The Kanban's folded cards (ESC-73): folded by default, a bar of the criteria met in place of their list, the agent's
// steps hidden and its line kept; the chevron unfolds a card by the mouse and the keyboard without opening its ticket,
// the choice kept by ticket in the interface's state; « Tout déplier / Tout replier » and « Cartes repliées par défaut »
// in the menu « Cartes ». At 1440 × 900 and 1024 × 768. With ESCOUADE_E2E_SHOTS, the captures of the variant posed and
// of two others (« pastilles », « compteur seul », drawn by a style over the app's), dark and light.

import fs from 'node:fs';
import path from 'node:path';
import type { Locator, Page } from '@playwright/test';
import { addProject, expect, test } from './fixture';

const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const SIZES = [
  { width: 1440, height: 900, name: '1440' },
  { width: 1024, height: 768, name: '1024' },
];

/** The two variants not posed, drawn over the app's bar: its segments, or its count alone. */
const VARIANTS: Record<string, string> = {
  pastilles: `.cbar { background: none !important; height: 5px !important; border-radius: 0 !important;
      -webkit-mask: repeating-linear-gradient(90deg, #000 0 calc((100% - (var(--n) - 1) * 3px) / var(--n)),
        transparent 0 calc((100% - (var(--n) - 1) * 3px) / var(--n) + 3px)) !important; }
    .cbar::before { content: ''; position: absolute; inset: 0; background: rgba(var(--fg-rgb), 0.12); }
    .cbar { position: relative; } .cbar i { position: relative; }`,
  compteur: `.cbar { display: none !important; } .cratio.num { flex: 1 !important; color: var(--soft) !important; }
    .cratio.num::after { content: ' critères'; color: var(--muted); font-weight: 450; }`,
};

/** A ticket made from the « + » of « À faire », with its criteria (one per line), its loops, the ticket it comes after. */
async function newTicket(page: Page, title: string, criteria?: string[], loops?: number, after?: string) {
  await page.getByRole('button', { name: 'Nouveau ticket' }).click();
  const dialog = page.getByRole('dialog', { name: 'Nouveau ticket' });
  await dialog.getByRole('textbox', { name: 'Titre du ticket' }).fill(title);
  if (criteria) await dialog.getByRole('textbox', { name: "Critères d'acceptation" }).fill(criteria.join('\n'));
  if (loops)
    await dialog
      .getByRole('group', { name: 'Boucles max' })
      .getByRole('button', { name: String(loops) })
      .click();
  if (after) {
    await dialog.getByRole('button', { name: /^Après / }).click();
    await dialog.getByRole('checkbox', { name: new RegExp(after) }).check();
  }
  await dialog.getByRole('button', { name: 'Ajouter', exact: true }).click();
  await expect(dialog).toBeHidden();
}

const theme = (page: Page, t: 'dark' | 'light') =>
  page.evaluate((t) => {
    document.documentElement.dataset.theme = t;
    document.documentElement.style.colorScheme = t;
  }, t);

/** Nothing gliding, for the captures. */
const still = (page: Page) =>
  page.evaluate(() => {
    if (document.getElementById('still')) return;
    const style = document.createElement('style');
    style.id = 'still';
    style.textContent = '*, *::before, *::after { transition: none !important; animation: none !important; }';
    document.head.append(style);
  });

/** A variant drawn over the app's (none: the variant posed). */
const variant = (page: Page, css: string) =>
  page.evaluate((css) => {
    document.getElementById('fold-variant')?.remove();
    if (!css) return;
    const style = document.createElement('style');
    style.id = 'fold-variant';
    style.textContent = css;
    document.head.append(style);
  }, css);

/** What leaves its card: the bar, its count, its chevron. */
const outside = (card: Locator) =>
  card.evaluate((c) => {
    const r = c.getBoundingClientRect();
    return [...c.querySelectorAll('[data-card-fold] > *')]
      .map((e) => [e.className, e.getBoundingClientRect()] as const)
      .filter(([, b]) => b.left < r.left - 0.5 || b.right > r.right + 0.5)
      .map(([n]) => String(n));
  });

test('the Kanban’s cards are folded by default, unfolded one by one or all at once, at 1440 and 1024', async ({ app }) => {
  test.setTimeout(240_000);
  const { page } = app;
  await addProject(page, app.repo, { firstAgent: false });
  await page.getByRole('button', { name: /^Kanban/ }).click();
  const col = (name: string) => page.getByRole('region', { name });
  // To test: five criteria, three loops: three met (« 3/5 »), the agent's steps.
  await newTicket(
    page,
    'Export CSV des factures',
    ['Un bouton Exporter', 'Les colonnes du tableau', 'Le séparateur choisi', 'Les accents gardés', 'Un test e2e'],
    3,
  );
  await expect(col('À tester').locator('.card')).toHaveCount(1, { timeout: 90_000 });
  // Under way: a slow turn, its criteria none met yet.
  await newTicket(page, 'Limiter les tentatives de connexion [lent:600]');
  await expect(col('En cours').locator('.card')).toHaveCount(1, { timeout: 60_000 });
  // To do: after DEM-2, three criteria.
  await newTicket(
    page,
    'Journal d’audit des connexions',
    ['Chaque connexion écrite', 'Rien de secret', 'Lisible dans Réglages'],
    undefined,
    'DEM-2',
  );
  await expect(col('À faire').locator('.card')).toHaveCount(1);

  const review = col('À tester').locator('.card').first();
  const doing = col('En cours').locator('.card').first();
  const todo = col('À faire').locator('.card').first();
  const chevron = (card: Locator) => card.getByRole('button', { name: 'Critères et étapes' });

  // Folded: no list of criteria nor of steps, a bar with its count and its name.
  await expect(page.getByRole('list', { name: 'Critères' })).toHaveCount(0);
  await expect(page.getByRole('list', { name: 'Avancement' })).toHaveCount(0);
  const bar = review.getByRole('progressbar', { name: '3 critères sur 5 atteints' });
  await expect(bar).toBeVisible();
  await expect(bar).toHaveAttribute('aria-valuenow', '3');
  await expect(review.locator('.cratio')).toHaveText('3/5');
  await expect(todo.getByRole('progressbar', { name: '0 critère sur 3 atteint' })).toBeVisible();
  await expect(doing.getByRole('progressbar')).toBeVisible();
  for (const c of [review, doing, todo]) await expect(chevron(c)).toHaveAttribute('aria-expanded', 'false');
  // Its key, its title, its loops stay.
  await expect(review.getByText('DEM-1', { exact: true })).toBeVisible();
  await expect(review.getByRole('heading', { name: 'Export CSV des factures' })).toBeVisible();

  for (const size of SIZES) {
    await page.setViewportSize(size);
    const where = `${size.width}`;
    for (const c of [review, doing, todo]) expect(await outside(c), `nothing leaves the card, ${where}`).toEqual([]);
    // The chevron, by the mouse: the card unfolds, its ticket stays closed (the Kanban stays on screen).
    const folded = (await review.boundingBox())!.height;
    await chevron(review).click();
    await expect(chevron(review)).toHaveAttribute('aria-expanded', 'true');
    await expect(review.getByRole('list', { name: 'Critères' }).getByRole('listitem')).toHaveCount(5);
    await expect(review.getByRole('list', { name: 'Avancement' })).toBeVisible();
    await expect(col('À tester')).toBeVisible();
    expect((await review.boundingBox())!.height, `unfolded is taller, ${where}`).toBeGreaterThan(folded + 40);
    await chevron(review).click();
    await expect(review.getByRole('list', { name: 'Critères' })).toHaveCount(0);
    expect((await review.boundingBox())!.height, `folded again, ${where}`).toBeCloseTo(folded, 0);
    // By the keyboard: Enter unfolds, Space folds, the ticket's form never opens.
    await chevron(todo).focus();
    await page.keyboard.press('Enter');
    await expect(chevron(todo)).toHaveAttribute('aria-expanded', 'true');
    await expect(todo.getByRole('list', { name: 'Critères' })).toBeVisible();
    await page.keyboard.press('Space');
    await expect(chevron(todo)).toHaveAttribute('aria-expanded', 'false');
    await expect(page.getByRole('dialog')).toHaveCount(0);
  }

  // Kept by ticket in the interface's state, saved with it.
  await chevron(review).click();
  const state = () => JSON.parse(fs.readFileSync(path.join(app.root, 'data', 'state.json'), 'utf8'));
  await expect.poll(() => Object.values(state().ui?.cardsOpen ?? {}).filter(Boolean).length, { timeout: 15_000 }).toBe(1);
  await expect(chevron(todo)).toHaveAttribute('aria-expanded', 'false');

  // The ticket's detail shows everything: its form, its three criteria.
  await todo.getByRole('heading').click();
  const form = page.getByRole('dialog', { name: /DEM-3/ });
  await expect(form.getByRole('textbox', { name: "Critères d'acceptation" })).toHaveValue(
    'Chaque connexion écrite\nRien de secret\nLisible dans Réglages',
  );
  await page.keyboard.press('Escape');
  await expect(form).toHaveCount(0);

  // « Tout déplier », « Tout replier », and the setting.
  const cards = async (name: string) => {
    await page.getByRole('button', { name: 'Déplier ou replier les cartes' }).click();
    await page.getByRole('menuitem', { name }).or(page.getByRole('menuitemcheckbox', { name })).click();
  };
  await cards('Tout déplier');
  await expect(page.getByRole('list', { name: 'Critères' })).toHaveCount(3);
  await cards('Tout replier');
  await expect(page.getByRole('list', { name: 'Critères' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Déplier ou replier les cartes' }).click();
  await expect(page.getByRole('menuitemcheckbox', { name: 'Cartes repliées par défaut' })).toHaveAttribute('aria-checked', 'true');
  await page.getByRole('menuitemcheckbox', { name: 'Cartes repliées par défaut' }).click();
  await expect(page.getByRole('list', { name: 'Critères' })).toHaveCount(3);
  await expect.poll(() => state().ui?.cardsFolded, { timeout: 15_000 }).toBe(false);
  await cards('Cartes repliées par défaut');
  await expect(page.getByRole('list', { name: 'Critères' })).toHaveCount(0);

  if (SHOTS) {
    fs.mkdirSync(SHOTS, { recursive: true });
    await still(page);
    await page.mouse.move(2, 2);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    const board = page.locator('main.board');
    for (const t of ['dark', 'light'] as const) {
      await theme(page, t);
      for (const size of SIZES) {
        await page.setViewportSize(size);
        for (const [name, css] of [['posee', ''], ...Object.entries(VARIANTS)]) {
          await variant(page, css);
          await board.screenshot({ path: path.join(SHOTS, `${name}-${t}-${size.name}.png`) });
        }
        await variant(page, '');
        // For comparison: the same board, every card unfolded.
        await cards('Tout déplier');
        await page.mouse.move(2, 2);
        await board.screenshot({ path: path.join(SHOTS, `deplie-${t}-${size.name}.png`) });
        await cards('Tout replier');
        await page.mouse.move(2, 2);
      }
    }
  }
});
