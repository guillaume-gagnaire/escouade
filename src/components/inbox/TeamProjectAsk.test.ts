// A project a member proposes to the team, in the box « À toi » of an administrator (TU-3): « Bob Durand propose
// « api » », the preview of the proposal (name, address, what will go as counts), and three gestures: « Accepter »,
// « Restreindre l'accès… » (who has access, the member who proposed always in) and « Refuser » (a reason, optional).
import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { setLang } from '../../lib/i18n';
import { typeOfView } from '../../lib/inbox/filter';
import { gesturesOf, type InboxItem, type TeamProjectAsk } from '../../lib/inbox/views';
import { inboxViews } from '../../lib/inbox/views.svelte';
import { fakeBackend, resetApp } from '../../test/ipc';
import InboxViewPane from './InboxViewPane.svelte';
import { viewTitle } from './view-title';

const BOB = 'b0'.repeat(16);
const CLAIRE = 'c1'.repeat(16);
const ALICE = 'a1'.repeat(16);

function ask(over: Partial<TeamProjectAsk> = {}): TeamProjectAsk {
  return {
    team: 'acme',
    teamName: 'Acme',
    id: 'ee'.repeat(16),
    name: 'api',
    repos: [{ url: 'https://github.com/acme/api.git', folder: '' }],
    prefix: 'API',
    offer: { files: true, tickets: 23, docs: true, pages: 4, decisions: 12, documents: 3, memories: 0 },
    by: BOB,
    author: 'Bob Durand',
    at: 1_790_000_000,
    members: [
      { id: ALICE, admin: true, me: true },
      { id: BOB, admin: false, me: false },
      { id: CLAIRE, admin: false, me: false },
    ],
    ...over,
  };
}

function view(over: Partial<InboxItem> = {}): InboxItem {
  const a = ask();
  return {
    key: `teamproject:acme:${a.id}`,
    source: 'teamProject',
    group: 'today',
    projectId: '',
    projectName: 'Acme',
    private: false,
    title: 'api',
    since: Date.now(),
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
    by: 'Bob Durand',
    mark: null,
    teamProject: a,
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
    inbox_views: () => ({ enabled: true, views: [view()], blocking: 0, total: 1 }),
    inbox_view_act: () => null,
  });
});

describe('a project a member proposes, in « À toi » (TU-3)', () => {
  it('says who proposes what, with its three gestures, a go-ahead of an administrator', () => {
    const v = view();
    expect(viewTitle(v)).toBe('Bob Durand propose « api »');
    expect(viewTitle(view({ by: null }))).toBe('Un membre propose « api »');
    expect(gesturesOf(v).map((g) => [g.id, g.inBox])).toEqual([
      ['accept', true],
      ['restrict', true],
      ['decline', true],
    ]);
    expect(typeOfView(v)).toBe('gate');
    setLang('en');
    expect(viewTitle(v)).toBe('Bob Durand proposes “api”');
  });

  it('shows the preview of the proposal: the name, the address, what will go as counts', () => {
    render(InboxViewPane, { view: view() });
    const pane = screen.getByTestId('ivw-pane');
    const preview = within(pane).getByTestId('ivw-team-project');
    expect(preview).toHaveTextContent('https://github.com/acme/api.git');
    expect(within(pane).getByTestId('ivw-team-project-goes')).toHaveTextContent('23 tickets, la spec (4 pages), 12 décisions, 3 documents');
    expect(pane).toHaveTextContent('le poste du membre fait le partage');
    cleanup();
    const bare = ask({ offer: { files: false, tickets: 0, docs: false, pages: 0, decisions: 0, documents: 0, memories: 0 } });
    render(InboxViewPane, { view: view({ teamProject: bare }) });
    expect(screen.getByTestId('ivw-team-project-goes')).toHaveTextContent('Le projet seul, sans ticket ni doc.');
  });

  it('« Accepter » goes on the view read', async () => {
    render(InboxViewPane, { view: view() });
    await userEvent.click(within(screen.getByTestId('ivw-pane')).getByRole('button', { name: 'Accepter' }));
    await waitFor(() => expect(acts()).toEqual([[view().key, { act: 'accept' }]]));
  });

  it('« Restreindre l’accès… » asks who, the member who proposed always in', async () => {
    render(InboxViewPane, { view: view() });
    const pane = screen.getByTestId('ivw-pane');
    await userEvent.click(within(pane).getByRole('button', { name: 'Restreindre l’accès…' }));
    const access = within(pane).getByTestId('ivw-team-project-access');
    const bob = access.querySelector<HTMLInputElement>(`input[data-member="${BOB}"]`)!;
    expect(bob.checked && bob.disabled).toBe(true);
    expect(access).toHaveTextContent('Bob Durand · a proposé');
    // This administrator keeps access too: who makes it has access to it.
    const me = access.querySelector<HTMLInputElement>(`input[data-member="${ALICE}"]`)!;
    expect(me.checked && me.disabled).toBe(true);
    expect(access).toHaveTextContent('Toi');
    // The other gestures wait while the form is open.
    expect(within(pane).queryByRole('button', { name: 'Accepter' })).toBeNull();
    await userEvent.click(access.querySelector<HTMLInputElement>(`input[data-member="${CLAIRE}"]`)!);
    await userEvent.click(within(access).getByRole('button', { name: 'Accepter pour eux' }));
    await waitFor(() => expect(acts()).toEqual([[view().key, { act: 'restrict', members: [BOB, ALICE, CLAIRE] }]]));
  });

  it('« Refuser » asks for a reason, optional, said to the member', async () => {
    render(InboxViewPane, { view: view() });
    const pane = screen.getByTestId('ivw-pane');
    await userEvent.click(within(pane).getByRole('button', { name: 'Refuser' }));
    await userEvent.type(within(pane).getByLabelText('La raison, pour le membre (facultatif)'), 'Pas avant la 2.4.');
    await userEvent.click(within(pane).getByRole('button', { name: 'Refuser' }));
    await waitFor(() => expect(acts()).toEqual([[view().key, { act: 'decline', reason: 'Pas avant la 2.4.' }]]));
  });

  it('« Refuser » without a reason', async () => {
    render(InboxViewPane, { view: view() });
    const pane = screen.getByTestId('ivw-pane');
    await userEvent.click(within(pane).getByRole('button', { name: 'Refuser' }));
    await userEvent.click(within(pane).getByRole('button', { name: 'Refuser' }));
    await waitFor(() => expect(acts()).toEqual([[view().key, { act: 'decline', reason: null }]]));
  });
});
