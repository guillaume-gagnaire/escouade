import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLang } from '../../lib/i18n';
import { setLocks } from '../../lib/locks.svelte';
import { app } from '../../lib/state.svelte';
import { teams, type TeamView } from '../../lib/teams.svelte';
import type { TeamMemberView } from '../../lib/team-window';
import { file, settings, version } from '../../test/team-settings';
import { fakeBackend, resetApp } from '../../test/ipc';
import { fill } from '../../test/fill';
import TeamModal from './TeamModal.svelte';

const ID = '00112233445566778899aabbccddeeff';
const LEA = 'a1'.repeat(16);
const HUGO = 'b2'.repeat(16);
const INES = 'c3'.repeat(16);
const LAST_ADMIN = 'C’est le dernier administrateur de l’équipe : nomme d’abord quelqu’un d’autre administrateur.';

function team(over: Partial<TeamView> = {}): TeamView {
  return {
    id: ID,
    name: 'Acme',
    server: 'team.acme.fr',
    joined: true,
    role: 'admin',
    admins: 2,
    members: 3,
    epoch: 3,
    fingerprint: ['marée', 'cobalt', 'ferme', 'lynx', 'prisme', 'ocre'],
    head: [],
    escrow: null,
    keysInFile: false,
    recoveryConfirmed: true,
    wordsPending: false,
    recoveryOutdated: false,
    recoveryStale: false,
    alarm: null,
    invitations: [],
    snapshotAlerts: [],
    dropAlerts: [],
    nullAlerts: [],
    admissions: [],
    refusals: [],
    joinWords: [],
    lastError: null,
    ...over,
  };
}

const today = Math.floor(Date.now() / 86_400_000) * 86_400;
const MEMBERS: TeamMemberView[] = [
  {
    id: HUGO,
    name: 'Hugo Lefèvre',
    role: 'admin',
    me: false,
    devices: [
      { id: 'h1', kind: 'desktop', lastSeen: today - 86_400, me: false },
      { id: 'h2', kind: 'phone', lastSeen: today - 6 * 86_400, me: false },
    ],
  },
  { id: LEA, name: 'Léa Moreau', role: 'admin', me: true, devices: [{ id: 'l1', kind: 'desktop', lastSeen: today, me: true }] },
  {
    id: INES,
    name: 'Inès Roux',
    role: 'member',
    me: false,
    devices: [{ id: 'i1', kind: 'desktop', lastSeen: today - 3 * 86_400, me: false }],
  },
];

const SETTINGS = settings(
  [
    version(1, file({ enforced: { 'telemetry.enabled': false }, defaults: { 'effort.default': 'medium' } }), {
      by: 'Claire Martin',
      status: { kind: 'applied' },
    }),
  ],
  { team: ID, name: 'Acme' },
  {
    effective: {
      enforced: { 'telemetry.enabled': false },
      defaults: { 'effort.default': 'medium' },
      accepted: {},
      pending: [{ part: 'proposed', key: 'proxy.url', value: 'http://proxy.acme.fr:3128', sort: 'sensitive', fingerprint: 'f' }],
      unknown: [],
      reasons: { 'telemetry.enabled': 'Rien ne sort de la maison.' },
    },
  },
);

function backend(over: Record<string, (args: any) => unknown> = {}, view: TeamView = team()) {
  return fakeBackend({
    team_list: () => [view],
    team_members: () => MEMBERS,
    team_settings: () => SETTINGS,
    team_breakers: () => {
      throw 'none';
    },
    team_projects: () => ({
      team: ID,
      name: 'Acme',
      admin: view.role === 'admin',
      me: LEA,
      members: [],
      projects: [],
      outside: [],
      alarm: false,
      refused: 0,
    }),
    ...over,
  });
}

const tab = (name: string) => screen.findByRole('tab', { name: new RegExp(`^${name}`) });

