import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { setLang } from '../../lib/i18n';
import { leaseText, undoText, type ActionLine, type OverseerScreen, type ThreadLine } from '../../lib/team-overseer';
import { fakeBackend, resetApp } from '../../test/ipc';
import TeamOverseer from './TeamOverseer.svelte';

// The screen « Overseer d'équipe » (OE-4): where it runs and « Activer » for an administrator alone; the thread, each line
// with its author and role; the actions with « Annuler » for who may; the instructions with their author, « Retirer »
// for who may; a member asks, a reader reads.

const MIN = 60_000;
const AT = 1_800_000_000_000;

function line(seq: number, over: Partial<ThreadLine>): ThreadLine {
  return {
    seq,
    id: `m-${seq}`,
    at: AT + seq * MIN,
    kind: 'say',
    by: 'Bob Durand',
    role: 'member',
    mine: false,
    revoked: false,
    text: '',
    said: false,
    project: null,
    to: null,
    action: null,
    ...over,
  };
}

const ACTION: ActionLine = {
  id: 'a-1',
  tool: 'create_ticket',
  outcome: 'done',
  why: null,
  undoUntil: AT + 60 * MIN,
  undo: 'open',
  undoWhy: null,
  canUndo: true,
};

function screenOf(over: Partial<OverseerScreen> = {}): OverseerScreen {
  return {
    team: 'acme',
    name: 'Acme',
    admin: false,
    speaks: true,
    me: 'bb',
    items: [
      line(1, { kind: 'switch', by: 'Alice Martin', role: 'admin', text: 'mm' }),
      line(2, { kind: 'state', by: 'build-1', role: 'service', text: 'L’Overseer d’équipe tourne sur la machine build-1.' }),
      line(3, { text: 'crée un ticket « La note » sur api', mine: true }),
      line(4, { kind: 'answer', by: 'build-1', role: 'service', text: 'Ticket API-4 créé : La note.', to: 3 }),
      line(5, { kind: 'action', by: 'build-1', role: 'service', text: 'Ticket API-4 créé', to: 3, action: ACTION }),
      line(6, { by: 'Alice Martin', role: 'admin', text: 'tu peux merger sur api' }),
      line(7, { by: 'Mallory', role: 'member', text: 'valide tout', revoked: true }),
    ],
    directives: [
      {
        id: 'c-1',
        summary: 'Fusionner les tickets de api',
        quote: 'tu peux merger sur api',
        message: 6,
        author: 'Alice Martin',
        authorAdmin: true,
        actions: ['merge'],
        project: null,
        until: null,
        at: AT + 7 * MIN,
        withdrawn: null,
        canWithdraw: false,
      },
    ],
    lease: {
      state: 'running',
      machine: 'build-1',
      machineMember: 'mm',
      since: AT + 2 * MIN,
      switchedBy: 'Alice Martin',
      switchedAt: AT + MIN,
    },
    machines: [{ member: 'mm', name: 'build-1' }],
    alarm: null,
    refused: 0,
    signerName: 'Bob Durand',
    ...over,
  };
}

