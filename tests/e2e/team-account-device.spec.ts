// « Ajouter un appareil à mon compte » (MT-8, ESC-909) on the real app, two clients at the same time against a real
// `escouade-team-server` started by the test: the laptop shows the code, the phone types it, and the same six words are
// on both screens. « Les mots diffèrent »: the new device is out of the account, the laptop says so. Again with the
// server stopped: the laptop says it is still to do, under the server too, and does it once the server is back. Then
// the words are the same, and the device is in. With `ESCOUADE_TEAM_SHOTS=<folder>`, the screens are kept there.
//
// Its server's port: the worktree's `ESCOUADE_PORT_BASE` + 6, else one the system gives. The second app's DevTools port:
// `ESCOUADE_E2E_SECOND_CDP_PORT`, else the first one's + 1.

import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Locator, Page } from '@playwright/test';
import { expect, test } from './fixture';
import { hasTestTeam } from './team-server-bin';
import { openServers, teamServer } from './team-window';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const SERVER = path.join(ROOT, 'src-tauri', 'target', 'debug', `escouade-team-server${process.platform === 'win32' ? '.exe' : ''}`);
const SHOTS = process.env.ESCOUADE_TEAM_SHOTS;

let server: ChildProcess | null = null;
let host = '';
let token = '';
let dir = '';

async function freePort(): Promise<number> {
  const base = Number(process.env.ESCOUADE_PORT_BASE ?? 0);
  if (base) return base + 6;
  return new Promise((resolve) => {
    const s = net.createServer();
    s.listen(0, '127.0.0.1', () => {
      const port = (s.address() as net.AddressInfo).port;
      s.close(() => resolve(port));
    });
  });
}

async function startServer() {
  // Two apps on one address, read every 800 ms: its rate by address scaled as that cadence (team-board.spec.ts).
  server = spawn(SERVER, ['serve', '--data', dir, '--listen', host], {
    stdio: 'ignore',
    env: { ...process.env, ESCOUADE_TEAM_TEST_ADDRESS_RATE: '600/2400' },
  });
  for (let i = 0; i < 100; i++) {
    try {
      if ((await fetch(`http://${host}/healthz`)).ok) return;
    } catch {
      // not yet
    }
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`escouade-team-server did not answer on ${host}`);
}

async function stopServer() {
  if (!server?.pid) return;
  const gone = new Promise((r) => server!.once('exit', r));
  server.kill();
  await Promise.race([gone, new Promise((r) => setTimeout(r, 5000))]);
  server = null;
}

test.beforeAll(async () => {
  test.setTimeout(600_000);
  if (!hasTestTeam(SERVER)) {
    execFileSync('cargo', ['build', '-p', 'escouade-team-server', '--features', 'test-support'], {
      cwd: path.join(ROOT, 'src-tauri'),
      stdio: 'inherit',
    });
  }
  dir = fs.mkdtempSync(path.join(process.env.TEMP ?? process.env.TMPDIR ?? '/tmp', 'team-account-'));
  const out = execFileSync(SERVER, ['test-team', '--data', dir], { encoding: 'utf8' });
  token = /^\s{4}(\S+)\s*$/m.exec(out)![1];
  host = `127.0.0.1:${await freePort()}`;
  await startServer();
});

test.afterAll(async () => {
  await stopServer();
  if (dir) fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
});

test.use({ appEnv: { ESCOUADE_TEAMS_EVERY_MS: '800' } });

/** A command of the backend, as the window calls it. */
function ipc<T>(page: Page, cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  return page.evaluate(
    ([c, a]) =>
      (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__.invoke(
        c as string,
        a,
      ),
    [cmd, args] as const,
  ) as Promise<T>;
}

async function shoot(page: Page, name: string) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  for (const t of ['dark', 'light'] as const) {
    await page.evaluate((t) => {
      document.documentElement.dataset.theme = t;
      document.documentElement.style.colorScheme = t;
    }, t);
    await page.waitForTimeout(150);
    await page.screenshot({ path: path.join(SHOTS, `${name}-${t}.png`), animations: 'disabled' });
  }
  await page.evaluate(() => (document.documentElement.dataset.theme = 'dark'));
}

const devices = async (page: Page) => (await ipc<{ devices: string[] }>(page, 'team_server_account', { server: host })).devices.length;

