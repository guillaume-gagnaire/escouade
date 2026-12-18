import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { agent, CLAUDE_ENGINE, board, fakeBackend, gitInfo, project, pullRequest, resetApp, SETTINGS, ticket } from '../test/ipc';
import { conversationOf } from './conversations.svelte';
import { buffers } from './editor/buffers.svelte';
import { viewUnsaved } from './vscode/unsaved.svelte';
import { navHistory } from './editor/history';
import { recentFiles } from './editor/quick-open';
import { fileSearches } from './editor/search.svelte';
import { trees } from './editor/trees.svelte';
import { locale, setLang } from './i18n';
import { app } from './state.svelte';
import { onboarding } from './onboarding.svelte';
// Loaded with this file, not at the first use in a test: under load, Vite transforms a module the first time in more
// than the 15 s of a test (ESC-650).
import { closeTerminal } from './term-actions';
import { settingsForm } from './settings.svelte';
import type { CodeHost, InitialState, LaunchState, Ticket, UiEvent } from './types';

/** Starts the app against a fake backend and returns a function pushing backend events. */
async function start(over: Partial<InitialState> = {}, handlers: Record<string, (args: any) => unknown> = {}) {
  let channel: { onmessage: (e: UiEvent) => void } | null = null;
  const initial: InitialState = {
    projects: [project(), project({ id: 'p2', name: 'studio-web' })],
    agents: [agent(), agent({ id: 'a2', name: 'tests-e2e', createdAt: 2 }), agent({ id: 'b1', projectId: 'p2', name: 'landing' })],
    ui: { activeProject: 'p1', view: 'project', selectedAgent: {} },
    settings: SETTINGS,
    usage: { todayCost: 0, accounts: [], current: { claude: 'principal' } },
    git: {},
    shells: [],
    terminals: [],
    tickets: [],
    claudeFound: true,
    version: '0.1.0',
    models: [],
    engines: [CLAUDE_ENGINE],
    ...over,
  };
  const backend = fakeBackend({
    subscribe: (args: any) => {
      channel = args.channel;
      return initial;
    },
    get_conversation: () => [],
    ...handlers,
  });
  await app.init();
  return { backend, emit: (e: UiEvent) => channel!.onmessage(e) };
}

