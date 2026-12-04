// The team's thread and its screen « Overseer d'équipe » (OE-4) on the real app: two clients (Alice the administrator,
// Bob a member) and a machine of the team (a real `escouade-server`, entered by `escouade-server team pair` under the
// role of service, the fake `claude` as its harness), against a real `escouade-team-server` started by the test. Alice
// switches the team's Overseer on from her screen, on the machine, with no gesture on it; Bob asks in the thread and the
// Overseer answers there; Alice gives an instruction, which Bob sees with its author but may neither withdraw nor give:
// his is refused, and the Overseer says so. Bob may not switch it either.
//
// Ports, the worktree's range when the run has one (`ESCOUADE_PORT_BASE`): the team server on + 6, the machine's API on
// + 7; the specs run one at a time. ESCOUADE_E2E_SHOTS=<folder> keeps the screenshots of the screen, light and dark, at
// 1440×900 and 1024×728.

import { execFile, execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Locator, Page } from '@playwright/test';
import { expect, openSettingsPage, test } from './fixture';
import { startBareServer, serverProgram, type BareServer } from './server';
import { letIn } from './team-admit';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const DEBUG = path.join(ROOT, 'src-tauri', 'target', 'debug');
const EXT = process.platform === 'win32' ? '.exe' : '';
const TEAM_SERVER = path.join(DEBUG, `escouade-team-server${EXT}`);
const EXE = process.env.ESCOUADE_E2E_EXE ?? path.join(DEBUG, `escouade${EXT}`);
const MACHINE = serverProgram(EXE);

// Alice's settings, copied for the machine: the MCP server on (its Overseer drives Escouade by it).
const ALICE = { userName: 'Alice Martin', userId: 'a91f03c2', nameAsked: true, mcpEnabled: true };

let server: ChildProcess | null = null;
let host = '';
let token = '';
let dir = '';

const base = Number(process.env.ESCOUADE_PORT_BASE ?? 0);

async function freePort(): Promise<number> {
  return new Promise((resolve) => {
    const s = net.createServer();
    s.listen(0, '127.0.0.1', () => {
      const port = (s.address() as net.AddressInfo).port;
      s.close(() => resolve(port));
    });
  });
}

async function startServer() {
  server = spawn(TEAM_SERVER, ['serve', '--data', dir, '--listen', host], {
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
  if (process.platform === 'win32') {
    try {
      execFileSync('taskkill', ['/PID', String(server.pid), '/T', '/F'], { stdio: 'ignore' });
    } catch {
      // already gone
    }
  } else server.kill();
  await Promise.race([gone, new Promise((r) => setTimeout(r, 5000))]);
  server = null;
}

test.beforeAll(async () => {
  test.setTimeout(900_000);
  if (!fs.existsSync(TEAM_SERVER)) {
    execFileSync('cargo', ['build', '-p', 'escouade-team-server'], { cwd: path.join(ROOT, 'src-tauri'), stdio: 'inherit' });
  }
  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'team-overseer-thread-'));
  const out = execFileSync(TEAM_SERVER, ['init', '--data', dir], { encoding: 'utf8' });
  token = /^\s{4}(\S+)\s*$/m.exec(out)![1];
  host = `127.0.0.1:${base ? base + 6 : await freePort()}`;
  await startServer();
});

test.afterAll(async () => {
  await stopServer();
  if (dir) fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
});

// The team read every 3 s on the clients (the server's 20 requests a second by device: three devices on 127.0.0.1).
test.use({
  preStart: { run: () => ALICE },
  appEnv: { ESCOUADE_TEAMS_EVERY_MS: '3000' },
});

const SHOTS = process.env.ESCOUADE_E2E_SHOTS;

/** The screen at 1440×900 and 1024×728, light and dark. */
async function shots(page: Page, name: string) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  const before = page.viewportSize();
  for (const [w, h] of [
    [1440, 900],
    [1024, 728],
  ] as const) {
    await page.setViewportSize({ width: w, height: h });
    for (const t of ['light', 'dark'] as const) {
      await page.evaluate((t) => {
        document.documentElement.dataset.theme = t;
        document.documentElement.style.colorScheme = t;
      }, t);
      await page.waitForTimeout(300);
      await page.screenshot({ path: path.join(SHOTS, `${name}-${w}x${h}-${t}.png`), animations: 'disabled' });
    }
  }
  await page.evaluate(() => {
    delete document.documentElement.dataset.theme;
    document.documentElement.style.colorScheme = '';
  });
  if (before) await page.setViewportSize(before);
}

