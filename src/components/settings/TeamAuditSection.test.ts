import { cleanup, render, screen, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../../lib/i18n';
import { app } from '../../lib/state.svelte';
import type { TeamAuditView } from '../../lib/team-audit';
import { fakeBackend, project, resetApp } from '../../test/ipc';
import TeamAuditSection from './TeamAuditSection.svelte';
import SettingsModal from '../modals/SettingsModal.svelte';

vi.mock('../../lib/terminals', () => ({ launchLog: () => ({}), disposeLog() {} }));

const KINDS = ['lock.refused', 'permission.answered', 'killswitch.applied'];

const on = (sent: TeamAuditView['sent'] = []): TeamAuditView => ({ on: true, kinds: KINDS, pending: 0, sent });

// In the team's window since TU-5 (Réglages › « Sur ce poste »): no longer in Réglages › Équipe of a project.
describe('TeamAuditSection (AU-4)', () => {
  beforeEach(() => {
    resetApp({ projects: [project({ team: 'acme', teamProject: 'b1' }), project({ id: 'p2', name: 'perso' })] });
    app.modal = { kind: 'settings' };
  });
  afterEach(() => {
    cleanup();
    setLang('fr');
  });

  it('lists the kinds of events and the last facts that went, exactly as they went', async () => {
    const be = fakeBackend({
      git_user_name: () => null,
      team_audit: () =>
        on([
          {
            event: 'permission.answered',
            at: Date.UTC(2026, 10, 28, 9, 30),
            target: { item: 't1', ticket: 'API-7' },
            detail: { by: 'member', tool: 'Bash', command: { program: 'npm', digest: 'sha256:ab' }, answer: 'allow_once' },
          },
          { event: 'lock.refused', at: Date.UTC(2026, 10, 28, 9, 0), target: { keys: ['permissions.modes'] }, detail: { via: 'window' } },
        ]),
    });
    render(TeamAuditSection, { team: 'acme' });
    const section = await screen.findByTestId('team-audit');
    expect(within(section).getByText('Ce que l’audit de l’équipe reçoit de ce poste')).toBeInTheDocument();
    const kinds = await within(section).findByRole('list', { name: 'Les sortes d’événements' });
    expect(
      within(kinds)
        .getAllByRole('listitem')
        .map((li) => li.textContent?.trim()),
    ).toEqual([
      'Réglage verrouillé refusé lock.refused',
      'Autorisation donnée ou refusée permission.answered',
      'Coupe-circuit appliqué killswitch.applied',
    ]);
    const sent = within(section).getByRole('list', { name: 'Les derniers partis' });
    const rows = within(sent).getAllByRole('listitem');
    expect(rows).toHaveLength(2);
    expect(rows[0]).toHaveTextContent('Autorisation donnée ou refusée');
    // The command by its program and fingerprint: what went, nothing more.
    expect(rows[0]).toHaveTextContent('"program":"npm"');
    expect(rows[1]).toHaveTextContent('lock.refused · {"keys":["permissions.modes"]} · {"via":"window"}');
    expect(be.called('team_audit')[0].args).toEqual({ team: 'acme' });
  });

  it('says nothing but that it is off while the team’s audit is off', async () => {
    fakeBackend({ git_user_name: () => null, team_audit: () => ({ on: false, kinds: KINDS, pending: 0, sent: [] }) });
    render(TeamAuditSection, { team: 'acme' });
    expect(await screen.findByTestId('team-audit-off')).toHaveTextContent('L’audit de l’équipe est éteint');
    expect(screen.queryByRole('list', { name: 'Les sortes d’événements' })).toBeNull();
  });

  it('says what waits', async () => {
    fakeBackend({ git_user_name: () => null, team_audit: () => ({ ...on(), pending: 2 }) });
    render(TeamAuditSection, { team: 'acme' });
    expect(await screen.findByTestId('team-audit-pending')).toHaveTextContent('2 en attente de partir');
    expect(screen.getByText('Rien n’est encore parti de ce poste.')).toBeInTheDocument();
  });

  it('is no longer in Réglages › Équipe of a project of the team (TU-5)', async () => {
    const be = fakeBackend({ git_user_name: () => null, team_audit: () => on() });
    render(SettingsModal, { page: 'team', projectId: 'p1' });
    await screen.findByRole('textbox', { name: 'Ton nom dans ce projet' });
    expect(screen.queryByTestId('team-audit')).toBeNull();
    expect(be.called('team_audit')).toHaveLength(0);
  });

  it('speaks English', async () => {
    setLang('en');
    fakeBackend({ git_user_name: () => null, team_audit: () => on() });
    render(TeamAuditSection, { team: 'acme' });
    expect(await screen.findByText('What the team’s audit receives from this device')).toBeInTheDocument();
    expect(await screen.findByText('Locked setting refused')).toBeInTheDocument();
  });
});
