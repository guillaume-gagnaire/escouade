// The style of the phone (ESC-838, direction B « Qui attend passe devant » of design/mobile-style-2-3/), at a Pixel's
// width (412 × 915) and with the keyboard alone, against an `escouade-server` of the test's, in both themes: « À toi »
// (the counts under the title, the lines on the sheet, what waits on amber, a line unfolded and folded), « Agents » (its
// three groups), an agent's conversation (its state beside its name, the project's light, Échap and the system's back,
// the focus that comes back), the Kanban (the project's tile, the board of its columns, a ticket unfolded). Targets of a
// finger, the focus that shows, and the text's contrast (WCAG AA, 4.5:1). ESCOUADE_MOBILE_SHOTS=1 writes the captures
// in design/mobile-style-2-3/construit/. Then (ESC-841) « Réglages », a space's screen and the screens of the « + »
// (« Nouveau projet », « Nouvel agent », « Nouveau ticket »): their header on the frame, their groups in small capitals,
// their rows, one filled gesture each, Échap and the system's back.

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { expect, test as base, type Page } from '@playwright/test';
import { agentTold, demo, projectOf, ROOT, startSpace, stoppedAgent, type TestSpace } from './harness';
import { focused, lowContrast, open, tab, tabTo, travail } from './page';
import { kanbanProject } from '../scripts/local-space.mjs';

const test = base.extend<{ space: TestSpace }>({
  space: async ({}, use) => {
    const space = await startSpace();
    await use(space);
    await space.stop();
  },
});

// A Pixel: its width, whatever the project's.
test.use({ viewport: { width: 412, height: 915 }, screen: { width: 412, height: 915 } });

/** The colour of the kanban's and the demo's projects (scripts/local-space.mjs). */
const PROJECT = 'oklch(0.72 0.12 250)';

async function shot(page: Page, name: string) {
  if (!process.env.ESCOUADE_MOBILE_SHOTS) return;
  const theme = await page.evaluate(() => document.documentElement.dataset.theme);
  const dir = path.join(ROOT, 'design', 'mobile-style-2-3', 'construit');
  fs.mkdirSync(dir, { recursive: true });
  await page.evaluate(() => document.fonts.ready);
  // This computer's name and the test's folders shown as fictional ones.
  await page.evaluate(() => {
    for (const e of document.querySelectorAll('.host')) {
      const mono = e.querySelector('.mono');
      if (mono) mono.textContent = 'escouade.acme.internal';
      else e.textContent = 'escouade.acme.internal';
    }
    for (const e of document.querySelectorAll('.parent bdi')) e.textContent = '/srv/projets/';
    for (const e of document.querySelectorAll('.here-folder .path bdi')) e.textContent = '/srv/projets';
  });
  await page.screenshot({ path: path.join(dir, `${name}${theme === 'light' ? '-clair' : ''}.png`), animations: 'disabled' });
}

/** The focus shows: an outline on what has it. */
const ringed = (page: Page) =>
  page.evaluate(() => {
    const e = document.activeElement as HTMLElement | null;
    return !!e && getComputedStyle(e).outlineStyle !== 'none' && parseFloat(getComputedStyle(e).outlineWidth) >= 2;
  });

const tint = (page: Page) => page.evaluate(() => document.documentElement.style.getPropertyValue('--p'));

/** Each element of `sel` at least `target` high. */
async function tall(page: Page, sel: string, target: number) {
  const short: string[] = [];
  for (const e of await page.locator(sel).all()) {
    if (!(await e.isVisible())) continue;
    const h = (await e.boundingBox())!.height;
    if (h < target) short.push(`${(await e.textContent())?.trim().slice(0, 30)}: ${h}`);
  }
  expect(short).toEqual([]);
}

