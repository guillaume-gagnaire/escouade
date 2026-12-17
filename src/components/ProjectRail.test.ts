import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { tick } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { teams, type TeamView } from '../lib/teams.svelte';
import { viewUnsaved } from '../lib/vscode/unsaved.svelte';
import { setLang } from '../lib/i18n';
import { menu } from '../lib/menu.svelte';
import { adding, joining } from '../lib/servers.svelte';
import { onboarding } from '../lib/onboarding.svelte';
import { discover, resetDiscover } from '../lib/discover.svelte';
import { initials } from '../lib/project-rail';
import { handleShortcut } from '../lib/shortcuts';
import { app } from '../lib/state.svelte';
import { PROJECT_COLORS } from '../lib/theme';
import { agent, fakeBackend, gitInfo, project, resetApp } from '../test/ipc';
import ConfirmModal from './modals/ConfirmModal.svelte';
import ProjectRail from './ProjectRail.svelte';
import { inboxViews } from '../lib/inbox/views.svelte';
import { inbox } from '../lib/inbox/inbox.svelte';

const tile = (name: string | RegExp) => screen.getByRole('tab', { name: typeof name === 'string' ? new RegExp(`^${name}`) : name });
const tiles = () => screen.getAllByRole('tab');

async function closeProjectFromMenu(name: string) {
  await fireEvent.contextMenu(tile(name));
  menu.open!.items.find((i) => i.label.startsWith('Fermer le projet'))!.onClick!();
  if (app.modal?.kind !== 'confirm') throw new Error('no confirmation');
  render(ConfirmModal, app.modal);
  await userEvent.click(screen.getByRole('button', { name: 'Fermer le projet' }));
}

describe('initials', () => {
  it('takes the initials of the first two words, else the first two letters', () => {
    expect(initials('demo-api')).toBe('DA');
    expect(initials('mobile-app')).toBe('MA');
    expect(initials('studio_web front')).toBe('SW');
    expect(initials('infra')).toBe('In');
    expect(initials('x')).toBe('X');
    expect(initials('élan-vital')).toBe('ÉV');
  });
});

