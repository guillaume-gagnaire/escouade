// Two teams on one server, three clients live (MT-11, docs/TEAM-MULTI.md § 15) on the real app: the whole journey of an open
// server, and what each of them sees of the others. Léa takes the new `escouade-team-server` and creates Acme; Malik asks
// to enter with its code, and she lets him in with one click. Inès, a third app, creates Lab on the same server, with
// « Vérifier chaque arrivée » on; Malik asks there too, and she finds his six words. Then, seen from the app: nothing of
// Acme at Inès's, nothing of Lab at Léa's, both teams at Malik's, who leaves Acme and stays in Lab.
//
// The server's bounds are said here (`--accounts-per-hour`…), never lifted for the loopback: the three apps come from one
// address. Its port: the worktree's `ESCOUADE_PORT_BASE` + 8, else one the system gives. At both sizes
// (ESCOUADE_E2E_VIEWPORT=1024x728). With ESCOUADE_E2E_SHOTS=<folder>, the screens are captured there.

import fs from 'node:fs';
import path from 'node:path';
import type { Locator, Page } from '@playwright/test';
import { expect, test } from './fixture';
import { ask, inBox, ipc, makeCode } from './team-entry';
import { startTeamServer, type RunningTeamServer } from './team-server-bin';
import { addTeamServer, openServers, openTeam, teamServer } from './team-window';

const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const SIZE = process.env.ESCOUADE_E2E_VIEWPORT ? `-${process.env.ESCOUADE_E2E_VIEWPORT.split('x')[0]}` : '';

const LEA = { userName: 'Léa Moreau', userId: '1ea0a0a0', nameAsked: true };
const MALIK = { userName: 'Malik Benali', userId: '3a11c000', nameAsked: true };
const INES = { userName: 'Inès Faure', userId: '14e50000', nameAsked: true };

let server: RunningTeamServer;

test.beforeAll(async () => {
  test.setTimeout(600_000);
  server = await startTeamServer('team-two-', {
    anyoneCreates: true,
    args: ['--accounts-per-hour', '20', '--requests-per-hour', '20', '--teams-per-day', '5'],
  });
});
test.afterAll(() => server?.stop());

// The box « À toi » rests on the MCP server: on.
test.use({ appEnv: { ESCOUADE_TEAMS_EVERY_MS: '800' }, preStart: { run: () => ({ mcpEnabled: true, ...LEA }) } });

interface TeamRead {
  id: string;
  name: string;
  members: number;
  role: string;
  fingerprint: string[];
}
const teamsOf = (page: Page) => ipc<TeamRead[]>(page, 'team_list');
const named = async (page: Page, name: string) => (await teamsOf(page)).find((t) => t.name === name);

async function shot(page: Page, name: string, what: Page | Locator = page) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  await page.mouse.move(1, 1);
  await what.screenshot({ path: path.join(SHOTS, `${name}${SIZE}.png`), animations: 'disabled' });
}

/** « Créer une équipe », its page open: the name, the 24 words noted and three typed back, up to « Terminer ». */
async function create(page: Page, name: string): Promise<void> {
  const dialog = page.getByRole('dialog', { name: 'Réglages' });
  await expect(dialog.getByRole('heading', { name: 'Créer une équipe', level: 1 })).toBeVisible();
  await dialog.getByLabel('Nom de l’équipe').fill(name);
  await dialog.getByRole('button', { name: 'Continuer' }).click();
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
  await expect(dialog.getByRole('heading', { name: 'L’équipe est prête', level: 1 })).toBeVisible();
  await dialog.getByRole('button', { name: 'Terminer' }).click();
  await expect(teamServer(dialog, server.host).getByTestId('server-team')).toContainText(name);
  await page.keyboard.press('Escape');
}

