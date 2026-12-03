// « Envoyer sur un serveur… » (ESC-8): the send carried by the window (the clone, or a bundle; the Kanban by the API, its
// joined files raw; « Déplacer »), a refusal of access that stops before the Kanban, a project already there; the screen
// (what is not pushed and « Pousser d'abord », the columns, what does not follow, the access settled without a terminal,
// « Déjà sur Travail »), the entry of the project's menu, the card of a ticket sent.

import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { canStart, waitLabel } from '../../lib/board';
import { connection, connectionOf, type ServerInfo } from '../../lib/connection.svelte';
import { setLang } from '../../lib/i18n';
import { projectMenu } from '../../lib/project-rail';
import { send, ticketsFor, type Calls, type Plan, type Probe } from '../../lib/send-to-server';
import { servers } from '../../lib/servers.svelte';
import { setSpaceLink } from '../../lib/spaces.svelte';
import { app } from '../../lib/state.svelte';
import { fakeBackend, project, resetApp, ticket } from '../../test/ipc';
import SendToServerModal from './SendToServerModal.svelte';

const TRAVAIL: ServerInfo = {
  id: 's1',
  name: 'Travail',
  ssh: 'acme-escouade',
  host: 'escouade.acme.internal',
  remotePort: 46480,
  device: 'DESKTOP-7QK2 · Windows',
  version: '2.3.2',
  active: false,
};

const plan = (over: Partial<Plan> = {}): Plan => ({
  projectId: 'p1',
  name: 'demo-api',
  color: 'oklch(0.72 0.12 48)',
  origin: 'git@github.com:acme/demo-api.git',
  branch: 'main',
  ahead: 0,
  unpublished: false,
  dirty: 0,
  multi: false,
  counts: { todo: 3, doing: 1, running: 1, review: 2, done: 5 },
  shared: 0,
  team: 0,
  sent: 0,
  attachments: 1,
  kept: 0,
  identity: { id: 'u-1', name: 'Guillaume' },
  settings: { name: 'demo-api', private: true },
  bundleMax: 60 << 20,
  fileMax: 20 << 20,
  ...over,
});

const probe = (over: Partial<Probe> = {}): Probe => ({ existing: null, parent: '/home/escouade/projets', folder: 'demo-api', ...over });

/** Two fake machines: what each was asked, in order. */
function machines(
  over: { there?: Record<string, (args: any, options?: any) => unknown>; here?: Record<string, (args: any) => unknown> } = {},
) {
  const asked: { side: 'here' | 'there'; cmd: string; args: any; options?: any }[] = [];
  const here: Record<string, (args: any) => unknown> = {
    send_bundle: () => new Uint8Array([35, 32, 118, 50]).buffer,
    send_export: () => ({
      tickets: [
        { ticket: ticket({ id: 't1', key: 'DEM-1' }), running: false, kept: [] },
        { ticket: ticket({ id: 't2', key: 'DEM-2', after: ['t1'] }), running: false, kept: ['huge.mov'] },
      ],
      shared: 0,
      team: 0,
      sent: 0,
    }),
    send_file: () => new Uint8Array([1, 2, 3]).buffer,
    send_mark: (a) => a.ids.length,
    ...over.here,
  };
  const there: Record<string, (args: any, options?: any) => unknown> = {
    receive_project: () => ({ outcome: 'ok', project: { id: 'sp', name: 'demo-api', path: '/home/escouade/projets/demo-api' } }),
    receive_bundle: () => 'h1',
    receive_board: () => ({
      made: [
        { source: 't1', id: 'n1', key: 'DEM-1' },
        { source: 't2', id: 'n2', key: 'DEM-2' },
      ],
      already: [],
      files: [{ source: 't1', ticket: 'n1', file: 'a1.png' }],
      identity: true,
    }),
    receive_file: () => null,
    ...over.there,
  };
  const calls: Calls = {
    here: async <T>(cmd: string, args?: Record<string, unknown>) => {
      asked.push({ side: 'here', cmd, args });
      return here[cmd](args) as T;
    },
    there: async <T>(cmd: string, args?: any, options?: any) => {
      asked.push({ side: 'there', cmd, args, options });
      return there[cmd](args, options) as T;
    },
  };
  return { calls, asked };
}