describe('AppState', () => {
  it('selects the first agent of the active project by default', async () => {
    await start();
    expect(app.project?.id).toBe('p1');
    expect(app.projectAgents.map((a) => a.id)).toEqual(['a1', 'a2']);
    expect(app.agent?.id).toBe('a1');
  });

  it('without an agent chosen keeps the oldest one, not the first drawn (which moves with what waits)', async () => {
    await start({
      agents: [agent(), agent({ id: 'a2', name: 'tests-e2e', createdAt: 2 })],
      projects: [project()],
    });
    expect(app.agent?.id).toBe('a1');
    app.agents.a2.status = 'waiting';
    expect(app.projectAgents[0].id).toBe('a2');
    expect(app.agent?.id).toBe('a1');
  });

  it('falls back to the first project when the saved one is gone', async () => {
    await start({ ui: { activeProject: 'deleted', view: 'project', selectedAgent: {} } });
    expect(app.project?.id).toBe('p1');
  });

  it('knows which model each alias runs, from the start and as Claude Code reports it', async () => {
    const { emit } = await start({ models: [{ value: 'sonnet', resolvedModel: 'claude-sonnet-5' }] });
    expect(app.models).toEqual([{ value: 'sonnet', resolvedModel: 'claude-sonnet-5' }]);
    emit({ type: 'models', models: [{ value: 'sonnet', resolvedModel: 'claude-sonnet-5-5' }] });
    expect(app.models).toEqual([{ value: 'sonnet', resolvedModel: 'claude-sonnet-5-5' }]);
  });

  it('knows what the claude of each account told of its models, from the start and as it tells it again', async () => {
    const haiku45 = { value: 'haiku', resolvedModel: 'claude-haiku-4-5-20251001' };
    const { emit } = await start({ accountModels: { pro: { version: '2.1.292', models: [haiku45] } } });
    expect(app.accountModels.pro.version).toBe('2.1.292');
    const told = { version: '2.1.302', models: [{ value: 'haiku', resolvedModel: 'claude-haiku-5-5', supportsAutoMode: true }] };
    emit({ type: 'accountModels', account: 'principal', models: told });
    expect(app.accountModels).toEqual({ pro: { version: '2.1.292', models: [haiku45] }, principal: told });
  });

  it('writes the interface in the language the backend says, from the start and as it changes', async () => {
    const { emit } = await start({ lang: { ui: 'en', system: 'fr', claude: 'fr' } });
    expect(locale.ui).toBe('en');
    expect(document.documentElement.lang).toBe('en');
    expect(app.lang).toEqual({ ui: 'en', system: 'fr', claude: 'fr' });
    // Saved in the settings: the window follows at once, without reloading.
    emit({ type: 'language', lang: { ui: 'fr', system: 'fr', claude: 'en' } });
    expect(locale.ui).toBe('fr');
    expect(document.documentElement.lang).toBe('fr');
    expect(app.lang).toEqual({ ui: 'fr', system: 'fr', claude: 'en' });
  });

  it('keeps what the running Claude processes use', async () => {
    const { emit } = await start();
    const resources = { instances: 1, memory: 300, cpu: 4.5, agents: [{ id: 'a1', memory: 300, cpu: 4.5 }] };
    emit({ type: 'resources', resources });
    expect(app.resources).toEqual(resources);
  });

  describe('the output of a worktree’s setup', () => {
    const lines = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, i) => `ligne ${from + i}`);

    it('starts from what the backend kept, takes each line once, and keeps the last 500', async () => {
      const { emit } = await start({
        agents: [agent({ setup: '1/2 · npm ci' })],
        setupOutput: { a1: { step: 0, total: 2, lines: ['ligne 1', 'ligne 2'] } },
      });
      expect(app.setupOutput.a1).toEqual({ step: 0, total: 2, lines: ['ligne 1', 'ligne 2'] });
      // Sent again (written while the window opened), then new.
      emit({ type: 'setupOutput', agentId: 'a1', step: 0, total: 2, lines: ['ligne 2'] });
      emit({ type: 'setupOutput', agentId: 'a1', step: 0, total: 4, lines: ['ligne 2', 'ligne 3', 'ligne 4'] });
      expect(app.setupOutput.a1).toEqual({ step: 0, total: 4, lines: lines(1, 4) });
      emit({ type: 'setupOutput', agentId: 'a1', step: 0, total: 600, lines: lines(5, 600) });
      expect(app.setupOutput.a1.lines).toEqual(lines(101, 600));
      expect(app.setupOutput.a1.total).toBe(600);
    });

    it('forgets the lines of a step once the next starts, and all of them once the setup is over', async () => {
      const { emit } = await start({ agents: [agent({ setup: '1/2 · npm ci' })] });
      expect(app.setupOutput).toEqual({});
      emit({ type: 'setupOutput', agentId: 'a1', step: 0, total: 1, lines: ['added 3 packages'] });
      emit({ type: 'agent', agent: agent({ setup: '2/2 · npm run gen' }) });
      emit({ type: 'setupOutput', agentId: 'a1', step: 1, total: 0, lines: [] });
      expect(app.setupOutput.a1).toEqual({ step: 1, total: 0, lines: [] });
      emit({ type: 'setupOutput', agentId: 'a1', step: 1, total: 1, lines: ['généré'] });
      expect(app.setupOutput.a1.lines).toEqual(['généré']);
      // Another update of the agent, its setup still under way: kept.
      emit({ type: 'agent', agent: agent({ setup: '2/2 · npm run gen', status: 'idle' }) });
      expect(app.setupOutput.a1.lines).toEqual(['généré']);
      emit({ type: 'agent', agent: agent({ setup: null }) });
      expect(app.setupOutput.a1).toBeUndefined();
      // A setup started again begins from nothing.
      emit({ type: 'setupOutput', agentId: 'a1', step: 0, total: 0, lines: [] });
      emit({ type: 'setupOutput', agentId: 'a1', step: 0, total: 1, lines: ['encore'] });
      expect(app.setupOutput.a1.lines).toEqual(['encore']);
      emit({ type: 'agentRemoved', id: 'a1', projectId: 'p1' });
      expect(app.setupOutput.a1).toBeUndefined();
    });
  });

  it('applies agent upserts and removals from the backend', async () => {
    const { emit } = await start();
    emit({ type: 'agent', agent: agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, status: 'waiting' }) });
    expect(app.agents.a2.status).toBe('waiting');
    emit({ type: 'agentRemoved', id: 'a2', projectId: 'p1' });
    expect(app.projectAgents.map((a) => a.id)).toEqual(['a1']);
    expect(app.agents.a2).toBeUndefined();
  });

  it('lets other modules forget what they hold of a removed agent, while it is still known', async () => {
    const { emit } = await start();
    const seen: [string, boolean][] = [];
    const off = app.onAgentRemoved((id) => seen.push([id, !!app.agents[id]]));
    emit({ type: 'agentRemoved', id: 'a2', projectId: 'p1' });
    expect(seen).toEqual([['a2', true]]);
    expect(app.agents.a2).toBeUndefined();
    off();
    emit({ type: 'agentRemoved', id: 'b1', projectId: 'p2' });
    expect(seen).toHaveLength(1);
  });

  it('forgets a removed agent even when a module fails to, and runs a hook once however often it is registered', async () => {
    const { emit } = await start();
    const seen: string[] = [];
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    const boom = () => {
      throw new Error('boom');
    };
    const note = (id: string) => seen.push(id);
    const offs = [app.onAgentRemoved(boom), app.onAgentRemoved(note), app.onAgentRemoved(note)];
    try {
      emit({ type: 'agentRemoved', id: 'a2', projectId: 'p1' });
      expect(app.agents.a2).toBeUndefined();
      expect(app.projectAgents.map((a) => a.id)).toEqual(['a1']);
      expect(seen).toEqual(['a2']);
      expect(error).toHaveBeenCalled();
    } finally {
      for (const off of offs) off();
    }
    emit({ type: 'agentRemoved', id: 'b1', projectId: 'p2' });
    expect(seen).toEqual(['a2']);
  });

  it('tells other modules when an agent’s launch recipe changes, and not on its other updates', async () => {
    const { emit } = await start();
    const seen: string[] = [];
    const off = app.onRecipeChanged((id) => seen.push(id));
    const recipe = { prepare: [], processes: [{ name: 'web', command: 'node web.js', dir: '', env: {}, url: '' }], open: '' };
    emit({ type: 'agent', agent: agent({ tokens: 5 }) });
    expect(seen).toEqual([]);
    emit({ type: 'agent', agent: agent({ recipe }) });
    expect(seen).toEqual(['a1']);
    // The same recipe again, in a new object.
    emit({ type: 'agent', agent: agent({ recipe: structuredClone(recipe), tokens: 9 }) });
    expect(seen).toEqual(['a1']);
    emit({ type: 'agent', agent: agent({ recipe: { ...recipe, open: 'http://localhost:4100' } }) });
    expect(seen).toEqual(['a1', 'a1']);
    // A new agent has no launches yet.
    emit({ type: 'agent', agent: agent({ id: 'a9', recipe }) });
    expect(seen).toEqual(['a1', 'a1']);
    off();
    emit({ type: 'agent', agent: agent() });
    expect(seen).toEqual(['a1', 'a1']);
  });

  it('tells other modules once when a ticket goes "Terminé", with its agent', async () => {
    const { emit } = await start({ tickets: [ticket({ column: 'review', agentId: 'a1' })] });
    const seen: string[] = [];
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    const offs = [
      app.onTicketDone(() => {
        throw new Error('boom');
      }),
      app.onTicketDone((id) => seen.push(id)),
    ];
    try {
      emit({ type: 'ticket', ticket: ticket({ column: 'review', agentId: 'a1', step: 'Merge…' }) });
      expect(seen).toEqual([]);
      emit({ type: 'ticket', ticket: ticket({ column: 'done', agentId: 'a1' }) });
      // A hook that fails neither stops the others nor the ticket's update.
      expect(seen).toEqual(['a1']);
      expect(app.tickets.t1.column).toBe('done');
      expect(error).toHaveBeenCalled();
      // Updated again once done (its agent's cost): already told.
      emit({ type: 'ticket', ticket: ticket({ column: 'done', agentId: 'a1', cost: 2 }) });
      expect(seen).toEqual(['a1']);
      // Done with no agent: nothing to tell.
      emit({ type: 'ticket', ticket: ticket({ id: 't2', column: 'review', agentId: null }) });
      emit({ type: 'ticket', ticket: ticket({ id: 't2', column: 'done', agentId: null }) });
      expect(seen).toEqual(['a1']);
    } finally {
      for (const off of offs) off();
    }
    emit({ type: 'ticket', ticket: ticket({ id: 't3', column: 'review', agentId: 'a2' }) });
    emit({ type: 'ticket', ticket: ticket({ id: 't3', column: 'done', agentId: 'a2' }) });
    expect(seen).toEqual(['a1']);
  });

  it('finds the launch on screen among the project’s commands, then among the steps of its agents’ recipes', async () => {
    const run = { id: 'c1', name: 'Front', command: 'npm run dev', shell: 'pwsh', cwd: '' };
    const recipe = {
      prepare: [],
      processes: [{ name: 'web', command: 'node serveur.js', dir: '', env: {}, url: '' }],
      open: '',
    };
    await start({
      projects: [project({ runCommands: [run] })],
      agents: [agent({ recipe })],
      shells: [{ id: 'pwsh', label: 'PowerShell 7', path: 'pwsh.exe' }],
    });
    expect(app.runCommand).toBeNull();
    app.selectLaunch('c1');
    expect(app.runCommand?.command).toBe('npm run dev');
    app.selectLaunch('test:a1:run:0');
    expect(app.runCommand).toEqual({ id: 'test:a1:run:0', name: 'web', command: 'node serveur.js', shell: 'pwsh', cwd: '' });
    // A step its recipe no longer has opens nothing.
    app.selectLaunch('test:a1:run:3');
    expect(app.runCommand).toBeNull();
    app.selectLaunch(null);
    expect(app.runCommand).toBeNull();
  });

  it('routes conversation ops to the loaded conversation', async () => {
    const { emit } = await start();
    const c = conversationOf('a1');
    await new Promise((r) => setTimeout(r));
    emit({
      type: 'conv',
      agentId: 'a1',
      ops: [{ op: 'append', item: { kind: 'user', id: 'u1', text: 'Salut', images: 0, ts: 1, queued: false } }],
    });
    expect(c.items.map((i) => i.id)).toEqual(['u1']);
  });

  it('lets go of the conversations out of sight for 10 minutes, never those of the agents at work or waiting', async () => {
    vi.useFakeTimers();
    try {
      await start({
        agents: [
          agent({ id: 'out-done' }),
          agent({ id: 'out-running', status: 'running' }),
          // Each status on its own (a pending request always comes with « waiting »).
          agent({ id: 'out-waiting', status: 'waiting', pending: [] }),
        ],
      });
      const convs = ['out-done', 'out-running', 'out-waiting'].map((id) => conversationOf(id));
      // Each shown, then left.
      for (const c of convs) c.show()();
      await vi.waitFor(() => expect(convs.every((c) => c.loaded)).toBe(true));
      vi.advanceTimersByTime(9 * 60_000);
      expect(convs.map((c) => c.loaded)).toEqual([true, true, true]);
      vi.advanceTimersByTime(2 * 60_000);
      expect(convs.map((c) => c.loaded)).toEqual([false, true, true]);
      vi.advanceTimersByTime(60 * 60_000);
      expect(convs.map((c) => c.loaded)).toEqual([false, true, true]);
    } finally {
      vi.useRealTimers();
    }
  });

  it('only bumps the files refresh tick for the active project', async () => {
    const { emit } = await start();
    const before = app.gitTick;
    const git = gitInfo({ modified: 1, total: 1, upstream: 'origin/main', behind: 2, hasRemote: true });
    emit({ type: 'git', projectId: 'p2', git });
    expect(app.gitTick).toBe(before);
    expect(app.git.p2.total).toBe(1);
    expect(app.git.p2.behind).toBe(2);
    emit({ type: 'git', projectId: 'p1', git });
    expect(app.gitTick).toBe(before + 1);
  });

  it('reads the code host again when a remote comes or goes, the plugins or the accounts change (ESC-390)', async () => {
    let host: CodeHost | null = null;
    const { emit, backend } = await start({}, { project_code_host: () => host });
    const reads = () => backend.called('project_code_host').length;
    await app.readCodeHost('p1');
    expect(app.codeHosts.p1).toBeNull();
    // `git remote add` in a terminal: the project has a remote now, its host is read again.
    emit({ type: 'git', projectId: 'p1', git: gitInfo({ hasRemote: false }) });
    expect(reads()).toBe(1);
    host = { kind: 'github', name: 'GitHub', word: 'PR', pullRequests: true, deployments: true };
    emit({ type: 'git', projectId: 'p1', git: gitInfo({ hasRemote: true }) });
    await vi.waitFor(() => expect(app.codeHosts.p1).toEqual(host));
    // The same git again: no read.
    emit({ type: 'git', projectId: 'p1', git: gitInfo({ hasRemote: true }) });
    expect(reads()).toBe(2);
    // A plugin switched off: read again, its views closed.
    app.openPrs('p1');
    app.envView.p1 = true;
    expect(app.prsOn).toBe(true);
    host = null;
    emit({ type: 'codeHosts' });
    await vi.waitFor(() => expect(app.prsOn).toBe(false));
    expect(app.envView.p1).toBe(false);
    // A project never read is not read for it.
    expect(backend.called('project_code_host').every((c) => c.args.projectId === 'p1')).toBe(true);
  });

  it('focuses the agent a notification was clicked for', async () => {
    const { emit, backend } = await start();
    app.openStats();
    emit({ type: 'focus', projectId: 'p2', agentId: 'b1' });
    expect(app.ui.view).toBe('project');
    expect(app.project?.id).toBe('p2');
    expect(app.agent?.id).toBe('b1');
    await new Promise((r) => setTimeout(r, 300));
    expect(backend.called('set_ui').at(-1)?.args.ui).toMatchObject({ activeProject: 'p2', selectedAgent: { p2: 'b1' } });
  });

  it('restores the saved screen layout, classic by default', async () => {
    await start();
    expect(app.split).toBe(false);
    await start({ ui: { activeProject: 'p1', view: 'project', selectedAgent: {}, layout: 'split' } });
    expect(app.split).toBe(true);
  });

  it('toggles the screen layout and saves it', async () => {
    const { backend } = await start();
    app.toggleLayout();
    expect(app.split).toBe(true);
    await new Promise((r) => setTimeout(r, 300));
    expect(backend.called('set_ui').at(-1)?.args.ui).toMatchObject({ layout: 'split' });
    app.toggleLayout();
    expect(app.split).toBe(false);
  });

  it('opens « Vue d’ensemble » over the project or the statistics, and goes back to the one it covered', async () => {
    const { backend } = await start();
    app.toggleOverview();
    expect(app.ui.view).toBe('overview');
    // No project on screen behind it: its board is not shown.
    app.openBoard('p1');
    app.openOverview();
    expect(app.boardOn).toBe(false);
    app.toggleOverview();
    expect(app.ui.view).toBe('project');
    expect(app.boardOn).toBe(true);
    app.openStats();
    app.openOverview();
    app.closeOverview();
    expect(app.ui.view).toBe('stats');
    // Closed, it stays closed.
    app.closeOverview();
    expect(app.ui.view).toBe('stats');
    app.openOverview();
    await new Promise((r) => setTimeout(r, 300));
    expect(backend.called('set_ui').at(-1)?.args.ui).toMatchObject({ view: 'overview' });
  });

  it('goes back to the project from « Vue d’ensemble » restored at start-up', async () => {
    await start({ ui: { activeProject: 'p1', view: 'overview', selectedAgent: {} } });
    expect(app.ui.view).toBe('overview');
    app.closeOverview();
    expect(app.ui.view).toBe('project');
  });

  it('cycles through the cards of the waiting agents across projects (Ctrl+J), the conversations open staying', async () => {
    const { emit } = await start();
    // a1 is the one open: a waiting agent would lead the list, and be the open one by default.
    app.ui.selectedAgent.p1 = 'a1';
    emit({ type: 'agent', agent: agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, status: 'waiting', lastActivity: 5 }) });
    emit({ type: 'agent', agent: agent({ id: 'b1', projectId: 'p2', name: 'landing', status: 'waiting', lastActivity: 9 }) });
    app.nextWaiting();
    expect(app.cardFocus.id).toBe('a2');
    expect(app.agent?.id).toBe('a1');
    app.nextWaiting();
    expect(app.cardFocus.id).toBe('b1');
    expect(app.project?.id).toBe('p2');
    expect(app.ui.selectedAgent.p2).toBeUndefined();
    app.nextWaiting();
    expect(app.cardFocus.id).toBe('a2');
    expect(app.project?.id).toBe('p1');
    expect(app.agent?.id).toBe('a1');
  });

  it('gives the focus to the card of the waiting agent, not to a message field: its question is answered there', async () => {
    const { emit } = await start();
    emit({ type: 'agent', agent: agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, status: 'waiting', pending: ['req-1'] }) });
    app.openBoard('p1');
    const focus = app.focusComposer;
    const n = app.cardFocus.n;
    app.nextWaiting();
    expect(app.cardFocus).toEqual({ id: 'a2', n: n + 1 });
    expect(app.focusComposer).toBe(focus);
    // The list of the agents is shown again, where the card is.
    expect(app.boardOn).toBe(false);
  });

  it('flags an agent that asks, finishes or fails out of sight until it is seen', async () => {
    const { emit } = await start();
    // a1 is the one open: a waiting agent would lead the list, and be the open one by default.
    app.ui.selectedAgent.p1 = 'a1';
    const focus = vi.spyOn(document, 'hasFocus').mockReturnValue(true);
    // b1 (another project) finishes, a2 (not selected) asks: both need a look.
    emit({ type: 'agent', agent: agent({ id: 'b1', projectId: 'p2', name: 'landing', status: 'running' }) });
    emit({ type: 'agent', agent: agent({ id: 'b1', projectId: 'p2', name: 'landing', status: 'done' }) });
    emit({ type: 'agent', agent: agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, status: 'waiting' }) });
    expect(app.attention).toEqual({ b1: true, a2: true });
    expect(app.attentionIn('p2').map((a) => a.id)).toEqual(['b1']);
    // The agent on screen, window in front, is never flagged.
    emit({ type: 'agent', agent: agent({ status: 'running' }) });
    emit({ type: 'agent', agent: agent({ status: 'done' }) });
    expect(app.attention.a1).toBeUndefined();
    // Shown: seen.
    app.selectAgent('b1');
    app.markSeen();
    expect(app.attention).toEqual({ a2: true });
    // Answered from elsewhere (claude.ai): nothing left to look at.
    emit({ type: 'agent', agent: agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, status: 'running' }) });
    expect(app.attention).toEqual({});
    focus.mockRestore();
  });

  it('flags the agent on screen when the window is in the background, until it comes back', async () => {
    const { emit } = await start();
    const focus = vi.spyOn(document, 'hasFocus').mockReturnValue(false);
    emit({ type: 'agent', agent: agent({ status: 'running' }) });
    emit({ type: 'agent', agent: agent({ status: 'waiting' }) });
    expect(app.attention).toEqual({ a1: true });
    app.markSeen();
    expect(app.attention).toEqual({ a1: true });
    focus.mockReturnValue(true);
    app.markSeen();
    expect(app.attention).toEqual({});
    focus.mockRestore();
  });

  it('tells a deletion an agent asks for once, by a toast whose « Voir » opens its dialog, never a dialog by itself', async () => {
    const { emit } = await start();
    const asked = { deleteAsk: { by: 'a1', at: 5, worktree: null } };
    emit({ type: 'agent', agent: agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, ...asked }) });
    expect(app.modal).toBeNull();
    expect(app.toasts.map((t) => t.text)).toEqual(["L'agent « refacto-auth » demande de supprimer l'agent « tests-e2e »."]);
    // The same ask again (the agent updated): no other toast.
    emit({ type: 'agent', agent: agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, status: 'running', ...asked }) });
    expect(app.toasts).toHaveLength(1);
    // It waits for the user, as a question does: counted, and reached by Ctrl+J.
    app.nextWaiting();
    expect(app.cardFocus.id).toBe('a2');
    // « Voir » opens the dialog, unless another one is open (what is typed there is not lost).
    app.modal = { kind: 'convSearch' };
    app.toasts[0].action!.onClick();
    expect(app.modal).toEqual({ kind: 'convSearch' });
    app.modal = null;
    app.toasts[0].action!.onClick();
    expect(app.modal).toEqual({ kind: 'deleteAgent', agentId: 'a2' });
  });

  it('shows a deletion asked before a reload on its card, without a toast', async () => {
    app.toasts = [];
    app.modal = null;
    await start({
      agents: [agent(), agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, deleteAsk: { by: 'a1', at: 5, worktree: false } })],
    });
    expect(app.toasts).toEqual([]);
    expect(app.modal).toBeNull();
    expect(app.deleteAskOf(app.agents.a2)).toEqual({ by: 'a1', at: 5, worktree: false, name: 'refacto-auth' });
  });

  it('takes an agent opened under the editor as seen, the editor staying open over it', async () => {
    const { emit } = await start();
    app.ui.selectedAgent.p1 = 'a1';
    emit({ type: 'agent', agent: agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, status: 'running' }) });
    emit({ type: 'agent', agent: agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, status: 'waiting' }) });
    expect(app.attention).toEqual({ a2: true });
    await app.openEditor({ source: 'project' });
    app.selectAgent('a2');
    expect(app.editorOn).toBe(true);
    app.markSeen();
    expect(app.attention).toEqual({});
  });

  it('goes to an agent that finished out of sight with Ctrl+J', async () => {
    const { emit } = await start();
    emit({ type: 'agent', agent: agent({ id: 'b1', projectId: 'p2', name: 'landing', status: 'running' }) });
    emit({ type: 'agent', agent: agent({ id: 'b1', projectId: 'p2', name: 'landing', status: 'done' }) });
    app.nextWaiting();
    expect(app.cardFocus.id).toBe('b1');
  });

  it('turns backend errors into error toasts', async () => {
    await start();
    const out = await app.run(Promise.reject('Le dossier C:\\x n’existe plus'));
    expect(out).toBeUndefined();
    expect(app.toasts.at(-1)).toMatchObject({ kind: 'error', text: 'Le dossier C:\\x n’existe plus' });
  });
});

