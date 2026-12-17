// « Créer une équipe » without a token, « Quitter » and « Effacer » (MT-4, docs/TEAM-MULTI.md § 6.2 and § 6.7,
// design/team-multi `creer`) on the real app: a new `escouade-team-server` started by the test, taken by Léa from
// « Ajouter un serveur » (the line of its log); she creates Atlas under it — its name, its recovery key, its team code —
// and is its first administrator. Hugo, a second app whose account the server does not let create a team, is refused;
// invited in Atlas, he leaves it. Léa, its last administrator, cannot leave; she erases the team by its name typed back:
// the server keeps nothing of it, the copies stay until « Retirer de cet appareil ».
//
// At both sizes (ESCOUADE_E2E_VIEWPORT=1024x728). With ESCOUADE_E2E_SHOTS=<folder>, the screens are captured there, dark
// and light. The server's port: the worktree's `ESCOUADE_PORT_BASE` + 8, else one the system gives.

import fs from 'node:fs';
import path from 'node:path';
import type { Locator, Page } from '@playwright/test';
import { expect, test } from './fixture';
import { letIn } from './team-admit';
import { startTeamServer, type RunningTeamServer } from './team-server-bin';
import { addTeamServer, openServers, openTeam, teamServer } from './team-window';

const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const SIZE = process.env.ESCOUADE_E2E_VIEWPORT ? `-${process.env.ESCOUADE_E2E_VIEWPORT.split('x')[0]}` : '';

const LEA = { userName: 'Léa Moreau', userId: '1ea0a0a0', nameAsked: true };
const HUGO = { userName: 'Hugo Lefèvre', userId: '4060f000', nameAsked: true };

let server: RunningTeamServer;

test.beforeAll(async () => {
  test.setTimeout(600_000);
  server = await startTeamServer('team-create-');
});
test.afterAll(() => server?.stop());

test.use({ appEnv: { ESCOUADE_TEAMS_EVERY_MS: '800' }, preStart: { run: () => LEA } });

/** A command of a window's own core. */
function ipc<T>(page: Page, cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  return page.evaluate(
    ([c, a]) =>
      (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__.invoke(
        c as string,
        a,
      ),
    [cmd, args] as const,
  ) as Promise<T>;
}

async function shot(page: Page, name: string, what: Locator) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  for (const theme of ['dark', 'light']) {
    await page.evaluate((th) => (document.documentElement.dataset.theme = th), theme);
    await page.waitForTimeout(150);
    await what.screenshot({ path: path.join(SHOTS, `${name}${theme === 'light' ? '-clair' : ''}${SIZE}.png`), animations: 'disabled' });
  }
  await page.evaluate(() => delete document.documentElement.dataset.theme);
}

interface TeamRead {
  id: string;
  name: string;
  joined: boolean;
  members: number;
  ended: string | null;
  invitations: { ready: boolean }[];
}
const teamsOf = (page: Page) => ipc<TeamRead[]>(page, 'team_list');

