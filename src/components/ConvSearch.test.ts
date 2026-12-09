import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { flushSync } from 'svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { conversationOf } from '../lib/conversations.svelte';
import { setLang } from '../lib/i18n';
import { app } from '../lib/state.svelte';
import type { ConvHit, ConvSearchResult, DocHit, DocSearchResult } from '../lib/types';
import { agent, fakeBackend, project, resetApp } from '../test/ipc';
import ConvSearch from './ConvSearch.svelte';

const NOW = Date.now();
const TITLE = 'Rechercher dans les conversations, la spec et les décisions';

function hit(over: Partial<ConvHit> = {}): ConvHit {
  return {
    agentId: 'a1',
    projectId: 'p1',
    agentName: 'refacto-auth',
    archived: false,
    eventIndex: 0,
    itemId: 'u1',
    snippet: 'Ajoute la pagination à l’API',
    mark: [10, 20],
    at: NOW - 2 * 3600 * 1000,
    ...over,
  };
}

const found = (hits: ConvHit[], over: Partial<ConvSearchResult> = {}): ConvSearchResult => ({
  hits,
  capped: false,
  timedOut: false,
  ...over,
});

const HITS = [
  hit(),
  hit({ itemId: 'm1:0', eventIndex: 3, snippet: 'J’ai ajouté la pagination', mark: [15, 25], at: NOW - 30_000 }),
  hit({
    agentId: 'a2',
    projectId: 'p2',
    agentName: 'vieux-chantier',
    archived: true,
    itemId: 'u9',
    snippet: 'pagination cassée',
    mark: [0, 10],
  }),
];

function setup(answer: (args: any) => unknown = () => found(HITS), docs: (args: any) => unknown = () => ({ hits: [], capped: false })) {
  resetApp({
    projects: [project(), project({ id: 'p2', name: 'studio' })],
    agents: [agent(), agent({ id: 'a2', projectId: 'p2', name: 'vieux-chantier', archived: true })],
  });
  app.now = NOW;
  app.modal = { kind: 'convSearch' };
  const backend = fakeBackend({ search_conversations: answer, search_spec_docs: docs, get_conversation: () => [] });
  render(ConvSearch);
  return { backend, field: screen.getByRole('combobox', { name: TITLE }) };
}

const searches = (backend: ReturnType<typeof fakeBackend>) => backend.called('search_conversations').map((c) => c.args);

