// The end-to-end tests run while the user works (ESC-41): no window of the app comes on their screen nor takes their
// keyboard. The window in front stays the one it was while the app opens a space in its own window, a window from a
// browser's page and a notification; every window of the app stays off every screen. Windows: what WebView2 and the
// foreground are.
import fs from 'node:fs';
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { addProject, expect, openSettingsPage, SHOW, test, unfoldSections } from './fixture';
import { appWindows, watchForeground } from './foreground';

const EXE = process.env.ESCOUADE_E2E_EXE ?? path.join(process.cwd(), 'src-tauri', 'target', 'debug', 'escouade.exe');

test.use({ sshServer: true, preStart: { run: () => ({ osNotifications: true, sound: true }) } });

/** « Se connecter à un serveur » to `travail`, paired over SSH: the main window goes on it. */
async function connect(page: Page) {
  const settings = await openSettingsPage(page, 'Serveurs');
  await settings.getByTestId('servers-connect').click();
  const dialog = page.getByRole('dialog', { name: 'Se connecter à un serveur' });
  await dialog.getByRole('radio').filter({ hasText: 'travail' }).first().click();
  await dialog.getByRole('button', { name: /^Se connecter/ }).click();
  await expect(dialog.getByText('Appairer ce poste à travail')).toBeVisible({ timeout: 30_000 });
  await dialog.getByTestId('pair-over-ssh').click();
  const code = dialog.getByRole('group', { name: 'Code d’appairage, 8 caractères' });
  await expect(code.getByRole('textbox').last()).not.toHaveValue('', { timeout: 30_000 });
  await dialog.getByRole('textbox', { name: 'Nom de l’espace' }).fill('Travail');
  await dialog.getByRole('button', { name: /^Appairer/ }).click();
  await expect(page.getByTestId('title-machine')).toContainText('Travail', { timeout: 60_000 });
}

test('the app’s windows never come in front nor on a screen: a space’s window, a page’s window, a notification', async ({ app }) => {
  test.skip(process.platform !== 'win32', 'the foreground and the screens are read from Windows');
  test.skip(SHOW, 'ESCOUADE_E2E_SHOW shows the window in front, to watch a test');
  test.setTimeout(240_000);
  const { page } = app;
  const log = path.join(app.data, 'app.log');

  // A page that opens a window of its own (a sign-in's, a document's), on its origin.
  const site = http.createServer((req, res) => {
    res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8', 'Cache-Control': 'no-store' });
    if (req.url === '/open')
      return res.end(
        `<title>Ouvre — appli</title><script>const w = window.open('/popup', 'fenetre', 'width=480,height=600');` +
          `fetch('/opened?w=' + (w ? 1 : 0));</script>`,
      );
    res.end(`<title>${req.url === '/popup' ? 'Fenêtre — appli' : 'Appli'}</title><p>${req.url}`);
  });
  const opened: string[] = [];
  site.on('request', (req) => opened.push(req.url ?? ''));
  const origin = await new Promise<string>((ok) =>
    site.listen(0, 'localhost', () => ok(`http://localhost:${(site.address() as AddressInfo).port}`)),
  );

  const front = await watchForeground(EXE);
  try {
    const before = front.seen[0];
    expect(before.app, 'the app’s window is in front from its start').toBe(false);

    // A browser's page opens a window: in Escouade, off every screen, never in front.
    await addProject(page, app.repo);
    await unfoldSections(page);
    const section = page.getByRole('region', { name: 'Navigateurs' });
    await section.getByRole('button', { name: 'Nouveau navigateur' }).click();
    const field = section.getByRole('textbox', { name: 'Adresse du nouveau navigateur' });
    await field.fill(`${origin}/open`);
    await field.press('Enter');
    await expect.poll(() => opened.includes('/opened?w=1'), { timeout: 30_000 }).toBe(true);
    await expect.poll(() => appWindows(EXE).some((w) => w.title.includes('Fenêtre — appli')), { timeout: 15_000 }).toBe(true);

    // A notification (a request in another space): held, not on the user's screen, the chime silent.
    await page.evaluate(() =>
      (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__.invoke(
        'space_notify',
        { space: 'travail', title: 'Travail · essai', body: 'Une demande attend' },
      ),
    );
    await expect
      .poll(() => fs.readFileSync(log, 'utf8').includes('notification held out of sight: Travail · essai'), { timeout: 15_000 })
      .toBe(true);

    // A space in its own window: the window goes on Travail, then this computer opens in a window of its own.
    await connect(page);
    const born = page.context().waitForEvent('page');
    await page.getByTestId('title-machine').click();
    await expect(page.getByRole('dialog', { name: 'Changer d’espace' })).toBeVisible();
    await page.keyboard.press('Home');
    await page.keyboard.press('Control+Enter');
    const win = await born;
    await win.waitForURL(/space=here/, { timeout: 30_000 });
    await expect(win.getByTestId('title-machine')).toContainText('Ce poste', { timeout: 30_000 });
    // Asked again: the same window, brought « forward » where it is kept.
    await page.getByTestId('title-machine').click();
    await page.keyboard.press('Home');
    await page.keyboard.press('Control+Enter');
    await page.waitForTimeout(1500);

    // Every window of the app off every screen: the main one, the page's, the space's.
    const windows = appWindows(EXE);
    expect(windows.map((w) => w.title)).toEqual(
      expect.arrayContaining([expect.stringContaining('Fenêtre — appli'), expect.stringContaining('Ce poste')]),
    );
    // Not tao's window of messages (`Tao Thread Event Target`): layered, transparent, never activated, nothing to see.
    const seen = windows.filter((w) => w.className !== 'Tao Thread Event Target');
    expect(seen.length, JSON.stringify(windows)).toBeGreaterThanOrEqual(3);
    expect(
      seen.filter((w) => w.onScreen),
      JSON.stringify(windows),
    ).toEqual([]);
    // And the window in front never was one of the app's.
    expect(
      front.seen.filter((f) => f.app),
      JSON.stringify(front.seen),
    ).toEqual([]);
    // What the user had in front stays in front (they may move it themselves: only a change to the app's would count).
    if (front.seen.length > 1) console.log(`the window in front changed, never to the app's: ${JSON.stringify(front.seen)}`);
  } finally {
    front.stop();
    site.close();
  }
});