describe('the send', () => {
  it('has the server clone its origin on its branch, then sends the Kanban by the API and its files raw, then moves', async () => {
    const { calls, asked } = machines();
    const steps: string[] = [];
    const r = await send(calls, plan(), probe(), { parts: ['todo', 'review'], move: true }, { id: 's1', name: 'Travail' }, (s) =>
      steps.push(s),
    );
    expect(asked.map((a) => `${a.side}:${a.cmd}`)).toEqual([
      'there:receive_project',
      'here:send_export',
      'there:receive_board',
      'here:send_file',
      'there:receive_file',
      'here:send_mark',
    ]);
    expect(asked[0].args.incoming).toMatchObject({
      source: 'p1',
      origin: 'git@github.com:acme/demo-api.git',
      branch: 'main',
      parent: '/home/escouade/projets',
      folder: 'demo-api',
      settings: { private: true },
    });
    expect(asked[1].args).toEqual({ projectId: 'p1', parts: ['todo', 'review'] });
    expect(asked[2].args).toMatchObject({ projectId: 'sp', identity: { id: 'u-1' } });
    expect(asked[3].args).toEqual({ projectId: 'p1', ticketId: 't1', file: 'a1.png' });
    expect(asked[4].args).toBeInstanceOf(Uint8Array);
    expect(asked[4].options).toEqual({ headers: { 'x-ticket': 'n1', 'x-file': 'a1.png' } });
    expect(asked[5].args).toEqual({ projectId: 'p1', ids: ['t1', 't2'], server: 's1', name: 'Travail' });
    expect(steps).toEqual(['clone', 'board', 'files', 'mark']);
    expect(r).toMatchObject({ kind: 'done', made: 2, files: 1, failed: 0, kept: 1, moved: 2, identity: true });
  });

  it('sends a repository without origin as a bundle, and « Copier » marks nothing', async () => {
    const { calls, asked } = machines();
    await send(calls, plan({ origin: null }), probe(), { parts: ['todo'], move: false }, { id: 's1', name: 'Travail' });
    const cmds = asked.map((a) => a.cmd);
    expect(cmds.slice(0, 3)).toEqual(['send_bundle', 'receive_bundle', 'receive_project']);
    expect(asked[1].args).toBeInstanceOf(Uint8Array);
    expect(asked[2].args.incoming).toMatchObject({ bundle: 'h1' });
    expect(asked[2].args.incoming.origin).toBeUndefined();
    expect(cmds).not.toContain('send_mark');
  });

  it('stops at a refusal of access, before the Kanban', async () => {
    const { calls, asked } = machines({
      there: {
        receive_project: () => ({
          outcome: 'noAccess',
          error: 'Permission denied',
          host: 'github.com',
          port: 22,
          ssh: true,
          unknownHost: false,
        }),
      },
    });
    const r = await send(calls, plan(), probe(), { parts: ['todo'], move: true }, { id: 's1', name: 'Travail' });
    expect(r).toMatchObject({ kind: 'noAccess', access: { host: 'github.com' } });
    expect(asked.map((a) => a.cmd)).toEqual(['receive_project']);
  });

  it('goes to the project already there, the Kanban alone', async () => {
    const { calls, asked } = machines();
    const r = await send(
      calls,
      plan(),
      probe({ existing: { id: 'sp', name: 'demo-api', path: '/srv/demo-api' } }),
      { parts: ['todo'], move: false },
      { id: 's1', name: 'Travail' },
    );
    expect(asked.map((a) => a.cmd)).not.toContain('receive_project');
    expect(asked.find((a) => a.cmd === 'receive_board')?.args.projectId).toBe('sp');
    expect(r).toMatchObject({ kind: 'done', project: { id: 'sp' } });
  });

  it('counts the tickets of the columns ticked', () => {
    expect(ticketsFor(plan(), ['todo', 'doing', 'review'])).toBe(6);
    expect(ticketsFor(plan(), ['done'])).toBe(5);
  });
});