describe('ProjectRail', () => {
  beforeEach(() => {
    resetApp({
      projects: [project(), project({ id: 'p2', name: 'studio-web', color: PROJECT_COLORS[1] }), project({ id: 'p3', name: 'infra' })],
      agents: [
        agent({ status: 'waiting' }),
        agent({ id: 'a2', status: 'waiting' }),
        agent({ id: 'b1', projectId: 'p2', status: 'running' }),
        agent({ id: 'b2', projectId: 'p2', status: 'running' }),
      ],
    });
    menu.close();
  });

  // ESC-513: the views of what waits elsewhere count on the box's one tile (ESC-510), besides its requests and its agents
  // stopped (those of « N en attente »), their blocking views counted once with their agent; nothing with the server off.
  it('counts the views of the box on its tile, once, and nothing while the MCP server is off', async () => {
    const view = (key: string, group: string, agentId: string | null = null) => ({
      key,
      group,
      agentId,
      snoozedUntil: null,
      projectId: 'p1',
    });
    fakeBackend({
      inbox_list: () => ({ enabled: true, asks: [], open: 0 }),
      inbox_views: () => ({
        enabled: true,
        views: [view('req:a1:r1', 'stopped', 'a1'), view('ticket:t1', 'today'), view('docs:p1', 'earlier')],
        blocking: 1,
        total: 3,
      }),
    });
    app.settings = { ...app.settings, mcpEnabled: true };
    await inbox.load();
    await inboxViews.load();
    render(ProjectRail);
    // Two agents stop (a1, a2): the view of a1's request is not counted again; the ticket and the docs are.
    expect(screen.getByTestId('inbox-count')).toHaveTextContent('4');
    inbox.reset();
    inboxViews.reset();
  });

  it('has a tile per open project, in their order, with their colour and their two letters', () => {
    fakeBackend();
    render(ProjectRail);
    expect(screen.getByRole('tablist', { name: 'Projets ouverts' })).toBeInTheDocument();
    // Their letters and badges, their labels (ESC-168) aside.
    const shown = (t: HTMLElement) => {
      const c = t.cloneNode(true) as HTMLElement;
      c.querySelector('.lbl')?.remove();
      return c.textContent?.replace(/\s+/g, '');
    };
    expect(tiles().map(shown)).toEqual(['DA2', 'SW', 'In']);
    expect(tile('studio-web').style.getPropertyValue('--c')).toBe(PROJECT_COLORS[1]);
  });

  it('marks the active project, aria-selected, and none behind « Vue d’ensemble », whose own tile is pressed', async () => {
    fakeBackend();
    render(ProjectRail);
    expect(tile('demo-api')).toHaveAttribute('aria-selected', 'true');
    expect(tile('studio-web')).toHaveAttribute('aria-selected', 'false');
    // Only the active one is in the tab order; the arrows move along the others.
    expect(tile('demo-api')).toHaveAttribute('tabindex', '0');
    expect(tile('studio-web')).toHaveAttribute('tabindex', '-1');
    const overview = screen.getByRole('button', { name: 'Vue d’ensemble' });
    expect(overview).toHaveAttribute('aria-pressed', 'false');
    await userEvent.click(overview);
    expect(app.ui.view).toBe('overview');
    expect(overview).toHaveAttribute('aria-pressed', 'true');
    expect(tile('demo-api')).toHaveAttribute('aria-selected', 'false');
  });

  it('shows the agents waiting in an amber pill, at work in a dot, and says them to a screen reader', () => {
    fakeBackend();
    app.git = { p1: gitInfo({ total: 7 }) };
    render(ProjectRail);
    expect(tile('demo-api').querySelector('.ask')).toHaveTextContent('2');
    expect(tile('demo-api').querySelector('.busy')).toBeNull();
    expect(tile('studio-web').querySelector('.busy')).not.toBeNull();
    expect(tile('studio-web').querySelector('.ask')).toBeNull();
    expect(tile('demo-api')).toHaveAccessibleName('demo-api, 2 en attente, Δ 7');
    expect(tile('studio-web')).toHaveAccessibleName('studio-web, 2 au travail');
  });

  it('puts the name, Ctrl 1…9, what waits and works and the Δ in a tooltip beside the tile', () => {
    fakeBackend();
    app.git = { p1: gitInfo({ total: 7 }) };
    render(ProjectRail);
    expect(tile('demo-api')).toHaveAttribute(
      'data-tip',
      'demo-api (Ctrl 1)\n2 agents attendent ta réponse\nΔ 7 · modifications non commitées',
    );
    expect(tile('studio-web')).toHaveAttribute('data-tip', 'studio-web (Ctrl 2)\n2 agents travaillent');
    expect(tile('infra')).toHaveAttribute('data-tip', 'infra (Ctrl 3)\nRien en cours, rien de modifié');
  });

  it('marks a private project with a lock on its tile, said in its tooltip (choice 28)', () => {
    fakeBackend();
    app.projects[2] = { ...app.projects[2], private: true };
    render(ProjectRail);
    expect(tile('infra').querySelector('.lock [data-icon="lock"]')).not.toBeNull();
    expect(tile('infra')).toHaveAccessibleName('infra, privé');
    expect(tile('infra').dataset.tip).toContain('Projet privé');
    expect(tile('demo-api').querySelector('.lock')).toBeNull();
  });

  it('rings a project with an agent to look at, in the colour of what happened, and says who in its tooltip', async () => {
    fakeBackend();
    render(ProjectRail);
    expect(tile('studio-web')).not.toHaveClass('alert');
    app.attention = { b1: true };
    app.agents.b1 = { ...app.agents.b1, status: 'error' };
    await tick();
    expect(tile('studio-web')).toHaveClass('alert');
    expect(tile('studio-web').style.getPropertyValue('--alert')).toBe('var(--del)');
    expect(tile('studio-web').dataset.tip).toContain('À voir : refacto-auth');
    // The active project's tile does not: its agent's card does.
    app.attention = { a1: true };
    await tick();
    expect(tile('demo-api')).not.toHaveClass('alert');
  });

  it('changes project by a click, and by Ctrl+1…9, on an AZERTY keyboard too', async () => {
    fakeBackend();
    render(ProjectRail);
    await userEvent.click(tile('studio-web'));
    expect(app.ui.activeProject).toBe('p2');
    await tick();
    expect(tile('studio-web')).toHaveAttribute('aria-selected', 'true');
    // AZERTY: the key « 3 » gives « " », its code is still Digit3.
    expect(handleShortcut(new KeyboardEvent('keydown', { key: '"', code: 'Digit3', ctrlKey: true }), false)).toBe(true);
    expect(app.ui.activeProject).toBe('p3');
  });

  it('brings the active tile into view, however its project was chosen', async () => {
    fakeBackend();
    const seen = vi.fn();
    Element.prototype.scrollIntoView = seen;
    render(ProjectRail);
    seen.mockClear();
    app.selectProject('p3');
    await tick();
    expect(seen).toHaveBeenCalled();
    expect(seen.mock.contexts.at(-1)).toBe(tile('infra'));
  });

  it('moves along the tiles with the arrows', async () => {
    fakeBackend();
    render(ProjectRail);
    tile('demo-api').focus();
    await fireEvent.keyDown(tile('demo-api'), { key: 'ArrowDown' });
    expect(tile('studio-web')).toHaveFocus();
    await fireEvent.keyDown(tile('studio-web'), { key: 'End' });
    expect(tile('infra')).toHaveFocus();
  });

  it('reorders by Alt+↑ and Alt+↓ and saves the order, the tile keeping the focus', async () => {
    const backend = fakeBackend();
    render(ProjectRail);
    tile('studio-web').focus();
    await fireEvent.keyDown(tile('studio-web'), { key: 'ArrowUp', altKey: true });
    expect(app.projects.map((p) => p.id)).toEqual(['p2', 'p1', 'p3']);
    expect(backend.called('reorder_projects').at(-1)?.args).toEqual({ ids: ['p2', 'p1', 'p3'] });
    await tick();
    await Promise.resolve();
    expect(tile('studio-web')).toHaveFocus();
    // Nothing past the top.
    await fireEvent.keyDown(tile('studio-web'), { key: 'ArrowUp', altKey: true });
    expect(backend.called('reorder_projects')).toHaveLength(1);
    await fireEvent.keyDown(tile('studio-web'), { key: 'ArrowDown', altKey: true });
    expect(app.projects.map((p) => p.id)).toEqual(['p1', 'p2', 'p3']);
  });

  it('reorders by drag and drop, the dragged tile hollow and a line where it lands, and saves the order', async () => {
    const backend = fakeBackend();
    render(ProjectRail);
    const rect = (top: number) => ({ top, bottom: top + 36, height: 36, left: 8, right: 44, width: 36, x: 8, y: top }) as DOMRect;
    tiles().forEach((t, i) => (t.getBoundingClientRect = () => rect(10 + i * 44)));
    await fireEvent.dragStart(tile('demo-api'));
    expect(tile('demo-api')).toHaveClass('dragging');
    // Over the lower half of the last tile: after it.
    await fireEvent.dragOver(tile('infra'), { clientY: 10 + 2 * 44 + 30 });
    expect(document.querySelector('.drop')).not.toBeNull();
    await fireEvent.drop(tile('infra'));
    expect(app.projects.map((p) => p.id)).toEqual(['p2', 'p3', 'p1']);
    expect(backend.called('reorder_projects').at(-1)?.args).toEqual({ ids: ['p2', 'p3', 'p1'] });
    expect(document.querySelector('.drop')).toBeNull();
  });

  it('opens the project’s menu on a right click, with Monter and Descendre', async () => {
    fakeBackend();
    render(ProjectRail);
    await fireEvent.contextMenu(tile('studio-web'));
    const labels = menu.open!.items.filter((i) => !i.separator).map((i) => i.label);
    expect(labels).toEqual([
      'Renommer…',
      'Couleur',
      'Activer le worktree par agent',
      'Réglages du projet…',
      'Ouvrir le dossier',
      'Monter',
      'Descendre',
      'Fermer le projet…',
    ]);
    expect(menu.open!.items.find((i) => i.label === 'Monter')).toMatchObject({ hint: 'Alt ↑', disabled: false });
    menu.open!.items.find((i) => i.label === 'Monter')!.onClick!();
    expect(app.projects.map((p) => p.id)).toEqual(['p2', 'p1', 'p3']);
    // The first can go no higher, the last no lower.
    await fireEvent.contextMenu(tile('studio-web'));
    expect(menu.open!.items.find((i) => i.label === 'Monter')!.disabled).toBe(true);
    await fireEvent.contextMenu(tile('infra'));
    expect(menu.open!.items.find((i) => i.label === 'Descendre')!.disabled).toBe(true);
  });

  it('sets a project’s color from its menu', async () => {
    const backend = fakeBackend();
    render(ProjectRail);
    await fireEvent.contextMenu(tile('studio-web'));
    const colors = menu.open!.items.find((i) => i.label === 'Couleur')!.colors!;
    expect(colors.values).toEqual(PROJECT_COLORS);
    expect(colors.selected).toBe(PROJECT_COLORS[1]);
    colors.onPick(PROJECT_COLORS[3]);
    expect(app.projects.find((p) => p.id === 'p2')?.color).toBe(PROJECT_COLORS[3]);
    expect(backend.called('update_project')[0].args.project).toMatchObject({ id: 'p2', color: PROJECT_COLORS[3] });
  });

  it('opens the project’s folder from its menu, and says why when the core refuses it (audit SEC-12)', async () => {
    const why =
      '« \\\\attaquant\\partage » est hors des dossiers des projets, de leurs worktrees et du dossier de données d’Escouade : Escouade ne le fait pas ouvrir par le système.';
    const backend = fakeBackend({
      open_path: () => {
        throw why;
      },
    });
    render(ProjectRail);
    await fireEvent.contextMenu(tile('studio-web'));
    menu.open!.items.find((i) => i.label === 'Ouvrir le dossier')!.onClick!();
    expect(backend.called('open_path')[0].args.path).toBe(app.projects.find((p) => p.id === 'p2')!.path);
    await vi.waitFor(() => expect(app.toasts.map((t) => [t.text, t.kind])).toContainEqual([why, 'error']));
  });

  it('opens the settings of a project from its menu', async () => {
    fakeBackend();
    render(ProjectRail);
    await fireEvent.contextMenu(tile('studio-web'));
    menu.open!.items.find((i) => i.label === 'Réglages du projet…')!.onClick!();
    expect(app.modal).toEqual({ kind: 'settings', page: 'project', projectId: 'p2' });
  });

  it('closes a project once the backend removed it, its history kept', async () => {
    const backend = fakeBackend();
    render(ProjectRail);
    await closeProjectFromMenu('studio-web');
    expect(backend.called('remove_project')[0].args).toEqual({ id: 'p2', erase: false });
    expect(app.projects.map((p) => p.id)).toEqual(['p1', 'p3']);
  });

  it('asks to save a closed project’s files modified in the VS Code view, then forgets its editor', async () => {
    const backend = fakeBackend({ set_unsaved: () => null, fs_tree: () => ({ root: 'C:/code/studio-web', files: [], truncated: false }) });
    viewUnsaved.serve({ save: async () => (viewUnsaved.set([]), true), revert: async () => {}, forget: async () => {} });
    await app.openEditor({ projectId: 'p2', source: 'project', path: 'x.ts' });
    viewUnsaved.set([{ projectId: 'p2', source: 'project', path: 'x.ts', uri: 'file:///c:/code/studio-web/x.ts' }]);
    render(ProjectRail);
    await fireEvent.contextMenu(tile('studio-web'));
    menu.open!.items.find((i) => i.label.startsWith('Fermer le projet'))!.onClick!();
    await (app.modal as any).onConfirm(false);
    expect(app.modal).toMatchObject({ title: 'Enregistrer les modifications de « x.ts » ?', confirm: 'Enregistrer' });
    await (app.modal as any).onConfirm(false);
    expect(app.editor.p2).toBeUndefined();
    expect(backend.called('remove_project')[0].args).toEqual({ id: 'p2', erase: false });
    expect(backend.called('set_unsaved').at(-1)?.args).toEqual({ count: 0 });
  });

  it('stops the launch commands of a closed project without calling it a crash', async () => {
    const run = { id: 'c9', name: 'Front', command: 'npm run dev', shell: 'pwsh', cwd: '' };
    resetApp({ projects: [project(), project({ id: 'p2', name: 'studio-web', runCommands: [run] })] });
    app.launches.c9 = { status: 'running', ptyId: 't9', name: 'Front', stopping: false, code: null, startedAt: 1 };
    let stoppingDuringRemoval = false;
    const backend = fakeBackend({ remove_project: () => void (stoppingDuringRemoval = app.launches.c9.stopping) });
    render(ProjectRail);
    await closeProjectFromMenu('studio-web');
    expect(stoppingDuringRemoval).toBe(true);
    expect(backend.called('term_kill')[0].args).toEqual({ id: 't9' });
    expect(app.launches.c9).toBeUndefined();
  });

  it('keeps the project when the backend could not remove it', async () => {
    fakeBackend({
      remove_project: () => {
        throw new Error('projet verrouillé');
      },
    });
    render(ProjectRail);
    await closeProjectFromMenu('studio-web');
    expect(app.projects.map((p) => p.id)).toEqual(['p1', 'p2', 'p3']);
    expect(app.toasts.at(-1)?.text).toMatch(/projet verrouillé/);
  });

  it('opens the assistant from « + » when no project was closed', async () => {
    fakeBackend({ closed_projects: () => [] });
    render(ProjectRail);
    await userEvent.click(screen.getByRole('button', { name: 'Ajouter un projet' }));
    expect(app.modal).toEqual({ kind: 'newProject' });
  });

  it('opens a menu from « + » with the closed projects to reopen, and all of them in the settings (choice 47)', async () => {
    const closed = { id: 'old', name: 'legacy-billing', color: PROJECT_COLORS[6], path: 'C:\\code\\legacy', worktreePerAgent: false };
    fakeBackend({
      closed_projects: () => [
        { ...closed, agents: 23, tickets: 0, lastActivity: 1, closedAt: Date.UTC(2026, 9, 18, 12), size: 10, unreadable: false },
      ],
    });
    render(ProjectRail);
    await userEvent.click(screen.getByRole('button', { name: 'Ajouter un projet' }));
    const items = menu.open!.items.filter((i) => !i.separator);
    expect(items.map((i) => i.label)).toEqual([
      'Ajouter un projet…',
      'legacy-billing',
      'Tous les projets fermés…',
      'Ajouter un serveur',
      'Rejoindre une équipe…',
    ]);
    expect(items[1]).toMatchObject({ swatch: PROJECT_COLORS[6], hint: 'Rouvrir', detail: 'Fermé le 18 octobre 2026' });
    items[1].onClick!();
    expect(app.modal).toEqual({ kind: 'newProject', path: 'C:\\code\\legacy', historyId: 'old' });
    items[2].onClick!();
    expect(app.modal).toEqual({ kind: 'settings', page: 'allProjects' });
    // « Ajouter un serveur » (ESC-537, direction B: in the menu of « + »; EX-1: Réglages › Serveurs, its one field).
    items[3].onClick!();
    expect(app.modal).toEqual({ kind: 'settings', page: 'servers' });
    // « Rejoindre une équipe… » (MT-7, docs/TEAM-MULTI.md § 12.2): Réglages › Serveurs on « Rejoindre avec un code ».
    items[4].onClick!();
    expect(app.modal).toEqual({ kind: 'settings', page: 'servers' });
    expect(joining).toEqual({ open: true, server: '', team: '', code: '' });
    expect(adding.open).toBe(false);
    joining.open = false;
    items[0].onClick!();
    expect(app.modal).toEqual({ kind: 'newProject' });
  });

  it('has the stats and the settings at its bottom, the stats a toggle back to the project', async () => {
    fakeBackend();
    render(ProjectRail);
    const stats = screen.getByRole('button', { name: 'Stats' });
    await userEvent.click(stats);
    expect(app.ui.view).toBe('stats');
    expect(stats).toHaveAttribute('aria-pressed', 'true');
    await userEvent.click(stats);
    expect(app.ui.view).toBe('project');
    await userEvent.click(screen.getByRole('button', { name: 'Réglages (Ctrl+,)' }));
    expect(app.modal).toEqual({ kind: 'settings' });
  });

  it('keeps « + », « Aide » and the settings alone at the first start (choice 49, ESC-504)', () => {
    resetApp({ projects: [] });
    fakeBackend();
    render(ProjectRail);
    const rail = screen.getByRole('navigation', { name: 'Projets' });
    expect(
      within(rail)
        .getAllByRole('button')
        .map((b) => b.getAttribute('aria-label')),
    ).toEqual(['Ajouter un projet', 'Aide', 'Réglages (Ctrl+,)']);
    expect(screen.queryByRole('tablist')).not.toBeInTheDocument();
  });

  it('draws icons, no character, on the tiles of what no project owns', () => {
    fakeBackend();
    render(ProjectRail);
    const rail = screen.getByRole('navigation', { name: 'Projets' });
    const icons = [...rail.querySelectorAll(':scope > button [data-icon]')].map((i) => i.getAttribute('data-icon'));
    expect(icons).toEqual(['overview', 'plus', 'info', 'stats', 'puzzle', 'sliders']);
  });

  it('opens « Aide »: the first launch again, the discovery, the documentation and a problem to report (ESC-504, ESC-506)', async () => {
    const backend = fakeBackend({
      onboarding_act: () => ({
        open: true,
        trigger: 'redo',
        steps: [{ id: 'harness', status: 'done' }],
        resumeAt: 'harness',
        started: true,
        finished: false,
        askTelemetryAgain: false,
      }),
    });
    render(ProjectRail);
    await userEvent.click(screen.getByRole('button', { name: 'Aide' }));
    expect(menu.open?.items.filter((i) => !i.separator).map((i) => i.label)).toEqual([
      'Premier lancement',
      'À découvrir',
      'Documentation',
      'Signaler un problème',
    ]);
    menu.open?.items[0].onClick?.();
    await waitFor(() => expect(onboarding.shown).toBe(true));
    expect(backend.called('onboarding_act')[0].args).toEqual({ act: { kind: 'redo' } });
    expect(onboarding.at).toBe('harness');
    onboarding.shown = false;
  });

  it('puts a dot on « Aide » while something is left to discover, and « À découvrir » opens the map (ESC-506)', async () => {
    fakeBackend({ discover_view: () => discover.view });
    discover.view = { items: [], hidden: false, done: 2, total: 17, dot: true, tips: [], band: null };
    render(ProjectRail);
    const help = screen.getByRole('button', { name: 'Aide' });
    expect(help.querySelector('[data-testid="help-dot"]')).not.toBeNull();
    expect(help).toHaveAccessibleDescription('Il reste des choses à découvrir');
    await userEvent.click(help);
    const item = menu.open?.items.find((i) => i.label === 'À découvrir');
    expect(item?.detail).toBe('2 sur 17 : la voix, le Kanban, les PR…');
    item?.onClick?.();
    expect(app.ui.view).toBe('discover');
    // « Tout masquer »: no dot, the map still there.
    discover.view = { ...discover.view, hidden: true, dot: false };
    await waitFor(() => expect(help.querySelector('[data-testid="help-dot"]')).toBeNull());
    resetDiscover();
  });
});

