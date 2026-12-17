// The entry by the team code (MT-6, docs/TEAM-MULTI.md § 6.4 to § 6.6) on the real app, two clients live against a real
// `escouade-team-server`: Léa, the administrator, makes Acme's code and copies its link; Malik, a second app, opens it
// in « Rejoindre avec un code » (the team's card, its administrators, its six words), gives his name and a word, and
// waits without a word to compare. Léa reads both in « À toi », counted on the team's tile, and lets him in with one
// click: Malik's window says so and Acme takes its tile. Then Bureau d'études, where « Vérifier chaque arrivée » is on:
// Malik has six words to send; Léa finds them among three suites. A suite that is not his refuses, and says so to both;
// he asks again, the right one lets him in. What the server kept of it names neither him nor his message.
//
// The team the link names (ESC-910): a link whose team is not the one the server shows is refused before anything is asked,
// a link of before too; a code typed has its six words compared first. Then Léa removes Malik from Acme, « Nouveau code »
// ticked from the start: the link he had opens nothing any more. His app says he is no longer of it (ESC-914), without an
// alarm nor an error; Bureau d'études goes on, and Acme's copies stay until « Retirer de cet appareil ».
// Last, removed from Bureau d'études as an administrator: Léa is offered to make the recovery key again.
//
// The team server's port: the worktree's `ESCOUADE_PORT_BASE` + 9 (the specs run one at a time), else one the system
// gives. With ESCOUADE_E2E_SHOTS=<folder>, the screens are captured there, dark and light.

