// The window of the team (TU-5), for the specs `team*`: opened by the team's tile in the rail (the window's one way in
// since « Avancé » no longer speaks of the team), at one of its tabs, then one of the screens a tab opens in its place.

import type { Locator, Page } from '@playwright/test';
import { expect } from './fixture';

export type TeamTab = 'Membres' | 'Projets' | 'Réglages' | 'Administration';

/** Opens the window of the team `name` by its tile, at `tab`; then, when given, clicks `button` in it (« Historique »,
 *  « Modifier… », « Overseer de l’équipe », « Plugins de l’équipe »…). Answers the window. */
export async function openTeam(page: Page, opts: { name?: string; tab?: TeamTab; button?: string | RegExp } = {}): Promise<Locator> {
  const name = opts.name ?? 'ACME';
  // The tile shows once the team is read; its label carries what waits (« ACME, 1 en attente »).
  const tile = page.getByTestId('team-tile').filter({ hasText: name.slice(0, 1) });
  await expect(tile.first()).toBeVisible({ timeout: 30_000 });
  await tile.first().click();
  const dialog = page.getByRole('dialog', { name });
  await expect(dialog).toBeVisible();
  if (opts.tab) await dialog.getByRole('tab', { name: new RegExp(`^${opts.tab}`) }).click();
  if (opts.button) await dialog.getByRole('button', { name: opts.button }).click();
  return dialog;
}

/** A tab of the window already open. */
export async function teamTab(dialog: Locator, tab: TeamTab): Promise<void> {
  await dialog.getByRole('tab', { name: new RegExp(`^${tab}`) }).click();
}

/** The window of the teams with no team yet (or another one to join): with no project, the button of the empty work
 *  area; else the rail's « + », then « Équipes… » (its menu shows with closed projects or a server). */
export async function openTeamsMenu(page: Page): Promise<Locator> {
  const welcome = page.locator('.work').getByRole('button', { name: 'Rejoindre ou créer une équipe…' });
  const project = page.locator('.work:not(:empty):not(:has(.welcome))');
  await expect(welcome.or(project).first()).toBeVisible({ timeout: 60_000 });
  if (await welcome.count()) await welcome.click();
  else {
    await page.locator('nav.rail').getByRole('button', { name: 'Ajouter un projet' }).click();
    await page.getByRole('menuitem', { name: /^Équipes…/ }).click();
  }
  const dialog = page.getByRole('dialog', { name: 'Équipes' });
  await expect(dialog).toBeVisible();
  return dialog;
}
