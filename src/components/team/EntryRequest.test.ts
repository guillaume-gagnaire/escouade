// A request to enter by the team code, as an administrator answers it (MT-6, docs/TEAM-MULTI.md § 6.5): one click, or
// the six words among three suites; refuse, bar the account, refuse those of the old code; in Membres and in « À toi ».

import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLang } from '../../lib/i18n';
import type { InboxItem } from '../../lib/inbox/views';
import { menu } from '../../lib/menu.svelte';
import { app } from '../../lib/state.svelte';
import type { EntryRequestView } from '../../lib/team-entry';
import { waitingOf } from '../../lib/team-window';
import type { TeamView } from '../../lib/teams.svelte';
import { fakeBackend, resetApp } from '../../test/ipc';
import InboxViewPane from '../inbox/InboxViewPane.svelte';
import { viewTitle } from '../inbox/view-title';
import EntryRequest from './EntryRequest.svelte';
import TeamEntries from './TeamEntries.svelte';

const ID = '00112233445566778899aabbccddeeff';
const R1 = 'a1'.repeat(16);
const R2 = 'b2'.repeat(16);
const SUITES = [
  'banane renard balcon sapin tambour nuage',
  'cerise phare moulin tigre orage plume',
  'citron loutre escalier érable violon brume',
];

function request(over: Partial<EntryRequestView> = {}): EntryRequestView {
  return {
    id: R1,
    at: 1_800_000_000,
    name: 'Malik Benali',
    message: 'Je rejoins le projet mobile',
    role: 'member',
    oldCode: false,
    known: false,
    verify: false,
    suites: [],
    ...over,
  };
}

const team = (requests: EntryRequestView[]): TeamView =>
  ({ id: ID, name: 'Acme', server: 'team.acme.fr', joined: true, role: 'admin', admissions: [], requests }) as unknown as TeamView;

const props = (r: EntryRequestView) => ({ team: ID, teamName: 'Acme', server: 'team.acme.fr', request: r });

