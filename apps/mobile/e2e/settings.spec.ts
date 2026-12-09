// « Réglages » (ESC-835, direction A of design/mobile-menu-2-3/, chosen in a-107), at a Pixel's width (412 × 915) and
// with the keyboard alone, against an `escouade-server` of the test's: the fourth tab and its amber dot while a space is
// unreachable, the spaces with their state, a space's screen and back (Échap, the system's back), the focus that comes
// back, « Appairer un autre poste », the version; the « + » that creates and nothing else. Targets of a finger, and the
// text's contrast (WCAG AA, 4.5:1) in both themes. ESCOUADE_MOBILE_SHOTS=1 writes the captures in
// design/mobile-menu-2-3/construit/.

import fs from 'node:fs';
import path from 'node:path';
import { expect, test as base, type Page } from '@playwright/test';
import { ROOT, startSpace, type TestSpace } from './harness';
import { lowContrast, open, tab, tabTo } from './page';

const test = base.extend<{ space: TestSpace }>({
  space: async ({}, use) => {
    const space = await startSpace();
    await use(space);
    await space.stop();
  },
});

// A Pixel: its width, whatever the project's.
test.use({ viewport: { width: 412, height: 915 }, screen: { width: 412, height: 915 } });

async function shot(page: Page, name: string) {
  if (!process.env.ESCOUADE_MOBILE_SHOTS) return;
  const theme = await page.evaluate(() => document.documentElement.dataset.theme);
  const dir = path.join(ROOT, 'design', 'mobile-menu-2-3', 'construit');
  fs.mkdirSync(dir, { recursive: true });
  await page.evaluate(() => document.fonts.ready);
  // The machine's name of the test's server (this computer's) shown as a fictional one.
  await page.evaluate(() => {
    for (const e of document.querySelectorAll('.host')) e.textContent = '· escouade.acme.internal';
  });
  await page.screenshot({ path: path.join(dir, `${name}${theme === 'light' ? '-clair' : ''}.png`), animations: 'disabled' });
}

