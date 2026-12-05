import { fireEvent, render, screen, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { tick } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

// The cards' test launches have logs (xterm.js): none in jsdom.
vi.mock('../../lib/terminals', () => ({
  launchLog: () => ({
    term: { cols: 80, rows: 24, buffer: { active: { cursorY: 0 } }, write: (_: unknown, done?: () => void) => done?.() },
    fit: { fit() {} },
  }),
  disposeLog() {},
}));

import { setLang } from '../../lib/i18n';
import { menu } from '../../lib/menu.svelte';
import { app } from '../../lib/state.svelte';
import { agent, board, fakeBackend, project, resetApp, ticket, ticketPr } from '../../test/ipc';
import Board from './Board.svelte';

const col = (name: string) => screen.getByRole('region', { name });

describe('Board', () => {
  beforeEach(() => {
    resetApp({
      tickets: [
        ticket(),
        ticket({ id: 't2', key: 'DEM-2', title: 'Deuxième', rank: 2 }),
        ticket({ id: 't3', key: 'DEM-3', title: 'En route', column: 'doing', agentId: 'a1', iteration: 1, startedAt: 1 }),
      ],
    });
    app.enginesFound = ['claude'];
  });

  it('says while the commands of its .escouade.yml wait for the user, and leads to them (ESC-146)', async () => {
    fakeBackend();
    const waiting = {
      local: [],
      trusted: '',
      file: { keys: ['launch'], values: {}, warnings: [], error: null, version: 1, pending: { hash: 'h', commands: { launch: [] } } },
    };
    app.projects[0].shared = waiting;
    render(Board, { project: app.projects[0] });
    expect(screen.getByText('Les commandes de .escouade.yml attendent ton accord : elles ne tournent pas encore.')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Les lire' }));
    expect(app.modal).toEqual({ kind: 'settings', page: 'team', projectId: 'p1', at: 'shared' });
  });

  it('says nothing of a .escouade.yml whose commands are trusted', () => {
    fakeBackend();
    render(Board, { project: app.projects[0] });
    expect(screen.queryByText(/attendent ton accord/)).toBeNull();
  });

  it('shows the four columns with their counts and the board header', () => {
    fakeBackend();
    render(Board, { project: app.projects[0] });
    expect(within(col('À faire')).getByText('2', { selector: '.count' })).toBeInTheDocument();
    expect(within(col('En cours')).getByText('DEM-3')).toBeInTheDocument();
    expect(within(col('À tester')).getByText('Rien à tester')).toBeInTheDocument();
    expect(within(col('Terminé')).getByText('Aucun ticket terminé')).toBeInTheDocument();
    expect(screen.getByText('3 tickets · 1 en boucle')).toBeInTheDocument();
    // The project's name before its counts, the whole line in its tooltip when it is cut.
    expect(screen.getByText('3 tickets · 1 en boucle').closest('.crumbs')).toHaveAttribute(
      'data-tip',
      'demo-api · 3 tickets · 1 en boucle',
    );
    expect(screen.getByText('1 place libre')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /Après validation : merge squash → main/ })).toBeInTheDocument();
  });

  it('shows « En revue » only when the board opens pull requests or holds a ticket there, and refreshes it (ESC-59)', async () => {
    const backend = fakeBackend({ ticket_prs_refresh: () => 1 });
    const { unmount } = render(Board, { project: app.projects[0] });
    expect(screen.queryByRole('region', { name: 'En revue' })).toBeNull();
    unmount();
    app.projects[0] = project({ board: board({ action: 'pr' }) });
    render(Board, { project: app.projects[0] });
    expect(within(col('En revue')).getByText('Aucune PR en revue')).toBeInTheDocument();
    // Between « À tester » and « Terminé ».
    const names = screen.getAllByRole('region').map((r) => r.getAttribute('aria-label'));
    expect(names).toEqual(['À faire', 'En cours', 'À tester', 'En revue', 'Terminé']);
    await userEvent.click(within(col('En revue')).getByRole('button', { name: 'Rafraîchir' }));
    expect(backend.called('ticket_prs_refresh')).toEqual([{ cmd: 'ticket_prs_refresh', args: { projectId: 'p1' } }]);
  });

  it('keeps « En revue » while a ticket is in it, whatever the board does now', () => {
    fakeBackend();
    app.tickets.t9 = ticket({ id: 't9', key: 'DEM-9', title: 'Revue', column: 'pr', pr: ticketPr() });
    render(Board, { project: app.projects[0] });
    expect(within(col('En revue')).getByText('DEM-9')).toBeInTheDocument();
  });

  it('says that no ticket starts while no harness is found', () => {
    fakeBackend();
    app.enginesFound = [];
    render(Board, { project: app.projects[0] });
    expect(screen.getByText('Aucun harness trouvé — aucun ticket ne démarre')).toBeInTheDocument();
    expect(screen.queryByText('1 place libre')).not.toBeInTheDocument();
  });

  it('says why no ticket starts while its target branch cannot start one, and no card claims a place', () => {
    fakeBackend();
    const issue = "main n'a encore aucun commit — aucun ticket ne démarre";
    app.boardIssues = { p1: issue };
    render(Board, { project: app.projects[0] });
    const said = screen.getByText(issue);
    expect(said).toHaveClass('places', 'missing');
    expect(said).toHaveAttribute('data-tip', issue);
    expect(screen.queryByText('1 place libre')).not.toBeInTheDocument();
    const todo = col('À faire');
    expect(within(todo).queryByText("Pris dès qu'une place se libère")).not.toBeInTheDocument();
    expect(within(todo).getAllByText('En attente de la branche cible')).toHaveLength(2);
    // Another project's issue says nothing of this one.
    app.boardIssues = { p2: issue };
    return expect.poll(() => screen.queryByText('1 place libre')).toBeInTheDocument();
  });

  it('offers « Ajouter un compte… » beside why nothing starts while its harness has no account (ESC-128)', async () => {
    fakeBackend();
    app.settings.accounts = [];
    app.boardIssues = { p1: 'Aucun compte Claude Code pour ce projet — aucun ticket ne démarre' };
    render(Board, { project: app.projects[0] });
    expect(screen.getByText('Aucun compte Claude Code pour ce projet — aucun ticket ne démarre')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Ajouter un compte…' }));
    expect(app.modal).toEqual({ kind: 'account', engine: 'claude' });
  });

  // ESC-556: no account serves it because its only one is reserved to another project: that one and its project named,
  // with « Partager à nouveau ».
  it('names the account reserved to another project and shares it again', async () => {
    app.projects.push(project({ id: 'p9', name: 'client', private: true }));
    app.settings.accounts = [{ id: 'principal', name: 'Principal', configDir: '', claudePath: '', active: true, projects: ['p9'] }];
    const b = fakeBackend({ account_update: ({ account }) => [account] });
    render(Board, { project: app.projects[0] });
    const band = screen.getByTestId('reserved-away');
    expect(band).toHaveTextContent(/^« Principal » est réservé à « client » : « demo-api » n’a plus de compte Claude Code actif./);
    await userEvent.click(within(band).getByRole('button', { name: 'Partager à nouveau' }));
    // It then serves both open projects: reserved to none, as before.
    expect(b.called('account_update')[0].args.account.projects).toEqual([]);
    await expect.poll(() => screen.queryByTestId('reserved-away')).toBeNull();
  });

  it('says why the autopilot is paused, and resumes it at once on demand', async () => {
    const backend = fakeBackend();
    const at = new Date();
    at.setHours(14, 0, 0, 0);
    app.autopilotPause = { reason: 'window', minutes: 10080, pct: 96, until: at.getTime() };
    render(Board, { project: app.projects[0] });
    const said = 'Pilote auto en pause : quota hebdo à 96 % (reprise à 14:00)';
    expect(screen.getByRole('status')).toHaveTextContent(said);
    expect(screen.getByText(said)).toHaveAttribute('data-tip', said);
    // No place is worth showing meanwhile: none is taken, and no card is promised one.
    expect(screen.queryByText('1 place libre')).not.toBeInTheDocument();
    expect(within(col('À faire')).getAllByText('En attente : pilote auto en pause')).toHaveLength(2);
    expect(within(col('À faire')).queryByText("Pris dès qu'une place se libère")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Reprendre maintenant' }));
    expect(backend.called('autopilot_resume')).toHaveLength(1);
    // Over, as the backend tells it: the places again.
    app.autopilotPause = null;
    await expect.poll(() => screen.queryByText('1 place libre')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Reprendre maintenant' })).not.toBeInTheDocument();
    expect(screen.queryByRole('status')).not.toBeInTheDocument();
  });

  it('offers no ticket to launch by hand while the autopilot is paused', async () => {
    fakeBackend();
    app.projects[0].board = { ...app.projects[0].board, autopilot: false };
    app.autopilotPause = { reason: 'limit', pct: null, until: Date.now() + 1_800_000 };
    render(Board, { project: app.projects[0] });
    expect(within(col('À faire')).queryByRole('button', { name: 'Lancer' })).not.toBeInTheDocument();
    app.autopilotPause = null;
    await expect.poll(() => within(col('À faire')).queryAllByRole('button', { name: 'Lancer' }).length).toBe(2);
  });

  it('opens the form of a new ticket in its window from « + », and adds what it sends at the top of "À faire"', async () => {
    const backend = fakeBackend({ ticket_create: (a: any) => ticket({ id: 't9', key: 'DEM-9', title: a.draft.title }) });
    render(Board, { project: app.projects[0] });
    // Nothing is opened inside the column: the form is a window of its own (App shows it).
    await userEvent.click(screen.getByRole('button', { name: 'Nouveau ticket' }));
    expect(app.modal).toMatchObject({ kind: 'ticket', projectId: 'p1', ticket: undefined });
    expect(screen.queryByRole('textbox', { name: 'Titre du ticket' })).not.toBeInTheDocument();
    // After the ticket under way, one of the project's.
    const draft = { title: 'Limiter les tentatives', description: '', criteria: ['5 essais', 'Réponse 429'], maxLoops: 8, after: ['t3'] };
    const saved = await (app.modal as any).onSubmit(draft);
    expect(saved).toBe(true);
    expect(backend.called('ticket_create')[0].args).toEqual({ projectId: 'p1', draft });
    expect(await within(col('À faire')).findByText('DEM-9')).toBeInTheDocument();
  });

  it('makes the ticket in the project the window was opened from, whichever is on screen when it is sent', async () => {
    const backend = fakeBackend({ ticket_create: () => ticket({ id: 't9', key: 'DEM-9' }) });
    const { rerender } = render(Board, { project: app.projects[0] });
    await userEvent.click(screen.getByRole('button', { name: 'Nouveau ticket' }));
    expect(app.modal).toMatchObject({ kind: 'ticket', projectId: 'p1' });
    // Another project is selected meanwhile (a click on a notification): the window stays, and so does its project.
    await rerender({ project: project({ id: 'p2', name: 'autre' }) });
    expect(await (app.modal as any).onSubmit({ title: 'Vite', description: '', criteria: [], maxLoops: 5, after: [] })).toBe(true);
    expect(backend.called('ticket_create')[0].args.projectId).toBe('p1');
  });

  it('keeps the window of a new ticket open, what was typed in it, when the ticket could not be made', async () => {
    fakeBackend({
      ticket_create: () => {
        throw 'Le dépôt est verrouillé';
      },
    });
    render(Board, { project: app.projects[0] });
    await userEvent.click(screen.getByRole('button', { name: 'Nouveau ticket' }));
    const saved = await (app.modal as any).onSubmit({ title: 'Vite', description: '', criteria: [], maxLoops: 5, after: [] });
    expect(saved).toBe(false);
    expect(app.toasts.at(-1)).toMatchObject({ kind: 'error', text: expect.stringContaining('Le dépôt est verrouillé') });
    expect(app.modal).toMatchObject({ kind: 'ticket' });
    expect(app.tickets.t9).toBeUndefined();
  });

  it('unfolds and folds every card at once from « Cartes », and sets whether they start folded (ESC-73)', async () => {
    fakeBackend();
    app.tickets.other = ticket({ id: 'other', projectId: 'p2', key: 'ZZ-1' });
    render(Board, { project: app.projects[0] });
    const lists = () => screen.queryAllByRole('list', { name: 'Critères' });
    expect(lists()).toHaveLength(0);
    await userEvent.click(screen.getByRole('button', { name: 'Déplier ou replier les cartes' }));
    expect(menu.open!.items.map((i) => i.label)).toEqual(['Tout déplier', 'Tout replier', '', 'Cartes repliées par défaut']);
    expect(menu.open!.items[3]).toMatchObject({ checked: true, checkbox: true });
    menu.open!.items.find((i) => i.label === 'Tout déplier')!.onClick!();
    await tick();
    expect(lists()).toHaveLength(3);
    // The cards of this project only.
    expect(app.ui.cardsOpen).toEqual({ t1: true, t2: true, t3: true });
    await userEvent.click(screen.getByRole('button', { name: 'Déplier ou replier les cartes' }));
    menu.open!.items.find((i) => i.label === 'Tout replier')!.onClick!();
    await tick();
    expect(lists()).toHaveLength(0);
    // Unchecked: every card shows everything, what was chosen card by card is forgotten.
    await userEvent.click(screen.getByRole('button', { name: 'Déplier ou replier les cartes' }));
    menu.open!.items.find((i) => i.label === 'Cartes repliées par défaut')!.onClick!();
    await tick();
    expect(app.ui.cardsFolded).toBe(false);
    expect(app.ui.cardsOpen).toEqual({});
    expect(lists()).toHaveLength(3);
    await userEvent.click(screen.getByRole('button', { name: 'Déplier ou replier les cartes' }));
    expect(menu.open!.items[3]).toMatchObject({ checked: false });
  });

  it('tells each ticket to do when it will start', () => {
    fakeBackend();
    render(Board, { project: app.projects[0] });
    const todo = col('À faire');
    // Each with its criteria, none met yet: folded, a bar of them (ESC-73).
    const bars = within(todo).getAllByRole('progressbar');
    expect(bars).toHaveLength(2);
    for (const b of bars) expect(b).toHaveAttribute('aria-valuenow', '0');
    expect(within(todo).queryByRole('list', { name: 'Critères' })).not.toBeInTheDocument();
    expect(within(todo).getByText("Pris dès qu'une place se libère")).toBeInTheDocument();
    expect(within(todo).getByText("En attente d'une place (1/2)")).toBeInTheDocument();
    expect(within(todo).queryByRole('button', { name: 'Lancer' })).not.toBeInTheDocument();
  });

  it('promises the next place to the first ticket to do that waits for no other', () => {
    fakeBackend();
    app.tickets.t1 = { ...app.tickets.t1, after: ['t3'] };
    render(Board, { project: app.projects[0] });
    const todo = col('À faire');
    expect(within(within(todo).getByRole('button', { name: /DEM-1/ })).getByText('Après DEM-3')).toBeInTheDocument();
    expect(within(within(todo).getByRole('button', { name: /DEM-2/ })).getByText("Pris dès qu'une place se libère")).toBeInTheDocument();
  });

  it('keeps the newer ticket the backend already sent rather than the one its creation returns', async () => {
    const created = ticket({ id: 't9', key: 'DEM-9', title: 'Vite parti' });
    fakeBackend({
      ticket_create: () => {
        // Its events came first: created, then started at once.
        app.tickets.t9 = { ...created, column: 'doing', agentId: 'a1', iteration: 1, startedAt: 2 };
        return created;
      },
    });
    render(Board, { project: app.projects[0] });
    await userEvent.click(screen.getByRole('button', { name: 'Nouveau ticket' }));
    await (app.modal as any).onSubmit({ title: 'Vite parti', description: '', criteria: [], maxLoops: 5, after: [] });
    expect(await within(col('En cours')).findByText('DEM-9')).toBeInTheDocument();
    expect(app.tickets.t9.column).toBe('doing');
    expect(within(col('À faire')).queryByText('DEM-9')).not.toBeInTheDocument();
  });

  it('keeps the newer board the backend already sent rather than the one the autopilot switch gets back', async () => {
    fakeBackend({
      board_set: (a: any) => {
        // Its event came first, then a newer one (the first ticket fixed the target meanwhile).
        app.replaceProject(project({ board: { ...a.settings, target: 'release' } }));
        return project({ board: a.settings });
      },
    });
    render(Board, { project: app.projects[0] });
    await userEvent.click(screen.getByRole('switch', { name: 'Pilote auto' }));
    await new Promise((r) => setTimeout(r));
    expect(app.projects[0].board).toMatchObject({ autopilot: false, target: 'release' });
  });

  it('names its settings button, and gives what validating does in full in its tooltip', () => {
    fakeBackend();
    render(Board, { project: app.projects[0] });
    const button = screen.getByRole('button', { name: /Après validation/ });
    expect(button).toHaveAttribute('data-tip', 'Réglages du Kanban — merge squash → main');
    // Its name is given whole, not read from what it shows: « Après validation : » goes in a board of 1000 px or less
    // (a CSS container query, which jsdom does not run), and the button kept its name there (ESC-393).
    expect(button).toHaveAttribute('aria-label', 'Après validation : merge squash → main');
    // The summary has no tooltip of its own, which would hide the button's.
    expect(within(button).getByText('merge squash → main')).not.toHaveAttribute('data-tip');
  });

  it('is the Kanban, whose settings button opens the settings on its tab and project', async () => {
    fakeBackend();
    render(Board, { project: app.projects[0] });
    expect(screen.getByRole('heading', { name: 'Kanban' })).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: /Après validation/ }));
    expect(app.modal).toEqual({ kind: 'settings', page: 'board', projectId: 'p1' });
  });

  it('turns the autopilot off and lets a ticket be launched by hand', async () => {
    const backend = fakeBackend({
      // The board as the backend's event gives it (the command's answer may come after a newer one).
      board_set: (a: any) => {
        app.replaceProject(project({ board: a.settings }));
        return null;
      },
    });
    render(Board, { project: app.projects[0] });
    await userEvent.click(screen.getByRole('switch', { name: 'Pilote auto' }));
    expect(backend.called('board_set')[0].args.settings.autopilot).toBe(false);
    expect(await screen.findByText('Pilote auto · off')).toBeInTheDocument();
    expect(within(col('À faire')).getAllByText('Pilote auto désactivé')).toHaveLength(2);
    await userEvent.click(within(col('À faire')).getAllByRole('button', { name: 'Lancer' })[0]);
    expect(backend.called('ticket_start')).toEqual([{ cmd: 'ticket_start', args: { id: 't1' } }]);
  });

  it('edits a ticket to do from a click, in the window of its form, and moves or deletes it from its menu', async () => {
    const backend = fakeBackend({ ticket_update: (a: any) => ticket({ title: a.draft.title }) });
    render(Board, { project: app.projects[0] });
    await userEvent.click(screen.getByRole('button', { name: /DEM-1/ }));
    // The card stays in its column: the form is a window of its own.
    expect(app.modal).toMatchObject({ kind: 'ticket', projectId: 'p1', ticket: { id: 't1', title: 'Ajouter le fichier' } });
    expect(screen.getByRole('button', { name: /DEM-1/ })).toBeInTheDocument();
    const draft = { title: 'Ajouter le fichier du ticket', description: '', criteria: [], maxLoops: 5, after: [] };
    expect(await (app.modal as any).onSubmit(draft)).toBe(true);
    expect(backend.called('ticket_update')[0].args).toEqual({ id: 't1', draft });
    expect(await screen.findByText('Ajouter le fichier du ticket')).toBeInTheDocument();
    await fireEvent.contextMenu(screen.getByRole('button', { name: /DEM-2/ }));
    expect(menu.open!.items.map((i) => i.label)).toEqual(['Modifier', 'Passer en tête', '', 'Partager avec l’équipe', '', 'Supprimer']);
    menu.open!.items.find((i) => i.label === 'Passer en tête')!.onClick!();
    expect(backend.called('ticket_prioritize')).toEqual([{ cmd: 'ticket_prioritize', args: { id: 't2' } }]);
    await fireEvent.contextMenu(screen.getByRole('button', { name: /DEM-2/ }));
    menu.open!.items.find((i) => i.label === 'Supprimer')!.onClick!();
    // Asked first: the ticket stays until it is confirmed.
    expect(app.modal).toMatchObject({ kind: 'confirm', title: 'Supprimer DEM-2 ?' });
    expect(backend.called('ticket_delete')).toEqual([]);
    await (app.modal as any).onConfirm(false);
    await expect.poll(() => app.tickets.t2).toBeUndefined();
  });

  it('opens the same window from « Modifier » in the menu of a card', async () => {
    fakeBackend();
    render(Board, { project: app.projects[0] });
    await fireEvent.contextMenu(screen.getByRole('button', { name: /DEM-2/ }));
    menu.open!.items.find((i) => i.label === 'Modifier')!.onClick!();
    expect(app.modal).toMatchObject({ kind: 'ticket', ticket: { id: 't2' } });
  });

  it('does not put a ticket back in "À faire" that an event took away while its form was open', async () => {
    fakeBackend({ ticket_update: (a: any) => ticket({ title: a.draft.title }) });
    render(Board, { project: app.projects[0] });
    await userEvent.click(screen.getByRole('button', { name: /DEM-1/ }));
    // Started meanwhile.
    app.tickets.t1 = { ...app.tickets.t1, column: 'doing', agentId: 'a1', iteration: 1, startedAt: 2 };
    expect(await (app.modal as any).onSubmit({ title: 'Trop tard', description: '', criteria: [], maxLoops: 5, after: [] })).toBe(true);
    expect(app.tickets.t1).toMatchObject({ column: 'doing', title: 'Ajouter le fichier' });
  });

  it('holds no form in the column itself, whichever way one is opened', async () => {
    fakeBackend();
    render(Board, { project: app.projects[0] });
    await userEvent.click(screen.getByRole('button', { name: 'Nouveau ticket' }));
    expect(within(col('À faire')).getAllByRole('button', { name: /DEM-/ })).toHaveLength(2);
    expect(screen.queryByRole('button', { name: 'Ajouter' })).not.toBeInTheDocument();
  });

  it('opens the agent of a ticket under way', async () => {
    resetApp({ agents: [agent()], tickets: [ticket({ column: 'doing', agentId: 'a1', iteration: 1 })] });
    fakeBackend();
    render(Board, { project: app.projects[0] });
    app.openBoard('p1');
    await userEvent.click(screen.getByRole('button', { name: /DEM-1/ }));
    expect(app.ui.selectedAgent.p1).toBe('a1');
    expect(app.boardOn).toBe(false);
  });
});

