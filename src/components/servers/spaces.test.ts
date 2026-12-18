// The spaces (ESC-539, placed by ESC-732 in the title bar: direction A, docs/SERVER-UX.md § 5, 6 and 11): the machine
// of the title bar and its switcher (opened, walked with the arrows, Entrée, Ctrl+Entrée, Échap), « Partout » and its filter, the machine on each request and on the gesture that answers it, a request
// answered on its own space's connection, a space that is cut greyed with no gesture, `servers.aggregateView` to false
// leaving the numbers alone, the shortcuts, the named notifications, Réglages de l'espace › Appareils.

import { cleanup, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { flushSync } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { connection, connectionOf, type Connection, type ServerInfo } from '../../lib/connection.svelte';
import { setLang } from '../../lib/i18n';
import { locks, NO_LOCKS } from '../../lib/locks.svelte';
import { adding, servers } from '../../lib/servers.svelte';
import { spaceKey } from '../../lib/shortcuts';
import {
  contentless,
  countsOnly,
  notification,
  setSpaceLink,
  spaceList,
  spaceShortcut,
  spacesShown,
  spacesState,
  switcher,
  workSpace,
  type Glance,
} from '../../lib/spaces.svelte';
import { app } from '../../lib/state.svelte';
import { fakeBackend, resetApp } from '../../test/ipc';
import type { Locks } from '../../lib/types';
import DevicesPage from '../settings/DevicesPage.svelte';
import ServersPage from '../settings/ServersPage.svelte';
import Everywhere from './Everywhere.svelte';
import TitleBar from '../TitleBar.svelte';
import TitleMachine from './TitleMachine.svelte';

const server = (id: string, name: string, host: string, address: string): ServerInfo => ({
  id,
  name,
  address,
  host,
  device: 'DESKTOP-7QK2 · Windows',
  version: '2.3.2',
  active: false,
});
const TRAVAIL = server('s1', 'Travail', 'escouade.acme.internal', 'https://escouade.acme.internal');
const PERSO = server('s2', 'Perso', 'vps.example.net', 'https://vps.example.net');
const LABO = server('s3', 'Labo', 'labo.acme.internal', 'labo-gpu');

function view(list: ServerInfo[]) {
  servers.view = { servers: list, active: null, tokensInFile: false, thisDevice: 'DESKTOP-7QK2 · Windows' };
}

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

const glance = (over: Partial<Glance> = {}): Glance => ({
  machine: { host: 'escouade', user: 'escouade' },
  version: '2.3.2',
  waiting: 2,
  running: 1,
  countsOnly: false,
  contentless: false,
  colors: ['#5fb37c', '#a78bfa'],
  projects: [
    { id: 'pf', name: 'facturation', color: '#5fb37c' },
    { id: 'pk', name: 'infra-k8s', color: '#22b8c8' },
  ],
  agents: [
    {
      id: 'a1',
      projectId: 'pf',
      name: 'relances-impayes',
      status: 'waiting',
      activity: null,
      lastActivity: 1,
      request: {
        id: 'r1',
        kind: 'permission',
        tool: 'Bash',
        arg: 'psql $DATABASE_URL -f migrations/0042_relances.sql',
        description: null,
        reason: null,
        questions: [],
        cut: false,
        defaultNo: false,
      },
    },
    {
      id: 'a2',
      projectId: 'pk',
      name: 'quotas-pods',
      status: 'waiting',
      activity: null,
      lastActivity: 2,
      request: {
        id: 'r2',
        kind: 'question',
        tool: 'AskUserQuestion',
        arg: '',
        description: null,
        reason: null,
        questions: [{ question: 'Limiter la mémoire des workers à 512 Mo ou 1 Go ?', options: ['512 Mo', '1 Go'] }],
        cut: false,
        defaultNo: false,
      },
    },
    {
      id: 'a3',
      projectId: 'pf',
      name: 'export-sepa',
      status: 'running',
      activity: 'Lance npx vitest run src/sepa',
      lastActivity: 3,
      request: null,
    },
  ],
  asks: [],
  ...over,
});

/** A connection to a space as the window holds it, open (or cut). */
function conn(state: Connection['state'] = 'open'): Connection {
  const c = connectionOf();
  c.state = state;
  c.latency = 38;
  return c;
}

function lock(pairs: Record<string, unknown>): Locks {
  const out: Locks = { locks: {}, rows: {}, warnings: [] };
  for (const [key, value] of Object.entries(pairs))
    out.locks[key] = { key, value, by: { kind: 'device' }, bounds: [], layers: [] } as unknown as Locks['locks'][string];
  return out;
}

let backend: ReturnType<typeof fakeBackend>;

beforeEach(() => {
  setLang('fr');
  resetApp();
  resetConnection();
  locks.current = NO_LOCKS;
  spacesState.watched = {};
  spacesState.filter = 'all';
  backend = fakeBackend({ remote_devices: () => [] });
});
afterEach(() => {
  cleanup();
  servers.view = null;
});

describe('the spaces', () => {
  it('are this computer first, then the servers; shown from two on', () => {
    view([]);
    expect(spacesShown()).toBe(false);
    view([TRAVAIL, PERSO]);
    expect(spaceList().map((s) => [s.name, s.index, s.current])).toEqual([
      ['Ce poste', 1, true],
      ['Travail', 2, false],
      ['Perso', 3, false],
    ]);
    expect(spacesShown()).toBe(true);
  });

  it('take Alt+1…9 (⌃ on macOS) and Ctrl+² by the key’s place', () => {
    const key = (o: Partial<KeyboardEvent>) => new KeyboardEvent('keydown', o as KeyboardEventInit);
    expect(spaceKey(key({ code: 'Digit2', key: 'é', altKey: true }), false)).toBe(2);
    expect(spaceKey(key({ code: 'Digit2', key: '2', ctrlKey: true }), true)).toBe(2);
    // Ctrl+digit stays the projects' on Windows; Alt+digit types a character on macOS; AltGr is never a shortcut.
    expect(spaceKey(key({ code: 'Digit2', ctrlKey: true }), false)).toBeNull();
    expect(spaceKey(key({ code: 'Digit2', altKey: true }), true)).toBeNull();
    expect(spaceKey(key({ code: 'Digit2', altKey: true, ctrlKey: true }), false)).toBeNull();
    expect(spaceKey(key({ code: 'Numpad2', altKey: true }), false)).toBeNull();
    expect(spaceKey(key({ code: 'Backquote', key: '²', ctrlKey: true }), false)).toBe('switcher');
  });

  it('say which server is a work one, and what the policies leave of it', () => {
    view([TRAVAIL, PERSO]);
    const [here, travail, perso] = spaceList();
    // Without `servers.allowed`, every server is a work one; never this computer.
    expect([here, travail, perso].map((s) => workSpace(s))).toEqual([false, true, true]);
    const l = lock({ 'servers.allowed': ['*.acme.internal'], 'servers.aggregateView': false, 'servers.contentlessNotifications': true });
    expect([here, travail, perso].map((s) => workSpace(s, l))).toEqual([false, true, false]);
    expect(countsOnly(travail, null, l)).toBe(true);
    expect(countsOnly(perso, null, l)).toBe(false);
    expect(contentless(travail, null, l)).toBe(true);
    expect(contentless(perso, null, l)).toBe(false);
    // The server's own policy holds for it, whatever this computer's.
    expect(countsOnly(perso, glance({ countsOnly: true }), NO_LOCKS)).toBe(true);
  });

  it('name their notifications, without content when the policy says so', () => {
    const g = glance();
    expect(notification({ name: 'Travail' }, g, g.agents[0], false)).toEqual({
      title: 'Travail · facturation · relances-impayes',
      body: 'Autorisation · Bash : psql $DATABASE_URL -f migrations/0042_relances.sql',
    });
    expect(notification({ name: 'Travail' }, g, g.agents[1], false).body).toBe(
      'Question : Limiter la mémoire des workers à 512 Mo ou 1 Go ?',
    );
    expect(notification({ name: 'Travail' }, g, g.agents[0], true)).toEqual({
      title: 'Travail',
      body: 'Un agent attend ta réponse (le détail ne s’affiche que dans Escouade)',
    });
  });
});

describe('the machine of the title bar and its switcher (direction A, ESC-732)', () => {
  beforeEach(() => {
    Object.defineProperty(window, 'innerWidth', { value: 1440, configurable: true });
    switcher.open = false;
  });
  afterEach(() => {
    Object.defineProperty(window, 'innerWidth', { value: 1024, configurable: true });
    switcher.open = false;
  });

  /** Two servers: Travail open with two requests, Perso cut; the window on this computer. */
  function setup() {
    view([TRAVAIL, PERSO]);
    setSpaceLink('s1', null, conn());
    spacesState.watched.s1.glance = glance();
    setSpaceLink('s2', null, conn('lost'));
  }

  it('is a button that says the space and what waits in the others, and opens the switcher', async () => {
    setup();
    render(TitleMachine);
    const machine = screen.getByRole('button', {
      name: 'Espace : Ce poste. 2 demandes attendent dans les autres espaces. Changer d’espace (Ctrl+²)',
    });
    expect(machine).toHaveAttribute('aria-haspopup', 'dialog');
    expect(machine).toHaveAttribute('aria-expanded', 'false');
    expect(within(machine).getByTestId('title-machine-else')).toHaveTextContent('2');
    await userEvent.click(machine);
    expect(machine).toHaveAttribute('aria-expanded', 'true');
    const dialog = screen.getByRole('dialog', { name: 'Changer d’espace' });
    expect(dialog).toHaveTextContent('2 attendent, partout');
    const list = within(dialog).getByRole('listbox', { name: 'Espaces' });
    // The focus on the list, the space after the one the window is on chosen: `Ctrl+²` `Entrée` goes there.
    expect(list).toHaveFocus();
    const options = within(list).getAllByRole('option');
    expect(options.map((o) => o.getAttribute('aria-label'))).toEqual([
      'Ce poste (Ici), Rien n’attend. (Alt 1)',
      'Travail, 2 attendent (Alt 2)',
      'Perso, reconnexion (Alt 3)',
    ]);
    expect(list).toHaveAttribute('aria-activedescendant', options[1].id);
    expect(options[0]).toHaveAttribute('aria-current', 'true');
    // Its first two requests, each with its kind, its project and its agent; never a gesture that answers (S8).
    const waits = within(options[1]).getAllByTestId('lane-wait');
    expect(waits.map((w) => w.textContent?.replace(/\s+/g, ' ').trim())).toEqual([
      'Autorisation facturation · relances-impayes · Bash : psql $DATABASE_URL -f migrations/0042_relances.sql',
      'Question infra-k8s · quotas-pods · Limiter la mémoire des workers à 512 Mo ou 1 Go ?',
    ]);
    expect(within(dialog).queryByRole('button', { name: /Autoriser/ })).toBeNull();
    expect(within(options[1]).getByText(/38 ms/)).toBeVisible();
    expect(options[2]).toHaveTextContent('reconnexion');
  });

  it('is walked with the arrows; Entrée goes, Ctrl+Entrée opens a window, Échap gives the focus back', async () => {
    setup();
    backend = fakeBackend({
      remote_devices: () => [],
      space_window: () => false,
      server_open: () => ({ outcome: 'problem', problem: { kind: 'revoked' } }),
    });
    render(TitleMachine);
    const machine = screen.getByTestId('title-machine');
    await userEvent.click(machine);
    const list = screen.getByRole('listbox');
    const active = () => document.getElementById(list.getAttribute('aria-activedescendant') ?? '')?.dataset.space;
    expect(active()).toBe('s1');
    await userEvent.keyboard('{ArrowDown}');
    expect(active()).toBe('s2');
    await userEvent.keyboard('{ArrowDown}');
    expect(active()).toBe('here');
    await userEvent.keyboard('{ArrowUp}');
    expect(active()).toBe('s2');
    await userEvent.keyboard('{Home}');
    expect(active()).toBe('here');
    await userEvent.keyboard('{End}');
    expect(active()).toBe('s2');
    // Ctrl+Entrée: Perso in its own window, the switcher closed.
    await userEvent.keyboard('{Control>}{Enter}{/Control}');
    await vi.waitFor(() => expect(backend.called('space_window')[0]?.args).toEqual({ space: 's2' }));
    expect(switcher.open).toBe(false);
    flushSync();
    expect(screen.queryByRole('dialog')).toBeNull();
    // Échap: closed, the focus back on the machine.
    await userEvent.click(machine);
    await userEvent.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(machine).toHaveFocus();
    // Entrée: the window goes to Travail.
    await userEvent.click(machine);
    await userEvent.keyboard('{Enter}');
    await vi.waitFor(() => expect(backend.called('server_open')[0]?.args).toEqual({ id: 's1' }));
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('takes Ctrl+² for the switcher and Alt+n for a space', () => {
    setup();
    expect(spaceShortcut('switcher')).toBe(true);
    expect(switcher.open).toBe(true);
    expect(spaceShortcut('switcher')).toBe(true);
    expect(switcher.open).toBe(false);
    // One space: no switcher, the keys are left to the rest.
    view([]);
    expect(spaceShortcut('switcher')).toBe(false);
    expect(switcher.open).toBe(false);
  });

  it('gives the numbers alone of a work server when the policy denies the aggregate view', async () => {
    setup();
    locks.current = lock({ 'servers.aggregateView': false });
    flushSync();
    render(TitleMachine);
    await userEvent.click(screen.getByTestId('title-machine'));
    const travail = screen.getAllByRole('option')[1];
    expect(within(travail).getByTestId('lane-counts')).toHaveTextContent('2 en attente · 1 au travail');
    expect(within(travail).queryAllByTestId('lane-wait')).toHaveLength(0);
    expect(travail).not.toHaveTextContent('psql');
  });

  it('opens the space’s menu on a right click: the other spaces, in their own window', async () => {
    setup();
    const { menu } = await import('../../lib/menu.svelte');
    render(TitleMachine);
    await userEvent.pointer({ keys: '[MouseRight]', target: screen.getByTestId('title-machine') });
    const labels = (menu.open?.items ?? []).map((i) => i.label);
    expect(labels).toEqual(expect.arrayContaining(['Aller sur Travail', 'Aller sur Perso', 'Ouvrir dans une fenêtre · Perso']));
    menu.open = null;
  });

  it('says « Tous les espaces » on « Partout », and still opens the switcher', async () => {
    setup();
    render(TitleMachine, { everywhere: true });
    const machine = screen.getByTestId('title-machine');
    expect(machine).toHaveTextContent('Tous les espaces');
    await userEvent.click(machine);
    expect(screen.getByRole('dialog', { name: 'Changer d’espace' })).toBeVisible();
  });

  it('this computer alone: no machine in the title bar, « Ajouter un serveur » in the logo’s menu', async () => {
    view([]);
    const { menu } = await import('../../lib/menu.svelte');
    render(TitleBar);
    expect(screen.queryByTestId('title-machine')).toBeNull();
    await userEvent.click(screen.getByTestId('logo-menu'));
    const item = menu.open?.items.find((i) => i.label === 'Ajouter un serveur…');
    expect(item).toBeDefined();
    item?.onClick?.();
    expect(app.modal).toEqual({ kind: 'settings', page: 'servers' });
    expect(adding.open).toBe(true);
    adding.open = false;
    menu.open = null;
  });
});

describe('« Partout »', () => {
  function setup(state: Connection['state'] = 'open', g: Glance = glance()) {
    view([TRAVAIL, PERSO]);
    const answered = vi.fn(async () => null);
    setSpaceLink('s1', { invoke: answered as never, close: () => {}, retryNow: () => {} }, conn(state));
    spacesState.watched.s1.glance = g;
    setSpaceLink('s2', null, conn());
    spacesState.watched.s2.glance = glance({ waiting: 0, running: 0, agents: [] });
    return answered;
  }

  it('shows every space under its machine, the open one first, the machine on each request and on its gesture', async () => {
    const answered = setup();
    render(Everywhere, { filter: 'all' });
    const sections = screen.getAllByTestId('everywhere-space');
    expect(sections.map((s) => s.getAttribute('aria-label'))).toEqual(['Ce poste', 'Travail', 'Perso']);
    const travail = sections[1];
    expect(within(travail).getByRole('heading')).toHaveTextContent('Travail');
    expect(within(travail).getByRole('heading')).toHaveTextContent('escouade.acme.internal · 38 ms');
    expect(within(travail).getByRole('heading')).toHaveTextContent('2 attendent');
    const rows = within(travail).getAllByTestId('everywhere-row');
    expect(rows).toHaveLength(3);
    for (const r of rows) expect(within(r).getByTestId('row-machine')).toHaveTextContent('Travail');
    expect(rows[0]).toHaveTextContent('Autorisation · Bash : psql $DATABASE_URL -f migrations/0042_relances.sql');
    expect(rows[1]).toHaveTextContent('Question · Limiter la mémoire des workers à 512 Mo ou 1 Go ?');
    expect(rows[2]).toHaveTextContent('Lance npx vitest run src/sepa');
    // A permission is answered here, on its own space's connection; a question in its conversation.
    const allow = within(rows[0]).getByRole('button', { name: 'Autoriser sur Travail la demande de relances-impayes' });
    expect(allow).toHaveTextContent('Autoriser sur Travail');
    expect(within(rows[1]).queryByRole('button', { name: /Autoriser/ })).toBeNull();
    await userEvent.click(allow);
    expect(answered).toHaveBeenCalledWith('answer_permission', { id: 'a1', requestId: 'r1', decision: 'allow', message: null });
    // Never on this computer's core.
    expect(backend.called('answer_permission')).toHaveLength(0);
  });

  it('filters by space', () => {
    setup();
    render(Everywhere, { filter: 's1' });
    expect(screen.getAllByTestId('everywhere-space').map((s) => s.getAttribute('aria-label'))).toEqual(['Travail']);
  });

  it('greys the requests of a space that is cut, with no gesture', () => {
    setup('lost');
    render(Everywhere, { filter: 's1' });
    const section = screen.getByTestId('everywhere-space');
    expect(section).toHaveClass('cut');
    expect(within(section).getByRole('heading')).toHaveTextContent('reconnexion');
    for (const r of within(section).getAllByTestId('everywhere-row')) {
      expect(r).toHaveAttribute('data-cut', 'true');
      expect(within(r).queryByRole('button', { name: /Autoriser|Ouvrir/ })).toBeNull();
    }
    expect(within(section).getByRole('button', { name: 'Réessayer' })).toBeVisible();
  });

  it('leaves the numbers alone of a work server when the policy denies the aggregate view', () => {
    setup();
    locks.current = lock({ 'servers.aggregateView': false });
    flushSync();
    render(Everywhere, { filter: 'all' });
    const travail = screen.getAllByTestId('everywhere-space')[1];
    expect(within(travail).queryAllByTestId('everywhere-row')).toHaveLength(0);
    expect(within(travail).getByTestId('everywhere-counts')).toHaveTextContent('2 en attente · 1 au travail');
    expect(travail).not.toHaveTextContent('psql');
    expect(within(travail).queryByRole('button', { name: /Autoriser/ })).toBeNull();
  });

  it('asks a work server its numbers alone when the policy denies the aggregate view', async () => {
    view([TRAVAIL]);
    locks.current = lock({ 'servers.aggregateView': false });
    const asked = vi.fn(async () => glance({ countsOnly: true, agents: [] }));
    setSpaceLink('s1', { invoke: asked as never, close: () => {}, retryNow: () => {} }, conn());
    const { pollAll } = await import('../../lib/spaces.svelte');
    await pollAll();
    expect(asked).toHaveBeenCalledWith('space_glance', { counts: true });
  });
});

describe('Réglages', () => {
  it('lists the devices of the space’s server, this computer marked; removes one without saying who asks', async () => {
    connection.server = { ...TRAVAIL, active: true };
    connection.state = 'open';
    backend = fakeBackend({
      remote_devices: () => [
        { id: 'd1', name: 'DESKTOP-7QK2 · Windows', createdAt: 1, lastSeen: 2 },
        { id: 'd2', name: 'Pixel 8', createdAt: 1, scope: 'phone' },
      ],
      remote_device_revoke: () => true,
      remote_pair_code: () => ({ code: 'ABCD-EFGH', expiresAt: Date.UTC(2026, 10, 27, 10, 0), fingerprint: 'AB3D-EF5G-HJ6K-MN7P' }),
    });
    render(DevicesPage);
    const rows = await screen.findAllByTestId('device-row');
    expect(rows[0]).toHaveTextContent('Ce poste');
    expect(within(rows[0]).getByRole('button', { name: 'Se déconnecter' })).toBeVisible();
    await userEvent.click(within(rows[1]).getByRole('button', { name: 'Retirer' }));
    expect(screen.queryByTestId('device-born')).toBeNull();
    await userEvent.click(within(screen.getByRole('alertdialog')).getByRole('button', { name: 'Retirer' }));
    // Who asks is the window's connection, as the server knows it: the window never names it (SR1-02).
    await vi.waitFor(() => expect(backend.called('remote_device_revoke')[0]?.args).toEqual({ id: 'd2' }));
    // Each device its scope (ESC-570): a computer, or a phone (neither terminal, files, secrets, plugins, devices nor network).
    expect(within(rows[0]).getByTestId('device-scope')).toHaveTextContent('Poste');
    expect(within(rows[1]).getByTestId('device-scope')).toHaveTextContent('Téléphone');
    // This window's connection is a computer's: it creates a code (the server refuses it to a phone), and a phone's QR code.
    // After a confirmation (ESC-1): nothing asked before it, nothing on « Annuler ».
    await userEvent.click(screen.getByRole('button', { name: /Créer un code/ }));
    const ask = screen.getByRole('alertdialog', { name: 'Créer un code d’appairage ?' });
    expect(ask).toHaveTextContent('Il remplace le code en attente.');
    await userEvent.click(within(ask).getByRole('button', { name: 'Annuler' }));
    expect(backend.called('remote_pair_code')).toHaveLength(0);
    await userEvent.click(screen.getByRole('button', { name: /Créer un code/ }));
    await userEvent.click(within(screen.getByRole('alertdialog')).getByRole('button', { name: 'Créer le code' }));
    expect(await screen.findByTestId('device-code')).toHaveTextContent('ABCD-EFGH');
    // The short fingerprint of its certificate with it (ESC-874).
    expect(screen.getByTestId('device-code-fingerprint')).toHaveTextContent('AB3D-EF5G-HJ6K-MN7P');
    expect(backend.called('remote_pair_code')).toHaveLength(1);
    expect(screen.getByRole('button', { name: /Appairer un téléphone/ })).toBeVisible();
  });

  it('says before removing a device the devices paired from it, which go with it', async () => {
    connection.server = { ...TRAVAIL, active: true };
    connection.state = 'open';
    app.toasts = [];
    backend = fakeBackend({
      remote_devices: () => [
        { id: 'd1', name: 'DESKTOP-7QK2 · Windows', createdAt: 1, lastSeen: 2 },
        { id: 'd2', name: 'Pixel 8', createdAt: 1 },
        { id: 'd3', name: 'Tablette', createdAt: 2, pairedBy: 'd2' },
        { id: 'd4', name: 'Portable', createdAt: 3, pairedBy: 'd3' },
      ],
      remote_device_revoke: () => true,
    });
    render(DevicesPage);
    const rows = await screen.findAllByTestId('device-row');
    expect(rows[2]).toHaveTextContent('appairé depuis Pixel 8');
    await userEvent.click(within(rows[1]).getByRole('button', { name: 'Retirer' }));
    expect(screen.getByTestId('device-born')).toHaveTextContent(
      'Et 2 appareils appairés depuis lui, retirés avec lui : Tablette, Portable.',
    );
    await userEvent.click(within(screen.getByRole('alertdialog')).getByRole('button', { name: 'Retirer' }));
    await vi.waitFor(() =>
      expect(app.toasts.map((x) => x.text)).toEqual(['Pixel 8 et 2 appareils appairés depuis lui retirés de Travail']),
    );
  });

  it('keeps a device that left of itself listed for those paired from it, and removes them through it', async () => {
    connection.server = { ...TRAVAIL, active: true };
    connection.state = 'open';
    app.toasts = [];
    backend = fakeBackend({
      remote_devices: () => [
        { id: 'd1', name: 'DESKTOP-7QK2 · Windows', createdAt: 1, lastSeen: 2 },
        { id: 'd2', name: 'Vieux portable', createdAt: 1, leftAt: Date.UTC(2026, 11, 18, 9, 0) },
        { id: 'd3', name: 'Tablette', createdAt: 2, pairedBy: 'd2' },
      ],
      remote_device_revoke: () => true,
    });
    render(DevicesPage);
    const rows = await screen.findAllByTestId('device-row');
    // Left of itself: said, no « Ce poste » nor « Se déconnecter » even under this computer's name, its line kept.
    expect(within(rows[1]).getByTestId('device-left')).toHaveTextContent('parti de lui-même le');
    expect(rows[2]).toHaveTextContent(/appairé depuis Vieux portable \(parti le/);
    await userEvent.click(within(rows[1]).getByRole('button', { name: 'Retirer ce qui est né de lui' }));
    const ask = screen.getByRole('alertdialog', { name: 'Retirer ce qui est né de Vieux portable ?' });
    expect(within(ask).getByTestId('device-born')).toHaveTextContent(
      'Vieux portable s’est retiré de lui-même. 1 appareil appairé depuis lui reste ; il sera déconnecté aussitôt : Tablette.',
    );
    await userEvent.click(within(ask).getByRole('button', { name: 'Retirer' }));
    await vi.waitFor(() => expect(backend.called('remote_device_revoke')[0]?.args).toEqual({ id: 'd2' }));
  });

  it('tells a device gone of itself to this computer, with what was born of it and its removal at hand (ESC-971)', async () => {
    connection.server = { ...TRAVAIL, active: true };
    connection.state = 'open';
    app.toasts = [];
    app.modal = null;
    backend = fakeBackend({
      remote_devices: () => [
        { id: 'd1', name: 'DESKTOP-7QK2 · Windows', createdAt: 1, lastSeen: 2 },
        { id: 'd2', name: 'Vieux portable', createdAt: 1, leftAt: Date.UTC(2026, 11, 18, 9, 0) },
        { id: 'd3', name: 'Tablette', createdAt: 2, pairedBy: 'd2' },
      ],
      remote_device_revoke: () => true,
    });
    // Nothing born of it: said, no gesture.
    app.deviceLeft('d9', 'Téléphone perdu', []);
    expect(app.toasts.at(-1)).toMatchObject({ text: 'Téléphone perdu s’est retiré de lui-même de ce serveur.' });
    expect(app.toasts.at(-1)?.action).toBeUndefined();
    // One born of it: said, with « Retirer ce qui est né de lui », which opens Appareils on its confirmation.
    app.deviceLeft('d2', 'Vieux portable', ['Tablette']);
    const told = app.toasts.at(-1);
    expect(told?.text).toBe('Vieux portable s’est retiré de lui-même de ce serveur. 1 appareil appairé depuis lui reste : Tablette.');
    expect(told?.action?.label).toBe('Retirer ce qui est né de lui');
    told?.action?.onClick();
    expect(app.modal).toEqual({ kind: 'settings', page: 'devices' });
    render(DevicesPage);
    const ask = await screen.findByRole('alertdialog', { name: 'Retirer ce qui est né de Vieux portable ?' });
    expect(app.revokeLeft).toBeNull();
    await userEvent.click(within(ask).getByRole('button', { name: 'Retirer' }));
    await vi.waitFor(() => expect(backend.called('remote_device_revoke')[0]?.args).toEqual({ id: 'd2' }));
    app.modal = null;
  });

  it('shows the policies on the servers locked, with who imposes them', async () => {
    view([TRAVAIL]);
    backend = fakeBackend({ servers_view: () => servers.view });
    locks.current = lock({ 'servers.personalSpace': false, 'servers.aggregateView': false, 'servers.contentlessNotifications': true });
    render(ServersPage);
    const rows = await screen.findAllByTestId('server-policy');
    expect(rows.map((r) => r.getAttribute('data-key'))).toEqual([
      'servers.personalSpace',
      'servers.aggregateView',
      'servers.contentlessNotifications',
    ]);
    for (const r of rows) expect(r).toHaveTextContent('Imposé par la stratégie de ce poste');
  });
});

void app;
