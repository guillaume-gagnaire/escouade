// Réglages › Serveurs (ESC-730): laid out as the other pages of direction A. « Ajouter un serveur » (EX-1) on the right of
// the group's title once a server is known, beside the text of the empty state before; the keychain's note under the
// title; asking to remove a server opens under its row. In French and in English.
//
// MT-7 (docs/TEAM-MULTI.md § 12.1, design/team-multi `serveurs`): two blocks, « Serveurs d'équipe » and « Serveurs
// d'exécution »; under each team server its teams, the requests waiting, « Créer une équipe », « Rejoindre avec un
// code » and its menu; an execution server that is the machine of a team says so.

import fs from 'node:fs';
import path from 'node:path';
import { cleanup, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { connection, type ServerInfo } from '../../lib/connection.svelte';
import { setLang } from '../../lib/i18n';
import { adding, creating, servers } from '../../lib/servers.svelte';
import { app } from '../../lib/state.svelte';
import { menu } from '../../lib/menu.svelte';
import { joining } from '../../lib/servers.svelte';
import { teams, type TeamView } from '../../lib/teams.svelte';
import { fakeBackend, resetApp } from '../../test/ipc';
import ServersPage from './ServersPage.svelte';

const TRAVAIL: ServerInfo = {
  id: 's1',
  name: 'Travail',
  address: 'https://escouade.acme.internal',
  host: 'escouade.acme.internal',
  device: 'DESKTOP-7QK2 · Windows',
  version: '2.3.2',
  machine: { host: 'escouade', user: 'escouade' },
  active: false,
  lastSeen: 1_700_000_000_000,
};

function view(list: ServerInfo[], tokensInFile = false, teamList: TeamView[] = []) {
  return fakeBackend({
    servers_view: () => ({ servers: list, active: null, tokensInFile, thisDevice: 'D' }),
    server_forget: () => true,
    team_list: () => teamList,
    team_forget_server: () => null,
    team_server_reprove: () => null,
  });
}

/** A team of this computer, as `team_list` answers it (the values of the maquette `serveurs`, fictitious). */
function team(over: Partial<TeamView>): TeamView {
  return {
    id: (over.name ?? 'x').toLowerCase(),
    name: 'x',
    server: 'team.acme.fr',
    joined: true,
    role: 'member',
    admins: 1,
    members: 1,
    epoch: 0,
    fingerprint: [],
    head: [],
    escrow: null,
    keysInFile: false,
    recoveryConfirmed: true,
    wordsPending: false,
    recoveryOutdated: false,
    recoveryStale: false,
    alarm: null,
    invitations: [],
    admissions: [],
    refusals: [],
    joinWords: [],
    snapshotAlerts: [],
    dropAlerts: [],
    nullAlerts: [],
    lastError: null,
    ...over,
  };
}

const ADMISSION = { invitation: 'aa'.repeat(16), kind: 'member' as const, role: 'member' as const, words: [], member: 'b0b0' };
/** Acme (an administrator, a request waiting), Bureau d'études (a member), and Lab, whose request waits. */
const ACME_TEAMS = [
  team({ name: 'Acme', role: 'admin', members: 6, admissions: [ADMISSION] }),
  team({ name: 'Bureau d’études', members: 4 }),
  team({ name: 'Lab', joined: false, role: 'none' }),
];

describe('a team left, erased, or one is no longer in (MT-4, ESC-914)', () => {
  afterEach(cleanup);
  it.each([
    ['left', 'Quittée'],
    ['erased', 'Effacée'],
    ['removed', 'Plus membre'],
  ] as const)('%s: stays under its server until its copies are removed, neither entered nor waiting', async (ended, pill) => {
    setLang('fr');
    resetApp();
    adding.open = joining.open = creating.open = false;
    teams.list = [];
    teams.loaded = false;
    view([], false, [team({ name: 'Atlas', joined: false, role: 'none', ended })]);
    render(ServersPage);
    const row = await screen.findByTestId('server-ended');
    expect(row).toHaveTextContent('Atlas');
    expect(row).toHaveTextContent(pill);
    expect(row).toHaveTextContent('Ses copies restent sur ce poste');
    expect(screen.queryByTestId('server-request')).toBeNull();
    expect(screen.getByTestId('team-server-create')).toBeVisible();
  });
});

describe('Réglages › Serveurs', () => {
  beforeEach(() => {
    setLang('fr');
    resetApp();
    Object.assign(connection, { server: null, state: 'local', latency: null, problem: null });
    servers.view = null;
    adding.open = false;
    joining.open = false;
    creating.open = false;
    teams.list = [];
    teams.loaded = false;
  });
  afterEach(cleanup);

  it('with no server, says what a server is, its action beside the text, the keychain under the title', async () => {
    view([]);
    render(ServersPage);
    const empty = await screen.findByTestId('servers-empty');
    expect(empty).toHaveTextContent('Aucun serveur');
    expect(empty).toHaveTextContent('quand ce poste est éteint');
    expect(empty).toHaveTextContent('Un serveur d’équipe partage Kanban, docs et mémoire');
    // One « Ajouter un serveur », in the empty state: none on the right of the title.
    const connect = screen.getAllByTestId('servers-connect');
    expect(connect).toHaveLength(1);
    expect(empty).toContainElement(connect[0]);
    expect(screen.getByTestId('servers-keys')).toHaveTextContent(/dans le trousseau de ce poste/);
    expect(screen.queryAllByTestId('server-row')).toHaveLength(0);
    expect(screen.queryByTestId('team-servers-group')).toBeNull();
    // A new computer's way into the account of another one (ESC-909).
    expect(screen.getByText('Rejoindre mon compte par un code')).toBeVisible();
  });

  it('keeps the six words of the account joined while the page gains its first server', async () => {
    const list: TeamView[] = [];
    let answer: (v: unknown) => void = () => {};
    fakeBackend({
      servers_view: () => ({ servers: [], active: null, tokensInFile: false, thisDevice: 'D' }),
      team_list: () => list,
      team_account_join: () => new Promise((r) => (answer = r)),
    });
    render(ServersPage);
    await userEvent.click(await screen.findByText('Rejoindre mon compte par un code'));
    const form = screen.getByTestId('team-account-join');
    await userEvent.type(within(form).getByLabelText('Adresse du serveur'), 'https://team.acme.fr');
    await userEvent.type(within(form).getByLabelText('Code'), 'K7Q4M-2XZ8P');
    // Unfolded by hand, it stays so while one types.
    expect(screen.getByTestId('team-account-join-open')).toHaveAttribute('open');
    await userEvent.click(within(form).getByRole('button', { name: 'Rejoindre' }));
    // The team is read before the gesture answers: the page is no longer the empty one.
    list.push(team({ name: 'ACME', joined: false }));
    await teams.load();
    expect(await screen.findByTestId('team-servers-group')).toBeVisible();
    const words = ['bleak', 'provide', 'dream', 'frost', 'safe', 'hub'];
    answer({ server: 'team.acme.fr', words, teams: list, pins: 0 });
    const joined = await screen.findByTestId('team-account-joined');
    expect(
      within(joined)
        .getAllByRole('listitem')
        .map((w) => w.textContent),
    ).toEqual(words);
    expect(joined).toBeVisible();
  });

  it('opens « Ajouter un serveur » on its one field from the empty state, and goes back to the list', async () => {
    view([]);
    render(ServersPage);
    await userEvent.click(await screen.findByRole('button', { name: 'Ajouter un serveur' }));
    expect(app.modal).toEqual({ kind: 'settings', page: 'servers' });
    expect(adding.open).toBe(true);
    const add = await screen.findByTestId('add-server');
    // One field, the address; the kind is never asked, no SSH host listed.
    expect(within(add).getAllByRole('textbox')).toHaveLength(1);
    expect(within(add).queryAllByRole('radio')).toEqual([]);
    expect(add).toHaveTextContent('Rien de secret ne part avant que la sorte soit connue.');
    adding.open = false;
    expect(await screen.findByTestId('servers-empty')).toBeVisible();
  });

  it('lists the servers, « Ajouter un serveur » on the right of the title, and asks under the row to remove one', async () => {
    view([TRAVAIL, { ...TRAVAIL, id: 's2', name: 'Labo', address: 'https://10.4.0.12', host: '10.4.0.12' }]);
    render(ServersPage);
    const rows = await screen.findAllByTestId('server-row');
    expect(rows).toHaveLength(2);
    expect(screen.queryByTestId('servers-empty')).toBeNull();
    expect(rows[0]).toHaveTextContent('Travail');
    expect(rows[0]).toHaveTextContent('Pas connecté');
    expect(rows[0]).toHaveTextContent('https://escouade.acme.internal');
    expect(rows[0]).toHaveTextContent('Nom de ce poste : « DESKTOP-7QK2 · Windows »');
    // Under « Serveurs d'exécution »; no team server yet, said in its own block.
    const run = screen.getByTestId('servers-group');
    expect(within(run).getByRole('heading', { name: 'Serveurs d’exécution' })).toBeVisible();
    expect(run).toContainElement(rows[0]);
    expect(await screen.findByTestId('team-servers-none')).toHaveTextContent('Aucun serveur d’équipe');
    // Remove: the question opens under the row it removes, not at the foot of the page.
    const again = await screen.findAllByTestId('server-row');
    await userEvent.click(within(again[1]).getByRole('button', { name: 'Retirer' }));
    const ask = screen.getByRole('alertdialog', { name: 'Retirer Labo de ce poste ?' });
    expect(again[1]).toContainElement(ask);
    await userEvent.click(within(ask).getByRole('button', { name: 'Annuler' }));
    expect(screen.queryByRole('alertdialog')).toBeNull();
  });

  /** The window on `Travail`, whose devices are this computer's, a https one paired from it, and one paired from that. */
  function onTravail(lang: 'fr' | 'en') {
    setLang(lang);
    const here = { ...TRAVAIL, active: true };
    Object.assign(connection, { server: here, state: 'open' });
    const labo = { ...TRAVAIL, id: 's2', name: 'Labo', ssh: 'labo-gpu', host: '10.4.0.12' };
    fakeBackend({
      servers_view: () => ({ servers: [here, labo], active: 's1', tokensInFile: false, thisDevice: 'D' }),
      server_forget: () => false,
      remote_devices: () => [
        { id: 'd1', name: 'DESKTOP-7QK2 · Windows', createdAt: 1 },
        { id: 'd2', name: 'DESKTOP-7QK2 · https', createdAt: 2, pairedBy: 'd1' },
        { id: 'd3', name: 'Pixel 8', createdAt: 3, pairedBy: 'd2' },
        { id: 'd4', name: 'Portable', createdAt: 4 },
      ],
    });
  }

  // ESC-892: leaving of itself, this computer's device goes alone; the devices paired from it stay, said before.
  for (const [lang, title, keeps, unreachable] of [
    [
      'fr',
      'Retirer Travail de ce poste ?',
      'Les appareils appairés depuis cet espace (DESKTOP-7QK2 · https, Pixel 8) restent appairés.',
      'révoque ce poste depuis un autre appareil, dans Réglages › Appareils.',
    ],
    [
      'en',
      'Remove Travail from this computer?',
      'The devices paired from this space (DESKTOP-7QK2 · https, Pixel 8) stay paired.',
      'revoke this computer from another device, in Settings › Devices.',
    ],
  ] as const) {
    it(`says, removing a space, that the devices paired from it stay paired (${lang})`, async () => {
      onTravail(lang);
      render(ServersPage);
      const rows = await screen.findAllByTestId('server-row');
      await userEvent.click(within(rows[0]).getByRole('button', { name: lang === 'fr' ? 'Retirer' : 'Remove' }));
      const ask = screen.getByRole('alertdialog', { name: title });
      expect(await within(ask).findByTestId('server-keeps')).toHaveTextContent(keeps);
      expect(ask).not.toHaveTextContent('escouade-server');
      await userEvent.click(within(ask).getByRole('button', { name: lang === 'fr' ? 'Annuler' : 'Cancel' }));
      // A space that does not answer: nothing said of its devices; removed, unreachable, never a command to type.
      await userEvent.click(within(rows[1]).getByRole('button', { name: lang === 'fr' ? 'Retirer' : 'Remove' }));
      const other = screen.getByRole('alertdialog');
      expect(within(other).queryByTestId('server-keeps')).toBeNull();
      app.toasts = [];
      await userEvent.click(within(other).getAllByRole('button', { name: lang === 'fr' ? 'Retirer' : 'Remove' })[0]);
      await vi.waitFor(() => expect(app.toasts.map((x) => x.text).join()).toContain(unreachable));
      expect(app.toasts.map((x) => x.text).join()).not.toContain('escouade-server');
    });
  }

  it('says where the tokens are kept when this computer has no keychain', async () => {
    view([TRAVAIL], true);
    render(ServersPage);
    await screen.findAllByTestId('server-row');
    expect(screen.getByText(/Pas de trousseau sur ce poste/)).toBeVisible();
  });

  it('in English', async () => {
    setLang('en');
    view([]);
    render(ServersPage);
    const empty = await screen.findByTestId('servers-empty');
    expect(empty).toHaveTextContent('No servers');
    expect(within(empty).getByRole('button', { name: 'Add a server' })).toBeVisible();
  });

  it('shows the two kinds: a team server with its teams and the request waiting, and an execution server', async () => {
    view([TRAVAIL], false, ACME_TEAMS);
    render(ServersPage);
    const block = await screen.findByTestId('team-servers-group');
    expect(within(block).getByRole('heading', { name: 'Serveurs d’équipe' })).toBeVisible();
    expect(block).toHaveTextContent('Kanban, docs et mémoire partagés avec ton équipe');
    const server = await within(block).findByTestId('team-server');
    expect(server).toHaveAttribute('data-host', 'team.acme.fr');
    expect(server).toHaveTextContent('team.acme.fr');
    expect(server).toHaveTextContent('Connecté');
    expect(server).toHaveTextContent('Serveur d’équipe · 2 équipes sur ce poste');
    // Its teams, a line each: the plaque, the name, the role, the members, what waits, « Ouvrir ».
    const rows = within(server).getAllByTestId('server-team');
    expect(rows.map((r) => r.dataset.team)).toEqual(['Acme', 'Bureau d’études']);
    expect(rows[0]).toHaveTextContent('Administrateur · 6 membres');
    expect(within(rows[0]).getByTestId('server-team-waiting')).toHaveTextContent('1 demande');
    expect(rows[1]).toHaveTextContent('Membre · 4 membres');
    expect(within(rows[1]).queryByTestId('server-team-waiting')).toBeNull();
    // The request of this account, waiting.
    const request = within(server).getByTestId('server-request');
    expect(request).toHaveTextContent('Lab');
    expect(request).toHaveTextContent('En attente');
    expect(request).toHaveTextContent('Ta demande attend un administrateur');
    // The two ways in, under the server.
    expect(within(server).getByRole('button', { name: 'Créer une équipe' })).toBeVisible();
    expect(within(server).getByRole('button', { name: 'Rejoindre avec un code' })).toBeVisible();
    // The execution server, in its own block, by its https address.
    const run = screen.getByTestId('servers-group');
    expect(within(run).getByRole('heading', { name: 'Serveurs d’exécution' })).toBeVisible();
    expect(within(run).getByTestId('server-row')).toHaveTextContent('https://escouade.acme.internal');
    expect(block.compareDocumentPosition(run) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(screen.queryByTestId('servers-empty')).toBeNull();
  });

  it('leads each gesture under a team server where it belongs', async () => {
    view([], false, ACME_TEAMS);
    render(ServersPage);
    const server = await screen.findByTestId('team-server');
    await userEvent.click(within(within(server).getAllByTestId('server-team')[0]).getByRole('button', { name: 'Ouvrir' }));
    expect(app.modal).toEqual({ kind: 'team', step: 'home', teamId: 'acme' });
    await userEvent.click(within(within(server).getByTestId('server-request')).getByRole('button', { name: 'Voir la demande' }));
    expect(app.modal).toEqual({ kind: 'team', step: 'home', teamId: 'lab' });
    await userEvent.click(within(server).getByRole('button', { name: 'Créer une équipe' }));
    expect(creating).toMatchObject({ open: true, server: 'team.acme.fr', step: 'name' });
    // In place of the list, on its name; the list again.
    expect(await screen.findByTestId('create-team')).toBeVisible();
    creating.open = false;
    await userEvent.click(await screen.findByTestId('team-server-join'));
    expect(app.modal).toEqual({ kind: 'settings', page: 'servers' });
    expect(joining).toEqual({ open: true, server: 'team.acme.fr', code: '', team: '' });
    // « Rejoindre avec un code » in place of the list: the code or the link, an invitation link on to « Rejoindre ».
    const page = await screen.findByTestId('join-page');
    const link = 'escouade://team/join/team.acme.fr/00112233445566778899aabbccddeeff#s=AAAA&t=BBBB';
    await userEvent.type(within(page).getByRole('textbox', { name: 'Le code d’équipe, ou le lien' }), link);
    await userEvent.click(within(page).getByRole('button', { name: 'Continuer' }));
    expect(app.modal).toEqual({ kind: 'team', step: 'join', link });
  });

  it('has a menu « … » per team server: a device of my account, recover a team, remove from this computer', async () => {
    const backend = view([], false, ACME_TEAMS);
    render(ServersPage);
    const server = await screen.findByTestId('team-server');
    await userEvent.click(within(server).getByRole('button', { name: 'Plus d’actions pour team.acme.fr' }));
    const items = menu.open!.items.filter((i) => !i.separator);
    expect(items.map((i) => i.label)).toEqual([
      'Ajouter un appareil à mon compte',
      'Appareils du compte',
      'Récupérer une équipe',
      'Retirer de ce poste',
    ]);
    // The account's code (MT-8), shown under the servers.
    items[0].onClick!();
    await vi.waitFor(() => expect(backend.called('team_account_pair_start')[0]?.args).toEqual({ server: 'team.acme.fr' }));
    items[2].onClick!();
    expect(app.modal).toEqual({ kind: 'team', step: 'recover', server: 'team.acme.fr' });
    items[3].onClick!();
    const ask = await screen.findByRole('alertdialog', { name: 'Retirer team.acme.fr de ce poste ?' });
    expect(ask).toHaveTextContent('Tu restes dans ces équipes');
    await userEvent.click(within(ask).getByRole('button', { name: 'Retirer de ce poste' }));
    await vi.waitFor(() => expect(backend.called('team_forget_server')[0]?.args).toEqual({ server: 'team.acme.fr' }));
  });

  it('says a team server unreachable with what its reading said', async () => {
    view([], false, [team({ name: 'Acme', lastError: 'Le serveur d’équipe ne répond pas : délai dépassé' })]);
    render(ServersPage);
    const server = await screen.findByTestId('team-server');
    expect(server).toHaveTextContent('Injoignable');
    expect(server).toHaveTextContent('Le serveur d’équipe ne répond pas : délai dépassé');
  });

  it('proves a server again once the file of the fingerprints was lost, and says a refused device still to take out (ESC-909)', async () => {
    const backend = view([], false, [team({ name: 'Acme', pinsLost: true, accountOwed: true })]);
    render(ServersPage);
    const server = await screen.findByTestId('team-server');
    expect(within(server).getByTestId('account-owed')).toHaveTextContent('Un appareil refusé reste à sortir de ton compte');
    const form = within(server).getByTestId('pins-lost');
    await userEvent.type(within(form).getByRole('textbox', { name: 'Empreinte du serveur' }), 'AB3D-EF5G');
    await userEvent.click(within(form).getByRole('button'));
    await vi.waitFor(() => expect(backend.called('team_server_reprove')[0]?.args).toEqual({ server: 'team.acme.fr', pasted: 'AB3D-EF5G' }));
  });

  it('says of an execution server that it is the machine of a team, read from its own core', async () => {
    const here = { ...TRAVAIL, active: true };
    Object.assign(connection, { server: here, state: 'open' });
    fakeBackend({
      servers_view: () => ({ servers: [here], active: 's1', tokensInFile: false, thisDevice: 'D' }),
      // The window is on Travail: its core answers its teams, where it is the machine of Acme.
      team_list: () => [team({ name: 'Acme', role: 'service' })],
    });
    render(ServersPage);
    const row = await screen.findByTestId('server-row');
    expect(await within(row).findByTestId('server-machine-of')).toHaveTextContent('Machine de l’équipe Acme');
  });

  it('never writes « Escouade ? » under a server whose version is unknown (ESC-978)', async () => {
    const { version: _v, ...unknown } = TRAVAIL;
    view([unknown, { ...unknown, id: 's2', name: 'Labo', lastSeen: undefined }]);
    render(ServersPage);
    const rows = await screen.findAllByTestId('server-row');
    for (const row of rows) expect(row).not.toHaveTextContent('Escouade ?');
    expect(rows[0]).toHaveTextContent(/Vu le .+ · Nom de ce poste : « DESKTOP-7QK2 · Windows »/);
    expect(within(rows[1]).getByText('Nom de ce poste : « DESKTOP-7QK2 · Windows »')).toBeVisible();
  });

  it('takes the version of the open connection when the list does not know it (ESC-978)', async () => {
    const { version: _v, lastSeen: _l, ...unknown } = TRAVAIL;
    const here = { ...unknown, active: true };
    Object.assign(connection, { server: { ...here, version: '2.3.0' }, state: 'open', latency: 42 });
    fakeBackend({ servers_view: () => ({ servers: [here], active: 's1', tokensInFile: false, thisDevice: 'D' }), team_list: () => [] });
    render(ServersPage);
    const row = await screen.findByTestId('server-row');
    expect(row).toHaveTextContent('Escouade 2.3.0 · 42 ms · Nom de ce poste');
  });

  it('draws « Connecté » with its own pill, never the amber counter that pulses (ESC-978)', async () => {
    const here = { ...TRAVAIL, active: true };
    Object.assign(connection, { server: here, state: 'open' });
    fakeBackend({ servers_view: () => ({ servers: [here], active: 's1', tokensInFile: false, thisDevice: 'D' }), team_list: () => [] });
    render(ServersPage);
    const row = await screen.findByTestId('server-row');
    const pill = within(row).getByText('Connecté').closest('.pill')!;
    expect(pill).toHaveClass('ok');
    expect(pill).not.toHaveClass('count-badge');
    // jsdom runs neither app.css nor the component's style: read as written. The global counter is no longer `.pill`, so
    // nothing amber nor pulsing reaches a pill of state; the pill `ok` itself draws no background.
    const css = (file: string) => fs.readFileSync(path.resolve(import.meta.dirname, file), 'utf8');
    expect(css('../../app.css')).not.toMatch(/(^|[\s,}])\.pill\b/m);
    const ok = /\.pill\.ok \{([^}]*)\}/.exec(css('ServersPage.svelte'))?.[1] ?? '';
    expect(ok).toMatch(/color: var\(--run\)/);
    expect(ok).not.toMatch(/background|animation/);
  });

  it('shows the two kinds in English', async () => {
    setLang('en');
    view([TRAVAIL], false, ACME_TEAMS);
    render(ServersPage);
    const block = await screen.findByTestId('team-servers-group');
    expect(within(block).getByRole('heading', { name: 'Team servers' })).toBeVisible();
    const server = await within(block).findByTestId('team-server');
    expect(server).toHaveTextContent('Team server · 2 teams on this computer');
    expect(within(server).getAllByTestId('server-team')[0]).toHaveTextContent('Administrator · 6 members');
    expect(within(server).getAllByTestId('server-team')[0]).toHaveTextContent('1 request');
    expect(within(server).getByTestId('server-request')).toHaveTextContent('Your request is waiting for an administrator');
    expect(within(server).getByRole('button', { name: 'Create a team' })).toBeVisible();
    expect(within(server).getByRole('button', { name: 'Join with a code' })).toBeVisible();
    expect(within(screen.getByTestId('servers-group')).getByRole('heading', { name: 'Execution servers' })).toBeVisible();
  });
});
