// « Installer un serveur » (EX-4, ESC-878, docs/TEAM-MULTI.md § 13) in the real app, against a fake Coolify
// (`tests/fixtures/fake-coolify.mjs`): the form, a token refused, a deployment that fails and its log, then an execution
// server installed, taken and opened, without a console. What Coolify would run is started here: a real
// `escouade-server` (its debug build) with the variables the fake received, over its own certificate on this computer's
// loopback (`ESCOUADE_SERVER_TEST_OWN_TLS=1`). No real Coolify, fictitious token only; no secret in the app's files.
// Its ports: the worktree's base + 2 and + 3 when given (ESCOUADE_PORT_BASE), else free ones.
//
// With ESCOUADE_E2E_SHOTS=<folder>, the screens are captured there, dark and light, at the window's size.

import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import { startFakeCoolify, TOKEN } from '../fixtures/fake-coolify.mjs';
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

async function freePort(): Promise<number> {
  const s = net.createServer();
  await new Promise<void>((done) => s.listen(0, '127.0.0.1', done));
  const { port } = s.address() as net.AddressInfo;
  await new Promise((done) => s.close(done));
  return port;
}

/** Every file under `dir`, read as text; those the app holds locked are left. */
function written(dir: string): string {
  let out = '';
  for (const e of fs.readdirSync(dir, { withFileTypes: true, recursive: true })) {
    if (!e.isFile()) continue;
    try {
      out += fs.readFileSync(path.join(e.parentPath, e.name), 'latin1');
    } catch {
      /* held by the app */
    }
  }
  return out;
}

test('an execution server installed on Coolify from Réglages › Serveurs, followed, taken and opened', async ({ app }) => {
  test.setTimeout(300_000);
  const { page } = app;
  const base = Number(process.env.ESCOUADE_PORT_BASE ?? 0);
  const port = base ? base + 2 : await freePort();
  const data = path.join(app.root, 'installed-server-data');
  fs.mkdirSync(data);
  fs.copyFileSync(path.join(app.data, 'settings.json'), path.join(data, 'settings.json'));

  let server: BareServer | null = null;
  let claimKey = '';
  let starting: Promise<void> | null = null;
  const coolify = await startFakeCoolify({
    port: base ? base + 3 : 0,
    // Its image is pulled until the server is there.
    scenario: { pulls: 10_000 },
    onStart: (container: { env: Record<string, string>; ports: string[] }) => {
      claimKey = container.env.ESCOUADE_CLAIM_KEY;
      expect(container.ports).toEqual([`${port}:46480`]);
      if (server || starting) return;
      // The variables of the resource, but where it listens: this computer's loopback alone.
      const { ESCOUADE_SERVER_LISTEN: _all, ...env } = container.env;
      starting = startBareServer(
        serverProgram(EXE),
        data,
        { ...process.env, ...env, ESCOUADE_DATA_DIR: data, ESCOUADE_SERVER_TEST_OWN_TLS: '1' },
        port,
      ).then((s) => {
        server = s;
        coolify.set({ pulls: 0 });
      });
    },
  });
  try {
    const settings = await openSettingsPage(page, 'Serveurs');
    await settings.getByTestId('servers-install').click();
    const form = page.getByTestId('install-server');
    await expect(form.getByTestId('install-project')).toHaveValue('Escouade');
    await shot(page, 'installer-vide');
    await form.getByRole('button', { name: 'Serveur d’exécution' }).click();
    await form.getByTestId('install-coolify').fill(coolify.url);
    await form.getByTestId('install-port').fill(String(port));

    // A token refused: said, forgotten.
    await form.getByTestId('install-token').fill('9|mauvaisjetondutest');
    await form.getByTestId('install-go').click();
    await expect(form.getByTestId('install-problem')).toContainText('Coolify refuse ce jeton.', { timeout: 30_000 });
    await expect(form.getByTestId('install-forget-token')).toHaveCount(0);
    await shot(page, 'installer-jeton-refuse');

    // The right one: the steps, without a console, until the server is taken.
    await form.getByTestId('install-token').fill(TOKEN);
    await form.getByTestId('install-go').click();
    const step = (name: string) => form.locator(`[data-step="${name}"]`);
    await expect(form.getByTestId('install-running')).toBeVisible();
    await expect(step('created')).toHaveAttribute('data-state', 'done', { timeout: 30_000 });
    await shot(page, 'installer-etapes');
    const done = form.getByTestId('install-done');
    await expect(done).toContainText('Le serveur est à toi', { timeout: 120_000 });
    for (const s of ['created', 'pulled', 'started', 'reachable', 'taken']) await expect(step(s)).toHaveAttribute('data-state', 'done');
    await shot(page, 'installer-fini');

    // One resource, its claim key locked on Coolify; the token forgotten, no secret in the app's files nor its log.
    expect(coolify.services).toHaveLength(1);
    expect(coolify.services[0].envs.ESCOUADE_CLAIM_KEY.locked).toBe(true);
    expect(claimKey).toMatch(/^[0-9a-f]{64}$/);
    const state = (await page.evaluate(() => (window as any).__TAURI_INTERNALS__.invoke('servers_install_state', {}))) as any;
    expect(state).toMatchObject({ coolify: coolify.url, tokenKept: false });
    const files = written(app.data);
    expect(files).toContain(coolify.url);
    for (const secret of [TOKEN, TOKEN.split('|')[1], claimKey]) {
      expect(JSON.stringify(state)).not.toContain(secret);
      expect(files.includes(secret), 'a secret in the app’s files').toBe(false);
    }

    // In the list, then opened: the window on it, this computer proven by its key.
    await done.getByTestId('install-list').click();
    await expect(page.getByTestId('server-row')).toHaveCount(1);
    await shot(page, 'installer-liste');
    await page.getByTestId('server-row').getByRole('button', { name: 'Ouvrir' }).click();
    await expect(page.getByTestId('title-machine')).toContainText('127.0.0.1', { timeout: 60_000 });
    await expect.poll(() => server!.log(), { timeout: 30_000 }).toMatch(/of a key \(https\)/);
  } finally {
    await (starting as Promise<void> | null)?.catch(() => {});
    await (server as BareServer | null)?.stop();
    await coolify.close();
  }
});

