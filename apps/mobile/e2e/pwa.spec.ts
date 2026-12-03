// The phone's app as a PWA (ESC-5, docs/REMOTE.md « L'app du téléphone en PWA »), as escouade-server serves it at /m/,
// in a phone's emulation (360 × 780 Android, 430 × 932 iPhone): paired by the browser's key (no token in the page, a
// phone's scope), its installation proposed (the button of Android, the note of iOS), its service worker the only one,
// reloaded offline on its shell (« Hors ligne », its last state), and an authorization answered after the lock
// (WebAuthn, the phone's authenticator simulated by Chromium's).

import fs from 'node:fs';
import path from 'node:path';
import { expect, test as base, type CDPSession, type Page } from '@playwright/test';
import { agentTold, loseSignIn, projectOf, startPwaSpace, type PwaSpace } from './harness';

const test = base.extend<{ space: PwaSpace }>({
  space: async ({}, use) => {
    const space = await startPwaSpace();
    await use(space);
    await space.stop();
  },
});

/** The app paired with a new code of the server: its shell shown. */
async function pair(page: Page, space: PwaSpace): Promise<void> {
  await page.goto(space.url);
  await expect(page.getByRole('heading', { name: 'Appairer ce téléphone' })).toBeVisible();
  await page.getByLabel('Code d’appairage').fill(space.pairCode());
  await page.getByRole('button', { name: 'Appairer', exact: true }).click();
  await expect(page.getByRole('tablist')).toBeVisible({ timeout: 30_000 });
}

/** The phone's authenticator, simulated (Chromium's virtual one, « internal »: the platform's), verifying its user. */
async function authenticator(page: Page): Promise<{ cdp: CDPSession; id: string }> {
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('WebAuthn.enable', { enableUI: false });
  const { authenticatorId } = await cdp.send('WebAuthn.addVirtualAuthenticator', {
    options: {
      protocol: 'ctap2',
      transport: 'internal',
      hasResidentKey: true,
      hasUserVerification: true,
      isUserVerified: true,
      automaticPresenceSimulation: true,
    },
  });
  return { cdp, id: authenticatorId };
}

test('paired by its key with a phone’s scope, its install proposed, reloaded offline on its shell', async ({ page, space }, info) => {
  await page.goto(space.url);
  // Its manifest, its icons; « Installer l'app » once the browser offers it (Android), the note of iOS otherwise.
  const manifest = await page.evaluate(async () => {
    const href = document.querySelector<HTMLLinkElement>('link[rel="manifest"]')!.href;
    return (await fetch(href)).json();
  });
  expect(manifest).toMatchObject({ start_url: '/m/', scope: '/m/', display: 'standalone', name: 'Escouade' });
  expect(manifest.icons.map((i: { purpose: string }) => i.purpose)).toEqual(['any', 'any', 'maskable']);
  if (info.project.name.startsWith('android')) {
    await expect(page.getByRole('button', { name: 'Installer l’app' })).toHaveCount(0);
    await page.evaluate(() => {
      const offer = new Event('beforeinstallprompt', { cancelable: true }) as Event & Record<string, unknown>;
      offer.prompt = async () => void ((window as unknown as { prompted: boolean }).prompted = true);
      offer.userChoice = Promise.resolve({ outcome: 'accepted' });
      window.dispatchEvent(offer);
    });
    await page.getByRole('button', { name: 'Installer l’app' }).click();
    await expect.poll(() => page.evaluate(() => (window as unknown as { prompted?: boolean }).prompted)).toBe(true);
    await expect(page.getByRole('button', { name: 'Installer l’app' })).toHaveCount(0);
  } else {
    await expect(page.getByTestId('pwa-ios-note')).toHaveText('Pour l’installer : Partager › Sur l’écran d’accueil.');
  }
  await expect(page.getByTestId('pwa-limits')).toContainText('Ce qui reste à l’app des stores');

  // A wrong code is refused in its words, and nothing is kept.
  await page.getByLabel('Code d’appairage').fill('ZZZZ-ZZZZ');
  await page.getByRole('button', { name: 'Appairer', exact: true }).click();
  await expect(page.getByRole('alert')).toContainText(/code/i);

  await pair(page, space);
  // The device is a browser's key, a phone's scope; no token anywhere in the page, its key not extractable.
  const devices = JSON.parse(fs.readFileSync(path.join(space.data, 'remote-devices.json'), 'utf8'));
  const list: { scope?: string; browser?: { origin: string } }[] = Array.isArray(devices) ? devices : (devices.devices ?? []);
  const mine = list.find((d) => d.browser);
  expect(mine?.scope).toBe('phone');
  expect(mine?.browser?.origin).toBe(new URL(space.url).origin);
  const kept = await page.evaluate(async () => {
    const db: IDBDatabase = await new Promise((ok, ko) => {
      const r = indexedDB.open('escouade-browser-client');
      r.onsuccess = () => ok(r.result);
      r.onerror = () => ko(r.error);
    });
    const id: { keys: CryptoKeyPair } = await new Promise((ok) => {
      const r = db.transaction('device').objectStore('device').get('phone');
      r.onsuccess = () => ok(r.result);
    });
    return {
      extractable: id.keys.privateKey.extractable,
      storage: JSON.stringify({ ...localStorage }) + JSON.stringify({ ...sessionStorage }) + document.cookie,
    };
  });
  expect(kept.extractable).toBe(false);
  expect(kept.storage).not.toMatch(/token/i);

  // Its service worker, the only one: /m/sw.js of scope /m/, which now holds the page.
  await page.waitForFunction(() => navigator.serviceWorker.controller !== null, null, { timeout: 30_000 });
  const workers = await page.evaluate(async () =>
    (await navigator.serviceWorker.getRegistrations()).map((r) => ({ scope: r.scope, script: r.active?.scriptURL })),
  );
  const origin = new URL(space.url).origin;
  expect(workers).toEqual([{ scope: `${origin}/m/`, script: `${origin}/m/sw.js` }]);
  // Another script cannot be registered from the app (its policy names Escouade's alone).
  const other = await page.evaluate(() =>
    navigator.serviceWorker.register('/m/other.js', { scope: '/m/' }).then(
      () => 'registered',
      (e: Error) => e.name,
    ),
  );
  expect(other).not.toBe('registered');

  // Offline: the page reloaded opens on its shell, says « Hors ligne », and shows what it knew, read only.
  await expect(page.getByRole('tablist')).toBeVisible();
  await page.context().setOffline(true);
  await page.reload();
  await expect(page.getByTestId('pwa-offline')).toHaveText('Hors ligne · le dernier état connu, en lecture seule');
  await expect(page.getByRole('tablist')).toBeVisible();
  // Back online: the band goes, the server is reached again.
  await page.context().setOffline(false);
  await expect(page.getByTestId('pwa-offline')).toHaveCount(0);
});