describe('AppState start-up', () => {
  it('keeps backend events received while the initial snapshot was loading', async () => {
    let channel: { onmessage: (e: UiEvent) => void } | null = null;
    let release!: (s: InitialState) => void;
    fakeBackend({
      subscribe: (args: any) => {
        channel = args.channel;
        return new Promise<InitialState>((r) => (release = r));
      },
    });
    const init = app.init();
    await new Promise((r) => setTimeout(r));
    // The agent started working before the (older) snapshot reached the UI.
    channel!.onmessage({ type: 'agent', agent: agent({ status: 'running', tokens: 500 }) });
    release({
      projects: [project()],
      agents: [agent({ status: 'done', tokens: 100 })],
      ui: { activeProject: 'p1', view: 'project', selectedAgent: {} },
      settings: SETTINGS,
      usage: { todayCost: 0, accounts: [], current: { claude: 'principal' } },
      git: {},
      shells: [],
      terminals: [],
      tickets: [],
      claudeFound: true,
      version: '0.1.0',
      models: [],
      engines: [CLAUDE_ENGINE],
    });
    await init;
    expect(app.agents.a1).toMatchObject({ status: 'running', tokens: 500 });
  });

  it('tells of the update installed since the last start, its notes a click away', async () => {
    resetApp();
    await start({ installed: { version: '1.6.0', notes: '- Mises à jour silencieuses' } });
    const toast = app.toasts.at(-1)!;
    expect(toast).toMatchObject({ text: 'Escouade 1.6.0 est installée.', kind: 'ok' });
    expect(toast.action?.label).toBe('Voir les nouveautés');
    toast.action!.onClick();
    expect(app.modal).toEqual({ kind: 'notes', version: '1.6.0', notes: '- Mises à jour silencieuses' });
  });

  it('asks about the usage statistics at the first start, and only until answered', async () => {
    resetApp();
    await start({ settings: { ...SETTINGS, telemetry: null } });
    expect(app.modal).toEqual({ kind: 'telemetry' });
    for (const telemetry of [true, false]) {
      resetApp();
      await start({ settings: { ...SETTINGS, telemetry } });
      expect(app.modal).toBeNull();
    }
  });

  it('opens the first launch on a new installation, and asks nothing else beside it (ESC-504)', async () => {
    const journey = {
      open: true,
      trigger: 'first' as const,
      steps: [{ id: 'harness' as const, status: 'todo' as const }],
      resumeAt: 'harness' as const,
      started: true,
      finished: false,
      askTelemetryAgain: false,
      demo: '',
    };
    resetApp();
    await start({ settings: { ...SETTINGS, agentMode: '', telemetry: null, nameAsked: false }, onboarding: journey });
    expect(onboarding.shown).toBe(true);
    expect(onboarding.at).toBe('harness');
    // Neither the mode, nor the statistics, nor the name for the team (choice O8) in windows of their own.
    expect(app.modal).toBeNull();
    onboarding.shown = false;
    // Ended with the statistics passed: asked once more, the core told so.
    resetApp();
    const backend: string[] = [];
    await start(
      {
        settings: { ...SETTINGS, telemetry: null },
        onboarding: { ...journey, open: false, trigger: null, finished: true, askTelemetryAgain: true },
      },
      { onboarding_act: (a) => backend.push(a.act.kind) },
    );
    expect(app.modal).toEqual({ kind: 'telemetry' });
    expect(backend).toEqual(['telemetryAskedAgain']);
    expect(onboarding.shown).toBe(false);
    // Ended, and asked once more already: never again.
    resetApp();
    await start({ settings: { ...SETTINGS, telemetry: null }, onboarding: { ...journey, open: false, trigger: null, finished: true } });
    expect(app.modal).toBeNull();
  });

  it('says nothing of an update when none was installed', async () => {
    resetApp();
    await start({ installed: null });
    expect(app.toasts).toEqual([]);
    expect(app.failedUpdate).toBeNull();
  });

  // ESC-290: the page's process ended on a project; the backend loaded the page again on none.
  it('comes back after a crash on another project, and offers the one it crashed on without opening it', async () => {
    resetApp();
    await start({
      ui: { activeProject: null, view: 'project', selectedAgent: { p1: 'a2' } },
      pageCrash: { projectId: 'p1', agentId: 'a2' },
    });
    expect(app.project?.id).toBe('p2');
    expect(app.toasts).toHaveLength(1);
    const toast = app.toasts[0];
    expect(toast.text).toBe('L’interface s’est arrêtée en affichant « demo-api » : elle a été rechargée sans ce projet.');
    expect(toast.action?.label).toBe('Rouvrir');
    toast.action!.onClick();
    expect(app.project?.id).toBe('p1');
    expect(app.agent?.id).toBe('a2');
  });

  it('says the interface stopped when it showed no project', async () => {
    resetApp();
    await start({ pageCrash: { projectId: null, agentId: null } });
    expect(app.toasts.map((t) => t.text)).toEqual(['L’interface s’est arrêtée : elle a été rechargée.']);
    expect(app.toasts[0].action).toBeUndefined();
  });

  it('knows the version that did not install at the last try', async () => {
    resetApp();
    await start({ failedUpdate: '1.6.0' });
    expect(app.failedUpdate).toBe('1.6.0');
  });

  it('tells of an update that did not install while the app ran, with a way to try again', async () => {
    resetApp();
    const { emit } = await start();
    app.update = { version: '1.6.0', notes: '', ready: true };
    emit({ type: 'updateFailed', version: '1.6.0' });
    expect(app.failedUpdate).toBe('1.6.0');
    const toast = app.toasts.at(-1)!;
    expect(toast).toMatchObject({ text: 'La mise à jour vers 1.6.0 n’a pas pu s’installer.', kind: 'error' });
    expect(toast.action?.label).toBe('Réessayer');
    toast.action!.onClick();
    expect(app.modal).toEqual({ kind: 'update' });
  });

  it('adds nothing to the update’s window, which says why its restart failed', async () => {
    resetApp();
    const { emit } = await start();
    app.update = { version: '1.6.0', notes: '', ready: true };
    app.modal = { kind: 'update' };
    emit({ type: 'updateFailed', version: '1.6.0' });
    expect(app.failedUpdate).toBe('1.6.0');
    expect(app.toasts).toEqual([]);
  });

  it('opens no update’s window over another dialog from « Réessayer »: what is typed there stays, the offer comes back', async () => {
    resetApp();
    const { emit } = await start();
    app.update = { version: '1.6.0', notes: '', ready: true };
    emit({ type: 'updateFailed', version: '1.6.0' });
    const commit = { kind: 'commit', projectId: 'p1', agentId: null } as const;
    app.modal = commit;
    app.toasts.at(-1)!.action!.onClick();
    expect(app.modal).toEqual(commit);
    const again = app.toasts.at(-1)!;
    expect(again).toMatchObject({ text: 'La mise à jour vers 1.6.0 n’a pas pu s’installer.', kind: 'error' });
    expect(again.action?.label).toBe('Réessayer');
    app.modal = null;
    again.action!.onClick();
    expect(app.modal).toEqual({ kind: 'update' });
  });

  it('opens no empty dialog from « Réessayer » once the update is no longer ready, and says so', async () => {
    resetApp();
    const { emit } = await start();
    app.update = { version: '1.6.0', notes: '', ready: true };
    emit({ type: 'updateFailed', version: '1.6.0' });
    const toast = app.toasts.at(-1)!;
    // Withdrawn, or its download failed again: the window has nothing to show.
    app.update = null;
    toast.action!.onClick();
    expect(app.modal).toBeNull();
    expect(app.toasts.at(-1)).toMatchObject({
      text: 'La mise à jour vers 1.6.0 n’est plus prête : Escouade te la proposera de nouveau une fois téléchargée.',
      kind: 'info',
    });
    expect(app.toasts.at(-1)?.action).toBeUndefined();
  });

  it('shows the notes of the update installed over no other dialog', async () => {
    resetApp();
    await start({ installed: { version: '1.6.0', notes: '- Mises à jour silencieuses' } });
    const commit = { kind: 'commit', projectId: 'p1', agentId: null } as const;
    app.modal = commit;
    app.toasts.at(-1)!.action!.onClick();
    expect(app.modal).toEqual(commit);
    const again = app.toasts.at(-1)!;
    expect(again).toMatchObject({ text: 'Escouade 1.6.0 est installée.', kind: 'ok' });
    app.modal = null;
    again.action!.onClick();
    expect(app.modal).toEqual({ kind: 'notes', version: '1.6.0', notes: '- Mises à jour silencieuses' });
  });

  it('follows the automatic restart the backend plans, and calls off', async () => {
    resetApp();
    const { emit } = await start({ restartAt: 1_000 });
    expect(app.restartAt).toBe(1_000);
    emit({ type: 'updateRestart', at: null });
    expect(app.restartAt).toBeNull();
    emit({ type: 'updateRestart', at: 2_000 });
    expect(app.restartAt).toBe(2_000);
  });
});

describe('AppState launch commands', () => {
  const running = (over: Partial<LaunchState> = {}): LaunchState => ({
    status: 'running',
    ptyId: 't9',
    name: 'Front',
    stopping: false,
    code: null,
    startedAt: 1,
    ...over,
  });

  it('marks a command that exits with an error as crashed, and says so', async () => {
    const { emit } = await start();
    app.launches.c1 = running();
    emit({ type: 'terminalExit', id: 't9', code: 2 });
    expect(app.launches.c1).toMatchObject({ status: 'crashed', code: 2, ptyId: null });
    expect(app.toasts.at(-1)).toMatchObject({ kind: 'error', text: expect.stringContaining('Front') });
  });

  it('offers the log of a command that crashed, in its project, whichever is shown', async () => {
    const { emit } = await start({
      projects: [
        project(),
        project({
          id: 'p2',
          name: 'studio-web',
          runCommands: [{ id: 'w1', name: 'Worker', command: 'node w.js', shell: 'pwsh', cwd: '' }],
        }),
      ],
    });
    app.launches.w1 = running({ name: 'Worker' });
    emit({ type: 'terminalExit', id: 't9', code: 1 });
    const toast = app.toasts.at(-1)!;
    expect(toast).toMatchObject({ kind: 'error', text: "« Worker » s'est arrêté en erreur (code 1)" });
    expect(toast.action?.label).toBe('Voir le log');
    toast.action!.onClick();
    expect(app.ui).toMatchObject({ activeProject: 'p2', view: 'project' });
    expect(app.selectedLaunch.p2).toBe('w1');
  });

  it('offers the log of a launch run in an agent’s worktree, in the agent’s project', async () => {
    const { emit } = await start();
    app.ui.view = 'stats';
    app.launches['wt:b1:c1'] = running({ name: 'Front · landing' });
    emit({ type: 'terminalExit', id: 't9', code: 3 });
    app.toasts.at(-1)!.action!.onClick();
    expect(app.ui).toMatchObject({ activeProject: 'p2', view: 'project' });
    expect(app.selectedLaunch.p2).toBe('wt:b1:c1');
  });

  it('does not call a stopped or finished command a crash', async () => {
    const { emit } = await start();
    app.launches.c1 = running({ stopping: true });
    app.launches.c2 = running({ ptyId: 't10', name: 'Build' });
    const toasts = app.toasts.length;
    emit({ type: 'terminalExit', id: 't9', code: 1 });
    emit({ type: 'terminalExit', id: 't10', code: 0 });
    expect(app.launches.c1.status).toBe('stopped');
    expect(app.launches.c2).toMatchObject({ status: 'done', code: 0 });
    expect(app.toasts.length).toBe(toasts);
  });

  it('shows one thing at a time in the main area: an agent, a terminal or a launch command', async () => {
    await start();
    app.selectLaunch('c1');
    expect(app.selectedLaunch.p1).toBe('c1');
    app.selectTerm('t1');
    expect(app.selectedLaunch.p1).toBeNull();
    app.selectLaunch('c1');
    expect(app.selectedTerm.p1).toBeNull();
    app.selectAgent('a1');
    expect(app.selectedLaunch.p1).toBeNull();
  });
});

