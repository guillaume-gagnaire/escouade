// What the « + » makes from the phone (MO-10, docs/MOBILE.md § 3.12), at 360 × 780 and 430 × 932, against an
// `escouade-server` of the test's: « Nouveau projet » on a server (« Ce poste » greyed, and why), a repository cloned by
// the server (an https address that git takes from a repository of the test's), followed to « prêt », then opened in the
// Kanban; a clone the server has no access to, and what to do; a folder of the server made a project; « Nouvel agent »
// with its first message and a file joined, « Comment » folded, never Bypass, launched under the lock, and answered by the
// fake `claude`. In the dark theme, then in the light one.

import fs from 'node:fs';
import path from 'node:path';
import { expect, test as base, type Page, type TestInfo } from '@playwright/test';
import { CLONE_URL, NO_ACCESS_URL, makeRepo } from '../scripts/local-space.mjs';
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

/** The page on the phone's spaces: the server « Travail » (the test's), and « Ce poste » (greyed whatever its state: an address of none). */
async function open(page: Page, space: TestSpace, here = true) {
  await page.addInitScript(
    (given) => ((window as unknown as { __ESCOUADE_SPACES__: unknown }).__ESCOUADE_SPACES__ = given),
    [
      ...(here ? [{ id: 'here', name: 'Ce poste', here: true, url: 'ws://127.0.0.1:9/remote', token: 'x' }] : []),
      { id: 'travail', name: 'Travail', url: space.url, token: space.token },
    ],
  );
  await page.goto('/');
}

const unlocks = (page: Page) => page.evaluate(() => (window as unknown as { __ESCOUADE_UNLOCKS__?: string[] }).__ESCOUADE_UNLOCKS__ ?? []);

const noSideScroll = async (page: Page) => {
  // Nothing of a creation's screen goes past its column (what does is named).
  const past = await page.evaluate(() =>
    [...document.querySelectorAll('.screen .body')].flatMap((b) => {
      const right = b.getBoundingClientRect().right + 0.5;
      return [...b.querySelectorAll('*')]
        .filter((e) => e.getBoundingClientRect().right > right && e.getBoundingClientRect().width > 0)
        .map((e) => `${e.tagName.toLowerCase()}.${e.className} ${Math.round(e.getBoundingClientRect().right - right)}px`);
    }),
  );
  expect(past).toEqual([]);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(page.viewportSize()!.width);
};