test('an authorization answered after the lock (WebAuthn, the user verified), refused while not verified', async ({ page, space }) => {
  const { cdp, id } = await authenticator(page);
  await pair(page, space);
  await expect(page.getByTestId('pwa-no-lock')).toHaveCount(0);
  const agent = await agentTold(space, await projectOf(space), 'Lance les tests, permission');
  const status = async () => {
    const g = await space.call<{ agents: { id: string; status: string }[] }>('space_glance', { counts: false });
    return g.agents.find((a) => a.id === agent.id)?.status ?? null;
  };
  const line = page.getByTestId('line').filter({ hasText: 'rm -rf build' });
  await expect(line).toBeVisible({ timeout: 45_000 });
  const head = line.getByTestId('line-head');
  if ((await head.getAttribute('aria-expanded')) !== 'true') await head.click();
  const allow = line.getByRole('button', { name: 'Autoriser' });

  // The authenticator does not verify the user: nothing goes.
  await cdp.send('WebAuthn.setUserVerified', { authenticatorId: id, isUserVerified: false });
  await allow.click();
  await expect(line.getByRole('status')).toHaveText('Verrou annulé : rien n’est parti.');
  expect(await status()).toBe('waiting');

  // Verified: the authorization goes, the agent takes up its work.
  await cdp.send('WebAuthn.setUserVerified', { authenticatorId: id, isUserVerified: true });
  await allow.click();
  await expect.poll(status, { timeout: 30_000 }).not.toBe('waiting');
  const { credentials } = await cdp.send('WebAuthn.getCredentials', { authenticatorId: id });
  expect(credentials.length).toBe(1);
  expect(credentials[0].rpId).toBe('localhost');
});

test('an agent whose account is to sign in again stays in « Agents », with where to sign it in (ESC-7)', async ({ page, space }) => {
  loseSignIn(space);
  await pair(page, space);
  const agent = await agentTold(space, await projectOf(space), 'Bonjour');
  await expect(page.getByRole('tab', { name: 'À toi, 1 en attente' })).toBeVisible({ timeout: 45_000 });
  await page.getByRole('tab', { name: 'Agents' }).click();
  const row = page.getByRole('listitem').filter({ hasText: 'Compte Principal à reconnecter' });
  await expect(row).toContainText('Sur le poste : Réglages de l’espace › Comptes et harness › Se reconnecter');
  const g = await space.call<{ waiting: number; agents: { id: string; status: string; signIn: string | null }[] }>('space_glance', {
    counts: false,
  });
  expect(g.waiting).toBe(1);
  expect(g.agents.find((a) => a.id === agent.id)).toMatchObject({ status: 'waiting', signIn: 'Principal' });
});
