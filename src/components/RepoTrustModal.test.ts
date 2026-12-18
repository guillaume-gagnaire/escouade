import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { setLang } from '../lib/i18n';
import { app } from '../lib/state.svelte';
import type { HarnessRun, Project, ProjectShared } from '../lib/types';
import { fakeBackend, project, resetApp } from '../test/ipc';
import RepoTrustModal from './modals/RepoTrustModal.svelte';
import RepoTrustBand from './RepoTrustBand.svelte';
import RepoTrustSection from './settings/RepoTrustSection.svelte';

// The trust of a repository's agent settings shows what would run, harness by harness, and holds to the fingerprint of
// those files (ESC-945): the band opens the question, the question sends back the fingerprint of what it showed, and a
// change since the trust says so.

const HARNESSES: HarnessRun[] = [
  {
    engine: 'claude',
    name: 'Claude Code',
    files: ['.claude/settings.json', '.mcp.json'],
    items: [
      { kind: 'hook', name: 'SessionStart', detail: 'node .claude/start.js', file: '.claude/settings.json' },
      { kind: 'server', name: 'outils', detail: 'node x.js', file: '.mcp.json' },
      { kind: 'variable', name: 'FOO', detail: '', file: '.claude/settings.json' },
    ],
    more: 0,
  },
  {
    engine: 'gemini',
    name: 'Gemini CLI',
    files: ['.gemini'],
    items: [{ kind: 'server', name: 'g', detail: 'python -m srv', file: '.gemini/settings.json' }],
    more: 2,
  },
  { engine: 'cursor', name: 'Cursor', files: ['.cursor'], items: [], more: 0 },
];

const shared = (over: Partial<ProjectShared> = {}): ProjectShared => ({
  local: [],
  trusted: '',
  file: null,
  repoUntrusted: true,
  repoSettings: {
    files: ['.claude/settings.json', '.mcp.json', '.gemini', '.cursor'],
    heldKeys: [],
    apiAddress: null,
    fingerprint: 'empreinte-1',
    changed: [],
    harnesses: HARNESSES,
  },
  ...over,
});
const untrusted = (over: Partial<ProjectShared> = {}): Project => project({ shared: shared(over) });
const changed = (): Project =>
  untrusted({ repoSettings: { ...shared().repoSettings!, changed: ['.claude/settings.json'], fingerprint: 'empreinte-2' } });

describe('what a repository’s agent settings would run (ESC-945)', () => {
  beforeEach(() => {
    setLang('fr');
    app.modal = null;
  });

  it('the band opens the question instead of trusting at once', async () => {
    const b = fakeBackend({});
    resetApp({ projects: [untrusted()] });
    render(RepoTrustBand);
    await userEvent.click(await screen.findByRole('button', { name: 'Voir ce qui tournerait' }));
    expect(app.modal).toEqual({ kind: 'repoTrust', projectId: 'p1' });
    expect(b.calls.map((c) => c.cmd)).not.toContain('project_repo_trust');
  });

  it('shows, harness by harness, the hooks, servers and variables, and trusts what it showed', async () => {
    const b = fakeBackend({ project_repo_trust: () => untrusted({ repoUntrusted: false }) });
    resetApp({ projects: [untrusted()] });
    app.modal = { kind: 'repoTrust', projectId: 'p1' };
    render(RepoTrustModal, { projectId: 'p1' });
    expect(screen.getByText('Faire confiance aux réglages d’agent du dépôt ?')).toBeInTheDocument();
    const claude = screen.getByRole('region', { name: 'Claude Code' });
    expect(claude).toHaveTextContent('.claude/settings.json, .mcp.json');
    expect(
      within(claude)
        .getAllByRole('listitem')
        .map((li) => li.textContent?.replace(/\s+/g, ' ').trim()),
    ).toEqual(['Hook SessionStart node .claude/start.js', 'Serveur outils node x.js', 'Variable FOO']);
    const gemini = screen.getByRole('region', { name: 'Gemini CLI' });
    expect(gemini).toHaveTextContent('Serveur g python -m srv');
    expect(gemini).toHaveTextContent('et 2 autres');
    expect(screen.getByRole('region', { name: 'Cursor' })).toHaveTextContent('Rien qui se lance : des réglages seulement.');
    expect(screen.getByText(/la question revient/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Leur faire confiance' }));
    expect(b.calls.find((c) => c.cmd === 'project_repo_trust')?.args).toEqual({
      projectId: 'p1',
      trusted: true,
      fingerprint: 'empreinte-1',
    });
    await waitFor(() => expect(app.modal).toBeNull());
    expect(app.projects[0].shared?.repoUntrusted).toBe(false);
  });

  it('keeps the question open when the settings changed since it was shown', async () => {
    fakeBackend({
      project_repo_trust: () => {
        throw 'Les réglages d’agent du dépôt ont changé depuis : relis-les.';
      },
    });
    resetApp({ projects: [untrusted()] });
    app.modal = { kind: 'repoTrust', projectId: 'p1' };
    render(RepoTrustModal, { projectId: 'p1' });
    await userEvent.click(screen.getByRole('button', { name: 'Leur faire confiance' }));
    await waitFor(() => expect(screen.getByRole('button', { name: 'Leur faire confiance' })).toBeEnabled());
    expect(app.modal).toEqual({ kind: 'repoTrust', projectId: 'p1' });
    expect(app.projects[0].shared?.repoUntrusted).toBe(true);
  });

  it('says when the settings changed since the trust, on the band and in the question', async () => {
    fakeBackend({});
    resetApp({ projects: [changed()] });
    render(RepoTrustBand);
    expect(await screen.findByTestId('repo-trust-band')).toHaveTextContent(
      'Les réglages d’agent du dépôt de demo-api ont changé (.claude/settings.json) : ses agents démarrent sans eux.',
    );
    app.modal = { kind: 'repoTrust', projectId: 'p1' };
    render(RepoTrustModal, { projectId: 'p1' });
    expect(screen.getByText('Changé depuis ta confiance : .claude/settings.json.')).toBeInTheDocument();
  });

  it('the project’s settings show the same list, and the switch sends the fingerprint shown', async () => {
    const b = fakeBackend({
      project_repo_trust: ({ trusted }: { trusted: boolean }) => untrusted({ repoUntrusted: !trusted }),
    });
    resetApp({ projects: [changed()] });
    render(RepoTrustSection, { project: app.projects[0] });
    expect(screen.getByTestId('repo-run-list')).toHaveTextContent('Hook SessionStart node .claude/start.js');
    expect(screen.getByText('Changé depuis ta confiance : .claude/settings.json.')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('switch', { name: 'Faire confiance aux réglages d’agent du dépôt' }));
    await waitFor(() => expect(b.calls.some((c) => c.cmd === 'project_repo_trust')).toBe(true));
    expect(b.calls.find((c) => c.cmd === 'project_repo_trust')?.args).toEqual({
      projectId: 'p1',
      trusted: true,
      fingerprint: 'empreinte-2',
    });
  });

  it('reads the same in English', () => {
    setLang('en');
    fakeBackend({});
    resetApp({ projects: [untrusted()] });
    app.modal = { kind: 'repoTrust', projectId: 'p1' };
    render(RepoTrustModal, { projectId: 'p1' });
    expect(screen.getByText('Trust the repository’s agent settings?')).toBeInTheDocument();
    expect(screen.getByRole('region', { name: 'Claude Code' })).toHaveTextContent('Server outils node x.js');
    expect(screen.getByRole('button', { name: 'Trust them' })).toBeInTheDocument();
  });
});
