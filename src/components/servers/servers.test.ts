// The servers of this computer (ESC-537, EX-6, docs/SERVER-UX.md § 2, 3, 4) against a fake core: a server known by SSH
// before EX-6 says to add it again by its https address, with « Ajouter un serveur » (EX-6, ESC-876); the screens of
// the states in French and in English, each message that gave a command of `escouade-server` now giving the gesture of
// the app; and the machine said: title bar, status bar, band of a cut, composer paused, Réglages › Serveurs.

import { cleanup, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { connection, type ServerInfo } from '../../lib/connection.svelte';
import { setLang } from '../../lib/i18n';
import { adding, loadServers, nth, plateOf, servers } from '../../lib/servers.svelte';
import { app } from '../../lib/state.svelte';
import { fakeBackend, resetApp } from '../../test/ipc';
import ConnectionBand from '../ConnectionBand.svelte';
import ServerProblem from './ServerProblem.svelte';
import ServerScreen from './ServerScreen.svelte';
import TunnelItem from './TunnelItem.svelte';
import ServersPage from '../settings/ServersPage.svelte';

const TRAVAIL: ServerInfo = {
  id: 's1',
  name: 'Travail',
  address: 'https://escouade.acme.internal',
  host: 'escouade.acme.internal',
  https: { url: 'https://escouade.acme.internal' },
  device: 'DESKTOP-7QK2 · Windows',
  version: '2.3.2',
  machine: { host: 'escouade', user: 'escouade' },
  active: true,
};

/** A server known by SSH before EX-6: no https address, its address of before shown. */
const OLD: ServerInfo = {
  id: 's9',
  name: 'Ancien',
  address: 'acme-escouade',
  host: 'escouade.acme.internal',
  device: 'DESKTOP-7QK2 · Windows',
  active: true,
};

const ADD_AGAIN = {
  fr: 'Ce serveur était joint par SSH, qui n’est plus pris en charge. Rajoute-le par son adresse https.',
  en: 'This server was reached over SSH, which is no longer supported. Add it again by its https address.',
};

function resetConnection() {
  Object.assign(connection, {
    state: 'local',
    reason: '',
    secretsInFile: false,
    server: null,
    machine: null,
    latency: null,
    lostAt: null,
    tries: 0,
    retryAt: null,
    refusal: null,
    problem: null,
  });
}

describe('a server known by SSH before EX-6', () => {
  afterEach(() => {
    servers.view = null;
  });
  beforeEach(() => {
    resetApp();
    resetConnection();
    adding.open = false;
    adding.address = '';
  });
  afterEach(cleanup);

  for (const lang of ['fr', 'en'] as const) {
    it(`says to add it again by its https address, with « Ajouter un serveur » (${lang})`, async () => {
      setLang(lang);
      flushSync();
      fakeBackend({ server_note: () => null, server_leave: () => null });
      connection.server = OLD;
      connection.state = 'refused';
      connection.problem = { kind: 'addAgain' };
      render(ServerScreen);
      const shown = screen.getByRole('alertdialog');
      expect(screen.getByTestId('server-add-again')).toHaveTextContent(ADD_AGAIN[lang]);
      expect(shown).not.toHaveTextContent(/escouade-server|ssh -/);
      const open = screen.getByTestId('server-add-again-open');
      expect(open).toHaveTextContent(lang === 'fr' ? 'Ajouter un serveur' : 'Add a server');
      await userEvent.click(open);
      expect(app.modal).toEqual({ kind: 'settings', page: 'servers' });
      expect(adding).toEqual({ open: true, address: '' });
      // The way back to this computer, and « Retirer », are there too.
      expect(screen.getByRole('button', { name: lang === 'fr' ? 'Aller sur Ce poste' : 'Go to This computer' })).toBeVisible();
    });
  }

  // ESC-893: on an English system with the interface set to French here, the space a server that does not answer, its
  // state never comes: the window takes this computer's language from the servers' view, as soon as it opens.
  it('speaks the language chosen on this computer while the server gives no state, then lets the server’s win', async () => {
    setLang('en');
    app.ready = false;
    flushSync();
    fakeBackend({
      server_note: () => null,
      server_leave: () => null,
      servers_view: () => ({
        servers: [{ ...OLD, problem: { kind: 'addAgain' } }],
        active: OLD.id,
        tokensInFile: false,
        thisDevice: 'D',
        lang: { ui: 'fr', system: 'en', claude: 'fr' },
      }),
    });
    connection.server = OLD;
    connection.state = 'refused';
    connection.problem = { kind: 'addAgain' };
    await loadServers();
    render(ServerScreen);
    expect(screen.getByTestId('server-add-again')).toHaveTextContent(ADD_AGAIN.fr);
    expect(screen.getByTestId('server-add-again-open')).toHaveTextContent('Ajouter un serveur');
    // The core the window speaks to gave its state: its language stays, the servers read again or not.
    setLang('en');
    app.ready = true;
    await loadServers();
    flushSync();
    expect(screen.getByTestId('server-add-again')).toHaveTextContent(ADD_AGAIN.en);
  });

  it('is « À rajouter » in Réglages › Serveurs, its address of before shown, « Ajouter un serveur » at a click', async () => {
    setLang('fr');
    flushSync();
    fakeBackend({
      servers_view: () => ({
        servers: [{ ...OLD, active: false, problem: { kind: 'addAgain' } }],
        active: null,
        tokensInFile: false,
        thisDevice: 'D',
      }),
    });
    render(ServersPage);
    const [row] = await screen.findAllByTestId('server-row');
    expect(row).toHaveTextContent('Ancien');
    expect(row).toHaveTextContent('acme-escouade');
    expect(row).toHaveTextContent('À rajouter');
    expect(row).toHaveTextContent(ADD_AGAIN.fr);
    expect(within(row).queryByRole('button', { name: 'Ouvrir' })).toBeNull();
    await userEvent.click(within(row).getByRole('button', { name: 'Ajouter un serveur' }));
    expect(adding.open).toBe(true);
  });
});

describe('the states of a server, said', () => {
  beforeEach(() => {
    setLang('fr');
    resetApp();
    resetConnection();
    fakeBackend();
  });
  afterEach(cleanup);

  it('says a revoked token: when and from which device, what goes on, and the gesture of the app for a new code', () => {
    render(ServerProblem, {
      props: {
        problem: { kind: 'revoked', revoked: { device: 'Poste', at: Date.UTC(2026, 10, 16, 17, 4), by: 'MacBook-Air' } },
        host: 'https://escouade.acme.internal',
        name: 'Travail',
      },
    });
    const shown = screen.getByRole('alertdialog');
    expect(shown).toHaveTextContent('Ce poste n’est plus appairé à Travail');
    expect(shown).toHaveTextContent('depuis MacBook-Air');
    expect(shown).toHaveTextContent('Les agents de Travail continuent sur le serveur');
    expect(shown).toHaveTextContent(
      'Il faut un nouveau code. Crée-le dans un espace déjà appairé à ce serveur : Réglages › Appareils › « Créer un code ».',
    );
    expect(shown).not.toHaveTextContent('escouade-server');
  });

  it('says the states in English too: a revoked token with the gesture of the app, no Escouade, the policy', () => {
    setLang('en');
    flushSync();
    render(ServerProblem, { props: { problem: { kind: 'revoked' }, host: 'https://escouade.acme.internal', name: 'Travail' } });
    expect(screen.getByRole('alertdialog')).toHaveTextContent(
      'You need a new code. Create it in a space already paired with this server: Settings › Devices › “Create a code”.',
    );
    expect(screen.getByRole('alertdialog')).not.toHaveTextContent('escouade-server');
    cleanup();
    render(ServerProblem, { props: { problem: { kind: 'noEscouade', output: '404' }, host: 'https://escouade.acme.internal' } });
    expect(screen.getByRole('alertdialog')).toHaveTextContent('Nothing changed on this computer or on the server.');
    cleanup();
    render(ServerProblem, { props: { problem: { kind: 'policy', message: 'refused here' }, host: 'https://x.example' } });
    expect(screen.getByRole('alertdialog')).toHaveTextContent('refused here');
  });

  it('says no Escouade at the address and another version', () => {
    render(ServerProblem, { props: { problem: { kind: 'noEscouade', output: '404' }, host: 'https://escouade.acme.internal' } });
    expect(screen.getByRole('alertdialog')).toHaveTextContent('Pas d’Escouade à cette adresse');
    expect(screen.getByRole('alertdialog')).toHaveTextContent('Vérifie qu’il est installé et lancé');
    cleanup();
    render(ServerProblem, {
      props: { problem: { kind: 'version', server: '2.3.0', client: '2.3.2', update: 'server' }, host: 'h', name: 'Travail' },
    });
    expect(screen.getByRole('alertdialog')).toHaveTextContent('Ce poste a Escouade 2.3.2, le serveur 2.3.0');
    expect(screen.getByRole('alertdialog')).toHaveTextContent('Mets le serveur à jour en 2.3.2');
  });

  it('shows the whole space on a revoked token, with the way back to this computer', async () => {
    connection.server = TRAVAIL;
    connection.state = 'refused';
    connection.refusal = { code: 'token', error: '', revoked: { device: 'Poste', at: 1_700_000_000_000 } };
    render(ServerScreen);
    expect(screen.getByRole('alertdialog')).toHaveTextContent('Ce poste n’est plus appairé à Travail');
    expect(screen.getByRole('alertdialog')).toHaveTextContent('depuis le serveur');
    expect(screen.getByRole('button', { name: 'Appairer de nouveau' })).toBeVisible();
    expect(screen.getByRole('button', { name: 'Aller sur Ce poste' })).toBeVisible();
    expect(screen.getByRole('button', { name: 'Retirer Travail de ce poste' })).toBeVisible();
  });

  it('pairs again through « Ajouter un serveur » on its https address', async () => {
    fakeBackend({ server_leave: () => null, server_note: () => null });
    adding.open = false;
    connection.server = TRAVAIL;
    connection.state = 'refused';
    connection.refusal = { code: 'token', error: '' };
    render(ServerScreen);
    await userEvent.click(screen.getByRole('button', { name: 'Appairer de nouveau' }));
    await vi.waitFor(() => expect(adding).toEqual({ open: true, address: 'https://escouade.acme.internal' }));
    expect(app.modal).toEqual({ kind: 'settings', page: 'servers' });
  });

  it('says another version with the side to update', () => {
    connection.server = TRAVAIL;
    connection.state = 'refused';
    connection.refusal = { code: 'version', error: '', serverVersion: '2.3.0', update: 'server', clientVersion: '2.3.2' };
    render(ServerScreen);
    expect(screen.getByRole('alertdialog')).toHaveTextContent('Travail a une autre version d’Escouade');
    expect(screen.getByRole('alertdialog')).toHaveTextContent('Mets le serveur à jour en 2.3.2');
  });
});

describe('the machine said, and a cut', () => {
  beforeEach(() => {
    setLang('fr');
    resetApp();
    resetConnection();
    fakeBackend();
  });
  afterEach(cleanup);

  it('says the tunnel and its latency in the status bar, and the next try in amber while cut', async () => {
    connection.server = TRAVAIL;
    connection.state = 'open';
    connection.latency = 38;
    render(TunnelItem);
    expect(screen.getByTestId('status-tunnel')).toHaveTextContent('Travail · https://escouade.acme.internal · 38 ms');
    connection.state = 'lost';
    connection.retryAt = Date.now() + 4000;
    flushSync();
    expect(screen.getByTestId('status-tunnel')).toHaveTextContent(/Travail · reconnexion dans [34] s/);
    expect(screen.getByTestId('status-tunnel')).toHaveClass('cut');
  });

  it('says nothing of a tunnel on this computer', () => {
    render(TunnelItem);
    expect(screen.queryByTestId('status-tunnel')).toBeNull();
  });

  it('names the space in the band of a cut, when, the next try, that the agents go on; then « Reconnecté »', async () => {
    connection.server = TRAVAIL;
    connection.state = 'lost';
    connection.lostAt = new Date(2026, 10, 18, 14, 32).getTime();
    connection.tries = 6;
    connection.retryAt = Date.now() + 4000;
    render(ConnectionBand);
    const band = screen.getByRole('alert');
    expect(band).toHaveTextContent('Connexion à Travail perdue à 14:32');
    expect(band).toHaveTextContent(/Nouvel essai dans [34] s \(6ᵉ\)/);
    expect(band).toHaveTextContent('Les agents continuent sur le serveur. Affichage figé à 14:32.');
    expect(within(band).getByRole('button', { name: 'Aller sur Ce poste' })).toBeVisible();
    connection.state = 'open';
    flushSync();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(app.toasts.map((t) => t.text)).toContain('Reconnecté à Travail');
  });

  it('writes the ordinal of a try and the letter of a space', () => {
    expect(nth(6)).toBe('6ᵉ');
    expect(nth(1)).toBe('1ʳᵉ');
    setLang('en');
    expect(nth(2)).toBe('2nd');
    expect(nth(11)).toBe('11th');
    expect(plateOf(' travail')).toBe('T');
    expect(plateOf('')).toBe('?');
  });
});

describe('Réglages › Serveurs', () => {
  afterEach(cleanup);

  it('lists the servers known with their state and their gesture, and removes one after asking', async () => {
    adding.open = false;
    servers.view = null;
    setLang('fr');
    resetApp();
    resetConnection();
    const list = [
      { ...TRAVAIL, active: false, lastSeen: 1_700_000_000_000 },
      {
        ...TRAVAIL,
        id: 's2',
        name: 'Bastion',
        address: 'bastion-test',
        host: 'bastion.example',
        https: undefined,
        active: false,
        problem: { kind: 'addAgain' },
      },
      {
        ...TRAVAIL,
        id: 's3',
        name: 'Ancien VPS',
        address: 'https://old.example',
        https: { url: 'https://old.example' },
        host: 'old.example',
        active: false,
        problem: { kind: 'revoked', revoked: { device: 'P', at: 1_700_000_000_000, by: 'MacBook-Air' } },
      },
    ];
    const backend = fakeBackend({
      servers_view: () => ({ servers: list, active: null, tokensInFile: false, thisDevice: 'D' }),
      server_forget: () => true,
    });
    render(ServersPage);
    const rows = await screen.findAllByTestId('server-row');
    expect(rows).toHaveLength(3);
    expect(rows[0]).toHaveTextContent('Travail');
    expect(rows[0]).toHaveTextContent('Pas connecté');
    expect(within(rows[0]).getByRole('button', { name: 'Ouvrir' })).toBeVisible();
    expect(rows[1]).toHaveTextContent('À rajouter');
    expect(within(rows[1]).getByRole('button', { name: 'Ajouter un serveur' })).toBeVisible();
    expect(rows[2]).toHaveTextContent('Accès révoqué');
    expect(rows[2]).toHaveTextContent('depuis MacBook-Air');
    expect(screen.getByText(/dans le trousseau de ce poste/)).toBeVisible();
    // Remove: asked, then the server revokes this computer.
    await userEvent.click(within(rows[0]).getByRole('button', { name: 'Retirer' }));
    const ask = screen.getByRole('alertdialog', { name: 'Retirer Travail de ce poste ?' });
    await userEvent.click(within(ask).getByRole('button', { name: 'Retirer' }));
    expect(backend.called('server_forget')[0].args).toEqual({ id: 's1' });
    await vi.waitFor(() => expect(app.toasts.map((t) => t.text)).toContain('Travail retiré de ce poste'));
    expect(servers.view).not.toBeNull();
    // « Appairer de nouveau »: « Ajouter un serveur » on its https address.
    await userEvent.click(within(rows[2]).getByRole('button', { name: 'Appairer de nouveau' }));
    expect(adding).toEqual({ open: true, address: 'https://old.example' });
    expect(app.modal).toEqual({ kind: 'settings', page: 'servers' });
    adding.open = false;
  });
});

describe('the spaces in the title bar (direction A, ESC-732)', () => {
  afterEach(cleanup);

  it('goes to the other space from the switcher of the machine; nothing of the spaces in the rail', async () => {
    setLang('fr');
    resetApp();
    resetConnection();
    servers.view = { servers: [{ ...TRAVAIL, active: false }], active: null, tokensInFile: false, thisDevice: 'D' };
    const backend = fakeBackend({
      server_open: () => ({ outcome: 'problem', problem: { kind: 'revoked' } }),
      servers_view: () => servers.view,
    });
    const TitleMachine = (await import('./TitleMachine.svelte')).default;
    render(TitleMachine);
    const machine = screen.getByTestId('title-machine');
    expect(machine).toHaveTextContent('Ce poste');
    await userEvent.click(machine);
    const lanes = within(screen.getByRole('listbox', { name: 'Espaces' }));
    await userEvent.click(lanes.getByRole('option', { name: /^Travail,/ }));
    expect(backend.called('server_open')[0].args).toEqual({ id: 's1' });
    // Refused (here revoked): Réglages › Serveurs says why.
    await vi.waitFor(() => expect(app.modal).toEqual({ kind: 'settings', page: 'servers' }));
    cleanup();
    // On the server, this computer is a lane of the switcher.
    connection.server = TRAVAIL;
    render(TitleMachine);
    await userEvent.click(screen.getByTestId('title-machine'));
    expect(screen.getByRole('option', { name: /^Ce poste,/ })).toBeVisible();
    cleanup();
    // The rail holds the projects of the open space alone: no head of a space, no pile.
    const ProjectRail = (await import('../ProjectRail.svelte')).default;
    render(ProjectRail);
    expect(screen.queryByTestId('rail-space')).toBeNull();
    expect(screen.queryByTestId('rail-piles')).toBeNull();
    expect(screen.queryByRole('navigation', { name: 'Espaces' })).toBeNull();
  });
});
