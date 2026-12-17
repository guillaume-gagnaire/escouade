// Réglages › Serveurs, « Serveurs d’équipe » (ESC-867, MT-8): one code for every team of the account, the six words
// compared, then the new device in each team; the account's devices, each but this one with « Retirer »; the new
// device's side, by the server's address and the code.

import { cleanup, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../../lib/i18n';
import { askAccount, teams, type AccountPairView, type TeamView } from '../../lib/teams.svelte';
import { fakeBackend, resetApp } from '../../test/ipc';
import TeamAccountDevices from './TeamAccountDevices.svelte';

const WORDS = ['abri', 'balcon', 'cadre', 'dauphin', 'ecrou', 'fable'];

function team(id: string, name: string): TeamView {
  return { id, name, server: 'team.example.test', joined: true, role: 'admin' } as TeamView;
}

describe('Serveurs d’équipe', () => {
  beforeEach(() => {
    setLang('fr');
    resetApp();
    vi.useFakeTimers({ shouldAdvanceTime: true });
  });
  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  it('adds a device to the account: the code, the six words, then every team at once', async () => {
    let state: AccountPairView['state'] = 'waiting';
    const pair = (): AccountPairView => ({
      code: 'K7Q4M-2XZ8P',
      server: 'team.example.test',
      expiresAt: 0,
      state,
      words: state === 'words' || state === 'admitted' ? WORDS : [],
      teams: 2,
    });
    const admit = vi.fn(() => {
      state = 'admitted';
      return pair();
    });
    fakeBackend({
      team_list: () => [team('a1', 'ACME'), team('b2', 'Blue')],
      team_account_pair_start: () => pair(),
      team_account_pair_step: () => {
        state = 'words';
        return pair();
      },
      team_account_pair_admit: admit,
    });
    teams.loaded = false;
    render(TeamAccountDevices);
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    // « Ajouter un appareil à mon compte » from the server's menu (TeamServers).
    askAccount('team.example.test', 'add');
    expect(await screen.findByTestId('team-account-code')).toHaveTextContent('K7Q4M-2XZ8P');
    expect(screen.getByTestId('team-account-pairing')).toHaveTextContent('team.example.test');

    await vi.advanceTimersByTimeAsync(1100);
    const words = await screen.findByTestId('team-account-words');
    expect(words).toHaveTextContent('dauphin');
    expect(screen.getByTestId('team-account-pairing')).toHaveTextContent('tes 2 équipes');

    await user.click(screen.getByTestId('team-account-admit'));
    expect(admit).toHaveBeenCalledWith(expect.objectContaining({ server: 'team.example.test', words: WORDS }));
    expect(await screen.findByTestId('team-account-admitted')).toHaveTextContent('dans tes 2 équipes');
  });

  describe('the new device not admitted', () => {
    const words = (over: Partial<AccountPairView> = {}): AccountPairView => ({
      code: 'K7Q4M-2XZ8P',
      server: 'team.example.test',
      expiresAt: 0,
      state: 'words',
      words: WORDS,
      teams: 1,
      ...over,
    });
    const open = async (over: Record<string, (a: any) => unknown>) => {
      fakeBackend({ team_list: () => [team('a1', 'ACME')], team_account_pair_start: () => words(), ...over });
      teams.loaded = false;
      const view = render(TeamAccountDevices);
      askAccount('team.example.test', 'add');
      await screen.findByTestId('team-account-words');
      return view;
    };

    it('refused, it is out of the account', async () => {
      const cancel = vi.fn();
      await open({ team_account_pair_refuse: () => words({ state: 'refused', words: [] }), team_account_pair_cancel: cancel });
      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
      await user.click(screen.getByRole('button', { name: 'Les mots diffèrent' }));
      expect(await screen.findByTestId('team-account-refused')).toHaveTextContent('l’appareil est sorti de ton compte');
      // Nothing left to give up.
      await user.click(screen.getByRole('button', { name: 'Fermer' }));
      expect(cancel).not.toHaveBeenCalled();
    });

    it('refused while the server does not answer, it is said to be still to do', async () => {
      await open({ team_account_pair_refuse: () => words({ state: 'refused', words: [], owed: true }) });
      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
      await user.click(screen.getByRole('button', { name: 'Les mots diffèrent' }));
      expect(await screen.findByTestId('team-account-owed')).toHaveTextContent('n’est pas encore sorti de ton compte');
      expect(screen.queryByTestId('team-account-refused')).toBeNull();
    });

    it('out of time, nothing is added', async () => {
      await open({ team_account_pair_admit: () => words({ state: 'expired', words: [] }) });
      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
      await user.click(screen.getByTestId('team-account-admit'));
      expect(await screen.findByTestId('team-account-expired')).toHaveTextContent('rien n’est ajouté');
    });

    it('the page left, it is given up', async () => {
      const cancel = vi.fn();
      const view = await open({ team_account_pair_cancel: cancel });
      view.unmount();
      await vi.waitFor(() => expect(cancel).toHaveBeenCalledWith(expect.objectContaining({ server: 'team.example.test' })));
    });
  });

  it('lists the devices of the account, removes another one, never this one', async () => {
    const remove = vi.fn(() => ({ server: 'team.example.test', account: 'ac', devices: ['aaaa1111'], me: 'aaaa1111', teams: [] }));
    fakeBackend({
      team_list: () => [team('a1', 'ACME')],
      team_server_account: () => ({
        server: 'team.example.test',
        account: 'ac',
        devices: ['aaaa1111', 'bbbb2222'],
        me: 'aaaa1111',
        teams: [],
      }),
      team_account_remove_device: remove,
    });
    teams.loaded = false;
    render(TeamAccountDevices);
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    askAccount('team.example.test', 'devices');
    const rows = await screen.findAllByTestId('team-account-device');
    expect(rows).toHaveLength(2);
    expect(rows[0]).toHaveTextContent('cet appareil');
    expect(within(rows[0]).queryByTestId('team-account-remove')).toBeNull();

    await user.click(within(rows[1]).getByTestId('team-account-remove'));
    await user.click(within(rows[1]).getByRole('button', { name: 'Retirer' }));
    expect(remove).toHaveBeenCalledWith(expect.objectContaining({ server: 'team.example.test', device: 'bbbb2222' }));
    expect(await screen.findAllByTestId('team-account-device')).toHaveLength(1);
  });

  it('the new device joins by the address and the code, and shows its six words', async () => {
    const join = vi.fn(() => ({ server: 'team.example.test', words: WORDS, teams: [team('a1', 'ACME'), team('b2', 'Blue')], pins: 1 }));
    fakeBackend({ team_list: () => [], team_account_join: join });
    teams.loaded = false;
    render(TeamAccountDevices);
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    await user.click(await screen.findByText('Rejoindre mon compte par un code'));
    const form = await screen.findByTestId('team-account-join');
    await user.type(within(form).getByLabelText('Adresse du serveur'), 'https://team.example.test');
    await user.type(within(form).getByLabelText('Code'), 'K7Q4M-2XZ8P');
    await user.click(within(form).getByRole('button', { name: 'Rejoindre' }));
    expect(join).toHaveBeenCalledWith(expect.objectContaining({ server: 'https://team.example.test', code: 'K7Q4M-2XZ8P' }));
    const joined = await screen.findByTestId('team-account-joined');
    expect(joined).toHaveTextContent('fable');
    expect(joined).toHaveTextContent('2 équipes t’attendent ; 1 empreintes');
  });
});