test('direction B with the keyboard alone, at a phone’s width: « À toi », « Agents », a conversation, the Kanban', async ({
  page,
  space,
}, info) => {
  test.setTimeout(300_000);
  const target = info.project.name.startsWith('android') ? 48 : 44;
  // A project whose tickets wait « À tester », then what stops a demo's agents.
  await kanbanProject(space.call, space.root, 'compta');
  await demo(space);

  for (const theme of ['dark', 'light'] as const) {
    await open(page, travail(space), theme);
    await expect(page.getByRole('heading', { name: /Tes agents se sont arrêtés\s*4/ })).toBeVisible({ timeout: 45_000 });

    // « À toi »: the counts under the title, Escouade's light.
    await expect(page.getByTestId('tally')).toContainText(/\d+ en attente/);
    expect(await tint(page)).not.toBe(PROJECT);

    // A line reached by Tab, unfolded by Entrée, its answer there; folded again.
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await tabTo(page, (f) => f.role === 'button' && f.text.includes('rm -rf build'));
    expect(await ringed(page)).toBe(true);
    const perm = page.getByTestId('line').filter({ hasText: 'rm -rf build' });
    await page.keyboard.press('Enter');
    await expect(perm.getByTestId('line-head')).toHaveAttribute('aria-expanded', 'true');
    await expect(perm.getByRole('button', { name: 'Autoriser' })).toBeVisible();
    await tall(page, '[data-testid="line-head"], .shell [role="tab"], .shell [role="radio"]', target);
    expect(await lowContrast(page, '.shell')).toEqual([]);
    await shot(page, 'a-toi');
    await perm.getByTestId('line-head').focus();
    await page.keyboard.press('Enter');
    await expect(perm.getByTestId('line-head')).toHaveAttribute('aria-expanded', 'false');
    await shot(page, 'a-toi-replie');

    // « Agents » by the tab bar's arrows: its three groups, those that wait first.
    await tabTo(page, (f) => f.role === 'tab');
    await expect(tab(page, /^À toi/)).toBeFocused();
    await page.keyboard.press('ArrowRight');
    await expect(tab(page, 'Agents')).toHaveAttribute('aria-selected', 'true');
    await expect(page.getByRole('heading', { level: 1, name: 'Agents' })).toBeVisible();
    await expect(page.getByRole('heading', { level: 2 }).first()).toHaveText(/^Attendent/);
    await tall(page, '.row', target);
    expect(await lowContrast(page, '.shell')).toEqual([]);
    await shot(page, 'agents');

    // An agent that waits, opened by Entrée: its conversation takes the focus and its project's light.
    const name = (await page.locator('section[data-group="waiting"] .hit').first().getAttribute('aria-label'))!;
    await tabTo(page, (f) => f.role === 'button' && f.text === name, 'Shift+Tab');
    expect(await ringed(page)).toBe(true);
    await page.keyboard.press('Enter');
    const talk = page.getByRole('dialog', { name });
    await expect(talk).toBeVisible();
    await expect(talk).toBeFocused();
    await expect(talk.getByTestId('screen-mark')).toHaveText('attend ta réponse');
    await expect(talk.getByTestId('conversation')).not.toContainText('Lecture de la conversation');
    expect(await tint(page)).toBe(PROJECT);
    const send = talk.getByRole('button', { name: 'Envoyer' });
    await expect(send).toHaveText('Envoyer');
    await tall(page, '[role="dialog"] footer button, [role="dialog"] textarea, [role="dialog"] header button', target);
    expect(await lowContrast(page, '[role="dialog"]')).toEqual([]);
    await shot(page, 'conversation');

    // Échap: back to « Agents », the focus on its row, Escouade's light again; the system's back closes it too.
    await page.keyboard.press('Escape');
    await expect(talk).toBeHidden();
    expect((await focused(page)).text).toBe(name);
    expect(await tint(page)).not.toBe(PROJECT);
    await page.keyboard.press('Enter');
    await expect(talk).toBeVisible();
    await page.goBack();
    await expect(talk).toBeHidden();
    await expect(tab(page, 'Agents')).toHaveAttribute('aria-selected', 'true');

    // The Kanban: its project's tile and light, its columns as a board, « À tester » first; a ticket unfolded.
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await tabTo(page, (f) => f.role === 'tab');
    await page.keyboard.press('ArrowRight');
    await expect(tab(page, 'Kanban')).toHaveAttribute('aria-selected', 'true');
    const picker = page.getByRole('button', { name: /, sur Travail : changer de projet$/ });
    await expect(picker).toBeVisible({ timeout: 30_000 });
    if (!(await picker.getAttribute('aria-label'))!.startsWith('compta')) {
      await picker.click();
      await page
        .getByRole('dialog')
        .getByRole('button', { name: /^compta/ })
        .click();
    }
    const segments = page.getByRole('radiogroup', { name: 'Les colonnes' });
    await expect(segments.getByRole('radio', { name: 'À tester, 2 tickets' })).toHaveAttribute('aria-checked', 'true', { timeout: 30_000 });
    expect(await tint(page)).toBe(PROJECT);
    await tabTo(page, (f) => f.role === 'radio');
    expect(await ringed(page)).toBe(true);
    await tabTo(page, (f) => f.role === 'button' && f.text.includes('Avoirs partiels'));
    expect(await ringed(page)).toBe(true);
    await page.keyboard.press('Enter');
    await expect(page.getByRole('group', { name: /^Les gestes de / })).toBeVisible();
    await tall(page, '.shell [role="radio"], .shell button.main, .shell .acts button', target);
    expect(await lowContrast(page, '.shell')).toEqual([]);
    await shot(page, 'kanban');
    await page.keyboard.press('Enter');

    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(412);
  }
});