/** A command of the backend, as the window calls it; again a moment later when the server asked to wait (429). */
async function ipc<T>(page: Page, cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  for (let i = 0; ; i++) {
    try {
      return (await page.evaluate(
        ([c, a]) =>
          (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__.invoke(
            c as string,
            a,
          ),
        [cmd, args] as const,
      )) as T;
    } catch (e) {
      if (i >= 10 || !String(e).includes('429')) throw e;
      await new Promise((r) => setTimeout(r, 2000));
    }
  }
}

/** A program run to its end without holding the test's loop (a window steps the pairing meanwhile): its output. */
function run(program: string, args: string[], env: NodeJS.ProcessEnv): Promise<{ code: number; out: string }> {
  return new Promise((resolve) => {
    execFile(program, args, { env, encoding: 'utf8', timeout: 120_000 }, (e, stdout, stderr) =>
      resolve({ code: e ? ((e as { code?: number }).code ?? 1) : 0, out: `${stdout}${stderr}` }),
    );
  });
}

/** The screen « Overseer d'équipe » of the team ACME, from Réglages › Avancé › Équipes. */
async function openOverseer(page: Page): Promise<Locator> {
  await page.getByRole('button', { name: 'Réglages (Ctrl+,)' }).click();
  const settings = page.getByRole('dialog', { name: 'Réglages' });
  await openSettingsPage(settings, 'Avancé');
  await settings.getByRole('button', { name: 'Ouvrir les équipes…' }).click();
  const teams = page.getByRole('dialog', { name: 'Équipes' });
  await teams.getByRole('region', { name: 'ACME' }).getByRole('button', { name: 'Overseer d’équipe', exact: true }).click();
  const screen = page.getByTestId('team-overseer');
  await expect(screen).toBeVisible();
  return screen;
}

async function say(screen: Locator, words: string) {
  await screen.getByTestId('team-overseer-input').fill(words);
  await screen.getByRole('button', { name: 'Envoyer' }).click();
  await expect(screen.getByTestId('team-overseer-input')).toHaveValue('', { timeout: 30_000 });
}

/** The Overseer's answer that holds `words`, in the thread. */
const answer = (screen: Locator, words: string | RegExp) =>
  screen.getByTestId('team-overseer-line').filter({ hasText: 'Overseer · build-1' }).filter({ hasText: words });

test('an administrator switches the team’s Overseer on from its screen; a member asks; only an administrator gives an instruction', async ({
  app,
}) => {
  test.setTimeout(600_000);
  const alice = app.page;
  let machine: BareServer | null = null;
  try {
    // Alice makes the team.
    const created = await ipc<{ team: { id: string } }>(alice, 'team_create', {
      server: host,
      token,
      name: 'ACME',
      escrowPublic: null,
      escrowHolder: null,
    });
    const team = created.team.id;

    // The machine: a real escouade-server on a data folder of its own (Alice's settings: the fake `claude`), entered by
    // `team pair` under the role of service. Its team's Overseer stays off in its setting: the screen switches it on.
    const machineData = path.join(app.root, 'machine-data');
    fs.mkdirSync(machineData);
    const settings = JSON.parse(fs.readFileSync(path.join(app.data, 'settings.json'), 'utf8'));
    fs.writeFileSync(path.join(machineData, 'settings.json'), JSON.stringify({ ...settings, userName: 'build-1', userId: '7c1e4b20' }));
    const env: NodeJS.ProcessEnv = {
      ...process.env,
      ESCOUADE_DATA_DIR: machineData,
      ESCOUADE_TEAMS_EVERY_MS: '3000',
      ESCOUADE_TEAM_OVERSEER_EVERY_MS: '1000',
      // The escouade-server of a debug build with the desktop feature (cargo build's): a machine of the team by this.
      ESCOUADE_TEAM_MACHINE: '1',
    };
    machine = await startBareServer(MACHINE, machineData, env, base ? base + 7 : 0);
    const pairing = await ipc<{ code: string }>(alice, 'team_pair_start', { team, service: true });
    const typed = run(MACHINE, ['team', 'pair', host, pairing.code, '--data-dir', machineData], env);
    let ended: { code: number; out: string } | null = null;
    void typed.then((a) => (ended = a));
    await expect
      .poll(
        async () => {
          const end = ended as { code: number; out: string } | null;
          if (end) return end.code === 0 ? 'sent' : `the command ended: ${JSON.stringify(end)}\n${machine!.log().slice(-3000)}`;
          const s = await ipc<{ state: string }>(alice, 'team_pair_step', { team }).catch((e) => ({ state: `gone: ${e}` }));
          return s.state === 'sent' || s.state.startsWith('gone') ? 'sent' : `${s.state}\n${machine!.log().slice(-3000)}`;
        },
        { timeout: 60_000, intervals: [500] },
      )
      .toBe('sent');
    const paired = await typed;
    expect(paired.code, paired.out).toBe(0);
    const line = paired.out.split('\n').find((l) => /six/i.test(l)) ?? '';
    const words = line
      .slice(line.lastIndexOf(':') + 1)
      .trim()
      .split(/\s+/)
      .filter(Boolean);
    expect(words, paired.out).toHaveLength(6);
    await letIn(alice, words);
    await expect
      .poll(() => ipc<{ machines: unknown[] }>(alice, 'team_sync', { team }).then((t) => t.machines.length), { timeout: 60_000 })
      .toBe(1);

    // Bob comes in, a second app at the same time.
    const invite = await ipc<{ url: string }>(alice, 'team_invite', { team, role: 'member', hours: 72 });
    const bobData = path.join(app.root, 'bob-data');
    fs.mkdirSync(bobData);
    fs.writeFileSync(
      path.join(bobData, 'settings.json'),
      JSON.stringify({ ...settings, mcpEnabled: false, userName: 'Bob Durand', userId: '5d0e77b1', nameAsked: true }),
    );
    const bob = await app.second(bobData);
    const asked = await ipc<{ joinWords: string[] }>(bob, 'team_join', { link: invite.url, name: 'ACME' });
    await letIn(alice, asked.joinWords);
    await expect.poll(async () => (await ipc<{ joined: boolean }[]>(bob, 'team_list'))[0]?.joined, { timeout: 60_000 }).toBe(true);

    // Alice opens the screen: off; « Activer l'Overseer d'équipe » on the machine of the team.
    const mine = await openOverseer(alice);
    const lease = mine.getByTestId('team-overseer-lease');
    await expect(lease).toContainText('Éteint');
    await lease.getByRole('button', { name: 'Activer l’Overseer d’équipe' }).click();
    // The state, or the refusal shown under the screen when there is one.
    await expect
      .poll(async () => (await mine.getByRole('alert').allInnerTexts()).join(' ') || (await lease.getAttribute('data-state')))
      .toMatch(/^(waiting|running)$/);
    // The machine takes the lease and says so in the thread: « Tourne sur build-1 ».
    await expect(lease)
      .toContainText('Tourne sur build-1', { timeout: 120_000 })
      .catch((e: Error) => {
        const logged = path.join(machineData, 'app.log');
        const status = path.join(machineData, 'teams', 'overseer.status.json');
        const log =
          (fs.existsSync(logged) ? fs.readFileSync(logged, 'utf8').slice(-6000) : '(no app.log)') +
          `\n--- its status ---\n${fs.existsSync(status) ? fs.readFileSync(status, 'utf8') : '(none)'}`;
        throw new Error(`${e.message}\n--- the machine ---\n${machine!.log().slice(-4000)}\n--- its app.log ---\n${log}`);
      });
    await expect(lease).toContainText('Activé par Alice Martin');

    // Bob sees where it runs; he may not switch it, neither on the screen nor by the command.
    const his = await openOverseer(bob);
    await expect(his.getByTestId('team-overseer-lease')).toContainText('Tourne sur build-1', { timeout: 30_000 });
    await expect(his.getByTestId('team-overseer-lease').getByRole('button')).toHaveCount(0);
    await expect(his.getByTestId('team-overseer-lease')).toContainText('Seul un administrateur l’active ou l’éteint.');
    const refused = await ipc(bob, 'team_overseer_switch', { team, machine: null, by: 'Bob Durand' }).then(
      () => '',
      (e: unknown) => String(e),
    );
    expect(refused).toContain('administrateur');

    // Bob asks: the Overseer answers in the thread, his message marked with his name and role.
    await say(his, 'Bonjour, quoi de neuf sur l’équipe ?');
    const bobsLine = his.getByTestId('team-overseer-line').filter({ hasText: 'Bonjour, quoi de neuf' });
    await expect(bobsLine).toContainText('Bob Durand');
    await expect(bobsLine).toContainText('membre');
    await expect(answer(his, 'Compris.')).toBeVisible({ timeout: 120_000 });

    // Alice gives an instruction: the Overseer notes it from her message; both screens show it with its author.
    await say(mine, 'tu peux merger');
    await expect(answer(mine, /Consigne notée \(c-\d+\)/)).toBeVisible({ timeout: 120_000 });
    const directive = mine.getByTestId('team-overseer-directive');
    await expect(directive).toHaveCount(1);
    await expect(directive).toContainText('Fusionner les tickets');
    await expect(directive).toContainText('Alice Martin');
    await expect(directive.getByRole('button', { name: 'Retirer' })).toBeVisible();
    await shots(alice, 'overseer-equipe');

    // Bob sees it, with its author, but may not withdraw it; his own instruction is refused, and the Overseer says so.
    const seen = his.getByTestId('team-overseer-directive');
    await expect(seen).toHaveCount(1, { timeout: 30_000 });
    await expect(seen).toContainText('Alice Martin');
    await expect(seen.getByRole('button', { name: 'Retirer' })).toHaveCount(0);
    await say(his, 'tu peux merger');
    await expect(answer(his, 'refusé la consigne')).toBeVisible({ timeout: 120_000 });
    await expect(answer(his, 'Bob Durand n’est pas administrateur')).toBeVisible();
    await expect(his.getByTestId('team-overseer-directive')).toHaveCount(1);
    await shots(bob, 'overseer-equipe-membre');

    // The keychain keeps nothing of the test: each client forgets the team.
    const forget = (p: Page) =>
      p.evaluate(async () => {
        const ipc = (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } })
          .__TAURI_INTERNALS__;
        const list = (await ipc.invoke('team_list')) as { id: string }[];
        for (const t of list) await ipc.invoke('team_forget', { team: t.id });
      });
    await forget(bob);
    await forget(alice);
  } finally {
    await machine?.stop();
  }
});
