import { cleanup, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../../lib/i18n';
import { byFamily, familyOf, outputsProblem, serverKeyOf, type MachineView } from '../../lib/team-audit';
import { fakeBackend, resetApp } from '../../test/ipc';
import TeamAudit from './TeamAudit.svelte';

// Réglages › Équipe › Audit (AU-5): every member sees whether the audit is on, who switched it and what goes out; the
// device that emits it sets its outputs, switches it on, sees the projects it does not follow and copies the keys of
// `escouade-audit verify`; an administrator inscribes the server's key; a member sets nothing.

const KINDS = [
  'member.added',
  'session.opened',
  'settings.changed',
  'killswitch.raised',
  'store.plugin.published',
  'claim.taken',
  'audit.checkpoint',
];

function view(over: Partial<MachineView['screen']> = {}, status: Partial<MachineView['status']> = {}): MachineView {
  return {
    team: 'acme',
    screen: {
      on: false,
      switchedBy: null,
      switchedByMachine: false,
      emitter: false,
      admin: false,
      machine: false,
      serverKeys: [],
      heads: 0,
      ...over,
    },
    kinds: KINDS,
    config: { on: false, outputs: { file: null, stdout: false, syslog: null, syslogCa: null, cef: false }, serverKeys: {} },
    status: {
      emitter: false,
      emitting: false,
      device: '',
      outputs: [],
      failing: [],
      events: 0,
      waiting: 0,
      seq: 0,
      lastPass: null,
      checkpointAt: null,
      error: null,
      projects: 0,
      unfollowed: [],
      ...status,
    },
  };
}

describe('Réglages › Équipe › Audit (AU-5)', () => {
  beforeEach(() => {
    setLang('fr');
    resetApp();
  });
  afterEach(() => {
    cleanup();
    setLang('fr');
  });

  it('shows a member that the audit is on, who switched it and what goes out, and nothing to set', async () => {
    fakeBackend({ team_audit_machine: () => view({ on: true, switchedBy: 'Claire Martin', machine: true }) });
    render(TeamAudit, { teamId: 'acme' });
    const state = await screen.findByTestId('audit-state');
    expect(state).toHaveTextContent('Le journal d’audit part vers l’outil de sécurité de l’équipe. Allumé par Claire Martin.');
    expect(screen.getByText(/La machine de l’équipe émet l’audit/)).toBeInTheDocument();
    const kinds = screen.getByTestId('audit-kinds');
    expect(kinds).toHaveTextContent('Membres, appareils et rôles');
    expect(kinds).toHaveTextContent('settings.changed');
    expect(kinds).toHaveTextContent('killswitch.raised');
    expect(screen.getByText(/Jamais de contenu ni de secret/)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Allumer l’audit' })).toBeNull();
    expect(screen.queryByLabelText('Adresse syslog')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Inscrire la clé du serveur' })).toBeNull();
  });

  it('lets the emitting administrator switch it on to syslog, and checks the address first', async () => {
    let sent: unknown = null;
    const be = fakeBackend({
      team_audit_machine: () => view({ emitter: true, admin: true }),
      team_audit_machine_set: (a) => {
        sent = a.config;
        return view(
          { on: true, switchedBy: 'Claire Martin', emitter: true, admin: true },
          { emitting: true, events: 12, seq: 12, outputs: ['syslog'] },
        );
      },
    });
    render(TeamAudit, { teamId: 'acme' });
    const on = await screen.findByRole('button', { name: 'Allumer l’audit' });
    expect(on).toBeDisabled();
    await userEvent.type(screen.getByLabelText('Adresse syslog'), 'udp://siem:514');
    expect(await screen.findByTestId('audit-problem')).toHaveTextContent('tls://hôte:port ou tcp://hôte:port');
    expect(on).toBeDisabled();
    await userEvent.clear(screen.getByLabelText('Adresse syslog'));
    await userEvent.type(screen.getByLabelText('Adresse syslog'), 'tls://siem.acme.fr:6514');
    await userEvent.click(screen.getByLabelText('En CEF dans syslog (ArcSight, Sentinel)'));
    await waitFor(() => expect(on).toBeEnabled());
    await userEvent.click(on);
    await waitFor(() => expect(be.called('team_audit_machine_set')).toHaveLength(1));
    expect(sent).toEqual({
      on: true,
      outputs: { file: null, stdout: false, syslog: 'tls://siem.acme.fr:6514', syslogCa: null, cef: true },
      serverKeys: {},
    });
    expect(await screen.findByTestId('audit-state')).toHaveTextContent('Allumé par Claire Martin');
    expect(screen.getByTestId('audit-status')).toHaveTextContent('12 événements émis, 0 en attente, chaîne n° 12.');
    expect(screen.getByRole('button', { name: 'Éteindre l’audit' })).toBeEnabled();
  });

  it('says the projects the audit machine does not follow', async () => {
    fakeBackend({
      team_audit_machine: () =>
        view({ on: true, emitter: true, machine: true }, { emitting: true, projects: 12, unfollowed: ['paie', 'rh', 'juridique'] }),
    });
    render(TeamAudit, { teamId: 'acme' });
    expect(await screen.findByTestId('audit-unfollowed')).toHaveTextContent(
      '3 projets sur 12 non suivis : ouvre-les à la machine d’audit.',
    );
    expect(screen.getByText(/paie, rh, juridique/)).toBeInTheDocument();
  });

  it('copies the emitters’ keys for verify, and inscribes the server’s key an administrator pastes', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.assign(navigator, { clipboard: { writeText } });
    const be = fakeBackend({
      team_audit_machine: () => view({ on: true, emitter: true, admin: true, heads: 2 }, { emitting: true }),
      team_audit_exports: () => ({ keys: '{"keys":{}}', checkpoints: '{}' }),
      team_audit_server_key: () =>
        view({ on: true, emitter: true, admin: true, serverKeys: ['server-0011223344556677'] }, { emitting: true }),
    });
    render(TeamAudit, { teamId: 'acme' });
    await userEvent.click(await screen.findByRole('button', { name: 'Copier les clés d’émetteur' }));
    await waitFor(() => expect(writeText).toHaveBeenCalledWith('{"keys":{}}'));
    const keyBox = screen.getByRole('region', { name: 'La clé d’audit du serveur' });
    expect(within(keyBox).getByTestId('audit-server-keys')).toHaveTextContent('Aucune clé du serveur inscrite.');
    await userEvent.click(within(keyBox).getByRole('button', { name: 'Coller une clé' }));
    const add = within(keyBox).getByRole('button', { name: 'Inscrire la clé du serveur' });
    expect(add).toBeDisabled();
    await userEvent.type(
      within(keyBox).getByLabelText('Émetteur et clé du serveur'),
      'emitter:    server-0011223344556677\npublic key: ed25519:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=',
    );
    await userEvent.click(add);
    await waitFor(() => expect(be.called('team_audit_server_key')).toHaveLength(1));
    expect(be.called('team_audit_server_key')[0].args).toMatchObject({
      team: 'acme',
      emitter: 'server-0011223344556677',
      public: 'ed25519:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=',
    });
    expect(await within(keyBox).findByTestId('audit-server-keys')).toHaveTextContent('Inscrites : server-0011223344556677.');
  });

  it('inscribes the server’s key read from the server itself, nothing pasted (MT-10)', async () => {
    const be = fakeBackend({
      team_audit_machine: () => view({ admin: true }),
      team_audit_inscribe_server: () => view({ admin: true, serverKeys: ['server-0011223344556677'] }),
    });
    render(TeamAudit, { teamId: 'acme' });
    await userEvent.click(await screen.findByTestId('audit-inscribe-server'));
    expect(be.called('team_audit_inscribe_server')[0].args).toEqual({ team: 'acme' });
    expect(await screen.findByTestId('audit-server-keys')).toHaveTextContent('Inscrites : server-0011223344556677.');
  });

  it('says the team’s machine switched it, rather than an id', async () => {
    fakeBackend({ team_audit_machine: () => view({ on: true, switchedByMachine: true, machine: true }) });
    render(TeamAudit, { teamId: 'acme' });
    expect(await screen.findByTestId('audit-state')).toHaveTextContent('Allumé par la machine de l’équipe.');
  });

  it('says it in English too', async () => {
    setLang('en');
    fakeBackend({ team_audit_machine: () => view({ on: false }) });
    render(TeamAudit, { teamId: 'acme' });
    expect(await screen.findByTestId('audit-state')).toHaveTextContent('Team audit off.');
  });
});

describe('the pure helpers of the audit screen', () => {
  it('sorts the events by the families of §1', () => {
    expect(familyOf('member.added')).toBe('members');
    expect(familyOf('stream.written')).toBe('access');
    expect(familyOf('lock.refused')).toBe('settings');
    expect(familyOf('plugin.installed')).toBe('store');
    expect(familyOf('budget.crossed')).toBe('tickets');
    expect(byFamily(KINDS).map(([f]) => f)).toEqual(['members', 'access', 'settings', 'killswitch', 'store', 'tickets', 'audit']);
  });

  it('checks the outputs and reads the server’s key as audit-key prints it', () => {
    const none = { file: null, stdout: false, syslog: null, syslogCa: null, cef: false };
    expect(outputsProblem(none)).toBe('none');
    expect(outputsProblem({ ...none, syslog: 'tcp://127.0.0.1:6514' })).toBeNull();
    expect(outputsProblem({ ...none, syslog: 'siem:514' })).toBe('syslog');
    expect(outputsProblem({ ...none, file: '/a.jsonl', cef: true })).toBe('cef');
    expect(outputsProblem({ ...none, file: '/a.jsonl', syslogCa: '/ca.pem' })).toBe('ca');
    expect(serverKeyOf('server-0011223344556677:ed25519:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=')).toEqual({
      emitter: 'server-0011223344556677',
      key: 'ed25519:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=',
    });
    expect(serverKeyOf('nothing')).toBeNull();
  });
});
