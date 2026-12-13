// « Ramener en local » (MT-0, docs/TEAM-MULTI.md §11) on the real app, against a real `escouade-team-server` of today
// (protocol 2, its team made by `test-team`) started by the test. Léa, the administrator of Acme, shares her clone of « facturation » (two tickets of
// `.escouade/tickets/`, a page of the spec and a memory of `.escouade/memory/`), adds a ticket to the team's Kanban and a
// page to the spec, and takes the memory out of the repository: it is the team's now. Then, from the bubble of
// « Partager »: « Ramener en local », whose confirmation says what is written and what is lost. The server is stopped:
// the gesture needs nothing of it. The folder holds the three tickets (the two ids kept, unfrozen), the spec, and the
// memory with its provenance; the key `team` of `.escouade.yml` is gone; the Kanban is local (the button says
// « Partager » again). The server back, the team's list still holds the project, as before; the gesture once more is
// refused, nothing doubled.
//
// The server's port: the worktree's range (`ESCOUADE_PORT_BASE` + 4, as `team-share.spec.ts`: the specs run one at a
// time) when the run has one, else one the system gives.

import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import { addProject, expect, test } from './fixture';
import { hasTestTeam } from './team-server-bin';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const SERVER = path.join(ROOT, 'src-tauri', 'target', 'debug', `escouade-team-server${process.platform === 'win32' ? '.exe' : ''}`);

const URL = 'https://github.com/acme/facturation.git';
const ORIGIN = path.join(os.tmpdir(), `escouade-e2e-team-home-${process.env.ESCOUADE_PORT_BASE ?? 'any'}`);
const BARE = path.join(ORIGIN, 'facturation.git');
const LEA = { userName: 'Léa Moreau', userId: '1ea0a0a0', nameAsked: true };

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
const MEMORY = [
  '---',
  'name: sepa-d-abord',
  'description: Lancer les tests SEPA avant les autres',
  'metadata:',
  '  type: feedback',
  '---',
  '',
  'Les tests SEPA d’abord : ils cassent le plus souvent.',
  '',
].join('\n');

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
  // « facturation » as its host serves it: two tickets shared by files, a page of the spec and a memory, committed.
  fs.rmSync(ORIGIN, { recursive: true, force: true });
  const work = path.join(ORIGIN, 'work');
  fs.mkdirSync(path.join(work, '.escouade', 'tickets'), { recursive: true });
  git(work, 'init', '-q', '-b', 'main');
  fs.writeFileSync(path.join(work, 'README.md'), '# facturation\n');
  fs.writeFileSync(path.join(work, '.escouade', 'tickets', 'k7m2pq9x.yml'), ticketFile('k7m2pq9x', 'FAC-12', 'Export SEPA'));
  fs.writeFileSync(path.join(work, '.escouade', 'tickets', 'r4tz8wn3.yml'), ticketFile('r4tz8wn3', 'FAC-13', 'Relances impayées'));
  fs.mkdirSync(path.join(work, '.escouade', 'spec', 'general'), { recursive: true });
  fs.writeFileSync(path.join(work, '.escouade', 'spec', 'general', 'accueil.md'), PAGE);
  fs.mkdirSync(path.join(work, '.escouade', 'memory'), { recursive: true });
  fs.writeFileSync(path.join(work, '.escouade', 'memory', 'sepa-d-abord.md'), MEMORY);
  git(work, 'add', '.');
  git(work, 'commit', '-q', '-m', 'init');
  git(ORIGIN, 'clone', '-q', '--bare', work, BARE);

  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'team-home-'));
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

function withSettings(data: string, over: Record<string, unknown>) {
  const settings = JSON.parse(fs.readFileSync(path.join(data, 'settings.json'), 'utf8'));
  fs.writeFileSync(path.join(data, 'settings.json'), JSON.stringify({ ...settings, ...over }));
}

async function projectId(data: string, repo: string): Promise<string> {
  let id = '';
  await expect
    .poll(
      () => {
        try {
          const state = JSON.parse(fs.readFileSync(path.join(data, 'state.json'), 'utf8')) as { projects?: { id: string; path: string }[] };
          const same = (a: string) => path.resolve(a).toLowerCase() === path.resolve(repo).toLowerCase();
          id = state.projects?.find((p) => same(p.path))?.id ?? '';
        } catch {
          id = '';
        }
        return id;
      },
      { timeout: 30_000 },
    )
    .not.toBe('');
  return id;
}

interface HomePreview {
  tickets: { id: string; key: string; title: string; same: boolean }[];
  docs: string[];
  memories: { name: string }[];
  teamKey: boolean;
  lost: string[];
}

