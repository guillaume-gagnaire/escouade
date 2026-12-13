// The website's screenshots of the team (TU-8, the pages « Rejoindre une équipe » and « Installer un serveur d'équipe » of
// the docs): the real app against a real `escouade-team-server` the test starts on this machine, in the language of each
// project of the config (fr, en). Four pictures, which cover the two widths of the window and its two themes:
//
// - `team-share`: « Partager » and its bubble, for the project open (1440, dark);
// - `team-invite`: « Inviter dans Acme », the link made and the six words (1024, dark);
// - `team-members`: the team's window at « Membres », a request to let in (1440, light);
// - `team-proposal`: a member's proposal of a project in « À toi » (1024, light).
//
// Each is the window at its width on the site's backdrop (1920 × 960, JPEG quality 85, as site-shots.spec.ts frames them).
// `npm run site-shots -- --grep "team"` takes them alone. Made-up people and projects; nothing of the machine.

import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { chromium, type Page } from '@playwright/test';
import { en } from '../../src/lib/i18n/en';
import { fr } from '../../src/lib/i18n/fr';
import { addProject, bandSeen, expect, test } from '../e2e/fixture';
import { letIn } from '../e2e/team-admit';
import { hasTestTeam } from '../e2e/team-server-bin';

const ROOT = path.resolve(import.meta.dirname, '..', '..');
const OUT = process.env.ESCOUADE_SHOTS_OUT ?? path.join(ROOT, 'website', 'public', 'images');
const SERVER = path.join(ROOT, 'src-tauri', 'target', 'debug', `escouade-team-server${process.platform === 'win32' ? '.exe' : ''}`);
const SHOT = { w: 1920, h: 960 };
/** The two widths of the window: the app's own size, and the narrow one the CI's runner gives. */
const WIDE = { w: 1440, h: 810 };
const NARROW = { w: 1024, h: 728 };

const PEOPLE = {
  lea: { userName: 'Léa Moreau', userId: '1ea0a0a0', nameAsked: true },
  bob: { userName: 'Bob Durand', userId: '5d0e77b1', nameAsked: true },
  carol: { userName: 'Carol Petit', userId: 'ca401000', nameAsked: true },
};
/** The projects, by language: the one Léa shares, the one Bob proposes. */
const NAMES = {
  fr: { shared: 'facturation', proposed: 'paie', tickets: ['Export SEPA', 'Relances des impayés'] },
  en: { shared: 'billing', proposed: 'payroll', tickets: ['SEPA export', 'Overdue reminders'] },
};

type Catalog = typeof fr;
/** A text of the app's catalog, its `{name}`s filled. */
const say = (s: string, vars: Record<string, string | number> = {}) => s.replace(/\{(\w+)\}/g, (_, k) => String(vars[k] ?? `{${k}}`));

const git = (cwd: string, ...args: string[]) =>
  execFileSync('git', ['-c', 'user.name=Demo', '-c', 'user.email=demo@example.com', ...args], { cwd, encoding: 'utf8' }).trim();

let server: ChildProcess | null = null;
let host = '';
let token = '';
let dir = '';
let origin = '';
/** The bare repositories of the run, by name. */
const bares: Record<string, string> = {};

/** A repository as its host serves it, bare, with the tickets shared by files of ESC-190 when given. */
function hosted(name: string, tickets: string[]): string {
  const work = path.join(origin, `${name}-work`);
  fs.mkdirSync(path.join(work, '.escouade', 'tickets'), { recursive: true });
  git(work, 'init', '-q', '-b', 'main');
  fs.writeFileSync(path.join(work, 'README.md'), `# ${name}\n`);
  tickets.forEach((title, i) => {
    const id = `k7m2pq9${i}`;
    fs.writeFileSync(
      path.join(work, '.escouade', 'tickets', `${id}.yml`),
      ['version: 1', `id: ${id}`, `key: TIK-${12 + i}`, `title: ${title}`, 'status: todo', `description: ${title}`, ''].join('\n'),
    );
  });
  if (!tickets.length) fs.rmSync(path.join(work, '.escouade'), { recursive: true });
  git(work, 'add', '.');
  git(work, 'commit', '-q', '-m', 'init');
  const bare = path.join(origin, `${name}.git`);
  git(origin, 'clone', '-q', '--bare', work, bare);
  return bare;
}

const freePort = () =>
  new Promise<number>((resolve) => {
    const s = net.createServer().listen(0, '127.0.0.1', () => {
      const { port } = s.address() as net.AddressInfo;
      s.close(() => resolve(port));
    });
  });

test.beforeAll(async () => {
  test.setTimeout(600_000);
  if (!hasTestTeam(SERVER)) {
    execFileSync('cargo', ['build', '-p', 'escouade-team-server', '--features', 'test-support'], {
      cwd: path.join(ROOT, 'src-tauri'),
      stdio: 'inherit',
    });
  }
  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'team-shots-'));
  const out = execFileSync(SERVER, ['test-team', '--data', dir], { encoding: 'utf8' });
  token = /^\s{4}(\S+)\s*$/m.exec(out)![1];
  const base = Number(process.env.ESCOUADE_PORT_BASE ?? 0);
  host = `127.0.0.1:${base ? base + 5 : await freePort()}`;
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
});

