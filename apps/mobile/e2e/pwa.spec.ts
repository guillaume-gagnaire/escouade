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

/**
 * The browser's push service stood in for (ESC-6): Playwright's Chromium has no key of Google's push service (FCM), so
 * `PushManager.subscribe` cannot reach it. The page's `PushManager` gives a subscription of its own, kept across
 * reloads: an endpoint of FCM's form, a real P-256 key and authentication secret, made in the page. Everything else is
 * the app's, the server's and the service worker's own; what a real push service and phone do is the user's trial.
 */
async function standInPushService(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const KEPT = 'e2e-push-subscription';
    const enc = (b: ArrayBuffer | Uint8Array) =>
      btoa(String.fromCharCode(...new Uint8Array(b instanceof Uint8Array ? b : new Uint8Array(b))))
        .replace(/\+/g, '-')
        .replace(/\//g, '_')
        .replace(/=+$/, '');
    const dec = (s: string) => Uint8Array.from(atob(s.replace(/-/g, '+').replace(/_/g, '/')), (c) => c.charCodeAt(0));
    const w = window as unknown as Record<string, unknown>;
    const made = (k: { endpoint: string; p256dh: string; auth: string; key: string }) => ({
      endpoint: k.endpoint,
      options: { applicationServerKey: dec(k.key).buffer, userVisibleOnly: true },
      toJSON: () => ({ endpoint: k.endpoint, keys: { p256dh: k.p256dh, auth: k.auth } }),
      unsubscribe: async () => {
        localStorage.removeItem(KEPT);
        w.e2eUnsubscribed = true;
        return true;
      },
    });
    // A phone's browser that was never asked says `default` (headless Chromium says `denied`): the page's permission is
    // that of a fresh browser, granted at its request (the test grants Chromium's own to the worker).
    const ASKED = 'e2e-permission';
    Object.defineProperty(Notification, 'permission', {
      configurable: true,
      get: () => (localStorage.getItem(ASKED) as NotificationPermission | null) ?? 'default',
    });
    Notification.requestPermission = async () => {
      w.e2eAsked = ((w.e2eAsked as number | undefined) ?? 0) + 1;
      localStorage.setItem(ASKED, 'granted');
      return 'granted';
    };
    PushManager.prototype.getSubscription = async function () {
      const kept = localStorage.getItem(KEPT);
      return (kept ? made(JSON.parse(kept)) : null) as unknown as PushSubscription;
    };
    PushManager.prototype.subscribe = async function (o?: PushSubscriptionOptionsInit) {
      const pair = await crypto.subtle.generateKey({ name: 'ECDH', namedCurve: 'P-256' }, true, ['deriveBits']);
      const raw = await crypto.subtle.exportKey('raw', pair.publicKey);
      const key = new Uint8Array(o!.applicationServerKey as Uint8Array);
      w.e2eSubscribed = { userVisibleOnly: o!.userVisibleOnly, keyLength: key.length, permission: Notification.permission };
      const k = {
        endpoint: 'https://fcm.googleapis.com/fcm/send/e2e-' + Math.random().toString(36).slice(2),
        p256dh: enc(raw),
        auth: enc(crypto.getRandomValues(new Uint8Array(16))),
        key: enc(key),
      };
      localStorage.setItem(KEPT, JSON.stringify(k));
      return made(k) as unknown as PushSubscription;
    };
  });
}

