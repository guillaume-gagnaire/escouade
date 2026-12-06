// The invitation (TU-6, docs/TEAM-UX.md § 1 « Inviter »): the role (Membre or Administrateur), the projects (« Tous » or
// « Choisir… »), the life (72 h by default), « Copier le lien », the team's six words large with the rule; then the
// request let in (« Faire entrer », the projects the invitation chose opened to the newcomer) or refused, from
// « Membres » and from « À toi ».
import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../../lib/i18n';
import { typeOfView } from '../../lib/inbox/filter';
import { gesturesOf, type InboxItem } from '../../lib/inbox/views';
import { inboxViews } from '../../lib/inbox/views.svelte';
import { app } from '../../lib/state.svelte';
import { chosen, chosenFor, invitationOf, remember } from '../../lib/team-invite';
import type { TeamProjectView } from '../../lib/team-projects';
import { teams, type AdmissionView, type TeamView } from '../../lib/teams.svelte';
import { fakeBackend, resetApp } from '../../test/ipc';
import InboxViewPane from '../inbox/InboxViewPane.svelte';
import { viewTitle } from '../inbox/view-title';
import TeamModal from './TeamModal.svelte';

const SIX = ['alpha', 'bravo', 'charlie', 'delta', 'echo', 'foxtrot'];
const CODE = ['sign', 'peasant', 'riot', 'illness', 'cheap', 'athlete'];
const ID = 'ab'.repeat(16);
const TEAM = '00112233445566778899aabbccddeeff';
const BOB = 'b0'.repeat(16);
const ALICE = 'a1'.repeat(16);
const ADMISSION: AdmissionView = { invitation: ID, kind: 'member', role: 'member', words: CODE, member: BOB };
const INVITE = {
  url: `escouade://team/join/team.acme.fr/${ID}#s=AAAA&t=BBBB`,
  expiresAt: 1_900_000_000,
  ready: true,
  qr: '<svg xmlns="http://www.w3.org/2000/svg"><rect width="10" height="10"/></svg>',
};