test('« Nouveau projet »: a repository cloned by the server, followed to ready, opened; « Ce poste » greyed', async ({
  page,
  space,
}, info) => {
  test.setTimeout(150_000);
  await page.emulateMedia({ colorScheme: 'dark' });
  await open(page, space);

  // The « + » and its menu.
  await page.getByRole('button', { name: 'Créer' }).click();
  const menu = page.getByRole('dialog', { name: 'Créer' });
  await expect(menu.getByRole('button', { name: /Nouvel agent/ })).toBeVisible();
  await expect(menu.getByRole('button', { name: /Nouveau ticket/ })).toBeVisible();
  await shot(page, info, 'creer');
  await menu.getByRole('button', { name: /Nouveau projet/ }).click();

  const screen = page.getByRole('dialog', { name: 'Nouveau projet' });
  await expect(screen).toBeVisible();
  const spaces = screen.getByRole('radiogroup', { name: 'Sur quel espace' });
  // « Ce poste » greyed, and why; the server chosen.
  await expect(spaces.getByRole('radio', { name: /Ce poste/ })).toHaveAttribute('aria-disabled', 'true');
  await expect(screen).toContainText('Un projet de ce poste se crée au poste : ses dossiers sont les siens.');
  await expect(spaces.getByRole('radio', { name: /Travail/ })).toHaveAttribute('aria-checked', 'true');

  // The address; the folder named as git names it, under the server's `projets`.
  await screen.getByRole('textbox', { name: 'L’adresse du dépôt' }).fill(CLONE_URL);
  await expect(screen.getByRole('textbox', { name: 'Dans' })).toHaveValue('portail-v2');
  await expect(screen).toContainText(/srv[\\/]projets\//);
  await expect(screen).toContainText('Cloné sur Travail, avec ses clés Git à lui ; rien ne passe par ce téléphone.');
  await noSideScroll(page);
  await shot(page, info, 'creer-projet');
  await screen.getByRole('button', { name: 'Cloner' }).click();

  // Followed to « prêt »: the share at 100, the project made on the server.
  await expect(screen.getByText('portail-v2 est prêt sur Travail')).toBeVisible({ timeout: 60_000 });
  await expect(screen.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '100');
  const jobs = await space.call<{ state: string; received?: number; projectId?: string; path: string }[]>('clone_jobs');
  expect(jobs[0]).toMatchObject({ state: 'ready' });
  expect(jobs[0].received ?? 0).toBeGreaterThan(0);
  expect(fs.existsSync(path.join(jobs[0].path, 'src', 'm0.ts'))).toBe(true);
  await shot(page, info, 'creer-projet-pret');

  // « Ouvrir le projet »: its Kanban.
  await page.emulateMedia({ colorScheme: 'light' });
  await screen.getByRole('button', { name: 'Ouvrir le projet' }).click();
  await expect(screen).toBeHidden();
  await expect(page.getByRole('heading', { name: 'Kanban' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'portail-v2, sur Travail : changer de projet' })).toBeVisible({ timeout: 30_000 });
});

test('a clone the server has no access to says what to do; a folder of the server is made a project', async ({ page, space }, info) => {
  test.setTimeout(150_000);
  await page.emulateMedia({ colorScheme: 'light' });
  // A repository already in the server's `projets`, and one that is a project already.
  const projets = path.join(space.root, 'srv', 'projets');
  makeRepo(projets, 'relances');
  const facturation = makeRepo(projets, 'facturation');
  await space.call('create_project', {
    path: facturation,
    name: 'facturation',
    color: 'oklch(0.72 0.12 250)',
    worktreePerAgent: false,
    firstAgent: null,
    restore: false,
  });
  await open(page, space);
  await page.getByRole('button', { name: 'Créer' }).click();
  await page
    .getByRole('dialog', { name: 'Créer' })
    .getByRole('button', { name: /Nouveau projet/ })
    .click();
  const screen = page.getByRole('dialog', { name: 'Nouveau projet' });

  await screen.getByRole('textbox', { name: 'L’adresse du dépôt' }).fill(NO_ACCESS_URL);
  await screen.getByRole('button', { name: 'Cloner' }).click();
  await expect(screen.getByRole('alert')).toHaveText(
    'Travail n’a pas accès à ce dépôt : ajoute sa clé SSH au dépôt, ou une adresse https publique.',
    { timeout: 60_000 },
  );
  await expect(screen.getByRole('button', { name: 'Réessayer' })).toBeVisible();
  await shot(page, info, 'creer-projet-echec');
  await screen.getByRole('button', { name: 'Réessayer' }).click();

  // « Un dossier du serveur »: its folders, the project already greyed; one chosen.
  await screen.getByRole('radio', { name: 'Un dossier du serveur' }).click();
  const already = screen.getByRole('button', { name: /facturation/ });
  await expect(already).toHaveAttribute('aria-disabled', 'true');
  await expect(already).toContainText('déjà un projet');
  await screen.getByRole('button', { name: /relances/ }).click();
  await expect(screen).toContainText(/projets[\\/]relances/);
  await noSideScroll(page);
  await shot(page, info, 'creer-projet-dossier');
  await screen.getByRole('button', { name: 'Créer le projet ici' }).click();
  await expect(screen).toBeHidden();
  await expect(page.getByRole('button', { name: 'relances, sur Travail : changer de projet' })).toBeVisible({ timeout: 30_000 });
});

test('« Nouvel agent »: its first message and a file, « Comment » folded, never Bypass, launched under the lock and answered', async ({
  page,
  space,
}, info) => {
  test.setTimeout(150_000);
  const repo = makeRepo(space.root, 'facturation');
  await space.call('create_project', {
    path: repo,
    name: 'facturation',
    color: 'oklch(0.72 0.12 250)',
    worktreePerAgent: false,
    firstAgent: null,
    restore: false,
  });
  await page.emulateMedia({ colorScheme: 'dark' });
  await open(page, space, false);
  await page.getByRole('button', { name: 'Créer' }).click();
  await page
    .getByRole('dialog', { name: 'Créer' })
    .getByRole('button', { name: /Nouvel agent/ })
    .click();
  const screen = page.getByRole('dialog', { name: 'Nouvel agent' });
  await expect(screen.getByRole('button', { name: /Projet facturation/ })).toBeVisible({ timeout: 30_000 });
  await expect(screen).toContainText('Travail · facturation');

  // « Comment » folded on the project's habits; unfolded, its permissions never offer Bypass.
  const how = screen.getByRole('button', { name: /^Comment/ });
  await expect(how).toHaveAttribute('aria-expanded', 'false');
  await expect(how).toContainText('Claude Code');
  await how.click();
  const modes = screen.getByRole('combobox', { name: /Permissions/ });
  const offered = await modes.locator('option').allTextContents();
  expect(offered.length).toBeGreaterThan(0);
  expect(offered).not.toContain('Bypass');
  await expect(screen.getByRole('switch', { name: /Dans son worktree/ })).toBeVisible();

  // The first message, typed; a file joined.
  await screen.getByRole('textbox', { name: 'Son premier message' }).fill('Ajoute l’export des avoirs au format FEC, permission');
  await screen.locator('input[type=file]').setInputFiles({ name: 'notes.md', mimeType: 'text/markdown', buffer: Buffer.from('# FEC\n') });
  await expect(screen.getByRole('button', { name: 'Retirer notes.md' })).toBeVisible();
  await expect(screen).toContainText('52 / 8000');
  await noSideScroll(page);
  await shot(page, info, 'creer-agent');

  await page.emulateMedia({ colorScheme: 'light' });
  await shot(page, info, 'creer-agent');
  await screen.getByRole('button', { name: 'Lancer l’agent' }).click();
  await expect.poll(() => unlocks(page)).toEqual(['Lancer un agent dans facturation · Escouade · Travail']);
  await expect(screen).toBeHidden();
  await expect(page.getByRole('heading', { name: 'Agents' })).toBeVisible();
  // Its conversation opened at once (ESC-7), its first message in it.
  const talk = page.getByTestId('conversation');
  await expect(talk).toContainText('Ajoute l’export des avoirs au format FEC, permission', { timeout: 30_000 });

  // On the server: an agent of facturation, never in Bypass, which got its message and the file, and answered.
  const stdin = path.join(space.root, 'fake-claude.stdin.jsonl');
  await expect
    .poll(() => (fs.existsSync(stdin) ? fs.readFileSync(stdin, 'utf8') : ''), { timeout: 60_000 })
    .toContain('Ajoute l’export des avoirs au format FEC, permission');
  expect(fs.readFileSync(stdin, 'utf8')).toContain('# FEC');
  // It answered: it stopped on a permission, which comes back to the phone as the others'.
  type Glance = { agents: { id: string; status: string; request?: { kind?: string } }[] };
  await expect
    .poll(async () => (await space.call<Glance>('space_glance', {})).agents.map((a) => a.status), { timeout: 60_000 })
    .toEqual(['waiting']);
  const [agent] = (await space.call<Glance>('space_glance', {})).agents;
  const items = await space.call<{ kind: string; text?: string }[]>('get_conversation', { id: agent.id });
  expect(items.find((i) => i.kind === 'user')?.text).toBe('Ajoute l’export des avoirs au format FEC, permission');
  // Still open once it stopped.
  await expect(talk).toBeVisible();
  await expect(page.locator('#panel')).toContainText('facturation', { timeout: 15_000 });
  await shot(page, info, 'creer-agent-lance');
});