describe('editor', () => {
  const wt = { path: 'C:\\code\\demo-api\\.claude\\worktrees\\wt', branch: 'escouade/wt', baseBranch: 'main' };
  beforeEach(() => {
    resetApp({ agents: [agent(), agent({ id: 'a2', name: 'wt', createdAt: 2, worktree: wt })] });
  });

  it('opens on a source and a file with its folders unfolded, and reopens as it was left', async () => {
    fakeBackend();
    await app.openEditor({ source: 'a2', path: 'src/a/x.ts' });
    expect(app.editorOn).toBe(true);
    expect(app.editor.p1.source).toBe('a2');
    expect(app.editor.p1.places.a2).toEqual({ open: ['src/a/x.ts'], active: 'src/a/x.ts', expanded: { src: true, 'src/a': true } });
    app.closeEditor();
    expect(app.editorOn).toBe(false);
    await app.openEditor({ source: 'a2' });
    expect(app.editor.p1.places.a2.open).toEqual(['src/a/x.ts']);
  });

  it('unfolds a folder with the ones above it, folds it alone, and folds them all', async () => {
    fakeBackend();
    await app.openEditor({ source: 'project' });
    const place = () => app.editor.p1.places.project;
    // A row `src/lib/editor` stands for its three folders: they all open with it.
    app.toggleEditorDir('p1', 'project', 'src/lib/editor');
    expect(place().expanded).toEqual({ src: true, 'src/lib': true, 'src/lib/editor': true });
    app.toggleEditorDir('p1', 'project', 'src/lib/editor');
    expect(place().expanded).toEqual({ src: true, 'src/lib': true, 'src/lib/editor': false });
    app.toggleEditorDir('p1', 'project', 'constructor');
    expect(place().expanded.constructor).toBe(true);
    app.expandEditorDir('p1', 'project', 'docs/api');
    expect(place().expanded).toMatchObject({ docs: true, 'docs/api': true });
    app.expandEditorDir('p1', 'project', '');
    expect(Object.hasOwn(place().expanded, '')).toBe(false);
    app.collapseEditorDirs('p1', 'project');
    expect(place().expanded).toEqual({});
  });

  it('does not count the editor as open behind the statistics', async () => {
    fakeBackend();
    await app.openEditor({ source: 'project', path: 'a.ts' });
    app.ui.view = 'stats';
    expect(app.editorOn).toBe(false);
    app.ui.view = 'project';
    expect(app.editorOn).toBe(true);
  });

  it('opens an absolute path from its source root, at a line', async () => {
    fakeBackend({ fs_tree: () => ({ root: 'C:/code/demo-api/.claude/worktrees/wt', files: [], truncated: false }) });
    await app.openEditor({ source: 'a2', abs: 'C:\\code\\demo-api\\.claude\\worktrees\\wt\\src\\x.ts', line: 12 });
    expect(app.editor.p1.places.a2.active).toBe('src/x.ts');
    expect(app.editor.p1.reveal).toMatchObject({ path: 'src/x.ts', line: 12 });
  });

  it('asks for the column too, when given', async () => {
    fakeBackend();
    await app.openEditor({ source: 'project', path: 'src/x.ts', line: 12, col: 7 });
    const seq = app.editor.p1.reveal!.seq;
    expect(app.editor.p1.reveal).toEqual({ path: 'src/x.ts', line: 12, col: 7, seq });
    await app.openEditor({ source: 'project', path: 'src/x.ts', line: 3 });
    expect(app.editor.p1.reveal).toEqual({ path: 'src/x.ts', line: 3, seq: seq + 1 });
  });

  it.each([
    ['a Windows file of another folder', 'C:\\Users\\guill\\.claude\\plans\\plan.md'],
    ['a rooted file', '/tmp/notes.md'],
    ['a file of a sibling folder', 'C:\\code\\demo-api-old\\x.ts'],
    ['a file beside the folder, through ..', 'C:\\code\\demo-api\\..\\other\\x.ts'],
  ])('does not open %s, and says it is outside the folder', async (_, abs) => {
    fakeBackend({ fs_tree: () => ({ root: 'C:/code/demo-api', files: [], truncated: false }) });
    await app.openEditor({ source: 'project', path: 'a.ts' });
    app.closeEditor();
    const before = JSON.parse(JSON.stringify(app.editor.p1));
    await app.openEditor({ source: 'project', abs, line: 4 });
    expect(JSON.parse(JSON.stringify(app.editor.p1))).toEqual(before);
    expect(app.editorOn).toBe(false);
    expect(app.toasts.at(-1)).toMatchObject({ kind: 'info', text: expect.stringMatching(/ est en dehors du dossier du projet\.$/) });
  });

  it.each([
    ['the project', 'project', 'C:/Users/RUNNER~1/demo-api', 'C:\\code\\demo-api\\src\\x.ts'],
    ['an agent’s worktree', 'a2', 'D:/real/demo-api/.claude/worktrees/wt', 'C:\\code\\demo-api\\.claude\\worktrees\\wt\\src\\x.ts'],
  ])('opens a link into %s spelled from its folder when git spells the root otherwise', async (_, source, root, abs) => {
    fakeBackend({ fs_tree: () => ({ root, files: ['src/x.ts'], truncated: false }) });
    await app.openEditor({ source, abs, line: 2 });
    expect(app.editor.p1.places[source]?.active).toBe('src/x.ts');
    expect(app.toasts).toEqual([]);
  });

  it('opens a link spelled in another case on the tree’s file, not in a second tab', async () => {
    fakeBackend({ fs_tree: () => ({ root: 'C:/code/demo-api', files: ['src/app.ts', 'lib/util.ts', 'lib/Util.ts'], truncated: false }) });
    await app.openEditor({ source: 'project', path: 'src/app.ts' });
    await app.openEditor({ source: 'project', abs: 'C:\\code\\demo-api\\src\\App.ts', line: 1 });
    expect(app.editor.p1.places.project).toMatchObject({ open: ['src/app.ts'], active: 'src/app.ts' });
    expect(app.editor.p1.reveal).toMatchObject({ path: 'src/app.ts' });
    // Both spellings in the tree (a case-sensitive disk): the one linked.
    await app.openEditor({ source: 'project', abs: 'C:\\code\\demo-api\\lib\\Util.ts' });
    expect(app.editor.p1.places.project.active).toBe('lib/Util.ts');
  });

  it('names the agent, not the project, for a file outside an agent’s folder', async () => {
    fakeBackend({ fs_tree: () => ({ root: 'C:/code/demo-api/.claude/worktrees/wt', files: [], truncated: false }) });
    await app.openEditor({ source: 'a2', abs: 'C:\\code\\demo-api\\src\\x.ts' });
    expect(app.toasts.at(-1)?.text).toBe('x.ts est en dehors du dossier de cet agent.');
    expect(app.editor.p1).toBeUndefined();
  });

  it('closes a tab and shows the last one left', async () => {
    fakeBackend();
    await app.openEditor({ source: 'project', path: 'a.ts' });
    await app.openEditor({ source: 'project', path: 'b.ts' });
    app.closeEditorTab('p1', 'project', 'b.ts');
    expect(app.editor.p1.places.project).toMatchObject({ open: ['a.ts'], active: 'a.ts' });
  });

  it('moves the tabs, open folders, history and recent files of a folder renamed, its unsaved changes kept', async () => {
    fakeBackend({ fs_read: (a: any) => ({ kind: 'text', text: a.path, size: 1, hash: 'h1', eol: 'lf', bom: false }), fs_base: () => null });
    await app.openEditor({ source: 'project', path: 'src/a.ts' });
    await app.openEditor({ source: 'project', path: 'README.md' });
    await app.openEditor({ source: 'a2', path: 'src/a.ts' });
    await app.openEditor({ source: 'project', path: 'src/lib/x.ts', line: 4 });
    await app.openEditor({ source: 'project' });
    const key = (await buffers.open('p1', 'project', 'src/lib/x.ts')).key;
    buffers.edit(key, 'mine');
    navHistory.push({ projectId: 'p1', source: 'project', path: 'src/a.ts', line: 2, col: 1 });
    app.renameEditorPath('p1', 'project', 'src', 'source');
    expect(app.editor.p1.places.project).toEqual({
      open: ['source/a.ts', 'README.md', 'source/lib/x.ts'],
      active: 'source/lib/x.ts',
      expanded: { source: true, 'source/lib': true },
    });
    expect(app.editor.p1.reveal).toMatchObject({ path: 'source/lib/x.ts', line: 4 });
    expect(buffers.all['p1|project|source/lib/x.ts']).toMatchObject({ text: 'mine' });
    expect(recentFiles.list('p1', 'project')).toEqual(['source/lib/x.ts', 'README.md', 'source/a.ts']);
    const here = { projectId: 'p1', source: 'project', path: 'README.md', line: 1, col: 1 };
    expect(navHistory.back(here, () => true)).toMatchObject({ path: 'source/a.ts', line: 2 });
    // The other source has its own files.
    expect(app.editor.p1.places.a2.open).toEqual(['src/a.ts']);
  });

  it('keeps one tab when a file is renamed to the path of a tab left open', async () => {
    fakeBackend();
    await app.openEditor({ source: 'project', path: 'gone.ts' });
    await app.openEditor({ source: 'project', path: 'a.ts' });
    app.renameEditorPath('p1', 'project', 'a.ts', 'gone.ts');
    expect(app.editor.p1.places.project).toMatchObject({ open: ['gone.ts'], active: 'gone.ts' });
  });

  it('leaves the tabs as they were when a rename would take the place of an unsaved file', async () => {
    fakeBackend({ fs_read: () => ({ kind: 'text', text: 'x', size: 1, hash: 'h1', eol: 'lf', bom: false }), fs_base: () => null });
    await app.openEditor({ source: 'project', path: 'gone.ts' });
    await app.openEditor({ source: 'project', path: 'a.ts' });
    buffers.edit((await buffers.open('p1', 'project', 'gone.ts')).key, 'mine');
    expect(() => app.renameEditorPath('p1', 'project', 'a.ts', 'gone.ts')).toThrow('est ouvert avec des modifications non enregistrées');
    expect(app.editor.p1.places.project).toMatchObject({ open: ['gone.ts', 'a.ts'], active: 'a.ts' });
  });

  it('closes the tabs of a folder deleted, unsaved ones given up included, and shows the last one left', async () => {
    fakeBackend({ fs_read: () => ({ kind: 'text', text: 'x', size: 1, hash: 'h1', eol: 'lf', bom: false }), fs_base: () => null });
    for (const p of ['README.md', 'src/a.ts', 'src2/b.ts', 'src/lib/x.ts']) await app.openEditor({ source: 'project', path: p });
    const key = (await buffers.open('p1', 'project', 'src/lib/x.ts')).key;
    buffers.edit(key, 'mine');
    app.closeEditorPath('p1', 'project', 'src', new Map([[key, 'mine']]));
    expect(app.editor.p1.places.project).toEqual({ open: ['README.md', 'src2/b.ts'], active: 'src2/b.ts', expanded: { src2: true } });
    expect(buffers.all[key]).toBeUndefined();
  });

  it('keeps the tab of a file deleted with changes the user did not give up, and shows it', async () => {
    fakeBackend({ fs_read: () => ({ kind: 'text', text: 'x', size: 1, hash: 'h1', eol: 'lf', bom: false }), fs_base: () => null });
    for (const p of ['README.md', 'src/lib/x.ts', 'src/a.ts']) await app.openEditor({ source: 'project', path: p });
    const key = (await buffers.open('p1', 'project', 'src/lib/x.ts')).key;
    buffers.edit(key, 'typed while it was deleted');
    app.closeEditorPath('p1', 'project', 'src');
    expect(app.editor.p1.places.project).toMatchObject({ open: ['README.md', 'src/lib/x.ts'], active: 'src/lib/x.ts' });
    expect(buffers.all[key].text).toBe('typed while it was deleted');
  });

  it('follows the agent picked in the sidebar, and gives way to a terminal or a launch', async () => {
    fakeBackend();
    await app.openEditor({ source: 'project' });
    app.selectAgent('a2');
    expect(app.editor.p1.source).toBe('a2');
    app.selectAgent('a1');
    expect(app.editor.p1.source).toBe('project');
    expect(app.editorOn).toBe(true);
    app.selectTerm('t1');
    expect(app.editorOn).toBe(false);
  });

  it('does not count a conversation hidden by the editor as seen', async () => {
    fakeBackend();
    vi.spyOn(document, 'hasFocus').mockReturnValue(true);
    app.ui.selectedAgent.p1 = 'a1';
    await app.openEditor({ source: 'project' });
    app.markSeen();
    app.attention = { a1: true };
    app.markSeen();
    expect(app.attention).toEqual({ a1: true });
    app.closeEditor();
    app.markSeen();
    expect(app.attention).toEqual({});
    vi.restoreAllMocks();
  });

  it('gives way to a launch command picked in the sidebar', async () => {
    resetApp({
      projects: [project({ runCommands: [{ id: 'c1', name: 'Front', command: 'x', shell: 'pwsh', cwd: '' }] })],
      agents: [agent()],
    });
    fakeBackend();
    await app.openEditor({ source: 'project' });
    expect(app.editorOn).toBe(true);
    app.selectLaunch('c1');
    expect(app.editorOn).toBe(false);
    expect(app.runCommand?.id).toBe('c1');
  });

  it('still opens the file when the state was read while the tree of its source was loading', async () => {
    let release!: () => void;
    const gate = new Promise<void>((r) => (release = r));
    fakeBackend({
      fs_tree: async () => {
        await gate;
        return { root: 'C:/code/demo-api/.claude/worktrees/wt', files: [], truncated: false };
      },
    });
    await app.openEditor({ source: 'project', path: 'a.ts' });
    app.closeEditor();
    const read = app.editor.p1;
    const opening = app.openEditor({ source: 'a2', abs: 'C:\\code\\demo-api\\.claude\\worktrees\\wt\\src\\x.ts', line: 3 });
    // The file is not resolved yet, and may turn out to be outside the folder: nothing shows until it is.
    expect([read.on, read.source, read.places.a2, read.reveal?.path]).toEqual([false, 'project', undefined, 'a.ts']);
    release();
    await opening;
    expect([read.on, read.source, read.places.a2.active]).toEqual([true, 'a2', 'src/x.ts']);
    expect(app.editor.p1.places.a2.active).toBe('src/x.ts');
    expect(app.editor.p1.places.a2.open).toEqual(['src/x.ts']);
    expect(app.editor.p1.places.a2.expanded).toEqual({ src: true });
    expect(app.editor.p1.reveal).toMatchObject({ path: 'src/x.ts', line: 3 });
  });
});

describe('editor and the agent a notification or Ctrl+J brings up', () => {
  beforeEach(() => resetApp());

  it('closes the editor of the project when a notification is clicked, to show the agent', async () => {
    const { emit } = await start();
    await app.openEditor({ source: 'project' });
    expect(app.editorOn).toBe(true);
    emit({ type: 'focus', projectId: 'p1', agentId: 'a2' });
    expect(app.editorOn).toBe(false);
    expect(app.agent?.id).toBe('a2');
  });

  it('keeps the editor when Ctrl+J gives the focus to the card of the next agent waiting, beside it', async () => {
    const { emit } = await start();
    emit({ type: 'agent', agent: agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, status: 'waiting' }) });
    await app.openEditor({ source: 'project' });
    expect(app.editorOn).toBe(true);
    app.nextWaiting();
    expect(app.cardFocus.id).toBe('a2');
    expect(app.editorOn).toBe(true);
  });

  it('closes the editor of the project for a new agent, to show its conversation, and keeps its source', async () => {
    const wt = { path: 'C:\\code\\demo-api\\.claude\\worktrees\\a9', branch: 'escouade/a9', baseBranch: 'main' };
    await start({}, { create_agent: () => agent({ id: 'a9', name: 'agent-3', createdAt: 9, worktree: wt }) });
    await app.openEditor({ source: 'project', path: 'a.ts' });
    const focus = app.focusComposer;
    await app.newAgent('p1');
    expect(app.agent?.id).toBe('a9');
    expect(app.editorOn).toBe(false);
    expect(app.focusComposer).toBe(focus + 1);
    expect(app.editor.p1).toMatchObject({ source: 'project', places: { project: { active: 'a.ts' } } });
  });

  it('keeps the editor open when an agent is picked in the sidebar', async () => {
    await start();
    await app.openEditor({ source: 'project' });
    app.selectAgent('a2');
    expect(app.editorOn).toBe(true);
  });
});

