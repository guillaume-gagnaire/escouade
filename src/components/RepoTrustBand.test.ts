import { render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { setLang } from '../lib/i18n';
import { repoBand, waiting } from '../lib/repo-settings';
import { app } from '../lib/state.svelte';
import type { Project, ProjectShared } from '../lib/types';
import { fakeBackend, project, resetApp } from '../test/ipc';
import RepoTrustSection from './settings/RepoTrustSection.svelte';
import RepoTrustBand from './RepoTrustBand.svelte';
import RepoTrustModal from './modals/RepoTrustModal.svelte';

// The settings a repository gives the harnesses (ESC-933): a band says once, in a sentence, that the repository has its
// own agent settings and that the agents start without them, with a button to trust them; « Plus tard » hides it; the
// same choice, reversible, is in Réglages › Projets › Équipe.

const shared = (over: Partial<ProjectShared> = {}): ProjectShared => ({
  local: [],
  trusted: '',
  file: null,
  repoUntrusted: true,
  repoSettings: { files: ['.claude/settings.json', '.mcp.json'], heldKeys: [], apiAddress: null },
  ...over,
});
const untrusted = (over: Partial<ProjectShared> = {}): Project => project({ shared: shared(over) });

describe('the trust of a repository’s agent settings (ESC-933)', () => {
  beforeEach(() => {
    setLang('fr');
    app.modal = null;
  });

  it('is asked only of a project not trusted whose repository carries settings', () => {
    expect(repoBand(untrusted())).toEqual(['.claude/settings.json', '.mcp.json']);
    // Trusted (a project of before has no field): nothing.
    expect(repoBand(project({ shared: { local: [], trusted: '', file: null } }))).toBeNull();
    expect(repoBand(untrusted({ repoUntrusted: false }))).toBeNull();
    // Nothing in the repository.
    expect(repoBand(untrusted({ repoSettings: null }))).toBeNull();
    // « Plus tard ».
    expect(repoBand(untrusted({ repoBandDismissed: true }))).toBeNull();
    // The mode and harness of the file wait too.
    expect(waiting(untrusted({ repoSettings: { files: [], heldKeys: ['board.mode'], apiAddress: null } }))).toEqual([
      '.escouade.yml : board.mode',
    ]);
  });

  it('says it in a sentence, and trusts them once what would run is shown (ESC-945)', async () => {
    const b = fakeBackend({ project_repo_trust: () => untrusted({ repoUntrusted: false }) });
    resetApp({ projects: [untrusted()] });
    render(RepoTrustBand);
    const band = await screen.findByTestId('repo-trust-band');
    expect(band).toHaveTextContent(
      'Le dépôt de demo-api a ses propres réglages d’agent (.claude/settings.json, .mcp.json) : ses agents démarrent sans eux.',
    );
    await userEvent.click(screen.getByRole('button', { name: 'Voir ce qui tournerait' }));
    expect(app.modal).toEqual({ kind: 'repoTrust', projectId: 'p1' });
    render(RepoTrustModal, { projectId: 'p1' });
    await userEvent.click(screen.getByRole('button', { name: 'Leur faire confiance' }));
    expect(b.calls.find((c) => c.cmd === 'project_repo_trust')?.args).toEqual({
      projectId: 'p1',
      trusted: true,
      fingerprint: null,
    });
    await waitFor(() => expect(screen.queryByTestId('repo-trust-band')).toBeNull());
  });

  it('« Plus tard » hides it without trusting anything', async () => {
    const b = fakeBackend({ project_repo_band_dismiss: () => untrusted({ repoBandDismissed: true }) });
    resetApp({ projects: [untrusted()] });
    render(RepoTrustBand);
    await userEvent.click(await screen.findByRole('button', { name: 'Plus tard' }));
    expect(b.calls.map((c) => c.cmd)).toContain('project_repo_band_dismiss');
    expect(b.calls.map((c) => c.cmd)).not.toContain('project_repo_trust');
    await waitFor(() => expect(screen.queryByTestId('repo-trust-band')).toBeNull());
    expect(app.project?.shared?.repoUntrusted).toBe(true);
  });

  it('keeps the choice, reversible, in the project’s settings', async () => {
    let trusted = false;
    const b = fakeBackend({
      project_repo_trust: ({ trusted: on }: { trusted: boolean }) => {
        trusted = on;
        return untrusted({ repoUntrusted: !on });
      },
    });
    resetApp({
      projects: [
        untrusted({
          repoSettings: { files: ['.claude/settings.json'], heldKeys: [], apiAddress: '.claude/settings.json: ANTHROPIC_BASE_URL' },
        }),
      ],
    });
    render(RepoTrustSection, { project: app.projects[0] });
    const sw = screen.getByRole('switch', { name: 'Faire confiance aux réglages d’agent du dépôt' });
    expect(sw).toHaveAttribute('aria-checked', 'false');
    expect(screen.getByTestId('repo-settings-found')).toHaveTextContent('Dans ce dépôt : .claude/settings.json.');
    expect(screen.getByText(/ANTHROPIC_BASE_URL change l’adresse de l’API/)).toBeInTheDocument();
    await userEvent.click(sw);
    await waitFor(() => expect(trusted).toBe(true));
    await userEvent.click(sw);
    await waitFor(() => expect(trusted).toBe(false));
    expect(b.calls.filter((c) => c.cmd === 'project_repo_trust').map((c) => c.args.trusted)).toEqual([true, false]);
  });
});