describe('Board import', () => {
  beforeEach(() => resetApp());

  it('opens the import of the project’s tickets', async () => {
    fakeBackend();
    render(Board, { project: app.projects[0] });
    await userEvent.click(screen.getByRole('button', { name: 'Importer' }));
    expect(app.modal).toEqual({ kind: 'import', projectId: 'p1' });
  });
});

// The window in English. What `lib/board.ts` says (the places, the summary of the settings, why a ticket waits) is
// written by its own task: only the texts of the board itself are looked at here.
describe('Board in English', () => {
  beforeEach(() => {
    resetApp({
      tickets: [
        ticket(),
        ticket({ id: 't2', key: 'DEM-2', title: 'Deuxième', rank: 2 }),
        ticket({ id: 't3', key: 'DEM-3', title: 'En route', column: 'doing', agentId: 'a1', iteration: 1, startedAt: 1 }),
      ],
    });
    app.enginesFound = ['claude'];
    setLang('en');
  });

  it('names the four columns, says when one is empty, and counts the tickets with the plural of English', () => {
    fakeBackend();
    render(Board, { project: app.projects[0] });
    expect(within(col('To do')).getByText('2', { selector: '.count' })).toBeInTheDocument();
    expect(within(col('In progress')).getByText('DEM-3')).toBeInTheDocument();
    expect(within(col('To review')).getByText('Nothing to review')).toBeInTheDocument();
    expect(within(col('Done')).getByText('No finished tickets')).toBeInTheDocument();
    expect(screen.getByText('3 tickets · 1 looping')).toBeInTheDocument();
  });

  it('counts one ticket in the singular', () => {
    resetApp({ tickets: [ticket()] });
    app.enginesFound = ['claude'];
    fakeBackend();
    render(Board, { project: app.projects[0] });
    expect(screen.getByText('1 ticket · 0 looping')).toBeInTheDocument();
    expect(within(col('In progress')).getByText('No agents looping')).toBeInTheDocument();
  });

  it('writes the header in English: the missing Claude Code, the import and the autopilot', () => {
    fakeBackend();
    app.enginesFound = [];
    render(Board, { project: app.projects[0] });
    expect(screen.getByText('No harness found — no tickets will start')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Import' })).toHaveAttribute(
      'data-tip',
      'Import tickets from Jira, Trello, GitHub Issues, Linear, ClickUp, GitLab Issues, or Azure Boards',
    );
    expect(screen.getByRole('switch', { name: 'Autopilot' })).toBeChecked();
    expect(screen.getByText('After approval:')).toBeInTheDocument();
    expect(screen.getByText('Autopilot').closest('.auto')).toHaveAttribute(
      'data-tip',
      'Tickets in “To do” start on their own as soon as a slot is free',
    );
  });

  it('says the autopilot is off, and resumes it on demand while it is paused', async () => {
    const backend = fakeBackend();
    app.projects[0].board = { ...app.projects[0].board, autopilot: false };
    app.autopilotPause = { reason: 'limit', pct: null, until: Date.now() + 1_800_000 };
    render(Board, { project: app.projects[0] });
    expect(screen.getByText('Autopilot · off')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Resume now' }));
    expect(backend.called('autopilot_resume')).toHaveLength(1);
  });

  it('opens the window of a new ticket from its button in English', async () => {
    fakeBackend();
    render(Board, { project: app.projects[0] });
    await userEvent.click(screen.getByRole('button', { name: 'New ticket' }));
    expect(app.modal).toMatchObject({ kind: 'ticket', projectId: 'p1' });
  });
});