test.describe('in English', () => {
  test.use({ locale: 'en-US' });

  test('the counts, the groups and the conversation’s state speak the system’s language', async ({ page, space }) => {
    await stoppedAgent(space);
    await open(page, travail(space));
    await expect(page.getByTestId('tally')).toContainText('1 waiting', { timeout: 45_000 });
    await tab(page, 'Agents').click();
    await expect(page.getByRole('heading', { level: 2 }).first()).toHaveText(/^Waiting/);
    await page.locator('section[data-group="waiting"] .hit').first().click();
    await expect(page.getByTestId('screen-mark')).toHaveText('waits for your answer');
    await expect(page.getByRole('dialog').getByRole('button', { name: 'Send' })).toHaveText('Send');
  });
});

/** The buttons of `scope` filled with the main gesture's colour (`--primary`), that show. */
const filled = (page: Page, scope: string) =>
  page.evaluate((sel) => {
    const root = document.querySelector(sel)!;
    const probe = document.createElement('i');
    probe.style.background = 'var(--primary)';
    root.append(probe);
    const primary = getComputedStyle(probe).backgroundColor;
    probe.remove();
    return [...root.querySelectorAll('button')]
      .filter((b) => (b as HTMLElement).offsetParent && getComputedStyle(b).backgroundColor === primary)
      .map((b) => b.textContent!.trim());
  }, scope);

