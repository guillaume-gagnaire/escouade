// What a team asks of who runs its server (MT-10, docs/TEAM-MULTI.md § 13), and how it reaches them: « Récupérer une
// équipe » asked, granted, refused; « Demander à l'opérateur de la retirer »; the two lines of « À toi ». Fictitious
// ids only.

import { cleanup, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import InboxViewPane from '../inbox/InboxViewPane.svelte';
import { viewTitle } from '../inbox/view-title';
import { setLang } from '../../lib/i18n';
import { placeOf } from '../../lib/inbox/act';
import { typeOfView } from '../../lib/inbox/filter';
import { gesturesOf, type InboxItem } from '../../lib/inbox/views';
import { managing } from '../../lib/servers.svelte';
import { app } from '../../lib/state.svelte';
import type { RecoveryPending } from '../../lib/team-server-manage';
import { teams } from '../../lib/teams.svelte';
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

  it('granted, takes the 24 words and the six words, never a token', async () => {
    let made: unknown = null;
    const be = fakeBackend({
      team_recoveries: () => [{ ...ASKED, state: 'granted' }],
      team_recover_asked: () => ({ team: { id: TEAM }, words: WORDS }),
    });
    render(TeamRecover, { onmade: (c) => (made = c), onback: () => {} });
    await userEvent.click(await screen.findByTestId('recovery-words'));
    expect(screen.queryByLabelText(/Jeton/)).toBeNull();
    await fill(screen.getByLabelText(/Les 24 mots/), WORDS.join(' '));
    await fill(screen.getByLabelText(/Les six mots de l’équipe/), 'alpha bravo charlie delta echo foxtrot');
    await userEvent.click(screen.getByRole('button', { name: 'Récupérer l’équipe' }));
    expect(be.called('team_recover_asked')[0].args).toEqual({
      id: ASKED.id,
      words: WORDS.join(' '),
      teamWords: 'alpha bravo charlie delta echo foxtrot',
      name: '',
    });
    await waitFor(() => expect(made).toMatchObject({ team: { id: TEAM } }));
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
