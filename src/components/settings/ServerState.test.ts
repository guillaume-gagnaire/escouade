// The server without a terminal (ESC-1): on a server's space, Réglages › Général shows its state (since when it runs,
// what runs it, its agents in a turn, its devices) and the end of its log, read through the window's connection; never
// on this computer's own space.

import { cleanup, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { connection, type ServerInfo } from '../../lib/connection.svelte';
import { setLang } from '../../lib/i18n';
import { app } from '../../lib/state.svelte';
import { fakeBackend, resetApp } from '../../test/ipc';
import SettingsModal from '../modals/SettingsModal.svelte';

const TRAVAIL: ServerInfo = {
  id: 's1',
  name: 'Travail',
  ssh: 'acme-escouade',
  host: 'escouade.acme.internal',
  remotePort: 46480,
  device: 'DESKTOP-7QK2 · Windows',
  version: '2.3.0',
  machine: { host: 'escouade', user: 'escouade' },
  active: true,
};

const OVERVIEW = {
  version: '2.3.0',
  startedAt: Date.UTC(2026, 11, 1, 9, 0),
  api: '0.0.0.0:46480',
  supervisor: 'docker',
  platform: 'coolify',
  turns: 2,
  devices: 3,
  data: '/data',
};

function server(on: boolean) {
  connection.server = on ? TRAVAIL : null;
  connection.state = on ? 'open' : 'local';
}

describe('Réglages › Général on a server: its state and its log', () => {
  beforeEach(() => {
    setLang('fr');
    resetApp();
    app.modal = { kind: 'settings', page: 'general' };
  });
  afterEach(() => {
    cleanup();
    server(false);
  });

  it('shows the state, then the end of the log, and reads more lines on demand', async () => {
    server(true);
    const write = vi.fn(async () => {});
    Object.defineProperty(navigator, 'clipboard', { value: { writeText: write }, configurable: true });
    const backend = fakeBackend({
      server_overview: () => OVERVIEW,
      server_logs: (a: { lines: number }) => ({
        lines: a.lines === 1000 ? ['older', 'one', 'two'] : ['one', 'two'],
        more: a.lines !== 1000,
      }),
      server_update_state: () => null,
    });
    render(SettingsModal, { page: 'general' });
    const state = await screen.findByTestId('server-state');
    expect(state).toHaveTextContent('État de Travail');
    expect(state).toHaveTextContent('API : 0.0.0.0:46480');
    expect(within(state).getByTestId('server-by')).toHaveTextContent('Coolify (Docker)');
    expect(state).toHaveTextContent('2 agents en plein tour');
    expect(state).toHaveTextContent('3 appareils appairés');
    expect(state).toHaveTextContent('Données : /data');

    const logs = screen.getByTestId('server-logs');
    expect(logs).toHaveTextContent('Les 200 dernières lignes.');
    expect(await within(logs).findByTestId('server-log')).toHaveTextContent('one two');
    expect(backend.called('server_logs')[0]?.args).toEqual({ lines: 200 });
    await userEvent.click(within(logs).getByRole('button', { name: 'Afficher plus' }));
    await vi.waitFor(() => expect(within(logs).getByTestId('server-log')).toHaveTextContent('older one two'));
    expect(backend.called('server_logs').at(-1)?.args).toEqual({ lines: 1000 });
    expect(within(logs).queryByRole('button', { name: 'Afficher plus' })).toBeNull();
    await userEvent.click(within(logs).getByRole('button', { name: 'Copier le journal' }));
    expect(write).toHaveBeenCalledWith('older\none\ntwo');

    // « Voir » goes to Appareils.
    await userEvent.click(within(state).getByRole('button', { name: 'Voir les appareils' }));
    expect(app.modal).toEqual({ kind: 'settings', page: 'devices' });
  });

  it('says a refusal and an empty log, and at rest by hand', async () => {
    server(true);
    fakeBackend({
      server_overview: () => ({ ...OVERVIEW, platform: undefined, supervisor: undefined, turns: 0, devices: 1 }),
      server_logs: () => {
        throw new Error('Seul un poste appairé administre le serveur : pas un téléphone.');
      },
      server_update_state: () => null,
    });
    render(SettingsModal, { page: 'general' });
    const state = await screen.findByTestId('server-state');
    expect(within(state).getByTestId('server-by')).toHaveTextContent('À la main');
    expect(state).toHaveTextContent('Au repos');
    expect(state).toHaveTextContent('1 appareil appairé');
    const logs = screen.getByTestId('server-logs');
    await vi.waitFor(() =>
      expect(within(logs).getByRole('alert')).toHaveTextContent(
        'Impossible de lire le journal : Error: Seul un poste appairé administre le serveur',
      ),
    );
    cleanup();
    fakeBackend({ server_overview: () => OVERVIEW, server_logs: () => ({ lines: [], more: false }), server_update_state: () => null });
    render(SettingsModal, { page: 'general' });
    await vi.waitFor(() => expect(screen.getByTestId('server-logs')).toHaveTextContent('Journal vide.'));
  });

  it('is not on this computer’s own space', async () => {
    server(false);
    const backend = fakeBackend({ server_overview: () => OVERVIEW });
    render(SettingsModal, { page: 'general' });
    await vi.waitFor(() => expect(screen.getAllByText(/Escouade/).length).toBeGreaterThan(0));
    expect(screen.queryByTestId('server-state')).toBeNull();
    expect(screen.queryByTestId('server-logs')).toBeNull();
    expect(backend.called('server_overview')).toHaveLength(0);
  });

  it('speaks English too', async () => {
    setLang('en');
    server(true);
    fakeBackend({
      server_overview: () => ({ ...OVERVIEW, turns: 1 }),
      server_logs: () => ({ lines: ['x'], more: false }),
      server_update_state: () => null,
    });
    render(SettingsModal, { page: 'general' });
    const state = await screen.findByTestId('server-state');
    expect(state).toHaveTextContent('State of Travail');
    expect(state).toHaveTextContent('1 agent in a turn');
    expect(screen.getByTestId('server-logs')).toHaveTextContent('Log of Travail');
  });
});