describe('editor of a removed agent or project', () => {
  const wt = { path: 'C:\\code\\demo-api\\.claude\\worktrees\\wt', branch: 'escouade/wt', baseBranch: 'main' };
  const files = {
    fs_tree: () => ({ root: 'C:/code/demo-api', files: ['x.ts'], truncated: false }),
    fs_read: () => ({ kind: 'text', text: 'a\n', size: 2, hash: 'h1', eol: 'lf', bom: false }),
    fs_base: () => null,
    set_unsaved: () => null,
  };
  beforeEach(() => resetApp());

  it('forgets the files and tabs of a deleted agent’s worktree, and shows the project instead', async () => {
    const { emit, backend } = await start({ agents: [agent(), agent({ id: 'a2', name: 'wt', createdAt: 2, worktree: wt })] }, files);
    await app.openEditor({ source: 'project', path: 'x.ts' });
    await app.openEditor({ source: 'a2', path: 'x.ts', line: 3 });
    await trees.load('p1', 'a2');
    const mine = (await buffers.open('p1', 'a2', 'x.ts')).key;
    const kept = (await buffers.open('p1', 'project', 'x.ts')).key;
    buffers.edit(mine, 'mine\n');
    buffers.edit(kept, 'kept\n');
    expect(backend.called('set_unsaved').at(-1)?.args).toEqual({ count: 2 });
    emit({ type: 'agentRemoved', id: 'a2', projectId: 'p1' });
    expect(buffers.all[mine]).toBeUndefined();
    expect(buffers.all[kept]?.text).toBe('kept\n');
    expect(backend.called('set_unsaved').at(-1)?.args).toEqual({ count: 1 });
    expect(trees.get('p1', 'a2')).toBeUndefined();
    expect(app.editor.p1).toMatchObject({ on: true, source: 'project', reveal: null });
    expect(app.editor.p1.places.a2).toBeUndefined();
    expect(app.editor.p1.places.project.active).toBe('x.ts');
  });

  it('keeps the editor on its source when another agent is deleted', async () => {
    const { emit } = await start({ agents: [agent(), agent({ id: 'a2', name: 'wt', createdAt: 2, worktree: wt })] }, files);
    await app.openEditor({ source: 'a2', path: 'x.ts' });
    emit({ type: 'agentRemoved', id: 'a1', projectId: 'p1' });
    expect(app.editor.p1.source).toBe('a2');
    expect(app.editor.p1.places.a2.active).toBe('x.ts');
  });

  /** An editor on the worktree of `a2`, ticket `t1`'s agent, with a file edited there and one in the project. */
  async function ticketEditor(b: ReturnType<typeof board>) {
    const started = await start(
      {
        projects: [project({ board: b }), project({ id: 'p2', name: 'studio-web' })],
        agents: [agent(), agent({ id: 'a2', name: 'wt', createdAt: 2, worktree: wt })],
        tickets: [ticket({ column: 'review', agentId: 'a2' })],
      },
      files,
    );
    await app.openEditor({ source: 'a2', path: 'x.ts' });
    await trees.load('p1', 'a2');
    const mine = (await buffers.open('p1', 'a2', 'x.ts')).key;
    buffers.edit(mine, 'mine\n');
    return { ...started, mine };
  }

  it('forgets the worktree files of a ticket that goes "Terminé" by a merge removing its worktree', async () => {
    const { emit, mine } = await ticketEditor(board({ action: 'merge', cleanup: true }));
    emit({ type: 'ticket', ticket: ticket({ column: 'review', agentId: 'a2', step: 'Merge…' }) });
    expect(buffers.all[mine]).toBeDefined();
    emit({ type: 'ticket', ticket: ticket({ column: 'done', agentId: 'a2' }) });
    expect(buffers.all[mine]).toBeUndefined();
    expect(trees.get('p1', 'a2')).toBeUndefined();
    expect(app.editor.p1).toMatchObject({ source: 'project' });
    expect(app.editor.p1.places.a2).toBeUndefined();
  });

  it.each([
    ['a pull request', board({ action: 'pr', cleanup: true })],
    ['a push', board({ action: 'push', cleanup: true })],
    ['no cleanup', board({ action: 'merge', cleanup: false })],
    ['the ticket left as it is', board({ action: 'keep', cleanup: true })],
  ])('keeps the worktree files of a ticket that goes "Terminé" by %s', async (_, b) => {
    const { emit, mine } = await ticketEditor(b);
    emit({ type: 'ticket', ticket: ticket({ column: 'done', agentId: 'a2' }) });
    expect(buffers.all[mine]?.text).toBe('mine\n');
    expect(trees.get('p1', 'a2')).toBeDefined();
    expect(app.editor.p1).toMatchObject({ source: 'a2' });
  });

  it('remembers the files opened last in each source, for « Ouvrir un fichier »', async () => {
    fakeBackend();
    await app.openEditor({ source: 'project', path: 'a.ts' });
    await app.openEditor({ source: 'project', path: 'b.ts', line: 3 });
    await app.openEditor({ source: 'project', path: 'a.ts' });
    await app.openEditor({ source: 'a2', path: 'c.ts' });
    // No file: the editor opens, nothing is remembered.
    await app.openEditor({ source: 'project' });
    expect(recentFiles.list('p1', 'project')).toEqual(['a.ts', 'b.ts']);
    expect(recentFiles.list('p1', 'a2')).toEqual(['c.ts']);
  });

  it('forgets them with the worktree of a deleted agent, and with a closed project', async () => {
    const { emit } = await start({ agents: [agent(), agent({ id: 'a2', name: 'wt', createdAt: 2, worktree: wt })] }, files);
    await app.openEditor({ source: 'a2', path: 'x.ts' });
    await app.openEditor({ source: 'project', path: 'y.ts' });
    await app.openEditor({ projectId: 'p2', source: 'project', path: 'z.ts' });
    emit({ type: 'agentRemoved', id: 'a2', projectId: 'p1' });
    expect(recentFiles.list('p1', 'a2')).toEqual([]);
    expect(recentFiles.list('p1', 'project')).toEqual(['y.ts']);
    app.forgetProject('p2');
    expect(recentFiles.list('p2', 'project')).toEqual([]);
  });

  it('forgets the editor of a closed project, its unsaved files included', async () => {
    const { backend } = await start({}, files);
    app.selectProject('p2');
    await app.openEditor({ projectId: 'p2', source: 'project', path: 'x.ts' });
    await trees.load('p2', 'project');
    const gone = (await buffers.open('p2', 'project', 'x.ts')).key;
    const kept = (await buffers.open('p1', 'project', 'x.ts')).key;
    buffers.edit(gone, 'mine\n');
    buffers.edit(kept, 'kept\n');
    const search = fileSearches.of('p2');
    app.forgetProject('p2');
    expect(app.projects.map((p) => p.id)).toEqual(['p1']);
    expect(app.ui.activeProject).toBe('p1');
    expect(app.editor.p2).toBeUndefined();
    expect(buffers.all[gone]).toBeUndefined();
    expect(buffers.all[kept]?.text).toBe('kept\n');
    expect(trees.get('p2', 'project')).toBeUndefined();
    expect(fileSearches.of('p2')).not.toBe(search);
    expect(backend.called('set_unsaved').at(-1)?.args).toEqual({ count: 1 });
  });
});

describe('workspace', () => {
  beforeEach(() => resetApp({ projects: [project({ id: 'p1' }), project({ id: 'p2', name: 'Autre' })] }));

  it('opens in place of the board, the pull requests and the editor', () => {
    app.openBoard('p1');
    app.openWorkspace('p1');
    expect(app.workspaceOn).toBe(true);
    expect(app.boardOn).toBe(false);
    expect(app.prsOn).toBe(false);
    expect(app.editorOn).toBe(false);
    expect(app.panesOn).toBe(false);
  });

  it('gives the answer keys up on the canvas: several cards may wait at once', () => {
    resetApp({ projects: [project({ id: 'p1' })], agents: [agent({ id: 'a1', projectId: 'p1' })] });
    expect(app.keysFor('a1')).toBe(true);
    app.openWorkspace('p1');
    expect(app.keysFor('a1')).toBe(false);
  });

  it('is closed by the other views', () => {
    app.openWorkspace('p1');
    app.openPrs('p1');
    expect(app.workspaceOn).toBe(false);
  });

  it('closes and gives back the view underneath', () => {
    app.openWorkspace('p1');
    app.closeWorkspace('p1');
    expect(app.workspaceOn).toBe(false);
    expect(app.ui.view).toBe('project');
  });

  it('leaves the view under it as it was: « Quitter » goes back to it', async () => {
    const back = [
      [() => app.openBoard('p1'), () => app.boardOn],
      [() => app.openPrs('p1'), () => app.prsOn],
      [() => app.selectTerm('t1'), () => app.selectedTerm.p1 === 't1'],
      [() => app.selectLaunch('c1'), () => app.selectedLaunch.p1 === 'c1'],
      [() => app.selectPage('k1'), () => app.selectedPage.p1 === 'k1'],
    ] as const;
    for (const [open, on] of back) {
      open();
      app.openWorkspace('p1');
      expect(app.workspaceOn).toBe(true);
      app.closeWorkspace('p1');
      expect(on()).toBe(true);
    }
    fakeBackend();
    await app.openEditor({ projectId: 'p1', source: 'project', path: 'a.ts' });
    app.openWorkspace('p1');
    expect(app.editorOn).toBe(false);
    app.closeWorkspace('p1');
    expect(app.editorOn).toBe(true);
  });

  it('gives way to an agent, a terminal, a launch or a page picked in the sidebar', () => {
    resetApp({ projects: [project({ id: 'p1' })], agents: [agent({ id: 'a1', projectId: 'p1' })] });
    app.openWorkspace('p1');
    app.selectAgent('a1');
    expect(app.workspaceOn).toBe(false);
    for (const pick of [() => app.selectTerm('t1'), () => app.selectLaunch('c1'), () => app.selectPage('k1')]) {
      app.openWorkspace('p1');
      pick();
      expect(app.workspaceOn).toBe(false);
    }
  });

  it('hides the agent under it: nothing is shown alone, no agent is seen', () => {
    resetApp({ projects: [project({ id: 'p1' })], agents: [agent({ id: 'a1', projectId: 'p1' })] });
    app.selectAgent('a1');
    app.openWorkspace('p1');
    expect(app.agentShown).toBeNull();
    expect(app.singleItem).toBeNull();
  });

  it('is per project', () => {
    app.openWorkspace('p1');
    app.selectProject('p2');
    expect(app.workspaceOn).toBe(false);
    app.selectProject('p1');
    expect(app.workspaceOn).toBe(true);
  });

  describe('of every project, from « Vue d’ensemble »', () => {
    it('opens over the overview and goes back to it', () => {
      app.selectProject('p1');
      app.openOverviewCanvas();
      expect(app.ui.view).toBe('overview');
      expect(app.overviewCanvasOn).toBe(true);
      expect(app.workspaceOn).toBe(false);
      app.closeOverviewCanvas();
      expect(app.overviewCanvasOn).toBe(false);
      expect(app.ui.view).toBe('overview');
    });

    it('gives the answer keys up, as the canvas of a project', () => {
      resetApp({ projects: [project({ id: 'p1' })], agents: [agent({ id: 'a1', projectId: 'p1' })] });
      app.openOverviewCanvas();
      expect(app.keysFor('a1')).toBe(false);
    });

    it('is closed by the other views: the overview opens again on its list', () => {
      resetApp({ projects: [project({ id: 'p1' })], agents: [agent({ id: 'a1', projectId: 'p1' })] });
      app.openOverviewCanvas();
      app.selectAgent('a1');
      expect(app.overviewCanvasOn).toBe(false);
      app.openOverview();
      expect(app.overviewCanvasOn).toBe(false);
    });
  });
});

