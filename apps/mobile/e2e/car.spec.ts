// The car mode of a space (ESC-80, docs/MOBILE.md § 3.16), at 360 × 780 and 430 × 932, against an `escouade-server` of
// the test's: the space's screen from « Réglages » (ESC-835), « Mode voiture » off by default, what it implies said
// before it turns on, the native side called with the space's name and the app's version (the page's stand-in,
// `window.__ESCOUADE_CAR__`), « Réglages » that says it is on, the system's back; greyed under the server's policy
// (`servers.carMode` to `false`), with why; nothing of it in a browser. The captures: espace-*, voiture-*.

import { expect, test as base, type Page } from '@playwright/test';
import { startSpace, type TestSpace } from './harness';
import { open, shot as pageShot, tab, targetOf, travail } from './page';

interface Calls {
  on: Record<string, boolean>;
  calls: { space: string; on: boolean; name: string; version: string }[];
}

const test = base.extend<{ space: TestSpace; denied: TestSpace }>({
  space: async ({}, use) => {
    const space = await startSpace();
    await use(space);
    await space.stop();
  },
  denied: async ({}, use) => {
    const space = await startSpace({ policies: { 'servers.carMode': false } });
    await use(space);
    await space.stop();
  },
});

/** The page as a phone's: the native side of the car stood for by an object the test reads. */
const asPhone = (page: Page) =>
  page.addInitScript(() => {
    (window as unknown as { __ESCOUADE_CAR__: Calls }).__ESCOUADE_CAR__ = { on: {}, calls: [] };
  });
const native = (page: Page) => page.evaluate(() => (window as unknown as { __ESCOUADE_CAR__: Calls }).__ESCOUADE_CAR__);

/** A capture, the machine's name of the test's server (this computer's) shown as a fictional one. */
async function shot(page: Page, info: Parameters<typeof pageShot>[1], name: string) {
  if (!process.env.ESCOUADE_MOBILE_SHOTS) return;
  await page.evaluate(() => {
    for (const e of document.querySelectorAll('.host')) e.textContent = '· escouade.acme.internal';
  });
  await pageShot(page, info, name);
}

/** « Travail »'s screen, from « Réglages ». */
async function openTravail(page: Page) {
  await expect(page.getByRole('radio', { name: 'Travail, 0 en attente' })).toBeVisible({ timeout: 30_000 });
  await tab(page, 'Réglages').click();
  await page
    .getByRole('list', { name: 'Espaces' })
    .getByRole('button', { name: /^Travail/ })
    .click();
  const screen = page.getByRole('dialog', { name: 'Travail' });
  await expect(screen).toBeVisible();
  return screen;
}

test('« Mode voiture » is off by default, says what it implies before it turns on, then calls the native side', async ({
  page,
  space,
}, info) => {
  await asPhone(page);
  for (const theme of ['dark', 'light'] as const) {
    await open(page, travail(space), theme);
    const screen = await openTravail(page);
    const sw = screen.getByRole('switch', { name: 'Mode voiture' });
    await expect(sw).toHaveAttribute('aria-checked', 'false');
    await expect(screen.getByText('Dans la voiture, les agents de Travail qui tournent, à appeler à la voix.')).toBeVisible();
    // A finger's target.
    const box = (await sw.boundingBox())!;
    expect(box.height).toBeGreaterThanOrEqual(targetOf(info));
    expect(box.width).toBeGreaterThanOrEqual(targetOf(info));
    // Nothing leaves the screen.
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
    await shot(page, info, 'espace');

    // Touched: the question first, nothing written yet.
    await sw.click();
    const ask = page.getByRole('dialog', { name: 'Mode voiture' });
    await expect(ask).toBeVisible();
    for (const said of [
      'Tout se dit à voix haute',
      'Ta voix part vers ton serveur Travail',
      'Rien n’est gardé',
      'Aucun feu vert ne part de la voiture',
    ])
      await expect(ask.getByText(said, { exact: true })).toBeVisible();
    await expect(ask.getByText(/Les passagers les entendent/)).toBeVisible();
    await expect(ask.getByText(/puis vers le service de voix réglé s’il est en ligne, avec sa clé/)).toBeVisible();
    await expect(ask.getByRole('button', { name: 'Allumer' })).toBeInViewport();
    await shot(page, info, 'voiture-allumer');
    expect((await native(page)).calls).toEqual([]);

    // The system's back closes the question: still off.
    await page.goBack();
    await expect(ask).toBeHidden();
    await expect(sw).toHaveAttribute('aria-checked', 'false');
    // « Pas maintenant »: still off.
    await sw.click();
    await ask.getByRole('button', { name: 'Pas maintenant' }).click();
    await expect(ask).toBeHidden();
    expect((await native(page)).calls).toEqual([]);

    // « Allumer »: on, with the space's name and the app's version.
    await sw.click();
    await ask.getByRole('button', { name: 'Allumer' }).click();
    await expect(sw).toHaveAttribute('aria-checked', 'true');
    const after = await native(page);
    expect(after.calls).toEqual([{ space: 'travail', on: true, name: 'Travail', version: expect.stringMatching(/^\d+\.\d+\.\d+/) }]);
    expect(after.on.travail).toBe(true);
    await shot(page, info, 'voiture-allume');

    // The system's back: « Réglages », which says it is on.
    await page.goBack();
    await expect(screen).toBeHidden();
    await expect(tab(page, 'Réglages')).toHaveAttribute('aria-selected', 'true');
    const list = page.getByRole('list', { name: 'Espaces' });
    await expect(list.getByRole('button', { name: /^Travail/ })).toContainText('Voiture');
    await shot(page, info, 'reglages-voiture');

    // Off at once, without asking.
    await list.getByRole('button', { name: /^Travail/ }).click();
    await expect(sw).toHaveAttribute('aria-checked', 'true');
    await sw.click();
    await expect(sw).toHaveAttribute('aria-checked', 'false');
    await expect(ask).toBeHidden();
    expect((await native(page)).calls.at(-1)).toMatchObject({ space: 'travail', on: false, name: 'Travail' });
  }
});

