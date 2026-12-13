// An execution server added by its https address and opened (EX-3, ESC-875, docs/TEAM-MULTI.md § 4.5 and § 12.5): no
// SSH, no fake `ssh`. A real `escouade-server` (its debug build) serves its own certificate on this computer's loopback
// (`ESCOUADE_SERVER_TEST_OWN_TLS=1`, as on a host, without listening elsewhere), installed with this computer's key
// (`ESCOUADE_OWNER`) and its claim key. Réglages › Serveurs › « Ajouter un serveur »: its https address, recognized; « Ce
// serveur t'attend », « Prendre le serveur », « Ouvrir l'espace »: the window on it through the door of the core, this
// computer proven by its key. Then « Renouveler le certificat » from the space's Réglages › Général. Its port: the
// worktree's base + 2 when given (ESCOUADE_PORT_BASE), else a free one.
//
// With ESCOUADE_E2E_SHOTS=<folder>, the screens are captured there, dark and light, at the window's size.

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import { expect, openSettingsPage, test } from './fixture';
import { serverProgram, startBareServer, type BareServer } from './server';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const EXT = process.platform === 'win32' ? '.exe' : '';
const EXE = process.env.ESCOUADE_E2E_EXE ?? path.join(ROOT, 'src-tauri', 'target', 'debug', `escouade${EXT}`);
const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const SIZE = process.env.ESCOUADE_E2E_VIEWPORT ? `-${process.env.ESCOUADE_E2E_VIEWPORT.split('x')[0]}` : '';

async function shot(page: Page, name: string) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  for (const theme of ['dark', 'light']) {
    await page.evaluate((th) => (document.documentElement.dataset.theme = th), theme);
    await page.waitForTimeout(150);
    await page.screenshot({ path: path.join(SHOTS, `${name}${theme === 'light' ? '-clair' : ''}${SIZE}.png`), animations: 'disabled' });
  }
  await page.evaluate(() => delete document.documentElement.dataset.theme);
}

test('an execution server added by its https address, taken by this computer’s key, opened, its certificate renewed', async ({ app }) => {
  test.setTimeout(300_000);
  const { page } = app;
  // This computer's two lines, as « Ajouter un serveur » gives them (fictitious keys of this run, never a real one).
  const lines = (await page.evaluate(() => (window as any).__TAURI_INTERNALS__.invoke('servers_claim_lines', {}))) as {
    owner: string;
    claimKey: string;
  };
  expect(lines.owner).toMatch(/^escouade-owner:ed25519:/);

  const data = path.join(app.root, 'run-server-data');
  fs.mkdirSync(data);
  fs.copyFileSync(path.join(app.data, 'settings.json'), path.join(data, 'settings.json'));
  const base = Number(process.env.ESCOUADE_PORT_BASE ?? 0);
  let server: BareServer | null = null;
  try {
    server = await startBareServer(
      serverProgram(EXE),
      data,
      {
        ...process.env,
        ESCOUADE_DATA_DIR: data,
        ESCOUADE_SERVER_TEST_OWN_TLS: '1',
        ESCOUADE_TLS_NAMES: '127.0.0.1',
        ESCOUADE_OWNER: lines.owner,
        ESCOUADE_CLAIM_KEY: lines.claimKey,
      },
      base ? base + 2 : 0,
    );
    // Its own certificate, served in https on the loopback.
    expect(server.log()).toMatch(/ready: remote API on wss:\/\/127\.0\.0\.1:\d+\//);
    const url = `https://127.0.0.1:${server.port}`;

    // « Ajouter un serveur »: its https address, recognized as an execution server that waits for this computer.
    const settings = await openSettingsPage(page, 'Serveurs');
    await settings.getByTestId('servers-connect').click();
    const add = page.getByTestId('add-server');
    await add.getByRole('textbox', { name: 'Adresse du serveur' }).fill(url);
    await add.getByTestId('add-server-submit').click();
    const kind = add.getByTestId('add-server-kind');
    await expect(kind).toHaveAttribute('data-kind', 'run', { timeout: 30_000 });
    await expect(kind).toContainText('son propre certificat');
    const waits = add.getByTestId('claim-waits');
    await expect(waits).toContainText('Ce serveur t’attend');
    await waits.getByRole('textbox', { name: 'Nom de l’espace' }).fill('Coolify');
    await shot(page, 'https-attend');
    await add.getByTestId('claim-go').click();

    // Taken: this computer's key, no token; the certificate pinned (proved by the claim key).
    const done = add.getByTestId('claim-done');
    await expect(done).toContainText('Le serveur est à toi', { timeout: 60_000 });
    await expect(done).toContainText('aucun jeton ne passe sur le réseau');
    await expect(done).toContainText('le certificat du serveur est épinglé');
    await shot(page, 'https-pris');
    const view = (await page.evaluate(() => (window as any).__TAURI_INTERNALS__.invoke('servers_view', {}))) as any;
    expect(view.servers).toHaveLength(1);
    expect(view.servers[0]).toMatchObject({ name: 'Coolify', address: url, https: { url } });
    expect(view.servers[0].https.deviceId).toBeTruthy();
    // No SSH run, no SSH host kept.
    expect(view.servers[0].dest).toBeUndefined();

    // « Ouvrir l'espace »: the window on it, through the door of the core.
    await add.getByTestId('claim-open').click();
    await expect(page.getByTestId('title-machine')).toContainText('Coolify', { timeout: 60_000 });
    const link = (await page.evaluate(() => (window as any).__TAURI_INTERNALS__.invoke('server_link', {}))) as any;
    expect(link.url).toMatch(/^ws:\/\/127\.0\.0\.1:\d+\/remote$/);
    expect(link.tunnel).toMatchObject({ state: 'up' });
    // On the server, the device is this computer's key, seen just now.
    await expect.poll(() => server!.log(), { timeout: 30_000 }).toMatch(/of a key \(https\)/);
    await shot(page, 'https-ouvert');

    // « Renouveler le certificat » from the space's Réglages › Général: the rotation signed, followed here.
    const general = await openSettingsPage(page, 'Général');
    const card = general.getByTestId('server-certificate');
    await expect(card).toBeVisible({ timeout: 30_000 });
    const before = (await card.getByTestId('server-certificate-fingerprint').textContent())?.trim();
    expect(before).toBeTruthy();
    await card.getByTestId('server-certificate-renew').click();
    await card.getByTestId('server-certificate-confirm').click();
    await expect(card.getByTestId('server-certificate-renewed')).toBeVisible({ timeout: 30_000 });
    await expect(card.getByTestId('server-certificate-fingerprint')).not.toHaveText(before!);
    await shot(page, 'https-certificat');
    // The space still opens on the new certificate.
    const again = (await page.evaluate(
      (id) => (window as any).__TAURI_INTERNALS__.invoke('server_open', { id }),
      link.server.id as string,
    )) as any;
    expect(again).toMatchObject({ outcome: 'ok' });
  } finally {
    await server?.stop();
  }
});