describe('the window of the team (TU-5)', () => {
  beforeEach(() => {
    resetApp();
    teams.list = [];
    teams.loaded = false;
    teams.settings = {};
    app.modal = { kind: 'team' };
    setLocks({ locks: {}, rows: { telemetry: ['telemetry.enabled'] }, warnings: [] });
  });
  afterEach(() => {
    setLang('fr');
    setLocks(undefined);
  });

  it('opens on « Membres »: a card per person with their devices and role, the pill of what waits', async () => {
    const admission = {
      invitation: 'aa'.repeat(16),
      kind: 'member' as const,
      role: 'member' as const,
      words: ['un', 'deux'],
      member: 'b0b0',
    };
    backend({}, team({ admissions: [admission] }));
    render(TeamModal);
    const dialog = await screen.findByRole('dialog', { name: 'Acme' });
    expect(dialog).toHaveTextContent('team.acme.fr · empreinte marée · cobalt · ferme · lynx · prisme · ocre');
    const tabs = within(dialog).getAllByRole('tab');
    expect(tabs.map((x) => x.textContent?.trim())).toEqual(['Membres1', 'Projets', 'Réglages', 'Administration']);
    expect(tabs[0]).toHaveAttribute('aria-selected', 'true');
    const cards = await screen.findAllByTestId('team-member');
    // This device's member first, then the administrators.
    expect(cards.map((c) => c.getAttribute('aria-label'))).toEqual(['Léa Moreau', 'Hugo Lefèvre', 'Inès Roux']);
    expect(cards[0]).toHaveTextContent('Léa Moreau · toi');
    expect(cards[0]).toHaveTextContent('Poste · ce poste');
    expect(cards[1]).toHaveTextContent('Poste · vu hier');
    expect(cards[1]).toHaveTextContent('Téléphone · vu il y a 6 j');
    expect(screen.getByText(/3 membres, 4 appareils\./)).toBeInTheDocument();
    // The request to enter, to handle here.
    expect(screen.getByTestId('team-admission')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /Inviter…/ })).toBeInTheDocument();
  });

  it('removes a person after a confirmation, « Nouveau code » ticked from the start (ESC-910)', async () => {
    const code = (over = {}) => ({
      admin: true,
      name: 'Acme',
      server: 'team.acme.fr',
      link: null,
      view: {
        holds: true,
        code: { code: 'K7Q4-M2XZ-8PRT-W9HB', compact: '', generation: 1, role: 'member', expires: null, expired: false, setAt: 1 },
        ended: [],
        verifyArrivals: false,
        published: true,
        unreadable: false,
        alarm: null,
        refused: 0,
        ...over,
      },
    });
    let held = code();
    let codeError: string | null = null;
    let serverError: string | null = null;
    let readFails = false;
    const reading = () => (readFails ? Promise.reject(new Error('Le serveur ne répond pas.')) : held);
    const be = backend({ team_code: reading, team_member_remove: () => ({ team: team(), codeError, serverError }) });
    render(TeamModal);
    const ask = async () => {
      await userEvent.click(await screen.findByRole('button', { name: 'Retirer Inès Roux de l’équipe' }));
      return screen.findByRole('alertdialog', { name: 'Retirer Inès Roux de l’équipe' });
    };
    // Not oneself: « Quitter » is for that.
    expect(await screen.findAllByTestId('team-member')).toHaveLength(3);
    expect(screen.queryByRole('button', { name: 'Retirer Léa Moreau de l’équipe' })).toBeNull();

    let confirm = await ask();
    const tick = await within(confirm).findByTestId('remove-new-code');
    expect(tick).toBeChecked();
    expect(confirm).toHaveTextContent('Inès Roux connaît peut-être le code actuel.');
    expect(be.called('team_member_remove')).toEqual([]);
    await userEvent.click(within(confirm).getByRole('button', { name: 'Retirer' }));
    await waitFor(() => expect(be.called('team_member_remove')[0]?.args).toEqual({ team: ID, member: INES, newCode: true }));
    expect(await screen.findByText('Inès Roux n’est plus dans l’équipe, et le code est remplacé.')).toBeInTheDocument();

    // Unticked, the code stays; ticked again at the next one.
    confirm = await ask();
    await userEvent.click(await within(confirm).findByTestId('remove-new-code'));
    await userEvent.click(within(confirm).getByRole('button', { name: 'Retirer' }));
    await waitFor(() => expect(be.called('team_member_remove')[1]?.args).toEqual({ team: ID, member: INES, newCode: false }));

    // The person out and the code not replaced: said, with what to do.
    codeError = 'Le serveur ne répond pas.';
    confirm = await ask();
    expect(await within(confirm).findByTestId('remove-new-code')).toBeChecked();
    await userEvent.click(within(confirm).getByRole('button', { name: 'Retirer' }));
    expect(
      await screen.findByText(/Le code n’est pas encore remplacé : Escouade réessaie tout seul\. Le serveur ne répond pas\./),
    ).toBeInTheDocument();
    // The server not seen without their devices: not announced as done (ESC-917).
    [codeError, serverError] = [null, 'Le serveur garde encore un de ses appareils dans l’équipe.'];
    confirm = await ask();
    await userEvent.click(within(confirm).getByRole('button', { name: 'Retirer' }));
    const left = await screen.findByTestId('removed-on-server');
    expect(left).toHaveTextContent('Escouade n’a pas encore vu le serveur couper tous ses appareils, et réessaie tout seul.');
    expect(left).toHaveTextContent('Le serveur garde encore un de ses appareils dans l’équipe.');
    expect(screen.queryByText(/n’est plus dans l’équipe/)).toBeNull();
    serverError = null;
    // A member held no recovery key: not a word of it.
    expect(screen.queryByTestId('recovery-stale')).toBeNull();

    // A code this device does not read yet: said, nothing to tick.
    held = code({ holds: false, code: null });
    confirm = await ask();
    await waitFor(() => expect(confirm).toHaveTextContent('Cet appareil ne lit pas encore le code d’équipe.'));
    expect(within(confirm).queryByTestId('remove-new-code')).toBeNull();
    await userEvent.click(within(confirm).getByRole('button', { name: 'Annuler' }));

    // Its reading failed: a new code is still offered, ticked.
    readFails = true;
    confirm = await ask();
    expect(await within(confirm).findByTestId('remove-new-code')).toBeChecked();
    await userEvent.click(within(confirm).getByRole('button', { name: 'Retirer' }));
    await waitFor(() => expect(be.called('team_member_remove').at(-1)?.args).toMatchObject({ newCode: true }));
  });

  it('offers to make the recovery key again once an administrator is taken out (ESC-914)', async () => {
    const be = backend({
      team_code: () => {
        throw 'none';
      },
      team_member_remove: () => ({ team: team({ recoveryStale: true }), codeError: null, serverError: null }),
      team_new_recovery: () => Array.from({ length: 24 }, (_, i) => `mot${i}`),
    });
    render(TeamModal);
    expect(screen.queryByTestId('recovery-stale')).toBeNull();
    await userEvent.click(await screen.findByRole('button', { name: 'Retirer Hugo Lefèvre de l’équipe' }));
    const confirm = await screen.findByRole('alertdialog', { name: 'Retirer Hugo Lefèvre de l’équipe' });
    // The confirmation says no more than for a member.
    expect(confirm).not.toHaveTextContent('secours');
    await waitFor(() => expect(within(confirm).getByRole('button', { name: 'Retirer' })).toBeEnabled());
    await userEvent.click(within(confirm).getByRole('button', { name: 'Retirer' }));
    // Once, beside what was just done.
    const stale = await screen.findByTestId('recovery-stale');
    expect(stale).toHaveTextContent('Un administrateur est parti : il a peut-être gardé la clé de secours.');
    expect(be.called('team_new_recovery')).toHaveLength(0);
    await userEvent.click(within(stale).getByRole('button', { name: 'Refaire la clé de secours' }));
    expect(be.called('team_new_recovery')[0].args).toEqual({ team: ID });
    expect(await screen.findByText('mot23')).toBeInTheDocument();
  });

  it('says to a person taken out that they are, their copies there until they remove them (ESC-914)', async () => {
    const be = backend({ team_forget: () => null }, team({ joined: false, role: 'none', ended: 'removed' }));
    render(TeamModal);
    const said = await screen.findByTestId('team-ended');
    expect(said).toHaveTextContent('Tu ne fais plus partie de « Acme »');
    expect(said).toHaveTextContent('Ses copies restent sur cet appareil');
    expect(screen.queryByRole('tab')).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(be.called('team_members')).toHaveLength(0);
    await userEvent.click(screen.getByRole('button', { name: 'Retirer de cet appareil' }));
    await userEvent.click(within(screen.getByRole('alertdialog')).getByRole('button', { name: 'Retirer de cet appareil' }));
    await waitFor(() => expect(be.called('team_forget')[0]?.args).toEqual({ team: ID }));
  });

  it('lets an administrator change a role, and says the refusal of the last administrator', async () => {
    let fail = false;
    const be = backend({
      team_set_role: () => {
        if (fail) throw LAST_ADMIN;
        return team();
      },
    });
    render(TeamModal);
    const ines = await screen.findByRole('combobox', { name: 'Rôle de Inès Roux' });
    await userEvent.selectOptions(ines, 'admin');
    await waitFor(() => expect(be.called('team_set_role')[0]?.args).toEqual({ team: ID, member: INES, role: 'admin' }));
    expect(await screen.findByRole('status')).toHaveTextContent('Inès Roux est maintenant Administrateur.');

    fail = true;
    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Rôle de Léa Moreau' }), 'member');
    const card = screen.getAllByTestId('team-member')[0];
    expect(await within(card).findByRole('alert')).toHaveTextContent(LAST_ADMIN);
    // The role shown stays the one the journal holds.
    expect(within(card).getByRole('combobox')).toHaveValue('admin');
  });

  it('says of a team of protocol 1 left on this device to remove it, and offers nothing else (MT-3)', async () => {
    const message =
      'Cette équipe vient d’un serveur d’équipe d’une version d’avant (protocole 1) : cette version d’Escouade ne l’ouvre plus. Retire-la de cet appareil.';
    const be = backend({ team_forget: () => null }, team({ legacy: true, joined: false, role: 'none', lastError: message }));
    render(TeamModal);
    const legacy = await screen.findByTestId('team-legacy');
    expect(legacy).toHaveTextContent(message);
    // No tab, no member, no reading: one gesture, to remove it.
    expect(screen.queryByRole('tab')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Actualiser' })).toBeNull();
    expect(be.called('team_members')).toHaveLength(0);
    await userEvent.click(screen.getByRole('button', { name: 'Retirer de cet appareil' }));
    await userEvent.click(within(screen.getByRole('alertdialog')).getByRole('button', { name: 'Retirer de cet appareil' }));
    await waitFor(() => expect(be.called('team_forget')[0]?.args).toEqual({ team: ID }));
  });

  it('« Quitter »: the last administrator is told why not; a member leaves, and the window only offers to remove it (MT-4)', async () => {
    let last = true;
    const be = backend({
      team_leave: () => {
        if (last) throw LAST_ADMIN;
        return team({ joined: false, role: 'none', ended: 'left' });
      },
    });
    render(TeamModal);
    const part = await screen.findByTestId('team-leave');
    await userEvent.click(within(part).getByRole('button', { name: 'Quitter Acme' }));
    const ask = within(part).getByRole('alertdialog');
    expect(ask).toHaveTextContent('Tous tes appareils sortent de « Acme »');
    await userEvent.click(within(ask).getByRole('button', { name: 'Quitter Acme' }));
    expect(await within(ask).findByRole('alert')).toHaveTextContent(LAST_ADMIN);
    last = false;
    await userEvent.click(within(ask).getByRole('button', { name: 'Quitter Acme' }));
    expect(be.called('team_leave')[1].args).toEqual({ team: ID });
    expect(await screen.findByTestId('team-ended')).toHaveTextContent('Tu as quitté « Acme »');
    expect(screen.queryByRole('tab')).toBeNull();
    expect(screen.getByRole('button', { name: 'Retirer de cet appareil' })).toBeInTheDocument();
  });

  it('« Effacer l’équipe » asks its name typed back (MT-4)', async () => {
    const be = backend({ team_delete: () => team({ joined: false, role: 'none', ended: 'erased' }) });
    render(TeamModal);
    const part = await screen.findByTestId('team-leave');
    await userEvent.click(within(part).getByRole('button', { name: 'Effacer l’équipe…' }));
    const go = within(part).getByRole('button', { name: 'Effacer l’équipe' });
    expect(go).toBeDisabled();
    await fill(within(part).getByLabelText('Tape « Acme » pour confirmer'), 'Acm');
    expect(go).toBeDisabled();
    await userEvent.keyboard('{Enter}');
    expect(be.called('team_delete')).toHaveLength(0);
    await fill(within(part).getByLabelText('Tape « Acme » pour confirmer'), 'Acme');
    await userEvent.click(go);
    expect(be.called('team_delete')[0].args).toEqual({ team: ID, name: 'Acme' });
    expect(await screen.findByTestId('team-ended')).toHaveTextContent('« Acme » est effacée de team.acme.fr');
  });

  it('a member may leave, never erase (MT-4)', async () => {
    backend({}, team({ role: 'member' }));
    render(TeamModal);
    const part = await screen.findByTestId('team-leave');
    expect(within(part).getByRole('button', { name: 'Quitter Acme' })).toBeInTheDocument();
    expect(within(part).queryByRole('button', { name: 'Effacer l’équipe…' })).toBeNull();
  });

  it('shows a member the roles without a way to change them, and no « Administration »', async () => {
    backend({}, team({ role: 'member' }));
    render(TeamModal);
    await screen.findAllByTestId('team-member');
    expect(screen.queryByRole('combobox')).toBeNull();
    expect(screen.getAllByRole('tab').map((x) => x.textContent?.trim())).toEqual(['Membres', 'Projets', 'Réglages']);
    expect(screen.queryByRole('tab', { name: 'Administration' })).toBeNull();
    expect(screen.queryByRole('button', { name: /Inviter…/ })).toBeNull();
    expect(screen.getAllByTestId('team-member')[2]).toHaveTextContent('Membre');
  });

  it('lists the team’s projects in « Projets », with the way to share one of yours', async () => {
    const be = backend();
    render(TeamModal);
    await userEvent.click(await tab('Projets'));
    await waitFor(() => expect(be.called('team_projects')[0]?.args).toEqual({ team: ID }));
    expect(screen.getByText(/le bouton « Partager » de sa barre de titre/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: /Overseer de l’équipe/ }));
    expect(screen.getByRole('heading', { name: 'Overseer d’équipe' })).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Retour' }));
    expect(screen.queryByRole('heading', { name: 'Overseer d’équipe' })).toBeNull();
  });

  it('reads the settings in words: the version, what is imposed with its reason and author, what waits for this device', async () => {
    backend({}, team({ role: 'member' }));
    render(TeamModal);
    await teams.load();
    await userEvent.click(await tab('Réglages'));
    const page = await screen.findByTestId('team-settings-read');
    expect(within(page).getByTestId('team-settings-version')).toHaveTextContent(/Version 1, écrite par Claire Martin le .* · 1 signature/);
    const imposed = within(page).getByRole('region', { name: 'Imposé' });
    expect(imposed).toHaveTextContent('Statistiques d’usage');
    expect(imposed).toHaveTextContent('« Rien ne sort de la maison. » · Claire Martin');
    expect(imposed).toHaveTextContent('Non');
    const recommended = within(page).getByRole('region', { name: 'Recommandé' });
    expect(recommended).toHaveTextContent('effort.default');
    expect(recommended).toHaveTextContent('medium');
    const asked = within(page).getByRole('region', { name: 'À accepter sur ce poste' });
    expect(asked).toHaveTextContent('Proxy');
    expect(asked).toHaveTextContent('http://proxy.acme.fr:3128');
    expect(asked).toHaveTextContent('Attend ton accord');
    // « Relire » opens the full screen, where the consent is given.
    await userEvent.click(within(asked).getByRole('button', { name: 'Relire' }));
    expect(screen.getByRole('heading', { name: 'Réglages de l’équipe' })).toBeInTheDocument();
    expect(screen.getByTestId('team-settings')).toBeInTheDocument();
  });

  it('gathers the costs, the log and the circuit breaker in « Administration »', async () => {
    const be = backend({ team_costs: () => null, team_audit_machine: () => null });
    render(TeamModal);
    await userEvent.click(await tab('Administration'));
    const admin = screen.getByTestId('team-admin');
    const parts = within(admin).getByRole('group', { name: 'Parties de l’administration' });
    expect(within(parts).getByRole('button', { name: 'Coûts' })).toHaveAttribute('aria-pressed', 'true');
    await waitFor(() => expect(be.called('team_costs').length).toBeGreaterThan(0));
    await userEvent.click(within(parts).getByRole('button', { name: 'Journal' }));
    await waitFor(() => expect(be.called('team_audit_machine').length).toBeGreaterThan(0));
    await userEvent.click(within(parts).getByRole('button', { name: 'Coupe-circuit' }));
    expect(within(parts).getByRole('button', { name: 'Coupe-circuit' })).toHaveAttribute('aria-pressed', 'true');
  });

  it('opens a step of before at its tab: the costs of a member in « Réglages »', async () => {
    app.modal = { kind: 'team', step: 'costs', teamId: ID };
    backend({ team_costs: () => null }, team({ role: 'member' }));
    render(TeamModal, { step: 'costs', teamId: ID });
    expect(await tab('Réglages')).toHaveAttribute('aria-selected', 'true');
    expect(screen.getByRole('heading', { name: 'Coûts et quotas' })).toBeInTheDocument();
  });

  it('moves between the tabs with the arrows', async () => {
    backend();
    render(TeamModal);
    const members = await tab('Membres');
    members.focus();
    await userEvent.keyboard('{ArrowRight}');
    expect(await tab('Projets')).toHaveAttribute('aria-selected', 'true');
    expect(await tab('Projets')).toHaveFocus();
    await userEvent.keyboard('{End}');
    expect(await tab('Administration')).toHaveAttribute('aria-selected', 'true');
    await userEvent.keyboard('{ArrowRight}');
    expect(await tab('Membres')).toHaveAttribute('aria-selected', 'true');
  });

  it('« Toutes les équipes » opens Réglages › Serveurs, where the teams are under their server (MT-7, § 12.2)', async () => {
    backend();
    render(TeamModal);
    await screen.findByRole('dialog', { name: 'Acme' });
    await userEvent.click(screen.getByRole('button', { name: 'Toutes les équipes' }));
    expect(app.modal).toEqual({ kind: 'settings', page: 'servers' });
  });

  it('speaks English', async () => {
    setLang('en');
    backend();
    render(TeamModal);
    expect((await screen.findAllByRole('tab')).map((x) => x.textContent?.trim())).toEqual([
      'Members',
      'Projects',
      'Settings',
      'Administration',
    ]);
    expect(await screen.findByRole('combobox', { name: 'Role of Inès Roux' })).toBeInTheDocument();
    expect(screen.getAllByTestId('team-member')[0]).toHaveTextContent('Léa Moreau · you');
  });
});
