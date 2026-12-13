// Réglages de l'espace › Réseau privé and Réglages du projet › Réseau privé (RP-5): the connectors with their state,
// version and ceiling, « Ajouter un connecteur » and its code (on screen only), « Retirer » confirmed, the journal
// filtered with the reasons of the refusals, the limit said; a project's hosts ticked in the ceiling, a name typed under
// a pattern, the list the .escouade.yml proposes accepted by its fingerprint, the one a team imposes read-only; the
// policy that denies it; and the line of the box « À toi » of a connector cut.

import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { connection } from '../../lib/connection.svelte';
import { setLang } from '../../lib/i18n';
import { gesturesOf, type InboxItem } from '../../lib/inbox/views';
import { typeOfView } from '../../lib/inbox/filter';
import type { NetworkStatus, ProjectNetwork } from '../../lib/private-network';
import { app } from '../../lib/state.svelte';
import { fakeBackend, project, resetApp } from '../../test/ipc';
import { viewTitle } from '../inbox/view-title';
import NetworkPage from './NetworkPage.svelte';
import ProjectNetworkPage from './ProjectNetworkPage.svelte';

const NOW = Date.now();
const acme = {
  id: 'c1',
  name: 'Acme',
  pairedAt: NOW - 3_600_000,
  state: 'connected' as const,
  since: NOW - 60_000,
  lastSeen: NOW - 60_000,
  version: '2.1.0',
  versionState: 'outdated' as const,
  advice: 'escouade-connector update --to 2.3.0',
  ceiling: ['gitlab.acme.internal:22', '*.npm.acme.internal:443', '10.20.0.0/16'],
};
const base = (over: Partial<NetworkStatus> = {}): NetworkStatus => ({
  served: true,
  entry: 'wss://escouade.exemple.fr:8443/connector',
  gate: true,
  connectors: [acme],
  pending: [],
  removed: [],
  ...over,
});

let status: NetworkStatus;
let view: ProjectNetwork;
let backend: ReturnType<typeof fakeBackend>;

function serve() {
  backend = fakeBackend({
    private_network_status: () => status,
    private_network_journal: () => [
      {
        at: NOW - 5000,
        host: 'gitlab.acme.internal',
        port: 22,
        agent: 'git',
        project: 'p1',
        by: 'socks',
        route: 'connector',
        connector: 'c1',
        allowed: true,
        up: 2048,
        down: 4096,
        ms: 30,
      },
      {
        at: NOW - 1000,
        host: 'wiki.acme.internal',
        port: 443,
        agent: 'a1',
        project: 'p1',
        by: 'http',
        route: 'refused',
        allowed: false,
        refusal: 'not-in-list',
        reason: 'wiki.acme.internal:443 n’est pas dans la liste du projet Démo',
        up: 0,
        down: 0,
        ms: 0,
      },
    ],
    private_network_pair: (a) => ({ code: 'ABCD-EFGH', expiresAt: Date.now() + 600_000, entry: status.entry, asked: a.name }),
    private_network_remove: () => {
      status = { ...status, connectors: [], removed: [{ id: 'c1', name: 'Acme', at: Date.now(), by: 'Poste', keyHash: 'x' }] };
      return true;
    },
    private_network_project: () => view,
    private_network_set_project: (a) => {
      view = { ...view, hosts: a.hosts };
      return { hosts: a.hosts };
    },
    private_network_accept: (a) => {
      if (a.hash !== view.proposal?.hash) throw new Error('La liste proposée a changé depuis : relis-la.');
      view = {
        ...view,
        hosts: [{ host: 'gitlab.acme.internal', port: 22, connector: 'c1' }],
        proposal: { ...view.proposal!, accepted: true },
      };
      return view;
    },
  });
}

beforeEach(() => {
  setLang('fr');
  resetApp({ projects: [project({ id: 'p1', name: 'Démo' })], agents: [] });
  connection.server = { id: 's1', name: 'Travail', ssh: 'travail', host: 'vps', remotePort: 1, device: 'Poste', active: true };
  status = base();
  view = { hosts: [] };
  serve();
});

