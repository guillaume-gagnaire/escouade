// « Inviter dans Acme » (TU-6, docs/TEAM-UX.md § 1 « Inviter », direction C) on the real app, against a real
// `escouade-team-server` started by the test. Léa, the administrator of Acme, has shared « facturation » and keeps
// « paie » to herself. From the bubble « Partager », the invitation's dialog: the role (Membre or Administrateur), the
// projects (« Tous » or « Choisir… »), the life (72 h by default), « Copier le lien », the team's six words large with
// the rule. The same dialog opens from « Membres ». Bob asks with the link: his request counts in the pill of the team's
// tile and in « À toi », where « Faire entrer », his six words compared, lets him in and opens « paie » to him. Carol
// asks with a second link; « Refuser » in « Membres » cancels it. Run at 1440 (the window's own size) and at 1024
// (`ESCOUADE_E2E_VIEWPORT=1024x728`).
//
// Screenshots in both themes with `ESCOUADE_E2E_SHOTS=<folder>` (design/team-2-3/construit/ holds them). The server's
// port: the worktree's range (`ESCOUADE_PORT_BASE` + 4, as `team-share.spec.ts`: the specs run one at a time) when the run
// has one, else one the system gives.

import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Locator, Page } from '@playwright/test';
import { addProject, expect, test } from './fixture';
import { openTeam } from './team-window';
import { hasTestTeam } from './team-server-bin';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const SERVER = path.join(ROOT, 'src-tauri', 'target', 'debug', `escouade-team-server${process.platform === 'win32' ? '.exe' : ''}`);

const URL = 'https://github.com/acme/facturation.git';
const ORIGIN = path.join(os.tmpdir(), `escouade-e2e-team-invite-${process.env.ESCOUADE_PORT_BASE ?? 'any'}`);
const BARE = path.join(ORIGIN, 'facturation.git');
const LEA = { userName: 'Léa Moreau', userId: '1ea0a0a0', nameAsked: true };
const BOB = { userName: 'Bob Durand', userId: '5d0e77b1', nameAsked: true };

const git = (cwd: string, ...args: string[]) =>
  execFileSync('git', ['-c', 'user.name=Test', '-c', 'user.email=test@example.com', ...args], { cwd, encoding: 'utf8' }).trim();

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

test.beforeAll(async () => {
  test.setTimeout(600_000);
  if (!hasTestTeam(SERVER)) {
    execFileSync('cargo', ['build', '-p', 'escouade-team-server', '--features', 'test-support'], {
      cwd: path.join(ROOT, 'src-tauri'),
      stdio: 'inherit',
    });
  }
  fs.rmSync(ORIGIN, { recursive: true, force: true });
  const work = path.join(ORIGIN, 'work');
  fs.mkdirSync(work, { recursive: true });
  git(work, 'init', '-q', '-b', 'main');
  fs.writeFileSync(path.join(work, 'README.md'), '# facturation\n');
  git(work, 'add', '.');
  git(work, 'commit', '-q', '-m', 'init');
  git(ORIGIN, 'clone', '-q', '--bare', work, BARE);

  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'team-invite-'));
  const out = execFileSync(SERVER, ['test-team', '--data', dir], { encoding: 'utf8' });
  token = /^\s{4}(\S+)\s*$/m.exec(out)![1];
  host = `127.0.0.1:${await freePort()}`;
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
});