describe('ProjectRail with more projects than it shows', () => {
  beforeEach(() => {
    resetApp({
      projects: Array.from({ length: 12 }, (_, i) => project({ id: `p${i + 1}`, name: `projet-${i + 1}` })),
      agents: [agent({ id: 'w', projectId: 'p12', status: 'waiting' })],
    });
    menu.close();
  });

  /** The list shows the first `shown` tiles, 44 px apart. */
  function layout(shown: number) {
    const list = screen.getByRole('tablist');
    Object.defineProperty(list, 'clientHeight', { configurable: true, value: shown * 44 });
    tiles().forEach((t, i) => {
      Object.defineProperty(t, 'offsetTop', { configurable: true, value: i * 44 });
      Object.defineProperty(t, 'offsetHeight', { configurable: true, value: 36 });
    });
    return list;
  }

  it('signals a project out of view that waits, below the list, and brings it into view on a click', async () => {
    fakeBackend();
    const seen = vi.fn();
    Element.prototype.scrollIntoView = seen;
    render(ProjectRail);
    const list = layout(8);
    await fireEvent.scroll(list);
    const more = screen.getByRole('button', { name: 'projet-12 : 1 en attente, plus bas' });
    expect(more).toHaveTextContent('1');
    expect(more.querySelector('[data-icon="down"]')).not.toBeNull();
    expect(list).toHaveClass('more-down');
    expect(list).not.toHaveClass('more-up');
    await userEvent.click(more);
    expect(seen.mock.contexts.at(-1)).toBe(tile('projet-12'));
    // Scrolled to the end: in view, nothing to signal.
    list.scrollTop = 4 * 44;
    await fireEvent.scroll(list);
    expect(screen.queryByRole('button', { name: /plus bas/ })).not.toBeInTheDocument();
    expect(list).toHaveClass('more-up');
  });
});

