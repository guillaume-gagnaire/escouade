// The entry by the team code (MT-6, docs/TEAM-MULTI.md § 6.4 to § 6.6) on the real app, two clients live against a real
// `escouade-team-server`: Léa, the administrator, makes Acme's code and copies its link; Malik, a second app, opens it
// in « Rejoindre avec un code » (the team's card, its administrators, its six words), gives his name and a word, and
// waits without a word to compare. Léa reads both in « À toi », counted on the team's tile, and lets him in with one
// click: Malik's window says so and Acme takes its tile. Then Bureau d'études, where « Vérifier chaque arrivée » is on:
// Malik has six words to send; Léa finds them among three suites. A suite that is not his refuses, and says so to both;
// he asks again, the right one lets him in. What the server kept of it names neither him nor his message.
//
// The team server's port: the worktree's `ESCOUADE_PORT_BASE` + 9 (the specs run one at a time), else one the system
// gives. With ESCOUADE_E2E_SHOTS=<folder>, the screens are captured there, dark and light.

import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Locator, Page } from '@playwright/test';
import { expect, openSettingsPage, test } from './fixture';
import { hasTestTeam } from './team-server-bin';
import { openTeam } from './team-window';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const TEAM_SERVER = path.join(ROOT, 'src-tauri', 'target', 'debug', `escouade-team-server${process.platform === 'win32' ? '.exe' : ''}`);
const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const SIZE = process.env.ESCOUADE_E2E_VIEWPORT ? `-${process.env.ESCOUADE_E2E_VIEWPORT.split('x')[0]}` : '';

const LEA = { userName: 'Léa Moreau', userId: '1ea0a0a0', nameAsked: true };
const MALIK = { userName: 'Malik Benali', userId: '3a11c000', nameAsked: true };
const WORD = 'Je rejoins le projet mobile avec Hugo.';

let teamProcess: ChildProcess | null = null;
let host = '';
let tokens: string[] = [];
let dir = '';

async function freePort(): Promise<number> {
  const base = Number(process.env.ESCOUADE_PORT_BASE ?? 0);
  if (base) return base + 9;
  return new Promise((resolve) => {
    const s = net.createServer();
    s.listen(0, '127.0.0.1', () => {
      const port = (s.address() as net.AddressInfo).port;
      s.close(() => resolve(port));
    });
  });
}

test.beforeAll(async () => {
  test.setTimeout(600_000);
  if (!hasTestTeam(TEAM_SERVER)) {
    execFileSync('cargo', ['build', '-p', 'escouade-team-server', '--features', 'test-support'], {
      cwd: path.join(ROOT, 'src-tauri'),
      stdio: 'inherit',
    });
  }
  dir = fs.mkdtempSync(path.join(process.env.TEMP ?? process.env.TMPDIR ?? '/tmp', 'team-code-'));
  // Two teams' first tokens (Acme, Bureau d'études), the base made by the first.
  tokens = [0, 1].map(() => /^\s{4}(\S+)\s*$/m.exec(execFileSync(TEAM_SERVER, ['test-team', '--data', dir], { encoding: 'utf8' }))![1]);
  host = `127.0.0.1:${await freePort()}`;
  teamProcess = spawn(TEAM_SERVER, ['serve', '--data', dir, '--listen', host], { stdio: 'ignore' });
  for (let i = 0; i < 100; i++) {
    try {
      if ((await fetch(`http://${host}/healthz`)).ok) return;
    } catch {
      // Not up yet.
    }
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`escouade-team-server did not answer on ${host}`);
});

test.afterAll(async () => {
  if (teamProcess?.pid) {
    const gone = new Promise((r) => teamProcess!.once('exit', r));
    if (process.platform === 'win32') {
      try {
        execFileSync('taskkill', ['/PID', String(teamProcess.pid), '/T', '/F'], { stdio: 'ignore' });
      } catch {
        // Already gone.
      }
    } else teamProcess.kill();
    await Promise.race([gone, new Promise((r) => setTimeout(r, 5000))]);
  }
  if (dir) fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
});

// The box « À toi » rests on the MCP server: on.
test.use({ appEnv: { ESCOUADE_TEAMS_EVERY_MS: '800' }, preStart: { run: () => ({ mcpEnabled: true, ...LEA }) } });

/** A command of a window's own core. */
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

async function shot(page: Page, name: string, what?: Locator) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  await page.mouse.move(1, 1);
  for (const theme of ['dark', 'light']) {
    await page.evaluate((th) => (document.documentElement.dataset.theme = th), theme);
    await page.waitForTimeout(150);
    const file = path.join(SHOTS, `${name}${theme === 'light' ? '-clair' : ''}${SIZE}.png`);
    await (what ?? page).screenshot({ path: file, animations: 'disabled' });
  }
  await page.evaluate(() => delete document.documentElement.dataset.theme);
}

interface TeamRead {
  id: string;
  name: string;
  joined: boolean;
  members: number;
  fingerprint: string[];
  requests?: { id: string; suites: string[] }[];
}

