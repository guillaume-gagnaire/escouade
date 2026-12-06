import { cleanup, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLang } from '../lib/i18n';
import { overseer } from '../lib/overseer.svelte';
import { app } from '../lib/state.svelte';
import type { CrashAgent, CrashNotice, UiEvent } from '../lib/types';
import { fakeBackend, project, resetApp, agent as liveAgent } from '../test/ipc';
import CrashBand from './CrashBand.svelte';

const emit = (e: UiEvent) => (app as unknown as { onEvent: (e: UiEvent) => void }).onEvent(e);
const AT = new Date(2026, 11, 6, 3, 4).getTime();

function agent(over: Partial<CrashAgent> = {}): CrashAgent {
  return {
    id: 'a1',
    name: 'esc-66-tri',
    projectId: 'p1',
    projectName: 'Escouade',
    ticket: 'ESC-66',
    overseer: false,
    terminal: false,
    state: 'resumed',
    why: null,
    at: null,
    note: null,
    ...over,
  };
}

function notice(over: Partial<CrashNotice> = {}): CrashNotice {
  return { at: AT, cause: null, looped: false, auto: true, agents: [agent()], ...over };
}

describe('CrashBand (ESC-81)', () => {
  beforeEach(() => {
    resetApp();
    setLang('fr');
  });
  afterEach(cleanup);

  it('is absent without a brutal stop', () => {
    fakeBackend();
    render(CrashBand);
    expect(screen.queryByTestId('crash-band')).toBeNull();
  });

  it('says when Escouade stopped, why when the log knows, and where each agent is, with the reason of those not resumed', () => {
    fakeBackend();
    app.crash = notice({
      cause: { kind: 'memory' },
      agents: [
        agent(),
        agent({ id: 'a2', name: 'libre', ticket: null, state: 'waiting', at: new Date(2026, 11, 6, 15, 7).getTime() }),
        agent({ id: 'a3', name: 'esc-70', ticket: 'ESC-70', state: 'skipped', why: { kind: 'archived' } }),
        agent({
          id: 'a4',
          name: 'codex-1',
          ticket: null,
          state: 'skipped',
          why: { kind: 'harnessOff', reason: 'Codex est coupé dans les réglages.' },
        }),
        agent({ id: 'a5', name: 'vieux', ticket: null, state: 'skipped', why: { kind: 'projectClosed' } }),
        agent({ id: 'a6', name: 'term', ticket: null, terminal: true, note: 'Son interface n’a pas répondu.' }),
      ],
    });
    render(CrashBand);
    const band = screen.getByTestId('crash-band');
    expect(band).toHaveTextContent(/Escouade s’est arrêtée brutalement le .*6.* à 03:04/);
    expect(band).toHaveTextContent('Le système manquait de mémoire.');
    const rows = screen.getAllByTestId('crash-agent');
    expect(rows.map((r) => r.dataset.state)).toEqual(['resumed', 'waiting', 'skipped', 'skipped', 'skipped', 'resumed']);
    expect(rows[0]).toHaveTextContent('esc-66-tri');
    expect(rows[0]).toHaveTextContent('Escouade · ESC-66');
    expect(rows[0]).toHaveTextContent('repris');
    expect(rows[1]).toHaveTextContent('reprend à la fin de son quota, à 15:07');
    expect(rows[2]).toHaveTextContent('pas repris : archivé');
    expect(rows[3]).toHaveTextContent('pas repris : Codex est coupé dans les réglages.');
    expect(rows[4]).toHaveTextContent('pas repris : projet fermé');
    expect(rows[5]).toHaveTextContent('vue terminal');
    expect(rows[5]).toHaveTextContent('Son interface n’a pas répondu.');
    // An agent of a closed project is no link: there is nothing to open.
    expect(rows[4].querySelector('button')).toBeNull();
    expect(screen.queryByTestId('crash-resume')).toBeNull();
    expect(screen.queryByTestId('crash-resume-all')).toBeNull();
  });

  it('opens the agent, or the Overseer’s screen, from its name', async () => {
    resetApp({ projects: [project({ id: 'p1' })], agents: [liveAgent({ id: 'a1', projectId: 'p1' })] });
    fakeBackend();
    app.crash = notice({
      agents: [agent(), agent({ id: 'ov', name: 'Overseer', overseer: true, ticket: null, projectName: '' })],
    });
    render(CrashBand);
    await userEvent.click(screen.getByRole('button', { name: 'esc-66-tri' }));
    expect(app.ui.selectedAgent.p1).toBe('a1');
    await userEvent.click(screen.getByRole('button', { name: 'Overseer' }));
    expect(overseer.open).toBe(true);
  });

  it('offers « Reprendre » for each agent to resume by hand, « Tout reprendre », and says why nothing went on by itself', async () => {
    const backend = fakeBackend();
    app.crash = notice({
      looped: true,
      agents: [
        agent({ state: 'manual' }),
        agent({ id: 'a2', name: 'libre', ticket: null, state: 'failed', note: 'Claude Code introuvable' }),
      ],
    });
    render(CrashBand);
    expect(screen.getByTestId('crash-band')).toHaveTextContent(
      'Elle s’était déjà arrêtée peu après la reprise précédente : rien n’est reparti seul.',
    );
    expect(screen.getAllByTestId('crash-agent')[1]).toHaveTextContent('reprise échouée');
    expect(screen.getAllByTestId('crash-agent')[1]).toHaveTextContent('Claude Code introuvable');
    await userEvent.click(screen.getAllByTestId('crash-resume')[0]);
    await userEvent.click(screen.getByTestId('crash-resume-all'));
    expect(backend.called('crash_resume')).toEqual([
      { cmd: 'crash_resume', args: { agent: 'a1' } },
      { cmd: 'crash_resume', args: { agent: null } },
    ]);
  });

  it('says the setting is off, in English too', () => {
    fakeBackend();
    setLang('en');
    app.crash = notice({ auto: false, cause: { kind: 'panic', message: 'index out of bounds' }, agents: [agent({ state: 'manual' })] });
    render(CrashBand);
    const band = screen.getByTestId('crash-band');
    expect(band).toHaveTextContent(/Escouade stopped abruptly on .* at /);
    expect(band).toHaveTextContent('Internal error: index out of bounds');
    expect(band).toHaveTextContent('Automatic resume is off in the agents’ settings: nothing went on by itself.');
    expect(screen.getByTestId('crash-resume')).toHaveTextContent('Resume');
  });

  it('stays until closed, then forgets it in the core too', async () => {
    const backend = fakeBackend();
    app.crash = notice({ agents: [] });
    render(CrashBand);
    expect(screen.getByTestId('crash-band')).toHaveTextContent('Aucun agent n’était au travail.');
    await userEvent.click(screen.getByTestId('crash-close'));
    await waitFor(() => expect(screen.queryByTestId('crash-band')).toBeNull());
    expect(backend.called('dismiss_crash')).toHaveLength(1);
    expect(app.crash).toBeNull();
  });

  it('follows the core’s pushes', () => {
    fakeBackend();
    render(CrashBand);
    emit({ type: 'crash', notice: notice() });
    expect(app.crash?.agents).toHaveLength(1);
    emit({ type: 'crash', notice: null });
    expect(app.crash).toBeNull();
  });
});
