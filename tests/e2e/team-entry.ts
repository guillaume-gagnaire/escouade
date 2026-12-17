// The entry by the team code (MT-6), as the screens give it, for the specs that have a newcomer enter a team: the code made
// in « Membres », opened in « Rejoindre avec un code », the request and its wait, then its row in « À toi ».

import type { Locator, Page } from '@playwright/test';
import { expect, openSettingsPage } from './fixture';
import { openTeam } from './team-window';

/** A command of a window's own core. */
export function ipc<T>(page: Page, cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  return page.evaluate(
    ([c, a]) =>
      (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__.invoke(
        c as string,
        a,
      ),
    [cmd, args] as const,
  ) as Promise<T>;
}

/** The code of the team, made in « Membres »; its link. */
export async function makeCode(page: Page, name: string, id: string): Promise<string> {
  const window = await openTeam(page, { name, tab: 'Membres' });
  const code = window.getByTestId('team-code');
  await code.getByRole('button', { name: 'Créer un code' }).click();
  await expect(code.getByTestId('team-code-value')).toHaveText(/^[0-9A-Z]{4}(-[0-9A-Z]{4}){3}$/, { timeout: 30_000 });
  await page.keyboard.press('Escape');
  const { link } = await ipc<{ link: string }>(page, 'team_code', { team: id });
  // Its server, its code, and the team it is of (ESC-910).
  expect(link).toMatch(/^escouade:\/\/team\/code\/[^/]+\/[0-9A-Z]{16}\/[0-9A-Z]{16}$/);
  return link;
}

/** The code of a link, as it is dictated: `K7Q4-M2XZ-8PRT-W9HB`. */
export const codeOf = (link: string): string => link.split('/').at(-2)!.match(/.{4}/g)!.join('-');

/** « Rejoindre avec un code » on a link or a code: under the team server known, else by « Ajouter un serveur », where a newcomer
 *  pastes it. */
export async function paste(page: Page, link: string): Promise<Locator> {
  const dialog = await openSettingsPage(page, 'Serveurs');
  const under = dialog.getByTestId('team-server').getByRole('button', { name: 'Rejoindre avec un code' });
  await expect(dialog.getByRole('button', { name: 'Ajouter un serveur' }).first()).toBeVisible();
  if (await under.count()) {
    await under.click();
    await dialog.getByTestId('join-code-field').fill(link);
  } else {
    await dialog.getByRole('button', { name: 'Ajouter un serveur' }).first().click();
    await dialog.getByTestId('add-server-address').fill(link);
    await dialog.getByTestId('add-server-submit').click();
    await expect(dialog.getByTestId('join-code-field')).toHaveValue(link);
  }
  await dialog.getByRole('button', { name: 'Continuer' }).click();
  return dialog;
}

/** A newcomer opens the link, reads the card of the team it opens (its administrator, its six words), and asks to enter
 *  under their name, with a word: the wait. With a code typed, the six words are compared before. `seen` sees the form filled in. */
export async function ask(
  page: Page,
  link: string,
  team: { name: string; six: string[]; admin: string },
  who: { name: string; word: string },
  seen: (dialog: Locator) => Promise<void> = async () => {},
): Promise<Locator> {
  const dialog = await paste(page, link);
  const card = dialog.getByTestId('join-card');
  await expect(card).toContainText(team.name, { timeout: 30_000 });
  await expect(card).toContainText(`administrateurs : ${team.admin}`);
  await expect(card.getByTestId('join-card-words').getByRole('listitem')).toHaveText(team.six);
  await expect(dialog.getByTestId('join-name')).toHaveValue(who.name);
  if (link.includes('/')) {
    await expect(card).toContainText('C’est bien l’équipe de ton lien.');
    await expect(dialog.getByTestId('join-compare')).toHaveCount(0);
  } else {
    await expect(dialog.getByTestId('join-compare')).toContainText('demande à un administrateur les six mots de son équipe');
    await expect(dialog.getByTestId('join-ask')).toBeDisabled();
  }
  await dialog.getByTestId('join-message').fill(who.word);
  await seen(dialog);
  if (!link.includes('/')) await dialog.getByTestId('join-compared').check();
  await dialog.getByTestId('join-ask').click();
  const wait = dialog.getByTestId('entry-wait');
  await expect(wait).toHaveAttribute('data-state', 'waiting', { timeout: 30_000 });
  return wait;
}

/** The request of `who` in an administrator's box « À toi »: its pane. */
export async function inBox(page: Page, team: string, who: string): Promise<Locator> {
  await page.getByTestId('inbox-tile').click();
  const row = page.getByTestId('inbox-queue').locator('[data-testid="ivw-row"][data-source="teamAdmission"]');
  await expect(row).toHaveCount(1, { timeout: 60_000 });
  await expect(row).toContainText(`${who} veut entrer dans ${team}`);
  await row.click();
  return page.getByTestId('ivw-pane');
}
