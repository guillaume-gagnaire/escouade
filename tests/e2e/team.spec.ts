// The team server (TS-3) on the real app, against a real `escouade-team-server` started by the test: Alice creates a
// team (its 24 words noted, three typed back), invites; Bob, a second client on a data folder of his own, joins by the
// link (he checks the team's six words) and waits, the six words of his request on his screen; Alice's app shows the
// request with the same six words, and lets him in only on « Faire entrer » (SR2-08); Bob sees it. A third
// client's request whose words differ is refused, its invitation cancelled and said so. Then the alarm of a fork as
// the window shows it. With `ESCOUADE_TEAM_SHOTS=<folder>`, the screens are kept there, dark and light.
//
// The ways in are those of Réglages › Serveurs (MT-7): « Ajouter un serveur »; the server, new, is taken first by the
// line of its log (« Prendre le serveur », MT-2), then « Créer une équipe » (no token, MT-4) and « Rejoindre avec un code »; its menu « … » for a device of one's
// account and a recovery.
//
// The server's binary is built when it is not there (`cargo build -p escouade-team-server --features test-support`). Its port: the worktree's
// last one (`ESCOUADE_PORT_BASE` + 9) when the run has a range, else one the system gives.

import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';
import { expect, test } from './fixture';
import { addTeamServer, openServers, openTeam, teamServer } from './team-window';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const SERVER = path.join(ROOT, 'src-tauri', 'target', 'debug', `escouade-team-server${process.platform === 'win32' ? '.exe' : ''}`);
const SHOTS = process.env.ESCOUADE_TEAM_SHOTS;

let server: ChildProcess | null = null;
let host = '';
let dir = '';
/** What the server wrote, for the line of its claim code. */
let said = '';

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
  if (!fs.existsSync(SERVER)) {
    execFileSync('cargo', ['build', '-p', 'escouade-team-server', '--features', 'test-support'], {
      cwd: path.join(ROOT, 'src-tauri'),
      stdio: 'inherit',
    });
  }
  dir = fs.mkdtempSync(path.join(process.env.TEMP ?? process.env.TMPDIR ?? '/tmp', 'team-server-'));
  const port = await freePort();
  host = `127.0.0.1:${port}`;
  server = spawn(SERVER, ['serve', '--data', dir, '--listen', host], { stdio: ['ignore', 'pipe', 'pipe'] });
  for (const out of [server.stdout, server.stderr]) out?.on('data', (d: Buffer) => (said += d.toString()));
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
  // Its base may be held a moment more by the system: what is left goes with the run's temporary folder.
  if (dir) fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
});

test.use({ appEnv: { ESCOUADE_TEAMS_EVERY_MS: '800' } });

/** The window of the team by its tile in the rail (TU-5). « Avancé » no longer speaks of the team. */
async function openTeams(page: Page) {
  await openTeam(page);
}

/** The window in a theme, as « Thème » sets it. */
const theme = (page: Page, t: 'dark' | 'light') =>
  page.evaluate((t) => {
    document.documentElement.dataset.theme = t;
    document.documentElement.style.colorScheme = t;
  }, t);

/** The dialog on screen, in both themes, when the run keeps the screens. */
async function shoot(page: Page, name: string) {
  if (!SHOTS) return;
  fs.mkdirSync(SHOTS, { recursive: true });
  const dialog = page.getByRole('dialog');
  for (const t of ['dark', 'light'] as const) {
    await theme(page, t);
    await page.waitForTimeout(150);
    await dialog.screenshot({ path: path.join(SHOTS, `${name}-${t}.png`), animations: 'disabled' });
  }
  await theme(page, 'dark');
}

/** The team's six words, as a card or a preview shows them. */
const sixWords = (page: Page) => page.getByRole('group', { name: 'Empreinte de l’équipe' }).first().getByRole('listitem').allTextContents();