test('its notifications by Web Push: after the gesture and the permission, kept with the device, gone with it', async ({
  page,
  space,
}, info) => {
  const origin = new URL(space.url).origin;
  // Chromium's own permission, for its worker to show (the page sees a fresh browser's: standInPushService).
  await page.context().grantPermissions(['notifications']);
  await standInPushService(page);
  await pair(page, space);
  // The server, its notifications and its install: in « Réglages » (ESC-835).
  await page.getByRole('tablist').getByRole('tab', { name: 'Réglages' }).click();
  await expect(page.getByRole('heading', { name: 'Serveur' })).toBeVisible();
  const card = page.getByTestId('pwa-push');
  await expect(card).toBeVisible();
  await expect(page.getByTestId('pwa-limits')).toContainText('Les notifications sur iPhone tant que l’app n’est pas installée');

  if (info.project.name.startsWith('ios')) {
    // An iPhone's tab of Safari: Web Push only for the app installed on the Home Screen (iOS 16.4+), said in place of
    // the button.
    await expect(card).toHaveAttribute('data-status', 'ios-install');
    await expect(page.getByTestId('pwa-push-ios')).toContainText('iOS 16.4 ou plus');
    await expect(card.getByRole('button', { name: 'Activer les notifications' })).toHaveCount(0);
    return;
  }

  // Nothing asked, nothing subscribed before the gesture.
  await expect(card).toHaveAttribute('data-status', 'off');
  expect(await page.evaluate(() => (window as unknown as { e2eSubscribed?: unknown }).e2eSubscribed)).toBeUndefined();
  expect(await page.evaluate(() => (window as unknown as { e2eAsked?: number }).e2eAsked)).toBeUndefined();
  const secrets = () => JSON.stringify(JSON.parse(fs.readFileSync(path.join(space.data, 'secrets.json'), 'utf8')));
  const devices = JSON.parse(fs.readFileSync(path.join(space.data, 'remote-devices.json'), 'utf8'));
  const list: { id: string; browser?: unknown }[] = Array.isArray(devices) ? devices : (devices.devices ?? []);
  const device = list.find((d) => d.browser)!.id;
  // The VAPID key was made at the server's first start, kept with its secrets, never in its log.
  const vapid = JSON.parse(fs.readFileSync(path.join(space.data, 'secrets.json'), 'utf8'));
  const flat = JSON.stringify(vapid);
  expect(flat).toContain('remote-vapid-key');
  expect(flat).not.toContain(`remote-device-push-${device}`);
  const vapidValue = /"remote-vapid-key"\s*:\s*"([^"]+)"/.exec(flat)?.[1];
  expect(vapidValue).toBeTruthy();
  expect(space.server.log()).not.toContain(vapidValue!);

  // The gesture: the permission granted, the browser subscribed with the server's key, the server told.
  await card.getByRole('button', { name: 'Activer les notifications' }).click();
  await expect(card).toHaveAttribute('data-status', 'on');
  await expect(card).toContainText('Activées sur ce téléphone.');
  expect(await page.evaluate(() => (window as unknown as { e2eSubscribed: unknown }).e2eSubscribed)).toEqual({
    userVisibleOnly: true,
    keyLength: 65,
    permission: 'granted',
  });
  // Asked once, at the gesture.
  expect(await page.evaluate(() => (window as unknown as { e2eAsked?: number }).e2eAsked)).toBe(1);
  await expect.poll(secrets).toContain(`remote-device-push-${device}`);
  expect(secrets()).toContain('https://fcm.googleapis.com/fcm/send/e2e-');
  // Read again after a reload: on, the server keeping this browser's endpoint.
  await page.reload();
  await expect(page.getByRole('tablist')).toBeVisible({ timeout: 30_000 });
  await page.getByRole('tablist').getByRole('tab', { name: 'Réglages' }).click();
  await expect(page.getByTestId('pwa-push')).toHaveAttribute('data-status', 'on');

  // The service worker, still the only one of the origin, takes a push it is given (Chromium's own delivery, by CDP:
  // what the push service would bring once decrypted) and asks to show it, its target by ids alone. Headless Chromium
  // refuses every notification whatever its permission (« No notification permission has been granted »): what the
  // worker asks of `showNotification` is recorded in the worker itself; the display is Vitest's and the phone's trial.
  await page.waitForFunction(() => navigator.serviceWorker.controller !== null, null, { timeout: 30_000 });
  const workers = await page.evaluate(async () => (await navigator.serviceWorker.getRegistrations()).map((r) => r.active?.scriptURL));
  expect(workers).toEqual([`${origin}/m/sw.js`]);
  const worker = page
    .context()
    .serviceWorkers()
    .find((w) => w.url() === `${origin}/m/sw.js`)!;
  expect(worker).toBeTruthy();
  await worker.evaluate(() => {
    // The worker's global (the DOM's types know no ServiceWorkerGlobalScope).
    const scope = self as unknown as { registration: ServiceWorkerRegistration; e2eShown: unknown[] };
    scope.e2eShown = [];
    scope.registration.showNotification = async (title: string, options?: NotificationOptions) => {
      scope.e2eShown.push({ title, body: options?.body, tag: options?.tag, data: options?.data });
    };
  });
  const cdp = await page.context().newCDPSession(page);
  const registered = new Promise<string>((resolve) =>
    cdp.on(
      'ServiceWorker.workerRegistrationUpdated',
      (e: { registrations: { registrationId: string; scopeURL: string; isDeleted: boolean }[] }) => {
        const mine = e.registrations.find((r) => r.scopeURL === `${origin}/m/` && !r.isDeleted);
        if (mine) resolve(mine.registrationId);
      },
    ),
  );
  await cdp.send('ServiceWorker.enable');
  const registrationId = await registered;
  await cdp.send('ServiceWorker.deliverPushMessage', {
    origin,
    registrationId,
    data: JSON.stringify({
      v: 1,
      kind: 'question',
      title: 'Un agent attend ta réponse',
      body: 'Démo · tests-e2e',
      target: { open: 'agent', projectId: 'p1', agentId: 'a1' },
      at: Date.now(),
    }),
  });
  const shown = () => worker.evaluate(() => (self as unknown as { e2eShown: unknown[] }).e2eShown);
  await expect.poll(shown, { timeout: 15_000 }).toEqual([
    {
      title: 'Un agent attend ta réponse',
      body: 'Démo · tests-e2e',
      tag: 'agent-a1',
      data: { target: { open: 'agent', projectId: 'p1', agentId: 'a1' } },
    },
  ]);

  // Revoked on the server: its subscription goes with it; the app, refused, drops the browser's and pairs again.
  space.revoke(device);
  expect(secrets()).not.toContain(`remote-device-push-${device}`);
  expect(secrets()).not.toContain('fcm.googleapis.com');
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Appairer ce téléphone' })).toBeVisible({ timeout: 30_000 });
  await expect.poll(() => page.evaluate(() => localStorage.getItem('e2e-push-subscription'))).toBeNull();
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
