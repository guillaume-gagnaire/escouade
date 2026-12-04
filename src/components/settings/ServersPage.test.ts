// Réglages › Serveurs (ESC-730): laid out as the other pages of direction A. « Se connecter à un serveur » on the right of
// the group's title once a server is known, beside the text of the empty state before; the keychain's note under the
// title; asking to remove a server opens under its row. In French and in English.

import { cleanup, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { connection, type ServerInfo } from '../../lib/connection.svelte';
import { setLang } from '../../lib/i18n';
import { servers } from '../../lib/servers.svelte';
import { app } from '../../lib/state.svelte';
import { fakeBackend, resetApp } from '../../test/ipc';
import ServersPage from './ServersPage.svelte';

const TRAVAIL: ServerInfo = {
  id: 's1',
  name: 'Travail',
  ssh: 'acme-escouade',
  host: 'escouade.acme.internal',
  remotePort: 46480,
  device: 'DESKTOP-7QK2 · Windows',
  version: '2.3.2',
  machine: { host: 'escouade', user: 'escouade' },
  active: false,
  lastSeen: 1_700_000_000_000,
};

function view(list: ServerInfo[], tokensInFile = false) {
  fakeBackend({
    servers_view: () => ({ servers: list, active: null, tokensInFile, thisDevice: 'D' }),
    server_forget: () => true,
  });
}

describe('Réglages › Serveurs', () => {
  beforeEach(() => {
    setLang('fr');
    resetApp();
    Object.assign(connection, { state: 'local', latency: null, problem: null });
    servers.view = null;
  });
  afterEach(cleanup);

  it('with no server, says what a server is, its action beside the text, the keychain under the title', async () => {
    view([]);
    render(ServersPage);
    const empty = await screen.findByTestId('servers-empty');
    expect(empty).toHaveTextContent('Aucun serveur pour l’instant');
    expect(empty).toHaveTextContent('toujours allumée');
    expect(empty).toHaveTextContent('tunnel SSH');
    // One « Se connecter à un serveur », in the empty state: none on the right of the title.
    const connect = screen.getAllByTestId('servers-connect');
    expect(connect).toHaveLength(1);
    expect(empty).toContainElement(connect[0]);
    const group = screen.getByTestId('servers-group');
    expect(within(group).getByRole('heading', { name: 'Serveurs de ce poste' })).toBeVisible();
    expect(within(group).getByText(/gardé dans le trousseau de ce poste, jamais dans les réglages/)).toBeVisible();
    expect(screen.queryAllByTestId('server-row')).toHaveLength(0);
  });

  it('opens the window « Se connecter à un serveur » from the empty state', async () => {
    view([]);
    render(ServersPage);
    await userEvent.click(await screen.findByRole('button', { name: 'Se connecter à un serveur' }));
    expect(app.modal).toEqual({ kind: 'connectServer' });
  });

  it('lists the servers, « Se connecter à un serveur » on the right of the title, and asks under the row to remove one', async () => {
    view([TRAVAIL, { ...TRAVAIL, id: 's2', name: 'Labo', ssh: 'labo-gpu', host: '10.4.0.12' }]);
    render(ServersPage);
    const rows = await screen.findAllByTestId('server-row');
    expect(rows).toHaveLength(2);
    expect(screen.queryByTestId('servers-empty')).toBeNull();
    expect(rows[0]).toHaveTextContent('Travail');
    expect(rows[0]).toHaveTextContent('Pas connecté');
    expect(rows[0]).toHaveTextContent('acme-escouade → escouade.acme.internal');
    expect(rows[0]).toHaveTextContent('Ce poste y est « DESKTOP-7QK2 · Windows »');
    // The action of the page, in the title's row of its group (as « Connecter… » of the code hosts).
    const heading = screen.getByRole('heading', { name: 'Serveurs de ce poste' });
    const connect = screen.getByTestId('servers-connect');
    expect(heading.parentElement).toContainElement(connect);
    await userEvent.click(connect);
    expect(app.modal).toEqual({ kind: 'connectServer' });
    // Remove: the question opens under the row it removes, not at the foot of the page.
    await userEvent.click(within(rows[1]).getByRole('button', { name: 'Retirer' }));
    const ask = screen.getByRole('alertdialog', { name: 'Retirer Labo de ce poste ?' });
    expect(rows[1]).toContainElement(ask);
    await userEvent.click(within(ask).getByRole('button', { name: 'Annuler' }));
    expect(screen.queryByRole('alertdialog')).toBeNull();
  });

  it('says where the tokens are kept when this computer has no keychain', async () => {
    view([TRAVAIL], true);
    render(ServersPage);
    await screen.findAllByTestId('server-row');
    expect(screen.getByText(/n’a pas de trousseau/)).toBeVisible();
  });

  it('in English', async () => {
    setLang('en');
    view([]);
    render(ServersPage);
    const empty = await screen.findByTestId('servers-empty');
    expect(empty).toHaveTextContent('No server yet');
    expect(within(empty).getByRole('button', { name: 'Connect to a server' })).toBeVisible();
    expect(screen.getByRole('heading', { name: 'This computer’s servers' })).toBeVisible();
  });
});
