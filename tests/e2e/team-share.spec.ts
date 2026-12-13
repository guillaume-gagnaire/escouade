// « Partager » in the title bar (TU-4, direction C of docs/TEAM-UX.md) on the real app, against a real
// `escouade-team-server` started by the test. Léa, the administrator of Acme (Bob is its other member), opens her clone of
// « facturation », whose `.escouade/tickets/` holds two tickets shared by files: the title bar says « Partager »; its
// bubble says what goes and what stays; « Voir le détail » gives the four steps, the address read from the `origin`,
// what is poured, checked (the page of the spec stays in the repository, with the code: never offered, ESC-848), and
// who has access. The server is stopped: « Partager » stops at its first step, says why,
// and offers « Reprendre le partage »; the server back, the gesture is taken up and ends. The button then says « Acme »
// and the faces; the bubble gives what is left (the diff of `.escouade.yml`, `git rm`), nothing committed nor removed;
// the tile of the project wears the team's plate. Run at 1440 (the window's own size) and at 1024
// (`ESCOUADE_E2E_VIEWPORT=1024x728`), where the buttons after « Partager » keep their icon alone.
//
// Screenshots in both themes with `ESCOUADE_E2E_SHOTS=<folder>` (design/team-2-3/construit/ holds them). The server's
// port: the worktree's range (`ESCOUADE_PORT_BASE` + 4, as `team-attach.spec.ts`: the specs run one at a time) when the
// run has one, else one the system gives.

import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import { addProject, expect, test } from './fixture';
import { letIn } from './team-admit';
import { hasTestTeam } from './team-server-bin';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const SERVER = path.join(ROOT, 'src-tauri', 'target', 'debug', `escouade-team-server${process.platform === 'win32' ? '.exe' : ''}`);

const URL = 'https://github.com/acme/facturation.git';
const ORIGIN = path.join(os.tmpdir(), `escouade-e2e-team-share-${process.env.ESCOUADE_PORT_BASE ?? 'any'}`);
const BARE = path.join(ORIGIN, 'facturation.git');
const LEA = { userName: 'Léa Moreau', userId: '1ea0a0a0', nameAsked: true };
const BOB = { userName: 'Bob Durand', userId: '5d0e77b1', nameAsked: true };

const git = (cwd: string, ...args: string[]) =>
  execFileSync('git', ['-c', 'user.name=Test', '-c', 'user.email=test@example.com', ...args], { cwd, encoding: 'utf8' }).trim();

/** A ticket's file as ESC-190 writes it, by Claire Martin. */
const ticketFile = (id: string, key: string, title: string) =>
  [
    '# A ticket of the Kanban shared by Escouade: https://escouade.dev/en/docs/shared-board',
    'version: 1',
    `id: ${id}`,
    `key: ${key}`,
    `title: ${title}`,
    'status: todo',
    'author: { name: Claire Martin, id: c1a1e000 }',
    `description: ${title}, décrit`,
    'criteria:',
    '  - Fait',
    '',
  ].join('\n');

const PAGE = ['---', 'title: "Accueil"', 'subject: "Général"', '---', '', 'Les virements SEPA.', ''].join('\n');

let server: ChildProcess | null = null;
let host = '';
let token = '';
let dir = '';

async function freePort(): Promise<number> {
  const base = Number(process.env.ESCOUADE_PORT_BASE ?? 0);
  if (base) return base + 4;
  return new Promise((resolve) => {
    const s = net.createServer();
    s.listen(0, '127.0.0.1', () => {
      const port = (s.address() as net.AddressInfo).port;
      s.close(() => resolve(port));
    });
  });
}

async function startServer() {
  server = spawn(SERVER, ['serve', '--data', dir, '--listen', host], { stdio: 'ignore' });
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
  if (!hasTestTeam(SERVER)) {
    execFileSync('cargo', ['build', '-p', 'escouade-team-server', '--features', 'test-support'], {
      cwd: path.join(ROOT, 'src-tauri'),
      stdio: 'inherit',
    });
  }
  // « facturation » as its host serves it: two tickets shared by files and a page of the spec, committed.
  fs.rmSync(ORIGIN, { recursive: true, force: true });
  const work = path.join(ORIGIN, 'work');
  fs.mkdirSync(path.join(work, '.escouade', 'tickets'), { recursive: true });
  git(work, 'init', '-q', '-b', 'main');
  fs.writeFileSync(path.join(work, 'README.md'), '# facturation\n');
  fs.writeFileSync(path.join(work, '.escouade', 'tickets', 'k7m2pq9x.yml'), ticketFile('k7m2pq9x', 'FAC-12', 'Export SEPA'));
  fs.writeFileSync(path.join(work, '.escouade', 'tickets', 'r4tz8wn3.yml'), ticketFile('r4tz8wn3', 'FAC-13', 'Relances impayées'));
  fs.mkdirSync(path.join(work, '.escouade', 'spec', 'general'), { recursive: true });
  fs.writeFileSync(path.join(work, '.escouade', 'spec', 'general', 'accueil.md'), PAGE);
  git(work, 'add', '.');
  git(work, 'commit', '-q', '-m', 'init');
  git(ORIGIN, 'clone', '-q', '--bare', work, BARE);

  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'team-share-'));
  const out = execFileSync(SERVER, ['test-team', '--data', dir], { encoding: 'utf8' });
  token = /^\s{4}(\S+)\s*$/m.exec(out)![1];
  host = `127.0.0.1:${await freePort()}`;
  await startServer();
});