describe('a request to enter by the team code (MT-6)', () => {
  let entered: boolean;
  let backend: ReturnType<typeof fakeBackend>;
  beforeEach(() => {
    setLang('fr');
    resetApp();
    menu.open = null;
    entered = true;
    backend = fakeBackend({
      team_request_admit: () => ({ entered, team: team([]) }),
      team_request_refuse: () => team([]),
      team_requests_refuse_old: () => team([]),
      team_list: () => [team([])],
    });
  });
  afterEach(cleanup);

  it('« Faire entrer » in one click, on the name, the message and what this computer checked', async () => {
    render(EntryRequest, props(request()));
    const card = screen.getByTestId('entry-request');
    expect(screen.getByTestId('entry-message')).toHaveTextContent('Je rejoins le projet mobile');
    for (const text of ['Arrivée : Membre', 'Par le code d’équipe', 'Nouveau sur team.acme.fr', 'vérifié sur ce poste'])
      expect(card).toHaveTextContent(text);
    expect(card).toHaveTextContent('Le code peut avoir circulé : si tu ne reconnais pas Malik, refuse.');
    expect(screen.queryByTestId('entry-suites')).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Faire entrer Malik' }));
    expect(backend.called('team_request_admit').map((c) => c.args)).toEqual([{ team: ID, request: R1, words: null }]);
  });

  it('with the option, the suite is chosen first; what was chosen goes to the core, which knows', async () => {
    render(EntryRequest, props(request({ verify: true, suites: SUITES })));
    const set = screen.getByRole('group', { name: 'Acme vérifie chaque arrivée. Quels sont les six mots que Malik t’a envoyés ?' });
    expect(within(set).getAllByRole('radio')).toHaveLength(4);
    const go = screen.getByRole('button', { name: 'Faire entrer Malik' });
    expect(go).toBeDisabled();
    expect(within(set).queryByRole('radio', { checked: true })).toBeNull();
    await userEvent.click(within(set).getByRole('radio', { name: SUITES[1] }));
    entered = false;
    await userEvent.click(go);
    expect(backend.called('team_request_admit')[0].args).toEqual({ team: ID, request: R1, words: SUITES[1] });
    await waitFor(() =>
      expect(app.toasts.at(-1)?.text).toBe(
        'Les mots ne sont pas les siens : la demande est refusée. Ce n’est peut-être pas la bonne personne.',
      ),
    );
  });

  it('a code that makes administrators says why it asks', async () => {
    render(EntryRequest, props(request({ role: 'admin', verify: true, suites: SUITES })));
    const why =
      'Malik deviendra administrateur : vérifie d’abord que c’est la bonne personne. Quels sont les six mots que Malik t’a envoyés ?';
    expect(screen.getByRole('group', { name: why })).toBeInTheDocument();
  });

  it('« Aucune de ces suites » refuses, and says so on its button', async () => {
    render(EntryRequest, props(request({ verify: true, suites: SUITES })));
    await userEvent.click(screen.getByRole('radio', { name: 'Aucune de ces suites' }));
    entered = false;
    await userEvent.click(screen.getByRole('button', { name: 'Refuser la demande' }));
    expect(backend.called('team_request_admit')[0].args).toEqual({ team: ID, request: R1, words: '' });
  });

  it('refuses, or refuses and bars the account from the menu', async () => {
    render(EntryRequest, props(request()));
    await userEvent.click(screen.getByTestId('entry-refuse-menu'));
    expect(menu.open!.items.map((i) => i.label)).toEqual(['Refuser et bloquer ce compte']);
    expect(backend.called('team_request_refuse')).toEqual([]);
    menu.open!.items[0].onClick!();
    await waitFor(() => expect(backend.called('team_request_refuse')[0]?.args).toEqual({ team: ID, request: R1, block: true }));
    await waitFor(() => expect(screen.getByRole('button', { name: 'Refuser' })).toBeEnabled());
    await userEvent.click(screen.getByRole('button', { name: 'Refuser' }));
    expect(backend.called('team_request_refuse')[1].args).toEqual({ team: ID, request: R1, block: false });
  });

  it('Membres lists them, says those of the old code and refuses these in one gesture; the tile counts them', async () => {
    const t1 = team([request(), request({ id: R2, name: 'Ana Pires', oldCode: true })]);
    expect(waitingOf(t1)).toBe(2);
    render(TeamEntries, { team: t1 });
    expect(screen.getByTestId('team-entries')).toHaveTextContent('Malik Benali veut entrer');
    expect(screen.getAllByTestId('entry-old')).toHaveLength(1);
    await userEvent.click(screen.getByTestId('entries-refuse-old'));
    expect(backend.called('team_requests_refuse_old').map((c) => c.args)).toEqual([{ team: ID }]);
    cleanup();
    render(TeamEntries, { team: team([request()]) });
    expect(screen.queryByTestId('entries-refuse-old')).toBeNull();
  });

  it('« À toi » shows the same request, its gestures alone', async () => {
    const view = {
      key: `teamadmission:${ID}:${R1}`,
      source: 'teamAdmission',
      group: 'today',
      title: 'Malik Benali',
      since: 1_800_000_000_000,
      projectId: '',
      projectName: 'Acme',
      teamRequest: { team: ID, teamName: 'Acme', server: 'team.acme.fr', request: request() },
    } as unknown as InboxItem;
    expect(viewTitle(view)).toBe('Malik Benali veut entrer dans Acme');
    render(InboxViewPane, { view });
    expect(screen.getAllByRole('button', { name: /Faire entrer/ })).toHaveLength(1);
    await userEvent.click(screen.getByRole('button', { name: 'Faire entrer Malik' }));
    expect(backend.called('team_request_admit')).toHaveLength(1);
    expect(backend.called('inbox_view_act')).toEqual([]);
  });
});
