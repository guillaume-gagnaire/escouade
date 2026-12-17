// « Rejoindre avec un code » (MT-6, docs/TEAM-MULTI.md § 6.4): the code opens the team's card, then the name and the
// word; the request, its wait without words or with the six to send, and what came of it. Fictive values.

import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../../lib/i18n';
import { joining } from '../../lib/servers.svelte';
import { app } from '../../lib/state.svelte';
import type { AskingView, CodeCardView } from '../../lib/team-entry';
import { teams, type TeamView } from '../../lib/teams.svelte';
import { fakeBackend, resetApp } from '../../test/ipc';
import JoinPage from './JoinPage.svelte';

const ID = '00112233445566778899aabbccddeeff';
const CODE = 'K7Q4-M2XZ-8PRT-W9HB';
const OLD_LINK = 'escouade://team/code/team.acme.fr/K7Q4M2XZ8PRTW9HB';
const LINK = `${OLD_LINK}/0123456789ABCDEF`;
const WORDS = ['cerise', 'phare', 'moulin', 'tigre', 'orage', 'plume'];
const MINE = ['banane', 'renard', 'balcon', 'sapin', 'tambour', 'nuage'];
const AT = 1_800_000_000;

const CARD: CodeCardView = {
  team: ID,
  name: 'Acme',
  server: 'team.acme.fr',
  admins: ['Léa Moreau', 'Hugo Lefèvre'],
  words: WORDS,
  verify: false,
  compare: false,
  here: false,
};

function asked(over: Partial<AskingView> = {}): TeamView {
  return {
    id: ID,
    name: 'Acme',
    server: 'team.acme.fr',
    joined: false,
    role: 'none',
    asking: { state: 'waiting', at: AT, expires: AT + 7 * 86400, admins: ['Léa Moreau'], words: [], ...over },
  } as unknown as TeamView;
}