/** What an app keeps on its disk, read for `words`: those found, each with its file. */
function kept(data: string, words: string[]): string[] {
  const found: string[] = [];
  const read = (at: string) => {
    for (const e of fs.readdirSync(at, { withFileTypes: true })) {
      const file = path.join(at, e.name);
      if (e.isDirectory()) {
        read(file);
        continue;
      }
      let bytes: Buffer;
      try {
        bytes = fs.readFileSync(file);
      } catch {
        continue; // Gone, or held by the app for itself alone: not a team's file.
      }
      for (const w of words) if (bytes.includes(Buffer.from(w, 'utf8'))) found.push(`${w} in ${path.relative(data, file)}`);
    }
  };
  read(data);
  return found;
}

/**
 * Nothing of `other` at a client who is not in it: not in what its core lists, nor in what the server says of its account,
 * nor on the rail, in Réglages › Serveurs and in « À toi », nor in its files.
 */
async function nothingOf(page: Page, data: string, mine: TeamRead, other: TeamRead): Promise<void> {
  expect((await teamsOf(page)).map((t) => t.id)).toEqual([mine.id]);
  const account = JSON.stringify(await ipc(page, 'team_server_account', { server: server.host }));
  expect(account).toContain(mine.id);
  expect(account).not.toContain(other.id);
  await expect(page.getByTestId('team-tile')).toHaveCount(1);
  const dialog = await openServers(page);
  const rows = teamServer(dialog, server.host).getByTestId('server-team');
  await expect(rows).toHaveCount(1);
  await expect(rows).toContainText(mine.name);
  await expect(dialog).not.toContainText(other.name);
  await page.keyboard.press('Escape');
  await page.getByTestId('inbox-tile').click();
  await expect(page.getByTestId('inbox-queue').locator('[data-testid="ivw-row"][data-source="teamAdmission"]')).toHaveCount(0);
  expect(await page.locator('body').innerText()).not.toContain(other.name);
  await page.keyboard.press('Escape');
  // The names are found where they should be: the reading of the files would see the other team's.
  expect(kept(data, [mine.id]).length).toBeGreaterThan(0);
  expect(kept(data, [other.id, `"${other.name}"`])).toEqual([]);
}