function team(over: Partial<TeamView> = {}): TeamView {
  return {
    id: TEAM,
    name: 'Acme',
    server: 'team.acme.fr',
    joined: true,
    role: 'admin',
    admins: 1,
    members: 1,
    epoch: 0,
    fingerprint: SIX,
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

function project(id: string, name: string, members: string[] | null): TeamProjectView {
  return {
    id,
    name,
    color: '',
    logo: null,
    branch: 'main',
    access: members ? { kind: 'members', members } : { kind: 'team' },
    repos: [
      {
        url: `https://github.com/acme/${name}.git`,
        folder: '',
        host: 'github.com',
        path: `acme/${name}`,
        forge: 'github',
        scheme: 'https',
      },
    ],
    by: ALICE,
    openToMe: true,
    here: null,
    board: '',
    proposed: null,
  };
}

const PROJECTS = [project('p1', 'facturation', null), project('p2', 'paie', [ALICE]), project('p3', 'rh', [ALICE])];
const projectsView = () => ({
  team: TEAM,
  name: 'Acme',
  admin: true,
  me: ALICE,
  members: [],
  projects: PROJECTS,
  outside: [],
  alarm: false,
  refused: 0,
});

beforeEach(() => {
  cleanup();
  resetApp();
  setLang('fr');
  localStorage.clear();
  teams.list = [];
  teams.loaded = false;
});

describe('the invitation’s dialog (TU-6)', () => {
  it('chooses the role, the projects and the life (72 h first); copies the link; shows the six words large with the rule', async () => {
    const backend = fakeBackend({ team_list: () => [team()], team_invite: () => INVITE, team_projects: projectsView });
    const write = vi.fn(() => Promise.resolve());
    Object.defineProperty(navigator, 'clipboard', { value: { writeText: write }, configurable: true });
    teams.list = [team()];
    app.modal = { kind: 'team', step: 'invite', teamId: TEAM };
    render(TeamModal, { props: { step: 'invite', teamId: TEAM } });
    const dialog = await screen.findByRole('dialog', { name: 'Inviter dans Acme' });
    // Membre or Administrateur, nothing else in this lot.
    expect(
      within(dialog)
        .getAllByRole('radio')
        .slice(0, 2)
        .map((r) => r.textContent),
    ).toEqual(['Membre', 'Administrateur']);
    expect(within(dialog).getByRole('radio', { name: 'Membre' })).toHaveAttribute('aria-checked', 'true');
    expect(within(dialog).getByRole('radio', { name: '72 h' })).toHaveAttribute('aria-checked', 'true');
    // The projects: « Tous » by default, the team's three.
    expect(await within(dialog).findByRole('radio', { name: 'Tous' })).toHaveAttribute('aria-checked', 'true');
    expect(dialog).toHaveTextContent('Les 3 projets de l’équipe.');
    // « Choisir… »: the projects open to the whole team are in, locked; the others to tick.
    await userEvent.click(within(dialog).getByRole('radio', { name: 'Choisir…' }));
    const open = within(dialog).getByRole('checkbox', { name: /facturation/ });
    expect(open).toBeChecked();
    expect(open).toBeDisabled();
    expect(within(dialog).getByRole('checkbox', { name: /paie/ })).not.toBeChecked();
    await userEvent.click(within(dialog).getByRole('checkbox', { name: /rh/ }));
    // The keyboard moves a group of radios, as the platform's do.
    within(dialog).getByRole('radio', { name: 'Membre' }).focus();
    await userEvent.keyboard('{ArrowRight}');
    expect(within(dialog).getByRole('radio', { name: 'Administrateur' })).toHaveAttribute('aria-checked', 'true');
    expect(within(dialog).getByRole('radio', { name: 'Administrateur' })).toHaveFocus();
    await userEvent.click(within(dialog).getByRole('radio', { name: '24 h' }));
    await userEvent.click(within(dialog).getByRole('button', { name: 'Créer le lien' }));
    // `team_invite` as it is: the role and the life; the projects kept by invitation, in the core's settings.
    expect(backend.called('team_invite')[0].args).toEqual({ team: TEAM, role: 'admin', hours: 24 });
    expect(chosenFor(ID)).toEqual(['p3']);
    await waitFor(() => expect(backend.called('save_settings').at(-1)?.args.settings.teamInviteProjects[ID].projects).toEqual(['p3']));
    // The link, « Copier le lien », then the six words to say.
    expect(await within(dialog).findByLabelText('Le lien à envoyer')).toHaveValue(INVITE.url);
    expect(dialog).toHaveTextContent('Administrateur · valable jusqu’au');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Copier le lien' }));
    expect(write).toHaveBeenCalledWith(INVITE.url);
    expect(await within(dialog).findByRole('button', { name: 'Lien copié' })).toBeInTheDocument();
    const say = within(dialog).getByRole('group', { name: 'À dire de vive voix' });
    expect(
      within(say)
        .getAllByRole('listitem')
        .map((li) => li.textContent),
    ).toEqual(SIX.map((w, i) => `${i + 1}${w}`));
    expect(say).toHaveTextContent('Dis ces six mots de vive voix, jamais dans le même message');
    // « Nouvelle invitation » starts again.
    await userEvent.click(within(dialog).getByRole('button', { name: 'Nouvelle invitation' }));
    expect(within(dialog).getByRole('button', { name: 'Créer le lien' })).toBeInTheDocument();
  });

  it('with « Tous », keeps every project kept to some members; a team with no project says so', async () => {
    fakeBackend({ team_list: () => [team()], team_invite: () => INVITE, team_projects: projectsView });
    teams.list = [team()];
    render(TeamModal, { props: { step: 'invite', teamId: TEAM } });
    await screen.findByRole('radio', { name: 'Tous' });
    await userEvent.click(screen.getByRole('button', { name: 'Créer le lien' }));
    await screen.findByLabelText('Le lien à envoyer');
    expect(chosenFor(ID)).toEqual(['p2', 'p3']);
    cleanup();
    fakeBackend({ team_list: () => [team()], team_projects: () => ({ ...projectsView(), projects: [] }) });
    render(TeamModal, { props: { step: 'invite', teamId: TEAM } });
    expect(await screen.findByText('L’équipe n’a pas encore de projet.')).toBeInTheDocument();
  });

  it('reads the id of an invitation from its link, and what « Tous » or « Choisir… » opens', () => {
    expect(invitationOf(INVITE.url)).toBe(ID);
    expect(invitationOf('escouade://team/join/x/nope')).toBeNull();
    expect(chosen(PROJECTS, true, [])).toEqual(['p2', 'p3']);
    expect(chosen(PROJECTS, false, ['p1', 'p3'])).toEqual(['p3']);
  });
});

describe('the request to enter, in « Membres » (TU-6)', () => {
  it('« Faire entrer » admits with the six words, then opens the projects its invitation chose', async () => {
    remember(ID, TEAM, ['p2']);
    const backend = fakeBackend({
      team_list: () => [team({ admissions: [ADMISSION] })],
      team_admit: () => team({ members: 2 }),
      team_members: () => [],
      team_projects: projectsView,
      team_project_put: () => projectsView(),
    });
    render(TeamModal);
    const dialog = await screen.findByRole('dialog', { name: 'Acme' });
    const box = await within(dialog).findByRole('group', { name: 'Demandes d’entrée' });
    expect(box).toHaveTextContent('Compare ces six mots avec ceux de l’écran de l’invité');
    await userEvent.click(within(box).getByRole('button', { name: 'Faire entrer' }));
    expect(backend.called('team_admit')[0].args).toEqual({ team: TEAM, invitation: ID, words: CODE });
    await waitFor(() => expect(backend.called('team_project_put')).toHaveLength(1));
    const put = backend.called('team_project_put')[0].args;
    expect(put.project).toBe('p2');
    expect(put.listed.access).toEqual({ kind: 'members', members: [ALICE, BOB] });
    expect(await within(dialog).findByRole('status')).toHaveTextContent('Ouvert à la personne entrée : paie.');
    expect(chosenFor(ID)).toEqual([]);
  });

  it('« Refuser » refuses, and forgets the projects chosen', async () => {
    remember(ID, TEAM, ['p2']);
    const backend = fakeBackend({
      team_list: () => [team({ admissions: [ADMISSION] })],
      team_refuse: () => team(),
      team_members: () => [],
    });
    render(TeamModal);
    const box = await screen.findByRole('group', { name: 'Demandes d’entrée' });
    await userEvent.click(within(box).getByRole('button', { name: 'Refuser' }));
    expect(backend.called('team_refuse')[0].args).toEqual({ team: TEAM, invitation: ID });
    expect(backend.called('team_admit')).toHaveLength(0);
    await waitFor(() => expect(chosenFor(ID)).toEqual([]));
  });
});

function view(over: Partial<InboxItem> = {}): InboxItem {
  return {
    key: `teamadmission:${TEAM}:${ID}:${CODE.join('-')}`,
    source: 'teamAdmission',
    group: 'today',
    projectId: '',
    projectName: 'Acme',
    private: false,
    title: 'Acme',
    since: 0,
    agentId: null,
    agentName: null,
    ticketId: null,
    ticketKey: null,
    snoozedUntil: null,
    request: null,
    column: null,
    blocked: null,
    conflict: false,
    partial: false,
    decision: null,
    files: 0,
    number: null,
    url: null,
    word: null,
    mark: null,
    teamAdmission: { team: TEAM, teamName: 'Acme', admission: ADMISSION },
    ...over,
  };
}

describe('the request to enter, in « À toi » (TU-6)', () => {
  let backend: ReturnType<typeof fakeBackend>;
  const acts = () => backend.called('inbox_view_act').map((c) => [c.args.key, c.args.act]);

  beforeEach(() => {
    inboxViews.reset();
    backend = fakeBackend({
      inbox_views: () => ({ enabled: true, views: [view()], blocking: 0, total: 1 }),
      inbox_view_act: () => null,
      team_projects: projectsView,
      team_project_put: () => projectsView(),
    });
  });

  it('says who comes and where, with « Faire entrer » and « Refuser », a go-ahead of an administrator', () => {
    expect(viewTitle(view())).toBe('Nouveau membre dans Acme · Membre');
    expect(gesturesOf(view()).map((g) => [g.id, g.primary ?? false])).toEqual([
      ['accept', true],
      ['decline', false],
    ]);
    expect(typeOfView(view())).toBe('gate');
    setLang('en');
    expect(viewTitle(view())).toBe('New member in Acme · Member');
  });

  it('shows the six words to compare, then « Faire entrer » goes and opens the projects chosen', async () => {
    remember(ID, TEAM, ['p3']);
    render(InboxViewPane, { view: view() });
    const pane = screen.getByTestId('ivw-pane');
    const code = within(pane).getByRole('group', { name: 'Code de la demande' });
    for (const w of CODE) expect(within(code).getByText(w)).toBeInTheDocument();
    expect(pane).toHaveTextContent('Compare ces six mots avec ceux de l’écran de l’invité');
    await userEvent.click(within(pane).getByRole('button', { name: 'Faire entrer' }));
    await waitFor(() => expect(acts()).toEqual([[view().key, { act: 'accept' }]]));
    await waitFor(() => expect(backend.called('team_project_put')).toHaveLength(1));
    expect(backend.called('team_project_put')[0].args.listed.access).toEqual({ kind: 'members', members: [ALICE, BOB] });
  });

  it('« Refuser » goes on the view read, nothing opened', async () => {
    remember(ID, TEAM, ['p3']);
    render(InboxViewPane, { view: view() });
    await userEvent.click(within(screen.getByTestId('ivw-pane')).getByRole('button', { name: 'Refuser' }));
    await waitFor(() => expect(acts()).toEqual([[view().key, { act: 'decline' }]]));
    expect(backend.called('team_project_put')).toHaveLength(0);
    await waitFor(() => expect(chosenFor(ID)).toEqual([]));
  });
});

describe('the box read again when a team changes (TU-6)', () => {
  it('a reading of the teams reads « À toi » again: a request came', async () => {
    inboxViews.reset();
    const backend = fakeBackend({ inbox_views: () => ({ enabled: true, views: [view()], blocking: 0, total: 1 }) });
    inboxViews.take({ type: 'teams' });
    await waitFor(() => expect(backend.called('inbox_views').length).toBeGreaterThan(0));
    await waitFor(() => expect(inboxViews.of(null).map((v) => v.source)).toEqual(['teamAdmission']));
  });
});