test('direction B with the keyboard alone: « Réglages », a space’s screen, the screens of the « + »', async ({ page, space }, info) => {
  test.setTimeout(300_000);
  const target = info.project.name.startsWith('android') ? 48 : 44;
  // A project for « Nouvel agent » and « Nouveau ticket ».
  await kanbanProject(space.call, space.root, 'compta');
  // The page as a phone's: its car mode (the native side stood for by an object, as car.spec.ts), « Travail » kept on it
  // (« Retirer cet espace »).
  await page.addInitScript(() => {
    (window as unknown as { __ESCOUADE_CAR__: unknown }).__ESCOUADE_CAR__ = { on: {}, calls: [] };
    localStorage.setItem('escouade.spaces', JSON.stringify([{ id: 'travail', name: 'Travail', kind: 'direct' }]));
  });

  for (const theme of ['dark', 'light'] as const) {
    await open(page, travail(space), theme);
    await expect(page.getByRole('radio', { name: /^Travail/ })).toBeVisible({ timeout: 45_000 });

    // « Réglages », by the tab bar's arrows: its groups in small capitals, each space a row with the dot of its state.
    await tabTo(page, (f) => f.role === 'tab');
    await page.keyboard.press('ArrowLeft');
    const settings = tab(page, /^Réglages/);
    await expect(settings).toHaveAttribute('aria-selected', 'true');
    const list = page.getByRole('list', { name: 'Espaces' });
    const row = list.getByRole('button', { name: /^Travail/ });
    await expect(row).toContainText('Connecté');
    await expect(row.locator('.m-dot.run')).toBeVisible();
    await expect(page.getByRole('heading', { level: 2, name: 'Espaces' })).toHaveCSS('text-transform', 'uppercase');
    await tall(page, '.shell .page button', target);
    expect(await lowContrast(page, '.shell')).toEqual([]);
    await shot(page, 'reglages');

    // A space's screen, by Entrée: its state on the frame, its rows; Échap, and the focus back on its row.
    await tabTo(page, (f) => f.space === 'travail', 'Shift+Tab');
    expect(await ringed(page)).toBe(true);
    await page.keyboard.press('Enter');
    const screen = page.getByRole('dialog', { name: 'Travail' });
    await expect(screen).toBeFocused();
    await expect(screen.locator('header')).toContainText('Connecté');
    await expect(screen.getByRole('switch', { name: 'Mode voiture' })).toBeVisible();
    await expect(screen.getByRole('button', { name: /^Retirer cet espace/ })).toBeVisible();
    await expect(screen.getByRole('heading', { level: 3 }).first()).toHaveCSS('text-transform', 'uppercase');
    await page.keyboard.press('Tab');
    expect(await ringed(page)).toBe(true);
    await tall(page, '[role="dialog"] button', target);
    expect(await lowContrast(page, '[role="dialog"]')).toEqual([]);
    expect(await filled(page, '[role="dialog"]')).toEqual([]);
    await shot(page, 'espace');
    await page.keyboard.press('Escape');
    await expect(screen).toBeHidden();
    await expect(row).toBeFocused();
    // The system's back closes it too.
    await page.keyboard.press('Enter');
    await expect(screen).toBeVisible();
    await page.goBack();
    await expect(screen).toBeHidden();
    await expect(settings).toHaveAttribute('aria-selected', 'true');

    // The screens of the « + », from « Agents ».
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await tabTo(page, (f) => f.role === 'tab');
    await page.keyboard.press('ArrowLeft');
    await page.keyboard.press('ArrowLeft');
    await expect(tab(page, 'Agents')).toHaveAttribute('aria-selected', 'true');
    const plus = page.getByRole('button', { name: 'Créer', exact: true });
    const create = async (name: RegExp, title: string) => {
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
      await tabTo(page, (f) => f.role === 'button' && f.text === 'Créer');
      await page.keyboard.press('Enter');
      const menu = page.getByRole('dialog', { name: 'Créer' });
      await expect(menu).toBeFocused();
      await tabTo(page, (f) => f.role === 'button' && name.test(f.text));
      await page.keyboard.press('Enter');
      const made = page.getByRole('dialog', { name: title });
      await expect(made).toBeFocused();
      return made;
    };
    /** The header on the frame, the gesture « Annuler » reached and ringed, the targets, the contrast, one filled. */
    const checked = async (made: ReturnType<Page['getByRole']>, cancel: string, main: string) => {
      await expect(made.getByRole('heading', { level: 2 })).toHaveCSS('font-size', '18px');
      await page.keyboard.press('Tab');
      await expect(made.getByRole('button', { name: cancel })).toBeFocused();
      expect(await ringed(page)).toBe(true);
      await tall(page, '[role="dialog"] button:not(.x)', target);
      expect(await lowContrast(page, '[role="dialog"]')).toEqual([]);
      expect(await filled(page, '[role="dialog"]')).toEqual([main]);
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(412);
    };

    // « Nouveau projet »: the spaces as rows, the ways as underlined tabs, the address in its well.
    let made = await create(/Nouveau projet/, 'Nouveau projet');
    const where = made.getByRole('radiogroup', { name: 'Sur quel espace' });
    await expect(where.getByRole('radio', { name: /Travail/ })).toHaveAttribute('aria-checked', 'true');
    await expect(made).toContainText(/srv[\\/]projets/, { timeout: 30_000 });
    await made.getByRole('textbox', { name: 'L’adresse du dépôt' }).fill('https://github.com/acme/portail-v2.git');
    await made.focus();
    await checked(made, 'Annuler', 'Cloner');
    await shot(page, 'nouveau-projet');
    await page.keyboard.press('Escape');
    await expect(made).toBeHidden();
    await expect(plus).toBeFocused();

    // « Nouvel agent »: its project as a row, « Comment » unfolded in rows; the system's back closes it.
    made = await create(/Nouvel agent/, 'Nouvel agent');
    await expect(made.getByRole('button', { name: /Projet compta/ })).toBeVisible({ timeout: 30_000 });
    await made.getByRole('textbox', { name: 'Son premier message' }).fill('Ajoute l’export des avoirs au format FEC');
    const how = made.getByRole('button', { name: /^Comment/ });
    await expect(how).toContainText('Claude Code', { timeout: 30_000 });
    await how.click();
    await expect(made.getByRole('switch', { name: /Dans son worktree/ })).toBeVisible();
    await made.focus();
    await checked(made, 'Annuler', 'Lancer l’agent');
    await shot(page, 'nouvel-agent');
    await page.goBack();
    await expect(made).toBeHidden();

    // « Nouveau ticket »: its project as a row, what is said, its criteria as rows; one gesture filled of two.
    made = await create(/Nouveau ticket/, 'Nouveau ticket');
    await expect(made.getByRole('button', { name: /^compta, sur Travail, dans À faire/ })).toBeVisible({ timeout: 30_000 });
    await made
      .getByRole('textbox', { name: 'Ce que tu dis' })
      .fill('Reste dû sur le PDF après un avoir partiel. Critère : le PDF montre le reste dû. Critère : les tests e2e couvrent l’avoir');
    await expect(made.getByRole('textbox', { name: 'Critère 2' })).toBeVisible();
    await made.getByRole('textbox', { name: 'Critère 1' }).focus();
    expect(await page.evaluate(() => getComputedStyle(document.activeElement!.closest('li')!).boxShadow)).toContain('inset');
    await made.focus();
    await checked(made, 'Annuler', 'Créer et lancer');
    await shot(page, 'nouveau-ticket');
    await page.keyboard.press('Escape');
    await expect(made).toBeHidden();
    await expect(plus).toBeFocused();
  }
});