test.describe('in English', () => {
  test.use({ locale: 'en-US' });

  test('the question says the same', async ({ page, space }) => {
    await asPhone(page);
    await open(page, travail(space));
    await tab(page, 'Settings').click();
    await page
      .getByRole('list', { name: 'Spaces' })
      .getByRole('button', { name: /^Travail/ })
      .click();
    await page.getByRole('dialog', { name: 'Travail' }).getByRole('switch', { name: 'Car mode' }).click();
    const ask = page.getByRole('dialog', { name: 'Car mode' });
    for (const said of [
      'Everything is said out loud',
      'Your voice goes to your server Travail',
      'Nothing is kept',
      'No green light from the car',
    ])
      await expect(ask.getByText(said, { exact: true })).toBeVisible();
    await expect(ask.getByRole('button', { name: 'Turn on' })).toBeVisible();
  });
});

test('greyed under the server’s policy (servers.carMode to false), and says why', async ({ page, denied }, info) => {
  await asPhone(page);
  for (const theme of ['dark', 'light'] as const) {
    await open(page, travail(denied), theme);
    const screen = await openTravail(page);
    const sw = screen.getByRole('switch', { name: 'Mode voiture' });
    await expect(sw).toBeDisabled({ timeout: 15_000 });
    await expect(screen.getByText('Interdit par la stratégie de l’espace')).toBeVisible();
    await expect(screen.getByTestId('car-denied')).toContainText(
      'La stratégie de Travail interdit le mode voiture sur cet espace. Seul son administrateur peut le permettre.',
    );
    await expect(screen.getByTestId('car-denied')).toContainText('servers.carMode');
    await sw.click({ force: true });
    await expect(page.getByRole('dialog', { name: 'Mode voiture' })).toHaveCount(0);
    expect((await native(page)).calls).toEqual([]);
    await shot(page, info, 'voiture-interdit');
  }
});

test('a browser has no car: the space’s screen shows nothing of it', async ({ page, space }) => {
  await open(page, travail(space));
  const screen = await openTravail(page);
  await expect(screen.getByRole('heading', { name: 'Travail' })).toBeVisible();
  await expect(screen.getByRole('switch')).toHaveCount(0);
  await expect(screen.getByText('En voiture')).toHaveCount(0);
});

// ESC-985: a call from the car needs the phone's microphone, that neither Android Auto nor CarPlay asks for.
test('the microphone: why it is asked, then what to do when it is refused', async ({ page, space }, info) => {
  await page.addInitScript(() => {
    (window as unknown as { __ESCOUADE_CAR__: unknown }).__ESCOUADE_CAR__ = {
      on: {},
      calls: [],
      access: { microphone: 'prompt', notifications: false },
      answer: { microphone: 'denied', notifications: false },
    };
  });
  const asked = () => page.evaluate(() => (window as unknown as { __ESCOUADE_CAR__: { asked?: number } }).__ESCOUADE_CAR__.asked ?? 0);
  for (const theme of ['dark', 'light'] as const) {
    await open(page, travail(space), theme);
    const screen = await openTravail(page);
    await screen.getByRole('switch', { name: 'Mode voiture' }).click();
    const ask = page.getByRole('dialog', { name: 'Mode voiture' });
    await expect(ask.getByText('Ton téléphone va demander le micro', { exact: true })).toBeVisible();
    expect(await asked()).toBe(0);
    await ask.getByRole('button', { name: 'Allumer' }).click();
    // Refused: the car mode is on, and the space's screen says that no agent can be called.
    const line = screen.getByTestId('car-mic');
    await expect(line).toContainText('Le micro n’est pas autorisé');
    expect(await asked()).toBe(1);
    const settings = line.getByRole('button', { name: 'Réglages' });
    expect((await settings.boundingBox())!.height).toBeGreaterThanOrEqual(targetOf(info));
    await shot(page, info, 'voiture-micro');
    // And the tabs, until « Plus tard ».
    await page.goBack();
    await tab(page, 'À toi').click();
    const band = page.getByTestId('car-band');
    await expect(band).toContainText('Sans lui, aucun agent ne peut être appelé depuis la voiture.');
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
    await shot(page, info, 'voiture-bande-micro');
    await band.getByRole('button', { name: 'Plus tard' }).click();
    await expect(band).toBeHidden();
    await page.evaluate(() => localStorage.removeItem('escouade.car-mic-later'));
  }
});