afterEach(() => {
  cleanup();
  connection.server = null;
});

describe('Réglages de l’espace › Réseau privé', () => {
  it('shows each connector with its state, version and ceiling, and says the limit plainly', async () => {
    render(NetworkPage);
    const row = await screen.findByTestId('connector-row');
    expect(within(row).getByText('Acme')).toBeInTheDocument();
    expect(within(row).getByTestId('connector-state')).toHaveTextContent('Connecté depuis');
    expect(within(row).getByTestId('connector-version')).toHaveTextContent('version 2.1.0');
    expect(within(row).getByTestId('connector-version-note')).toHaveTextContent('à mettre à jour');
    expect(within(row).getByText('escouade-connector update --to 2.3.0')).toBeInTheDocument();
    const ceiling = within(row).getByTestId('connector-ceiling');
    expect(ceiling).toHaveTextContent('gitlab.acme.internal:22');
    expect(ceiling).toHaveTextContent('*.npm.acme.internal:443');
    expect(ceiling).toHaveTextContent('10.20.0.0/16');
    const limit = screen.getByTestId('network-limit');
    expect(limit).toHaveTextContent('Ce que la liste ne garantit pas');
    expect(limit).toHaveTextContent('Le connecteur ne bloque pas Internet');
    expect(screen.getByTestId('network-entry')).toHaveTextContent('wss://escouade.exemple.fr:8443/connector');
  });

  it('shows the Compose’s extra_hosts of the gate read only, and whether the names on the loopback are on (EX-5)', async () => {
    status = base({
      loopback: false,
      extraHosts: ['gitlab.acme.internal:127.77.237.168', 'nexus.acme.internal:127.77.58.106'],
    });
    render(NetworkPage);
    const hosts = await screen.findByTestId('gate-hosts');
    expect(hosts.textContent).toBe("extra_hosts:\n  - 'gitlab.acme.internal:127.77.237.168'\n  - 'nexus.acme.internal:127.77.58.106'");
    expect(hosts.tagName).toBe('PRE');
    expect(screen.getByTestId('gate-loopback')).toHaveTextContent('ESCOUADE_SERVER_GATE_LOOPBACK=1');
    expect(screen.getByTestId('gate-loopback')).toHaveTextContent('Éteints');
    // Nothing to edit there: no field, no command sent.
    expect(within(hosts.parentElement!).queryByRole('textbox')).toBeNull();
    cleanup();
    status = base({ loopback: true, extraHosts: [] });
    render(NetworkPage);
    expect(await screen.findByTestId('gate-hosts-none')).toHaveTextContent('Aucun hôte par nom');
    expect(screen.getByTestId('gate-loopback')).toHaveTextContent('Allumés');
    cleanup();
    status = base({ gate: false, extraHosts: [] });
    render(NetworkPage);
    await screen.findByTestId('connector-row');
    expect(screen.queryByTestId('gate-loopback')).toBeNull();
    // A server of before, whose status carries neither: the block is left out.
    cleanup();
    status = base();
    render(NetworkPage);
    await screen.findByTestId('connector-row');
    expect(screen.queryByTestId('gate-loopback')).toBeNull();
  });

  it('says a connector cut since when, and one too old', async () => {
    status = base({ connectors: [{ ...acme, state: 'down', since: NOW - 900_000, versionState: 'tooOld' }] });
    render(NetworkPage);
    const row = await screen.findByTestId('connector-row');
    expect(row).toHaveAttribute('data-state', 'down');
    expect(within(row).getByTestId('connector-state')).toHaveTextContent('Déconnecté depuis');
    expect(within(row).getByTestId('connector-version-note')).toHaveTextContent('trop ancien');
  });

  it('makes a code for a name, with the command to copy and its countdown, never kept', async () => {
    const user = userEvent.setup();
    render(NetworkPage);
    await screen.findByTestId('connector-row');
    await user.type(screen.getByLabelText('Nom du connecteur'), 'Client');
    await user.click(screen.getByRole('button', { name: /Créer le code/ }));
    expect(await screen.findByTestId('network-code-text')).toHaveTextContent('ABCD-EFGH');
    expect(screen.getByTestId('network-command')).toHaveTextContent(
      'escouade-connector pair wss://escouade.exemple.fr:8443/connector ABCD-EFGH',
    );
    expect(screen.getByTestId('network-code-left')).toHaveTextContent(/valable encore (10:00|9:5\d)/);
    expect(backend.called('private_network_pair')[0].args).toEqual({ name: 'Client' });
    // Nothing of it in the browser's storage.
    expect(JSON.stringify(localStorage)).not.toContain('ABCD-EFGH');
  });

  it('removes a connector once confirmed', async () => {
    const user = userEvent.setup();
    render(NetworkPage);
    const row = await screen.findByTestId('connector-row');
    await user.click(within(row).getByRole('button', { name: 'Retirer' }));
    const dialog = screen.getByRole('alertdialog', { name: 'Retirer le connecteur « Acme » ?' });
    expect(backend.called('private_network_remove')).toHaveLength(0);
    await user.click(within(dialog).getByRole('button', { name: 'Retirer' }));
    await waitFor(() => expect(backend.called('private_network_remove')[0].args).toEqual({ id: 'c1' }));
    await waitFor(() => expect(screen.queryByTestId('connector-row')).not.toBeInTheDocument());
    expect(screen.getByText(/Retirés \(1\)/)).toBeInTheDocument();
  });

  it('lists the journal, the refusals with their reason, filtered', async () => {
    const user = userEvent.setup();
    render(NetworkPage);
    const journal = await screen.findByTestId('network-journal');
    expect(within(journal).getAllByTestId('journal-row')).toHaveLength(2);
    expect(within(journal).getByTestId('journal-reason')).toHaveTextContent('n’est pas dans la liste du projet Démo');
    expect(journal).toHaveTextContent('git d’Escouade');
    await user.click(screen.getByRole('button', { name: 'Refusées' }));
    expect(within(screen.getByTestId('network-journal')).getAllByTestId('journal-row')).toHaveLength(1);
    await user.click(screen.getByRole('button', { name: 'Toutes' }));
    await user.type(screen.getByLabelText('Hôte, projet ou agent'), 'gitlab');
    const rows = within(screen.getByTestId('network-journal')).getAllByTestId('journal-row');
    expect(rows).toHaveLength(1);
    expect(rows[0]).toHaveTextContent('par Acme');
  });

  it('says why, and nothing else, when a policy denies the private network', async () => {
    status = base({ denied: 'Le réseau privé est interdit par la stratégie de ce poste (servers.privateNetwork).' });
    render(NetworkPage);
    expect(await screen.findByTestId('network-denied')).toHaveTextContent('servers.privateNetwork');
    expect(screen.queryByText('Ajouter un connecteur')).not.toBeInTheDocument();
  });

  it('says how to serve one when the server serves none', async () => {
    status = base({ served: false, entry: undefined, connectors: [] });
    render(NetworkPage);
    expect(await screen.findByTestId('network-not-served')).toHaveTextContent('--connector-listen');
  });
});