test.afterAll(async () => {
  await stopServer();
  if (dir) fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
  fs.rmSync(ORIGIN, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
});

// git, for the app alone: the address of the origin reaches the local repository.
test.use({
  appEnv: {
    ESCOUADE_TEAMS_EVERY_MS: '800',
    GIT_CONFIG_COUNT: '1',
    GIT_CONFIG_KEY_0: `url.${BARE.replace(/\\/g, '/')}.insteadOf`,
    GIT_CONFIG_VALUE_0: URL,
  },
});

const SHOTS = process.env.ESCOUADE_E2E_SHOTS;

/** Screenshots of the window in both themes, named by its width (ESCOUADE_E2E_SHOTS=<folder>). */
async function shots(page: Page, name: string) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  const width = page.viewportSize()?.width ?? (await page.evaluate(() => window.innerWidth));
  for (const t of ['light', 'dark'] as const) {
    await page.evaluate((t) => {
      document.documentElement.dataset.theme = t;
      document.documentElement.style.colorScheme = t;
    }, t);
    await page.waitForTimeout(200);
    await page.screenshot({ path: path.join(SHOTS, `${name}-${width}-${t === 'light' ? 'clair' : 'sombre'}.png`) });
  }
  await page.evaluate(() => {
    delete document.documentElement.dataset.theme;
    document.documentElement.style.colorScheme = '';
  });
}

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

function withSettings(data: string, over: Record<string, unknown>, from = data) {
  const settings = JSON.parse(fs.readFileSync(path.join(from, 'settings.json'), 'utf8'));
  fs.mkdirSync(data, { recursive: true });
  fs.writeFileSync(path.join(data, 'settings.json'), JSON.stringify({ ...settings, ...over }));
}