test('« Ramener en local » brings a shared project back to its folder, the team server untouched', async ({ app }) => {
  test.setTimeout(400_000);
  withSettings(app.data, LEA);
  let page = await app.restartAs(app.data);

  const created = await ipc<{ team: { id: string } }>(page, 'team_create', {
    server: host,
    token,
    name: 'Acme',
    escrowPublic: null,
    escrowHolder: null,
  });
  const team = created.team.id;

  // Her clone of « facturation », shared with Acme: its two tickets and its memory go to the team.
  const repo = path.join(app.root, 'facturation');
  git(app.root, 'clone', '-q', BARE, repo);
  git(repo, 'remote', 'set-url', 'origin', URL);
  await addProject(page, repo, { name: 'facturation', firstAgent: false });
  const project = await projectId(app.data, repo);
  await ipc(page, 'team_share', { project, team, choice: null });
  await expect(page.getByTestId('share-button')).toHaveAttribute('data-state', 'shared', { timeout: 60_000 });

  // On the team's Kanban, a third ticket; in the spec, a new page; the memory out of the repository, the team's alone.
  await ipc(page, 'ticket_create', { projectId: project, draft: { title: 'Prélèvements', maxLoops: 3 } });
  fs.writeFileSync(
    path.join(repo, '.escouade', 'spec', 'general', 'prelevements.md'),
    ['---', 'title: "Prélèvements"', 'subject: "Général"', '---', '', 'Les prélèvements SEPA.', ''].join('\n'),
  );
  fs.rmSync(path.join(repo, '.escouade', 'memory', 'sepa-d-abord.md'));
  await expect
    .poll(async () => (await ipc<HomePreview>(page, 'team_home_preview', { project })).tickets.length, { timeout: 60_000 })
    .toBe(3);
  const listedBefore = (await ipc<{ projects: { id: string; name: string }[] }>(page, 'team_projects', { team })).projects.map(
    (p) => `${p.id} ${p.name}`,
  );
  expect(listedBefore).toHaveLength(1);
  const before = await ipc<HomePreview>(page, 'team_home_preview', { project });
  expect(before.tickets.map((t) => t.id)).toEqual(expect.arrayContaining(['k7m2pq9x', 'r4tz8wn3']));
  expect(before.memories.map((m) => m.name)).toEqual(['sepa-d-abord']);
  expect(before.teamKey).toBe(true);

  // The bubble of « Partager »: « Ramener en local », and its confirmation.
  const button = page.getByTestId('share-button');
  await button.click();
  const shared = page.getByRole('dialog', { name: 'facturation est partagé avec Acme' });
  await shared.getByTestId('share-home').click();
  const confirm = page.getByRole('dialog', { name: 'Ramener facturation en local' });
  await expect(confirm).toContainText('Le serveur de Acme n’est pas touché');
  const written = confirm.getByTestId('share-home-written');
  await expect(written).toContainText('3 tickets dans .escouade/tickets/, ids gardés');
  await expect(written).toContainText('1 souvenir dans .escouade/memory/, avec sa provenance');
  await expect(written).toContainText('La clé team de .escouade.yml est retirée');
  const lost = confirm.getByTestId('share-home-lost');
  for (const l of [
    'l’historique des opérations',
    'les prises en cours',
    'les commits nuls et les invitations',
    'les coûts envoyés',
    'le fil de l’Overseer d’équipe',
  ]) {
    await expect(lost).toContainText(l);
  }

  // The server stopped: the gesture needs nothing of it.
  await stopServer();
  await confirm.getByTestId('share-home-go').click();
  await expect(page.getByTestId('share-bubble')).toBeHidden({ timeout: 60_000 });
  await expect(button).toHaveAttribute('data-state', 'share', { timeout: 30_000 });

  // The folder: the three tickets (the two ids kept, unfrozen), the spec, the memory with its provenance.
  const tickets = path.join(repo, '.escouade', 'tickets');
  const files = fs.readdirSync(tickets).filter((f) => f.endsWith('.yml'));
  expect(files).toHaveLength(3);
  expect(files).toEqual(expect.arrayContaining(['k7m2pq9x.yml', 'r4tz8wn3.yml']));
  const bail = fs.readFileSync(path.join(tickets, 'k7m2pq9x.yml'), 'utf8');
  expect(bail).not.toContain('# Frozen');
  expect(bail).toContain('title: Export SEPA');
  const third = files.find((f) => f !== 'k7m2pq9x.yml' && f !== 'r4tz8wn3.yml')!;
  expect(fs.readFileSync(path.join(tickets, third), 'utf8')).toContain('title: Prélèvements');
  expect(fs.existsSync(path.join(repo, '.escouade', 'spec', 'general', 'prelevements.md'))).toBe(true);
  const memory = fs.readFileSync(path.join(repo, '.escouade', 'memory', 'sepa-d-abord.md'), 'utf8');
  expect(memory).toContain('Les tests SEPA d’abord');
  expect(memory).toContain('Provenance : mémoire de l’équipe « Acme »');
  expect(memory).toContain('Léa Moreau');
  expect(fs.readFileSync(path.join(repo, '.escouade.yml'), 'utf8')).not.toContain(team);
  // Nothing committed: git shows what changed.
  expect(git(repo, 'log', '--oneline').split('\n')).toHaveLength(1);

  // The server back: the team's list holds the project as before.
  await startServer();
  await expect
    .poll(
      async () =>
        (await ipc<{ projects: { id: string; name: string }[] }>(page, 'team_projects', { team })).projects.map((p) => `${p.id} ${p.name}`),
      { timeout: 60_000 },
    )
    .toEqual(listedBefore);
  // Once more: refused, nothing doubled.
  await expect(ipc(page, 'team_home', { project })).rejects.toThrow(/déjà local/);
  expect(fs.readdirSync(tickets).filter((f) => f.endsWith('.yml'))).toHaveLength(3);

  // The keychain keeps nothing of the test.
  await page.evaluate(async () => {
    const ipc = (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__;
    const list = (await ipc.invoke('team_list')) as { id: string }[];
    for (const t of list) await ipc.invoke('team_forget', { team: t.id });
  });
});