test('a team created, an invitation, a second client that joins and is let in by the first', async ({ app }) => {
  test.setTimeout(240_000);
  let page = app.page;

  // Alice adds the team server, then creates the team under it: its address said, a name, no token.
  const added = await addTeamServer(page, host);
  await shoot(page, '01-serveur-reconnu');
  // New, it is taken first, by the line of its log (MT-2); then « Créer une équipe » from there (MT-7).
  // eslint-disable-next-line no-control-regex
  const line = /Code de prise : [A-Z0-9-]+/.exec(said.replace(/\x1b\[[0-9;]*m/g, ''))![0];
  await added.getByRole('textbox', { name: 'Ligne du code de prise' }).fill(line);
  await added.getByTestId('claim-code-go').click();
  const taken = added.getByTestId('claim-done');
  await expect(taken).toHaveAttribute('data-kind', 'team', { timeout: 30_000 });
  await taken.getByTestId('claim-team-create').click();
  await expect(page.getByTestId('create-back')).toContainText(host);
  await expect(page.getByLabel(/[Jj]eton/)).toHaveCount(0);
  await page.getByLabel('Nom de l’équipe').fill('ACME');
  await shoot(page, '02-creer');
  await page.getByRole('button', { name: 'Continuer' }).click();

  // Its 24 words, shown once; three typed back.
  const grid = page.getByRole('list', { name: 'La clé de secours' });
  await expect(grid.getByRole('listitem')).toHaveCount(24, { timeout: 30_000 });
  const words = await grid.locator('.w').allTextContents();
  await shoot(page, '03-mots');
  // The team's six words on the same sheet (SR2-09): the recovery asks for them too.
  await expect(page.getByRole('group', { name: 'Les six mots de l’équipe' }).getByRole('listitem')).toHaveCount(6);
  await page.getByLabel('J’ai noté les 24 mots et les six mots de l’équipe').check();
  await page.getByRole('button', { name: 'Continuer' }).click();
  const asked = page.getByLabel(/Mot n° \d+/);
  await expect(asked).toHaveCount(3);
  await shoot(page, '04-trois-mots');
  for (let i = 0; i < 3; i++) {
    const label = await asked.nth(i).evaluate((el) => el.closest('label')!.textContent!);
    const n = Number(/\d+/.exec(label)![0]);
    await asked.nth(i).fill(words[n - 1]);
  }
  await page.getByRole('button', { name: 'Confirmer' }).click();
  await expect(page.getByRole('heading', { name: 'L’équipe est prête' })).toBeVisible();
  const six = await sixWords(page);
  expect(six).toHaveLength(6);
  await expect(page.getByText(/Invite un second administrateur/)).toBeVisible();
  await shoot(page, '05-equipe-prete');

  // The invitation: 72 h, one use; its link and its QR code.
  await page.getByRole('button', { name: 'Inviter une personne' }).click();
  await page.getByRole('button', { name: 'Créer le lien' }).click();
  const linkField = page.getByLabel('Le lien à envoyer');
  // The app's link (SR2-08): it opens Escouade, never a page of the server.
  await expect(linkField).toHaveValue(new RegExp(`^escouade://team/join/${host.replace(/\./g, '\\.')}/[0-9a-f]{32}#s=`));
  const link = await linkField.inputValue();
  // The QR code, folded under the link.
  await page.getByText('QR code', { exact: true }).click();
  await expect(page.getByRole('img', { name: 'Ou fais scanner ce QR code' }).locator('svg')).toBeVisible();
  await expect(page.getByText(/Prêt : la demande de l’invité apparaîtra ici/)).toBeVisible();
  await shoot(page, '06-invitation');
  expect(link).not.toMatch(/https?:/);
  await expect(page.getByText(/l’invité le colle dans « Rejoindre avec un code »/)).toBeVisible();
  // The page of a link of before: a fixed text, no script to read what follows the `#`.
  const id = /\/([0-9a-f]{32})#/.exec(link)![1];
  const old = `https://${host}/join/${id}#${link.split('#')[1]}`;
  const served = await fetch(`http://${host}/join/${id}`);
  expect(served.headers.get('content-security-policy')).toContain("script-src 'none'");
  const joinPage = await served.text();
  expect(joinPage).not.toMatch(/<script|location|hash/i);
  expect(joinPage).toContain('Demande un nouveau lien');

  // Bob: a data folder of his own.
  const bobData = path.join(app.root, 'bob-data');
  fs.mkdirSync(bobData);
  fs.writeFileSync(path.join(bobData, 'settings.json'), fs.readFileSync(path.join(app.data, 'settings.json')));
  page = await app.restartAs(bobData);
  // No server yet: « Ajouter un serveur », then « Rejoindre avec un code », the link pasted (MT-7).
  await expect((await openServers(page)).getByTestId('servers-empty')).toBeVisible();
  const bobAdd = await addTeamServer(page, host);
  await bobAdd.getByRole('textbox', { name: 'Le code d’équipe, ou le lien' }).fill(link);
  await bobAdd.getByRole('button', { name: 'Continuer' }).click();
  await expect(page.getByLabel('Lien d’invitation')).toHaveValue(link);
  // The link of before: refused, with the word to ask for a new one; nothing sent.
  await page.getByLabel('Lien d’invitation').fill(old);
  await expect(page.getByText(/a l’ancienne forme/)).toBeVisible();
  await expect(page.getByRole('button', { name: 'Rejoindre', exact: true })).toBeDisabled();
  await page.getByLabel('Lien d’invitation').fill(link);
  // The six words of the link: the same as Alice's.
  await expect(page.getByText(/Vérifie ces six mots/)).toBeVisible();
  expect(await sixWords(page)).toEqual(six);
  await page.getByLabel('Nom de l’équipe sur cet appareil').fill('ACME');
  await shoot(page, '07-rejoindre');
  await page.getByRole('button', { name: 'Rejoindre', exact: true }).click();
  await expect(page.getByRole('dialog').getByRole('status')).toContainText('Lis tes six mots à la personne qui t’invite', {
    timeout: 30_000,
  });
  // The six words of his request (SR2-08), to tell Alice.
  const bobCode = page.getByRole('dialog').getByRole('group', { name: 'Code de cet appareil' });
  await expect(bobCode.getByRole('listitem')).toHaveCount(6);
  const bobWords = await bobCode.getByRole('listitem').allTextContents();
  expect(bobWords.join(' ')).not.toEqual(six.join(' '));
  await shoot(page, '08-en-attente');

  // Alice's app, online: her watch shows Bob's request with the same six words, and lets no one in by itself.
  page = await app.restartAs(app.data);
  await openTeams(page);
  const card = page.getByRole('region', { name: 'ACME' });
  const request = card.getByRole('group', { name: 'Demandes d’entrée' });
  await expect(request).toBeVisible({ timeout: 30_000 });
  await expect(request).toContainText('Nouveau membre · Membre');
  expect(await request.getByRole('group', { name: 'Code de la demande' }).getByRole('listitem').allTextContents()).toEqual(bobWords);
  await expect(card).toContainText('1 membre, ');
  await shoot(page, '08b-demande');
  // « Faire entrer »: Bob is let in; her invitation says it was used.
  await request.getByRole('button', { name: 'Faire entrer' }).click();
  await expect(request).toBeHidden({ timeout: 30_000 });
  await expect(card.getByText('Utilisée')).toBeVisible({ timeout: 30_000 });
  await expect(card).toContainText('2 membres, ', { timeout: 30_000 });
  // A second invitation, for the request whose words will differ.
  const second = await page.evaluate(
    async (team) => {
      const ipc = (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__;
      return (await ipc.invoke('team_invite', { team, role: 'member', hours: 24 })) as { url: string };
    },
    await page.evaluate(async () => {
      const ipc = (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__;
      return ((await ipc.invoke('team_list')) as { id: string }[])[0].id;
    }),
  );
  // « Ajouter un appareil » : the QR code of an own device, then a short code.
  await card.getByRole('button', { name: 'Ajouter un appareil…' }).click();
  await expect(page.getByLabel('Le lien à envoyer')).toHaveValue(/#s=.*&m=[0-9a-f]{32}$/);
  await shoot(page, '09-appareil-qr');
  await page.getByRole('tab', { name: 'Code court' }).click();
  await page.getByRole('button', { name: 'Afficher un code' }).click();
  await expect(page.getByTestId('pair-code')).toHaveText(/^[0-9A-HJKMNP-TV-Z]{5}-[0-9A-HJKMNP-TV-Z]{5}$/);
  await expect(page.getByRole('dialog').getByRole('status')).toContainText('En attente de l’autre appareil');
  await shoot(page, '10-appareil-code');

  // Bob is in: a member, the same six words.
  page = await app.restartAs(bobData);
  await openTeams(page);
  const bobCard = page.getByRole('region', { name: 'ACME' });
  await expect(bobCard.getByText('Membre', { exact: true }).first()).toBeVisible({ timeout: 30_000 });
  // The same six words, in the head of the team's window.
  await expect(page.getByRole('dialog', { name: 'ACME' })).toContainText(`empreinte ${six.join(' · ')}`);
  await shoot(page, '11-membre');
  // « Toutes les équipes »: Réglages › Serveurs, ACME under its server; the account's code (MT-8) and the screen of a
  // recovery in the server's menu « … », then « Rejoindre avec un code » (MT-7).
  await page.getByRole('button', { name: 'Toutes les équipes' }).click();
  const settings = page.getByRole('dialog', { name: 'Réglages' });
  await expect(teamServer(settings, host).getByTestId('server-team')).toContainText('ACME', { timeout: 30_000 });
  await shoot(page, '11b-serveurs');
  const more = () =>
    teamServer(settings, host)
      .getByRole('button', { name: `Plus d’actions pour ${host}` })
      .click();
  await more();
  await page.getByRole('menuitem', { name: 'Ajouter un appareil à mon compte' }).click();
  // MT-8: one code for every team of the account, shown under the servers, waiting for the new device.
  const pairing = settings.getByTestId('team-account-pairing');
  await expect(pairing.getByTestId('team-account-code')).toHaveText(/^[0-9A-Z]{5}-[0-9A-Z]{5}$/, { timeout: 30_000 });
  await expect(pairing).toContainText('En attente du nouvel appareil');
  await shoot(page, '12-code-du-compte');
  await pairing.getByRole('button', { name: 'Annuler' }).click();
  await expect(pairing).toHaveCount(0);
  await more();
  await page.getByRole('menuitem', { name: 'Récupérer une équipe' }).click();
  // Asked of who runs the server (MT-10, team-server-manage.spec.ts); a token of the console is still taken.
  await expect(page.getByTestId('recovery-ask')).toBeVisible();
  await page.getByTestId('recover-have-token').click();
  await expect(page.getByLabel(/Les six mots de l’équipe/)).toBeVisible();
  await shoot(page, '13-recuperer');
  // Back to the request, then to the servers.
  await page.getByRole('button', { name: 'Retour' }).click();
  await expect(page.getByTestId('recovery-ask')).toBeVisible();
  await page.getByRole('button', { name: 'Retour' }).click();
  // The link a second time (a third data folder would be told; here, Bob himself): refused, said.
  await teamServer(settings, host).getByRole('button', { name: 'Rejoindre avec un code' }).click();
  await settings.getByTestId('join-code-field').fill(link);
  await settings.getByRole('button', { name: 'Continuer' }).click();
  await page.getByRole('button', { name: 'Rejoindre', exact: true }).click();
  await expect(page.getByRole('dialog').getByRole('alert')).toContainText('déjà dans l’équipe');

  // The keychain keeps nothing of the test: each client forgets the team.
  const forget = (p: Page) =>
    p.evaluate(async () => {
      const ipc = (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__;
      const list = (await ipc.invoke('team_list')) as { id: string }[];
      for (const t of list) await ipc.invoke('team_forget', { team: t.id });
    });
  await forget(page);

  // Carol, a third client, asks with the second invitation; her words, compared with Alice's screen, differ.
  const carolData = path.join(app.root, 'carol-data');
  fs.mkdirSync(carolData);
  fs.writeFileSync(path.join(carolData, 'settings.json'), fs.readFileSync(path.join(app.data, 'settings.json')));
  page = await app.restartAs(carolData);
  const carol = await page.evaluate(async (link) => {
    const ipc = (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__;
    return (await ipc.invoke('team_join', { link, name: 'ACME' })) as { joinWords: string[] };
  }, second.url);
  expect(carol.joinWords).toHaveLength(6);
  page = await app.restartAs(app.data);
  await openTeams(page);
  const aliceCard = page.getByRole('region', { name: 'ACME' });
  const carolAsks = aliceCard.getByRole('group', { name: 'Demandes d’entrée' });
  await expect(carolAsks).toBeVisible({ timeout: 30_000 });
  await expect(carolAsks).toContainText('quelqu’un d’autre a le lien');
  await carolAsks.getByRole('button', { name: 'Refuser' }).click();
  await expect(carolAsks).toBeHidden({ timeout: 30_000 });
  // Refused: the invitation cancelled, the administrators told; no one more in the team.
  await expect(aliceCard.getByText('Annulée : mots différents')).toBeVisible();
  const told = aliceCard.getByRole('alert', { name: 'Invitations annulées' });
  await expect(told).toContainText('Personne n’est entré');
  await expect(told).toContainText('Par cet appareil');
  await expect(aliceCard).toContainText('2 membres, ');
  await shoot(page, '10b-annulee');
  // Carol's client: not in, and the server no longer takes her device.
  page = await app.restartAs(carolData);
  const carolList = () =>
    page.evaluate(async () => {
      const ipc = (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a?: unknown): Promise<unknown> } }).__TAURI_INTERNALS__;
      return (await ipc.invoke('team_list')) as { joined: boolean; lastError: string | null }[];
    });
  await expect.poll(async () => (await carolList())[0]?.lastError ?? '', { timeout: 30_000 }).toContain('refuse cet appareil');
  expect((await carolList())[0].joined).toBe(false);
  await forget(page);

  // The alarm of a fork, as Alice's window shows it: her teams.json says it, as her watch writes it (written while her
  // app is stopped, which would write the file again).
  const file = path.join(app.data, 'teams', 'teams.json');
  const known = JSON.parse(fs.readFileSync(file, 'utf8'));
  known[0].alarm = { kind: 'fork', epoch: 1, at: Math.floor(Date.now() / 1000) };
  fs.writeFileSync(file, JSON.stringify(known));
  page = await app.restartAs(app.data);
  await openTeams(page);
  const alarm = page.getByRole('region', { name: 'ACME' }).getByRole('alert');
  await expect(alarm).toContainText('Le serveur montre deux versions de l’équipe : contacte un administrateur.');
  await expect(alarm).toContainText('ne lit et n’envoie plus rien à l’équipe');
  await expect(page.getByRole('button', { name: 'Inviter…' })).toHaveCount(0);
  await shoot(page, '14-alerte-fourche');
  await forget(page);
});
