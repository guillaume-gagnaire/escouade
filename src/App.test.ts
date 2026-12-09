import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import App from './App.svelte';
import { setLang } from './lib/i18n';
import { app } from './lib/state.svelte';
import type { Agent, InitialState, Project, Settings, Ticket, UiEvent } from './lib/types';
import { agent, CLAUDE_ENGINE, branchInfo, fakeBackend, gitInfo, project, resetApp, SETTINGS, ticket } from './test/ipc';

// The workbench of VS Code, the project's editor (ESC-447), does not start in jsdom: what is asked of it is looked at.
const workbench = vi.hoisted(() => ({
  workbench: vi.fn(async () => {}),
  attach: vi.fn(),
  detach: vi.fn(),
  openFile: vi.fn(async () => {}),
  focus: vi.fn(async () => {}),
  hasTabs: vi.fn(() => false),
  setFontSize: vi.fn(),
  openTabs: vi.fn(() => []),
  viewProjects: vi.fn(() => ['p1']),
  useExtensions: vi.fn(async () => {}),
  // The live review (LR-2).
  onGesture: vi.fn(() => () => {}),
  showTurn: vi.fn(async () => {}),
  showProposal: vi.fn(async () => {}),
  closeProposal: vi.fn(async () => {}),
  redrawProposal: vi.fn(),
  showTurnList: vi.fn(),
}));
vi.mock('./lib/vscode/workbench', () => workbench);
// Its French texts (lib/vscode/load.ts), loaded before it at its first opening: not looked at here, as in VscodeView.test.ts.
// Loaded for real, the language pack (1.4 MB of texts, and VS Code's API behind it) outlasted the 15 s of a test on a loaded
// machine (ESC-545).
vi.mock('@codingame/monaco-vscode-language-pack-fr/translations/main.i18n.json.js', () => ({ default: [] }));
vi.mock('@codingame/monaco-vscode-language-pack-fr', () => ({}));

const DIFF = `diff --git a/src/auth.ts b/src/auth.ts
--- a/src/auth.ts
+++ b/src/auth.ts
@@ -1 +1 @@
-const b = 2;
+const b = 3;
`;

/** The backend's events, to the app started last. */
let channel: { onmessage: (e: UiEvent) => void } | null = null;
const emit = (e: UiEvent) => channel!.onmessage(e);

function start(
  layout: '' | 'split',
  over: {
    projects?: Project[];
    agents?: Agent[];
    tickets?: Ticket[];
    settings?: Partial<Settings>;
    handlers?: Record<string, (args: any) => unknown>;
  } = {},
) {
  const initial: InitialState = {
    projects: over.projects ?? [project()],
    agents: over.agents ?? [agent()],
    ui: { activeProject: 'p1', view: 'project', selectedAgent: {}, layout },
    settings: { ...SETTINGS, ...over.settings },
    usage: { todayCost: 0, accounts: [], current: { claude: 'principal' } },
    git: {},
    shells: [],
    terminals: [],
    tickets: over.tickets ?? [],
    claudeFound: true,
    version: '0.1.0',
    models: [],
    engines: [CLAUDE_ENGINE],
  };
  const backend = fakeBackend({
    subscribe: (args: any) => {
      channel = args.channel;
      return initial;
    },
    get_conversation: () => [],
    git_files: () => [{ path: 'src/auth.ts', status: 'M', add: 1, del: 1, agentId: 'a1' }],
    git_diff: () => DIFF,
    git_branches: () => ['main'],
    ...over.handlers,
  });
  // Nothing rendered from a previous test's state until the snapshot is in.
  resetApp();
  app.ready = false;
  return Object.assign(render(App), { backend });
}

describe('the display', () => {
  const zooms = (b: ReturnType<typeof fakeBackend>) => b.called('plugin:webview|set_webview_zoom').map((c) => c.args.value);

  it('zooms the window as saved once the settings are read, gives the editor its font size, and zooms from the keyboard', async () => {
    const { backend } = start('', { settings: { uiZoom: 150, editorFontSize: 16 } });
    await waitFor(() => expect(zooms(backend)).toEqual([1.5]));
    expect(document.documentElement.style.getPropertyValue('--editor-font')).toBe('16px');
    await fireEvent.keyDown(window, { key: '=', ctrlKey: true });
    expect(app.settings.uiZoom).toBe(175);
    expect(zooms(backend)).toEqual([1.5, 1.75]);
    await fireEvent.keyDown(window, { key: '0', ctrlKey: true });
    expect(zooms(backend)).toEqual([1.5, 1.75, 1]);
    app.settings.editorFontSize = 14;
    await waitFor(() => expect(document.documentElement.style.getPropertyValue('--editor-font')).toBe('14px'));
  });
});

/** The first project's row in the bar of the settings. */
const projectRow = () =>
  bar()
    .getAllByRole('button')
    .find((b) => b.hasAttribute('aria-expanded'))!;
/** The bar of the settings window. */
const bar = () => within(within(screen.getByRole('dialog', { name: 'Réglages' })).getByRole('navigation'));
/** The same, once the window is there. */
const barSoon = async () => within(within(await screen.findByRole('dialog', { name: 'Réglages' })).getByRole('navigation'));

