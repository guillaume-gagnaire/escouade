// « Gérer le serveur » (MT-10, docs/TEAM-MULTI.md § 13, design/team-multi `gerer`): what the owner and the operators of a
// team server set without its console, and what the others ask of them. Fictitious ids and keys only.

import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../../../lib/i18n';
import { menu } from '../../../lib/menu.svelte';
import { app } from '../../../lib/state.svelte';
import { bytesTyped, GIB, inUnit, MIB, shortId, type ServerManageView } from '../../../lib/team-server-manage';
import { fakeBackend, resetApp } from '../../../test/ipc';
import ServerManage from './ServerManage.svelte';

const picked = vi.hoisted(() => ({ open: null as string | null, save: null as string | null }));
vi.mock('../../../lib/poste/say', () => ({
  pickHere: async () => picked.open,
  pickSaveHere: async () => picked.save,
  openOutside: async () => {},
}));

const ME = 'aa'.repeat(16);
const HUGO = 'bb'.repeat(16);
const ACME = '11'.repeat(16);
const HIDDEN = '2a9c00000000000000000000000000d4';
const PROJECT = '77'.repeat(16);

const base = (): ServerManageView => ({
  server: 'team.acme.fr',
  role: 'owner',
  account: ME,
  policy: {
    creators: 'allowed',
    signup: 'gesture',
    teamBytes: 2 * GIB,
    serverBytes: 40 * GIB,
    maxTeams: 100,
    teamsPerAccount: 3,
    maxFile: 100 * MIB,
    usedBytes: 6.2 * GIB,
  },
  roles: [{ account: ME, role: 'owner', since: 1, me: true }],
  people: [
    { account: ME, name: 'Léa Moreau' },
    { account: HUGO, name: 'Hugo Lefèvre' },
  ],
  teams: [
    { id: ACME, name: 'Acme', accounts: 3, devices: 5, bytes: 12 * MIB, createdAt: 1_790_000_000, suspendedAt: null, quota: null },
    { id: HIDDEN, name: null, accounts: 1, devices: 1, bytes: 1 * MIB, createdAt: 1_790_000_000, suspendedAt: null, quota: null },
  ],
  setup: {
    version: '2.4.0',
    listen: '0.0.0.0:8443',
    tls: 'own',
    behindProxy: false,
    database: 'sqlite',
    files: 'disk',
    s3: null,
    audit: [],
    auditIp: 'truncated',
    certificate: 'AB3D-EF5G-HJ6K-MN7P',
    certificateNames: ['team.acme.fr'],
    certificateRenewed: null,
    backupAt: null,
  },
  auditKey: { emitter: 'server-0011223344556677', publicKey: 'ed25519:FICTIVE=' },
  recoveries: [],
  entries: [],
});

let view: ServerManageView;
let over: Record<string, (a: any) => unknown>;
const answer = (change: (v: ServerManageView) => void) => {
  change(view);
  return structuredClone(view);
};

function open() {
  const backend = fakeBackend({
    team_server_manage: () => structuredClone(view),
    team_server_update: () => ({ current: '2.4.0', latest: '2.4.0', newer: false, way: 'program', error: null, restarts: null }),
    team_server_transfer: () => null,
    ...over,
  });
  render(ServerManage, { server: 'team.acme.fr' });
  return backend;
}

beforeEach(() => {
  setLang('fr');
  resetApp();
  view = base();
  over = {};
  picked.open = picked.save = null;
});
afterEach(cleanup);

