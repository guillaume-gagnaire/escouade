// « Gérer le serveur » of a team server (MT-10, ESC-869, docs/TEAM-MULTI.md § 13) on the real app, without its console: a
// real `escouade-team-server` (its build of the tests) with its own certificate on this computer's loopback
// (`ESCOUADE_TEAM_TEST_OWN_TLS=1`: as on a host, without listening elsewhere). Léa takes it with the line of its log, makes
// Acme there, sets its quota, reads « À toi »: Hugo, a second app, asks for the recovery of Acme; she grants it on the
// page, he brings the team back with his 24 words, without either seeing a token. She renews the certificate and Hugo's
// computer follows it alone; she backs the server up (no private key of its certificate in the file). The server is lost,
// another one new at its address: she takes it, restores the file, and Hugo's computer follows the new certificate on the
// word her computer published, without a question. Then a server restored on a backup too old (ESC-908): the alert of the
// team leads to its recovery, which shows the state found, its date and its members, Hugo who left since ticked to go;
// given up, nothing is written; confirmed, the team comes back without him. At both sizes (ESCOUADE_E2E_VIEWPORT=1024x728).
//
// The team's token is `test-team`'s. Its port: the worktree's
// `ESCOUADE_PORT_BASE` + 8, else a free one. With ESCOUADE_E2E_SHOTS=<folder>, the screens are captured, dark and light.

import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Locator, Page } from '@playwright/test';
import { addProject, expect, openSettingsPage, test } from './fixture';
import { hasTestTeam } from './team-server-bin';
import { openTeam, teamServer } from './team-window';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const TEAM_SERVER = path.join(ROOT, 'src-tauri', 'target', 'debug', `escouade-team-server${process.platform === 'win32' ? '.exe' : ''}`);
const SHOTS = process.env.ESCOUADE_E2E_SHOTS;
const SIZE = process.env.ESCOUADE_E2E_VIEWPORT ? `-${process.env.ESCOUADE_E2E_VIEWPORT.split('x')[0]}` : '';

const LEA = { userName: 'Léa Moreau', userId: '1ea0a0a0', nameAsked: true, mcpEnabled: true };
const HUGO = { userName: 'Hugo Lefèvre', userId: '4060f000', nameAsked: true };

interface Running {
  process: ChildProcess;
  /** The line of its log, pasted whole in « Prendre le serveur »: its claim code and its short fingerprint. */
  line: string;
  data: string;
}

let running: Running | null = null;
const folders: string[] = [];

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

function newData(): string {
  const dir = fs.mkdtempSync(path.join(process.env.TEMP ?? process.env.TMPDIR ?? '/tmp', 'team-manage-'));
  folders.push(dir);
  return dir;
}

async function start(data: string, host: string): Promise<Running> {
  const child = spawn(TEAM_SERVER, ['serve', '--data', data, '--listen', host], {
    stdio: ['ignore', 'pipe', 'pipe'],
    env: { ...process.env, ESCOUADE_TEAM_TEST_OWN_TLS: '1', ESCOUADE_TLS_NAMES: '127.0.0.1', NO_COLOR: '1' },
  });
  let log = '';
  for (const out of [child.stdout, child.stderr]) out.on('data', (d: Buffer) => (log += d.toString('utf8')));
  running = { process: child, line: '', data };
  for (let i = 0; i < 150; i++) {
    // Its colours taken out, as the terminal's copy does.
    const said = log.replace(/\x1b\[[0-9;]*m/g, '');
    const line = /(Code de prise : .+)/.exec(said);
    if (line && /serving/.test(said)) return Object.assign(running, { line: line[1].trim() });
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`escouade-team-server did not start on ${host}:\n${log}`);
}

async function stop() {
  const child = running?.process;
  running = null;
  if (!child?.pid || child.exitCode !== null) return;
  const gone = new Promise((r) => child.once('exit', r));
  if (process.platform === 'win32') {
    try {
      execFileSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], { stdio: 'ignore' });
    } catch {
      // Already gone.
    }
  } else child.kill();
  await Promise.race([gone, new Promise((r) => setTimeout(r, 5000))]);
}

