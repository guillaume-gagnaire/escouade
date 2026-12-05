// What the browser's page does in place of the desktop's (BC-3, docs/REMOTE.md « Le client navigateur, BC-3 »), in
// Chromium and Firefox: a notification of the browser at the end of an agent's turn (the permission granted to the
// context), none while the tab is watched, its click told to the server; a link an agent wrote, opened in a new tab
// without a Referer (a small server of the test's notes the header).

import { agentTold, asidePage, expect, LINK_HOST, pair, sentFrames, test } from './harness';

test.use({ spaceOptions: { settings: { osNotifications: true } } });

/** The notifications the page made (`watchPage`): their title, body and tag. */
const notes = (page: import('@playwright/test').Page) =>
  page.evaluate(() =>
    ((window as unknown as { __e2eNotes?: Notification[] }).__e2eNotes ?? []).map((n) => ({ title: n.title, body: n.body, tag: n.tag })),
  );

test('a notification at the end of a turn while the tab is not watched, none while it is; its click told to the server', async ({
  page,
  space,
}) => {
  await page.context().grantPermissions(['notifications'], { origin: space.origin });
  const project = await space.project('demo-api');
  await pair(page, space);
  expect(await page.evaluate(() => Notification.permission)).toBe('granted');

  // The tab watched: the turn ends, nothing shown.
  const watched = await agentTold(space, project, 'Bonjour');
  await page.locator('.card', { hasText: 'agent-1' }).first().click({ timeout: 30_000 });
  await expect(page.locator('main.conv')).toContainText('Bonjour, tu as dit : Bonjour', { timeout: 45_000 });
  await page.waitForTimeout(1500);
  expect(await notes(page)).toEqual([]);

  // The tab no longer watched: the end of the next turn is a notification of the browser, one per alert.
  await page.evaluate(() => ((window as unknown as { __e2eFocused: boolean }).__e2eFocused = false));
  await space.call('send_message', { id: watched.id, text: 'Encore', attachments: [], files: [] });
  await expect.poll(() => notes(page), { timeout: 45_000 }).toHaveLength(1);
  const [note] = await notes(page);
  expect(note.title).toContain('demo-api');
  expect(note.tag).toMatch(/^escouade-alert-/);

  // Its click: the tab brought back, the click told to the server (`host_notification_click`).
  await page.evaluate(() => {
    const n = (window as unknown as { __e2eNotes: Notification[] }).__e2eNotes[0];
    n.dispatchEvent(new Event('click'));
  });
  await expect
    .poll(async () => (await sentFrames(page)).filter((f) => f.t === 'call' && f.cmd === 'host_notification_click').length)
    .toBe(1);
});

test('a link an agent wrote opens in a new tab, without a Referer nor an opener', async ({ page, space }) => {
  const aside = await asidePage('<!doctype html><title>Lien</title><p>ouvert</p>');
  try {
    const project = await space.project('demo-api');
    await pair(page, space);
    const href = `http://${LINK_HOST}:${aside.port}/lien?de=agent`;
    await agentTold(space, project, `Voir [la page du lien](${href})`);
    await page.locator('.card', { hasText: 'agent-1' }).first().click();
    const link = page.locator('main.conv').getByRole('link', { name: 'la page du lien' });
    await expect(link).toBeVisible({ timeout: 45_000 });
    const before = page.url();
    const opened = page.context().waitForEvent('page');
    await link.click();
    const tab = await opened;
    await tab.waitForLoadState();
    await expect(tab.locator('p')).toHaveText('ouvert');
    // The server of the link saw no Referer; the tab has no opener and no referrer; the page stayed where it was.
    const asked = aside.asked.find((r) => r.path === '/lien?de=agent');
    expect(asked, JSON.stringify(aside.asked)).toBeTruthy();
    expect(asked!.headers.referer).toBeUndefined();
    expect(await tab.evaluate(() => ({ opener: window.opener === null, referrer: document.referrer }))).toEqual({
      opener: true,
      referrer: '',
    });
    expect(page.url()).toBe(before);
    await tab.close();
  } finally {
    await aside.close();
  }
});