test('a domain taken, a deployment that fails with the end of its log; without Coolify, this computer’s two lines', async ({ app }) => {
  test.setTimeout(180_000);
  const { page } = app;
  const base = Number(process.env.ESCOUADE_PORT_BASE ?? 0);
  const coolify = await startFakeCoolify({
    port: base ? base + 3 : 0,
    scenario: {
      pulls: 1,
      taken: { 'team.acme.test': 'Site vitrine' },
      outcome: 'restarting:unhealthy',
      log: `Escouade, serveur d’équipe\njeton ${TOKEN}\nLe dossier des données est en lecture seule : /data`,
    },
  });
  try {
    const settings = await openSettingsPage(page, 'Serveurs');
    await settings.getByTestId('servers-install').click();
    const form = page.getByTestId('install-server');
    await form.getByTestId('install-coolify').fill(coolify.url);
    await form.getByTestId('install-token').fill(TOKEN);
    await form.getByTestId('install-domain').fill('team.acme.test');
    await form.getByTestId('install-go').click();
    const problem = form.getByTestId('install-problem');
    await expect(problem).toContainText('team.acme.test est déjà pris', { timeout: 30_000 });
    await expect(problem).toContainText('Site vitrine');
    await shot(page, 'installer-domaine-pris');

    // Without a domain: created, pulled, and it does not hold.
    await form.getByTestId('install-domain').fill('');
    await form.getByTestId('install-port').fill(String(base ? base + 2 : await freePort()));
    await form.getByTestId('install-go').click();
    await expect(problem).toContainText('Le serveur n’a pas démarré.', { timeout: 90_000 });
    await expect(form.getByTestId('install-log')).toContainText('Le dossier des données est en lecture seule : /data');
    await expect(form.getByTestId('install-log')).not.toContainText(TOKEN.split('|')[1]);
    await expect(form.locator('[data-step="started"]')).toHaveAttribute('data-state', 'failed');
    await shot(page, 'installer-rate');

    // The manual case: two lines, the key masked, the log's code; no SSH.
    await form.getByText('Pas de Coolify ?').click();
    const manual = form.getByTestId('install-manual');
    await expect(manual.getByTestId('claim-owner-line')).toContainText('ESCOUADE_OWNER=escouade-owner:ed25519:');
    await expect(manual.getByTestId('claim-key-line')).toHaveText('ESCOUADE_CLAIM_KEY=••••••••••••••••');
    await expect(manual).toContainText('code de prise');
    await expect(form).not.toContainText(/ssh/i);
    await manual.scrollIntoViewIfNeeded();
    await shot(page, 'installer-sans-coolify');

    // « Oublier le jeton »: kept since the refusal was not the token's.
    await form.getByTestId('install-forget-token').click();
    await expect(form.getByTestId('install-forget-token')).toHaveCount(0);
  } finally {
    await coolify.close();
  }
});