// ESC-842: the sheets (the renders, a PDF, a file, a command read whole, the Kanban's projects), the pairing and the
// welcome, a space revoked, a space cut in its band, the review of the turn. Each sheet reached with the keyboard: the
// focus on it, ringed on its first gesture, Échap and the system's back close it and give the focus back.

const line = (page: Page, text: string | RegExp) => page.getByTestId('line').filter({ hasText: text });
async function unfold(page: Page, text: string | RegExp) {
  const head = line(page, text).getByTestId('line-head');
  if ((await head.getAttribute('aria-expanded')) !== 'true') await head.click();
  await expect(head).toHaveAttribute('aria-expanded', 'true');
  return line(page, text);
}

test('direction B with the keyboard alone: the sheets, Échap and the system’s back give the focus back', async ({ page, space }, info) => {
  test.setTimeout(400_000);
  const target = info.project.name.startsWith('android') ? 48 : 44;
  await kanbanProject(space.call, space.root, 'compta');
  const p = await projectOf(space, 'portail-adherents');
  await agentTold(space, p, '[demande] rends les trois directions du tableau de bord');
  await agentTold(space, p, '[demande-oui] publie la 1.4.0');
  await agentTold(space, p, 'Nettoie tout, permission trente');

  /** A sheet open: the focus on it, its first gesture ringed by Tab, its targets, its contrast, its width. */
  const checked = async (sheet: ReturnType<Page['getByRole']>) => {
    await expect(sheet).toBeFocused();
    await page.keyboard.press('Tab');
    expect(await ringed(page)).toBe(true);
    await tall(page, '[role="dialog"] button', target);
    expect(await lowContrast(page, '[role="dialog"]')).toEqual([]);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(412);
  };
  /** Opened from `from` by Entrée; Échap closes it and gives the focus back, then the system's back. */
  const closes = async (from: ReturnType<Page['getByRole']>, sheet: ReturnType<Page['getByRole']>) => {
    await page.keyboard.press('Escape');
    await expect(sheet).toBeHidden();
    await expect(from).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(sheet).toBeVisible();
    await page.goBack();
    await expect(sheet).toBeHidden();
    await expect(from).toBeFocused();
  };

  for (const theme of ['dark', 'light'] as const) {
    await open(page, travail(space), theme);
    await expect(line(page, 'Choisis la direction du tableau de bord')).toBeVisible({ timeout: 45_000 });
    await expect(line(page, 'étape 1 sur 30')).toBeVisible({ timeout: 45_000 });
    await expect(line(page, 'Publier atlas-web 1.4.0')).toBeVisible({ timeout: 45_000 });

    // The renders: the image in a well, the theme's tabs underlined and the arrows under the thumb.
    const ask = await unfold(page, 'Choisis la direction du tableau de bord');
    const compare = ask.getByRole('button', { name: 'Comparer B · Cartes empilées en grand' });
    await compare.focus();
    await page.keyboard.press('Enter');
    const viewer = page.getByRole('dialog', { name: 'Les rendus' });
    await expect(viewer.getByRole('img', { name: 'B · Cartes empilées' }).locator('img')).toHaveAttribute('src', /^data:image\/png/);
    await expect(
      viewer.getByRole('group', { name: 'Le thème' }).getByRole('button', { name: theme === 'dark' ? 'Sombre' : 'Clair' }),
    ).toHaveAttribute('aria-pressed', 'true');
    await checked(viewer);
    await shot(page, 'visionneuse');
    await closes(compare, viewer);

    // A PDF: its pages and its weight in the header, each page under its number.
    const pdfOpen = ask.getByRole('button', { name: /etude\.pdf/ });
    await pdfOpen.focus();
    await page.keyboard.press('Enter');
    const pdf = page.getByRole('dialog', { name: 'Lecture de etude.pdf' });
    await expect(pdf).toContainText('3 pages ·');
    await expect(pdf).toContainText('Page 1 sur 3');
    await expect
      .poll(() =>
        pdf
          .locator('canvas')
          .first()
          .evaluate((c: HTMLCanvasElement) => c.width),
      )
      .toBeGreaterThan(0);
    await checked(pdf);
    await shot(page, 'pdf');
    await closes(pdfOpen, pdf);

    // A Markdown: what it is and its weight, read at the body's size.
    const md = await unfold(page, 'Publier atlas-web 1.4.0');
    const fileOpen = md.getByRole('button', { name: /notes-1\.4\.0\.md/ });
    await fileOpen.focus();
    await page.keyboard.press('Enter');
    const file = page.getByRole('dialog', { name: 'notes-1.4.0.md' });
    await expect(file).toContainText('Connexion par lien magique');
    await expect(file).toContainText(/Markdown · \d+ Ko/);
    await checked(file);
    await shot(page, 'fichier');
    await closes(fileOpen, file);

    // A command read whole: its lines counted, read or not in a coloured word; « Autoriser » armed at its end.
    const long = await unfold(page, 'étape 1 sur 30');
    const full = long.getByRole('button', { name: 'Lire la commande entière · 30 lignes' });
    await full.focus();
    await page.keyboard.press('Enter');
    const command = page.getByRole('dialog', { name: 'La commande' });
    await expect(command.getByTestId('command-meta')).toContainText('30 lignes');
    // At this height the thirty lines may show whole: read as soon as seen.
    await expect(command.getByTestId('command-meta')).toContainText(/à lire jusqu’au bout|lue en entier/);
    await checked(command);
    await shot(page, 'commande');
    await closes(full, command);
    // Read to its end: « lue en entier » in green, « Autoriser » armed (the line's fold then shows it whole).
    await page.keyboard.press('Enter');
    await command.getByTestId('command-end').scrollIntoViewIfNeeded();
    await expect(command.getByTestId('command-meta')).toContainText('lue en entier');
    await expect(command.getByRole('button', { name: 'Autoriser' })).toBeEnabled();
    await page.keyboard.press('Escape');
    await expect(command).toBeHidden();

    // The Kanban's projects: a group per space, its projects as rows, the one shown marked.
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await tabTo(page, (f) => f.role === 'tab');
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('ArrowRight');
    await expect(tab(page, 'Kanban')).toHaveAttribute('aria-selected', 'true');
    const picker = page.getByRole('button', { name: /, sur Travail : changer de projet$/ });
    await expect(picker).toBeVisible({ timeout: 30_000 });
    await picker.focus();
    await page.keyboard.press('Enter');
    const projects = page.getByRole('dialog', { name: 'Les projets' });
    await expect(projects.locator('[aria-current="true"]')).toHaveCount(1);
    await expect(projects.getByRole('heading', { level: 3 }).first()).toHaveCSS('text-transform', 'uppercase');
    await checked(projects);
    await shot(page, 'projets');
    await closes(picker, projects);
    await page.evaluate(() => localStorage.clear());
  }
});