describe('ConvSearch', () => {
  beforeEach(() => resetApp());

  it('opens on its field, on this project, archived agents included', () => {
    const { field } = setup();
    expect(screen.getByRole('dialog', { name: TITLE })).toBeInTheDocument();
    expect(field).toHaveFocus();
    expect(screen.getByRole('button', { name: 'Ce projet' })).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByRole('button', { name: 'Tous les projets' })).toHaveAttribute('aria-pressed', 'false');
    expect(screen.getByRole('checkbox', { name: 'Agents archivés' })).toBeChecked();
  });

  it('searches this project’s conversations as you type, then every project’s, or without the archived agents', async () => {
    const { backend, field } = setup();
    await userEvent.type(field, 'pagination');
    await waitFor(() => expect(searches(backend).at(-1)).toEqual({ query: 'pagination', projectId: 'p1', archived: true }));
    // Typing does not ask at each key.
    expect(searches(backend)).toHaveLength(1);
    await userEvent.click(screen.getByRole('button', { name: 'Tous les projets' }));
    await waitFor(() => expect(searches(backend).at(-1)).toEqual({ query: 'pagination', projectId: null, archived: true }));
    await userEvent.click(screen.getByRole('checkbox', { name: 'Agents archivés' }));
    await waitFor(() => expect(searches(backend).at(-1)).toEqual({ query: 'pagination', projectId: null, archived: false }));
  });

  it('waits for two characters', async () => {
    const { backend, field } = setup();
    await userEvent.type(field, 'p');
    await new Promise((r) => setTimeout(r, 300));
    expect(searches(backend)).toHaveLength(0);
    expect(screen.getByText(/Cherche dans les conversations de tes agents/)).toBeInTheDocument();
  });

  it('groups the results by agent, with its project and « archivé », the match highlighted and its date', async () => {
    const { field } = setup();
    await userEvent.type(field, 'pagination');
    const groups = await screen.findAllByRole('group', { name: /^(refacto-auth|vieux-chantier)/ });
    expect(groups).toEqual([
      screen.getByRole('group', { name: 'refacto-auth, demo-api' }),
      screen.getByRole('group', { name: 'vieux-chantier, studio, archivé' }),
    ]);
    const [first, second] = groups;
    expect(first).toHaveTextContent('refacto-auth');
    expect(first).toHaveTextContent('demo-api');
    expect(first).not.toHaveTextContent('archivé');
    expect(second).toHaveTextContent('studio');
    expect(second).toHaveTextContent('archivé');
    const options = within(first).getAllByRole('option');
    expect(options).toHaveLength(2);
    expect(options[0].querySelector('mark')).toHaveTextContent(/^pagination$/);
    expect(options[0]).toHaveTextContent('Ajoute la pagination à l’API');
    expect(options[0]).toHaveTextContent('il y a 2 h');
    expect(options[1]).toHaveTextContent('à l’instant');
    expect(screen.getByText('3 résultats')).toBeInTheDocument();
  });

  it('moves through the results with ↑ ↓ and opens the chosen one with Enter', async () => {
    const { field } = setup();
    await userEvent.type(field, 'pagination');
    const options = await screen.findAllByRole('option');
    const selected = () => options.findIndex((o) => o.getAttribute('aria-selected') === 'true');
    expect(selected()).toBe(0);
    expect(field).toHaveAttribute('aria-activedescendant', options[0].id);
    await userEvent.keyboard('{ArrowDown}{ArrowDown}');
    expect(selected()).toBe(2);
    expect(field).toHaveAttribute('aria-activedescendant', options[2].id);
    await userEvent.keyboard('{ArrowDown}');
    expect(selected()).toBe(0);
    await userEvent.keyboard('{ArrowUp}{ArrowUp}');
    expect(selected()).toBe(1);
    await userEvent.keyboard('{Enter}');
    expect(app.modal).toBeNull();
    expect(app.agent?.id).toBe('a1');
    // Its conversation is asked to show the message, by its id.
    expect(conversationOf('a1').jump).toBe('m1:0');
  });

  it('scrolls to the result the arrows reach, never to the one the mouse is on (ESC-188)', async () => {
    const { field } = setup();
    await userEvent.type(field, 'pagination');
    const options = await screen.findAllByRole('option');
    const selected = () => options.findIndex((o) => o.getAttribute('aria-selected') === 'true');
    const scrolled = vi.spyOn(Element.prototype, 'scrollIntoView');
    await fireEvent.mouseMove(options[2], { clientX: 40, clientY: 300 });
    expect(selected()).toBe(2);
    await fireEvent.mouseMove(options[1], { clientX: 40, clientY: 300 });
    expect(selected()).toBe(2);
    expect(scrolled).not.toHaveBeenCalled();
    await userEvent.keyboard('{ArrowUp}');
    expect(selected()).toBe(1);
    expect(scrolled).toHaveBeenCalledOnce();
    expect(scrolled.mock.contexts[0]).toBe(options[1]);
    scrolled.mockRestore();
  });

  it('opens an archived agent, to read, in its project', async () => {
    const { field } = setup();
    await userEvent.type(field, 'pagination');
    await userEvent.click(await screen.findByRole('option', { name: /pagination cassée/ }));
    expect(app.modal).toBeNull();
    expect(app.project?.id).toBe('p2');
    expect(app.agent?.id).toBe('a2');
    expect(app.showArchived).toBe(true);
    expect(conversationOf('a2').jump).toBe('u9');
  });

  it('shows the conversation rather than the editor', async () => {
    const { field } = setup();
    await app.openEditor({ projectId: 'p1', source: 'project' });
    app.modal = { kind: 'convSearch' };
    await userEvent.type(field, 'pagination');
    await screen.findAllByRole('option');
    await userEvent.keyboard('{Enter}');
    expect(app.editorOn).toBe(false);
  });

  it('closes with Escape', async () => {
    setup();
    await userEvent.keyboard('{Escape}');
    expect(app.modal).toBeNull();
  });

  it('says when nothing matches, and when the results stop short', async () => {
    let answer = found([]);
    const { field } = setup(() => answer);
    await userEvent.type(field, 'zzz');
    expect(await screen.findByText('Aucun message, aucune page ni décision ne correspond.')).toBeInTheDocument();
    answer = found(
      Array.from({ length: 200 }, (_, i) => hit({ itemId: `u${i}` })),
      { capped: true },
    );
    await userEvent.type(field, 'z');
    expect(await screen.findByText('Les 200 premiers résultats : précise ta recherche.')).toBeInTheDocument();
    answer = found(HITS, { timedOut: true });
    await userEvent.type(field, 'z');
    expect(await screen.findByText('3 résultats, recherche arrêtée au bout de 5 s : précise ta recherche.')).toBeInTheDocument();
  });

  it('only shows the answer to the last search', async () => {
    const answers: ((r: ConvSearchResult) => void)[] = [];
    const { field } = setup(() => new Promise<ConvSearchResult>((r) => answers.push(r)));
    await userEvent.type(field, 'pagi');
    await waitFor(() => expect(answers).toHaveLength(1));
    await userEvent.type(field, 'nation');
    await waitFor(() => expect(answers).toHaveLength(2));
    answers[1](found([hit({ snippet: 'la dernière', mark: [3, 11] })]));
    expect(await screen.findByText('dernière')).toBeInTheDocument();
    answers[0](found(HITS));
    await new Promise((r) => setTimeout(r, 50));
    expect(screen.getAllByRole('option')).toHaveLength(1);
  });
});