describe('the screen « Envoyer sur un serveur »', () => {
  let there: Record<string, (args: any) => unknown>;

  beforeEach(() => {
    setLang('fr');
    resetApp();
    Object.assign(connection, { state: 'local', server: null });
    servers.view = { servers: [TRAVAIL], active: null, tokensInFile: false, thisDevice: 'DESKTOP-7QK2 · Windows' };
    there = {
      receive_probe: () => probe(),
      receive_project: () => ({ outcome: 'ok', project: { id: 'sp', name: 'demo-api', path: '/p' } }),
      receive_board: () => ({ made: [{ source: 't1', id: 'n1', key: 'DEM-1' }], already: [], files: [], identity: true }),
      ssh_state: () => ({ dir: '~/.ssh', keys: [], known: [], hosts: [], gate: false, privateHosts: [] }),
      ssh_key_generate: () => ({
        name: 'id_ed25519',
        kind: 'ed25519',
        fingerprint: 'SHA256:abc',
        comment: 'escouade@Travail',
        public: 'ssh-ed25519 AAAAC3Nza escouade@Travail',
        private: true,
        createdAt: 0,
        usedBy: [],
      }),
    };
    const c = connectionOf();
    c.state = 'open';
    setSpaceLink('s1', { invoke: (async (cmd: string, args: any) => there[cmd](args)) as never, close: () => {}, retryNow: () => {} }, c);
  });

  afterEach(() => {
    cleanup();
    servers.view = null;
    app.modal = null;
  });

  it('says what is not pushed with « Pousser d’abord », the columns, and what does not follow', async () => {
    let p = plan({ ahead: 2, dirty: 1 });
    const backend = fakeBackend({
      send_plan: () => p,
      send_push: () => {
        p = plan();
        return 'Poussé';
      },
      servers_view: () => servers.view,
    });
    render(SendToServerModal, { projectId: 'p1' });
    expect(await screen.findByText('git@github.com:acme/demo-api.git', { exact: false })).toBeInTheDocument();
    const unpushed = await screen.findByTestId('send-unpushed');
    expect(unpushed).toHaveTextContent('2 commits pas poussés');
    expect(screen.getByText('1 fichier modifié non commité reste sur ce poste.')).toBeInTheDocument();
    expect(screen.getByTestId('send-not-following')).toHaveTextContent(
      'les conversations et les agents de ce poste, les comptes, les secrets',
    );
    // « Fait » unticked by default; « Déplacer » chosen.
    expect(screen.getByRole('checkbox', { name: /Fait/ })).not.toBeChecked();
    expect(screen.getByRole('checkbox', { name: /À faire/ })).toBeChecked();
    expect(screen.getByRole('radio', { name: 'Déplacer' })).toBeChecked();
    await userEvent.click(within(unpushed).getByRole('button', { name: 'Pousser d’abord' }));
    await waitFor(() => expect(screen.queryByTestId('send-unpushed')).toBeNull());
    expect(backend.called('send_push')).toHaveLength(1);
  });

  it('sends, then offers to open the project on the server', async () => {
    fakeBackend({
      send_plan: () => plan(),
      send_export: () => ({ tickets: [{ ticket: ticket({ id: 't1' }), running: false, kept: [] }], shared: 0, team: 0, sent: 0 }),
      send_mark: () => 1,
      servers_view: () => servers.view,
    });
    render(SendToServerModal, { projectId: 'p1' });
    const go = await screen.findByRole('button', { name: 'Envoyer sur Travail' });
    await waitFor(() => expect(go).toBeEnabled());
    await userEvent.click(go);
    expect(await screen.findByText('Envoyé sur Travail')).toBeInTheDocument();
    expect(screen.getByText(/1 ticket créé/)).toBeInTheDocument();
    expect(screen.getByText('Marqués « Sur Travail » ici.')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Ouvrir sur Travail' })).toBeInTheDocument();
  });

  it('settles a refusal of access on the same screen: a key generated, its public half to paste, « Réessayer »', async () => {
    let refused = true;
    there.receive_project = () =>
      refused
        ? { outcome: 'noAccess', error: 'Le serveur n’a pas accès à ce dépôt', host: 'github.com', port: 22, ssh: true, unknownHost: false }
        : { outcome: 'ok', project: { id: 'sp', name: 'demo-api', path: '/p' } };
    fakeBackend({
      send_plan: () => plan(),
      send_export: () => ({ tickets: [], shared: 0, team: 0, sent: 0 }),
      send_mark: () => 0,
      servers_view: () => servers.view,
    });
    render(SendToServerModal, { projectId: 'p1' });
    const go = await screen.findByRole('button', { name: 'Envoyer sur Travail' });
    await waitFor(() => expect(go).toBeEnabled());
    await userEvent.click(go);
    const access = await screen.findByTestId('send-access');
    expect(access).toHaveTextContent('Travail n’a pas accès au dépôt');
    await userEvent.click(within(access).getByRole('button', { name: 'Générer une clé' }));
    expect(await screen.findByTestId('send-public-key')).toHaveTextContent('ssh-ed25519 AAAAC3Nza');
    expect(within(access).getByRole('button', { name: 'Ouvrir la page des clés' })).toBeInTheDocument();
    refused = false;
    await userEvent.click(within(access).getByRole('button', { name: 'Réessayer' }));
    expect(await screen.findByText('Envoyé sur Travail')).toBeInTheDocument();
  });

  it('says « Déjà sur Travail », with « L’ouvrir » and « Envoyer seulement le Kanban »', async () => {
    there.receive_probe = () => probe({ existing: { id: 'sp', name: 'demo-api', path: '/home/escouade/projets/demo-api' } });
    fakeBackend({ send_plan: () => plan(), servers_view: () => servers.view });
    render(SendToServerModal, { projectId: 'p1' });
    const already = await screen.findByTestId('send-already');
    expect(already).toHaveTextContent('Déjà sur Travail');
    expect(within(already).getByRole('button', { name: 'L’ouvrir' })).toBeInTheDocument();
    const go = screen.getByRole('button', { name: 'Envoyer le Kanban sur Travail' });
    expect(go).toBeDisabled();
    await userEvent.click(within(already).getByRole('button', { name: 'Envoyer seulement le Kanban' }));
    expect(go).toBeEnabled();
  });

  it('closes on Escape, as the other dialogs', async () => {
    fakeBackend({ send_plan: () => plan(), servers_view: () => servers.view });
    app.modal = { kind: 'sendServer', projectId: 'p1' };
    render(SendToServerModal, { projectId: 'p1' });
    await screen.findByTestId('send-not-following');
    await userEvent.keyboard('{Escape}');
    expect(app.modal).toBeNull();
  });
});

describe('the project and its tickets', () => {
  beforeEach(() => {
    setLang('fr');
    resetApp();
    Object.assign(connection, { state: 'local', server: null });
  });

  afterEach(() => {
    servers.view = null;
  });

  it('offers « Envoyer sur un serveur… » in the project’s menu once a server is known, on this computer alone', () => {
    const labels = () => projectMenu(project()).map((i) => i.label);
    servers.view = { servers: [], active: null, tokensInFile: false, thisDevice: 'x' };
    expect(labels()).not.toContain('Envoyer sur un serveur…');
    servers.view = { servers: [TRAVAIL], active: null, tokensInFile: false, thisDevice: 'x' };
    expect(labels()).toContain('Envoyer sur un serveur…');
    projectMenu(project()).find((i) => i.label === 'Envoyer sur un serveur…')!.onClick!();
    expect(app.modal).toEqual({ kind: 'sendServer', projectId: 'p1' });
    // On a server's space, its projects are the server's.
    connection.server = TRAVAIL;
    expect(labels()).not.toContain('Envoyer sur un serveur…');
    connection.server = null;
    app.modal = null;
  });

  it('never launches a ticket sent with « Déplacer » here, and says where it runs', () => {
    const sent = ticket({ sentTo: { server: 's1', name: 'Travail', at: 1 } });
    const s = { autopilot: true, maxParallel: 4 } as never;
    expect(canStart(sent, s, 0, null)).toBe(false);
    expect(waitLabel(sent, 0, s, 0)).toBe('Envoyé sur Travail : il se lance là-bas.');
  });
});