describe('board', () => {
  beforeEach(() => resetApp());

  it('keeps the tickets of every project and follows their events', async () => {
    const { emit } = await start({ tickets: [ticket()] });
    expect(app.tickets.t1.key).toBe('DEM-1');
    emit({ type: 'ticket', ticket: ticket({ id: 't2', key: 'DEM-2' }) });
    expect(Object.keys(app.tickets)).toEqual(['t1', 't2']);
    emit({ type: 'ticketRemoved', id: 't1', projectId: 'p1' });
    expect(Object.keys(app.tickets)).toEqual(['t2']);
    emit({ type: 'project', project: project({ board: board({ prefix: 'DEM' }) }) });
    expect(app.projects[0].board.prefix).toBe('DEM');
    expect(app.reviewCount('p1')).toBe(0);
    emit({ type: 'ticket', ticket: ticket({ id: 't2', column: 'review' }) });
    expect(app.reviewCount('p1')).toBe(1);
  });

  it('knows the external accounts from the start, and says what the automatic import brought', async () => {
    const accounts = [{ service: 'jira' as const, id: 'jira', connected: true, label: '@ada' }];
    const { emit } = await start({ accounts });
    expect(app.accounts).toEqual(accounts);
    emit({ type: 'toast', text: '2 tickets importés depuis GitHub dans demo' });
    expect(app.toasts.at(-1)).toMatchObject({ text: '2 tickets importés depuis GitHub dans demo', kind: 'info' });
    // An older backend sends none.
    await start();
    expect(app.accounts).toEqual([]);
  });

  it('says a plugin of the seed a gesture installed, and has the plugins read again (ESC-373)', async () => {
    const { emit } = await start();
    const before = app.pluginsSeeded;
    emit({ type: 'pluginSeeded', id: 'dev.escouade.codex', text: 'Plugin Codex installé' });
    expect(app.toasts.at(-1)).toMatchObject({ text: 'Plugin Codex installé', kind: 'ok' });
    expect(app.pluginsSeeded).toBe(before + 1);
  });

  it('tells a device of the server gone of itself, with the devices born of it that stay (ESC-971)', async () => {
    const { emit } = await start();
    emit({ type: 'deviceLeft', device: 'd2', name: 'Vieux portable', kept: ['Tablette', 'Portable'] });
    const told = app.toasts.at(-1);
    expect(told?.text).toBe(
      'Vieux portable s’est retiré de lui-même de ce serveur. 2 appareils appairés depuis lui restent : Tablette, Portable.',
    );
    expect(told?.action?.label).toBe('Retirer ce qui est né de lui');
  });

  it('has the plugins read again, without a toast, when plugins updated by themselves (ESC-700)', async () => {
    const { emit } = await start();
    const before = app.pluginsSeeded;
    const toasts = app.toasts.length;
    emit({ type: 'pluginsAutoUpdated' });
    expect(app.pluginsSeeded).toBe(before + 1);
    expect(app.toasts.length).toBe(toasts);
  });

  it('knows why a board starts nothing, from the start and as the backend tells it', async () => {
    const unborn = "main n'a encore aucun commit — aucun ticket ne démarre";
    const { emit } = await start({ boardIssues: { p1: unborn } });
    expect(app.boardIssues).toEqual({ p1: unborn });
    const missing = 'Branche cible release introuvable — aucun ticket ne démarre';
    emit({ type: 'boardIssue', projectId: 'p2', issue: missing });
    emit({ type: 'boardIssue', projectId: 'p1', issue: null });
    expect(app.boardIssues).toEqual({ p2: missing });
    // A closed project takes its board's issue with it.
    app.forgetProject('p2');
    expect(app.boardIssues).toEqual({});
  });

  it('knows why the autopilot is paused, from the start and as the backend tells it', async () => {
    const pause = { reason: 'limit' as const, pct: null, until: 5 };
    const { emit } = await start({ autopilotPause: pause });
    expect(app.autopilotPause).toEqual(pause);
    const week = { reason: 'window' as const, minutes: 10080, pct: 96, until: 9 };
    emit({ type: 'autopilotPause', pause: week });
    expect(app.autopilotPause).toEqual(week);
    emit({ type: 'autopilotPause', pause: null });
    expect(app.autopilotPause).toBeNull();
    // An older backend sends none.
    app.autopilotPause = pause;
    await start();
    expect(app.autopilotPause).toBeNull();
  });

  it('knows why the projects that prefer an account wait for it, from the start and as the backend tells it', async () => {
    const mine = { reason: 'window' as const, minutes: 300, pct: 100, until: 7, accounts: ['pro'] };
    const { emit } = await start({ projectPauses: { p1: mine } });
    expect(app.projectPauses).toEqual({ p1: mine });
    // Told with the other pause, each time: what it no longer names is over.
    emit({ type: 'autopilotPause', pause: null, projects: { p2: mine } });
    expect(app.projectPauses).toEqual({ p2: mine });
    emit({ type: 'autopilotPause', pause: null });
    expect(app.projectPauses).toEqual({});
    // An older backend sends none.
    app.projectPauses = { p1: mine };
    await start();
    expect(app.projectPauses).toEqual({});
  });

  it('forgets the exit of a terminal the window killed itself, whether it came before or comes after', async () => {
    const { emit } = await start();
    // Killed, its exit comes after.
    app.dropExit('t1');
    emit({ type: 'terminalExit', id: 't1', code: 1 });
    expect('t1' in app.exitedTerms).toBe(false);
    // The exit came first.
    emit({ type: 'terminalExit', id: 't2', code: 0 });
    expect(app.exitedTerms.t2).toBe(0);
    app.dropExit('t2');
    expect('t2' in app.exitedTerms).toBe(false);
    // Only once, and only for it: the others are kept.
    emit({ type: 'terminalExit', id: 't1', code: 1 });
    emit({ type: 'terminalExit', id: 't3', code: null });
    expect(app.exitedTerms).toEqual({ t1: 1, t3: null });
  });

  it('knows whether the settings’ path to Claude Code is found, apart from whether the current account’s Claude Code is', async () => {
    await start({ claudeFound: true, claudePathFound: false });
    expect([app.claudeFound, app.claudePathFound]).toEqual([true, false]);
    // An older backend says one thing only.
    await start({ claudeFound: false, claudePathFound: undefined });
    expect([app.claudeFound, app.claudePathFound]).toEqual([false, false]);
  });

  it('starts without tickets when the snapshot has none', async () => {
    resetApp({ tickets: [ticket()] });
    await start({ tickets: undefined });
    expect(app.tickets).toEqual({});
  });

  it('counts only the tickets "À tester" of the project asked for', async () => {
    await start({
      tickets: [
        ticket({ id: 't1', column: 'review' }),
        ticket({ id: 't2', column: 'review' }),
        ticket({ id: 't3', column: 'doing' }),
        ticket({ id: 't4', projectId: 'p2', column: 'review' }),
      ],
    });
    expect(app.reviewCount('p1')).toBe(2);
    expect(app.reviewCount('p2')).toBe(1);
    expect(app.reviewCount('p3')).toBe(0);
  });

  it('keeps the board settings of a project it knows, and ignores those of one it does not', async () => {
    const { emit } = await start();
    emit({ type: 'project', project: project({ id: 'p2', name: 'studio-web', board: board({ action: 'pr' }) }) });
    expect(app.projects.map((p) => [p.id, p.board.action])).toEqual([
      ['p1', 'merge'],
      ['p2', 'pr'],
    ]);
    emit({ type: 'project', project: project({ id: 'p9', name: 'gone' }) });
    expect(app.projects.map((p) => p.id)).toEqual(['p1', 'p2']);
  });

  it('shows the « Pull requests » view in place of the agents until another view or an agent is picked (ESC-65)', async () => {
    await start();
    app.openPrs('p1');
    expect(app.prsOn).toBe(true);
    expect(app.agentShown).toBeNull();
    app.selectAgent('a2');
    expect(app.prsOn).toBe(false);
    app.openPrs('p1');
    app.openBoard('p1');
    expect(app.prsOn).toBe(false);
    app.openPrs('p1');
    app.selectTerm('t1');
    expect(app.prsOn).toBe(false);
    app.openPrs('p1');
    app.closePrs();
    expect(app.prsOn).toBe(false);
  });

  it('shows the board in place of the agents until an agent, a terminal, a launch or the editor is picked', async () => {
    await start();
    app.openBoard('p1');
    expect(app.boardOn).toBe(true);
    app.selectAgent('a2');
    expect(app.boardOn).toBe(false);
    app.openBoard('p1');
    app.selectTerm('t1');
    expect(app.boardOn).toBe(false);
    app.openBoard('p1');
    app.selectLaunch('c1');
    expect(app.boardOn).toBe(false);
    app.openBoard('p1');
    await app.openEditor({ source: 'project' });
    expect(app.boardOn).toBe(false);
    app.openBoard('p1');
    app.closeBoard();
    expect(app.boardOn).toBe(false);
    // Each project keeps its own.
    app.openBoard('p2');
    expect(app.ui.activeProject).toBe('p2');
    app.selectProject('p1');
    expect(app.boardOn).toBe(false);
    app.selectProject('p2');
    expect(app.boardOn).toBe(true);
  });

  it('keeps the board when no terminal or launch is picked, and hides it behind the statistics', async () => {
    await start();
    app.openBoard('p1');
    app.selectTerm(null);
    app.selectLaunch(null);
    expect(app.boardOn).toBe(true);
    app.openStats();
    expect(app.boardOn).toBe(false);
    app.selectProject('p1');
    expect(app.boardOn).toBe(true);
  });

  it('takes the place of the editor, a terminal and a launch log of the project', async () => {
    await start();
    app.selectedTerm.p1 = 't1';
    app.selectedLaunch.p1 = 'c1';
    await app.openEditor({ source: 'project', path: 'a.ts' });
    app.openBoard('p1');
    expect(app.boardOn).toBe(true);
    expect(app.editorOn).toBe(false);
    expect(app.selectedTerm.p1).toBeNull();
    expect(app.selectedLaunch.p1).toBeNull();
    // The editor keeps its tabs for when it comes back.
    expect(app.editor.p1.places.project.open).toEqual(['a.ts']);
    expect(app.agent?.id).toBe('a1');
  });

  it('does not open a board without a project', async () => {
    await start({ projects: [], agents: [] });
    app.openBoard();
    expect(app.board).toEqual({});
  });

  it('does not count a conversation hidden by the board as seen', async () => {
    await start();
    vi.spyOn(document, 'hasFocus').mockReturnValue(true);
    app.ui.selectedAgent.p1 = 'a1';
    app.openBoard('p1');
    app.attention = { a1: true };
    app.markSeen();
    expect(app.attention).toEqual({ a1: true });
    app.closeBoard();
    app.markSeen();
    expect(app.attention).toEqual({});
    vi.restoreAllMocks();
  });

  it('flags an agent that finishes while the board hides its conversation', async () => {
    const { emit } = await start();
    vi.spyOn(document, 'hasFocus').mockReturnValue(true);
    app.openBoard('p1');
    emit({ type: 'agent', agent: agent({ status: 'running' }) });
    emit({ type: 'agent', agent: agent({ status: 'done' }) });
    expect(app.attention).toEqual({ a1: true });
    vi.restoreAllMocks();
  });

  it('tells the ticket of an agent, the one it works on first', async () => {
    await start({
      tickets: [ticket({ id: 'old', agentId: 'a1', column: 'done' }), ticket({ id: 'now', agentId: 'a1', column: 'review' })],
    });
    expect(app.ticketOf('a1')?.id).toBe('now');
    expect(app.ticketOf('a2')).toBeUndefined();
  });

  it('tells the last ticket of an agent that works on none', async () => {
    await start({
      tickets: [ticket({ id: 'first', agentId: 'a1', column: 'done' }), ticket({ id: 'last', agentId: 'a1', column: 'todo' })],
    });
    expect(app.ticketOf('a1')?.id).toBe('last');
  });

  it('gives way to the agent a notification or Ctrl+J brings up, and to a new agent', async () => {
    const { emit } = await start({}, { create_agent: () => agent({ id: 'a9', name: 'agent-3', createdAt: 9 }) });
    app.openBoard('p1');
    emit({ type: 'focus', projectId: 'p1', agentId: 'a2' });
    expect(app.boardOn).toBe(false);
    expect(app.agent?.id).toBe('a2');
    app.openBoard('p1');
    emit({ type: 'agent', agent: agent({ id: 'a1', status: 'waiting', lastActivity: 5 }) });
    app.nextWaiting();
    expect(app.boardOn).toBe(false);
    expect(app.cardFocus.id).toBe('a1');
    expect(app.agent?.id).toBe('a2');
    app.openBoard('p1');
    await app.newAgent('p1');
    expect(app.boardOn).toBe(false);
    expect(app.agent?.id).toBe('a9');
  });

  it('keeps the board when a notification is clicked for a project without naming an agent', async () => {
    const { emit } = await start();
    app.openBoard('p2');
    app.selectProject('p1');
    emit({ type: 'focus', projectId: 'p2', agentId: null });
    expect(app.project?.id).toBe('p2');
    expect(app.boardOn).toBe(true);
  });

  it('forgets the board of a closed project', async () => {
    await start();
    app.openBoard('p2');
    app.forgetProject('p2');
    expect(app.board.p2).toBeUndefined();
    expect(app.ui.activeProject).toBe('p1');
    expect(app.boardOn).toBe(false);
  });

  it('opens the board a ticket notification was clicked for, and the page a pull request needs', async () => {
    const { emit, backend } = await start();
    emit({ type: 'focusBoard', projectId: 'p2' });
    expect(app.ui.activeProject).toBe('p2');
    expect(app.boardOn).toBe(true);
    emit({ type: 'openUrl', url: 'https://github.com/acme/demo/compare/main...ticket/dem-1' });
    await vi.waitFor(() => expect(backend.called('open_url')).toHaveLength(1));
    expect(backend.called('open_url')[0].args.url).toBe('https://github.com/acme/demo/compare/main...ticket/dem-1');
    expect(app.toasts).toEqual([]);
  });

  it('opens the pull requests of the project a review was asked in (ESC-68)', async () => {
    const { emit } = await start();
    emit({ type: 'focusPrs', projectId: 'p2' });
    expect(app.ui.activeProject).toBe('p2');
    expect(app.prsOn).toBe(true);
  });

  it('counts the pull requests come since the PR tab was opened, from the readings made, not Escouade’s (ESC-403)', async () => {
    const { emit, backend } = await start({
      agents: [agent({ prs: [pullRequest({ number: 7 })] })],
      tickets: [ticket({ id: 't1', projectId: 'p1', pr: { number: 8 } as Ticket['pr'] })],
    });
    emit({ type: 'prsRead', projectId: 'p1', numbers: [1, 2] });
    expect(app.prsNew('p1')).toBe(0);
    emit({ type: 'prsRead', projectId: 'p1', numbers: [1, 2, 3, 7, 8] });
    expect(app.prsNew('p1')).toBe(1);
    expect(app.prsNew('p2')).toBe(0);
    await new Promise((r) => setTimeout(r, 300));
    const saved = backend.called('set_ui').at(-1)?.args.ui.prSeen;
    expect(saved.p1).toMatchObject({ mark: 2, open: [1, 2, 3, 7, 8] });

    // A restart: what was seen comes back with the interface's state.
    app.prsOpened('p1');
    expect(app.prsNew('p1')).toBe(0);
    await new Promise((r) => setTimeout(r, 300));
    const again = await start({ ui: backend.called('set_ui').at(-1)?.args.ui });
    expect(app.ui.prSeen?.p1).toMatchObject({ mark: 8, fresh: [3] });
    again.emit({ type: 'prsRead', projectId: 'p1', numbers: [1, 2, 3, 7, 8, 9] });
    expect(app.prsNew('p1')).toBe(1);
  });

  it('a reading made while the PR tab is on screen counts nothing (ESC-403)', async () => {
    const { emit } = await start();
    emit({ type: 'prsRead', projectId: 'p1', numbers: [1] });
    app.openPrs('p1');
    emit({ type: 'prsRead', projectId: 'p1', numbers: [1, 2] });
    expect(app.prsNew('p1')).toBe(0);
    expect(app.ui.prSeen?.p1.fresh).toEqual([2]);
  });

  it('shows the board of the project of a notification even when another view is up', async () => {
    const { emit } = await start();
    app.selectAgent('a2');
    emit({ type: 'focusBoard', projectId: 'p1' });
    expect(app.boardOn).toBe(true);
    expect(app.agent?.id).toBe('a2');
  });

  it('says so when the page of a pull request does not open', async () => {
    const { emit, backend } = await start(
      {},
      {
        open_url: () => {
          throw 'Aucun navigateur';
        },
      },
    );
    emit({ type: 'openUrl', url: 'https://github.com/acme/demo/compare/main...ticket/dem-1' });
    await expect.poll(() => app.toasts.at(-1)).toMatchObject({ kind: 'error', text: expect.stringContaining('Aucun navigateur') });
    expect(backend.called('open_url')).toHaveLength(1);
  });

  it('tells whether the ticket of an agent is under way', async () => {
    await start({
      tickets: [
        ticket({ id: 't1', agentId: 'a1', column: 'doing' }),
        ticket({ id: 't2', agentId: 'a2', column: 'review' }),
        ticket({ id: 't3', agentId: 'b1', column: 'doing', blocked: 'Interrompu' }),
        ticket({ id: 't4', agentId: null, column: 'doing' }),
      ],
    });
    expect(app.ticketDoing('a1')).toBe(true);
    expect(app.ticketDoing('a2')).toBe(false);
    // A blocked ticket is still under way: the board tells about it.
    expect(app.ticketDoing('b1')).toBe(true);
    expect(app.ticketDoing('nobody')).toBe(false);
  });

  it('does not flag the agent of a ticket under way at each end of turn, but does for its questions', async () => {
    const { emit } = await start({ tickets: [ticket({ column: 'doing', agentId: 'a2' })] });
    vi.spyOn(document, 'hasFocus').mockReturnValue(false);
    emit({ type: 'agent', agent: agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, status: 'running' }) });
    emit({ type: 'agent', agent: agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, status: 'done' }) });
    expect(app.attention.a2).toBeUndefined();
    emit({ type: 'agent', agent: agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, status: 'running' }) });
    emit({ type: 'agent', agent: agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, status: 'error' }) });
    expect(app.attention.a2).toBeUndefined();
    emit({ type: 'agent', agent: agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, status: 'waiting' }) });
    expect(app.attention.a2).toBe(true);
    vi.restoreAllMocks();
  });

  it('still flags the end of a turn of an agent whose ticket is not under way', async () => {
    const { emit } = await start({ tickets: [ticket({ column: 'review', agentId: 'a2' })] });
    vi.spyOn(document, 'hasFocus').mockReturnValue(false);
    emit({ type: 'agent', agent: agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, status: 'running' }) });
    emit({ type: 'agent', agent: agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, status: 'done' }) });
    expect(app.attention.a2).toBe(true);
    // Neither does an agent without a ticket escape it.
    emit({ type: 'agent', agent: agent({ status: 'running' }) });
    emit({ type: 'agent', agent: agent({ status: 'done' }) });
    expect(app.attention.a1).toBe(true);
    vi.restoreAllMocks();
  });
});