describe('ConvSearch in English', () => {
  beforeEach(() => resetApp());

  // The field is found by its French name by `setup`: the language changes once it is open, as it can while a dialog is.
  const inEnglish = () => {
    setLang('en');
    flushSync();
  };

  it('speaks English from its hint to its results, dates and counts written as in English', async () => {
    const { field } = setup();
    inEnglish();
    expect(screen.getByRole('dialog', { name: 'Search conversations, the spec and decisions' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'This project' })).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByRole('button', { name: 'All projects' })).toBeInTheDocument();
    expect(screen.getByRole('checkbox', { name: 'Archived agents' })).toBeChecked();
    expect(
      screen.getByText(
        'Search your agents’ conversations, and the project’s spec and decisions. A decision can also be found by its number.',
      ),
    ).toBeInTheDocument();
    await userEvent.type(field, 'pagination');
    const second = await screen.findByRole('group', { name: 'vieux-chantier, studio, archived' });
    expect(second).toHaveTextContent('archived');
    const first = screen.getByRole('group', { name: 'refacto-auth, demo-api' });
    const options = within(first).getAllByRole('option');
    expect(options[0]).toHaveTextContent('2 h ago');
    expect(options[1]).toHaveTextContent('just now');
    expect(screen.getByText('3 results')).toBeInTheDocument();
    expect(screen.getByRole('listbox', { name: 'Results' })).toBeInTheDocument();
    expect(screen.getByText(/choose.*open.*close/)).toBeInTheDocument();
  });

  it('says in English when nothing matches, when the results stop short, and how many there are', async () => {
    const answer = (args: { query: string }) =>
      args.query === 'zzz'
        ? found([])
        : args.query === 'many'
          ? found(HITS, { capped: true })
          : found(HITS.slice(0, 1), { timedOut: true });
    const { field } = setup(answer);
    inEnglish();
    await userEvent.type(field, 'zzz');
    expect(await screen.findByText('No message, page or decision matches.')).toBeInTheDocument();
    await userEvent.clear(field);
    await userEvent.type(field, 'many');
    expect(await screen.findByText('The first 3 results: narrow your search.')).toBeInTheDocument();
    await userEvent.clear(field);
    await userEvent.type(field, 'slow');
    expect(await screen.findByText('1 result, search stopped after 5 s: narrow your search.')).toBeInTheDocument();
  });
});