test('« Réglages » with the keyboard alone, at a phone’s width: the spaces, a space’s screen and back, the « + » that creates', async ({
  page,
  space,
}, info) => {
  const target = info.project.name.startsWith('android') ? 48 : 44;
  for (const theme of ['dark', 'light'] as const) {
    await open(
      page,
      [
        { id: 'travail', name: 'Travail', url: space.url, token: space.token },
        // A space that answers nothing: unreachable.
        { id: 'perso', name: 'Perso', url: 'ws://127.0.0.1:9/remote', token: 'perso' },
      ],
      theme,
    );
    await expect(page.getByRole('radio', { name: 'Travail, 0 en attente' })).toBeVisible({ timeout: 30_000 });
    await expect(page.getByRole('radio', { name: 'Perso, injoignable' })).toBeVisible({ timeout: 30_000 });

    // The tab bar, reached by Tab; « Réglages » by the arrows (from « À toi », the left one wraps to the last).
    await tabTo(page, (f) => f.role === 'tab');
    await expect(tab(page, /^À toi/)).toBeFocused();
    await page.keyboard.press('ArrowLeft');
    const settings = tab(page, 'Réglages, un espace injoignable');
    await expect(settings).toBeFocused();
    await expect(settings).toHaveAttribute('aria-selected', 'true');
    await expect(page.getByTestId('settings-dot')).toBeVisible();
    await expect(page.getByRole('heading', { level: 1, name: 'Réglages' })).toBeVisible();
    // Neither « + » nor chips here.
    await expect(page.getByRole('button', { name: 'Créer' })).toHaveCount(0);
    await expect(page.getByRole('radiogroup')).toHaveCount(0);

    // The spaces, each with its state in words; « Appairer un autre poste »; the version.
    const list = page.getByRole('list', { name: 'Espaces' });
    const travail = list.getByRole('button', { name: /^Travail/ });
    await expect(travail).toContainText('Connecté');
    await expect(list.getByRole('button', { name: /^Perso/ })).toContainText('Injoignable');
    await expect(list.getByRole('button', { name: /^Appairer un autre poste/ })).toBeVisible();
    await expect(page.getByText(/^\d+\.\d+\.\d+/)).toBeVisible();
    for (const row of await list.getByRole('button').all()) {
      const box = (await row.boundingBox())!;
      expect(box.height).toBeGreaterThanOrEqual(target);
    }
    for (const t of await page.getByRole('tab').all()) {
      const box = (await t.boundingBox())!;
      expect(box.height).toBeGreaterThanOrEqual(target);
      expect(box.width).toBeGreaterThanOrEqual(target);
    }
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(412);
    expect(await lowContrast(page, '.shell')).toEqual([]);
    await shot(page, 'reglages');

    // Back from the tab bar into the list: « Travail », then Entrée opens its screen, which takes the focus.
    await tabTo(page, (f) => f.space === 'travail', 'Shift+Tab');
    await expect(travail).toBeFocused();
    await page.keyboard.press('Enter');
    const screen = page.getByRole('dialog', { name: 'Travail' });
    await expect(screen).toBeVisible();
    await expect(screen).toBeFocused();
    await page.keyboard.press('Tab');
    const back = screen.getByRole('button', { name: 'Retour aux réglages' });
    await expect(back).toBeFocused();
    await expect(back).toContainText('Réglages');
    expect((await back.boundingBox())!.height).toBeGreaterThanOrEqual(target);
    expect(await lowContrast(page, '[role="dialog"]')).toEqual([]);
    await shot(page, 'espace');

    // Échap: back to « Réglages », the focus on the line it came from.
    await page.keyboard.press('Escape');
    await expect(screen).toBeHidden();
    await expect(settings).toHaveAttribute('aria-selected', 'true');
    await expect(travail).toBeFocused();

    // The system's back (Android's, a browser's history): the screen, then « Réglages », then « À toi ».
    await page.keyboard.press('Enter');
    await expect(screen).toBeVisible();
    await page.goBack();
    await expect(screen).toBeHidden();
    await expect(settings).toHaveAttribute('aria-selected', 'true');
    await page.goBack();
    await expect(tab(page, /^À toi/)).toHaveAttribute('aria-selected', 'true');

    // The « + »: the creations and nothing else; Échap closes it, the focus back on the « + ».
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await tabTo(page, (f) => f.text === 'Créer');
    await page.keyboard.press('Enter');
    const sheet = page.getByRole('dialog', { name: 'Créer' });
    await expect(sheet).toBeFocused();
    await expect(sheet.getByRole('button')).toHaveText([/Fermer/, /Nouveau projet/, /Nouvel agent/, /Nouveau ticket/]);
    await expect(sheet.getByText('Travail')).toHaveCount(0);
    expect(await lowContrast(page, '[role="dialog"]')).toEqual([]);
    await shot(page, 'creer');
    await page.keyboard.press('Escape');
    await expect(sheet).toBeHidden();
    await expect(page.getByRole('button', { name: 'Créer' })).toBeFocused();
  }
});

test.describe('in English', () => {
  test.use({ locale: 'en-US' });

  test('« Settings » speaks the system’s language', async ({ page, space }) => {
    await open(page, [{ id: 'travail', name: 'Travail', url: space.url, token: space.token }]);
    await tab(page, 'Settings').click();
    await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible();
    const list = page.getByRole('list', { name: 'Spaces' });
    await expect(list.getByRole('button', { name: /^Travail/ })).toContainText('Connected');
    await expect(list.getByRole('button', { name: /^Pair another computer/ })).toBeVisible();
    await list.getByRole('button', { name: /^Travail/ }).click();
    await expect(page.getByRole('dialog', { name: 'Travail' }).getByRole('button', { name: 'Back to settings' })).toContainText('Settings');
  });
});
