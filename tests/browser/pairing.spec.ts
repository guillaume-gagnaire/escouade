// The pairing of the browser's page (BC-2, docs/REMOTE.md « Le client navigateur, BC-2 »), seen from Chromium and
// Firefox: the code of `escouade-server pair`, then a WebCrypto key the page cannot export, nothing in localStorage,
// sessionStorage or the cookies; the page reloaded speaks again by its key; revoked by `escouade-server devices revoke`,
// it is brought back to the pairing with the trace; « Oublier ce serveur » revokes it and wipes its key.

import type { Page } from '@playwright/test';
import { browserDevice, expect, pair, ready, test } from './harness';

/** What the page keeps of its device: the key of IndexedDB, and whether it is extractable or exportable. */
async function keptKey(page: Page) {
  return page.evaluate(async () => {
    const db: IDBDatabase = await new Promise((ok, ko) => {
      const r = indexedDB.open('escouade-browser-client');
      r.onsuccess = () => ok(r.result);
      r.onerror = () => ko(r.error);
    });
    const id: { keys?: CryptoKeyPair; device?: string } | undefined = await new Promise((ok) => {
      if (!db.objectStoreNames.contains('device')) return ok(undefined);
      const r = db.transaction('device').objectStore('device').get('this');
      r.onsuccess = () => ok(r.result);
      r.onerror = () => ok(undefined);
    });
    db.close();
    if (!id?.keys) return null;
    const exported = await crypto.subtle.exportKey('pkcs8', id.keys.privateKey).then(
      () => 'exported',
      (e: Error) => e.name,
    );
    return {
      device: id.device,
      extractable: id.keys.privateKey.extractable,
      algorithm: (id.keys.privateKey.algorithm as EcKeyAlgorithm).namedCurve,
      exported,
    };
  });
}

/** Everything the page could keep in the clear: localStorage, sessionStorage, its cookies. */
const clearStorage = (page: Page) =>
  page.evaluate(() => ({
    local: { ...localStorage },
    session: { ...sessionStorage },
    cookie: document.cookie,
  }));

test('paired by a code, its key not extractable, nothing kept in the clear; reloaded, it speaks by its key', async ({ page, space }) => {
  await page.goto(space.url);
  await expect(page.getByRole('heading', { name: 'Appairer ce navigateur' })).toBeVisible();
  // What a local port lent to another program risks, before or after, and what to do (ESC-75, BC9-03).
  const note = page.getByTestId('browser-port-note');
  await expect(note).toBeVisible();
  await expect(note).toContainText('Garde ce port local à Escouade seul, un port peu commun');
  await expect(note).toContainText('avant ou après, agit comme ce navigateur tant qu’une de ses pages reste ouverte ou en cache');
  await expect(note).toContainText('fais « Oublier ce serveur » (Réglages › Serveurs), puis appaire de nouveau');
  // A code no `pair` printed: refused in its words, nothing kept.
  await page.getByTestId('browser-pair-code').fill('ABCD-EFGH');
  await page.getByTestId('browser-pair-name').fill('Navigateur de test');
  await page.getByRole('button', { name: 'Appairer', exact: true }).click();
  await expect(page.getByTestId('browser-pair-error')).toHaveText(
    'Aucun code n’attend sur le serveur. Crée un code dans un espace déjà appairé à ce serveur : Réglages › Appareils › « Créer un code ».',
  );
  expect(await keptKey(page)).toBeNull();

  await pair(page, space);
  const device = browserDevice(space);
  expect(device.name).toBe('Navigateur de test');
  expect(device.browser?.origin).toBe(space.origin);
  expect(device.scope ?? 'computer').not.toBe('phone');
  // A key of P-256 kept as the CryptoKey itself: not extractable, its export refused in the page.
  const key = await keptKey(page);
  expect(key).toEqual({ device: device.id, extractable: false, algorithm: 'P-256', exported: 'InvalidAccessError' });
  // No token anywhere: nothing of the device in the clear (the theme, What's up ? may be there, never a secret).
  const kept = await clearStorage(page);
  expect(kept.cookie).toBe('');
  expect((await page.context().cookies()).length).toBe(0);
  const flat = JSON.stringify(kept);
  expect(flat).not.toMatch(/token/i);
  expect(flat).not.toContain(device.id);
  expect(flat).not.toContain(device.browser!.publicKey);
  // The frames the page sent: a proof, never a token.
  const said = space.devicesSaid();
  expect(said).toContain('Navigateur de test');
  expect(said).toMatch(/Navigat(eur|or)/);

  // Reloaded: no pairing, a new challenge signed by the same key.
  await page.reload();
  await ready(page);
  await expect(page.getByTestId('browser-pairing')).toHaveCount(0);
  expect((await keptKey(page))?.device).toBe(device.id);
  expect(space.devices().filter((d) => d.browser)).toHaveLength(1);
});

test('revoked on the server, brought back to the pairing with the trace; paired again, « Oublier ce serveur »', async ({ page, space }) => {
  await pair(page, space);
  const first = browserDevice(space);
  space.revoke(first.id);
  // Its connection closed by the revocation: the page knows it at once, or at its next try.
  await expect(page.getByTestId('browser-revoked')).toContainText('« Navigateur de test » a été révoqué le', { timeout: 30_000 });
  await expect(page.getByRole('heading', { name: 'Appairer ce navigateur' })).toBeVisible();
  expect(await keptKey(page)).toBeNull();

  // Paired again: a new device, the page read again.
  await pair(page, space, 'Navigateur repris');
  const second = browserDevice(space);
  expect(second.id).not.toBe(first.id);

  // Réglages › Serveurs: this browser, and « Oublier ce serveur ».
  await page.getByRole('button', { name: /^Réglages \(/ }).click();
  const settings = page.getByRole('dialog', { name: 'Réglages' });
  await settings.getByRole('navigation').getByRole('button', { name: 'Serveurs', exact: true }).click();
  await expect(settings).toContainText('Ce navigateur');
  await settings.getByTestId('browser-forget-button').click();
  await expect(settings.getByRole('alert')).toContainText('Oublier ce serveur ? Sa clé est effacée de ce navigateur');
  await settings.getByTestId('browser-forget-confirm').click();
  await expect(page.getByRole('heading', { name: 'Appairer ce navigateur' })).toBeVisible({ timeout: 30_000 });
  await expect(page.getByTestId('browser-pair-notice')).toHaveText('Ce serveur est oublié : la clé de ce navigateur est effacée.');
  // Revoked on the server by itself, its key wiped.
  await expect.poll(() => space.devices().filter((d) => d.browser).length).toBe(0);
  expect(await keptKey(page)).toBeNull();
});