function doc(over: Partial<DocHit> = {}): DocHit {
  return {
    kind: 'page',
    path: '.escouade/spec/a-distance/en-voiture.md',
    title: 'Escouade en voiture',
    number: null,
    snippet: 'On appelle un agent à la voix, comme un contact du téléphone.',
    mark: [31, 47],
    line: 10,
    ...over,
  };
}

const DECISION5 = doc({
  kind: 'decision',
  path: '.escouade/decisions/0005-la-recherche-suit-tokensave.md',
  title: 'La recherche suit tokensave',
  number: 5,
  snippet: 'L’index plein texte est porté de tokensave.',
  mark: [0, 0],
  line: 14,
});

const docsFound = (hits: DocHit[], capped = false): DocSearchResult => ({ hits, capped });

describe('ConvSearch: the spec and the decisions (ESC-845)', () => {
  beforeEach(() => resetApp());

  const docSearches = (backend: ReturnType<typeof fakeBackend>) => backend.called('search_spec_docs').map((c) => c.args);

  it('finds a decision by its number alone, without asking the conversations', async () => {
    const { backend, field } = setup(
      () => found(HITS),
      (a) => docsFound(a.query.replace('#', '') === '5' ? [DECISION5] : []),
    );
    await userEvent.type(field, '5');
    await waitFor(() => expect(docSearches(backend).at(-1)).toEqual({ projectId: 'p1', query: '5' }));
    const group = await screen.findByRole('group', { name: 'Décisions de demo-api' });
    const [option] = within(group).getAllByRole('option');
    expect(option).toHaveTextContent('n° 5');
    expect(option).toHaveTextContent('La recherche suit tokensave');
    expect(option).toHaveTextContent('L’index plein texte est porté de tokensave.');
    expect(option.querySelector('mark')).toHaveTextContent(/^$/);
    expect(searches(backend)).toHaveLength(0);
    expect(screen.getByText('1 page ou décision')).toBeInTheDocument();
    await userEvent.clear(field);
    await userEvent.type(field, '#5');
    await waitFor(() => expect(docSearches(backend).at(-1)).toEqual({ projectId: 'p1', query: '#5' }));
    expect(await screen.findByRole('group', { name: 'Décisions de demo-api' })).toBeInTheDocument();
  });

  it('shows the pages and the decisions first, the phrase marked, then the conversations', async () => {
    const { field } = setup(
      () => found(HITS),
      () =>
        docsFound([
          doc(),
          doc({ kind: 'decision', path: '.escouade/decisions/0120-voiture.md', title: 'En voiture', number: 120, mark: [0, 5] }),
        ]),
    );
    await userEvent.type(field, 'comme un contact');
    const spec = await screen.findByRole('group', { name: 'Spec de demo-api' });
    const page = within(spec).getByRole('option');
    expect(page).toHaveTextContent('Escouade en voiture');
    // Its place in the spec, without its folder nor `.md`.
    expect(page).toHaveTextContent('a-distance/en-voiture');
    expect(page.querySelector('mark')).toHaveTextContent(/^comme un contact$/);
    await screen.findAllByRole('group', { name: /refacto-auth/ });
    const options = screen.getAllByRole('option');
    expect(options).toHaveLength(5);
    expect(options[0]).toBe(page);
    expect(options[1]).toHaveTextContent('n° 120');
    expect(options[2]).toHaveTextContent('Ajoute la pagination');
    expect(screen.getByText('2 pages et décisions · 3 résultats')).toBeInTheDocument();
  });

  it('opens a page in the editor, read as Markdown at the line found, with Enter or a click', async () => {
    const { field } = setup(
      () => found([]),
      () => docsFound([doc(), DECISION5]),
    );
    await userEvent.type(field, 'contact');
    await screen.findByRole('group', { name: 'Spec de demo-api' });
    expect(field).toHaveAttribute('aria-activedescendant', screen.getAllByRole('option')[0].id);
    await userEvent.keyboard('{Enter}');
    expect(app.modal).toBeNull();
    await waitFor(() => expect(app.editor.p1?.reveal).toMatchObject({ path: '.escouade/spec/a-distance/en-voiture.md', line: 10 }));
    expect(app.editor.p1?.source).toBe('project');
    // The palette again, a decision clicked: its file, at its « Décision ».
    app.modal = { kind: 'convSearch' };
    render(ConvSearch);
    const fields = screen.getAllByRole('combobox', { name: TITLE });
    await userEvent.type(fields.at(-1)!, 'contact');
    const decisions = await screen.findAllByRole('group', { name: 'Décisions de demo-api' });
    await userEvent.click(within(decisions.at(-1)!).getByRole('option'));
    await waitFor(() =>
      expect(app.editor.p1?.reveal).toMatchObject({ path: '.escouade/decisions/0005-la-recherche-suit-tokensave.md', line: 14 }),
    );
  });

  it('works with the Docs space off, and says how to read when the editor is off', async () => {
    const { field } = setup(
      () => found([]),
      () => docsFound([doc()]),
    );
    app.settings.features = { ...app.settings.features!, docs: false, editor: false };
    await userEvent.type(field, 'contact');
    await screen.findByRole('group', { name: 'Spec de demo-api' });
    await userEvent.keyboard('{Enter}');
    expect(app.modal).toBeNull();
    expect(app.editor.p1?.reveal ?? null).toBeNull();
    expect(app.toasts.at(-1)?.text).toBe('Pour lire la spec et les décisions, active l’éditeur dans Réglages › Fonctionnalités.');
  });

  it('moves from the pages to the conversations with the arrows', async () => {
    const { field } = setup(
      () => found(HITS),
      () => docsFound([doc()]),
    );
    await userEvent.type(field, 'pagination');
    await screen.findAllByRole('group', { name: /refacto-auth/ });
    await screen.findByRole('group', { name: 'Spec de demo-api' });
    const options = screen.getAllByRole('option');
    await userEvent.keyboard('{ArrowDown}');
    expect(field).toHaveAttribute('aria-activedescendant', options[1].id);
    await userEvent.keyboard('{Enter}');
    expect(app.agent?.id).toBe('a1');
    expect(conversationOf('a1').jump).toBe('u1');
  });

  it('searches no spec without a project on screen', async () => {
    resetApp({ projects: [project()], agents: [agent()] });
    app.ui.activeProject = null;
    app.modal = { kind: 'convSearch' };
    const backend = fakeBackend({ search_conversations: () => found([]), search_spec_docs: () => docsFound([doc()]) });
    render(ConvSearch);
    await userEvent.type(screen.getByRole('combobox', { name: TITLE }), 'contact');
    await waitFor(() => expect(searches(backend)).toHaveLength(1));
    await new Promise((r) => setTimeout(r, 250));
    expect(backend.called('search_spec_docs')).toHaveLength(0);
    expect(screen.queryByRole('group', { name: /Spec/ })).toBeNull();
  });

  it('speaks English', async () => {
    const { field } = setup(
      () => found([]),
      () => docsFound([doc(), DECISION5]),
    );
    setLang('en');
    flushSync();
    await userEvent.type(field, 'contact');
    expect(await screen.findByRole('group', { name: 'Spec of demo-api' })).toBeInTheDocument();
    const decisions = screen.getByRole('group', { name: 'Decisions of demo-api' });
    expect(decisions).toHaveTextContent('#5');
    expect(await screen.findByText('2 pages and decisions')).toBeInTheDocument();
    expect(field).toHaveAttribute('placeholder', 'A conversation, a page of the spec, a decision (5, #5)…');
  });
});