describe('quitting with unsaved files', () => {
  it('asks before quitting, and quits once confirmed', async () => {
    const { emit, backend } = await start();
    emit({ type: 'quitRequested', unsaved: 2 });
    // As VS Code asks (ESC-464): saved first, or not.
    expect(app.modal).toMatchObject({
      kind: 'confirm',
      title: 'Quitter Escouade ?',
      confirm: 'Enregistrer et quitter',
      alt: { label: 'Quitter sans enregistrer' },
    });
    expect((app.modal as any).body).toContain('2 fichiers ne sont pas enregistrés');
    await (app.modal as any).alt.onClick();
    expect(backend.called('quit_app')).toHaveLength(1);
  });

  it('saves the files of the VS Code view before quitting, and stays when one does not save', async () => {
    const { emit, backend } = await start();
    const file = { projectId: 'p1', source: 'project', path: 'src/app.ts', uri: 'file:///c:/code/demo-api/src/app.ts' };
    let saves = 0;
    let saved = false;
    viewUnsaved.serve({ save: async () => (saves++, saved), revert: async () => {}, forget: async () => {} });
    viewUnsaved.set([file]);
    emit({ type: 'quitRequested', unsaved: 1 });
    await (app.modal as any).onConfirm(false);
    expect(saves).toBe(1);
    expect(backend.called('quit_app')).toHaveLength(0);
    expect(app.toasts.at(-1)?.text).toContain('rien n’est fermé');
    saved = true;
    await (app.modal as any).onConfirm(false);
    expect(backend.called('quit_app')).toHaveLength(1);
  });

  it('comes back, once cancelled, to the dialog it took the place of, asked twice as well', async () => {
    const { emit } = await start();
    // A commit's window, its message written (kept in it when another dialog takes its place).
    const commit = { kind: 'commit', projectId: 'p1', agentId: null, resume: { message: 'fix: à moitié', proposed: '' } } as const;
    app.modal = commit;
    emit({ type: 'quitRequested', unsaved: 1 });
    emit({ type: 'quitRequested', unsaved: 1 });
    expect(app.modal).toMatchObject({ kind: 'confirm', title: 'Quitter Escouade ?' });
    (app.modal as any).onCancel();
    expect(app.modal).toEqual(commit);
  });

  it('goes back to no dialog once cancelled when none was open', async () => {
    resetApp();
    const { emit } = await start();
    emit({ type: 'quitRequested', unsaved: 1 });
    expect((app.modal as any).onCancel).toBeUndefined();
  });

  it('brings back the update’s window only while an update is ready', async () => {
    resetApp();
    const { emit } = await start();
    app.update = { version: '1.6.0', notes: '', ready: true };
    app.modal = { kind: 'update' };
    emit({ type: 'quitRequested', unsaved: 1 });
    (app.modal as any).onCancel();
    expect(app.modal).toEqual({ kind: 'update' });
    emit({ type: 'quitRequested', unsaved: 1 });
    // Withdrawn meanwhile: its window would be an empty dialog keeping every key.
    app.update = null;
    const cancel = (app.modal as any).onCancel;
    app.modal = null;
    cancel();
    expect(app.modal).toBeNull();
  });
});

describe('the window’s own messages in English', () => {
  beforeEach(() => {
    resetApp();
    setLang('en');
  });

  it('tells of the update installed since the last start, its notes a click away', async () => {
    await start({ installed: { version: '1.7.0', notes: '- Silent updates' } });
    const toast = app.toasts.at(-1)!;
    expect(toast).toMatchObject({ text: 'Escouade 1.7.0 is installed.', kind: 'ok' });
    expect(toast.action?.label).toBe('See what’s new');
  });

  it('tells of an update that did not install, with a way to try again, and says when it is no longer ready', async () => {
    const { emit } = await start();
    app.update = { version: '1.7.0', notes: '', ready: true };
    emit({ type: 'updateFailed', version: '1.7.0' });
    const toast = app.toasts.at(-1)!;
    expect(toast).toMatchObject({ text: 'The update to 1.7.0 couldn’t be installed.', kind: 'error' });
    expect(toast.action?.label).toBe('Retry');
    app.update = null;
    toast.action!.onClick();
    expect(app.toasts.at(-1)?.text).toBe('The update to 1.7.0 isn’t ready anymore: Escouade will offer it again once it’s downloaded.');
  });

  it('asks before quitting with files unsaved, one or several', async () => {
    const { emit } = await start();
    emit({ type: 'quitRequested', unsaved: 2 });
    expect(app.modal).toMatchObject({
      kind: 'confirm',
      title: 'Quit Escouade?',
      confirm: 'Save and quit',
      alt: { label: 'Quit without saving' },
    });
    expect((app.modal as any).body).toBe('2 files in the editor aren’t saved: their changes will be lost if you don’t save them.');
    // Asked again while it asks: the same dialog, found by its title in the language of the interface.
    const first = app.modal as any;
    emit({ type: 'quitRequested', unsaved: 1 });
    expect((app.modal as any).body).toBe('1 file in the editor isn’t saved: its changes will be lost if you don’t save it.');
    expect(app.modal).not.toBe(first);
  });

  it('says a file is outside the folder it was asked from, the project’s or the agent’s', async () => {
    fakeBackend({ fs_tree: () => ({ root: 'C:/code/demo-api', files: [], truncated: false }) });
    await app.openEditor({ source: 'project', abs: 'C:\\code\\other\\x.ts' });
    expect(app.toasts.at(-1)?.text).toBe('x.ts is outside the project folder.');
    await app.openEditor({ source: 'a2', abs: 'C:\\code\\other\\y.ts' });
    expect(app.toasts.at(-1)?.text).toBe('y.ts is outside this agent’s folder.');
  });

  it('says a launch command stopped with an error', async () => {
    const { emit } = await start();
    app.launches.c1 = { status: 'running', ptyId: 't1', name: 'Front', stopping: false, code: null, startedAt: 1 };
    emit({ type: 'terminalExit', id: 't1', code: 3 });
    expect(app.toasts.at(-1)).toMatchObject({ text: '“Front” stopped with an error (code 3)', kind: 'error' });
  });
});

describe('the view of a background task (ESC-14)', () => {
  const planOf = (...ids: string[]) =>
    ({
      source: null,
      tasks: [],
      agents: [{ id: 's1', title: 'Chercher', status: 'running', background: true, tools: 0, startedAt: 1, taskId: 'ta' }],
      launched: 1,
      workflows: [],
      bgTasks: ids.map((id) => ({ id, kind: 'command', title: id, status: 'running', startedAt: 1 })),
    }) as never;

  it('fills the place of the agent’s conversation, and selecting the agent gives it back', async () => {
    await start({ agents: [agent({ plan: planOf('b1') }), agent({ id: 'a2', name: 'tests-e2e', createdAt: 2 })] });
    app.openTask('a1', 'b1');
    expect(app.taskView.a1).toBe('b1');
    expect(app.agent?.id).toBe('a1');
    app.selectAgent('a1');
    expect(app.taskView.a1).toBeNull();
  });

  it('selects the agent it belongs to', async () => {
    await start({ agents: [agent({ plan: planOf('b1') }), agent({ id: 'a2', name: 'tests-e2e', createdAt: 2 })] });
    app.selectAgent('a2');
    app.openTask('a1', 'b1');
    expect(app.agent?.id).toBe('a1');
    expect(app.ui.selectedAgent.p1).toBe('a1');
  });

  it('opens nothing for an agent that does not exist', async () => {
    await start();
    app.openTask('nope', 'b1');
    expect(app.taskView.nope).toBeUndefined();
  });

  it('is exclusive with the conversation of a subagent, whichever is opened last', async () => {
    await start({ agents: [agent({ plan: planOf('b1') })] });
    app.openSubagent('a1', 's1');
    expect(app.subView.a1).toBe('s1');
    app.openTask('a1', 'b1');
    expect(app.taskView.a1).toBe('b1');
    expect(app.subView.a1).toBeNull();
    app.openSubagent('a1', 's1');
    expect(app.subView.a1).toBe('s1');
    expect(app.taskView.a1).toBeNull();
  });

  it('goes from one task to another, and leaves with closeTask', async () => {
    await start({ agents: [agent({ plan: planOf('b1', 'b2') })] });
    app.openTask('a1', 'b1');
    app.openTask('a1', 'b2');
    expect(app.taskView.a1).toBe('b2');
    app.closeTask('a1');
    expect(app.taskView.a1).toBeNull();
  });

  it('puts the focus back where the first view was opened from, once, whichever view it went through', async () => {
    await start({ agents: [agent({ plan: planOf('b1', 'b2') })] });
    const opener = Object.assign(document.createElement('button'), { className: 'opener' });
    document.body.append(opener);
    opener.focus();
    app.openTask('a1', 'b1');
    expect(app.subFocus.from?.el).toBe(opener);
    // A subagent opened from the task’s view or the sidebar does not take the place of the first opener.
    const other = Object.assign(document.createElement('button'), { className: 'opener' });
    document.body.append(other);
    other.focus();
    app.openSubagent('a1', 's1');
    expect(app.subFocus.from?.el).toBe(opener);
    app.openTask('a1', 'b2');
    expect(app.subFocus.from?.el).toBe(opener);
    app.closeTask('a1');
    expect(app.takeFocusBack('a1')?.el).toBe(opener);
    expect(app.takeFocusBack('a1')).toBeNull();
    document.querySelectorAll('.opener').forEach((e) => e.remove());
  });

  it('moves no focus when the agent was chosen again', async () => {
    await start({ agents: [agent({ plan: planOf('b1') })] });
    app.openTask('a1', 'b1');
    app.selectAgent('a1');
    expect(app.takeFocusBack('a1')).toBeNull();
  });

  it('closes when the task is no longer in the plan the agent is sent with', async () => {
    const { emit } = await start({ agents: [agent({ plan: planOf('b1', 'b2') })] });
    app.openTask('a1', 'b1');
    emit({ type: 'agent', agent: agent({ plan: planOf('b1') }) });
    expect(app.taskView.a1).toBe('b1');
    // A new session: its plan starts again.
    emit({ type: 'agent', agent: agent({ plan: planOf('b2') }) });
    expect(app.taskView.a1).toBeNull();
  });

  it('closes when the agent has no plan any more, and leaves the others’ views alone', async () => {
    const { emit } = await start({
      agents: [agent({ plan: planOf('b1') }), agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, plan: planOf('b1') })],
    });
    app.openTask('a1', 'b1');
    app.openTask('a2', 'b1');
    emit({ type: 'agent', agent: agent({ plan: undefined }) });
    expect(app.taskView.a1).toBeNull();
    expect(app.taskView.a2).toBe('b1');
  });

  it('finds a workflow in the plan as well as a task', async () => {
    const { emit } = await start({ agents: [agent({ plan: planOf() })] });
    const withFlow = {
      ...(planOf() as object),
      workflows: [{ id: 'w1', title: 'Revue', status: 'running', tools: 0, tokens: 0, startedAt: 1 }],
    };
    app.openTask('a1', 'w1');
    emit({ type: 'agent', agent: agent({ plan: withFlow as never }) });
    expect(app.taskView.a1).toBe('w1');
  });

  describe('the memory of where the focus goes back to', () => {
    const buttons: HTMLElement[] = [];
    /** A button that has the focus now, as the opener of a view. */
    const focused = (className: string) => {
      const el = Object.assign(document.createElement('button'), { className });
      document.body.append(el);
      buttons.push(el);
      el.focus();
      return el;
    };
    // The views of the tests before are not open any more.
    beforeEach(() => resetApp());
    afterEach(() => buttons.splice(0).forEach((e) => e.remove()));
    const two = () => ({
      agents: [agent({ plan: planOf('b1') }), agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, plan: planOf('b1') })],
    });

    it('is not emptied by the task that went from another agent’s plan, whose view is not on screen', async () => {
      const { emit } = await start(two());
      // The task of a2 is open, then the one of a1, which is on screen now (selecting it dropped the memory of a2).
      app.openTask('a2', 'b1');
      const opener = focused('opener-a1');
      app.openTask('a1', 'b1');
      expect(app.subFocus.from).toMatchObject({ agentId: 'a1', el: opener });
      // a2 starts a new session: its task is gone, and its view closes, out of sight.
      emit({ type: 'agent', agent: agent({ id: 'a2', name: 'tests-e2e', createdAt: 2, plan: planOf('b2') }) });
      expect(app.taskView.a2).toBeNull();
      expect(app.taskView.a1).toBe('b1');
      expect(app.subFocus.from).toMatchObject({ agentId: 'a1', el: opener });
      expect(app.subFocus.back).toBeNull();
      // a1's view goes back to the opener, as it always did.
      app.closeTask('a1');
      expect(app.takeFocusBack('a1')?.el).toBe(opener);
    });

    it('is not emptied by the end of the conversation of another agent’s subagent either', async () => {
      await start(two());
      app.openSubagent('a2', 's1');
      const opener = focused('opener-a1');
      app.openTask('a1', 'b1');
      app.closeSubagent('a2');
      expect(app.subView.a2).toBeNull();
      expect(app.subFocus.from).toMatchObject({ agentId: 'a1', el: opener });
    });

    it('keeps the focus to give back to the agent whose view was left, when its task is gone', async () => {
      const { emit } = await start(two());
      const opener = focused('opener-a1');
      app.openTask('a1', 'b1');
      expect(app.subFocus.from).toMatchObject({ agentId: 'a1', el: opener });
      // Its task is gone from its plan: the view closes, and the focus goes back to where it was opened from, once.
      emit({ type: 'agent', agent: agent({ plan: planOf('b2') }) });
      expect(app.taskView.a1).toBeNull();
      expect(app.subFocus.from).toBeNull();
      expect(app.subFocus.back).toMatchObject({ agentId: 'a1', el: opener });
      expect(app.takeFocusBack('a1')?.el).toBe(opener);
      expect(app.takeFocusBack('a1')).toBeNull();
    });

    it('is emptied when the view that is left was the one the memory is of', async () => {
      await start(two());
      focused('opener-a1');
      app.openTask('a1', 'b1');
      app.closeTask('a1');
      // Closed again with nothing to give back: the memory is dropped, not kept for later.
      app.closeTask('a1');
      expect(app.subFocus).toEqual({ from: null, back: null });
    });
  });
});