test.beforeAll(() => {
  test.setTimeout(600_000);
  if (!hasTestTeam(TEAM_SERVER))
    execFileSync('cargo', ['build', '-p', 'escouade-team-server', '--features', 'test-support'], {
      cwd: path.join(ROOT, 'src-tauri'),
      stdio: 'inherit',
    });
});

// Each test its server: the next one may be given the same port.
test.afterEach(stop);

test.afterAll(() => {
  for (const dir of folders) fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
});

test.use({ actionTimeout: 30_000, appEnv: { ESCOUADE_TEAMS_EVERY_MS: '800' }, preStart: { run: () => LEA } });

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

/** The system's dialogs answered in the page, on the `fetch` of Tauri's IPC (as server-backup.spec.ts does). */
async function dialogsAnswer(page: Page, file: string) {
  await page.evaluate((file) => {
    const send = window.fetch.bind(window);
    window.fetch = (input, init) => {
      const command = decodeURIComponent(String(input instanceof Request ? input.url : input));
      if (/plugin:dialog\|(save|open)/.test(command))
        return Promise.resolve(
          new Response(JSON.stringify(file), { headers: { 'Content-Type': 'application/json', 'Tauri-Response': 'ok' } }),
        );
      return send(input, init);
    };
  }, file);
}

/** « Ajouter un serveur » › « Prendre le serveur », with the line of its log. */
async function take(page: Page, host: string, line: string) {
  const settings = await openSettingsPage(page, 'Serveurs');
  await settings.getByTestId('servers-add').click();
  const add = page.getByTestId('add-server');
  await add.getByTestId('add-server-address').fill(`https://${host}`);
  await add.getByTestId('add-server-submit').click();
  await expect(add.getByTestId('add-server-kind')).toHaveAttribute('data-kind', 'team', { timeout: 30_000 });
  await add.getByRole('textbox', { name: 'Ligne du code de prise' }).fill(line);
  await add.getByTestId('claim-code-go').click();
  await expect(add.getByTestId('claim-done')).toContainText('Ce poste en est le propriétaire', { timeout: 30_000 });
  // Back to the list.
  await settings.getByTestId('add-server-back').click();
}

/** Réglages › Serveurs › the server › « Gérer le serveur ». */
async function manage(page: Page, host: string): Promise<Locator> {
  const settings = await openSettingsPage(page, 'Serveurs');
  await teamServer(settings, host).getByTestId('team-server-manage').click({ timeout: 30_000 });
  await expect(settings.getByTestId('server-manage')).toBeVisible();
  return settings;
}

interface TeamRead {
  id: string;
  name: string;
  joined: boolean;
  certificateChanged?: boolean;
}

/** What this computer's core writes on the team's server goes through: it knows its certificate. */
async function reaches(page: Page, team: string): Promise<boolean> {
  try {
    await ipc(page, 'team_invite', { team, role: 'member', hours: 1 });
    return true;
  } catch {
    return false;
  }
}

/** What the server keeps of the team, in bytes: it grows with every entry written. */
async function kept(page: Page, host: string, team: string): Promise<number> {
  const view = await ipc<{ teams: { id: string; bytes: number }[] }>(page, 'team_server_manage', { server: host });
  return view.teams.find((t) => t.id === team)!.bytes;
}

/**
 * A round where each computer reads the whole team and writes nothing: a device only answers what it reads, so nothing
 * is owed any more, and all that both read is on the server. Then a quiet stretch: what the server put off (429) goes with
 * a later reading of the app itself, and the server must not have grown by then.
 */
async function settled(pages: Page[], owner: Page, host: string, team: string): Promise<boolean> {
  try {
    const before = await kept(owner, host, team);
    for (const p of pages) await ipc(p, 'team_sync', { team });
    if ((await kept(owner, host, team)) !== before) return false;
    await owner.waitForTimeout(4000);
    return (await kept(owner, host, team)) === before;
  } catch {
    // The server asks to wait (429): not a round.
    return false;
  }
}