describe('App layout', () => {
  it('shows the uncommitted files and the diff next to the conversation in the split layout', async () => {
    start('split');
    expect(await screen.findByText('const b = 3;')).toBeInTheDocument();
    expect(screen.getByRole('main')).toBeInTheDocument();
  });

  it('opens the direct commit from the files panel when the project commits directly', async () => {
    start('split', {
      projects: [project({ commitMode: 'direct' })],
      handlers: {
        commit_preview: () => ({
          files: [{ path: 'src/auth.ts', status: 'M', add: 1, del: 1, agentId: 'a1', inWorktree: false }],
          leftOut: [],
        }),
        commit_propose: () => 'fix(auth): un jeton plus court',
      },
    });
    await screen.findByText('const b = 3;');
    await userEvent.click(screen.getByRole('button', { name: 'Commit…' }));
    const dialog = await screen.findByRole('dialog', { name: 'Commit' });
    const field = within(dialog).getByRole('textbox', { name: 'Message' });
    await waitFor(() => expect(field).toHaveValue('fix(auth): un jeton plus court'));
    expect(field).toHaveFocus();
  });

  it('asks before Escape drops the commit message written, and comes back to it, the message kept, on « Annuler »', async () => {
    let proposals = 0;
    start('split', {
      projects: [project({ commitMode: 'direct' })],
      handlers: {
        commit_preview: () => ({
          files: [{ path: 'src/auth.ts', status: 'M', add: 1, del: 1, agentId: 'a1', inWorktree: false }],
          leftOut: [],
        }),
        commit_propose: () => (proposals++, 'fix(auth): un jeton plus court'),
      },
    });
    await screen.findByText('const b = 3;');
    await userEvent.click(screen.getByRole('button', { name: 'Commit…' }));
    const field = () => within(screen.getByRole('dialog', { name: 'Commit' })).getByRole('textbox', { name: 'Message' });
    await waitFor(() => expect(field()).toHaveValue('fix(auth): un jeton plus court'));
    await userEvent.type(field(), ' (relu)');
    await userEvent.keyboard('{Escape}');
    const ask = await screen.findByRole('dialog', { name: 'Abandonner le message ?' });
    expect(screen.queryByRole('dialog', { name: 'Commit' })).not.toBeInTheDocument();
    await userEvent.click(within(ask).getByRole('button', { name: 'Annuler' }));
    await waitFor(() => expect(field()).toHaveValue('fix(auth): un jeton plus court (relu)'));
    expect(proposals).toBe(1);
    // Given up once agreed.
    await userEvent.keyboard('{Escape}');
    await userEvent.click(
      within(await screen.findByRole('dialog', { name: 'Abandonner le message ?' })).getByRole('button', { name: 'Abandonner' }),
    );
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(app.modal).toBeNull();
  });

  it('comes back to the commit being written, its message kept, once quitting with files not saved is cancelled', async () => {
    start('split', {
      projects: [project({ commitMode: 'direct' })],
      handlers: {
        commit_preview: () => ({
          files: [{ path: 'src/auth.ts', status: 'M', add: 1, del: 1, agentId: 'a1', inWorktree: false }],
          leftOut: [],
        }),
        commit_propose: () => 'fix(auth): un jeton plus court',
      },
    });
    await screen.findByText('const b = 3;');
    await userEvent.click(screen.getByRole('button', { name: 'Commit…' }));
    const field = () => within(screen.getByRole('dialog', { name: 'Commit' })).getByRole('textbox', { name: 'Message' });
    await waitFor(() => expect(field()).toHaveValue('fix(auth): un jeton plus court'));
    await userEvent.type(field(), ' (relu)');
    emit({ type: 'quitRequested', unsaved: 1 });
    const ask = await screen.findByRole('dialog', { name: 'Quitter Escouade ?' });
    await userEvent.click(within(ask).getByRole('button', { name: 'Annuler' }));
    await waitFor(() => expect(field()).toHaveValue('fix(auth): un jeton plus court (relu)'));
  });

  it('does not bring back, once quitting is cancelled, a commit made while it asked, nor a choice already made', async () => {
    let done: (hash: string) => void = () => {};
    start('split', {
      projects: [project({ commitMode: 'direct' })],
      handlers: {
        commit_preview: () => ({
          files: [{ path: 'src/auth.ts', status: 'M', add: 1, del: 1, agentId: 'a1', inWorktree: false }],
          leftOut: [],
        }),
        commit_propose: () => 'fix(auth): un jeton plus court',
        commit_direct: () => new Promise<string>((r) => (done = r)),
      },
    });
    await screen.findByText('const b = 3;');
    await userEvent.click(screen.getByRole('button', { name: 'Commit…' }));
    const commit = await screen.findByRole('dialog', { name: 'Commit' });
    await waitFor(() => expect(within(commit).getByRole('textbox', { name: 'Message' })).toHaveValue('fix(auth): un jeton plus court'));
    await userEvent.click(within(commit).getByRole('button', { name: 'Commiter' }));
    emit({ type: 'quitRequested', unsaved: 1 });
    let ask = await screen.findByRole('dialog', { name: 'Quitter Escouade ?' });
    done('abc1234');
    await waitFor(() => expect(app.toasts.at(-1)).toMatchObject({ text: 'Commit abc1234 créé' }));
    await userEvent.click(within(ask).getByRole('button', { name: 'Annuler' }));
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(app.modal).toBeNull();

    // A confirmation whose choice is still running.
    const onConfirm = vi.fn(() => new Promise<void>(() => {}));
    app.modal = { kind: 'confirm', title: 'Supprimer « a.ts » ?', body: 'Il part dans la corbeille.', confirm: 'Supprimer', onConfirm };
    await userEvent.click(await screen.findByRole('button', { name: 'Supprimer' }));
    emit({ type: 'quitRequested', unsaved: 1 });
    ask = await screen.findByRole('dialog', { name: 'Quitter Escouade ?' });
    await userEvent.click(within(ask).getByRole('button', { name: 'Annuler' }));
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(onConfirm).toHaveBeenCalledOnce();
  });

  it('brings back, once quitting is cancelled, a commit whose commit git refused while it asked, its message kept', async () => {
    let refuse: (e: string) => void = () => {};
    start('split', {
      projects: [project({ commitMode: 'direct' })],
      handlers: {
        commit_preview: () => ({
          files: [{ path: 'src/auth.ts', status: 'M', add: 1, del: 1, agentId: 'a1', inWorktree: false }],
          leftOut: [],
        }),
        commit_propose: () => 'fix(auth): un jeton plus court',
        commit_direct: () => new Promise<string>((_, reject) => (refuse = reject)),
      },
    });
    await screen.findByText('const b = 3;');
    await userEvent.click(screen.getByRole('button', { name: 'Commit…' }));
    const field = () => within(screen.getByRole('dialog', { name: 'Commit' })).getByRole('textbox', { name: 'Message' });
    await waitFor(() => expect(field()).toHaveValue('fix(auth): un jeton plus court'));
    await userEvent.type(field(), ' (relu)');
    await userEvent.click(screen.getByRole('button', { name: 'Commiter' }));
    emit({ type: 'quitRequested', unsaved: 1 });
    const ask = await screen.findByRole('dialog', { name: 'Quitter Escouade ?' });
    refuse('lint en échec');
    await waitFor(() => expect(app.toasts.at(-1)).toMatchObject({ text: 'lint en échec', kind: 'error' }));
    await userEvent.click(within(ask).getByRole('button', { name: 'Annuler' }));
    await waitFor(() => expect(field()).toHaveValue('fix(auth): un jeton plus court (relu)'));
  });

  it('asks the next question of a confirmation in a dialog of its own, the focus in it', async () => {
    start('');
    await screen.findByRole('main');
    const onConfirm = vi.fn();
    app.modal = {
      kind: 'confirm',
      title: 'Enregistrer « a.ts » ?',
      body: 'b',
      confirm: 'Enregistrer',
      onConfirm: vi.fn(),
      alt: {
        label: 'Ne pas enregistrer',
        onClick: () => {
          app.modal = {
            kind: 'confirm',
            title: 'Supprimer « a.ts » ?',
            body: 'Il part dans la corbeille.',
            confirm: 'Supprimer',
            onConfirm,
          };
        },
      },
    };
    await userEvent.click(await screen.findByRole('button', { name: 'Ne pas enregistrer' }));
    const dialog = await screen.findByRole('dialog', { name: 'Supprimer « a.ts » ?' });
    expect(dialog).toContainElement(document.activeElement as HTMLElement);
    await userEvent.keyboard('{Tab}');
    expect(dialog).toContainElement(document.activeElement as HTMLElement);
    await userEvent.click(within(dialog).getByRole('button', { name: 'Supprimer' }));
    expect(onConfirm).toHaveBeenCalled();
  });

  it('keeps the files panel closed in the classic layout until asked for', async () => {
    start('');
    expect(await screen.findByRole('main')).toBeInTheDocument();
    expect(screen.queryByText('Non commités')).not.toBeInTheDocument();
  });

  it('shows the files of the agents’ worktrees in the diff of the whole project, as the list does', async () => {
    const diffOf = (path: string, line: string) =>
      `diff --git a/${path} b/${path}\n--- a/${path}\n+++ b/${path}\n@@ -1 +1 @@\n-old\n+${line}\n`;
    const change = (path: string, agentId: string | null, inWorktree: boolean) => ({
      path,
      status: 'M',
      add: 1,
      del: 1,
      agentId,
      inWorktree,
    });
    const wt = { path: 'C:/wt', branch: 'escouade/a2', baseBranch: 'main' };
    start('', {
      agents: [agent(), agent({ id: 'a2', name: 'tests-e2e', worktree: wt })],
      handlers: {
        git_files: () => [change('README.md', null, false), change('src/wt.ts', 'a2', true)],
        // What « Voir le diff » used to read: the project's checkout only.
        git_diff: () => diffOf('README.md', 'racine'),
        git_project_diff: () => [
          { agentId: null, inWorktree: false, diff: diffOf('README.md', 'racine') },
          { agentId: 'a2', inWorktree: true, diff: diffOf('src/wt.ts', 'dans le worktree') },
        ],
      },
    });
    expect(await screen.findByRole('main')).toBeInTheDocument();
    app.filesScope = 'project';
    app.filesOpen = true;
    await screen.findByText('wt.ts');
    await userEvent.click(screen.getByRole('button', { name: 'Voir le diff' }));
    const dialog = await screen.findByRole('dialog', { name: 'Modifications de demo-api' });
    const rows = await within(dialog).findAllByRole('button', { name: /^M / });
    expect(rows.map((r) => r.textContent)).toEqual([expect.stringMatching(/README\.md/), expect.stringMatching(/src\/wt\.ts\s*tests-e2e/)]);
    await userEvent.click(rows[1]);
    expect(within(dialog).getByText('dans le worktree')).toBeInTheDocument();
  });

  it('opens the comparison of two branches in the diff window, as the git graph asks for it', async () => {
    start('', { handlers: { git_diff_refs: () => DIFF.replace('const b = 3;', 'const b = 4;') } });
    expect(await screen.findByRole('main')).toBeInTheDocument();
    app.modal = {
      kind: 'diff',
      projectId: 'p1',
      agentId: null,
      paths: [],
      title: 'main ↔ feat/login',
      refs: { from: 'main', to: 'feat/login' },
    };
    const dialog = await screen.findByRole('dialog', { name: 'main ↔ feat/login' });
    expect(await within(dialog).findByText('const b = 4;')).toBeInTheDocument();
  });

  it('opens « Ouvrir un fichier » with Ctrl+P, the WebView’s own key (printing) held back, and opens the file picked', async () => {
    start('', {
      handlers: {
        fs_tree: () => ({ root: 'C:/code/demo-api', files: ['README.md', 'src/app.ts'], truncated: false, ignored: [] }),
        fs_read: () => ({ kind: 'text', text: 'x\n', size: 2, hash: 'h', eol: 'lf', bom: false }),
        fs_base: () => null,
      },
    });
    expect(await screen.findByRole('main')).toBeInTheDocument();
    const press = new KeyboardEvent('keydown', { key: 'p', ctrlKey: true, bubbles: true, cancelable: true });
    window.dispatchEvent(press);
    expect(press.defaultPrevented).toBe(true);
    const dialog = await screen.findByRole('dialog', { name: 'Ouvrir un fichier' });
    await userEvent.type(within(dialog).getByRole('combobox'), 'app');
    await within(dialog).findByRole('option', { name: /app/ });
    await userEvent.keyboard('{Enter}');
    // Opened in a tab of the VS Code view, the project's editor.
    await waitFor(() =>
      expect(workbench.openFile).toHaveBeenCalledWith(
        { projectId: 'p1', agentId: null },
        'src/app.ts',
        expect.objectContaining({ line: 1 }),
      ),
    );
    expect(screen.getByTestId('vscode-view')).toBeInTheDocument();
    expect(screen.queryByRole('dialog', { name: 'Ouvrir un fichier' })).not.toBeInTheDocument();
  });

  describe('Ctrl+P and the print dialog of the WebView', () => {
    /** Ctrl+P (or Ctrl+Shift+P) dispatched from `target`: whether the page may still print. */
    function press(target: Element | Window, shift = false) {
      const e = new KeyboardEvent('keydown', { key: shift ? 'P' : 'p', ctrlKey: true, shiftKey: shift, bubbles: true, cancelable: true });
      target.dispatchEvent(e);
      return e.defaultPrevented;
    }

    it('is held back from a field that keeps every key to itself', async () => {
      start('');
      expect(await screen.findByRole('main')).toBeInTheDocument();
      const field = document.body.appendChild(document.createElement('input'));
      field.addEventListener('keydown', (e) => e.stopPropagation());
      expect(press(field)).toBe(true);
      expect(press(field, true)).toBe(true);
      // Ctrl+Shift+P is held back and opens nothing.
      expect(app.modal).toBeNull();
      field.remove();
    });

    it('is held back from the field renaming an agent', async () => {
      const { container } = start('');
      expect(await screen.findByRole('main')).toBeInTheDocument();
      const card = container.querySelector('aside.side')!;
      await userEvent.dblClick(within(card as HTMLElement).getByText('refacto-auth'));
      const field = within(card as HTMLElement).getByDisplayValue('refacto-auth');
      expect(press(field)).toBe(true);
      expect(press(field, true)).toBe(true);
    });

    // In the VS Code view (ESC-464): Ctrl+P is the app's, on the core's index, and VS Code never sees it; Ctrl+Shift+P
    // prints nothing and is VS Code's palette.
    it('is the app’s in the VS Code view, VS Code’s handler not reached, and Ctrl+Shift+P left to VS Code', async () => {
      start('');
      expect(await screen.findByRole('main')).toBeInTheDocument();
      const host = document.body.appendChild(document.createElement('div'));
      host.className = 'vscode-host';
      const field = host.appendChild(document.createElement('textarea'));
      // VS Code's own handler, on the window after the app's (the workbench starts after it).
      const seen: string[] = [];
      const vscode = (e: KeyboardEvent) => seen.push(`${e.shiftKey ? 'Shift+' : ''}${e.key}`);
      window.addEventListener('keydown', vscode);
      try {
        expect(press(field, true)).toBe(true);
        expect(app.modal).toBeNull();
        expect(seen).toEqual(['Shift+P']);
        expect(press(field)).toBe(true);
        expect(await screen.findByRole('dialog', { name: 'Ouvrir un fichier' })).toBeInTheDocument();
        expect(seen).toEqual(['Shift+P']);
      } finally {
        window.removeEventListener('keydown', vscode);
        host.remove();
      }
    });

    it('is held back from the palette itself, from the window, and without a project', async () => {
      start('');
      expect(await screen.findByRole('main')).toBeInTheDocument();
      expect(press(window)).toBe(true);
      const dialog = await screen.findByRole('dialog', { name: 'Ouvrir un fichier' });
      expect(press(within(dialog).getByRole('combobox'))).toBe(true);
      await fireEvent.keyDown(window, { key: 'Escape' });
      app.ui.activeProject = null;
      expect(press(window)).toBe(true);
    });
  });

  it('holds back the print dialog on Ctrl+P behind another dialog too, which stays', async () => {
    start('');
    expect(await screen.findByRole('main')).toBeInTheDocument();
    app.modal = { kind: 'newProject' };
    const press = new KeyboardEvent('keydown', { key: 'p', ctrlKey: true, bubbles: true, cancelable: true });
    window.dispatchEvent(press);
    expect(press.defaultPrevented).toBe(true);
    expect(app.modal).toEqual({ kind: 'newProject' });
  });

  it('shows the board of the project in place of its agent, and the agent again when asked for', async () => {
    start('');
    expect(await screen.findByRole('main')).toBeInTheDocument();
    expect(screen.queryByRole('region', { name: 'À faire' })).not.toBeInTheDocument();
    app.openBoard('p1');
    expect(await screen.findByRole('region', { name: 'À faire' })).toBeInTheDocument();
    expect(screen.getAllByRole('main')).toHaveLength(1);
    app.closeBoard('p1');
    await expect.poll(() => screen.queryByRole('region', { name: 'À faire' })).toBeNull();
  });

  it('shows a subagent’s conversation in place of its agent’s, and the agent’s again from its breadcrumb', async () => {
    const plan = {
      source: null,
      tasks: [],
      agents: [{ id: 'c1', title: 'Chercher', status: 'running', background: true, tools: 0, startedAt: 1, taskId: 't1' }],
      launched: 1,
      workflows: [],
    };
    start('', { agents: [agent({ plan: plan as never })] });
    expect(await screen.findByRole('main')).toBeInTheDocument();
    app.openSubagent('a1', 'c1');
    const crumbs = await screen.findByRole('navigation', { name: 'Fil d’Ariane' });
    expect(screen.getAllByRole('main')).toHaveLength(1);
    await userEvent.click(within(crumbs).getByRole('button', { name: 'refacto-auth' }));
    await expect.poll(() => screen.queryByRole('navigation', { name: 'Fil d’Ariane' })).toBeNull();
    expect(screen.getByRole('main')).toBeInTheDocument();
  });

  describe('a background task’s view', () => {
    const planWithTask = () =>
      ({
        source: null,
        tasks: [],
        agents: [{ id: 'c1', title: 'Chercher', status: 'running', background: true, tools: 0, startedAt: 1, taskId: 't1' }],
        launched: 1,
        workflows: [],
        bgTasks: [{ id: 'b1', kind: 'command', title: 'Ticker', command: 'node ticker.js', status: 'running', startedAt: 1 }],
      }) as never;

    it('shows in place of its agent’s conversation, and the agent’s again from its breadcrumb', async () => {
      start('', { agents: [agent({ plan: planWithTask() })] });
      expect(await screen.findByRole('main')).toBeInTheDocument();
      app.openTask('a1', 'b1');
      const crumbs = await screen.findByRole('navigation', { name: 'Fil d’Ariane' });
      expect(crumbs).toHaveTextContent(/refacto-auth\s*Ticker/);
      expect(screen.getAllByRole('main')).toHaveLength(1);
      await userEvent.click(within(crumbs).getByRole('button', { name: 'refacto-auth' }));
      await expect.poll(() => screen.queryByRole('navigation', { name: 'Fil d’Ariane' })).toBeNull();
      expect(screen.getByRole('main')).toBeInTheDocument();
    });

    it('is never at the same time as a subagent’s conversation: the last one opened is the one shown', async () => {
      start('', { agents: [agent({ plan: planWithTask() })] });
      expect(await screen.findByRole('main')).toBeInTheDocument();
      app.openTask('a1', 'b1');
      expect(await screen.findByRole('group', { name: 'Ticker' })).toBeInTheDocument();
      app.openSubagent('a1', 'c1');
      await expect.poll(() => screen.queryByRole('group', { name: 'Ticker' })).toBeNull();
      expect(screen.getByRole('navigation', { name: 'Fil d’Ariane' })).toHaveTextContent(/refacto-auth\s*Chercher/);
      app.openTask('a1', 'b1');
      expect(await screen.findByRole('group', { name: 'Ticker' })).toBeInTheDocument();
      expect(screen.getAllByRole('main')).toHaveLength(1);
      expect(screen.getByRole('navigation', { name: 'Fil d’Ariane' })).toHaveTextContent(/refacto-auth\s*Ticker/);
    });

    it('goes when the agent is selected again, as a subagent’s does', async () => {
      start('', { agents: [agent({ plan: planWithTask() })] });
      expect(await screen.findByRole('main')).toBeInTheDocument();
      app.openTask('a1', 'b1');
      expect(await screen.findByRole('group', { name: 'Ticker' })).toBeInTheDocument();
      app.selectAgent('a1');
      await expect.poll(() => screen.queryByRole('group', { name: 'Ticker' })).toBeNull();
    });
  });

  it('opens the board settings from the board header', async () => {
    start('');
    expect(await screen.findByRole('main')).toBeInTheDocument();
    app.openBoard('p1');
    await userEvent.click(await screen.findByRole('button', { name: /Après validation/ }));
    expect(await screen.findByRole('dialog', { name: 'Réglages' })).toBeInTheDocument();
    expect(bar().getByRole('button', { name: 'Kanban' })).toHaveAttribute('aria-current', 'page');
    expect(screen.getByRole('radio', { name: /Merger dans une branche/ })).toBeInTheDocument();
  });

  it('proposes the launch commands from the empty Lancement section: the settings open on them and Claude reads the project', async () => {
    let answer!: (v: unknown) => void;
    const reading = new Promise((r) => (answer = r));
    start('', { handlers: { suggest_run_commands: () => reading } });
    await userEvent.click(await screen.findByRole('button', { name: 'Proposer des commandes' }));
    const dialog = await screen.findByRole('dialog', { name: 'Réglages' });
    expect(within(within(dialog).getByRole('navigation')).getByRole('button', { name: 'Lancement' })).toHaveAttribute(
      'aria-current',
      'page',
    );
    expect(await within(dialog).findByRole('button', { name: 'Claude lit le projet…' })).toBeDisabled();
    answer({ commands: [{ id: 's1', name: 'Front', command: 'npm run dev', shell: 'pwsh', cwd: '' }], refused: 0 });
    // Read in full, then taken.
    const proposal = within(await within(dialog).findByRole('region', { name: 'Commandes de lancement proposées' }));
    expect(proposal.getByText('npm run dev')).toBeInTheDocument();
    await userEvent.click(proposal.getByRole('button', { name: 'Remplacer les commandes' }));
    expect(await within(dialog).findByDisplayValue('npm run dev')).toBeInTheDocument();
    expect(within(dialog).queryByRole('button', { name: 'Claude lit le projet…' })).not.toBeInTheDocument();
  });

  it('comes back to the settings, unsaved changes kept, from closing a project there', async () => {
    start('');
    expect(await screen.findByRole('main')).toBeInTheDocument();
    app.modal = { kind: 'settings' };
    await userEvent.click(await (await barSoon()).findByRole('button', { name: 'Avancé' }));
    await userEvent.type(screen.getByPlaceholderText('aucun'), 'http://proxy:3128');
    await userEvent.click(projectRow());
    await userEvent.click(within(document.getElementById('settings-panel')!).getByRole('button', { name: /^Avancé/ }));
    await userEvent.click(screen.getByRole('button', { name: 'Fermer le projet…' }));
    await userEvent.click(await screen.findByRole('button', { name: 'Annuler' }));
    expect(await bar().findByRole('button', { name: 'Projet' })).toHaveAttribute('aria-current', 'page');
    await userEvent.click(bar().getByRole('button', { name: 'Avancé' }));
    expect(screen.getByPlaceholderText('aucun')).toHaveValue('http://proxy:3128');
    // Closed for good: still the settings, still the draft.
    await userEvent.click(projectRow());
    await userEvent.click(within(document.getElementById('settings-panel')!).getByRole('button', { name: /^Avancé/ }));
    await userEvent.click(screen.getByRole('button', { name: 'Fermer le projet…' }));
    await userEvent.click(await screen.findByRole('button', { name: 'Fermer le projet' }));
    expect(await screen.findByText('Aucun projet ouvert.')).toBeInTheDocument();
    expect(app.projects).toEqual([]);
    await userEvent.click(bar().getByRole('button', { name: 'Avancé' }));
    expect(screen.getByPlaceholderText('aucun')).toHaveValue('http://proxy:3128');
  });

  it('erases the history of a closed project from the settings, and comes back to them, their draft kept, the list read again', async () => {
    const closed = (id: string, name: string) => ({
      id,
      name,
      color: 'oklch(0.72 0.12 300)',
      path: `C:\code\${name}`,
      worktreePerAgent: false,
      agents: 1,
      tickets: 2,
      lastActivity: 1,
      closedAt: 2,
      size: 2048,
    });
    let kept = [closed('c1', 'ancien'), closed('c2', 'vieux')];
    const { backend } = start('', {
      handlers: {
        closed_projects: () => kept,
        erase_closed_project: (a: { id: string }) => void (kept = kept.filter((c) => c.id !== a.id)),
      },
    });
    expect(await screen.findByRole('main')).toBeInTheDocument();
    app.modal = { kind: 'settings' };
    await userEvent.click(await (await barSoon()).findByRole('button', { name: 'Avancé' }));
    await userEvent.type(screen.getByPlaceholderText('aucun'), 'http://proxy:3128');
    await userEvent.click(bar().getByRole('button', { name: 'Tous les projets' }));
    expect(await screen.findByText('ancien')).toBeInTheDocument();
    expect(screen.getByText('vieux')).toBeInTheDocument();
    await userEvent.click(screen.getAllByRole('button', { name: "Effacer l'historique…" })[0]);
    await userEvent.click(await screen.findByRole('button', { name: "Effacer l'historique" }));
    expect(backend.called('erase_closed_project')[0].args).toEqual({ id: 'c1' });
    expect(await screen.findByText('vieux')).toBeInTheDocument();
    expect(bar().getByRole('button', { name: 'Tous les projets' })).toHaveAttribute('aria-current', 'page');
    expect(screen.queryByText('ancien')).not.toBeInTheDocument();
    await userEvent.click(bar().getByRole('button', { name: 'Avancé' }));
    expect(screen.getByPlaceholderText('aucun')).toHaveValue('http://proxy:3128');
  });

  it('closes a project keeping its history, or erasing it with the box of the question checked', async () => {
    const { backend } = start('');
    expect(await screen.findByRole('main')).toBeInTheDocument();
    app.modal = { kind: 'settings' };
    await screen.findByRole('dialog', { name: 'Réglages' });
    await userEvent.click(projectRow());
    await userEvent.click(within(document.getElementById('settings-panel')!).getByRole('button', { name: /^Avancé/ }));
    await userEvent.click(screen.getByRole('button', { name: 'Fermer le projet…' }));
    expect(
      await screen.findByRole('checkbox', { name: 'Effacer aussi son historique (conversations, tickets, réglages)' }),
    ).not.toBeChecked();
    await userEvent.click(screen.getByRole('checkbox'));
    await userEvent.click(screen.getByRole('button', { name: 'Fermer le projet' }));
    expect(await screen.findByText('Aucun projet ouvert.')).toBeInTheDocument();
    expect(backend.called('remove_project')[0].args).toEqual({ id: 'p1', erase: true });
  });

  it('opens « Rechercher dans les conversations » with Ctrl+K, and the message of the result chosen', async () => {
    const a2 = agent({ id: 'a2', name: 'pagination', createdAt: 2 });
    const said = (id: string, text: string) => ({ kind: 'user', id, text, images: 0, ts: 1, queued: false });
    start('', {
      agents: [agent(), a2],
      handlers: {
        get_conversation: ({ id }: { id: string }) =>
          id === 'a2' ? [said('u0', 'Bonjour'), said('u1', 'Ajoute la pagination'), said('u2', 'Merci')] : [],
        search_conversations: () => ({
          hits: [
            {
              agentId: 'a2',
              projectId: 'p1',
              agentName: 'pagination',
              archived: false,
              eventIndex: 0,
              itemId: 'u1',
              snippet: 'Ajoute la pagination',
              mark: [10, 20],
              at: Date.now(),
            },
          ],
          capped: false,
          timedOut: false,
        }),
      },
    });
    expect(await screen.findByRole('main')).toBeInTheDocument();
    await userEvent.keyboard('{Control>}k{/Control}');
    const field = await screen.findByRole('combobox', { name: 'Rechercher dans les conversations, la spec et les décisions' });
    await userEvent.type(field, 'pagination');
    await screen.findByRole('option', { name: /Ajoute la pagination/ });
    await userEvent.keyboard('{Enter}');
    await expect
      .poll(() => screen.queryByRole('dialog', { name: 'Rechercher dans les conversations, la spec et les décisions' }))
      .toBeNull();
    expect(app.agent?.id).toBe('a2');
    await expect.poll(() => [...document.querySelectorAll<HTMLElement>('.found')].map((e) => e.dataset.item)).toEqual(['u1']);
    expect(document.querySelector('.found')).toHaveTextContent('Ajoute la pagination');
  });

  it('shows « Vue d’ensemble » in place of the project on Ctrl+Shift+A, and the agent again on Escape', async () => {
    start('', { agents: [agent(), agent({ id: 'b1', name: 'landing', status: 'waiting', createdAt: 2 })] });
    expect(await screen.findByRole('main')).toHaveClass('conv');
    await userEvent.keyboard('{Control>}{Shift>}A{/Shift}{/Control}');
    const view = await screen.findByRole('main', { name: 'Vue d’ensemble' });
    expect(screen.getAllByRole('main')).toEqual([view]);
    // Every project's agents: the sidebar of the one on screen goes too.
    expect(screen.queryByRole('button', { name: /Nouvel agent/ })).not.toBeInTheDocument();
    expect(within(view).getByRole('region', { name: 'Attend ta réponse' })).toBeInTheDocument();
    await userEvent.keyboard('{Escape}');
    await expect.poll(() => screen.queryByRole('main', { name: 'Vue d’ensemble' })).toBeNull();
    expect(screen.getByRole('main')).toHaveClass('conv');
  });

  it('counts an agent as seen once the board that hid it is closed', async () => {
    const focus = vi.spyOn(document, 'hasFocus').mockReturnValue(true);
    start('');
    expect(await screen.findByRole('main')).toBeInTheDocument();
    app.openBoard('p1');
    await screen.findByRole('region', { name: 'À faire' });
    app.attention.a1 = true;
    app.closeBoard('p1');
    await expect.poll(() => app.attention.a1).toBeUndefined();
    focus.mockRestore();
  });
});

