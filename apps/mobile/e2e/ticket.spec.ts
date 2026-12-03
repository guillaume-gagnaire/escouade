// « Nouveau ticket » on the phone (MO-11, docs/MOBILE.md § 3.12), at 360 × 780 and 430 × 932, against an
// `escouade-server` of the test's: the « + », the project and its column, the system's dictation live (simulated: the
// plugin's web side, the test speaking by `__ESCOUADE_SAY__`), the title and the criteria drawn from it and corrected;
// « Créer dans À faire » (the ticket on the server, in « À faire »), then « Créer et lancer » under the system's lock
// (a lock cancelled creates nothing; passed, the ticket is created and its agent starts). Dark, then light.

import fs from 'node:fs';
import path from 'node:path';
import { expect, test as base, type Page, type TestInfo } from '@playwright/test';
import { makeRepo } from '../scripts/local-space.mjs';
import { ROOT, startSpace, type TestSpace } from './harness';

const sizeOf = (info: TestInfo) => (info.project.name.endsWith('360') ? '360' : '430');

const test = base.extend<{ space: TestSpace }>({
  space: async ({}, use, info) => {
    const space = await startSpace();
    await use(space);
    if (info.status !== info.expectedStatus) fs.writeFileSync(info.outputPath('escouade-server.log'), space.server.log());
    await space.stop();
  },
});

interface Line {
  id: string;
  key: string;
  title: string;
  column: string;
  criteria: boolean[];
}

/** With ESCOUADE_MOBILE_SHOTS=1, the screen in design/mobile-2-3/app/ (`<name>[-clair]-<size>.png`). */
async function shot(page: Page, info: TestInfo, name: string) {
  if (!process.env.ESCOUADE_MOBILE_SHOTS) return;
  const theme = await page.evaluate(() => document.documentElement.dataset.theme);
  const dir = path.join(ROOT, 'design', 'mobile-2-3', 'app');
  fs.mkdirSync(dir, { recursive: true });
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({
    path: path.join(dir, `${name}${theme === 'light' ? '-clair' : ''}-${sizeOf(info)}.png`),
    animations: 'disabled',
  });
}

/** A project of the server without tickets, its autopilot off (a ticket created waits in « À faire »). */
async function project(space: TestSpace) {
  const p = await space.call<{ id: string; board: Record<string, unknown> }>('create_project', {
    path: makeRepo(space.root, 'facturation'),
    name: 'facturation',
    color: 'oklch(0.72 0.12 250)',
    worktreePerAgent: true,
    firstAgent: null,
    restore: false,
  });
  await space.call('board_set', { projectId: p.id, settings: { ...p.board, autopilot: false } });
  const tickets = async () => (await space.call<{ tickets: Line[] }>('board_glance', { projectId: p.id })).tickets;
  return { id: p.id, tickets };
}

/** The phone opened on « À toi », its space the test's, with a dictation; « Nouveau ticket » open on `project` (any: null). */
async function open(page: Page, space: TestSpace, scheme: 'dark' | 'light', project: string | null = 'facturation') {
  await page.emulateMedia({ colorScheme: scheme });
  await page.addInitScript(
    (given) => {
      const w = window as unknown as { __ESCOUADE_SPACES__: unknown; __ESCOUADE_MIC__: boolean };
      w.__ESCOUADE_SPACES__ = given;
      w.__ESCOUADE_MIC__ = true;
    },
    [{ id: 'travail', name: 'Travail', url: space.url, token: space.token }],
  );
  await page.goto('/');
  await page.getByRole('button', { name: 'Créer', exact: true }).click();
  await page
    .getByRole('dialog', { name: 'Créer' })
    .getByRole('button', { name: /Nouveau ticket/ })
    .click();
  const screen = page.getByRole('dialog', { name: 'Nouveau ticket' });
  if (!project) {
    await expect(screen.getByRole('button', { name: /, sur Travail, dans À faire : changer de projet$/ })).toBeVisible();
    return screen;
  }
  await expect(screen.getByRole('button', { name: `${project}, sur Travail, dans À faire : changer de projet` })).toBeVisible();
  await expect(screen).toContainText(`Travail · ${project} · À faire`);
  return screen;
}

const say = (page: Page, text: string, final = false) =>
  page.evaluate(([t, f]) => (window as unknown as { __ESCOUADE_SAY__: (t: string, f: boolean) => void }).__ESCOUADE_SAY__(t, f), [
    text,
    final,
  ] as [string, boolean]);

const unlocks = (page: Page) => page.evaluate(() => (window as unknown as { __ESCOUADE_UNLOCKS__?: string[] }).__ESCOUADE_UNLOCKS__ ?? []);

