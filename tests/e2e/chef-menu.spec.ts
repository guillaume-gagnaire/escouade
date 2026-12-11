// « Nommer chef d’escouade » in an agent's menu (ESC-882): in a project without a squad lead, a right click on an agent
// names it, and Réglages › Projets › Équipe shows it (saved as its own field saves it, kept after a restart); another
// agent is offered to take its place; on the squad lead, « Retirer le rôle de chef d’escouade » leaves the project
// without one. At 1440 × 900 and at 1024 × 728.
import type { Page } from '@playwright/test';
import { addProject, closeSettings, expect, openSettingsPage, test } from './fixture';

const SIZES = [
  { width: 1440, height: 900 },
  { width: 1024, height: 728 },
];

const card = (page: Page, id: string) => page.locator(`aside.side .agent[data-agent="${id}"]`);

/** The menu of the agent `id`'s card, by a right click. */
async function menuOf(page: Page, id: string) {
  await card(page, id).click({ button: 'right' });
  const m = page.getByRole('menu').first();
  await expect(m).toBeVisible();
  return m;
}

/** The squad lead Réglages › Projets › Équipe shows: the name of the agent chosen, « Aucun » for none. */
async function chefShown(page: Page) {
  const dialog = await openSettingsPage(page, 'Équipe');
  const field = dialog.getByRole('combobox', { name: 'Chef d’escouade' });
  await expect(field).toBeVisible();
  const shown = await field.evaluate((el) => (el as HTMLSelectElement).selectedOptions[0]?.textContent?.trim() ?? '');
  await closeSettings(dialog);
  return shown;
}

for (const size of SIZES) {
  test(`a right click on an agent names it squad lead, then takes the role back (${size.width} × ${size.height})`, async ({ app }) => {
    test.setTimeout(180_000);
    let { page } = app;
    await page.setViewportSize(size);
    await addProject(page, app.repo);
    const side = page.locator('aside.side');
    await expect(side.locator('.agent')).toHaveCount(1);
    await page.keyboard.press('Control+N');
    await expect(side.locator('.agent')).toHaveCount(2);
    const ids = (await side.locator('.agent').evaluateAll((els) => els.map((e) => e.getAttribute('data-agent')))) as string[];
    const [a, b] = ids;
    const nameOf = async (id: string) => (await card(page, id).locator('.name').first().textContent())!.trim();
    const nameA = await nameOf(a);

    // No squad lead: « Nommer chef d’escouade » on any agent, nothing to take back.
    expect(await chefShown(page)).toBe('Aucun');
    let m = await menuOf(page, a);
    await expect(m.getByRole('menuitem', { name: 'Retirer le rôle de chef d’escouade' })).toHaveCount(0);
    await m.getByRole('menuitem', { name: 'Nommer chef d’escouade', exact: true }).click();
    await expect(m).toBeHidden();
    await expect.poll(() => chefShown(page)).toBe(nameA);

    // Kept as the page Équipe keeps it: after a restart.
    page = await app.restart();
    await expect(card(page, a)).toBeVisible();
    expect(await chefShown(page)).toBe(nameA);

    // Another agent is the squad lead: still offered, to take its place.
    m = await menuOf(page, b);
    await expect(m.getByRole('menuitem', { name: 'Nommer chef d’escouade', exact: true })).toBeVisible();
    await expect(m.getByRole('menuitem', { name: 'Retirer le rôle de chef d’escouade' })).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(m).toBeHidden();

    // On the squad lead: « Retirer le rôle de chef d’escouade », and the project has none.
    m = await menuOf(page, a);
    await expect(m.getByRole('menuitem', { name: 'Nommer chef d’escouade', exact: true })).toHaveCount(0);
    await m.getByRole('menuitem', { name: 'Retirer le rôle de chef d’escouade' }).click();
    await expect.poll(() => chefShown(page)).toBe('Aucun');
    m = await menuOf(page, a);
    await expect(m.getByRole('menuitem', { name: 'Nommer chef d’escouade', exact: true })).toBeVisible();
    await page.keyboard.press('Escape');
  });
}