test('a team server run from its page: quota, recovery, certificate, backup, then restored on a new one', async ({ app }, testInfo) => {
  test.setTimeout(480_000);
  const { page } = app;
  const host = `127.0.0.1:${await freePort()}`;
  const first = newData();
  const token = /^\s{4}(\S+)\s*$/m.exec(execFileSync(TEAM_SERVER, ['test-team', '--data', first], { encoding: 'utf8' }))![1];
  const server = await start(first, host);

  // Léa takes it, then makes Acme. « À toi » is in the rail, which shows with a project.
  await addProject(page, app.repo, { firstAgent: false });
  await take(page, host, server.line);
  const made = await ipc<{ team: TeamRead & { fingerprint: string[] }; words: string[] }>(page, 'team_create', {
    server: `https://${host}`,
    token,
    name: 'Acme',
    escrowPublic: null,
    escrowHolder: null,
  });

  const settings = await openSettingsPage(page, 'Serveurs');
  await expect(teamServer(settings, host).getByTestId('team-server-role')).toHaveText('Propriétaire', { timeout: 30_000 });
  await manage(page, host);
  const panel = settings.getByTestId('server-manage');
  await expect(settings.getByRole('heading', { name: 'Gérer le serveur', level: 1 })).toBeVisible();
  await expect(panel.getByTestId('server-role')).toContainText('Tu en es propriétaire');
  const row = panel.getByTestId('server-team-row');
  await expect(row).toHaveCount(1);
  await expect(row).toContainText('Acme');
  await expect(panel.getByTestId('server-audit-key')).not.toBeEmpty();

  // A quota, set here and kept by the server.
  const quota = panel.getByTestId('policy-teamBytes');
  await quota.fill('12');
  await quota.press('Enter');
  await expect
    .poll(async () => (await ipc<{ policy: { teamBytes: number } }>(page, 'team_server_manage', { server: host })).policy.teamBytes)
    .toBe(12 * 2 ** 30);
  const wide = settings.locator('#settings-panel');
  expect(await wide.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
  await shot(page, 'gerer', settings);

  // Hugo lost his devices: a new computer, which knows nothing of the server, asks for the recovery.
  const hugoData = path.join(app.root, 'hugo-data');
  fs.mkdirSync(hugoData);
  const base = JSON.parse(fs.readFileSync(path.join(app.data, 'settings.json'), 'utf8'));
  fs.writeFileSync(path.join(hugoData, 'settings.json'), JSON.stringify({ ...base, ...HUGO, mcpEnabled: false }));
  const hugo = await app.second(hugoData);
  // A member cannot: the server refuses its page and its gestures to any other account.
  await expect(ipc(hugo, 'team_server_manage', { server: host })).rejects.toThrow();
  const hugoSettings = await openSettingsPage(hugo, 'Serveurs');
  await hugoSettings.getByTestId('servers-add').click();
  const add = hugo.getByTestId('add-server');
  await add.getByTestId('add-server-address').fill(`https://${host}`);
  await add.getByTestId('add-server-submit').click();
  await expect(add.getByTestId('add-server-kind')).toHaveAttribute('data-kind', 'team', { timeout: 30_000 });
  await add.getByRole('button', { name: /Récupérer une équipe/ }).click();
  const ask = hugo.getByTestId('recovery-ask');
  // On the loopback a bare address is http (development): its scheme said.
  await ask.getByRole('textbox', { name: 'Adresse du serveur' }).fill(`https://${host}`);
  await ask.getByRole('textbox', { name: 'Identifiant de l’équipe' }).fill(made.team.id);
  await ask.getByRole('button', { name: 'Demander la récupération' }).click();
  // The server's own certificate is not known here: nothing is sent until its fingerprint is given.
  const fingerprint = (await panel.getByTestId('server-team-fingerprint').textContent())!.trim();
  await ask.getByRole('textbox', { name: 'Empreinte du serveur' }).fill(fingerprint);
  await ask.getByRole('button', { name: 'Demander la récupération' }).click();
  const pending = hugo.getByTestId('recovery-pending');
  await expect(pending).toHaveAttribute('data-state', 'waiting', { timeout: 30_000 });
  const check = /[0-9A-F]{4}-[0-9A-F]{4}/.exec((await pending.getByTestId('recovery-check').textContent())!)![0];
  await shot(hugo, 'recuperer-attente');

  // « À toi » of Léa: the team and the same code, then the page, « Accorder ».
  await page.keyboard.press('Escape');
  await page.getByTestId('inbox-tile').click();
  const item = page.getByTestId('inbox-queue').locator('[data-testid="ivw-row"][data-source="serverRecovery"]');
  await expect(item).toHaveCount(1, { timeout: 30_000 });
  await item.click();
  const pane = page.getByTestId('ivw-pane');
  await expect(pane.getByTestId('ivw-server-recovery')).toContainText(made.team.id);
  await expect(pane.getByTestId('ivw-server-recovery')).toContainText(check);
  await shot(page, 'a-toi-recuperation');
  await page.getByRole('button', { name: 'Gérer le serveur' }).first().click();
  const asked = page.getByTestId('server-recovery');
  await expect(asked).toContainText(check, { timeout: 30_000 });
  await shot(page, 'gerer-a-traiter');
  await asked.getByTestId('recovery-grant').click();
  await expect(asked).toHaveCount(0);

  // Hugo: the words of his sheet, the only key. Back in Acme, its administrator.
  await expect(pending).toHaveAttribute('data-state', 'granted', { timeout: 30_000 });
  await pending.getByTestId('recovery-words').click();
  await hugo.getByRole('textbox', { name: /^Les 24 mots/ }).fill(made.words.join(' '));
  await hugo.getByRole('textbox', { name: /^Les six mots/ }).fill(made.team.fingerprint.join(' '));
  await shot(hugo, 'recuperer-mots');
  await hugo.getByRole('button', { name: 'Voir l’état retrouvé' }).click();
  // The state first: a computer that never was in Acme has nothing to compare it to, nobody is ticked.
  const found = hugo.getByTestId('team-found');
  await expect(found.getByTestId('team-found-member')).toHaveCount(1, { timeout: 60_000 });
  await expect(found.getByTestId('team-found-date')).toContainText(/^\s*État du /);
  await expect(found.getByTestId('team-found-older')).toHaveCount(0);
  await expect(found.getByRole('checkbox').first()).not.toBeChecked();
  await found.getByTestId('team-found-go').click();
  await expect
    .poll(async () => (await ipc<TeamRead[]>(hugo, 'team_list')).find((t) => t.id === made.team.id)?.joined, { timeout: 60_000 })
    .toBe(true);
  expect(await reaches(hugo, made.team.id)).toBe(true);

  // « Renouveler le certificat »: another fingerprint, and Hugo's computer goes on without a question.
  await panel.getByTestId('server-renew').click();
  await panel.getByTestId('server-renew-go').click();
  await expect(panel.getByTestId('server-renewed')).toBeVisible({ timeout: 30_000 });
  await expect(panel.getByTestId('server-team-fingerprint')).not.toHaveText(fingerprint);
  await expect.poll(() => reaches(hugo, made.team.id), { timeout: 30_000 }).toBe(true);
  expect((await ipc<TeamRead[]>(hugo, 'team_list'))[0].certificateChanged ?? false).toBe(false);

  // The last entry both read goes in the backup: nothing is owed before it, and nothing is written until the server is lost.
  await expect.poll(() => settled([hugo, page], page, host, made.team.id), { timeout: 60_000 }).toBe(true);
  const backedUp = await kept(page, host, made.team.id);

  // « Sauvegarder »: a file of this computer, without the private key of the certificate.
  const file = testInfo.outputPath('acme.escouade-team-backup');
  fs.mkdirSync(path.dirname(file), { recursive: true });
  await dialogsAnswer(page, file);
  await panel.getByTestId('server-backup-go').click();
  await expect(panel.getByTestId('transfer-done')).toContainText('Sauvegarde gardée', { timeout: 60_000 });
  await panel.getByTestId('transfer-done').scrollIntoViewIfNeeded();
  await shot(page, 'gerer-sauvegarde', settings);
  const archive = fs.readFileSync(file);
  expect(archive.includes(Buffer.from('team.db'))).toBe(true);
  expect(archive.includes(Buffer.from('PRIVATE KEY'))).toBe(false);
  const key = fs.readFileSync(path.join(first, 'tls', 'key.pem'), 'utf8');
  expect(key).toContain('PRIVATE KEY');
  for (const line of key.split(/\r?\n/).filter((l) => l && !l.startsWith('-----'))) expect(archive.includes(Buffer.from(line))).toBe(false);
  const der = Buffer.from(key.replace(/-----[^-]+-----|\s/g, ''), 'base64');
  expect(archive.includes(der)).toBe(false);

  // The server lost, a new one at its address: taken with the line of its log, then restored from the file.
  await page.keyboard.press('Escape');
  expect(await kept(page, host, made.team.id)).toBe(backedUp);
  await stop();
  const again = await start(newData(), host);
  await take(page, host, again.line);
  await manage(page, host);
  await expect(panel.getByTestId('server-team-row')).toHaveCount(0);
  await panel.getByTestId('server-restore').click();
  await panel.getByTestId('server-restore-go').scrollIntoViewIfNeeded();
  await shot(page, 'gerer-restaurer', settings);
  await panel.getByTestId('server-restore-go').click();
  await expect(panel.getByTestId('transfer-done')).toContainText('1 équipe restaurée', { timeout: 60_000 });
  await expect(panel.getByTestId('server-team-row')).toContainText('Acme', { timeout: 30_000 });

  // Hugo's computer follows the new certificate on the word Léa's published, without a question.
  await expect.poll(() => reaches(hugo, made.team.id), { timeout: 90_000, intervals: [1000] }).toBe(true);
  await expect(hugo.getByTestId('certificate-changed')).toHaveCount(0);

  // The keychain keeps nothing of the test.
  for (const p of [page, hugo]) {
    for (const t of await ipc<TeamRead[]>(p, 'team_list')) await ipc(p, 'team_forget', { team: t.id });
    await ipc(p, 'team_forget_server', { server: host }).catch(() => {});
  }
});

test('a server restored on an older backup: the alert leads to the recovery, which shows who it brings back', async ({ app }, testInfo) => {
  test.setTimeout(480_000);
  const { page } = app;
  const host = `127.0.0.1:${await freePort()}`;
  const first = newData();
  const token = /^\s{4}(\S+)\s*$/m.exec(execFileSync(TEAM_SERVER, ['test-team', '--data', first], { encoding: 'utf8' }))![1];
  const server = await start(first, host);
  await addProject(page, app.repo, { firstAgent: false });
  await take(page, host, server.line);
  const made = await ipc<{ team: TeamRead & { fingerprint: string[] }; words: string[] }>(page, 'team_create', {
    server: `https://${host}`,
    token,
    name: 'Acme',
    escrowPublic: null,
    escrowHolder: null,
  });
  const team = made.team.id;

  // Hugo enters by the team code, under his name.
  const hugoData = path.join(app.root, 'hugo-data');
  fs.mkdirSync(hugoData);
  const base = JSON.parse(fs.readFileSync(path.join(app.data, 'settings.json'), 'utf8'));
  fs.writeFileSync(path.join(hugoData, 'settings.json'), JSON.stringify({ ...base, ...HUGO, mcpEnabled: false }));
  const hugo = await app.second(hugoData);
  const fingerprint = (await ipc<{ setup: { certificate: string } }>(page, 'team_server_manage', { server: host })).setup.certificate;
  await ipc(hugo, 'team_server_reprove', { server: `https://${host}`, pasted: fingerprint });
  await ipc(page, 'team_code_change', { team, gesture: 'new', role: 'member', expiry: null, on: null });
  const { link } = await ipc<{ link: string }>(page, 'team_code', { team });
  // The code typed, with the six words compared (ESC-910): a link leads to this machine's servers in http alone.
  await ipc(hugo, 'team_ask_by_code', {
    server: `https://${host}`,
    code: link.split('/').at(-2),
    name: HUGO.userName,
    message: '',
    words: made.team.fingerprint,
  });
  const listed = async (p: Page) =>
    (await ipc<(TeamRead & { members: number; requests?: { id: string }[]; alarm: { kind: string } | null })[]>(p, 'team_list')).find(
      (t) => t.id === team,
    );
  await expect.poll(async () => (await listed(page))?.requests?.length, { timeout: 60_000 }).toBe(1);
  await ipc(page, 'team_request_admit', { team, request: (await listed(page))!.requests![0].id, words: null });
  await expect.poll(async () => (await listed(hugo))?.joined, { timeout: 60_000 }).toBe(true);

  // Backed up with Hugo in the team; then he leaves it.
  await expect.poll(() => settled([hugo, page], page, host, team), { timeout: 60_000 }).toBe(true);
  const file = testInfo.outputPath('acme-ancienne.escouade-team-backup');
  fs.mkdirSync(path.dirname(file), { recursive: true });
  await ipc(page, 'team_server_backup', { server: host, path: file });
  await ipc(hugo, 'team_leave', { team });
  await expect.poll(async () => (await listed(page))?.members, { timeout: 60_000 }).toBe(1);

  // The server is lost; another one at its address comes back on that backup.
  await page.keyboard.press('Escape');
  await stop();
  const again = await start(newData(), host);
  await take(page, host, again.line);
  await ipc(page, 'team_server_restore', { server: host, path: file });
  await expect.poll(async () => (await listed(page))?.alarm?.kind, { timeout: 60_000 }).toMatch(/rollback|rewritten/);

  // The alert asks whether the server was restored, and leads to the recovery; the removal is folded away.
  await page.keyboard.press('Escape');
  const window = await openTeam(page, { name: 'Acme' });
  const alert = window.getByRole('alert');
  await expect(alert).toContainText('Ce serveur a-t-il été restauré depuis une sauvegarde ?');
  await expect(alert.getByRole('button', { name: 'Retirer l’équipe de cet appareil' })).toBeHidden();
  await shot(page, 'alerte-retour-arriere');
  await alert.getByTestId('alarm-recover').click();
  const ask = page.getByTestId('recovery-ask');
  await expect(ask.getByRole('textbox', { name: 'Identifiant de l’équipe' })).toHaveValue(team);
  await ask.getByRole('button', { name: 'Demander la récupération' }).click();
  // Léa runs the server: she answers her own request.
  await expect.poll(async () => (await ipc<{ id: string }[]>(page, 'team_recoveries')).length, { timeout: 30_000 }).toBe(1);
  const [{ id }] = await ipc<{ id: string }[]>(page, 'team_recoveries');
  await ipc(page, 'team_server_settle', { server: host, id, grant: true });
  const look = async () => {
    await page.getByTestId('recovery-words').click({ timeout: 30_000 });
    await page.getByRole('textbox', { name: /^Les 24 mots/ }).fill(made.words.join(' '));
    await page.getByRole('textbox', { name: /^Les six mots/ }).fill(made.team.fingerprint.join(' '));
    await page.getByRole('button', { name: 'Voir l’état retrouvé' }).click();
  };
  const before = await kept(page, host, team);
  await look();
  const found = page.getByTestId('team-found');
  await expect(found.getByTestId('team-found-date')).toContainText('État du', { timeout: 60_000 });
  await expect(found.getByTestId('team-found-older')).toContainText('Cet appareil a connu un état plus récent');
  await expect(found.getByTestId('team-found-member')).toHaveCount(2);
  await expect(found.getByRole('checkbox', { name: 'Retirer Hugo Lefèvre' })).toBeChecked();
  await expect(found.getByRole('checkbox', { name: 'Retirer Léa Moreau' })).not.toBeChecked();
  const box = page.getByRole('dialog').last();
  expect(await box.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
  await shot(page, 'etat-retrouve');

  // Given up: nothing was written, and the same request serves again.
  await found.getByTestId('team-found-cancel').click();
  await expect(page.getByText('Rien n’a été écrit.')).toBeVisible();
  expect(await kept(page, host, team)).toBe(before);
  expect((await listed(page))?.alarm).not.toBeNull();
  await look();
  await expect(found.getByRole('checkbox', { name: 'Retirer Hugo Lefèvre' })).toBeChecked({ timeout: 60_000 });
  // Her former place goes too.
  await found.getByRole('checkbox', { name: 'Retirer Léa Moreau' }).check();
  await found.getByTestId('team-found-go').click();
  await expect(page.getByRole('list', { name: 'La clé de secours' })).toBeVisible({ timeout: 90_000 });
  const back = (await listed(page))!;
  expect([back.name, back.joined, back.alarm, back.members]).toEqual(['Acme', true, null, 1]);
  const members = await ipc<{ name: string; role: string; me: boolean }[]>(page, 'team_members', { team });
  expect(members.map((m) => [m.role, m.me])).toEqual([['admin', true]]);
  expect(await reaches(page, team)).toBe(true);

  for (const p of [page, hugo]) {
    for (const t of await ipc<TeamRead[]>(p, 'team_list')) await ipc(p, 'team_forget', { team: t.id });
    await ipc(p, 'team_forget_server', { server: host }).catch(() => {});
  }
});