test('three clients and two teams on one server: create, enter by a click and by the six words, apart, leave', async ({ app }) => {
  test.setTimeout(600_000);
  const { page: lea } = app;
  const settings = JSON.parse(fs.readFileSync(path.join(app.data, 'settings.json'), 'utf8'));
  const folder = (name: string, who: object) => {
    const dir = path.join(app.root, name);
    fs.mkdirSync(dir);
    fs.writeFileSync(path.join(dir, 'settings.json'), JSON.stringify({ ...settings, ...who }));
    return dir;
  };
  const inesData = folder('ines-data', INES);
  const malik = await app.second(folder('malik-data', MALIK));
  const ines = await app.third(inesData);

  // 1. Léa takes the server and creates Acme, then its code.
  const add = await addTeamServer(lea, server.host);
  await add.getByRole('textbox', { name: 'Ligne du code de prise' }).fill(server.claimLine());
  await add.getByTestId('claim-code-go').click();
  await expect(add.getByTestId('claim-done')).toHaveAttribute('data-kind', 'team', { timeout: 30_000 });
  await add.getByTestId('claim-team-create').click();
  await create(lea, 'Acme');
  const acme = (await named(lea, 'Acme'))!;
  const acmeLink = await makeCode(lea, 'Acme', acme.id);

  // 2. Malik asks; one click lets him in.
  const atAcme = await ask(
    malik,
    acmeLink,
    { name: 'Acme', six: acme.fingerprint, admin: LEA.userName },
    { name: MALIK.userName, word: 'Pour le projet mobile.' },
  );
  await expect(atAcme.getByTestId('entry-words')).toHaveCount(0);
  let pane = await inBox(lea, 'Acme', MALIK.userName);
  await expect(pane.getByTestId('entry-suites')).toHaveCount(0);
  await shot(lea, 'trois-clients-un-clic');
  await pane.getByRole('button', { name: 'Faire entrer Malik' }).click();
  await expect.poll(async () => (await named(lea, 'Acme'))?.members, { timeout: 60_000 }).toBe(2);
  await lea.keyboard.press('Escape');
  await expect(atAcme).toHaveAttribute('data-state', 'in', { timeout: 60_000 });
  await malik.keyboard.press('Escape');

  // 3. Inès creates Lab on the same server, every arrival verified.
  await (await addTeamServer(ines, server.host)).getByTestId('add-server-create').click();
  await create(ines, 'Lab');
  const lab = (await named(ines, 'Lab'))!;
  expect(lab.id).not.toBe(acme.id);
  const labLink = await makeCode(ines, 'Lab', lab.id);
  const window = await openTeam(ines, { name: 'Lab', tab: 'Réglages' });
  const verify = window.getByRole('switch', { name: 'Vérifier chaque arrivée' });
  await verify.click();
  // Shown on from the click, and usable again once the code's card says it on the server: what Malik reads next.
  await expect(verify).toBeEnabled({ timeout: 30_000 });
  await expect(verify).toHaveAttribute('aria-checked', 'true');
  await ines.keyboard.press('Escape');

  // 4. Malik asks there too: his six words, found by Inès among the suites. Léa's box says nothing of it.
  const atLab = await ask(malik, labLink, { name: 'Lab', six: lab.fingerprint, admin: INES.userName }, { name: MALIK.userName, word: '' });
  const items = atLab.getByTestId('entry-words').getByRole('listitem');
  await expect(items).toHaveCount(6, { timeout: 30_000 });
  const his = (await items.allTextContents()).map((w) => w.trim().replace(/^\d+/, '')).join(' ');
  pane = await inBox(ines, 'Lab', MALIK.userName);
  await expect(lea.getByTestId('team-tile-count')).toHaveCount(0);
  const admit = pane.getByRole('button', { name: 'Faire entrer Malik' });
  await expect(admit).toBeDisabled();
  await pane.getByTestId('entry-suites').getByRole('radio', { name: his }).check();
  await shot(ines, 'trois-clients-six-mots');
  await admit.click();
  await expect(atLab).toHaveAttribute('data-state', 'in', { timeout: 60_000 });
  await malik.keyboard.press('Escape');
  await expect.poll(async () => (await named(ines, 'Lab'))?.members, { timeout: 60_000 }).toBe(2);
  await ines.keyboard.press('Escape');

  // 5. Apart, seen from each app: both teams at Malik's alone.
  await expect(malik.getByTestId('team-tile')).toHaveCount(2);
  await nothingOf(lea, app.data, acme, lab);
  await nothingOf(ines, inesData, lab, acme);

  // 6. Malik leaves Acme: out of it at Léa's, still in Lab, and Inès's team did not move.
  const his2 = await openTeam(malik, { name: 'Acme', tab: 'Membres' });
  const leave = his2.getByTestId('team-leave');
  await leave.getByRole('button', { name: 'Quitter Acme' }).click();
  await leave.getByRole('alertdialog').getByRole('button', { name: 'Quitter Acme' }).click();
  await expect(his2.getByTestId('team-ended')).toContainText('Tu as quitté « Acme »', { timeout: 30_000 });
  await shot(malik, 'trois-clients-quitter', his2);
  await malik.keyboard.press('Escape');
  await expect.poll(async () => (await named(lea, 'Acme'))?.members, { timeout: 60_000 }).toBe(1);
  expect((await named(ines, 'Lab'))?.members).toBe(2);
  const account = JSON.stringify(await ipc(malik, 'team_server_account', { server: server.host }));
  expect(account).toContain(lab.id);
  expect(account).not.toContain(acme.id);

  // The keychain keeps nothing of the test.
  for (const p of [lea, malik, ines]) {
    for (const t of await teamsOf(p)) await ipc(p, 'team_forget', { team: t.id });
    await ipc(p, 'team_forget_server', { server: server.host });
  }
});