/** The page opened with no space, in `theme`, the lock the test's. */
async function welcome(page: Page, theme: 'dark' | 'light') {
  await page.emulateMedia({ colorScheme: theme });
  await page.addInitScript(() => ((window as unknown as Record<string, unknown>).__ESCOUADE_LOCK__ = 'ok'));
  await page.goto('/');
}

test('direction B: the welcome, a space found, a pairing refused, a space revoked', async ({ page, space }, info) => {
  test.setTimeout(300_000);
  const target = info.project.name.startsWith('android') ? 48 : 44;
  for (const theme of ['dark', 'light'] as const) {
    // The welcome: the logo on the lit frame, the two steps, « Scanner le QR code » the one filled.
    await welcome(page, theme);
    await expect(page.getByRole('heading', { name: 'Escouade sur ce téléphone' })).toBeVisible();
    await tabTo(page, (f) => f.role === 'button' && f.text === 'Scanner le QR code');
    expect(await ringed(page)).toBe(true);
    await tall(page, '.pair button', target);
    expect(await lowContrast(page, '.pair')).toEqual([]);
    expect(await filled(page, '.pair')).toEqual(['Scanner le QR code']);
    await shot(page, 'appairage');

    // A code that is not the space's: found, then refused, said at a glance.
    await page.getByRole('textbox', { name: 'Code à 8 caractères' }).fill('ZZZZ-ZZZZ');
    await page.getByRole('textbox', { name: /Adresse de l’espace/ }).fill(space.address);
    await page.getByRole('button', { name: 'Appairer', exact: true }).click();
    await expect(page.getByTestId('pair-found')).toHaveText(space.address);
    await expect(page.getByTestId('pair-state')).toHaveText('Prêt à appairer');
    expect(await lowContrast(page, '.pair')).toEqual([]);
    expect(await filled(page, '.pair')).toEqual(['Appairer ce téléphone']);
    await shot(page, 'appairage-trouve');
    await page.getByRole('button', { name: 'Appairer ce téléphone' }).click();
    await expect(page.getByRole('heading', { name: 'L’appairage n’a pas abouti' })).toBeVisible({ timeout: 30_000 });
    await expect(page.getByTestId('pair-state')).toHaveText('Non appairé');
    await tall(page, '.pair button', target);
    expect(await lowContrast(page, '.pair')).toEqual([]);
    await shot(page, 'appairage-refuse');
    await page.getByRole('button', { name: 'Retour' }).click();

    // Paired by its code, then revoked from a computer: its screen, « Révoqué » in red, the focus on it.
    await page.getByRole('textbox', { name: 'Code à 8 caractères' }).fill(space.pairCode());
    await page.getByRole('textbox', { name: /Adresse de l’espace/ }).fill(space.address);
    await page.getByRole('button', { name: 'Appairer', exact: true }).click();
    await page.getByRole('textbox', { name: 'Le nom de ce téléphone sur cet espace' }).fill(`Pixel ${theme}`);
    await page.getByRole('button', { name: 'Appairer ce téléphone' }).click();
    await expect(page.getByRole('tablist')).toBeVisible({ timeout: 30_000 });
    const devices = await space.call<{ id: string; name: string }[]>('remote_devices');
    await space.call('remote_device_revoke', { id: devices.find((d) => d.name === `Pixel ${theme}`)!.id });
    const revoked = page.getByRole('alertdialog', { name: 'Ce téléphone n’est plus appairé à 127.0.0.1' });
    await expect(revoked).toBeVisible({ timeout: 30_000 });
    await expect(revoked).toBeFocused();
    await expect(revoked.getByTestId('revoked-state')).toHaveText('Révoqué');
    await page.keyboard.press('Tab');
    expect(await ringed(page)).toBe(true);
    await tall(page, '[role="alertdialog"] button', target);
    expect(await lowContrast(page, '[role="alertdialog"]')).toEqual([]);
    expect(await filled(page, '[role="alertdialog"]')).toEqual(['Appairer de nouveau']);
    await shot(page, 'revoque');
    await revoked.getByRole('button', { name: 'Retirer 127.0.0.1 de ce téléphone' }).click();
    await expect(page.getByRole('heading', { name: 'Escouade sur ce téléphone' })).toBeVisible();
    await page.evaluate(() => localStorage.clear());
  }
});