/** Léa's code of the team, made in « Membres »; its link. */
async function makeCode(page: Page, name: string, id: string): Promise<string> {
  const window = await openTeam(page, { name, tab: 'Membres' });
  const code = window.getByTestId('team-code');
  await code.getByRole('button', { name: 'Créer un code' }).click();
  await expect(code.getByTestId('team-code-value')).toHaveText(/^[0-9A-Z]{4}(-[0-9A-Z]{4}){3}$/, { timeout: 30_000 });
  await page.keyboard.press('Escape');
  const { link } = await ipc<{ link: string }>(page, 'team_code', { team: id });
  expect(link).toMatch(/^escouade:\/\/team\/code\//);
  return link;
}

/** « Rejoindre avec un code » on a link: under the team server known, else by « Ajouter un serveur », where a newcomer
 *  pastes it. */
async function paste(page: Page, link: string): Promise<Locator> {
  const dialog = await openSettingsPage(page, 'Serveurs');
  const under = dialog.getByTestId('team-server').getByRole('button', { name: 'Rejoindre avec un code' });
  await expect(dialog.getByRole('button', { name: 'Ajouter un serveur' }).first()).toBeVisible();
  if (await under.count()) {
    await under.click();
    await dialog.getByTestId('join-code-field').fill(link);
  } else {
    await dialog.getByRole('button', { name: 'Ajouter un serveur' }).first().click();
    await dialog.getByTestId('add-server-address').fill(link);
    await dialog.getByTestId('add-server-submit').click();
    await expect(dialog.getByTestId('join-code-field')).toHaveValue(link);
  }
  await dialog.getByRole('button', { name: 'Continuer' }).click();
  return dialog;
}

/** Malik opens the link, reads the card of the team it opens, and asks to enter with a word. */
async function ask(page: Page, link: string, team: { name: string; six: string[] }, word: string): Promise<Locator> {
  const dialog = await paste(page, link);
  const card = dialog.getByTestId('join-card');
  await expect(card).toContainText(team.name, { timeout: 30_000 });
  await expect(card).toContainText('administrateurs : Léa Moreau');
  await expect(card.getByTestId('join-card-words').getByRole('listitem')).toHaveText(team.six);
  await expect(dialog.getByTestId('join-name')).toHaveValue('Malik Benali');
  await dialog.getByTestId('join-message').fill(word);
  await shot(page, `rejoindre-${team.six[0]}`, dialog);
  await dialog.getByTestId('join-ask').click();
  const wait = dialog.getByTestId('entry-wait');
  await expect(wait).toHaveAttribute('data-state', 'waiting', { timeout: 30_000 });
  return wait;
}

/** The request in Léa's box « À toi »: its pane. */
async function inBox(page: Page, team: string): Promise<Locator> {
  await page.getByTestId('inbox-tile').click();
  const row = page.getByTestId('inbox-queue').locator('[data-testid="ivw-row"][data-source="teamAdmission"]');
  await expect(row).toHaveCount(1, { timeout: 60_000 });
  await expect(row).toContainText(`Malik Benali veut entrer dans ${team}`);
  await row.click();
  return page.getByTestId('ivw-pane');
}

/** Every file of the team server's folder, as bytes: what it knows. */
function serverKnows(text: string): boolean {
  const wanted = Buffer.from(text, 'utf8');
  const read = (at: string): boolean =>
    fs.readdirSync(at, { withFileTypes: true }).some((e) => {
      const file = path.join(at, e.name);
      return e.isDirectory() ? read(file) : fs.readFileSync(file).includes(wanted);
    });
  return read(dir);
}

test('a newcomer asks with the team code; let in with one click, then by the six words', async ({ app }) => {
  test.setTimeout(420_000);
  const { page } = app;
  const malikData = path.join(app.root, 'malik-data');
  fs.mkdirSync(malikData);
  const settings = JSON.parse(fs.readFileSync(path.join(app.data, 'settings.json'), 'utf8'));
  fs.writeFileSync(path.join(malikData, 'settings.json'), JSON.stringify({ ...settings, ...MALIK }));
  const malik = await app.second(malikData);

  const teams: { id: string; name: string; six: string[]; link: string }[] = [];
  for (const [i, name] of ['Acme', 'Bureau d’études'].entries()) {
    const made = await ipc<{ team: TeamRead }>(page, 'team_create', {
      server: host,
      token: tokens[i],
      name,
      escrowPublic: null,
      escrowHolder: null,
    });
    teams.push({ id: made.team.id, name, six: made.team.fingerprint, link: '' });
  }
  const [acme, bureau] = teams;
  const listed = async (p: Page, id: string) => (await ipc<TeamRead[]>(p, 'team_list')).find((t) => t.id === id);

  // 1. The option off (as a team is made): one click.
  acme.link = await makeCode(page, acme.name, acme.id);
  // A code nobody made opens nothing, and says it.
  const dialog = await paste(malik, `escouade://team/code/${acme.link.split('/').at(-2)}/K7Q4M2XZ8PRTW9HB`);
  await expect(dialog.getByTestId('join-code-said')).toContainText('Ce code ne correspond à aucune équipe de ce serveur', {
    timeout: 30_000,
  });
  await malik.keyboard.press('Escape');

  const wait = await ask(malik, acme.link, acme, WORD);
  await expect(wait).toContainText('Ta demande est liée au code');
  await expect(wait.getByTestId('entry-words')).toHaveCount(0);
  await expect(malik.getByTestId('team-tile')).toHaveCount(0);
  await shot(malik, 'attente');

  await expect(page.getByTestId('team-tile-count')).toHaveText('1', { timeout: 60_000 });
  let pane = await inBox(page, acme.name);
  await expect(pane.getByTestId('entry-message')).toHaveText(WORD);
  await expect(pane).toContainText('vérifié sur ce poste');
  await expect(pane).toContainText('Le code peut avoir circulé : si tu ne reconnais pas Malik, refuse.');
  await expect(pane.getByTestId('entry-suites')).toHaveCount(0);
  await shot(page, 'demande');
  // The server holds the request and reads neither the name nor the word.
  expect(serverKnows('Malik')).toBe(false);
  expect(serverKnows(WORD)).toBe(false);
  await pane.getByRole('button', { name: 'Faire entrer Malik' }).click();
  await expect.poll(async () => (await listed(page, acme.id))?.members, { timeout: 60_000 }).toBe(2);
  await page.keyboard.press('Escape');

  await expect(wait).toHaveAttribute('data-state', 'in', { timeout: 60_000 });
  await expect(wait).toContainText('Tu es dans Acme');
  await malik.keyboard.press('Escape');
  await expect(malik.getByTestId('team-tile')).toHaveCount(1);
  // The same team on both sides: the Welcome was checked against the card the code opened.
  expect((await listed(malik, acme.id))?.fingerprint).toEqual(acme.six);
  await expect(page.getByTestId('team-tile-count')).toHaveCount(0, { timeout: 30_000 });

  // 2. « Vérifier chaque arrivée » on: six words to send, found among three suites.
  bureau.link = await makeCode(page, bureau.name, bureau.id);
  const window = await openTeam(page, { name: bureau.name, tab: 'Réglages' });
  const verify = window.getByRole('switch', { name: 'Vérifier chaque arrivée' });
  await verify.click();
  await expect(verify).toHaveAttribute('aria-checked', 'true', { timeout: 30_000 });
  await page.keyboard.press('Escape');

  for (const right of [false, true]) {
    const waits = await ask(malik, bureau.link, bureau, '');
    const items = waits.getByTestId('entry-words').getByRole('listitem');
    await expect(items).toHaveCount(6, { timeout: 30_000 });
    const his = (await items.allTextContents()).map((w) => w.trim().replace(/^\d+/, '')).join(' ');
    if (!right) await shot(malik, 'b-attente');

    pane = await inBox(page, bureau.name);
    const suites = pane.getByTestId('entry-suites');
    await expect(suites.getByRole('radio')).toHaveCount(4);
    const said = await suites.locator('[data-testid^="entry-suite-"]').allTextContents();
    expect(said.filter((s) => s === his)).toHaveLength(1);
    const admit = pane.getByRole('button', { name: 'Faire entrer Malik' });
    await expect(admit).toBeDisabled();
    if (!right) await shot(page, 'b-demande');
    await suites.getByRole('radio', { name: right ? his : said.find((s) => s !== his)! }).check();
    await admit.click();
    if (!right) {
      await expect(page.getByText('Les mots ne sont pas les siens : la demande est refusée.')).toBeVisible({ timeout: 30_000 });
      await page.keyboard.press('Escape');
      await expect(waits).toHaveAttribute('data-state', 'refused', { timeout: 60_000 });
      expect((await listed(page, bureau.id))?.members).toBe(1);
      // Léa's team keeps it in view.
      const members = await openTeam(page, { name: bureau.name, tab: 'Membres' });
      await expect(members).toContainText('les six mots n’étaient pas les siens', { timeout: 30_000 });
      await page.keyboard.press('Escape');
      await waits.getByTestId('entry-remove').click();
      await malik.keyboard.press('Escape');
    } else {
      await expect(waits).toHaveAttribute('data-state', 'in', { timeout: 60_000 });
      await malik.keyboard.press('Escape');
    }
  }
  await expect.poll(async () => (await listed(page, bureau.id))?.members, { timeout: 60_000 }).toBe(2);
  await expect(malik.getByTestId('team-tile')).toHaveCount(2);
  expect(serverKnows('Malik')).toBe(false);

  // The keychain keeps nothing of the test.
  for (const p of [page, malik]) for (const t of await ipc<TeamRead[]>(p, 'team_list')) await ipc(p, 'team_forget', { team: t.id });
});