describe('the split screen when a content goes (ESC-399)', () => {
  const t1 = { id: 't1', projectId: 'p1', name: 'pwsh-1', shell: 'pwsh' };
  const t2 = { id: 't2', projectId: 'p2', name: 'pwsh-1', shell: 'pwsh' };
  const runs = [{ id: 'c1', name: 'Front', command: 'npm run dev', shell: 'pwsh', cwd: '' }];
  const three = [agent(), agent({ id: 'a2', name: 'tests-e2e', createdAt: 2 }), agent({ id: 'a3', name: 'docs', createdAt: 3 })];

  /** The agent a1 on top, the terminal t1 below at 70 / 30. */
  async function agentOverTerminal(over: Partial<InitialState> = {}) {
    const started = await start(over);
    app.terminals = [t1];
    app.selectAgent('a1');
    app.openBeside({ kind: 'term', id: 't1' }, 'bottom');
    app.setPaneRatio('', 0.7);
    app.activatePane('agent:a1');
    return started;
  }

  it('archiving the agent on top keeps the terminal below: the agent the app selects takes its pane, same share', async () => {
    const { emit } = await agentOverTerminal();
    emit({ type: 'agent', agent: agent({ archived: true }) });
    expect(app.panesOn).toBe(true);
    expect(app.panes?.root).toEqual({
      dir: 'col',
      ratio: 0.7,
      a: { leaf: { kind: 'agent', id: 'a2' } },
      b: { leaf: { kind: 'term', id: 't1' } },
    });
    expect(app.panes?.active).toBe('agent:a2');
    expect(app.agent?.id).toBe('a2');
    // Written: the layout comes back so at the next start.
    expect(app.ui.panes?.p1.root).toEqual(app.panes?.root);
  });

  it('deleting it does the same', async () => {
    const { emit } = await agentOverTerminal();
    emit({ type: 'agentRemoved', id: 'a1', projectId: 'p1' });
    expect(app.panes?.root).toEqual({
      dir: 'col',
      ratio: 0.7,
      a: { leaf: { kind: 'agent', id: 'a2' } },
      b: { leaf: { kind: 'term', id: 't1' } },
    });
  });

  it('the terminal keeps the active pane when it had it', async () => {
    const { emit } = await agentOverTerminal();
    app.activatePane('term:t1');
    emit({ type: 'agent', agent: agent({ archived: true }) });
    expect(app.panes?.active).toBe('term:t1');
    expect(app.term?.id).toBe('t1');
  });

  it('with no other agent to show, its pane closes and the terminal alone fills the work area', async () => {
    const { emit } = await agentOverTerminal({ agents: [agent(), agent({ id: 'b1', projectId: 'p2', name: 'landing' })] });
    emit({ type: 'agent', agent: agent({ archived: true }) });
    expect(app.panes).toBeNull();
    expect(app.singleItem).toEqual({ kind: 'term', id: 't1' });
    expect(app.term?.id).toBe('t1');
  });

  it('takes an agent not already shown, else closes its pane and keeps the others', async () => {
    const { emit } = await agentOverTerminal({ agents: three });
    app.openBeside({ kind: 'agent', id: 'a2' }, 'right');
    app.activatePane('agent:a1');
    // a1 | a2 over t1: a3 takes a1's pane.
    emit({ type: 'agent', agent: agent({ archived: true }) });
    expect(app.panes?.root).toMatchObject({
      dir: 'col',
      ratio: 0.7,
      a: { dir: 'row', a: { leaf: { id: 'a3' } }, b: { leaf: { id: 'a2' } } },
    });
    // a3 archived in turn: no agent left that is not shown, its pane closes, a2 over t1 stay.
    emit({ type: 'agent', agent: { ...three[2], archived: true } });
    expect(app.panes?.root).toEqual({
      dir: 'col',
      ratio: 0.7,
      a: { leaf: { kind: 'agent', id: 'a2' } },
      b: { leaf: { kind: 'term', id: 't1' } },
    });
    expect(app.panes?.active).toBe('agent:a2');
    expect(app.agent?.id).toBe('a2');
  });

  it('holds for an agent archived in a project not on screen (the board, the MCP server)', async () => {
    const { emit } = await start();
    app.terminals = [t1, t2];
    app.selectProject('p2');
    app.selectAgent('b1');
    app.openBeside({ kind: 'term', id: 't2' }, 'bottom');
    app.selectProject('p1');
    emit({ type: 'agent', agent: agent({ id: 'b1', projectId: 'p2', name: 'landing', archived: true }) });
    expect(app.ui.panes?.p2).toBeUndefined();
    expect(app.selectedTerm.p2).toBe('t2');
    app.selectProject('p2');
    expect(app.term?.id).toBe('t2');
  });

  it('a terminal closed in a pane leaves it, the others keep their place and share', async () => {
    await agentOverTerminal({ agents: three });
    app.openBeside({ kind: 'agent', id: 'a2' }, 'right');
    app.setPaneRatio('a', 0.4);
    app.activatePane('term:t1');
    closeTerminal('t1');
    expect(app.panes?.root).toEqual({
      dir: 'row',
      ratio: 0.4,
      a: { leaf: { kind: 'agent', id: 'a1' } },
      b: { leaf: { kind: 'agent', id: 'a2' } },
    });
    expect(app.panes?.active).toBe(`agent:${app.agent?.id}`);
    expect(app.ui.panes?.p1.root).toEqual(app.panes?.root);
  });

  it('a launch gone from its pane leaves it, the last pane left is the one shown', async () => {
    const { emit } = await start({ projects: [project({ runCommands: runs }), project({ id: 'p2', name: 'studio-web' })] });
    app.selectAgent('a2');
    app.openBeside({ kind: 'launch', id: 'c1' }, 'bottom');
    emit({ type: 'project', project: project() });
    expect(app.panes).toBeNull();
    expect(app.singleItem).toEqual({ kind: 'agent', id: 'a2' });
  });
});

describe('closing what shows files modified in the VS Code view (ESC-464)', () => {
  const file = (path: string, projectId = 'p1') => ({ projectId, source: 'project', path, uri: `file:///c:/code/demo-api/${path}` });
  let saved: string[][];
  let reverted: string[][];
  let saves: boolean;

  beforeEach(() => {
    resetApp({ agents: [agent()] });
    fakeBackend({
      fs_tree: () => ({ root: 'C:/code/demo-api', files: [], truncated: false }),
      set_unsaved: () => null,
      set_ui: () => null,
    });
    saved = [];
    reverted = [];
    saves = true;
    viewUnsaved.serve({
      save: async (uris) => (saved.push(uris), saves),
      revert: async (uris) => void reverted.push(uris),
      forget: async () => {},
    });
  });

  it('asks before the pane of the view closes, as VS Code: saved, given up, or nothing closed', async () => {
    await app.openEditor({ projectId: 'p1', source: 'project' });
    app.openBeside({ kind: 'agent', id: 'a1' }, 'right');
    expect(app.panesOn).toBe(true);
    viewUnsaved.set([file('src/app.ts'), file('src/b.ts'), file('x.ts', 'p2')]);
    app.closePaneOf('editor');
    // The project's files only, named.
    expect(app.modal).toMatchObject({
      kind: 'confirm',
      title: 'Enregistrer les modifications de 2 fichiers ?',
      body: 'Tes modifications seront perdues si tu ne les enregistres pas : app.ts, b.ts.',
      confirm: 'Tout enregistrer',
      alt: { label: 'Ne pas enregistrer' },
    });
    // « Annuler »: nothing closes.
    (app.modal as any).onCancel?.();
    app.modal = null;
    expect(app.panesOn).toBe(true);
    // A file that does not save: nothing closes, it is said.
    saves = false;
    app.closePaneOf('editor');
    await (app.modal as any).onConfirm(false);
    expect(saved).toEqual([[file('src/app.ts').uri, file('src/b.ts').uri]]);
    expect(app.panesOn).toBe(true);
    expect(app.toasts.at(-1)?.text).toBe('Un fichier n’a pas été enregistré : rien n’est fermé. Regarde-le dans la vue VS Code.');
    // « Ne pas enregistrer »: read again from the disk, then closed.
    await (app.modal as any).alt.onClick();
    expect(reverted).toEqual([[file('src/app.ts').uri, file('src/b.ts').uri]]);
    expect(app.panes).toBeNull();
  });

  it('closes the pane at once without a file modified in the project', async () => {
    await app.openEditor({ projectId: 'p1', source: 'project' });
    app.openBeside({ kind: 'agent', id: 'a1' }, 'right');
    viewUnsaved.set([file('x.ts', 'p2')]);
    app.closePaneOf('editor');
    expect(app.modal).toBeNull();
    expect(app.panes).toBeNull();
  });

  it('saves before « Conversation » leaves the view, then gives the keyboard to the conversation', async () => {
    await app.openEditor({ projectId: 'p1', source: 'project' });
    viewUnsaved.set([file('src/app.ts')]);
    const before = app.focusComposer;
    app.leaveEditor('p1');
    expect(app.modal).toMatchObject({ title: 'Enregistrer les modifications de « app.ts » ?', confirm: 'Enregistrer' });
    expect(app.editor.p1.on).toBe(true);
    await (app.modal as any).onConfirm(false);
    expect(saved).toHaveLength(1);
    expect(app.editor.p1.on).toBe(false);
    expect(app.focusComposer).toBe(before + 1);
  });

  it('counts the view’s files with the editor’s, for the warnings and « Quitter »', async () => {
    const backend = fakeBackend({ set_unsaved: () => null });
    viewUnsaved.set([file('src/app.ts'), file('x.ts', 'p2')]);
    expect(buffers.unsaved).toBe(2);
    expect(buffers.unsavedIn('p1')).toBe(1);
    expect(buffers.unsavedIn('p1', 'a1')).toBe(0);
    expect(backend.called('set_unsaved').at(-1)?.args).toEqual({ count: 2 });
    viewUnsaved.set([]);
    expect(backend.called('set_unsaved').at(-1)?.args).toEqual({ count: 0 });
  });
});

describe('a policy changed while the app runs (TS-12)', () => {
  it('gives the settings it brought within it to the app and to an open form, which saves nothing over them', async () => {
    const { emit, backend } = await start({ settings: { ...SETTINGS, autoUpdate: true } });
    settingsForm.open();
    expect(settingsForm.settings.autoUpdate).toBe(true);
    const locks = {
      locks: { 'updates.automatic': { key: 'updates.automatic', value: false, by: { kind: 'device', source: 'x' }, bounds: [] } },
      rows: { autoUpdate: ['updates.automatic'] },
      warnings: [],
    } as const;
    emit({ type: 'locks', locks: structuredClone(locks) as never, settings: { ...SETTINGS, autoUpdate: false } });
    expect(app.settings.autoUpdate).toBe(false);
    expect(settingsForm.settings.autoUpdate).toBe(false);
    const before = backend.calls.length;
    expect(await settingsForm.save()).toBe(true);
    expect(backend.calls.slice(before).filter((c) => c.cmd === 'save_settings')).toEqual([]);
    // Locks alone (nothing brought within them) leave the settings as they are.
    emit({ type: 'locks', locks: { locks: {}, rows: {}, warnings: [] } });
    expect(app.settings.autoUpdate).toBe(false);
  });
});
