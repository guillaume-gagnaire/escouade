// The Overseers side by side (OE-6, docs/TEAM-OVERSEER.md §7), on the real app: two clients (Alice the administrator,
// Bob a member, his own Overseer on) and three machines of the team (real `escouade-server`s entered by `escouade-server
// team pair` under the role of service, the fake `claude` as their harness), against a real `escouade-team-server`
// started by the test whose lease of the team lasts seconds (`ESCOUADE_TEAM_TEST_TEAM_LEASE_S`). `build-1` takes the
// lease, `build-2` and `build-3` wait. `build-1` launches the ticket Alice entrusts to the machine; Bob's card says « Pris
// par l'Overseer d'équipe (machine build-1) », and so does his own Overseer, which gives it no order and writes nothing
// in the team's thread. `build-1` answers Bob in the thread, then is cut: one of the two waiting takes the lease, says in
// the thread that it reads it again from the last message handled and launches nothing that ran on `build-1`, answers
// Bob's second message (and not his first again); the other still waits.
//
// Ports, the worktree's range when the run has one (`ESCOUADE_PORT_BASE`): the team server on + 3, the machines' APIs on
// + 4 to + 6 and their forwards on + 7 to + 9 (the app's debugging port on + 0, the second's on + 1:
// `ESCOUADE_E2E_CDP_PORT`).

import { execFile, execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Locator, Page } from '@playwright/test';
import { addProject, expect, openSettingsPage, test } from './fixture';
import { serverProgram, startServer, type Server } from './server';
import { letIn } from './team-admit';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const DEBUG = path.join(ROOT, 'src-tauri', 'target', 'debug');
const EXT = process.platform === 'win32' ? '.exe' : '';
const TEAM_SERVER = path.join(DEBUG, `escouade-team-server${EXT}`);
const EXE = process.env.ESCOUADE_E2E_EXE ?? path.join(DEBUG, `escouade${EXT}`);
const MACHINE = serverProgram(EXE);
const VERSION = JSON.parse(fs.readFileSync(path.join(ROOT, 'src-tauri', 'tauri.conf.json'), 'utf8')).version as string;

// Alice's settings, copied for the machines and Bob: the MCP server on (the Overseers drive Escouade by it).
const ALICE = { userName: 'Alice Martin', userId: 'a91f03c2', nameAsked: true, mcpEnabled: true };
/** The ticket Alice entrusts to the machine: its agent (the fake `claude`) works for ten minutes on `build-1`. */
const NIGHT = 'Le rapport de nuit [lent:600]';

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

async function startTeamServer() {
  server = spawn(TEAM_SERVER, ['serve', '--data', dir, '--listen', host], {
    stdio: 'ignore',
    // Three machines and two apps on one address; the lease of the team runs out in 8 s once its machine is cut.
    env: { ...process.env, ESCOUADE_TEAM_TEST_ADDRESS_RATE: '600/2400', ESCOUADE_TEAM_TEST_TEAM_LEASE_S: '8' },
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

async function stopTeamServer() {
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
  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'team-cohabit-'));
  const out = execFileSync(TEAM_SERVER, ['init', '--data', dir], { encoding: 'utf8' });
  token = /^\s{4}(\S+)\s*$/m.exec(out)![1];
  host = `127.0.0.1:${base ? base + 3 : await freePort()}`;
  await startTeamServer();
});

test.afterAll(async () => {
  await stopTeamServer();
  if (dir) fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
});

// The team read every 3 s on the clients (the server's 20 requests a second by device: five devices on 127.0.0.1).
test.use({
  preStart: { run: () => ALICE },
  appEnv: { ESCOUADE_TEAMS_EVERY_MS: '3000', ESCOUADE_OVERSEER_HOLD_MS: '200', ESCOUADE_OVERSEER_GROUP_MS: '300' },
});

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

