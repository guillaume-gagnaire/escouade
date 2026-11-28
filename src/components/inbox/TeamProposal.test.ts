// The proposals of the team's Overseer in the box « À toi » (OE-3): a line « L'Overseer d'équipe · build-1 te propose
// DEM-52 », with « Accepter » and « Refuser » (never an order), what « Accepter » does said under them, and the
// answer sent on the view the member read (`inbox_view_act`). The card of the Kanban says a ticket entrusted to the
// machine, and one the team's Overseer created.
import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { setLang } from '../../lib/i18n';
import { typeOfView } from '../../lib/inbox/filter';
import { gesturesOf, type InboxItem } from '../../lib/inbox/views';
import { inboxViews } from '../../lib/inbox/views.svelte';
import { assigneeLine, overseerLine } from '../../lib/teamboard';
import type { TeamTicket } from '../../lib/types';
import { fakeBackend, project, resetApp, ticket } from '../../test/ipc';
import InboxViewPane from './InboxViewPane.svelte';
import { viewTitle } from './view-title';

function proposal(over: Partial<InboxItem> = {}): InboxItem {
  return {
    key: 'proposal:p1:' + 'ab'.repeat(16),
    source: 'teamProposal',
    group: 'today',
    projectId: 'p1',
    projectName: 'api',
    private: false,
    title: 'Je te propose de reprendre « Le texte de Bob » toi-même.',
    since: Date.now(),
    agentId: null,
    agentName: null,
    ticketId: 't2',
    ticketKey: 'DEM-52',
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
    by: 'Overseer d’équipe · build-1',
    proposal: 'entrust',
    ...over,
  };
}

let backend: ReturnType<typeof fakeBackend>;
const acts = () => backend.called('inbox_view_act').map((c) => [c.args.key, c.args.act]);

beforeEach(() => {
  cleanup();
  resetApp();
  setLang('fr');
  inboxViews.reset();
  backend = fakeBackend({
    inbox_views: () => ({ enabled: true, views: [proposal()], blocking: 0, total: 1 }),
    inbox_view_act: () => null,
  });
});

describe('a proposal of the team’s Overseer in the box « À toi » (OE-3)', () => {
  it('says who proposes what, with « Accepter » and « Refuser », never as an order', () => {
    const v = proposal();
    expect(viewTitle(v)).toBe('Overseer d’équipe · build-1 te propose DEM-52 · Je te propose de reprendre « Le texte de Bob » toi-même.');
    expect(gesturesOf(v).map((g) => [g.id, g.inBox])).toEqual([
      ['accept', true],
      ['decline', true],
    ]);
    expect(typeOfView(v)).toBe('tickets');
    // A setting, for the administrators: no ticket.
    const setting = proposal({ ticketId: null, ticketKey: null, proposal: 'setting', title: 'Imposer board.on_approve: pr' });
    expect(viewTitle(setting)).toBe('Overseer d’équipe · build-1 propose · Imposer board.on_approve: pr');
    setLang('en');
    expect(viewTitle(v)).toContain('proposes you DEM-52');
  });

  it('accepted in the panel: the answer goes on the view read, and what it does is said first', async () => {
    render(InboxViewPane, { view: proposal() });
    const pane = screen.getByTestId('ivw-pane');
    expect(pane).toHaveTextContent('Une proposition, jamais un ordre');
    await userEvent.click(within(pane).getByRole('button', { name: 'Accepter' }));
    await waitFor(() => expect(acts()).toEqual([[proposal().key, { act: 'accept' }]]));
  });

  it('declined in the panel', async () => {
    render(InboxViewPane, { view: proposal({ proposal: 'resume' }) });
    const pane = screen.getByTestId('ivw-pane');
    expect(pane).toHaveTextContent('la machine de l’équipe le reprend');
    await userEvent.click(within(pane).getByRole('button', { name: 'Refuser' }));
    await waitFor(() => expect(acts()).toEqual([[proposal().key, { act: 'decline' }]]));
  });
});

describe('the card of a ticket of the team (OE-3)', () => {
  const team = (over: Partial<TeamTicket>): TeamTicket => ({
    object: '01'.repeat(16),
    claim: '02'.repeat(16),
    keyed: true,
    holder: null,
    token: null,
    version: 0,
    assignee: 'cc'.repeat(16),
    assigneeName: 'build-1',
    assignedMe: false,
    teammate: false,
    conflicts: [],
    dismissed: [],
    refused: null,
    ...over,
  });

  it('says it is entrusted to the machine, and made by the team’s Overseer', () => {
    resetApp({ projects: [project({ team: 'acme', teamProject: 'ab'.repeat(16) })] });
    const entrusted = ticket({ team: team({ assignedMachine: true }) });
    expect(assigneeLine(entrusted)).toBe('Confié à la machine build-1 : l’Overseer d’équipe le lance');
    expect(overseerLine(entrusted)).toBeNull();
    const made = ticket({ team: team({ assignee: null, byOverseer: true }) });
    expect(overseerLine(made)).toBe('Créé par l’Overseer d’équipe');
  });
});