describe('« Gérer le serveur »', () => {
  it('says the role, the policy, the teams (a name only for a member), the deployment and the audit key', async () => {
    open();
    expect(await screen.findByTestId('server-role')).toHaveTextContent('Tu en es propriétaire.');
    expect(screen.getByTestId('policy-creators')).toHaveValue('allowed');
    expect(screen.getByTestId('policy-teamBytes')).toHaveValue('2');
    expect(screen.getByTestId('policy-serverBytes')).toHaveValue('40');
    expect(screen.getByText('6,2 Go utilisés')).toBeInTheDocument();
    expect(screen.getByTestId('policy-maxFile')).toHaveValue('100');
    const [acme, hidden] = screen.getAllByTestId('server-team-row');
    expect(acme).toHaveTextContent('Acme');
    expect(acme).toHaveTextContent('Tu en es membre');
    expect(acme).toHaveTextContent('3 comptes · 5 appareils');
    expect(hidden).toHaveTextContent('2a9c00…00d4');
    expect(hidden).toHaveTextContent('nom chiffré');
    const setup = screen.getByTestId('server-setup');
    for (const said of ['0.0.0.0:8443', 'Son propre certificat', 'SQLite', 'Sur son disque', 'Tronquées'])
      expect(setup).toHaveTextContent(said);
    expect(screen.getByTestId('server-audit-key')).toHaveTextContent('server-0011223344556677 ed25519:FICTIVE=');
    expect(screen.queryByTestId('server-asks')).toBeNull();
    await waitFor(() => expect(screen.getByTestId('server-version')).toHaveTextContent('escouade-team-server 2.4.0 · à jour'));
  });

  it('saves a quota when its field is left, the rest of the policy unchanged; a size that is none is said', async () => {
    over.team_server_policy = (a) => answer((v) => Object.assign(v.policy, a.policy));
    const be = open();
    const field = await screen.findByTestId('policy-teamBytes');
    await userEvent.clear(field);
    await userEvent.type(field, '0');
    await userEvent.tab();
    expect(await screen.findByRole('alert')).toHaveTextContent('Un nombre plus grand que zéro.');
    expect(be.called('team_server_policy')).toHaveLength(0);
    await userEvent.clear(field);
    await userEvent.type(field, '2,5');
    await userEvent.tab();
    await waitFor(() => expect(be.called('team_server_policy')).toHaveLength(1));
    expect(be.called('team_server_policy')[0].args).toEqual({
      server: 'team.acme.fr',
      policy: {
        creators: 'allowed',
        teamBytes: 2.5 * GIB,
        serverBytes: 40 * GIB,
        maxTeams: 100,
        teamsPerAccount: 3,
        maxFile: 100 * MIB,
      },
    });
  });

  it('takes a cap away when its field is emptied, the server’s or its number of teams', async () => {
    over.team_server_policy = (a) => answer((v) => Object.assign(v.policy, a.policy));
    const be = open();
    for (const [i, key] of (['serverBytes', 'maxTeams'] as const).entries()) {
      await userEvent.clear(await screen.findByTestId(`policy-${key}`));
      await userEvent.tab();
      await waitFor(() => expect(be.called('team_server_policy')).toHaveLength(i + 1));
      expect(be.called('team_server_policy')[i].args.policy).toMatchObject({ [key]: 0 });
      expect(screen.getByTestId(`policy-${key}`)).toHaveValue('');
      expect(screen.getByTestId(`policy-${key}`)).toHaveAttribute('placeholder', 'Sans limite');
      expect(screen.queryByRole('alert')).toBeNull();
    }
  });

  it('names an operator among the people of one’s teams, and takes the role back', async () => {
    over.team_server_role = (a) =>
      answer((v) => {
        v.roles = v.roles.filter((r) => r.account !== a.account);
        if (a.on) v.roles.push({ account: a.account, role: a.role, since: 2, me: false });
      });
    const be = open();
    const ops = await screen.findByTestId('roles-operator');
    const people = within(ops).getByRole('combobox', { name: 'Quelqu’un de tes équipes' });
    // The owner is no candidate.
    expect(within(people).queryByRole('option', { name: 'Léa Moreau' })).toBeNull();
    await userEvent.selectOptions(people, 'Hugo Lefèvre');
    await userEvent.click(within(ops).getByTestId('role-add-operator'));
    expect(be.called('team_server_role')[0].args).toEqual({ server: 'team.acme.fr', account: HUGO, role: 'operator', on: true });
    await userEvent.click(await within(ops).findByRole('button', { name: 'Retirer Hugo Lefèvre' }));
    expect(be.called('team_server_role')[1].args).toMatchObject({ account: HUGO, on: false });
  });

  it('shows an operator what is the owner’s alone: no operator named, no backup, no restoration', async () => {
    view.role = 'operator';
    view.roles = [
      { account: HUGO, role: 'owner', since: 1, me: false },
      { account: ME, role: 'operator', since: 2, me: true },
    ];
    open();
    expect(await screen.findByTestId('server-role')).toHaveTextContent('Tu en es opérateur.');
    expect(screen.queryByTestId('role-add-operator')).toBeNull();
    expect(screen.getByTestId('role-add-creator')).toBeInTheDocument();
    expect(screen.queryByTestId('server-backup-go')).toBeNull();
    expect(screen.queryByTestId('server-restore')).toBeNull();
    expect(screen.getByTestId('server-team-backup')).toHaveTextContent('Le propriétaire seul sauvegarde et restaure.');
    expect(screen.getByTestId('server-renew')).toBeInTheDocument();
  });

  it('grants a recovery, its code shown and never a token', async () => {
    view.recoveries = [{ id: 'cc'.repeat(32), team: HIDDEN, teamName: null, check: '7F3A-91C2', at: Date.now() / 1000 - 3600 }];
    over.team_server_settle = () => void (view.recoveries = []);
    const be = open();
    const ask = await screen.findByTestId('server-recovery');
    expect(ask).toHaveTextContent('Une récupération demandée');
    expect(ask).toHaveTextContent('2a9c00…00d4');
    expect(ask).toHaveTextContent('7F3A-91C2');
    expect(ask).not.toHaveTextContent('cc'.repeat(32));
    await userEvent.click(within(ask).getByTestId('recovery-grant'));
    expect(be.called('team_server_settle')[0].args).toEqual({ server: 'team.acme.fr', id: 'cc'.repeat(32), grant: true });
    await waitFor(() => expect(screen.queryByTestId('server-recovery')).toBeNull());
  });

  it('removes a blocking entry after showing what it is, confirmed', async () => {
    view.entries = [
      {
        id: 'dd'.repeat(32),
        team: ACME,
        teamName: 'Acme',
        project: PROJECT,
        seq: 42,
        kind: 'message',
        epoch: 3,
        device: 'ee'.repeat(16),
        writtenAt: 1_790_000_000,
        size: 2048,
        askedBy: 'ff'.repeat(16),
        askedAt: 1_790_000_100,
      },
    ];
    over.team_server_settle = () => void (view.entries = []);
    const be = open();
    const ask = await screen.findByTestId('server-entry');
    for (const said of ['Acme', ACME, PROJECT, '42', 'dd'.repeat(32), 'ee'.repeat(16)]) expect(ask).toHaveTextContent(said);
    await userEvent.click(within(ask).getByTestId('entry-remove'));
    expect(be.called('team_server_settle')).toHaveLength(0);
    expect(within(ask).getByRole('alertdialog', { name: 'Retirer l’entrée 42 ?' })).toBeInTheDocument();
    await userEvent.click(within(ask).getByTestId('entry-remove-go'));
    expect(be.called('team_server_settle')[0].args).toMatchObject({ id: 'dd'.repeat(32), grant: true });
    await waitFor(() => expect(screen.queryByTestId('server-entry')).toBeNull());
  });

  it('erases a team only once its id is typed again', async () => {
    over.team_server_team = () => answer((v) => (v.teams = v.teams.filter((x) => x.id !== HIDDEN)));
    const be = open();
    const row = (await screen.findAllByTestId('server-team-row'))[1];
    await userEvent.click(within(row).getByTestId('server-team-menu'));
    const erase = menu.open!.items.find((i) => i.label === 'Effacer du serveur…')!;
    (erase.onClick as () => void)();
    const go = await within(row).findByTestId('team-erase-go');
    expect(go).toBeDisabled();
    await userEvent.type(within(row).getByLabelText('Identifiant de l’équipe'), HIDDEN);
    await userEvent.click(go);
    expect(be.called('team_server_team')[0].args).toEqual({
      server: 'team.acme.fr',
      team: HIDDEN,
      act: 'erase',
      quota: null,
      confirm: HIDDEN,
    });
    await waitFor(() => expect(screen.getAllByTestId('server-team-row')).toHaveLength(1));
  });

  it('backs up into the file picked; nothing when none is', async () => {
    over.team_server_backup = () => ({ what: 'backup', step: 'done', moved: 5 * MIB, size: 5 * MIB, teams: 2, error: null });
    const be = open();
    const go = await screen.findByTestId('server-backup-go');
    await userEvent.click(go);
    expect(be.called('team_server_backup')).toHaveLength(0);
    picked.save = 'D:/sauvegardes/acme.escouade-team-backup';
    await userEvent.click(go);
    expect(be.called('team_server_backup')[0].args).toEqual({ server: 'team.acme.fr', path: picked.save });
    expect(await screen.findByTestId('transfer-done')).toHaveTextContent('acme.escouade-team-backup, 5 Mo');
    expect(screen.getByTestId('server-team-backup')).toHaveTextContent('La clé privée du certificat n’y est jamais.');
    // A server with teams takes no restoration.
    expect(screen.queryByTestId('server-restore')).toBeNull();
  });

  it('restores a backup on a new server, confirmed, and says a refusal', async () => {
    view.teams = [];
    over.team_server_restore = () => {
      throw 'Ce fichier n’est pas une sauvegarde d’un serveur d’équipe, ou il est abîmé : rien n’a changé.';
    };
    picked.open = 'D:/sauvegardes/acme.escouade-team-backup';
    const be = open();
    await userEvent.click(await screen.findByTestId('server-restore'));
    expect(be.called('team_server_restore')).toHaveLength(0);
    // What a backup too old costs, and the way out, said before the gesture.
    expect(screen.getByRole('alertdialog')).toHaveTextContent(/la plus récente.*24 mots.*réinvite les membres/);
    await userEvent.click(await screen.findByTestId('server-restore-go'));
    expect(be.called('team_server_restore')[0].args).toEqual({ server: 'team.acme.fr', path: picked.open });
    expect(await screen.findByTestId('transfer-failed')).toHaveTextContent('n’est pas une sauvegarde');
  });

  it('renews the certificate, confirmed', async () => {
    over.team_server_rotate = () => {
      view.setup.certificate = 'ZZ3D-EF5G-HJ6K-MN7P';
      return view.setup.certificate;
    };
    const be = open();
    await userEvent.click(await screen.findByTestId('server-renew'));
    expect(be.called('team_server_rotate')).toHaveLength(0);
    await userEvent.click(screen.getByTestId('server-renew-go'));
    expect(await screen.findByTestId('server-renewed')).toBeInTheDocument();
    await waitFor(() => expect(screen.getByTestId('server-team-fingerprint')).toHaveTextContent('ZZ3D-EF5G-HJ6K-MN7P'));
  });

  it('updates a server that does it itself; tells how for an image and for Coolify', async () => {
    const newer = (way: string) => ({ current: '2.4.0', latest: '2.4.1', newer: true, way, error: null, restarts: null });
    over.team_server_update = () => newer('program');
    over.team_server_update_to = () => ({ ...newer('program'), restarts: true });
    const be = open();
    await userEvent.click(await screen.findByTestId('server-update'));
    expect(be.called('team_server_update_to')[0].args).toEqual({ server: 'team.acme.fr', to: '2.4.1' });
    await waitFor(() => expect(screen.getByTestId('server-version')).toHaveTextContent('Le serveur redémarre sur la 2.4.1.'));
    cleanup();
    over.team_server_update = () => newer('coolify');
    open();
    await waitFor(() => expect(screen.getByTestId('server-version')).toHaveTextContent('clique sur « Redeploy »'));
    expect(screen.queryByTestId('server-update')).toBeNull();
    cleanup();
    over.team_server_update = () => newer('image');
    open();
    await waitFor(() => expect(screen.getByTestId('server-version')).toHaveTextContent('change sa version là où il est déployé'));
  });

  it('says the server’s refusal to an account without a role, and shows nothing else', async () => {
    over.team_server_manage = () => {
      throw 'Ce geste est à qui gère le serveur : son propriétaire et ses opérateurs.';
    };
    open();
    expect(await screen.findByRole('alert')).toHaveTextContent('son propriétaire et ses opérateurs');
    expect(screen.queryByTestId('server-policy-group')).toBeNull();
  });

  it('says it in English too', async () => {
    setLang('en');
    open();
    expect(await screen.findByTestId('server-role')).toHaveTextContent('You own it.');
    expect(app.modal).toBeFalsy();
  });
});

describe('the sizes and ids', () => {
  it('reads a size typed, and writes one', () => {
    expect(bytesTyped('1,5', GIB)).toBe(1.5 * GIB);
    expect(bytesTyped(' 2 ', MIB)).toBe(2 * MIB);
    for (const bad of ['', '0', '-1', 'x', '1e3', '99999999999']) expect(bytesTyped(bad, GIB)).toBeNull();
    expect(inUnit(2.5 * GIB, GIB)).toBe('2.5');
    expect(shortId('abcdef')).toBe('abcdef');
  });
});
