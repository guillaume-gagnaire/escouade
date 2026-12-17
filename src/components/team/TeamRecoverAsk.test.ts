// What a team asks of who runs its server (MT-10, docs/TEAM-MULTI.md § 13), and how it reaches them: « Récupérer une
// équipe » asked, granted, refused; « Demander à l'opérateur de la retirer »; the two lines of « À toi ». Fictitious
// ids only.

import { cleanup, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import InboxViewPane from '../inbox/InboxViewPane.svelte';
import { viewTitle } from '../inbox/view-title';
import { fDateTime } from '../../lib/format';
import { setLang } from '../../lib/i18n';
import { placeOf } from '../../lib/inbox/act';
import { typeOfView } from '../../lib/inbox/filter';
import { gesturesOf, type InboxItem } from '../../lib/inbox/views';
import { managing } from '../../lib/servers.svelte';
import { app } from '../../lib/state.svelte';
import type { RecoveryPending } from '../../lib/team-server-manage';
import { teams, type FoundTeam } from '../../lib/teams.svelte';
import { fakeBackend, resetApp } from '../../test/ipc';
import BlockingEntry from './BlockingEntry.svelte';
import TeamRecover from './TeamRecover.svelte';

const TEAM = '2a9c00000000000000000000000000d4';
const ASKED: RecoveryPending = {
  id: 'cc'.repeat(32),
  server: 'team.acme.fr',
  team: TEAM,
  check: '7F3A-91C2',
  askedAt: 1_790_000_000,
  state: 'waiting',
};
const FOUND: FoundTeam = {
  team: TEAM,
  state: '5e'.repeat(32),
  at: Date.UTC(2026, 11, 12, 13, 3) / 1000,
  signed: true,
  against: 'earlier',
  knownAt: Date.UTC(2026, 11, 15, 8, 0) / 1000,
  members: [
    {
      id: 'a1',
      name: 'Hugo Lefèvre',
      role: 'admin',
      me: true,
      knownGone: false,
      devices: [{ id: 'h1', kind: 'desktop', lastSeen: null, me: true, knownGone: false }],
    },
    {
      id: 'b1',
      name: 'Léa Moreau',
      role: 'member',
      me: false,
      knownGone: false,
      devices: [
        { id: 'l1', kind: 'desktop', lastSeen: null, me: false, knownGone: false },
        { id: 'l2', kind: 'phone', lastSeen: null, me: false, knownGone: false },
      ],
    },
    {
      id: 'c1',
      name: 'Marc Petit',
      role: 'member',
      me: false,
      knownGone: true,
      devices: [{ id: 'm1', kind: 'desktop', lastSeen: null, me: false, knownGone: true }],
    },
  ],
};
const WORDS = Array.from({ length: 24 }, (_, i) => `mot${i + 1}`);

async function fill(el: HTMLElement, text: string) {
  await userEvent.clear(el);
  await userEvent.click(el);
  await userEvent.paste(text);
}

beforeEach(() => {
  setLang('fr');
  resetApp();
  teams.list = [];
  managing.server = '';
});
afterEach(cleanup);

describe('« Récupérer une équipe »', () => {
  it('asks for the server’s fingerprint when nothing proves it, then shows the code while the operator answers', async () => {
    let pending: RecoveryPending[] = [];
    const be = fakeBackend({
      team_recoveries: () => pending,
      team_recovery_ask: (a) => {
        if (!a.pasted) return { ...ASKED, id: '', state: 'needsProof' };
        pending = [ASKED];
        return ASKED;
      },
    });
    render(TeamRecover, { onmade: () => {}, onback: () => {}, server: 'team.acme.fr' });
    const go = screen.getByRole('button', { name: 'Demander la récupération' });
    expect(go).toBeDisabled();
    await fill(screen.getByLabelText(/Identifiant de l’équipe/), TEAM);
    await userEvent.click(go);
    const proof = await screen.findByLabelText(/Empreinte du serveur/);
    expect(go).toBeDisabled();
    await fill(proof, 'AB3D-EF5G-HJ6K-MN7P');
    await userEvent.click(go);
    expect(be.called('team_recovery_ask')[1].args).toEqual({ server: 'team.acme.fr', team: TEAM, pasted: 'AB3D-EF5G-HJ6K-MN7P' });
    expect(await screen.findByTestId('recovery-pending')).toHaveAttribute('data-state', 'waiting');
    expect(screen.getByTestId('recovery-check')).toHaveTextContent('7F3A-91C2');
  });

  const SIX = 'alpha bravo charlie delta echo foxtrot';
  async function look() {
    await userEvent.click(await screen.findByTestId('recovery-words'));
    expect(screen.queryByLabelText(/Jeton/)).toBeNull();
    await fill(screen.getByLabelText(/Les 24 mots/), WORDS.join(' '));
    await fill(screen.getByLabelText(/Les six mots de l’équipe/), SIX);
    await userEvent.click(screen.getByRole('button', { name: 'Voir l’état retrouvé' }));
    return screen.findByTestId('team-found');
  }

  it('granted, takes the 24 words and the six words, shows the state found, then recovers without who left since', async () => {
    let made: unknown = null;
    const be = fakeBackend({
      team_recoveries: () => [{ ...ASKED, state: 'granted' }],
      team_recover_look_asked: () => FOUND,
      team_recover_asked: () => ({ team: { id: TEAM }, words: WORDS }),
    });
    render(TeamRecover, { onmade: (c) => (made = c), onback: () => {} });
    await look();
    expect(be.called('team_recover_look_asked')[0].args).toEqual({ id: ASKED.id, words: WORDS.join(' '), teamWords: SIX });
    expect(screen.getByTestId('team-found-date')).toHaveTextContent(`État du ${fDateTime(FOUND.at! * 1000)}`);
    expect(screen.getByTestId('team-found-older')).toHaveTextContent(fDateTime(FOUND.knownAt! * 1000));
    expect(screen.getAllByTestId('team-found-member')).toHaveLength(3);
    // Who this computer saw leave is ticked; the others stay unless told otherwise.
    expect(screen.getByLabelText('Retirer Marc Petit')).toBeChecked();
    expect(screen.getByLabelText('Retirer Hugo Lefèvre')).not.toBeChecked();
    expect(screen.getByLabelText('Retirer Léa Moreau')).not.toBeChecked();
    await userEvent.click(screen.getByLabelText('Retirer Téléphone de Léa Moreau'));
    expect(screen.getByLabelText('Retirer Léa Moreau')).not.toBeChecked();
    expect(be.called('team_recover_asked')).toHaveLength(0);
    await userEvent.click(screen.getByRole('button', { name: 'Récupérer sans 1 membre' }));
    expect(be.called('team_recover_asked')[0].args).toEqual({
      id: ASKED.id,
      words: WORDS.join(' '),
      teamWords: SIX,
      name: '',
      choice: { state: FOUND.state, members: ['c1'], devices: ['l2'] },
    });
    await waitFor(() => expect(made).toMatchObject({ team: { id: TEAM } }));
  });

  it('a member leaves when each of their devices does, and one ticked may stay', async () => {
    const be = fakeBackend({
      team_recoveries: () => [{ ...ASKED, state: 'granted' }],
      team_recover_look_asked: () => FOUND,
      team_recover_asked: () => ({ team: { id: TEAM }, words: WORDS }),
    });
    render(TeamRecover, { onmade: () => {}, onback: () => {} });
    await look();
    await userEvent.click(screen.getByLabelText('Retirer Marc Petit'));
    await userEvent.click(screen.getByLabelText('Retirer Téléphone de Léa Moreau'));
    await userEvent.click(screen.getByLabelText('Retirer Poste de Léa Moreau'));
    expect(screen.getByLabelText('Retirer Léa Moreau')).toBeChecked();
    await userEvent.click(screen.getByTestId('team-found-go'));
    expect(be.called('team_recover_asked')[0].args).toMatchObject({ choice: { members: ['b1'], devices: [] } });
  });

  it('given up on the state found, writes nothing and keeps the request', async () => {
    const be = fakeBackend({ team_recoveries: () => [{ ...ASKED, state: 'granted' }], team_recover_look_asked: () => FOUND });
    render(TeamRecover, { onmade: () => {}, onback: () => {} });
    await look();
    await userEvent.click(screen.getByTestId('team-found-cancel'));
    expect(screen.queryByTestId('team-found')).toBeNull();
    expect(screen.getByRole('status')).toHaveTextContent('Rien n’a été écrit');
    expect(await screen.findByTestId('recovery-words')).toBeInTheDocument();
    expect(be.called('team_recover_asked')).toHaveLength(0);
    expect(be.called('team_recovery_forget')).toHaveLength(0);
    // The words of the sheet do not stay on the screen.
    await userEvent.click(screen.getByTestId('recovery-words'));
    expect(screen.getByLabelText(/Les 24 mots/)).toHaveValue('');
  });

  it('refused because the server shows another state, shows that one with the choice made', async () => {
    let shown = FOUND;
    const be = fakeBackend({
      team_recoveries: () => [{ ...ASKED, state: 'granted' }],
      team_recover_look_asked: () => shown,
      team_recover_asked: () => {
        throw 'Le serveur montre maintenant un autre état de l’équipe';
      },
    });
    render(TeamRecover, { onmade: () => {}, onback: () => {} });
    await look();
    await userEvent.click(screen.getByLabelText('Retirer Léa Moreau'));
    shown = { ...FOUND, state: '6f'.repeat(32), signed: false, at: FOUND.at! + 3600 };
    await userEvent.click(screen.getByTestId('team-found-go'));
    expect(await screen.findByRole('alert')).toHaveTextContent('un autre état');
    expect(screen.getByTestId('team-found-date')).toHaveTextContent(fDateTime(shown.at! * 1000));
    expect(screen.getByText(/Aucun appareil de l’équipe n’a signé cette date/)).toBeInTheDocument();
    expect(screen.getByLabelText('Retirer Léa Moreau')).toBeChecked();
    await userEvent.click(screen.getByTestId('team-found-go'));
    expect(be.called('team_recover_asked')[1].args).toMatchObject({ choice: { state: shown.state, members: ['b1', 'c1'] } });
  });

  it('refused, says so; the request goes', async () => {
    let pending: RecoveryPending[] = [{ ...ASKED, state: 'refused' }];
    const be = fakeBackend({ team_recoveries: () => pending, team_recovery_forget: () => void (pending = []) });
    render(TeamRecover, { onmade: () => {}, onback: () => {} });
    expect(await screen.findByTestId('recovery-pending')).toHaveTextContent('L’opérateur a refusé');
    await userEvent.click(screen.getByRole('button', { name: 'Retirer la demande' }));
    expect(be.called('team_recovery_forget')[0].args).toEqual({ id: ASKED.id });
    await waitFor(() => expect(screen.queryByTestId('recovery-pending')).toBeNull());
  });
});

describe('« Demander à l’opérateur de la retirer »', () => {
  it('names the entry to the server’s operator, then says it waits', async () => {
    const be = fakeBackend({ team_ask_drop: () => ({ id: TEAM, server: 'team.acme.fr', name: 'Acme' }) });
    const { rerender } = render(BlockingEntry, { teamId: TEAM, project: '77'.repeat(16), seq: 42, asked: false });
    await userEvent.click(screen.getByTestId('drop-ask'));
    expect(be.called('team_ask_drop')[0].args).toEqual({ team: TEAM, project: '77'.repeat(16), seq: 42 });
    await rerender({ asked: true });
    expect(screen.getByTestId('drop-asked')).toHaveTextContent('Demande envoyée à l’opérateur');
    expect(screen.queryByTestId('drop-ask')).toBeNull();
  });
});

const view = (over: Partial<InboxItem>): InboxItem => ({
  key: 'k',
  source: 'serverRecovery',
  group: 'today',
  projectId: '',
  projectName: 'team.acme.fr',
  private: false,
  title: '',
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
  ...over,
});

describe('in « À toi », for the owner and the operators', () => {
  const recovery = view({
    serverRecovery: { server: 'team.acme.fr', recovery: { id: 'cc', team: TEAM, teamName: null, check: '7F3A-91C2', at: 1 } },
  });
  const entry = view({
    source: 'serverEntry',
    serverEntry: {
      server: 'team.acme.fr',
      entry: {
        id: 'dd',
        team: TEAM,
        teamName: 'Acme',
        project: null,
        seq: 42,
        kind: 'commit',
        epoch: 3,
        device: 'ee',
        writtenAt: 1,
        size: 10,
        askedBy: 'ff',
        askedAt: 2,
      },
    },
  });

  it('a recovery: its team, its code, « Accorder » and « Refuser »', async () => {
    const be = fakeBackend({ inbox_view_act: () => null, inbox_views: () => ({ enabled: true, views: [], blocking: 0, total: 0 }) });
    expect(viewTitle(recovery)).toBe('Récupérer l’équipe 2a9c00…00d4 sur team.acme.fr');
    expect(typeOfView(recovery)).toBe('gate');
    expect(gesturesOf(recovery).map((g) => g.id)).toEqual(['accept', 'decline']);
    expect(placeOf(recovery)?.label).toBe('Gérer le serveur');
    render(InboxViewPane, { view: recovery });
    expect(screen.getByTestId('ivw-server-recovery')).toHaveTextContent(TEAM);
    expect(screen.getByTestId('ivw-server-recovery')).toHaveTextContent('7F3A-91C2');
    await userEvent.click(screen.getByRole('button', { name: 'Accorder' }));
    expect(be.called('inbox_view_act')[0].args).toMatchObject({ key: 'k', act: { act: 'accept' } });
  });

  it('an entry: what it is, « Retirer l’entrée » confirmed first', async () => {
    const be = fakeBackend({ inbox_view_act: () => null, inbox_views: () => ({ enabled: true, views: [], blocking: 0, total: 0 }) });
    expect(viewTitle(entry)).toBe('Retirer l’entrée 42 de Acme sur team.acme.fr');
    render(InboxViewPane, { view: entry });
    expect(screen.getByTestId('entry-facts')).toHaveTextContent('42');
    await userEvent.click(screen.getByRole('button', { name: 'Retirer l’entrée' }));
    expect(be.called('inbox_view_act')).toHaveLength(0);
    expect(app.modal).toMatchObject({ kind: 'confirm', danger: true });
    (app.modal as unknown as { onConfirm: () => void }).onConfirm();
    await waitFor(() => expect(be.called('inbox_view_act')[0].args).toMatchObject({ act: { act: 'accept' } }));
  });
});