test('a device added to the account and refused leaves it, also when the server is mute; admitted, it is in', async ({ app }) => {
  test.setTimeout(300_000);
  const laptop = app.page;
  await laptop.setViewportSize({ width: 1024, height: 728 });
  await ipc(laptop, 'team_create', { server: host, token, name: 'ACME', escrowPublic: null, escrowHolder: null });
  const phoneData = path.join(app.root, 'phone-data');
  fs.mkdirSync(phoneData);
  fs.writeFileSync(path.join(phoneData, 'settings.json'), fs.readFileSync(path.join(app.data, 'settings.json')));
  const phone = await app.second(phoneData);
  await phone.setViewportSize({ width: 1024, height: 728 });

  const settings = await openServers(laptop);
  const pairing = settings.getByTestId('team-account-pairing');
  const theirs = await openServers(phone);
  const form = theirs.getByTestId('team-account-join');
  await theirs.getByText('Rejoindre mon compte par un code').click();

  /** The code shown, typed on the phone, the same six words on both screens. */
  const toTheWords = async (): Promise<Locator> => {
    await teamServer(settings, host)
      .getByRole('button', { name: `Plus d’actions pour ${host}` })
      .click();
    await laptop.getByRole('menuitem', { name: 'Ajouter un appareil à mon compte' }).click();
    const code = pairing.getByTestId('team-account-code');
    await expect(code).toHaveText(/^[0-9A-Z]{5}-[0-9A-Z]{5}$/, { timeout: 30_000 });
    await form.getByLabel('Adresse du serveur').fill(`http://${host}`);
    await form.getByLabel('Code', { exact: true }).fill((await code.textContent())!);
    await form.getByRole('button', { name: 'Rejoindre' }).click();
    const words = pairing.getByTestId('team-account-words').getByRole('listitem');
    await expect(words).toHaveCount(6, { timeout: 60_000 });
    const here = await words.allTextContents();
    await expect(form.getByTestId('team-account-joined').getByRole('listitem')).toHaveText(here, { timeout: 30_000 });
    // It is in the account, and waits: no right until the words are compared.
    expect((await ipc<{ pending: string[] }>(laptop, 'team_server_account', { server: host })).pending).toHaveLength(1);
    return pairing;
  };
  /** The phone, refused, forgets the server to ask again. */
  const phoneForgets = () => ipc(phone, 'team_forget_server', { server: host });

  await toTheWords();
  await shoot(laptop, 'compte-mots');
  await pairing.getByRole('button', { name: 'Les mots diffèrent' }).click();
  await expect(pairing.getByTestId('team-account-refused')).toContainText('l’appareil est sorti de ton compte', { timeout: 30_000 });
  await shoot(laptop, 'compte-refuse');
  expect(await devices(laptop)).toBe(1);
  await expect(ipc(phone, 'team_server_account', { server: host })).rejects.toThrow();
  await pairing.getByRole('button', { name: 'Fermer' }).click();
  await phoneForgets();

  // The server mute: said, still to do; done once it is back.
  await toTheWords();
  await stopServer();
  await pairing.getByRole('button', { name: 'Les mots diffèrent' }).click();
  await expect(pairing.getByTestId('team-account-owed')).toContainText('n’est pas encore sorti de ton compte', { timeout: 60_000 });
  const owed = teamServer(settings, host).getByTestId('account-owed');
  await expect(owed).toContainText('Un appareil refusé reste à sortir de ton compte', { timeout: 30_000 });
  await shoot(laptop, 'compte-a-revoquer');
  await pairing.getByRole('button', { name: 'Fermer' }).click();
  await startServer();
  await expect(owed).toHaveCount(0, { timeout: 60_000 });
  expect(await devices(laptop)).toBe(1);
  await phoneForgets();

  // The same words: in.
  await toTheWords();
  await pairing.getByTestId('team-account-admit').click();
  await expect(pairing.getByTestId('team-account-admitted')).toContainText('Le nouvel appareil est dans ton équipe', { timeout: 30_000 });
  expect(await devices(laptop)).toBe(2);
  await expect.poll(async () => (await ipc<{ joined: boolean }[]>(phone, 'team_list'))[0]?.joined, { timeout: 60_000 }).toBe(true);

  // The keychain keeps nothing of the test.
  await phoneForgets();
  await ipc(laptop, 'team_forget_server', { server: host });
});