describe('App frame', () => {
  it('says why the app could not start', async () => {
    start('', { handlers: { subscribe: () => Promise.reject('connexion perdue') } });
    expect(await screen.findByText('Impossible de démarrer : connexion perdue')).toBeInTheDocument();
  });

  it('offers a new agent in a project that has none', async () => {
    start('', { agents: [] });
    expect(await screen.findByText('Aucun agent dans ce projet.')).toBeInTheDocument();
    expect(
      within(screen.getByText('Aucun agent dans ce projet.').parentElement!).getByRole('button', { name: 'Nouvel agent' }),
    ).toBeInTheDocument();
  });

  it('writes all of it in English: why it could not start, no agent, and the question asked on quitting', async () => {
    setLang('en');
    const { unmount } = start('', { handlers: { subscribe: () => Promise.reject('connection lost') } });
    expect(await screen.findByText('Can’t start: connection lost')).toBeInTheDocument();
    unmount();

    start('', { agents: [] });
    expect(await screen.findByText('No agents in this project.')).toBeInTheDocument();
    expect(
      within(screen.getByText('No agents in this project.').parentElement!).getByRole('button', { name: 'New agent' }),
    ).toBeInTheDocument();
    emit({ type: 'quitRequested', unsaved: 2 });
    const ask = await screen.findByRole('dialog', { name: 'Quit Escouade?' });
    expect(
      within(ask).getByText('2 files in the editor aren’t saved: their changes will be lost if you don’t save them.'),
    ).toBeInTheDocument();
    expect(within(ask).getByRole('button', { name: 'Save and quit' })).toBeInTheDocument();
    expect(within(ask).getByRole('button', { name: 'Quit without saving' })).toBeInTheDocument();
    expect(within(ask).getByRole('button', { name: 'Cancel' })).toBeInTheDocument();
  });
});