describe('ProjectRail in English', () => {
  beforeEach(() => {
    resetApp({ projects: [project(), project({ id: 'p2', name: 'studio-web' })], agents: [agent({ status: 'waiting' })] });
    setLang('en');
    menu.close();
  });

  it('names its tiles, its tooltips and the project’s menu in English', async () => {
    fakeBackend();
    app.git = { p1: gitInfo({ total: 3 }) };
    render(ProjectRail);
    expect(screen.getByRole('navigation', { name: 'Projects' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Overview' })).toHaveAttribute(
      'data-tip',
      'Overview (Ctrl Shift A)\nEvery agent of every project',
    );
    expect(screen.getByRole('button', { name: 'Add a project' })).toHaveAttribute('data-tip', 'Add a project\nOr reopen a closed project');
    expect(screen.getByRole('button', { name: 'Settings (Ctrl+,)' })).toHaveAttribute('data-tip', 'Settings (Ctrl ,)');
    expect(tile('demo-api')).toHaveAttribute('data-tip', 'demo-api (Ctrl 1)\n1 agent waiting for you\nΔ 3 · uncommitted changes');
    expect(tile('studio-web')).toHaveAttribute('data-tip', 'studio-web (Ctrl 2)\nNothing running, nothing changed');
    await fireEvent.contextMenu(tile('demo-api'));
    const labels = menu.open!.items.map((i) => i.label);
    expect(labels).toEqual(
      expect.arrayContaining(['Rename…', 'Color', 'Project settings…', 'Open the folder', 'Move up', 'Move down', 'Close the project…']),
    );
    expect(labels).toContain('Turn on a worktree per agent');
    menu.open!.items.find((i) => i.label === 'Rename…')!.onClick!();
    expect(app.modal).toMatchObject({ kind: 'rename', title: 'Rename the project' });
  });
});

// TU-5: the team's tile, borrowed from direction A of docs/TEAM-UX.md, opens the team's window without a project in hand;
// its pill counts the requests to enter.
describe('the team’s tile', () => {
  const acme = (admissions: number): TeamView =>
    ({
      id: 'acme',
      name: 'Acme',
      server: 'team.acme.fr',
      joined: true,
      role: 'admin',
      alarm: null,
      admissions: Array.from({ length: admissions }, (_, i) => ({ invitation: `${i}`, kind: 'member', role: 'member', words: [] })),
    }) as unknown as TeamView;

  beforeEach(() => {
    resetApp({ projects: [] });
    fakeBackend();
  });
  afterEach(() => {
    teams.list = [];
    app.modal = null;
  });

  it('opens the team’s window, even with no project, and counts what waits in its pill', async () => {
    teams.list = [acme(2)];
    render(ProjectRail);
    const tile = screen.getByTestId('team-tile');
    expect(tile).toHaveAccessibleName('Acme, 2 en attente');
    expect(tile).toHaveTextContent('A');
    expect(screen.getByTestId('team-tile-count')).toHaveTextContent('2');
    expect(tile).toHaveAttribute('aria-pressed', 'false');
    await userEvent.click(tile);
    expect(app.modal).toEqual({ kind: 'team', teamId: 'acme' });
    expect(tile).toHaveAttribute('aria-pressed', 'true');
  });

  it('keeps the box « À toi » in reach without a project: a request to enter the team waits there (MT-6)', () => {
    resetApp({ projects: [] });
    fakeBackend();
    app.settings.mcpEnabled = true;
    teams.list = [acme(1)];
    const { unmount } = render(ProjectRail);
    expect(screen.getByTestId('inbox-tile')).toBeInTheDocument();
    unmount();
    teams.list = [];
    render(ProjectRail);
    expect(screen.queryByTestId('inbox-tile')).toBeNull();
  });

  it('has no pill when nothing waits, and no tile without a team', async () => {
    teams.list = [acme(0)];
    const { unmount } = render(ProjectRail);
    expect(screen.getByTestId('team-tile')).toHaveAccessibleName('Acme');
    expect(screen.queryByTestId('team-tile-count')).toBeNull();
    unmount();
    teams.list = [];
    render(ProjectRail);
    expect(screen.queryByTestId('team-tile')).toBeNull();
  });
});