test.describe('a space cut', () => {
  let second: TestSpace | null = null;
  test.afterEach(async () => {
    await second?.stop();
    second = null;
  });

  test('direction B: its band, a row on amber, the space and its state read at a glance', async ({ page, space }, info) => {
    const target = info.project.name.startsWith('android') ? 48 : 44;
    second = await startSpace();
    for (const theme of ['dark', 'light'] as const) {
      await open(
        page,
        [
          { id: 'here', name: 'Ce poste', here: true, url: space.url, token: space.token },
          { id: 'travail', name: 'Travail', url: second.url, token: second.token },
        ],
        theme,
      );
      await expect(page.getByRole('radio', { name: 'Ce poste, 0 en attente' })).toBeVisible({ timeout: 45_000 });
      if (theme === 'dark') {
        await expect(page.getByRole('radio', { name: 'Travail, 0 en attente' })).toBeVisible({ timeout: 45_000 });
        second.cut();
      }
      const band = page.getByTestId('space-band');
      await expect(band).toContainText(/Travail injoignable · nouvel essai/, { timeout: 30_000 });
      await expect(band.locator('.st')).toHaveCSS(
        'color',
        await page.evaluate(() => {
          const i = document.createElement('i');
          i.style.color = 'var(--wait-ink)';
          document.body.append(i);
          const c = getComputedStyle(i).color;
          i.remove();
          return c;
        }),
      );
      await tall(page, '[data-testid="space-band"] button', target);
      expect(await lowContrast(page, '[data-testid="space-band"]')).toEqual([]);
      await shot(page, 'bande-coupee');
    }
  });
});