test('« Partager » in the title bar shares the project open, after its preview, taken up after a stop', async ({ app }) => {
  test.setTimeout(400_000);
  let page = app.page;

  const created = await ipc<{ team: { id: string } }>(page, 'team_create', {
    server: host,
    token,
    name: 'Acme',
    escrowPublic: null,
    escrowHolder: null,
  });
  const team = created.team.id;
  const invite = await ipc<{ url: string }>(page, 'team_invite', { team, role: 'member', hours: 72 });

  // Bob asks to join, from a data folder of his own; Léa lets him in.
  const bobData = path.join(app.root, 'bob-data');
  withSettings(bobData, BOB, app.data);
  page = await app.restartAs(bobData);
  const asked = await ipc<{ joinWords: string[] }>(page, 'team_join', { link: invite.url, name: 'Acme' });
  withSettings(app.data, LEA);
  page = await app.restartAs(app.data);
  await letIn(page, asked.joinWords);
  await expect.poll(async () => (await ipc<{ members: number }[]>(page, 'team_list'))[0]?.members, { timeout: 60_000 }).toBe(2);

  // Her clone of « facturation », its origin on the host.
  const repo = path.join(app.root, 'facturation');
  git(app.root, 'clone', '-q', BARE, repo);
  git(repo, 'remote', 'set-url', 'origin', URL);
  await addProject(page, repo, { name: 'facturation', firstAgent: false });

  // The title bar: « Partager », read from this device alone.
  const button = page.getByTestId('share-button');
  await expect(button).toHaveAttribute('data-state', 'share', { timeout: 30_000 });
  await expect(button).toHaveText('Partager');
  // At 1024 the buttons after it keep their icon alone; at 1440 their name.
  const width = await page.evaluate(() => window.innerWidth);
  const labels = page.locator('header.bar .btn-bar .lbl');
  for (const l of await labels.all()) {
    if (width <= 1180) await expect(l).toBeHidden();
    else await expect(l).toBeVisible();
  }

  // Its bubble: « Rien que toi », the team, the line of what goes and what stays.
  await button.click();
  const bubble = page.getByRole('dialog', { name: 'Partager facturation' });
  await expect(bubble).toContainText('Rien que toi · pour l’instant');
  await expect(bubble).toContainText(`Acme · ${host}`);
  await expect(bubble).toContainText('Part chez Acme');
  await expect(bubble).toContainText('les tickets et la mémoire partagée, chiffrés sur ce poste.');
  await expect(bubble).toContainText('le code et la spec (ils restent dans Git), les conversations, les comptes, les pièces jointes.');
  await expect(bubble.getByRole('button', { name: 'Partager avec Acme' })).toBeEnabled();
  await shots(page, 'partager-bulle');

  // « Voir le détail »: the four steps, the address of the origin, what is poured checked, who has access.
  await bubble.getByRole('button', { name: 'Voir le détail' }).click();
  const detail = page.getByRole('dialog', { name: 'Partager facturation : le détail' });
  await expect(detail.locator('.prow b')).toHaveText([
    'Ajouter à la liste de l’équipe Acme',
    'Rattacher le projet',
    'Inscrire le Kanban',
    'Verser',
  ]);
  await expect(detail.getByTestId('share-address')).toHaveText(URL);
  await expect(detail).toContainText('L’autre membre le verra.');
  await expect(detail.getByRole('checkbox', { name: '2 tickets' })).toBeChecked();
  await expect(detail.getByTestId('share-take-docs')).toHaveCount(0);
  await expect(detail).not.toContainText(/docs|spec ·|décision/i);
  await expect(detail.getByTestId('share-access')).toContainText('Toute l’équipe · 2');
  await expect(detail).toContainText('Rien ne part avant « Partager ».');
  await shots(page, 'partager-detail');

  // The server stopped: the gesture stops at its first step, says why, and offers to take it up.
  await stopServer();
  await detail.getByTestId('share-submit').click();
  const stopped = page.getByTestId('share-stopped');
  await expect(stopped).toContainText('Arrêté à « Ajouter à la liste de l’équipe Acme »', { timeout: 120_000 });
  await expect(page.locator('[data-step="list"]')).toHaveAttribute('data-status', 'failed');
  await shots(page, 'partager-arret');
  // Nothing written yet: no key `team`, the project still this device's.
  expect(fs.existsSync(path.join(repo, '.escouade.yml')) && fs.readFileSync(path.join(repo, '.escouade.yml'), 'utf8').includes(team)).toBe(
    false,
  );

  // The server back: « Reprendre le partage », the four steps ticked, the project shared.
  await startServer();
  await page.getByRole('button', { name: 'Reprendre le partage' }).click();
  const shared = page.getByRole('dialog', { name: 'facturation est partagé avec Acme' });
  await expect(shared).toBeVisible({ timeout: 120_000 });
  await expect(shared.getByTestId('share-people')).toContainText('Léa Moreau (toi)');
  await expect(shared.getByTestId('share-people')).toContainText('Toute l’équipe y a accès : 2 membres.');
  // What is left to her, never done: the key of `.escouade.yml` to commit, the two files to take out.
  await expect(shared.getByTestId('share-commit')).toContainText('.escouade.yml');
  await expect(shared.getByTestId('share-remove')).toContainText('2 fichiers à retirer du dépôt quand tu veux.');
  await shared.getByRole('button', { name: 'Voir le diff' }).click();
  await expect(shared.getByTestId('share-diff-text')).toContainText(`id: ${team}`);
  await expect(shared.getByRole('button', { name: 'Inviter dans Acme' })).toBeVisible();
  await expect(shared.getByRole('button', { name: 'Copier git rm -r -- .escouade/tickets' })).toBeVisible();
  await shots(page, 'partager-fait');
  expect(fs.readFileSync(path.join(repo, '.escouade.yml'), 'utf8')).toContain(`id: ${team}`);
  expect(fs.readdirSync(path.join(repo, '.escouade', 'tickets'))).toHaveLength(2);
  expect(git(repo, 'log', '--oneline').split('\n')).toHaveLength(1);

  // The button says the team and the faces (Léa, and Claire whom the tickets name); the tile wears the team's plate.
  await page.keyboard.press('Escape');
  await expect(shared).toBeHidden();
  await expect(button).toBeFocused();
  await expect(button).toHaveAttribute('data-state', 'shared');
  await expect(button).toContainText('Acme');
  await expect(button.getByTestId('faces')).toContainText('LM');
  await expect(page.getByTestId('tile-team')).toHaveText('A');
  await shots(page, 'partager-bouton');

  // « Commiter… » opens the app's commit of the project.
  await button.click();
  await page.getByRole('dialog', { name: 'facturation est partagé avec Acme' }).getByRole('button', { name: 'Commiter…' }).click();
  await expect(page.getByRole('dialog', { name: 'Commit' })).toBeVisible();
  await page.keyboard.press('Escape');

  // The keychain keeps nothing of the test.
  const forget = (p: Page) =>
    p.evaluate(async () => {
      const ipc = (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__;
      const list = (await ipc.invoke('team_list')) as { id: string }[];
      for (const t of list) await ipc.invoke('team_forget', { team: t.id });
    });
  await forget(page);
  page = await app.restartAs(bobData);
  await forget(page);
});