describe('Réglages du projet › Réseau privé', () => {
  const p = () => app.projects[0];

  it('ticks a host of the ceiling and types a name under a pattern, saved at once', async () => {
    const user = userEvent.setup();
    render(ProjectNetworkPage, { project: p() });
    const hosts = await screen.findByTestId('network-hosts');
    expect(screen.getByTestId('network-count')).toHaveTextContent('Aucun hôte');
    await user.click(within(hosts).getByRole('checkbox'));
    await waitFor(() =>
      expect(backend.called('private_network_set_project')[0].args).toEqual({
        project: 'p1',
        hosts: [{ host: 'gitlab.acme.internal', port: 22, connector: 'c1' }],
      }),
    );
    // A name that is not under the pattern: said, nothing sent.
    const field = screen.getByPlaceholderText('registry.npm.acme.internal');
    await user.type(field, 'evil.example.com');
    await user.click(screen.getByRole('button', { name: 'Ajouter' }));
    expect(screen.getByText(/n’est pas un nom sous npm.acme.internal/)).toBeInTheDocument();
    expect(backend.called('private_network_set_project')).toHaveLength(1);
    await user.clear(field);
    await user.type(field, 'Registry.npm.acme.internal');
    await user.click(screen.getByRole('button', { name: 'Ajouter' }));
    await waitFor(() => expect(backend.called('private_network_set_project')).toHaveLength(2));
    expect(backend.called('private_network_set_project')[1].args.hosts).toContainEqual({
      host: 'registry.npm.acme.internal',
      port: 443,
      connector: 'c1',
    });
    expect(screen.getByTestId('network-limit')).toHaveTextContent('Ce que la liste ne garantit pas');
  });

  it('accepts the list the .escouade.yml proposes by its fingerprint', async () => {
    const user = userEvent.setup();
    view = {
      hosts: [],
      proposal: {
        by: 'repository',
        hash: 'f1ngerprint00',
        accepted: false,
        hosts: [
          { host: 'gitlab.acme.internal', port: 22, connector: 'c1' },
          { host: 'wiki.acme.internal', port: 443 },
        ],
      },
    };
    render(ProjectNetworkPage, { project: p() });
    const box = await screen.findByTestId('network-proposal');
    expect(box).toHaveTextContent('Proposée par .escouade.yml');
    expect(box).toHaveTextContent('par Acme');
    expect(box).toHaveTextContent('hors plafond');
    await user.click(within(box).getByRole('button', { name: 'Accepter cette liste' }));
    await waitFor(() => expect(backend.called('private_network_accept')[0].args).toEqual({ project: 'p1', hash: 'f1ngerprint00' }));
    expect(await screen.findByTestId('network-proposal-accepted')).toHaveTextContent('f1ngerpr');
  });

  it('shows the list a team imposes, read-only', async () => {
    view = {
      hosts: [{ host: 'gitlab.acme.internal', port: 22, connector: 'c1' }],
      fixedBy: 'Plateforme',
      fixed: [{ host: 'gitlab.acme.internal', port: 22, connector: 'c1' }],
    };
    render(ProjectNetworkPage, { project: p() });
    expect(await screen.findByTestId('network-fixed')).toHaveTextContent('Imposée par l’équipe Plateforme');
    const box = screen.getByTestId('network-hosts');
    expect(within(box).getByRole('checkbox')).toBeDisabled();
    expect(within(box).getByRole('checkbox')).toBeChecked();
    expect(screen.queryByRole('button', { name: 'Ajouter' })).not.toBeInTheDocument();
  });

  it('says nothing of a private network off a server', async () => {
    connection.server = null;
    render(ProjectNetworkPage, { project: p() });
    expect(screen.getByText(/se règle sur un serveur/)).toBeInTheDocument();
    expect(backend.called('private_network_project')).toHaveLength(0);
  });
});

describe('the box « À toi »: a connector cut', () => {
  const item = (): InboxItem =>
    ({
      key: 'connector:c1:1000',
      source: 'connector',
      group: 'today',
      projectId: 'p1',
      projectName: 'Démo',
      private: false,
      title: 'Acme',
      since: new Date(2026, 10, 28, 14, 32).getTime(),
      connector: { id: 'c1', name: 'Acme', since: new Date(2026, 10, 28, 14, 32).getTime(), projects: ['p1'] },
    }) as InboxItem;

  it('names the network and since when, and leads to Réglages de l’espace › Réseau privé', () => {
    expect(viewTitle(item())).toBe('Le réseau privé de Acme est coupé depuis 14:32');
    expect(gesturesOf(item())).toEqual([{ id: 'openNetwork', label: 'inboxViews.act.openNetwork', primary: true, inBox: false }]);
    expect(typeOfView(item())).toBe('task');
  });
});
