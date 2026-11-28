// The team's Overseer on a machine of the team (OE-3), on the real app, two clients against a real
// `escouade-team-server` started by the test and the fake `claude`: Alice makes the team and enrolls a machine; the
// second client is that machine (`ESCOUADE_TEAM_MACHINE=1` makes its window play a machine in server mode, as
// `escouade-server` is), its team's Overseer turned on in its setting (`teams/overseer.json`, as
// `escouade-server team overseer` writes it). Alice entrusts a ticket to the machine from its card: the team's Overseer
// launches it there, under the lease of the team. Alice launches one of her own; its claim runs out (the server's
// claims last seconds here, `ESCOUADE_TEAM_TEST_CLAIM_LEASE_S`, and nobody renews them): the Overseer proposes to take
// it back on the machine, in Alice's box « À toi »; she accepts, and the machine takes it. With
// `ESCOUADE_TEAM_SHOTS=<folder>`, the card and the box are kept there, dark and light.
//
// Its server's port: the worktree's `ESCOUADE_PORT_BASE` + 8 (the specs run one at a time), else one the system gives.

import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import { addProject, expect, openSettingsPage, test } from './fixture';
import { letIn } from './team-admit';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const SERVER = path.join(ROOT, 'src-tauri', 'target', 'debug', `escouade-team-server${process.platform === 'win32' ? '.exe' : ''}`);
const SHOTS = process.env.ESCOUADE_TEAM_SHOTS;

// The box « À toi » lives with the MCP server: on for Alice.
const ALICE = { userName: 'Alice Martin', userId: 'a91f03c2', nameAsked: true, mcpEnabled: true };
const MACHINE = { userName: 'Machine de nuit', userId: '7c1e4b20', nameAsked: true };

let server: ChildProcess | null = null;
let host = '';
let token = '';
let dir = '';

async function freePort(): Promise<number> {
  const base = Number(process.env.ESCOUADE_PORT_BASE ?? 0);
  if (base) return base + 8;
  return new Promise((resolve) => {
    const s = net.createServer();
    s.listen(0, '127.0.0.1', () => {
      const port = (s.address() as net.AddressInfo).port;
      s.close(() => resolve(port));
    });
  });
}