describe('« Rejoindre avec un code » (MT-6)', () => {
  let list: TeamView[];
  let backend: ReturnType<typeof fakeBackend>;
  beforeEach(() => {
    setLang('fr');
    resetApp();
    list = [];
    teams.list = [];
    Object.assign(joining, { open: true, server: 'team.acme.fr', code: '', team: '' });
    app.now = AT * 1000 + 60_000;
    backend = fakeBackend({
      team_code_card: (a: { code: string }) => ({ ...CARD, compare: !a.code.includes('/') }),
      team_ask_by_code: () => {
        list = [asked()];
        return list[0];
      },
      team_ask_cancel: () => {
        list = [];
        return null;
      },
      team_list: () => list,
    });
  });
  afterEach(cleanup);

  const open = async (code = CODE) => {
    render(JoinPage);
    await userEvent.type(screen.getByTestId('join-code-field'), code);
    await userEvent.click(screen.getByRole('button', { name: 'Continuer' }));
    return screen.findByTestId('join-card');
  };

  it('shows the team the code opens, then asks with the name and the word; the code goes to the core alone', async () => {
    const card = await open();
    expect(backend.called('team_code_card').map((c) => c.args)).toEqual([{ server: 'team.acme.fr', code: CODE.replaceAll('-', '') }]);
    expect(card).toHaveTextContent('Acme');
    expect(card).toHaveTextContent('sur team.acme.fr · administrateurs : Léa Moreau, Hugo Lefèvre');
    expect(card).not.toHaveTextContent('C’est bien l’équipe de ton lien.');
    expect(
      within(screen.getByTestId('join-card-words'))
        .getAllByRole('listitem')
        .map((w) => w.textContent),
    ).toEqual(WORDS);
    expect(screen.getByText('Seuls les administrateurs de l’équipe lisent ton nom et ton mot.')).toBeInTheDocument();
    expect(backend.called('team_ask_by_code')).toEqual([]);
    // Typed, the code says no team: its six words are compared first, in one gesture.
    expect(within(card).getByTestId('join-compare')).toHaveTextContent(
      'Avant d’envoyer, demande à un administrateur les six mots de son équipe : ce doit être ceux-ci. Avec le lien, pas besoin.',
    );
    expect(screen.getByTestId('join-ask')).toBeDisabled();
    await userEvent.type(screen.getByTestId('join-message'), 'x{Enter}');
    expect(backend.called('team_ask_by_code')).toEqual([]);
    await userEvent.clear(screen.getByTestId('join-message'));
    await userEvent.click(screen.getByRole('checkbox', { name: 'Ce sont les mêmes six mots' }));
    // No name: said, nothing sent.
    const name = screen.getByTestId('join-name');
    await userEvent.clear(name);
    await userEvent.click(screen.getByTestId('join-ask'));
    expect(screen.getByTestId('join-failure')).toHaveTextContent('Donne ton nom');
    expect(backend.called('team_ask_by_code')).toEqual([]);
    await userEvent.type(name, 'Malik Benali');
    await userEvent.type(screen.getByTestId('join-message'), 'Je rejoins Hugo');
    await userEvent.click(screen.getByTestId('join-ask'));
    await waitFor(() => expect(joining.team).toBe(ID));
    expect(backend.called('team_ask_by_code')[0].args).toEqual({
      server: 'team.acme.fr',
      code: CODE.replaceAll('-', ''),
      name: 'Malik Benali',
      message: 'Je rejoins Hugo',
      words: WORDS,
    });
    // Then the wait, without words: nothing else to do.
    const wait = await screen.findByTestId('entry-wait');
    expect(wait).toHaveAttribute('data-state', 'waiting');
    expect(wait).toHaveTextContent('Ta demande est liée au code');
    expect(wait).toHaveTextContent('En attente de validation');
    expect(wait).toHaveTextContent('si personne ne répond');
    expect(screen.queryByTestId('entry-words')).toBeNull();
  });

  it('a code that opens nothing: said, nothing asked', async () => {
    backend = fakeBackend({
      team_code_card: () => {
        throw 'Ce code ne correspond à aucune équipe de ce serveur.';
      },
      team_list: () => [],
    });
    render(JoinPage);
    await userEvent.type(screen.getByTestId('join-code-field'), CODE);
    await userEvent.click(screen.getByRole('button', { name: 'Continuer' }));
    expect(await screen.findByTestId('join-code-said')).toHaveTextContent('Ce code ne correspond à aucune équipe de ce serveur.');
    expect(screen.queryByTestId('join-card')).toBeNull();
  });

  it('a link that came from the system is filled in, its server asked nothing before « Continuer »', async () => {
    Object.assign(joining, { server: '', code: LINK });
    render(JoinPage);
    expect(screen.getByTestId('join-code-field')).toHaveValue(LINK);
    expect(backend.called('team_code_card')).toEqual([]);
    await userEvent.click(screen.getByRole('button', { name: 'Continuer' }));
    const card = await screen.findByTestId('join-card');
    // Whole: the core checks the team it names. Nothing to compare then.
    expect(backend.called('team_code_card')[0].args).toEqual({ server: 'team.acme.fr', code: LINK });
    expect(card).toHaveTextContent('C’est bien l’équipe de ton lien.');
    expect(screen.queryByTestId('join-compare')).toBeNull();
    await userEvent.type(screen.getByTestId('join-name'), 'Malik');
    await userEvent.click(screen.getByTestId('join-ask'));
    await waitFor(() => expect(backend.called('team_ask_by_code')[0]?.args).toMatchObject({ code: LINK, words: null }));
  });

  it('a link of before is refused with what to do, its server asked nothing (ESC-910)', async () => {
    Object.assign(joining, { server: '', code: OLD_LINK });
    render(JoinPage);
    await userEvent.click(screen.getByRole('button', { name: 'Continuer' }));
    expect(await screen.findByTestId('join-code-said')).toHaveTextContent('Ce lien vient d’une version d’Escouade plus ancienne');
    expect(backend.called('team_code_card')).toEqual([]);
  });

  it('the words compared are those of this card: another code asks again', async () => {
    await open();
    await userEvent.click(screen.getByTestId('join-compared'));
    await userEvent.click(screen.getByTestId('join-change'));
    await userEvent.click(screen.getByRole('button', { name: 'Continuer' }));
    expect(await screen.findByTestId('join-compared')).not.toBeChecked();
  });

  it('with « Vérifier chaque arrivée », the six words to send and their copy; « Annuler la demande » takes it back', async () => {
    const write = vi.fn(async () => {});
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: write } });
    list = [asked({ words: MINE })];
    teams.list = list;
    joining.team = ID;
    render(JoinPage);
    const words = await screen.findByTestId('entry-words');
    expect(
      within(words)
        .getAllByRole('listitem')
        .map((w) => w.textContent),
    ).toEqual(MINE);
    expect(screen.getByTestId('entry-wait')).toHaveTextContent('Envoie ces six mots à un administrateur de l’équipe');
    await userEvent.click(screen.getByRole('button', { name: 'Copier les six mots' }));
    expect(write).toHaveBeenCalledWith(MINE.join(' '));
    await userEvent.click(screen.getByRole('button', { name: 'Annuler la demande' }));
    await waitFor(() => expect(backend.called('team_ask_cancel')[0]?.args).toEqual({ team: ID }));
    await waitFor(() => expect(joining.open).toBe(false));
  });

  it('the settings closed while the server answers stay closed', async () => {
    let answer = () => {};
    const slow = <T>(value: T) => new Promise<T>((r) => (answer = () => r(value)));
    backend = fakeBackend({
      team_code_card: () => CARD,
      team_ask_by_code: () => slow(asked()),
      team_ask_cancel: () => slow(null),
      team_list: () => list,
    });
    await open();
    await userEvent.type(screen.getByTestId('join-name'), 'Malik');
    await userEvent.click(screen.getByTestId('join-ask'));
    cleanup();
    app.modal = null;
    answer();
    await new Promise((r) => setTimeout(r, 20));
    expect(app.modal).toBeNull();

    list = [asked()];
    teams.list = list;
    joining.team = ID;
    render(JoinPage);
    await userEvent.click(await screen.findByRole('button', { name: 'Annuler la demande' }));
    cleanup();
    app.modal = null;
    answer();
    await new Promise((r) => setTimeout(r, 20));
    expect(app.modal).toBeNull();
  });

  it.each([
    ['refused', 'Demande refusée'],
    ['gone', 'Demande expirée'],
    ['otherTeam', 'Le serveur montre une autre équipe que celle du code.'],
    ['oldCard', 'Ce code n’est plus à jour.'],
  ] as const)('%s: said, and taken from the list', async (state, text) => {
    list = [asked({ state })];
    teams.list = list;
    joining.team = ID;
    render(JoinPage);
    expect(await screen.findByTestId('entry-wait')).toHaveTextContent(text);
    expect(screen.queryByRole('button', { name: 'Annuler la demande' })).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Retirer de la liste' }));
    await waitFor(() => expect(backend.called('team_ask_cancel')).toHaveLength(1));
  });
});