test('a team created without a token on a server just taken, left by a member, erased by its administrator', async ({ app }) => {
  test.setTimeout(420_000);
  const { page } = app;

  // Léa takes the new server, then « Créer une équipe » under it.
  const add = await addTeamServer(page, server.host);
  await add.getByRole('textbox', { name: 'Ligne du code de prise' }).fill(server.claimLine());
  await add.getByTestId('claim-code-go').click();
  await expect(add.getByTestId('claim-done')).toHaveAttribute('data-kind', 'team', { timeout: 30_000 });
  await add.getByTestId('claim-team-create').click();

  const dialog = page.getByRole('dialog', { name: 'Réglages' });
  await expect(dialog.getByRole('heading', { name: 'Créer une équipe', level: 1 })).toBeVisible();
  await expect(dialog.getByText(`Sur ${server.host}. Tu en seras le premier administrateur.`)).toBeVisible();
  await expect(dialog.getByTestId('create-back')).toContainText(server.host);
  const name = dialog.getByLabel('Nom de l’équipe');
  await expect(name).toBeFocused();
  await name.fill('Atlas');
  await expect(dialog.getByTestId('team-create-plaque')).toHaveText('A');
  await expect(dialog.getByTestId('create-team')).not.toContainText(/jeton/i);
  const panel = dialog.locator('#settings-panel');
  expect(await panel.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
  await shot(page, 'creer', dialog);
  await dialog.getByRole('button', { name: 'Continuer' }).click();

  // Its recovery key: 24 words, three typed back.
  const grid = dialog.getByRole('list', { name: 'La clé de secours' });
  await expect(grid.getByRole('listitem')).toHaveCount(24, { timeout: 30_000 });
  const words = await grid.locator('.w').allTextContents();
  await dialog.getByLabel('J’ai noté les 24 mots et les six mots de l’équipe').check();
  await dialog.getByRole('button', { name: 'Continuer' }).click();
  const asked = dialog.getByLabel(/Mot n° \d+/);
  await expect(asked).toHaveCount(3);
  for (let i = 0; i < 3; i++) {
    const label = await asked.nth(i).evaluate((el) => el.closest('label')!.textContent!);
    await asked.nth(i).fill(words[Number(/\d+/.exec(label)![0]) - 1]);
  }
  await dialog.getByRole('button', { name: 'Confirmer' }).click();

  // The end: the team code, drawn in place.
  await expect(dialog.getByRole('heading', { name: 'L’équipe est prête', level: 1 })).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Inviter une personne' })).toBeVisible();
  await dialog.getByRole('button', { name: 'Donner le code d’équipe' }).click();
  await dialog.getByTestId('team-code').getByRole('button', { name: 'Créer un code' }).click();
  await expect(dialog.getByTestId('team-code-value')).toHaveText(/^\w{4}(-\w{4}){3}$/, { timeout: 30_000 });
  await shot(page, 'creer-fin', dialog);
  await dialog.getByRole('button', { name: 'Terminer' }).click();
  const block = teamServer(dialog, server.host);
  await expect(block.getByTestId('server-team')).toContainText('Atlas');
  await expect(block.getByTestId('server-team')).toContainText('Administrateur · 1 membre');
  const [atlas] = await teamsOf(page);

  // Hugo: the server lets only the accounts its owner allows. Then invited by Léa, he is a member.
  const hugoData = path.join(app.root, 'hugo-data');
  fs.mkdirSync(hugoData);
  const settings = JSON.parse(fs.readFileSync(path.join(app.data, 'settings.json'), 'utf8'));
  fs.writeFileSync(path.join(hugoData, 'settings.json'), JSON.stringify({ ...settings, ...HUGO }));
  const hugo = await app.second(hugoData);
  const refused = await ipc(hugo, 'team_create', { server: server.host, name: 'Pirate' }).then(
    () => 'made',
    (e) => String(e),
  );
  expect(refused).toContain('Ce serveur ne te laisse pas créer d’équipe');
  expect(await teamsOf(hugo)).toEqual([]);
  const invite = await ipc<{ url: string }>(page, 'team_invite', { team: atlas.id, role: 'member', hours: 24 });
  // The invitation registered on the server by Léa's device, before Hugo uses it.
  await expect.poll(async () => (await teamsOf(page))[0].invitations[0]?.ready, { timeout: 60_000 }).toBe(true);
  const asking = await ipc<{ joinWords: string[] }>(hugo, 'team_join', { link: invite.url, name: 'Atlas' });
  await letIn(page, asking.joinWords);
  await expect.poll(async () => (await teamsOf(hugo))[0].joined, { timeout: 60_000 }).toBe(true);
  await expect.poll(async () => (await teamsOf(page))[0].members, { timeout: 60_000 }).toBe(2);

  // « Quitter Atlas », from Membres: his window only offers to remove it; Léa's device takes him out of the group.
  const his = await openTeam(hugo, { name: 'Atlas', tab: 'Membres' });
  const leave = his.getByTestId('team-leave');
  await expect(leave.getByRole('button', { name: 'Effacer l’équipe…' })).toHaveCount(0);
  await leave.getByRole('button', { name: 'Quitter Atlas' }).click();
  await leave.getByRole('alertdialog').getByRole('button', { name: 'Quitter Atlas' }).click();
  await expect(his.getByTestId('team-ended')).toContainText('Tu as quitté « Atlas »', { timeout: 30_000 });
  await expect.poll(async () => (await teamsOf(page))[0].members, { timeout: 60_000 }).toBe(1);

  // Léa, the last administrator, does not leave; she erases the team, its name typed back.
  const hers = await openTeamFrom(dialog, page, 'Atlas');
  const part = hers.getByTestId('team-leave');
  await part.getByRole('button', { name: 'Quitter Atlas' }).click();
  await part.getByRole('alertdialog').getByRole('button', { name: 'Quitter Atlas' }).click();
  await expect(part.getByRole('alert')).toContainText('C’est le dernier administrateur de l’équipe');
  await part.getByRole('button', { name: 'Effacer l’équipe…' }).click();
  const go = part.getByRole('button', { name: 'Effacer l’équipe', exact: true });
  await part.getByTestId('team-erase-name').fill('atlas');
  await expect(go).toBeDisabled();
  await part.getByTestId('team-erase-name').fill('Atlas');
  await part.scrollIntoViewIfNeeded();
  await shot(page, 'effacer', hers);
  await go.click();
  await expect(hers.getByTestId('team-ended')).toContainText(`« Atlas » est effacée de ${server.host}`, { timeout: 30_000 });
  await shot(page, 'effacee', hers);

  // Nothing of it on the server; under its server the copies are said, until « Retirer de cet appareil ».
  expect((await ipc<{ teams: unknown[] }>(page, 'team_server_account', { server: server.host })).teams).toEqual([]);
  await hers.getByRole('button', { name: 'Toutes les équipes' }).click();
  const ended = teamServer(await openServers(page), server.host).getByTestId('server-ended');
  await expect(ended).toContainText('Effacée');
  await ended.getByRole('button', { name: 'Ouvrir' }).click();
  const over = page.getByRole('dialog', { name: 'Atlas' });
  await over.getByRole('button', { name: 'Retirer de cet appareil' }).click();
  await over.getByRole('alertdialog').getByRole('button', { name: 'Retirer de cet appareil' }).click();
  await expect.poll(() => teamsOf(page), { timeout: 30_000 }).toEqual([]);

  // The keychain keeps nothing of the test.
  for (const p of [page, hugo]) await ipc(p, 'team_forget_server', { server: server.host });
});

/** The window of a team by « Ouvrir » under its server, the settings open on the list. */
async function openTeamFrom(dialog: Locator, page: Page, name: string): Promise<Locator> {
  await dialog.getByTestId('server-team').filter({ hasText: name }).getByRole('button', { name: 'Ouvrir' }).click();
  const window = page.getByRole('dialog', { name });
  await expect(window).toBeVisible();
  return window;
}
