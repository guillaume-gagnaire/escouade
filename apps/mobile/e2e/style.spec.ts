// The style of the phone (ESC-838, direction B « Qui attend passe devant » of design/mobile-style-2-3/), at a Pixel's
// width (412 × 915) and with the keyboard alone, against an `escouade-server` of the test's, in both themes: « À toi »
// (the counts under the title, the lines on the sheet, what waits on amber, a line unfolded and folded), « Agents » (its
// three groups), an agent's conversation (its state beside its name, the project's light, Échap and the system's back,
// the focus that comes back), the Kanban (the project's tile, the board of its columns, a ticket unfolded). Targets of a
// finger, the focus that shows, and the text's contrast (WCAG AA, 4.5:1). ESCOUADE_MOBILE_SHOTS=1 writes the captures
// in design/mobile-style-2-3/construit/.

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