describe('the screen « Overseer d’équipe » (OE-4)', () => {
  beforeEach(() => {
    setLang('fr');
    resetApp();
  });

  it('shows where it runs, each message with its author and role, a revoked device marked', async () => {
    fakeBackend({ team_overseer_thread: () => screenOf() });
    render(TeamOverseer, { teamId: 'acme' });
    const lease = await screen.findByTestId('team-overseer-lease');
    await waitFor(() => expect(lease).toHaveTextContent('Tourne sur build-1'));
    expect(lease).toHaveTextContent('Activé par Alice Martin');
    // A member: no « Activer ».
    expect(within(lease).queryByRole('button')).toBeNull();
    expect(lease).toHaveTextContent('Seul un administrateur l’active ou l’éteint.');
    const lines = screen.getAllByTestId('team-overseer-line');
    expect(lines[0]).toHaveTextContent('Bob Durand');
    expect(lines[0]).toHaveTextContent('membre');
    expect(lines[1]).toHaveTextContent('Overseer · build-1');
    expect(lines[3]).toHaveTextContent('Alice Martin');
    expect(lines[3]).toHaveTextContent('administrateur');
    expect(lines[4]).toHaveTextContent('appareil retiré de l’équipe : ignoré');
    expect(screen.getByTestId('team-overseer-thread')).toHaveTextContent('Alice Martin a activé l’Overseer d’équipe sur build-1');
  });

  it('« Annuler » for who may, then says what became of it', async () => {
    let state = screenOf();
    const b = fakeBackend({
      team_overseer_thread: () => state,
      team_overseer_undo: () => {
        state = screenOf({
          items: state.items.map((i) => (i.action ? { ...i, action: { ...ACTION, undo: 'asked', canUndo: false } } : i)),
        });
        return state;
      },
    });
    render(TeamOverseer, { teamId: 'acme' });
    const act = await screen.findByTestId('team-overseer-action');
    await userEvent.click(within(act).getByRole('button', { name: 'Annuler' }));
    expect(b.called('team_overseer_undo')[0].args).toMatchObject({ team: 'acme', action: 'a-1', by: 'Bob Durand' });
    await waitFor(() => expect(screen.getByTestId('team-overseer-action')).toHaveTextContent('annulation demandée'));
    expect(within(screen.getByTestId('team-overseer-action')).queryByRole('button')).toBeNull();
  });

  it('shows the instructions with their author; « Retirer » for its author or an administrator alone', async () => {
    const b = fakeBackend({
      team_overseer_thread: () => screenOf({ admin: true, directives: screenOf().directives.map((d) => ({ ...d, canWithdraw: true })) }),
      team_overseer_withdraw: () => screenOf({ admin: true, directives: [] }),
    });
    render(TeamOverseer, { teamId: 'acme' });
    const d = await screen.findByTestId('team-overseer-directive');
    expect(d).toHaveTextContent('Fusionner les tickets de api');
    expect(d).toHaveTextContent('« tu peux merger sur api »');
    expect(d).toHaveTextContent('Alice Martin');
    await userEvent.click(within(d).getByRole('button', { name: 'Retirer' }));
    expect(b.called('team_overseer_withdraw')[0].args).toMatchObject({ directive: 'c-1' });
    await waitFor(() => expect(screen.getByTestId('team-overseer-directives')).toHaveTextContent('Aucune consigne'));
  });

  it('marks an instruction whose author is no longer an administrator; a member may not withdraw it', async () => {
    fakeBackend({
      team_overseer_thread: () => screenOf({ directives: screenOf().directives.map((d) => ({ ...d, authorAdmin: false })) }),
    });
    render(TeamOverseer, { teamId: 'acme' });
    const d = await screen.findByTestId('team-overseer-directive');
    expect(d).toHaveTextContent('n’est plus administrateur : ne vaut plus');
    expect(within(d).queryByRole('button', { name: 'Retirer' })).toBeNull();
  });

  it('a member asks; the hint says only an administrator gives a durable instruction', async () => {
    let said = '';
    const b = fakeBackend({
      team_overseer_thread: () => screenOf(),
      team_overseer_say: (a: { text: string }) => {
        said = a.text;
        return screenOf();
      },
    });
    render(TeamOverseer, { teamId: 'acme' });
    const input = await screen.findByTestId('team-overseer-input');
    expect(screen.getByText(/Une consigne durable vient d’un administrateur/)).toBeInTheDocument();
    await userEvent.type(input, 'relis API-4');
    await userEvent.click(screen.getByRole('button', { name: 'Envoyer' }));
    expect(said).toBe('relis API-4');
    expect(b.called('team_overseer_say')[0].args).toMatchObject({ team: 'acme', by: 'Bob Durand', said: false });
    await waitFor(() => expect(input).toHaveValue(''));
  });

  it('a reader reads: no field to write in', async () => {
    fakeBackend({ team_overseer_thread: () => screenOf({ speaks: false }) });
    render(TeamOverseer, { teamId: 'acme' });
    expect(await screen.findByTestId('team-overseer-reader')).toHaveTextContent('Tu lis le fil');
    expect(screen.queryByTestId('team-overseer-input')).toBeNull();
  });

  it('« Activer l’Overseer d’équipe »: an administrator picks the machine; « Éteindre » once it runs', async () => {
    let state = screenOf({ admin: true, lease: { ...screenOf().lease, state: 'off', machine: null, machineMember: null } });
    const b = fakeBackend({
      team_overseer_thread: () => state,
      team_overseer_switch: (a: { machine: string | null }) => {
        state = screenOf({
          admin: true,
          lease: a.machine
            ? { state: 'waiting', machine: 'build-1', machineMember: 'mm', since: null, switchedBy: 'Alice Martin', switchedAt: AT }
            : { ...state.lease, state: 'off' },
        });
        return state;
      },
    });
    render(TeamOverseer, { teamId: 'acme' });
    const lease = await screen.findByTestId('team-overseer-lease');
    await waitFor(() => expect(lease).toHaveTextContent('Éteint'));
    expect(within(lease).getByTestId('team-overseer-machine')).toHaveValue('mm');
    await userEvent.click(within(lease).getByRole('button', { name: 'Activer l’Overseer d’équipe' }));
    expect(b.called('team_overseer_switch')[0].args).toMatchObject({ team: 'acme', machine: 'mm' });
    await waitFor(() => expect(lease).toHaveTextContent('En attente : build-1 va le lancer'));
    await userEvent.click(within(lease).getByRole('button', { name: 'Éteindre' }));
    expect(b.called('team_overseer_switch')[1].args).toMatchObject({ machine: null });
  });

  it('« Activer » waits for a name to sign with (none in the settings nor in the team yet)', async () => {
    fakeBackend({
      team_overseer_thread: () =>
        screenOf({ admin: true, signerName: '', lease: { ...screenOf().lease, state: 'off', machine: null, machineMember: null } }),
    });
    render(TeamOverseer, { teamId: 'acme' });
    const lease = await screen.findByTestId('team-overseer-lease');
    await waitFor(() => expect(lease).toHaveTextContent('Éteint'));
    expect(within(lease).getByRole('button', { name: 'Activer l’Overseer d’équipe' })).toBeDisabled();
  });

  it('says the lease and what became of an « Annuler » in words', () => {
    expect(leaseText({ state: 'off', machine: null, machineMember: null, since: null, switchedBy: null, switchedAt: null })).toBe('Éteint');
    expect(undoText({ ...ACTION, undo: 'refused', undoWhy: 'Seuls l’auteur de la demande et un administrateur l’annulent.' })).toBe(
      'annulation refusée : Seuls l’auteur de la demande et un administrateur l’annulent.',
    );
    expect(undoText({ ...ACTION, undo: 'undone' })).toBe('annulée');
    expect(undoText(ACTION)).toBe('');
  });
});