test('direction B: the review of the turn, its files as rows, what is left on amber', async ({ page }, info) => {
  test.setTimeout(300_000);
  const target = info.project.name.startsWith('android') ? 48 : 44;
  const turns = path.join(os.tmpdir(), `escouade-mobile-e2e-style-turn-${process.pid}.json`);
  fs.writeFileSync(
    turns,
    JSON.stringify({
      'Corrige la facture.': [
        { text: 'Je corrige la facture.' },
        { tool: 'Edit', file: 'src/app.ts', old: 'const a = 1;', new: 'const a = 2;\nconst b = 3;' },
        { tool: 'Write', file: 'package-lock.json', content: '{\n  "lockfileVersion": 3\n}\n' },
        { text: 'La facture est corrigée.' },
      ],
    }),
  );
  process.env.FAKE_CLAUDE_DEMO = turns;
  const space = await startSpace().finally(() => delete process.env.FAKE_CLAUDE_DEMO);
  try {
    const p = await projectOf(space);
    const agent = await agentTold(space, p, 'Corrige la facture.');
    await expect
      .poll(async () => (await space.call<{ files: unknown[] }>('review_turn', { agent: agent.id })).files.length, { timeout: 45_000 })
      .toBe(2);
    for (const theme of ['dark', 'light'] as const) {
      await open(page, travail(space), theme);
      await tab(page, 'Agents').click();
      await page.getByRole('button', { name: /corrige-la/ }).click();
      const talk = page.getByRole('dialog', { name: /corrige-la/ });
      await expect(talk.getByTestId('conversation')).toContainText('La facture est corrigée.');
      const fold = talk.getByTestId('turn-fold');
      await expect(fold.locator('.cnt.wait')).toHaveText('2 fichiers · 1 à relire');
      await fold.getByTestId('turn-head').focus();
      await page.keyboard.press('Enter');
      await expect(fold.getByTestId('turn-file')).toHaveCount(2);
      const total = fold.getByTestId('turn-file').filter({ hasText: 'app.ts' });
      await expect(total).toContainText('src/');
      await expect(total.locator('.state.wait')).toHaveText('à relire');
      await expect(fold.getByTestId('turn-file').filter({ hasText: 'package-lock.json' }).locator('.state.run')).toHaveText(
        'généré, relu d’office',
      );
      await page.keyboard.press('Tab');
      expect(await ringed(page)).toBe(true);
      await page.keyboard.press('Enter');
      await expect(total.getByTestId('turn-diff')).toContainText('const b = 3;');
      await tall(page, '[data-testid="turn-fold"] button', target);
      expect(await lowContrast(page, '[data-testid="turn-fold"]')).toEqual([]);
      await fold.scrollIntoViewIfNeeded();
      // The test's folders shown as the project's own paths.
      await page.evaluate(() => {
        for (const e of document.querySelectorAll('[data-testid="conversation"] *'))
          for (const n of e.childNodes)
            if (n.nodeType === 3 && /escouade-mobile/.test(n.textContent!))
              n.textContent = n.textContent!.replace(/^.*?[\\/](?=src[\\/]|package-lock)/, '');
      });
      await shot(page, 'relecture');
    }
  } finally {
    await space.stop();
  }
});
