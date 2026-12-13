// Réglages › Serveurs (ESC-730): laid out as the other pages of direction A. « Ajouter un serveur » (EX-1) on the right of
// the group's title once a server is known, beside the text of the empty state before; the keychain's note under the
// title; asking to remove a server opens under its row. In French and in English.

import { cleanup, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { connection, type ServerInfo } from '../../lib/connection.svelte';
import { setLang } from '../../lib/i18n';
import { adding, servers } from '../../lib/servers.svelte';
import { app } from '../../lib/state.svelte';
import { fakeBackend, resetApp } from '../../test/ipc';
import ServersPage from './ServersPage.svelte';

const TRAVAIL: ServerInfo = {
  id: 's1',
  name: 'Travail',
  address: 'https://escouade.acme.internal',
  host: 'escouade.acme.internal',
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
    Object.assign(connection, { server: null, state: 'local', latency: null, problem: null });
    servers.view = null;
    adding.open = false;
  });
  afterEach(cleanup);

  it('with no server, says what a server is, its action beside the text, the keychain under the title', async () => {
    view([]);
    render(ServersPage);
    const empty = await screen.findByTestId('servers-empty');
    expect(empty).toHaveTextContent('Aucun serveur');
    expect(empty).toHaveTextContent('quand ce poste est éteint');
    expect(empty).toHaveTextContent('Un serveur d’équipe partage Kanban, docs et mémoire');
    // One « Ajouter un serveur », in the empty state: none on the right of the title.
    const connect = screen.getAllByTestId('servers-connect');
    expect(connect).toHaveLength(1);
    expect(empty).toContainElement(connect[0]);
    const group = screen.getByTestId('servers-group');
    expect(within(group).getByRole('heading', { name: 'Serveurs' })).toBeVisible();
    expect(within(group).getByText(/dans le trousseau de ce poste/)).toBeVisible();
    expect(screen.queryAllByTestId('server-row')).toHaveLength(0);
  });

  it('opens « Ajouter un serveur » on its one field from the empty state, and goes back to the list', async () => {
    view([]);
    render(ServersPage);
    await userEvent.click(await screen.findByRole('button', { name: 'Ajouter un serveur' }));
    expect(app.modal).toEqual({ kind: 'settings', page: 'servers' });
    expect(adding.open).toBe(true);
    const add = await screen.findByTestId('add-server');
    // One field, the address; the kind is never asked, no SSH host listed.
    expect(within(add).getAllByRole('textbox')).toHaveLength(1);
    expect(within(add).queryAllByRole('radio')).toEqual([]);
    expect(add).toHaveTextContent('Rien de secret ne part avant que la sorte soit connue.');
    adding.open = false;
    expect(await screen.findByTestId('servers-group')).toBeVisible();
  });

  it('lists the servers, « Ajouter un serveur » on the right of the title, and asks under the row to remove one', async () => {
    view([TRAVAIL, { ...TRAVAIL, id: 's2', name: 'Labo', address: 'https://10.4.0.12', host: '10.4.0.12' }]);
    render(ServersPage);
    const rows = await screen.findAllByTestId('server-row');
    expect(rows).toHaveLength(2);
    expect(screen.queryByTestId('servers-empty')).toBeNull();
    expect(rows[0]).toHaveTextContent('Travail');
    expect(rows[0]).toHaveTextContent('Pas connecté');
    expect(rows[0]).toHaveTextContent('https://escouade.acme.internal');
    expect(rows[0]).toHaveTextContent('Nom de ce poste : « DESKTOP-7QK2 · Windows »');
    // The action of the page, in the title's row of its group (as « Connecter… » of the code hosts).
    const heading = screen.getByRole('heading', { name: 'Serveurs' });
    const connect = screen.getByTestId('servers-connect');
    expect(heading.parentElement).toContainElement(connect);
    await userEvent.click(connect);
    expect(app.modal).toEqual({ kind: 'settings', page: 'servers' });
    expect(adding.open).toBe(true);
    adding.open = false;
    // Remove: the question opens under the row it removes, not at the foot of the page.
    const again = await screen.findAllByTestId('server-row');
    await userEvent.click(within(again[1]).getByRole('button', { name: 'Retirer' }));
    const ask = screen.getByRole('alertdialog', { name: 'Retirer Labo de ce poste ?' });
    expect(again[1]).toContainElement(ask);
    await userEvent.click(within(ask).getByRole('button', { name: 'Annuler' }));
    expect(screen.queryByRole('alertdialog')).toBeNull();
  });

  /** The window on `Travail`, whose devices are this computer's, a https one paired from it, and one paired from that. */
  function onTravail(lang: 'fr' | 'en') {
    setLang(lang);
    const here = { ...TRAVAIL, active: true };
    Object.assign(connection, { server: here, state: 'open' });
    const labo = { ...TRAVAIL, id: 's2', name: 'Labo', ssh: 'labo-gpu', host: '10.4.0.12' };
    fakeBackend({
      servers_view: () => ({ servers: [here, labo], active: 's1', tokensInFile: false, thisDevice: 'D' }),
      server_forget: () => false,
      remote_devices: () => [
        { id: 'd1', name: 'DESKTOP-7QK2 · Windows', createdAt: 1 },
        { id: 'd2', name: 'DESKTOP-7QK2 · https', createdAt: 2, pairedBy: 'd1' },
        { id: 'd3', name: 'Pixel 8', createdAt: 3, pairedBy: 'd2' },
        { id: 'd4', name: 'Portable', createdAt: 4 },
      ],
    });
  }

  // ESC-892: leaving of itself, this computer's device goes alone; the devices paired from it stay, said before.
  for (const [lang, title, keeps, unreachable] of [
    [
      'fr',
      'Retirer Travail de ce poste ?',
      'Les appareils appairés depuis cet espace (DESKTOP-7QK2 · https, Pixel 8) restent appairés.',
      'révoque ce poste depuis un autre appareil, dans Réglages › Appareils.',
    ],
    [
      'en',
      'Remove Travail from this computer?',
      'The devices paired from this space (DESKTOP-7QK2 · https, Pixel 8) stay paired.',
      'revoke this computer from another device, in Settings › Devices.',
    ],
  ] as const) {
    it(`says, removing a space, that the devices paired from it stay paired (${lang})`, async () => {
      onTravail(lang);
      render(ServersPage);
      const rows = await screen.findAllByTestId('server-row');
      await userEvent.click(within(rows[0]).getByRole('button', { name: lang === 'fr' ? 'Retirer' : 'Remove' }));
      const ask = screen.getByRole('alertdialog', { name: title });
      expect(await within(ask).findByTestId('server-keeps')).toHaveTextContent(keeps);
      expect(ask).not.toHaveTextContent('escouade-server');
      await userEvent.click(within(ask).getByRole('button', { name: lang === 'fr' ? 'Annuler' : 'Cancel' }));
      // A space that does not answer: nothing said of its devices; removed, unreachable, never a command to type.
      await userEvent.click(within(rows[1]).getByRole('button', { name: lang === 'fr' ? 'Retirer' : 'Remove' }));
      const other = screen.getByRole('alertdialog');
      expect(within(other).queryByTestId('server-keeps')).toBeNull();
      app.toasts = [];
      await userEvent.click(within(other).getAllByRole('button', { name: lang === 'fr' ? 'Retirer' : 'Remove' })[0]);
      await vi.waitFor(() => expect(app.toasts.map((x) => x.text).join()).toContain(unreachable));
      expect(app.toasts.map((x) => x.text).join()).not.toContain('escouade-server');
    });
  }

  it('says where the tokens are kept when this computer has no keychain', async () => {
    view([TRAVAIL], true);
    render(ServersPage);
    await screen.findAllByTestId('server-row');
    expect(screen.getByText(/Pas de trousseau sur ce poste/)).toBeVisible();
  });

  it('in English', async () => {
    setLang('en');
    view([]);
    render(ServersPage);
    const empty = await screen.findByTestId('servers-empty');
    expect(empty).toHaveTextContent('No servers');
    expect(within(empty).getByRole('button', { name: 'Add a server' })).toBeVisible();
    expect(screen.getByRole('heading', { name: 'Servers' })).toBeVisible();
  });
});