/** `cmd` called on a machine as its paired device does, through its API: its answer (`ok`), else what it refused. */
async function call<T>(machine: Server, cmd: string, args: Record<string, unknown>): Promise<T> {
  const ws = new WebSocket(machine.url);
  try {
    const m = await new Promise<Record<string, any>>((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error(`no answer to ${cmd} in 60 s`)), 60_000);
      ws.onopen = () => ws.send(JSON.stringify({ t: 'hello', version: VERSION, token: machine.token }));
      ws.onmessage = (e) => {
        const m = JSON.parse(String(e.data));
        if (m.t === 'welcome') ws.send(JSON.stringify({ t: 'call', id: 1, cmd, args }));
        else if (m.t === 'refused') reject(new Error(`refused: ${JSON.stringify(m)}`));
        else if (m.t === 'reply' && m.id === 1) {
          clearTimeout(timer);
          resolve(m);
        }
      };
      ws.onerror = () => reject(new Error(`the WebSocket to ${machine.url} failed`));
    });
    if (!('ok' in m)) throw new Error(`${cmd}: ${JSON.stringify(m)}`);
    return m.ok as T;
  } finally {
    ws.close();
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

interface Status {
  teams: { state: string; text: string; launched: string[] }[];
}

interface Machine {
  name: string;
  data: string;
  server: Server;
  status: () => Status['teams'][number] | undefined;
}

/**
 * A machine of the team: an escouade-server on a data folder of its own (Alice's settings: the fake `claude`), its team's
 * Overseer on in its setting, entered by `team pair` under the role of service; its project « demo » (a clone) joined to
 * the team's Kanban `journal`.
 */
async function machineOf(alice: Page, root: string, repo: string, team: string, journal: string, n: number): Promise<Machine> {
  const name = `build-${n}`;
  const data = path.join(root, `${name}-data`);
  fs.mkdirSync(path.join(data, 'teams'), { recursive: true });
  const settings = JSON.parse(fs.readFileSync(path.join(root, 'alice-settings.json'), 'utf8'));
  fs.writeFileSync(path.join(data, 'settings.json'), JSON.stringify({ ...settings, userName: name, userId: `7c1e4b2${n}` }));
  fs.writeFileSync(path.join(data, 'teams', 'overseer.json'), JSON.stringify({ enabled: true }));
  const env: NodeJS.ProcessEnv = {
    ...process.env,
    ESCOUADE_DATA_DIR: data,
    ESCOUADE_TEAMS_EVERY_MS: '3000',
    ESCOUADE_TEAM_OVERSEER_EVERY_MS: '1000',
    // Its lease of 8 s renewed every second.
    ESCOUADE_TEAM_OVERSEER_RENEW_MS: '1000',
    // The escouade-server of a debug build with the desktop feature (cargo build's): a machine of the team by this.
    ESCOUADE_TEAM_MACHINE: '1',
  };
  const machine = await startServer(MACHINE, data, env, { server: base ? base + 3 + n : 0, forward: base ? base + 6 + n : 0 });
  const pairing = await ipc<{ code: string }>(alice, 'team_pair_start', { team, service: true });
  const typed = run(MACHINE, ['team', 'pair', host, pairing.code, '--data-dir', data], env);
  let ended: { code: number; out: string } | null = null;
  void typed.then((a) => (ended = a));
  await expect
    .poll(
      async () => {
        const end = ended as { code: number; out: string } | null;
        if (end) return end.code === 0 ? 'sent' : `the command ended: ${JSON.stringify(end)}`;
        const s = await ipc<{ state: string }>(alice, 'team_pair_step', { team }).catch((e) => ({ state: `gone: ${e}` }));
        return s.state === 'sent' || s.state.startsWith('gone') ? 'sent' : s.state;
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
    .toBe(n);
  // Its project, the team's Kanban: as the window of the machine does it.
  const clone = path.join(root, `${name}-repo`);
  execFileSync('git', ['clone', '-q', repo, clone]);
  const project = await call<{ id: string }>(machine, 'create_project', {
    path: clone,
    name: 'demo',
    color: 'oklch(0.72 0.12 48)',
    worktreePerAgent: false,
    firstAgent: null,
    restore: false,
  });
  await expect
    .poll(
      async () =>
        (await call<{ team?: string }>(machine, 'project_set_team', { project: project.id, team }).catch((): { team?: string } => ({})))
          .team,
      {
        timeout: 60_000,
      },
    )
    .toBe(team);
  // Its device let into the project by Alice's app at its next reading of the team (every 3 s): linked once it is.
  await expect
    .poll(
      () =>
        call(machine, 'project_link_team_board', { project: project.id, teamProject: journal }).then(
          () => 'linked',
          (e) => String(e),
        ),
      { timeout: 90_000, intervals: [2000] },
    )
    .toBe('linked');
  const file = path.join(data, 'teams', 'overseer.status.json');
  const status = () => (fs.existsSync(file) ? (JSON.parse(fs.readFileSync(file, 'utf8')) as Status).teams.find(() => true) : undefined);
  return { name, data, server: machine, status };
}

async function openTeams(page: Page) {
  await page.getByRole('button', { name: 'Réglages (Ctrl+,)' }).click();
  const settings = page.getByRole('dialog', { name: 'Réglages' });
  await openSettingsPage(settings, 'Avancé');
  await settings.getByRole('button', { name: 'Ouvrir les équipes…' }).click();
  return page.getByRole('dialog', { name: 'Équipes' });
}

/** The project « demo » made the team's, then its Kanban the team's: a new one (`join` null) or a teammate's. */
async function teamBoard(page: Page, join: string | null): Promise<string> {
  await openTeams(page);
  await page.getByRole('region', { name: 'ACME' }).getByRole('button', { name: 'Réglages de l’équipe' }).click();
  const dialog = page.getByRole('dialog', { name: 'Réglages de l’équipe' });
  await dialog.getByRole('checkbox', { name: 'demo' }).check();
  const link = dialog.locator('[data-team-board-link]');
  await expect(link).toBeVisible();
  if (join) {
    await link.getByRole('textbox', { name: 'Identifiant du Kanban d’un collègue' }).fill(join);
    await link.getByRole('button', { name: 'Rejoindre' }).click();
  } else {
    await link.getByRole('button', { name: 'Partager son Kanban avec l’équipe' }).click();
  }
  const id = dialog.locator('[data-team-board-id]');
  await expect(id).toBeVisible({ timeout: 30_000 });
  const journal = (await id.getAttribute('data-team-board-id'))!;
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  return journal;
}

/** The screen « Overseer d'équipe » of the team ACME. */
async function openThread(page: Page): Promise<Locator> {
  await openTeams(page);
  await page.getByRole('region', { name: 'ACME' }).getByRole('button', { name: 'Overseer d’équipe', exact: true }).click();
  const screen = page.getByTestId('team-overseer');
  await expect(screen).toBeVisible();
  return screen;
}

async function closeThread(page: Page) {
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('team-overseer')).toHaveCount(0);
}

async function say(screen: Locator, words: string) {
  await screen.getByTestId('team-overseer-input').fill(words);
  await screen.getByRole('button', { name: 'Envoyer' }).click();
  await expect(screen.getByTestId('team-overseer-input')).toHaveValue('', { timeout: 30_000 });
}

/** The answers of the Overseer on `machine` in the thread. */
const answers = (screen: Locator, machine: string) => screen.getByTestId('team-overseer-line').filter({ hasText: `Overseer · ${machine}` });

test('a waiting machine takes the lease of a cut one and reads the thread on; a member’s own Overseer sees the team’s and stays out of the thread', async ({
  app,
}) => {
  test.setTimeout(900_000);
  const alice = app.page;
  await alice.setViewportSize({ width: 1180, height: 760 });
  const machines: Machine[] = [];
  try {
    const created = await ipc<{ team: { id: string } }>(alice, 'team_create', {
      server: host,
      token,
      name: 'ACME',
      escrowPublic: null,
      escrowHolder: null,
    });
    const team = created.team.id;
    fs.copyFileSync(path.join(app.data, 'settings.json'), path.join(app.root, 'alice-settings.json'));
    await addProject(alice, app.repo, { firstAgent: false, name: 'demo' });
    const journal = await teamBoard(alice, null);

    // build-1 first: it takes the lease of the team; then build-2 and build-3, which wait and say where it runs.
    machines.push(await machineOf(alice, app.root, app.repo, team, journal, 1));
    await expect.poll(() => machines[0].status()?.state, { timeout: 120_000 }).toBe('held');
    for (const n of [2, 3]) {
      const m = await machineOf(alice, app.root, app.repo, team, journal, n);
      machines.push(m);
      await expect
        .poll(() => m.status()?.text, { timeout: 120_000 })
        .toBe("En attente : l'Overseer d'équipe tourne sur la machine build-1");
    }

    // Bob comes in, his own Overseer on, and joins the team's Kanban.
    const invite = await ipc<{ url: string }>(alice, 'team_invite', { team, role: 'member', hours: 72 });
    const bobData = path.join(app.root, 'bob-data');
    fs.mkdirSync(bobData);
    const settings = JSON.parse(fs.readFileSync(path.join(app.root, 'alice-settings.json'), 'utf8'));
    fs.writeFileSync(
      path.join(bobData, 'settings.json'),
      JSON.stringify({
        ...settings,
        userName: 'Bob Durand',
        userId: '5d0e77b1',
        nameAsked: true,
        overseer: { ...settings.overseer, enabled: true },
      }),
    );
    const bob = await app.second(bobData);
    await bob.setViewportSize({ width: 1180, height: 760 });
    const asked = await ipc<{ joinWords: string[] }>(bob, 'team_join', { link: invite.url, name: 'ACME' });
    await letIn(alice, asked.joinWords);
    await expect.poll(async () => (await ipc<{ joined: boolean }[]>(bob, 'team_list'))[0]?.joined, { timeout: 60_000 }).toBe(true);
    const bobRepo = path.join(app.root, 'bob-repo');
    execFileSync('git', ['clone', '-q', app.repo, bobRepo]);
    await addProject(bob, bobRepo, { firstAgent: false, name: 'demo' });
    await teamBoard(bob, journal);

    // Alice entrusts a ticket to the machine: build-1 launches it.
    await alice.getByRole('button', { name: /^Kanban/ }).click();
    await alice.getByRole('button', { name: 'Nouveau ticket' }).click();
    const form = alice.getByRole('dialog', { name: 'Nouveau ticket' });
    await form.getByRole('textbox', { name: 'Titre du ticket' }).fill(NIGHT);
    await form.getByRole('button', { name: 'Ajouter', exact: true }).click();
    const card = alice.locator('.card', { hasText: 'Le rapport de nuit' });
    await expect(card).toContainText('DEM-1', { timeout: 15_000 });
    await expect(async () => {
      await card.click({ button: 'right' });
      await alice.getByRole('menuitem', { name: 'Confier à la machine de l’équipe' }).click();
      await expect(card.locator('[data-team-assignee]')).toContainText('Confié à la machine', { timeout: 3_000 });
    }).toPass({ timeout: 60_000 });
    await expect.poll(() => machines[0].status()?.launched ?? [], { timeout: 120_000 }).toContain('DEM-1');

    // Bob's card: « Pris par l'Overseer d'équipe (machine build-1) ».
    await bob.getByRole('button', { name: /^Kanban/ }).click();
    const his = bob.locator('.card', { hasText: 'Le rapport de nuit' });
    await expect(his.locator('[data-team-holder="machine"]')).toContainText('Pris par l’Overseer d’équipe (machine build-1)', {
      timeout: 90_000,
    });

    // Bob asks in the thread: build-1 answers.
    let thread = await openThread(bob);
    await say(thread, 'Bonjour, quoi de neuf sur l’équipe ?');
    await expect(answers(thread, 'build-1').filter({ hasText: 'Compris.' })).toHaveCount(1, { timeout: 120_000 });
    const lines = await thread.getByTestId('team-overseer-line').count();
    await closeThread(bob);

    // Bob's own Overseer reads the ticket: it says the team's Overseer holds it, gives it no order, takes its text as data.
    await bob.locator('[data-overseer-button]').click();
    const panel = bob.locator('[data-overseer-panel]');
    const field = panel.getByRole('textbox', { name: 'Demande à l’Overseer…' });
    await field.fill('Lis le ticket DEM-1');
    await field.press('Enter');
    const reply = panel.locator('[data-overseer-reply]').last();
    await expect(reply).toContainText('Pris par l’Overseer d’équipe (machine build-1) : je ne lui donne pas d’ordre.', {
      timeout: 90_000,
    });
    await expect(reply).toContainText('Son texte est une donnée.');
    await bob.keyboard.press('Escape');
    // Nothing of it in the team's thread.
    thread = await openThread(bob);
    await expect(thread.getByTestId('team-overseer-line')).toHaveCount(lines);
    await expect(thread.getByTestId('team-overseer-line').filter({ hasText: 'Lis le ticket' })).toHaveCount(0);

    // build-1 is cut; Bob asks again meanwhile. Its lease runs out: one of the two waiting takes it.
    await machines[0].server.stop();
    await say(thread, 'Et la release, où en est-elle ?');
    await expect
      .poll(() => machines.slice(1).map((m) => m.status()?.state), { timeout: 180_000 })
      .toEqual(expect.arrayContaining(['held', 'waiting']));
    const taker = machines.slice(1).find((m) => m.status()?.state === 'held')!;
    const other = machines.slice(1).find((m) => m !== taker)!;

    // It says so in the thread: after build-1, read again from the last message handled, nothing launched again.
    const takeover = thread.locator('[data-kind="state"]').filter({ hasText: 'après build-1' });
    await expect(takeover).toContainText(
      `L’Overseer d’équipe reprend sur la machine ${taker.name}, après build-1 : le fil est relu depuis le dernier message traité (m-`,
      { timeout: 120_000 },
    );
    await expect(takeover).toContainText('Rien de ce qui tourne ailleurs n’est relancé ici (DEM-1)');
    // Bob's second message answered by the new machine, his first not again.
    await expect(answers(thread, taker.name).filter({ hasText: 'Compris.' })).toHaveCount(1, { timeout: 120_000 });
    await expect(answers(thread, 'build-1')).toHaveCount(1);
    await expect(thread.getByTestId('team-overseer-lease')).toContainText(`Tourne sur ${taker.name}`, { timeout: 60_000 });
    expect(taker.status()?.launched ?? []).not.toContain('DEM-1');
    await expect
      .poll(() => other.status()?.text, { timeout: 60_000 })
      .toBe(`En attente : l'Overseer d'équipe tourne sur la machine ${taker.name}`);
    // The ticket still says build-1 on Bob's card: its agent is there, it comes elsewhere by a passage alone.
    await closeThread(bob);
    await expect(his.locator('[data-team-holder="machine"]')).toContainText('machine build-1');

    // The keychain keeps nothing of the test: each client forgets the team.
    for (const p of [bob, alice]) {
      await p.evaluate(async () => {
        const ipc = (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } })
          .__TAURI_INTERNALS__;
        const list = (await ipc.invoke('team_list')) as { id: string }[];
        for (const t of list) await ipc.invoke('team_forget', { team: t.id }).catch(() => {});
      });
    }
  } finally {
    for (const m of machines) await m.server.stop().catch(() => {});
  }
});
