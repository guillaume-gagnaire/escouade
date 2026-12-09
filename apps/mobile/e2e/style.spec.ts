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
import path from 'node:path';
import { expect, test as base, type Page } from '@playwright/test';
import { demo, ROOT, startSpace, stoppedAgent, type TestSpace } from './harness';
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