async function startServer() {
  server = spawn(SERVER, ['serve', '--data', dir, '--listen', host], {
    stdio: 'ignore',
    // Two apps on one address at their test cadence (ESC-650); claims of 6 s, renewed by nobody here.
    env: { ...process.env, ESCOUADE_TEAM_TEST_ADDRESS_RATE: '600/2400', ESCOUADE_TEAM_TEST_CLAIM_LEASE_S: '6' },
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
  test.setTimeout(600_000);
  if (!fs.existsSync(SERVER)) {
    execFileSync('cargo', ['build', '-p', 'escouade-team-server'], { cwd: path.join(ROOT, 'src-tauri'), stdio: 'inherit' });
  }
  dir = fs.mkdtempSync(path.join(process.env.TEMP ?? process.env.TMPDIR ?? '/tmp', 'team-overseer-'));
  const out = execFileSync(SERVER, ['init', '--data', dir], { encoding: 'utf8' });
  token = /^\s{4}(\S+)\s*$/m.exec(out)![1];
  host = `127.0.0.1:${await freePort()}`;
  await startServer();
});

test.afterAll(async () => {
  await stopServer();
  if (dir) fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
});

test.use({
  preStart: { run: () => ALICE },
  appEnv: {
    ESCOUADE_TEAMS_EVERY_MS: '800',
    // The window plays a machine in server mode; its team's Overseer looks every half second.
    ESCOUADE_TEAM_MACHINE: '1',
    ESCOUADE_TEAM_OVERSEER_EVERY_MS: '500',
    // Nobody renews a claim during the test: one runs out in 6 s (`ESCOUADE_TEAM_TEST_CLAIM_LEASE_S`).
    ESCOUADE_TEAM_RENEW_MS: '600000',
  },
});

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

async function openTeams(page: Page) {
  await page.getByRole('button', { name: 'Réglages (Ctrl+,)' }).click();
  const settings = page.getByRole('dialog', { name: 'Réglages' });
  await openSettingsPage(settings, 'Avancé');
  await settings.getByRole('button', { name: 'Ouvrir les équipes…' }).click();
  return page.getByRole('dialog', { name: 'Équipes' });
}

async function teamSettings(page: Page) {
  await openTeams(page);
  await page.getByRole('region', { name: 'ACME' }).getByRole('button', { name: 'Réglages de l’équipe' }).click();
  return page.getByRole('dialog', { name: 'Réglages de l’équipe' });
}

/** The project « demo » made the team's, then its Kanban the team's: a new one (`join` null) or a teammate's. */
async function teamBoard(page: Page, join: string | null): Promise<string> {
  const dialog = await teamSettings(page);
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

async function board(page: Page) {
  await page.getByRole('button', { name: /^Kanban/ }).click();
  await expect(page.getByRole('region', { name: 'À faire' })).toBeVisible();
}

async function newTicket(page: Page, title: string) {
  await page.getByRole('button', { name: 'Nouveau ticket' }).click();
  const form = page.getByRole('dialog', { name: 'Nouveau ticket' });
  await form.getByRole('textbox', { name: 'Titre du ticket' }).fill(title);
  await form.getByRole('button', { name: 'Ajouter', exact: true }).click();
  await expect(form).toBeHidden();
}

const theme = (page: Page, t: 'dark' | 'light') =>
  page.evaluate((t) => {
    document.documentElement.dataset.theme = t;
    document.documentElement.style.colorScheme = t;
  }, t);

async function shoot(page: Page, name: string, what?: ReturnType<Page['locator']>) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  for (const t of ['dark', 'light'] as const) {
    await theme(page, t);
    await page.waitForTimeout(200);
    await (what ?? page).screenshot({ path: path.join(SHOTS, `${name}-${t}.png`), animations: 'disabled' });
  }
  await theme(page, 'dark');
}

interface Status {
  enabled: boolean;
  teams: { state: string; text: string; agent: string | null; launched: string[]; proposals: number }[];
}

test('the team’s Overseer launches on the machine what is entrusted to it, and proposes to take back an interrupted ticket', async ({
  app,
}) => {
  test.setTimeout(480_000);
  const alice = app.page;
  await alice.setViewportSize({ width: 1180, height: 760 });
  const created = await ipc<{ team: { id: string } }>(alice, 'team_create', {
    server: host,
    token,
    name: 'ACME',
    escrowPublic: null,
    escrowHolder: null,
  });
  expect(created.team.id).toBeTruthy();

  // The machine: a second app, on a clone of the repository, its team's Overseer on in its setting.
  const machineRepo = path.join(app.root, 'machine-repo');
  execFileSync('git', ['clone', '-q', app.repo, machineRepo]);
  const machineData = path.join(app.root, 'machine-data');
  fs.mkdirSync(path.join(machineData, 'teams'), { recursive: true });
  const settings = JSON.parse(fs.readFileSync(path.join(app.data, 'settings.json'), 'utf8'));
  fs.writeFileSync(path.join(machineData, 'settings.json'), JSON.stringify({ ...settings, ...MACHINE }));
  fs.writeFileSync(path.join(machineData, 'teams', 'overseer.json'), JSON.stringify({ enabled: true }));
  const status = () => JSON.parse(fs.readFileSync(path.join(machineData, 'teams', 'overseer.status.json'), 'utf8')) as Status;
  const machine = await app.second(machineData);
  await machine.setViewportSize({ width: 1180, height: 760 });

  // Before it is in the team: it says it runs only under the role of service.
  await expect.poll(() => (fs.existsSync(path.join(machineData, 'teams', 'overseer.status.json')) ? status().enabled : false)).toBe(true);

  // Alice enrolls it as a machine of the team (OE-1).
  await openTeams(alice);
  const machines = alice.getByRole('region', { name: 'ACME' }).getByRole('group', { name: 'Machines de l’équipe' });
  await machines.getByRole('button', { name: 'Inscrire une machine de l’équipe' }).click();
  const code = (await alice.getByTestId('machine-code').textContent())!.trim();
  const asked = await ipc<{ joinWords: string[] }>(machine, 'team_pair_join', { server: host, code, name: 'ACME' });
  await expect(alice.getByText(/La machine a reçu son invitation/)).toBeVisible({ timeout: 30_000 });
  await letIn(alice, asked.joinWords);
  await expect
    .poll(async () => (await ipc<{ joined: boolean; role: string }[]>(machine, 'team_list'))[0], { timeout: 60_000 })
    .toMatchObject({ joined: true, role: 'service' });
  await alice.keyboard.press('Escape');
  await alice.keyboard.press('Escape');

  // Their project, the team's Kanban.
  await addProject(alice, app.repo, { firstAgent: false, name: 'demo' });
  await addProject(machine, machineRepo, { firstAgent: false, name: 'demo' });
  const journal = await teamBoard(alice, null);
  await teamBoard(machine, journal);
  await board(alice);
  await board(machine);

  // The machine holds the lease of the team and runs its Overseer (Haiku on Claude Code, the machine's account).
  await expect.poll(() => status().teams[0]?.state, { timeout: 60_000 }).toBe('held');
  expect(status().teams[0].agent).toBeTruthy();

  // Alice entrusts a ticket to the machine from its card.
  await newTicket(alice, 'Le rapport de nuit');
  const card = alice.locator('.card', { hasText: 'Le rapport de nuit' });
  await expect(card).toContainText('DEM-1', { timeout: 15_000 });
  // Refused (« Aucune machine de l’équipe ne sert ce projet ») until Alice has read that the machine serves it: the
  // machine says so in the project at its first reading of the Kanban.
  await expect(async () => {
    await card.click({ button: 'right' });
    await alice.getByRole('menuitem', { name: 'Confier à la machine de l’équipe' }).click();
    await expect(card.locator('[data-team-assignee]')).toContainText('Confié à la machine Machine de nuit', { timeout: 3_000 });
  }).toPass({ timeout: 60_000 });
  await shoot(alice, 'overseer-equipe-confie', card);
  // The team's Overseer launches it on the machine.
  const launched = machine.getByRole('region', { name: 'En cours' }).locator('.card', { hasText: 'Le rapport de nuit' });
  await expect(launched).toBeVisible({ timeout: 60_000 });
  await expect.poll(() => status().teams[0].launched, { timeout: 30_000 }).toContain('DEM-1');
  await expect(alice.getByRole('region', { name: 'En cours' }).locator('.card', { hasText: 'Le rapport de nuit' })).toBeVisible({
    timeout: 30_000,
  });

  // Alice launches one of her own; nobody renews its claim, which runs out: the Overseer proposes in her box to take it
  // back on the machine.
  // Its agent (the fake `claude`) works for two minutes (`[lent:120]`): the ticket stays « En cours » while its claim runs out.
  await newTicket(alice, 'Le ticket d’Alice [lent:120]');
  const mine = alice.getByRole('region', { name: 'À faire' }).locator('.card', { hasText: 'Le ticket d’Alice' });
  await expect(mine).toContainText('DEM-2', { timeout: 15_000 });
  await mine.getByRole('button', { name: 'Lancer' }).click();
  await expect(alice.getByRole('region', { name: 'En cours' }).locator('.card', { hasText: 'Le ticket d’Alice' })).toBeVisible({
    timeout: 30_000,
  });
  type View = { key: string; source: string; by: string; ticketKey: string; proposal: string };
  const proposal = async () =>
    (await ipc<{ views: View[] }>(alice, 'inbox_views', { projectId: null })).views.find((v) => v.source === 'teamProposal');
  await expect.poll(proposal, { timeout: 90_000 }).toMatchObject({
    by: 'Overseer d’équipe · Machine de nuit',
    ticketKey: 'DEM-2',
    proposal: 'resume',
  });
  // In her box « À toi »: the line, « Accepter » and « Refuser ».
  await alice.getByTestId('inbox-tile').click();
  const line = alice.getByTestId('inbox-queue').locator('[data-testid="ivw-row"][data-source="teamProposal"]');
  await expect(line).toContainText('Overseer d’équipe · Machine de nuit te propose DEM-2', { timeout: 15_000 });
  await expect(line).toContainText('Proposition de l’Overseer d’équipe');
  await line.click();
  const pane = alice.getByTestId('ivw-pane');
  await expect(pane).toContainText('la machine de l’équipe le reprend');
  await expect(pane.getByRole('button', { name: 'Refuser' })).toBeVisible();
  await shoot(alice, 'overseer-equipe-proposition', pane);
  await pane.getByRole('button', { name: 'Accepter' }).click();
  await expect.poll(proposal, { timeout: 30_000 }).toBeUndefined();

  // The machine takes it back.
  await expect(machine.getByRole('region', { name: 'En cours' }).locator('.card', { hasText: 'Le ticket d’Alice' })).toBeVisible({
    timeout: 60_000,
  });
  await expect(machine.locator('.card', { hasText: 'Le ticket d’Alice' }).locator('[data-team-holder="here"]')).toBeVisible({
    timeout: 60_000,
  });

  for (const p of [alice, machine]) {
    await p.evaluate(async () => {
      const ipc = (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__;
      const list = (await ipc.invoke('team_list')) as { id: string }[];
      for (const t of list) await ipc.invoke('team_forget', { team: t.id }).catch(() => {});
    });
  }
});