import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Locator, Page } from '@playwright/test';
import { expect, test } from './fixture';
import { ask, codeOf, inBox, ipc, makeCode, paste } from './team-entry';
import { hasTestTeam } from './team-server-bin';
import { openServers, openTeam } from './team-window';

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
  ended?: string | null;
  alarm?: unknown;
  lastError?: string | null;
  members: number;
  fingerprint: string[];
  requests?: { id: string; suites: string[] }[];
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

  const teams: { id: string; name: string; six: string[]; admin: string; link: string }[] = [];
  for (const [i, name] of ['Acme', 'Bureau d’études'].entries()) {
    const made = await ipc<{ team: TeamRead }>(page, 'team_create', {
      server: host,
      token: tokens[i],
      name,
      escrowPublic: null,
      escrowHolder: null,
    });
    teams.push({ id: made.team.id, name, six: made.team.fingerprint, admin: LEA.userName, link: '' });
  }
  const [acme, bureau] = teams;
  for (const t of teams) t.link = await makeCode(page, t.name, t.id);
  const founder = (link: string) => link.split('/').at(-1)!;
  const listed = async (p: Page, id: string) => (await ipc<TeamRead[]>(p, 'team_list')).find((t) => t.id === id);

  // 1. The option off (as a team is made): one click.
  // A code nobody made opens nothing; a link of a team other than the one the server shows, or a link of before: each is
  // refused with its reason, and nothing is asked.
  const refused = [
    [`escouade://team/code/${host}/K7Q4M2XZ8PRTW9HB/${founder(acme.link)}`, 'Ce code ne correspond à aucune équipe de ce serveur'],
    [
      acme.link.replace(founder(acme.link), founder(bureau.link)),
      'Ce serveur montre une autre équipe que celle de ton lien : rien n’a été envoyé.',
    ],
    [acme.link.slice(0, acme.link.lastIndexOf('/')), 'Ce lien vient d’une version d’Escouade plus ancienne'],
  ];
  for (const [i, [link, said]] of refused.entries()) {
    const dialog = await paste(malik, link);
    await expect(dialog.getByTestId('join-code-said')).toContainText(said, { timeout: 30_000 });
    await expect(dialog.getByTestId('join-card')).toHaveCount(0);
    if (i === 1) await shot(malik, 'lien-autre-equipe');
    await malik.keyboard.press('Escape');
  }
  expect(await ipc<TeamRead[]>(malik, 'team_list')).toEqual([]);
  expect((await listed(page, acme.id))?.requests ?? []).toEqual([]);

  const wait = await ask(malik, acme.link, acme, { name: MALIK.userName, word: WORD }, (d) => shot(malik, 'rejoindre-lien', d));
  await expect(wait).toContainText('Ta demande est liée au code');
  await expect(wait.getByTestId('entry-words')).toHaveCount(0);
  await expect(malik.getByTestId('team-tile')).toHaveCount(0);
  await shot(malik, 'attente');

  await expect(page.getByTestId('team-tile-count')).toHaveText('1', { timeout: 60_000 });
  let pane = await inBox(page, acme.name, MALIK.userName);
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
  const window = await openTeam(page, { name: bureau.name, tab: 'Réglages' });
  const verify = window.getByRole('switch', { name: 'Vérifier chaque arrivée' });
  await verify.click();
  // Shown on from the click, and usable again once the code's card says it on the server: what Malik reads next.
  await expect(verify).toBeEnabled({ timeout: 30_000 });
  await expect(verify).toHaveAttribute('aria-checked', 'true');
  await page.keyboard.press('Escape');

  // The code typed, whose six words are compared; then its link.
  for (const right of [false, true]) {
    const by = right ? bureau.link : codeOf(bureau.link);
    const waits = await ask(malik, by, bureau, { name: MALIK.userName, word: '' }, async () => {
      if (!right) await shot(malik, 'rejoindre-code-tape');
    });
    const items = waits.getByTestId('entry-words').getByRole('listitem');
    await expect(items).toHaveCount(6, { timeout: 30_000 });
    const his = (await items.allTextContents()).map((w) => w.trim().replace(/^\d+/, '')).join(' ');
    if (!right) await shot(malik, 'b-attente');

    pane = await inBox(page, bureau.name, MALIK.userName);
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

  // 3. Léa removes Malik from Acme: « Nouveau code » is ticked from the start, and the link he had opens nothing any more.
  const members = await openTeam(page, { name: acme.name, tab: 'Membres' });
  await expect(members.getByTestId('team-code-words').getByRole('listitem')).toHaveText(acme.six);
  await shot(page, 'code');
  await members.getByRole('button', { name: 'Retirer Malik Benali de l’équipe' }).click();
  const confirm = members.getByRole('alertdialog');
  await expect(confirm.getByTestId('remove-new-code')).toBeChecked();
  await confirm.scrollIntoViewIfNeeded();
  await shot(page, 'retirer');
  await confirm.getByRole('button', { name: 'Retirer', exact: true }).click();
  await expect(members).toContainText('Malik Benali n’est plus dans l’équipe, et le code est remplacé.', { timeout: 30_000 });
  await expect(members.getByTestId('team-code-value')).not.toHaveText(codeOf(acme.link), { timeout: 30_000 });
  expect((await listed(page, acme.id))?.members).toBe(1);
  await page.keyboard.press('Escape');

  // His app says it on its own, and the team he is still in goes on.
  await expect.poll(async () => (await listed(malik, acme.id))?.ended, { timeout: 30_000 }).toBe('removed');
  expect(await listed(malik, acme.id)).toMatchObject({ joined: false, alarm: null, lastError: null });
  expect(await listed(malik, bureau.id)).toMatchObject({ joined: true, alarm: null, lastError: null });
  const servers = await openServers(malik);
  const row = servers.getByTestId('server-ended');
  await expect(row).toContainText(acme.name);
  await expect(row).toContainText('Plus membre');
  await expect(row).toContainText('Ses copies restent sur ce poste');
  await shot(malik, 'retire-serveurs');
  await row.getByRole('button', { name: 'Ouvrir' }).click();
  const over = malik.getByTestId('team-ended');
  await expect(over).toContainText('Tu ne fais plus partie de « Acme ».');
  await expect(malik.getByRole('alert')).toHaveCount(0);
  await shot(malik, 'retire-fenetre');
  // Read again and again by the watch (every 800 ms): the same, and the copies there.
  const copies = path.join(malikData, 'teams', acme.id);
  await malik.waitForTimeout(3_000);
  expect(await listed(malik, acme.id)).toMatchObject({ ended: 'removed', alarm: null, lastError: null });
  expect(fs.existsSync(copies)).toBe(true);
  await malik.getByRole('button', { name: 'Retirer de cet appareil' }).click();
  await malik.getByRole('alertdialog').getByRole('button', { name: 'Retirer de cet appareil' }).click();
  await expect.poll(() => fs.existsSync(copies), { timeout: 30_000 }).toBe(false);
  await expect(malik.getByTestId('team-tile')).toHaveCount(1);
  expect(await listed(malik, acme.id)).toBeUndefined();
  await malik.keyboard.press('Escape');

  const last = await paste(malik, acme.link);
  await expect(last.getByTestId('join-code-said')).toContainText('Ce code ne correspond à aucune équipe de ce serveur', {
    timeout: 30_000,
  });
  await malik.keyboard.press('Escape');

  // 4. An administrator taken out may have kept the recovery key: « Refaire la clé de secours », beside the removal.
  const people = await openTeam(page, { name: bureau.name, tab: 'Membres' });
  await people.getByRole('combobox', { name: 'Rôle de Malik Benali' }).selectOption('admin');
  await expect(people).toContainText('Malik Benali est maintenant Administrateur.', { timeout: 30_000 });
  await people.getByRole('button', { name: 'Retirer Malik Benali de l’équipe' }).click();
  const sure = people.getByRole('alertdialog');
  await expect(sure).not.toContainText('clé de secours');
  await sure.getByRole('button', { name: 'Retirer', exact: true }).click();
  const stale = people.getByTestId('recovery-stale');
  await expect(stale).toContainText('il a peut-être gardé la clé de secours', { timeout: 30_000 });
  await stale.scrollIntoViewIfNeeded();
  await shot(page, 'retirer-admin');
  await stale.getByRole('button', { name: 'Refaire la clé de secours' }).click();
  await expect(
    page
      .getByRole('dialog')
      .getByRole('listitem')
      .filter({ hasText: /^\s*24/ }),
  ).toHaveCount(1, { timeout: 30_000 });
  await expect.poll(async () => (await listed(malik, bureau.id))?.ended, { timeout: 30_000 }).toBe('removed');

  // The keychain keeps nothing of the test.
  for (const p of [page, malik]) for (const t of await ipc<TeamRead[]>(p, 'team_list')) await ipc(p, 'team_forget', { team: t.id });
});