test.afterAll(async () => {
  if (server?.pid) {
    const gone = new Promise((r) => server!.once('exit', r));
    if (process.platform === 'win32') {
      try {
        execFileSync('taskkill', ['/PID', String(server.pid), '/T', '/F'], { stdio: 'ignore' });
      } catch {
        // already gone
      }
    } else server.kill();
    await Promise.race([gone, new Promise((r) => setTimeout(r, 5000))]);
  }
  if (dir) fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
  fs.rmSync(ORIGIN, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
});

// git, for the app alone: the address of the origin reaches the local repository. The box « À toi » rests on the MCP
// server: on.
test.use({
  appEnv: {
    ESCOUADE_TEAMS_EVERY_MS: '800',
    GIT_CONFIG_COUNT: '1',
    GIT_CONFIG_KEY_0: `url.${BARE.replace(/\\/g, '/')}.insteadOf`,
    GIT_CONFIG_VALUE_0: URL,
  },
  preStart: { run: () => ({ mcpEnabled: true, ...LEA }) },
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
    await page.screenshot({ path: path.join(SHOTS, `${name}-${width}-${t === 'light' ? 'clair' : 'sombre'}.png`), animations: 'disabled' });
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

async function projectId(data: string, name: string): Promise<string> {
  const read = () => {
    try {
      const state = JSON.parse(fs.readFileSync(path.join(data, 'state.json'), 'utf8')) as { projects: { id: string; name: string }[] };
      return state.projects.find((p) => p.name === name)?.id ?? '';
    } catch {
      return '';
    }
  };
  await expect.poll(read, { timeout: 30_000 }).not.toBe('');
  return read();
}

interface TeamRead {
  id: string;
  members: number;
  fingerprint: string[];
  invitations: { refused: boolean }[];
}
interface ProjectsRead {
  me: string;
  projects: { id: string; name: string; access: { kind: string; members?: string[] } }[];
}

/** The dialog of the invitation, its choices then its link: what it checks at each width. */
async function invites(page: Page, dialog: Locator, six: string[]): Promise<string> {
  await expect(dialog.getByRole('radio', { name: 'Membre', exact: true })).toHaveAttribute('aria-checked', 'true');
  await expect(dialog.getByRole('radio', { name: 'Administrateur' })).toBeVisible();
  await expect(dialog.getByRole('radio', { name: 'Lecteur' })).toHaveCount(0);
  await expect(dialog.getByRole('radio', { name: '72 h' })).toHaveAttribute('aria-checked', 'true');
  await expect(dialog.getByRole('radio', { name: 'Tous' })).toHaveAttribute('aria-checked', 'true');
  await expect(dialog).toContainText('Les 2 projets de l’équipe.');
  // « Choisir… »: « facturation », open to the whole team, is in; « paie », kept to Léa, is ticked here.
  await dialog.getByRole('radio', { name: 'Choisir…' }).click();
  await expect(dialog.getByRole('checkbox', { name: /facturation/ })).toBeChecked();
  await expect(dialog.getByRole('checkbox', { name: /facturation/ })).toBeDisabled();
  await dialog.getByRole('checkbox', { name: /paie/ }).check();
  // The keyboard moves the role.
  await dialog.getByRole('radio', { name: 'Membre', exact: true }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(dialog.getByRole('radio', { name: 'Administrateur' })).toHaveAttribute('aria-checked', 'true');
  await page.keyboard.press('ArrowLeft');
  await expect(dialog.getByRole('radio', { name: 'Membre', exact: true })).toHaveAttribute('aria-checked', 'true');
  await shots(page, 'inviter-choix');
  await dialog.getByRole('button', { name: 'Créer le lien' }).click();
  const field = dialog.getByLabel('Le lien à envoyer');
  await expect(field).toHaveValue(new RegExp(`^escouade://team/join/${host.replace(/\./g, '\\.')}/[0-9a-f]{32}#s=`), { timeout: 30_000 });
  await dialog.getByRole('button', { name: 'Copier le lien' }).click();
  await expect(dialog.getByRole('button', { name: 'Lien copié' })).toBeVisible();
  const say = dialog.getByRole('group', { name: 'À dire de vive voix' });
  await expect(say.getByRole('listitem')).toHaveText(six.map((w, i) => `${i + 1}${w}`));
  await expect(say).toContainText('jamais dans le même message');
  // Large: the words read at a glance.
  expect(
    await say
      .getByRole('listitem')
      .first()
      .evaluate((el) => parseFloat(getComputedStyle(el).fontSize)),
  ).toBeGreaterThanOrEqual(18);
  // Nothing goes out of the dialog.
  expect(await dialog.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
  await shots(page, 'inviter-lien');
  return field.inputValue();
}

test('« Inviter dans Acme » from the bubble and from « Membres »; the request let in from « À toi », another refused', async ({ app }) => {
  test.setTimeout(420_000);
  let page = app.page;

  const created = await ipc<{ team: TeamRead }>(page, 'team_create', {
    server: host,
    token,
    name: 'Acme',
    escrowPublic: null,
    escrowHolder: null,
  });
  const team = created.team.id;
  const six = created.team.fingerprint;
  expect(six).toHaveLength(6);
  // « paie », kept to Léa.
  const me = (await ipc<ProjectsRead>(page, 'team_projects', { team })).me;
  await ipc(page, 'team_project_put', {
    team,
    project: null,
    listed: {
      name: 'paie',
      color: '',
      logo: null,
      repos: [{ url: 'https://github.com/acme/paie.git', folder: '' }],
      branch: 'main',
      access: { kind: 'members', members: [me] },
      board: '',
    },
  });

  // « facturation », shared with Acme.
  const repo = path.join(app.root, 'facturation');
  git(app.root, 'clone', '-q', BARE, repo);
  git(repo, 'remote', 'set-url', 'origin', URL);
  await addProject(page, repo, { name: 'facturation', firstAgent: false });
  await ipc(page, 'team_share', { project: await projectId(app.data, 'facturation'), team, choice: null });
  const button = page.getByTestId('share-button');
  await expect(button).toHaveAttribute('data-state', 'shared', { timeout: 60_000 });

  // From the bubble: « Inviter dans Acme ».
  await button.click();
  await page.getByTestId('share-invite').click();
  let dialog = page.getByRole('dialog', { name: 'Inviter dans Acme' });
  await expect(dialog).toBeVisible();
  const link = await invites(page, dialog, six);
  await dialog.getByRole('button', { name: 'Fermer' }).last().click();
  await expect(dialog).toBeHidden();

  // From « Membres »: the same dialog, a second link (Carol's).
  let window = await openTeam(page, { name: 'Acme', tab: 'Membres' });
  await window.getByRole('button', { name: 'Inviter…' }).click();
  dialog = page.getByRole('dialog', { name: 'Inviter dans Acme' });
  await expect(dialog.getByRole('radio', { name: '72 h' })).toHaveAttribute('aria-checked', 'true');
  await dialog.getByRole('button', { name: 'Créer le lien' }).click();
  const second = await dialog.getByLabel('Le lien à envoyer').inputValue();
  expect(second).not.toBe(link);
  await dialog.getByRole('button', { name: 'Fermer' }).last().click();

  // Bob asks with the first link, Carol with the second, each from a data folder of their own.
  const bobData = path.join(app.root, 'bob-data');
  withSettings(bobData, BOB, app.data);
  page = await app.restartAs(bobData);
  const bob = await ipc<{ joinWords: string[] }>(page, 'team_join', { link, name: 'Acme' });
  const carolData = path.join(app.root, 'carol-data');
  withSettings(carolData, { userName: 'Carol Petit', userId: 'ca401000', nameAsked: true }, app.data);
  page = await app.restartAs(carolData);
  const carol = await ipc<{ joinWords: string[] }>(page, 'team_join', { link: second, name: 'Acme' });

  // Léa: the two requests count in the pill of the team's tile, and in « À toi ».
  page = await app.restartAs(app.data);
  // The projects her first invitation chose are kept on her device, past the restart.
  const kept = JSON.parse(fs.readFileSync(path.join(app.data, 'settings.json'), 'utf8')) as {
    teamInviteProjects?: Record<string, { projects: string[] }>;
  };
  expect(Object.values(kept.teamInviteProjects ?? {}).map((k) => k.projects.length)).toContain(1);
  const tile = page.getByTestId('team-tile');
  await expect(tile).toHaveAccessibleName('Acme, 2 en attente', { timeout: 60_000 });
  await expect(page.getByTestId('team-tile-count')).toHaveText('2');
  // The core puts them in the box.
  await expect
    .poll(
      async () =>
        (await ipc<{ views: { source: string }[]; enabled: boolean }>(page, 'inbox_views', { projectId: null })).views.filter(
          (v) => v.source === 'teamAdmission',
        ).length,
      { timeout: 30_000 },
    )
    .toBe(2);
  await page.getByTestId('inbox-tile').click();
  const rows = page.getByTestId('inbox-queue').locator('[data-testid="ivw-row"][data-source="teamAdmission"]');
  await expect(rows).toHaveCount(2, { timeout: 30_000 });
  await expect(rows.first()).toContainText('Nouveau membre dans Acme · Membre');
  // Bob's: his six words, the same as his screen's.
  const pane = page.getByTestId('ivw-pane');
  for (let i = 0; i < 2; i++) {
    await rows.nth(i).click();
    const words = await pane.getByRole('group', { name: 'Code de la demande' }).getByRole('listitem').allTextContents();
    if (words.join(' ') === bob.joinWords.join(' ')) break;
  }
  await expect(pane.getByRole('group', { name: 'Code de la demande' }).getByRole('listitem')).toHaveText(bob.joinWords);
  await expect(pane).toContainText('Compare ces six mots avec l’écran de l’invité');
  await shots(page, 'inviter-a-toi');
  await pane.getByRole('button', { name: 'Faire entrer' }).click();
  await expect(rows).toHaveCount(1, { timeout: 60_000 });
  await expect(page.getByTestId('team-tile-count')).toHaveText('1', { timeout: 30_000 });
  await page.keyboard.press('Escape');

  // Bob is in, and « paie » is open to him.
  await expect
    .poll(async () => (await ipc<TeamRead[]>(page, 'team_list')).find((t) => t.id === team)?.members, { timeout: 60_000 })
    .toBe(2);
  await expect
    .poll(
      async () => {
        const paie = (await ipc<ProjectsRead>(page, 'team_projects', { team })).projects.find((p) => p.name === 'paie');
        return paie?.access.members?.length ?? 0;
      },
      { timeout: 30_000 },
    )
    .toBe(2);

  // Carol's, in « Membres »: « Refuser ».
  window = await openTeam(page, { name: 'Acme', tab: 'Membres' });
  const request = window.getByRole('group', { name: 'Demandes d’entrée' });
  await expect(request.getByRole('group', { name: 'Code de la demande' }).getByRole('listitem')).toHaveText(carol.joinWords);
  await shots(page, 'inviter-membres-demande');
  await request.getByRole('button', { name: 'Refuser' }).click();
  await expect(request).toBeHidden({ timeout: 30_000 });
  await expect(window.getByText('Annulée : mots différents')).toBeVisible({ timeout: 30_000 });
  await expect(page.getByTestId('team-tile-count')).toHaveCount(0);
  expect((await ipc<TeamRead[]>(page, 'team_list')).find((t) => t.id === team)?.members).toBe(2);

  // The keychain keeps nothing of the test.
  const forget = async (p: Page) => {
    for (const t of await ipc<{ id: string }[]>(p, 'team_list')) await ipc(p, 'team_forget', { team: t.id });
  };
  await forget(page);
  for (const data of [bobData, carolData]) {
    page = await app.restartAs(data);
    await forget(page);
  }
});