// The repositories' addresses on GitHub reach the bare ones of this test; no update to offer (site-shots.spec.ts).
test.use({
  appEnv: async ({ language }, use) => {
    origin = path.join(os.tmpdir(), `team-origin-${language}`);
    fs.rmSync(origin, { recursive: true, force: true });
    fs.mkdirSync(origin, { recursive: true });
    const names = NAMES[language as 'fr' | 'en'];
    const shared = hosted(names.shared, names.tickets);
    const proposed = hosted(names.proposed, []);
    bares[names.shared] = shared;
    bares[names.proposed] = proposed;
    const updates = http.createServer((_, res) =>
      res.writeHead(200, { 'Content-Type': 'application/json' }).end(JSON.stringify({ version: '0.0.1', notes: '', platforms: {} })),
    );
    await new Promise<void>((resolve) => updates.listen(0, '127.0.0.1', resolve));
    const { port } = updates.address() as net.AddressInfo;
    await use({
      ESCOUADE_UPDATE_ENDPOINT: `http://127.0.0.1:${port}/latest.json`,
      ESCOUADE_TEAMS_EVERY_MS: '800',
      GIT_CONFIG_COUNT: '2',
      GIT_CONFIG_KEY_0: `url.${shared.replace(/\\/g, '/')}.insteadOf`,
      GIT_CONFIG_VALUE_0: `https://github.com/acme/${names.shared}.git`,
      GIT_CONFIG_KEY_1: `url.${proposed.replace(/\\/g, '/')}.insteadOf`,
      GIT_CONFIG_VALUE_1: `https://github.com/acme/${names.proposed}.git`,
    });
    await new Promise((resolve) => updates.close(resolve));
  },
  // « À toi » opens with the MCP server; the band « Nouveau dans la 2.3 » already seen.
  preStart: {
    run: (root: string) => {
      bandSeen.run(root);
      return { ...PEOPLE.lea, mcpEnabled: true, theme: 'dark', sound: false };
    },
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

function withSettings(data: string, over: Record<string, unknown>, from: string) {
  const settings = JSON.parse(fs.readFileSync(path.join(from, 'settings.json'), 'utf8'));
  fs.mkdirSync(data, { recursive: true });
  fs.writeFileSync(path.join(data, 'settings.json'), JSON.stringify({ ...settings, ...over }));
}

/** A clone of `name` on GitHub (its address the test's bare repository), opened as a project. */
async function clone(page: Page, root: string, name: string, language: 'fr' | 'en'): Promise<string> {
  const repo = path.join(root, `${name}-${path.basename(root)}`);
  fs.rmSync(repo, { recursive: true, force: true });
  git(root, 'clone', '-q', bares[name], repo);
  git(repo, 'remote', 'set-url', 'origin', `https://github.com/acme/${name}.git`);
  await addProject(page, repo, { name, firstAgent: false, lang: language });
  return repo;
}

/** The window at `size` in `theme`, on the site's backdrop, at `name` (images/, images/en/). */
async function shot(page: Page, language: string, name: string, size: { w: number; h: number }, theme: 'light' | 'dark') {
  await page.evaluate((t) => {
    document.documentElement.dataset.theme = t;
    document.documentElement.style.colorScheme = t;
  }, theme);
  await page.mouse.move(size.w - 2, size.h - 2);
  await page.waitForTimeout(700);
  const png = await page.screenshot({ animations: 'disabled', caret: 'hide' });
  const file = path.join(OUT, language === 'fr' ? '' : language, `${name}.jpg`);
  const browser = await chromium.launch();
  const back = await browser.newPage({ viewport: { width: SHOT.w, height: SHOT.h }, deviceScaleFactor: 1 });
  const x = Math.round((SHOT.w - size.w) / 2);
  const y = Math.round((SHOT.h - size.h) / 2);
  await back.setContent(`<body style="margin:0;width:${SHOT.w}px;height:${SHOT.h}px;overflow:hidden;
      background:radial-gradient(ellipse at 50% 45%, #15191d 0%, #0b0d0f 60%, #08090a 100%)">
    <img src="data:image/png;base64,${png.toString('base64')}" style="position:absolute;left:${x}px;top:${y}px;
      width:${size.w}px;height:${size.h}px;border-radius:12px;
      box-shadow:0 0 0 1px rgba(255,255,255,.1),0 40px 90px -20px rgba(0,0,0,.85)"></body>`);
  await back.evaluate(() => document.images[0].decode());
  fs.mkdirSync(path.dirname(file), { recursive: true });
  await back.screenshot({ path: file, type: 'jpeg', quality: 85 });
  await browser.close();
  await page.evaluate(() => {
    delete document.documentElement.dataset.theme;
    document.documentElement.style.colorScheme = '';
  });
}

test('the website’s screenshots of the team', async ({ app, language }) => {
  test.setTimeout(600_000);
  const lang = language as 'fr' | 'en';
  const L: Catalog = (lang === 'fr' ? fr : en) as Catalog;
  const names = NAMES[lang];
  let page = app.page;

  // Léa makes Acme; Bob joins it as a member.
  const created = await ipc<{ team: { id: string } }>(page, 'team_create', {
    server: host,
    token,
    name: 'Acme',
    escrowPublic: null,
    escrowHolder: null,
  });
  const team = created.team.id;
  const invite = await ipc<{ url: string }>(page, 'team_invite', { team, role: 'member', hours: 72 });
  const bobData = path.join(app.root, 'bob-data');
  withSettings(bobData, PEOPLE.bob, app.data);
  page = await app.restartAs(bobData);
  const bob = await ipc<{ joinWords: string[] }>(page, 'team_join', { link: invite.url, name: 'Acme' });
  page = await app.restartAs(app.data);
  await letIn(page, bob.joinWords);
  await expect.poll(async () => (await ipc<{ members: number }[]>(page, 'team_list'))[0]?.members, { timeout: 60_000 }).toBe(2);

  // Bob proposes his project to the team, by the bubble.
  page = await app.restartAs(bobData);
  await expect.poll(async () => (await ipc<{ role: string }[]>(page, 'team_list'))[0]?.role, { timeout: 60_000 }).toBe('member');
  await clone(page, app.root, names.proposed, lang);
  await page.getByTestId('share-button').click();
  await page
    .getByTestId('share-bubble')
    .getByRole('button', { name: say(L.teamShare.propose.button, { team: 'Acme' }) })
    .click();
  await expect(page.getByTestId('share-proposal')).toHaveAttribute('data-state', 'pending', { timeout: 30_000 });

  // Léa opens her clone of the project she shares: « Partager » and its bubble.
  page = await app.restartAs(app.data);
  await page.setViewportSize({ width: WIDE.w, height: WIDE.h });
  await clone(page, app.root, names.shared, lang);
  const button = page.getByTestId('share-button');
  await expect(button).toHaveAttribute('data-state', 'share', { timeout: 30_000 });
  await button.click();
  const bubble = page.getByTestId('share-bubble');
  const go = bubble.getByRole('button', { name: say(L.teamShare.bubble.shareWith, { team: 'Acme' }) });
  await expect(go).toBeEnabled({ timeout: 30_000 });
  await shot(page, lang, 'team-share', WIDE, 'dark');

  // She shares it; then « Inviter dans Acme », the link made, the six words to say.
  await go.click();
  await expect(bubble).toHaveAttribute('data-view', 'shared', { timeout: 120_000 });
  await page.setViewportSize({ width: NARROW.w, height: NARROW.h });
  await bubble.getByTestId('share-invite').click();
  const form = page.getByTestId('team-invite-form');
  await form.getByRole('button', { name: L.team.invite.make }).click();
  const made = page.getByTestId('team-invite-made');
  const link = await made.getByLabel(L.team.invite.link).inputValue();
  await made.getByTestId('team-invite-copy').click();
  await expect(made.getByRole('group', { name: L.team.invite.words }).getByRole('listitem')).toHaveCount(6);
  await shot(page, lang, 'team-invite', NARROW, 'dark');
  await page.keyboard.press('Escape');

  // Carol asks with the link.
  const carolData = path.join(app.root, 'carol-data');
  withSettings(carolData, PEOPLE.carol, app.data);
  page = await app.restartAs(carolData);
  await ipc(page, 'team_join', { link, name: 'Acme' });

  // Léa: the team's window at « Membres », Carol's request in it.
  page = await app.restartAs(app.data);
  await page.setViewportSize({ width: WIDE.w, height: WIDE.h });
  const tile = page.getByTestId('team-tile');
  await expect(page.getByTestId('team-tile-count')).toHaveText('1', { timeout: 60_000 });
  await tile.click();
  const teamWindow = page.getByRole('dialog', { name: 'Acme' });
  await teamWindow.getByRole('tab', { name: new RegExp(`^${L.teamWindow.tabs.members}`) }).click();
  await expect(teamWindow.getByTestId('team-member')).toHaveCount(2, { timeout: 30_000 });
  await shot(page, lang, 'team-members', WIDE, 'light');
  await page.keyboard.press('Escape');

  // « À toi »: Bob's proposal.
  await page.setViewportSize({ width: NARROW.w, height: NARROW.h });
  await page.getByTestId('inbox-tile').click();
  const row = page.getByTestId('inbox-queue').locator('[data-testid="ivw-row"][data-source="teamProject"]');
  await expect(row).toHaveCount(1, { timeout: 60_000 });
  await row.click();
  await expect(page.getByTestId('ivw-pane')).toContainText(`https://github.com/acme/${names.proposed}.git`);
  await shot(page, lang, 'team-proposal', NARROW, 'light');
  await page.keyboard.press('Escape');

  // The keychain keeps nothing of the run.
  const forget = (p: Page) =>
    p.evaluate(async () => {
      const ipc = (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__;
      const list = (await ipc.invoke('team_list')) as { id: string }[];
      for (const t of list) await ipc.invoke('team_forget', { team: t.id });
    });
  await forget(page);
  for (const data of [bobData, carolData]) {
    page = await app.restartAs(data);
    await forget(page);
  }
});
