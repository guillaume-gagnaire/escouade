import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../../lib/i18n';
import { invitationText, presetOf, type CodeView, type TeamCodeView } from '../../lib/team-code';
import type { TeamView } from '../../lib/teams.svelte';
import { fakeBackend, resetApp } from '../../test/ipc';
import TeamCode from './TeamCode.svelte';
import TeamSettingsRead from './TeamSettingsRead.svelte';

// Membres › « Code d'équipe » and Réglages › « Vérifier chaque arrivée » (MT-5): the code an administrator's device drew,
// copied as an invitation or a link, renewed, disabled, its expiry and its role; the setting off by default.

const ID = '00112233445566778899aabbccddeeff';
// A fictive code, the one of the test vectors.
const CODE = 'K7Q4-M2XZ-8PRT-W9HB';
const LINK = 'escouade://team/code/team.acme.fr/K7Q4M2XZ8PRTW9HB/0123456789ABCDEF';
const WORDS = ['marée', 'cobalt', 'ferme', 'lynx', 'prisme', 'ocre'];
const SET_AT = 1_800_000_000;

function team(over: Partial<TeamView> = {}): TeamView {
  return {
    id: ID,
    name: 'Acme',
    server: 'team.acme.fr',
    role: 'admin',
    admins: 1,
    members: 2,
    epoch: 2,
    fingerprint: WORDS,
    ...over,
  } as TeamView;
}

function code(over: Partial<CodeView> = {}): CodeView {
  return {
    code: CODE,
    compact: CODE.replaceAll('-', ''),
    generation: 1,
    role: 'member',
    expires: null,
    expired: false,
    setAt: SET_AT,
    ...over,
  };
}

function view(c: CodeView | null, over: Partial<TeamCodeView['view']> = {}): TeamCodeView {
  return {
    admin: true,
    name: 'Acme',
    server: 'team.acme.fr',
    link: c ? LINK : null,
    view: { holds: true, code: c, ended: [], verifyArrivals: false, published: !!c, unreadable: false, alarm: null, refused: 0, ...over },
  };
}