test('a ticket dictated, read over and corrected, created in « À faire »', async ({ page, space }, info) => {
  const p = await project(space);
  const screen = await open(page, space, 'dark');
  // Nothing said, nothing to create.
  await expect(screen.getByRole('button', { name: 'Créer dans À faire' })).toBeDisabled();

  // The dictation, live: the phrase under way paler, the title and the criteria following it.
  await screen.getByRole('button', { name: 'Dicter' }).click();
  await expect(screen.getByRole('button', { name: 'Arrêter la dictée' })).toBeVisible();
  await say(page, 'Reste dû sur le PDF après un avoir partiel.', true);
  await say(page, 'Quand une facture payée reçoit un avoir partiel, le reste dû doit apparaître sur le PDF.', true);
  await say(page, 'Critère : le PDF de FAC-38 montre le reste dû et la date de l’avoir.', true);
  await say(page, 'Critère : les tests e2e couvrent');
  const title = screen.getByRole('textbox', { name: 'Le titre' });
  await expect(title).toHaveValue('Reste dû sur le PDF après un avoir partiel');
  await expect(screen.getByRole('textbox', { name: 'Critère 2' })).toHaveValue('Les tests e2e couvrent');
  await expect(screen.locator('.tail')).toHaveText('Critère : les tests e2e couvrent…');
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(page.viewportSize()!.width);
  await shot(page, info, 'ticket-dicte');
  await say(page, 'Critère : les tests e2e couvrent un avoir partiel sur une facture payée', true);
  await screen.getByRole('button', { name: 'Arrêter la dictée' }).click();

  // Read over and corrected: what was said in its field, the title and a criterion by hand, one more added.
  await expect(screen.getByRole('textbox', { name: 'Ce que tu dis' })).toHaveValue(/^Reste dû sur le PDF/);
  await title.fill('Reste dû sur le PDF après un avoir partiel');
  await screen.getByRole('textbox', { name: 'Critère 1' }).fill('Le PDF de FAC-38 montre le reste dû et la date de l’avoir');
  await screen.getByRole('button', { name: 'Ajouter un critère' }).click();
  await expect(screen.getByRole('textbox', { name: 'Critère 3' })).toBeFocused();
  await page.keyboard.type('Le reste dû est arrondi au centime');
  await shot(page, info, 'ticket-relu');

  // Created in « À faire »: the Kanban shows it there, and the server has it with its three criteria.
  await screen.getByRole('button', { name: 'Créer dans À faire' }).click();
  await expect(screen).toBeHidden();
  await expect(page.getByRole('radiogroup', { name: 'Les colonnes' }).getByRole('radio', { name: 'À faire, 1 ticket' })).toHaveAttribute(
    'aria-checked',
    'true',
  );
  await expect(page.getByRole('button', { name: /Reste dû sur le PDF après un avoir partiel/ })).toBeVisible();
  const [made] = await p.tickets();
  expect(made).toMatchObject({ title: 'Reste dû sur le PDF après un avoir partiel', column: 'todo' });
  expect(made.criteria).toHaveLength(3);
  // No lock for a ticket that only waits.
  expect(await unlocks(page)).toEqual([]);
  await shot(page, info, 'ticket-cree');
});

test('« Créer et lancer » under the lock: cancelled, nothing is created; passed, its agent starts', async ({ page, space }, info) => {
  const p = await project(space);
  const screen = await open(page, space, 'light');
  await screen.getByRole('button', { name: 'Dicter' }).click();
  await say(page, 'Relances automatiques à J+15 critère un mail part quinze jours après l’échéance', true);
  await say(page, 'critère le client peut se désinscrire');
  await shot(page, info, 'ticket-dicte');
  await screen.getByRole('button', { name: 'Arrêter la dictée' }).click();
  await expect(screen.getByRole('textbox', { name: 'Le titre' })).toHaveValue('Relances automatiques à J+15');
  await expect(screen.getByRole('textbox', { name: 'Critère 2' })).toHaveValue('Le client peut se désinscrire');
  await shot(page, info, 'ticket-relu');

  // The lock cancelled: nothing created, the form as it was.
  await page.evaluate(() => ((window as unknown as { __ESCOUADE_LOCK__: string }).__ESCOUADE_LOCK__ = 'cancel'));
  await screen.getByRole('button', { name: 'Créer et lancer' }).click();
  await expect.poll(() => unlocks(page)).toEqual(['Créer et lancer « Relances automatiques à J+15 » ? · Escouade · Travail']);
  await page.waitForTimeout(1000);
  expect(await p.tickets()).toEqual([]);
  await expect(screen.getByRole('textbox', { name: 'Le titre' })).toHaveValue('Relances automatiques à J+15');

  // Passed: created, then started; the Kanban shows « En cours ».
  await page.evaluate(() => ((window as unknown as { __ESCOUADE_LOCK__: string }).__ESCOUADE_LOCK__ = 'ok'));
  await screen.getByRole('button', { name: 'Créer et lancer' }).click();
  await expect(screen).toBeHidden();
  await expect.poll(async () => (await p.tickets()).length).toBe(1);
  await expect.poll(async () => (await p.tickets())[0].column, { timeout: 60_000 }).not.toBe('todo');
  expect((await unlocks(page)).length).toBe(2);
  await expect(page.getByRole('radiogroup', { name: 'Les colonnes' })).toBeVisible();
});

test('the system’s back closes the screen without creating, and the project is chosen in it', async ({ page, space }) => {
  const p = await project(space);
  // A second project, to choose.
  const other = await space.call<{ id: string }>('create_project', {
    path: makeRepo(space.root, 'relances'),
    name: 'relances',
    color: 'oklch(0.72 0.12 48)',
    worktreePerAgent: true,
    firstAgent: null,
    restore: false,
  });
  const screen = await open(page, space, 'dark', null);
  // Each project in turn, chosen in the list.
  for (const name of ['relances', 'facturation']) {
    await screen.getByRole('button', { name: /changer de projet/ }).click();
    await screen.getByRole('button', { name, exact: true }).click();
    await expect(screen.getByRole('button', { name: `${name}, sur Travail, dans À faire : changer de projet` })).toBeVisible();
  }
  await screen.getByRole('textbox', { name: 'Ce que tu dis' }).fill('Un ticket du clavier');
  await page.goBack();
  await expect(screen).toBeHidden();
  expect(await p.tickets()).toEqual([]);
  expect((await space.call<{ tickets: Line[] }>('board_glance', { projectId: other.id })).tickets).toEqual([]);
});