describe('App branches', () => {
  const BRANCHES = [
    branchInfo({ name: 'main', current: true, worktree: 'C:\\code\\demo-api', upstream: 'origin/main' }),
    branchInfo({ name: 'feat/login' }),
  ];

  /** The app on a project whose checkout is on main, with a remote. */
  async function onMain(handlers: Record<string, (args: any) => unknown> = {}) {
    const view = start('', { handlers: { branch_list: () => BRANCHES, ...handlers } });
    await screen.findByRole('main');
    emit({ type: 'git', projectId: 'p1', git: gitInfo({ upstream: 'origin/main', hasRemote: true }) });
    return { ...view, button: await screen.findByRole('button', { name: /^main/ }) };
  }

  it('switches branch from the status bar: the question about the changes takes the focus and gives it back to the button', async () => {
    const calls: boolean[] = [];
    const { button } = await onMain({
      branch_switch: (args) => {
        calls.push(args.stash);
        if (!args.stash) throw 'DIRTY';
        return 'escouade: avant de passer sur feat/login';
      },
    });
    await userEvent.click(button);
    const picker = await screen.findByRole('dialog', { name: 'Branches' });
    await userEvent.click(within(picker).getByText('feat/login'));
    const ask = await screen.findByRole('dialog', { name: 'Changer pour « feat/login » ?' });
    expect(screen.queryByRole('dialog', { name: 'Branches' })).toBeNull();
    expect(ask).toContainElement(document.activeElement as HTMLElement);
    expect(within(ask).getByText('Il reste des changements non commités dans le dossier du projet.')).toBeInTheDocument();
    await userEvent.click(within(ask).getByRole('button', { name: 'Mettre de côté (stash) et changer' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(calls).toEqual([false, true]);
    expect(app.toasts.at(-1)).toMatchObject({
      text: 'Changements mis de côté : « escouade: avant de passer sur feat/login » (git stash).',
      kind: 'ok',
    });
    expect(button).toHaveFocus();
  });

  it('creates a branch from the picker', async () => {
    const created: unknown[] = [];
    const { button } = await onMain({
      branch_check: () => null,
      branch_create: (args) => {
        created.push(args);
        return null;
      },
    });
    await userEvent.click(button);
    await userEvent.click(await screen.findByRole('button', { name: 'Nouvelle branche…' }));
    const dialog = await screen.findByRole('dialog', { name: 'Nouvelle branche' });
    expect(screen.queryByRole('dialog', { name: 'Branches' })).toBeNull();
    const name = within(dialog).getByRole('textbox', { name: 'Nom' });
    expect(name).toHaveFocus();
    await userEvent.type(name, 'feat/search{Enter}');
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(created).toEqual([{ projectId: 'p1', name: 'feat/search', start: 'main', switch: true, stash: false }]);
    expect(button).toHaveFocus();
  });

  it('opens the new branch window on a commit the graph gives, and the cleaning of the merged branches', async () => {
    await onMain({ branches_merged: () => ['ticket/DEM-1'] });
    app.modal = { kind: 'newBranch', projectId: 'p1', start: 'a1b2c3d4e5f60718' };
    const dialog = await screen.findByRole('dialog', { name: 'Nouvelle branche' });
    expect(within(dialog).getByRole('combobox', { name: 'À partir de' })).toHaveValue('a1b2c3d4e5f60718');
    app.modal = { kind: 'mergedBranches', projectId: 'p1' };
    const cleaning = await screen.findByRole('dialog', { name: 'Branches mergées' });
    expect(await within(cleaning).findByRole('button', { name: 'Supprimer 1 branche' })).toBeInTheDocument();
  });
});

describe('App ticket window', () => {
  const THE_TICKET = ticket({ id: 't1', key: 'DEM-1', title: 'Ajouter le fichier', description: 'Un fichier', createdAt: 1 });

  /** The board of the project on screen; `handlers`: the fake backend's besides the usual ones. */
  async function onBoard(handlers: Record<string, (args: any) => unknown> = {}, tickets: Ticket[] = []) {
    const { backend } = start('', { tickets, handlers });
    expect(await screen.findByRole('main')).toBeInTheDocument();
    app.openBoard('p1');
    await screen.findByRole('button', { name: /^(Nouveau|New) ticket$/ });
    return backend;
  }
  const plus = () => screen.getByRole('button', { name: 'Nouveau ticket' });
  const title = () => screen.getByRole('textbox', { name: 'Titre du ticket' });

  it('adds a ticket in a large window: long description pasted, Ctrl+Enter adds it, the focus goes back to « + »', async () => {
    const made = ticket({ id: 't9', key: 'DEM-9', title: 'Un long ticket' });
    const backend = await onBoard({ ticket_create: () => made });
    await userEvent.click(plus());
    const dialog = await screen.findByRole('dialog', { name: 'Nouveau ticket' });
    expect(dialog.style.getPropertyValue('--w')).toBe('760px');
    expect(title()).toHaveFocus();
    // The column holds no form of its own.
    expect(within(screen.getByRole('region', { name: 'À faire' })).queryByRole('textbox')).toBeNull();
    const long = Array.from(
      { length: 60 },
      (_, i) => `Étape ${i + 1} : une phrase assez longue pour remplir la ligne et obliger à défiler`,
    ).join('\n');
    await userEvent.type(title(), 'Un long ticket');
    await userEvent.click(screen.getByRole('textbox', { name: 'Description' }));
    await userEvent.paste(long);
    await userEvent.keyboard('{Control>}{Enter}{/Control}');
    await waitFor(() => expect(screen.queryByRole('dialog', { name: 'Nouveau ticket' })).toBeNull());
    expect(backend.called('ticket_create')[0].args.draft).toMatchObject({ title: 'Un long ticket', description: long });
    expect(await screen.findByText('DEM-9')).toBeInTheDocument();
    expect(app.modal).toBeNull();
    expect(plus()).toHaveFocus();
  });

  it('edits a ticket from its card in the same window, its fields filled, and gives the focus back to the card', async () => {
    const backend = await onBoard({ ticket_update: (a: any) => ({ ...THE_TICKET, title: a.draft.title }) }, [THE_TICKET]);
    const card = screen.getByRole('button', { name: /DEM-1/ });
    await userEvent.click(card);
    const dialog = await screen.findByRole('dialog', { name: 'Modifier DEM-1' });
    expect(title()).toHaveValue('Ajouter le fichier');
    expect(within(dialog).getByRole('textbox', { name: 'Description' })).toHaveValue('Un fichier');
    expect(dialog.querySelector('.hint')).toHaveTextContent('Ctrl+Entrée pour enregistrer');
    await userEvent.type(title(), ' du ticket');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Enregistrer' }));
    await waitFor(() => expect(screen.queryByRole('dialog', { name: 'Modifier DEM-1' })).toBeNull());
    expect(backend.called('ticket_update')[0].args.draft.title).toBe('Ajouter le fichier du ticket');
    expect(await screen.findByText('Ajouter le fichier du ticket')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /DEM-1/ })).toHaveFocus();
  });

  it('makes the ticket in the project it was opened from when another is selected while it is written', async () => {
    const other = project({ id: 'p2', name: 'autre', path: 'C:\\code\\autre' });
    const { backend } = start('', { projects: [project(), other], handlers: { ticket_create: () => ticket({ id: 't9', key: 'DEM-9' }) } });
    expect(await screen.findByRole('main')).toBeInTheDocument();
    app.openBoard('p1');
    await userEvent.click(await screen.findByRole('button', { name: 'Nouveau ticket' }));
    await screen.findByRole('dialog', { name: 'Nouveau ticket' });
    await userEvent.type(title(), 'Dans le premier');
    // A click on a notification of the other project: its board takes the place of this one, the window stays.
    app.selectProject('p2');
    await waitFor(() => expect(app.ui.activeProject).toBe('p2'));
    expect(screen.getByRole('dialog', { name: 'Nouveau ticket' })).toBeInTheDocument();
    expect(title()).toHaveValue('Dans le premier');
    await userEvent.keyboard('{Control>}{Enter}{/Control}');
    await waitFor(() => expect(screen.queryByRole('dialog', { name: 'Nouveau ticket' })).toBeNull());
    expect(backend.called('ticket_create')[0].args.projectId).toBe('p1');
  });

  it('asks before Escape drops what was typed, comes back to it on « Annuler », and closes on « Abandonner »', async () => {
    await onBoard({});
    await userEvent.click(plus());
    await screen.findByRole('dialog', { name: 'Nouveau ticket' });
    await userEvent.type(title(), 'Un début');
    await userEvent.click(screen.getByRole('textbox', { name: 'Description' }));
    await userEvent.paste('Le fond du sujet');
    await userEvent.keyboard('{Escape}');
    const ask = await screen.findByRole('dialog', { name: 'Abandonner les modifications ?' });
    // The confirmation is on its own: the window is back once it is dismissed, with everything it had.
    expect(screen.queryByRole('dialog', { name: 'Nouveau ticket' })).toBeNull();
    await userEvent.click(within(ask).getByRole('button', { name: 'Annuler' }));
    await screen.findByRole('dialog', { name: 'Nouveau ticket' });
    expect(title()).toHaveValue('Un début');
    expect(screen.getByRole('textbox', { name: 'Description' })).toHaveValue('Le fond du sujet');
    expect(title()).toHaveFocus();
    // Agreed to: gone, and the focus where it came from.
    await userEvent.keyboard('{Escape}');
    await userEvent.click(
      within(await screen.findByRole('dialog', { name: 'Abandonner les modifications ?' })).getByRole('button', { name: 'Abandonner' }),
    );
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(app.modal).toBeNull();
    expect(plus()).toHaveFocus();
  });

  it('closes at once on Escape when nothing was typed', async () => {
    await onBoard({});
    await userEvent.click(plus());
    await screen.findByRole('dialog', { name: 'Nouveau ticket' });
    await userEvent.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(plus()).toHaveFocus();
  });

  it('comes back to the ticket being written, all its fields kept, once quitting is cancelled', async () => {
    await onBoard({});
    await userEvent.click(plus());
    await screen.findByRole('dialog', { name: 'Nouveau ticket' });
    await userEvent.type(title(), 'Un début');
    await userEvent.click(screen.getByRole('textbox', { name: "Critères d'acceptation" }));
    await userEvent.paste('Premier\nSecond');
    await userEvent.click(screen.getByRole('button', { name: '8' }));
    emit({ type: 'quitRequested', unsaved: 1 });
    const ask = await screen.findByRole('dialog', { name: 'Quitter Escouade ?' });
    await userEvent.click(within(ask).getByRole('button', { name: 'Annuler' }));
    await screen.findByRole('dialog', { name: 'Nouveau ticket' });
    expect(title()).toHaveValue('Un début');
    expect(screen.getByRole('textbox', { name: "Critères d'acceptation" })).toHaveValue('Premier\nSecond');
    expect(screen.getByRole('button', { name: '8' })).toHaveAttribute('aria-pressed', 'true');
  });

  it('keeps the shortcuts of the app out of the window', async () => {
    await onBoard({});
    await userEvent.click(plus());
    await screen.findByRole('dialog', { name: 'Nouveau ticket' });
    // Ctrl+K would open the search of the conversations over what is being written.
    await userEvent.keyboard('{Control>}k{/Control}');
    expect(app.modal).toMatchObject({ kind: 'ticket' });
  });

  it('is written in English, hint included', async () => {
    setLang('en');
    await onBoard({});
    await userEvent.click(screen.getByRole('button', { name: 'New ticket' }));
    const dialog = await screen.findByRole('dialog', { name: 'New ticket' });
    expect(within(dialog).getByRole('textbox', { name: 'Ticket title' })).toHaveFocus();
    expect(dialog.querySelector('.hint')).toHaveTextContent('Ctrl+Enter to add');
    expect(within(dialog).getByRole('button', { name: 'Add' })).toBeDisabled();
    expect(within(dialog).getByRole('textbox', { name: 'Acceptance criteria' })).toBeInTheDocument();
  });
});