describe('Membres › « Code d’équipe » (MT-5)', () => {
  let write: ReturnType<typeof vi.fn>;
  beforeEach(() => {
    setLang('fr');
    resetApp();
    write = vi.fn(async () => {});
    Object.defineProperty(navigator, 'clipboard', { value: { writeText: write }, configurable: true });
  });

  it('shows the code, its line, and copies the invitation and the link', async () => {
    fakeBackend({ team_code: () => view(code()) });
    render(TeamCode, { team: team() });
    expect(await screen.findByTestId('team-code-value')).toHaveTextContent(CODE);
    expect(
      screen.getByText('Le code ne fait entrer personne. Chaque demande, liée à ce code, attend qu’un administrateur la fasse entrer.'),
    ).toBeInTheDocument();
    expect(screen.getByText(/N’expire pas · arrivée comme Membre/)).toBeInTheDocument();
    // What a newcomer who types the code asks for.
    const words = within(screen.getByRole('list', { name: 'Les six mots de l’équipe' })).getAllByRole('listitem');
    expect(words.map((w) => w.textContent)).toEqual(WORDS);
    await userEvent.click(screen.getByRole('button', { name: 'Copier l’invitation' }));
    expect(write).toHaveBeenLastCalledWith(`Rejoins Acme dans Escouade : team.acme.fr, code ${CODE}\n${LINK}`);
    expect(screen.getByRole('status')).toHaveTextContent('Invitation copiée.');
    await userEvent.click(screen.getByRole('button', { name: 'Copier le lien' }));
    expect(write).toHaveBeenLastCalledWith(LINK);
  });

  it('draws a first code with its expiry and role, nothing before the gesture', async () => {
    const be = fakeBackend({ team_code: () => view(null), team_code_change: () => view(code({ role: 'admin' })) });
    render(TeamCode, { team: team() });
    expect(await screen.findByText('Pas de code : personne ne peut demander à entrer avec un code.')).toBeInTheDocument();
    expect(be.called('team_code_change')).toEqual([]);
    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Expire' }), '7 jours');
    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Arrivée comme' }), 'Administrateur');
    await userEvent.click(screen.getByRole('button', { name: 'Créer un code' }));
    await waitFor(() =>
      expect(be.called('team_code_change')[0]?.args).toEqual({ team: ID, gesture: 'new', role: 'admin', expiry: 'week' }),
    );
    expect(await screen.findByTestId('team-code-value')).toHaveTextContent(CODE);
  });

  it('a code for administrators always expires: « Jamais » is not offered (ESC-910)', async () => {
    const be = fakeBackend({
      team_code: () => view(null),
      team_code_change: () => view(code({ role: 'admin', expires: SET_AT + 7 * 86_400 })),
    });
    render(TeamCode, { team: team() });
    const offers = () =>
      within(screen.getByRole('combobox', { name: 'Expire' }))
        .getAllByRole('option')
        .map((o) => o.textContent);
    await screen.findByText('Pas de code : personne ne peut demander à entrer avec un code.');
    expect(offers()).toContain('Jamais');
    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Arrivée comme' }), 'Administrateur');
    expect(offers()).toEqual(['24 h', '7 jours', '30 jours']);
    expect(screen.getByRole('combobox', { name: 'Expire' })).toHaveValue('week');
    expect(screen.getByText('Un code qui donne le rôle d’administrateur expire toujours.')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Créer un code' }));
    await waitFor(() =>
      expect(be.called('team_code_change')[0]?.args).toEqual({ team: ID, gesture: 'new', role: 'admin', expiry: 'week' }),
    );
    await screen.findByTestId('team-code-value');
    expect(offers()).not.toContain('Jamais');
  });

  it('renews keeping the role and the span, changes the role in place, and disables after a confirmation', async () => {
    const week = code({ expires: SET_AT + 7 * 86_400 });
    const be = fakeBackend({
      team_code: () => view(week),
      team_code_change: (a: { gesture: string }) =>
        a.gesture === 'disable' ? view(null, { ended: [{ generation: 1, endedAt: SET_AT, until: SET_AT + 7 * 86_400 }] }) : view(week),
    });
    render(TeamCode, { team: team() });
    await screen.findByTestId('team-code-value');
    await userEvent.click(screen.getByRole('button', { name: 'Nouveau code' }));
    await waitFor(() =>
      expect(be.called('team_code_change')[0]?.args).toEqual({ team: ID, gesture: 'new', role: 'member', expiry: 'week' }),
    );
    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Arrivée comme' }), 'Administrateur');
    await waitFor(() =>
      expect(be.called('team_code_change')[1]?.args).toEqual({ team: ID, gesture: 'settings', role: 'admin', expiry: null }),
    );
    await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Expire' }), '24 h');
    await waitFor(() =>
      expect(be.called('team_code_change')[2]?.args).toEqual({ team: ID, gesture: 'settings', role: 'member', expiry: 'day' }),
    );
    await userEvent.click(screen.getByRole('button', { name: 'Désactiver' }));
    expect(be.called('team_code_change')).toHaveLength(3);
    const confirm = screen.getByRole('alertdialog');
    await userEvent.click(confirm.querySelector('.danger') as HTMLElement);
    await waitFor(() => expect(be.called('team_code_change')[3]?.args).toEqual({ team: ID, gesture: 'disable' }));
    expect(await screen.findByText(/Ancien code \(génération 1\) gardé jusqu’au/)).toBeInTheDocument();
  });

  it('waits for the key on a new administrator’s device, and says an expired code', async () => {
    fakeBackend({ team_code: () => view(null, { holds: false }) });
    const { unmount } = render(TeamCode, { team: team() });
    expect(await screen.findByTestId('team-code-waiting')).toBeInTheDocument();
    unmount();
    fakeBackend({ team_code: () => view(code({ expires: SET_AT, expired: true })) });
    render(TeamCode, { team: team() });
    expect(await screen.findByText(/Expiré : plus personne ne trouve l’équipe avec ce code ·/)).toHaveClass('alert');
    expect(screen.getByRole('button', { name: 'Copier l’invitation' })).toBeDisabled();
  });

  it('keeps the span of a code for the next, and writes no invitation without a code', () => {
    expect(presetOf(code())).toBe('never');
    expect(presetOf(code({ expires: SET_AT + 86_400 }))).toBe('day');
    expect(presetOf(code({ expires: SET_AT + 3 * 86_400 }))).toBe('week');
    expect(presetOf(code({ expires: SET_AT + 30 * 86_400 }))).toBe('month');
    expect(invitationText(view(null))).toBe('');
  });
});

describe('Réglages › « Vérifier chaque arrivée » (MT-5)', () => {
  beforeEach(() => {
    setLang('fr');
    resetApp();
  });

  it('is off by default, and an administrator turns it on', async () => {
    const be = fakeBackend({ team_code: () => view(null), team_code_change: () => view(null, { verifyArrivals: true }) });
    render(TeamSettingsRead, { teamId: ID, admin: true, onsub: () => {} });
    const sw = await screen.findByRole('switch', { name: 'Vérifier chaque arrivée' });
    expect(sw).toHaveAttribute('aria-checked', 'false');
    expect(
      screen.getByText(
        'Le nouveau venu t’envoie six mots, que tu retrouves parmi trois suites avant de le faire entrer. Toujours le cas quand le code donne le rôle d’administrateur.',
      ),
    ).toBeInTheDocument();
    await userEvent.click(sw);
    await waitFor(() => expect(be.called('team_code_change')[0]?.args).toEqual({ team: ID, gesture: 'verify', on: true }));
    expect(sw).toHaveAttribute('aria-checked', 'true');
  });

  it('is read, not changed, by a member', async () => {
    fakeBackend({ team_code: () => view(null, { holds: false, verifyArrivals: true }) });
    render(TeamSettingsRead, { teamId: ID, admin: false, onsub: () => {} });
    expect(await screen.findByText('Activé par un administrateur')).toBeInTheDocument();
    expect(screen.queryByRole('switch', { name: 'Vérifier chaque arrivée' })).toBeNull();
  });
});
