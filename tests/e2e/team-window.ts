// The window of the team (TU-5), for the specs `team*`: opened by the team's tile in the rail (the window's one way in
// since « Avancé » no longer speaks of the team), at one of its tabs, then one of the screens a tab opens in its place.

import type { Locator, Page } from '@playwright/test';
import { expect, openSettingsPage } from './fixture';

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

/** Réglages › Serveurs (MT-7, docs/TEAM-MULTI.md § 12.2), where the teams are under their server: the dialog. */
export async function openServers(page: Page): Promise<Locator> {
  return openSettingsPage(page, 'Serveurs');
}

/** « Ajouter un serveur » on the team server `host` (its head button), recognized: the page, on its two ways. */
export async function addTeamServer(page: Page, host: string): Promise<Locator> {
  const dialog = await openServers(page);
  await dialog.getByRole('button', { name: 'Ajouter un serveur' }).first().click();
  const add = dialog.getByTestId('add-server');
  // A server of the test speaks http on the loopback: its scheme said, else https is tried.
  await add.getByTestId('add-server-address').fill(/^https?:\/\//.test(host) ? host : `http://${host}`);
  await add.getByTestId('add-server-submit').click();
  await expect(add.getByTestId('add-server-kind')).toHaveAttribute('data-kind', 'team', { timeout: 30_000 });
  return add;
}

/** A team server's block in Réglages › Serveurs. */
export function teamServer(dialog: Locator, host: string): Locator {
  return dialog.getByTestId('team-server').and(dialog.locator(`[data-host="${host}"]`));
}

/**
 * Until a team is created without a token (MT-4), the server of the tests creates one with the token of `test-team`:
 * the window's own « Créer une équipe » asks none, so the token is added to its call, for this page only. Tauri's
 * `invoke` and `ipc` are frozen; its IPC goes by `fetch` to the `ipc` scheme, the command at the end of the address,
 * its arguments a JSON body: that body gets the token.
 */
export async function createWithToken(page: Page, token: string): Promise<void> {
  await page.evaluate((token) => {
    const send = window.fetch.bind(window);
    window.fetch = (input: RequestInfo | URL, init?: RequestInit) => {
      const url = typeof input === 'string' ? input : input instanceof URL ? input.href : input.url;
      if (/\/team_create(\?|$)/.test(url) && typeof init?.body === 'string') {
        init = { ...init, body: JSON.stringify({ ...JSON.parse(init.body), token }) };
      }
      return send(input, init);
    };
  }, token);
}
