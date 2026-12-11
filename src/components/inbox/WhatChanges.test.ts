// « Ce qui change » (ESC-846): where a ticket is approved, why it changed. The answer of « À toi » that settled it (its
// question, the option chosen, the day), what its agent says it did, and the pages of the spec its work changes, each
// opening its diff; in French and in English, by the keyboard.
import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { connection } from '../../lib/connection.svelte';
import { setLang } from '../../lib/i18n';
import { inbox } from '../../lib/inbox/inbox.svelte';
import { app } from '../../lib/state.svelte';
import type { AskAnswer, TicketSpec, WindowAsk } from '../../lib/types';
import { choiceOf, pageName, settledBy } from '../../lib/what-changes';
import { fakeBackend, resetApp, ticket } from '../../test/ipc';
import { windowAsk } from '../../test/inbox';
import WhatChanges from './WhatChanges.svelte';

const AT = new Date(2026, 10, 28, 10, 0).getTime();

const answer = (over: Partial<AskAnswer> = {}): AskAnswer => ({
  options: [],
  yes: null,
  text: null,
  done: null,
  steps: [],
  note: null,
  by: null,
  byName: null,
  via: 'click',
  at: AT,
  sendAt: null,
  sentAt: null,
  ...over,
});

const decided = (over: Partial<WindowAsk> = {}) =>
  windowAsk({
    id: 'a-56',
    title: 'Comment appeler un agent depuis la voiture ?',
    decision: true,
    state: 'answered',
    tickets: ['t1'],
    answer: answer({ options: ['b'] }),
    ...over,
  });

const DIFF = `diff --git a/.escouade/spec/a-distance/en-voiture.md b/.escouade/spec/a-distance/en-voiture.md
--- a/.escouade/spec/a-distance/en-voiture.md
+++ b/.escouade/spec/a-distance/en-voiture.md
@@ -1 +1 @@
-La liste : les agents qui t'attendent.
+La liste, comme des contacts qu'on appelle.
`;

const SPEC: TicketSpec = {
  pages: [
    {
      path: '.escouade/spec/a-distance/en-voiture.md',
      added: 1,
      removed: 1,
      excerpt: ["- La liste : les agents qui t'attendent.", "+ La liste, comme des contacts qu'on appelle."],
    },
    { path: '.escouade/spec/harness/comptes.md', added: 4, removed: 0, excerpt: ['+ # Comptes'] },
  ],
  diff: DIFF,
};

describe('what settled a ticket', () => {
  beforeEach(() => setLang('fr'));

  it('keeps the decisions answered and tied to the ticket, by its tickets or its author’s, oldest first', () => {
    const asks = [
      decided({ id: 'a-3', answer: answer({ options: ['a'], at: AT + 1 }) }),
      decided({ id: 'a-1', tickets: [], ticketId: 't1' }),
      decided({ id: 'a-2', decision: false }),
      decided({ id: 'a-4', answer: null, state: 'open' }),
      decided({ id: 'a-5', tickets: ['t2'] }),
    ];
    expect(settledBy(asks, 't1').map((a) => a.id)).toEqual(['a-1', 'a-3']);
  });

  it('says the choice in words, whatever the kind of request', () => {
    expect(choiceOf(decided())).toBe('Cartes empilées');
    expect(choiceOf(decided({ multi: true, answer: answer({ options: ['a', 'c'] }) }))).toBe('Colonnes de chiffres et Tableau dense');
    expect(choiceOf(decided({ kind: 'confirm', answer: answer({ yes: true }) }))).toBe('Oui');
    expect(choiceOf(decided({ kind: 'confirm', noLabel: 'Pas de SMS', answer: answer({ yes: false }) }))).toBe('Pas de SMS');
    expect(choiceOf(decided({ kind: 'answer', answer: answer({ text: 'Par e-mail seulement' }) }))).toBe('Par e-mail seulement');
    expect(choiceOf(decided({ answer: null }))).toBe('');
    expect(pageName('.escouade/spec/harness/comptes.md')).toBe('harness/comptes.md');
  });
});

describe('WhatChanges', () => {
  beforeEach(() => {
    setLang('fr');
    resetApp();
    // The same year as the answer: its day without its year.
    app.now = AT + 86_400_000;
    inbox.asks = [];
  });

  function shown(spec: TicketSpec = SPEC) {
    const backend = fakeBackend({ ticket_spec: () => spec });
    const tk = ticket({
      column: 'review',
      progress: ['L’appel établi au Desktop Head Unit entre dans toutes les versions'],
      criteria: [
        { text: 'L’appel s’établit au DHU', ok: true, note: '' },
        { text: 'Un appel à la fois', ok: false, note: 'reste le raccrocher' },
      ],
    });
    app.tickets = { [tk.id]: tk };
    render(WhatChanges, { ticket: tk });
    return backend;
  }

  it('shows why, the answer that settled it and the pages of the spec, each opening its diff', async () => {
    inbox.asks = [decided()];
    const backend = shown();
    const region = screen.getByRole('region', { name: 'Ce qui change' });
    const choice = within(region).getByTestId('wc-choice');
    expect(choice).toHaveTextContent('Ton choix · « À toi » a-56 · 28 novembre');
    expect(choice).toHaveTextContent('Comment appeler un agent depuis la voiture ?');
    expect(choice).toHaveTextContent('Cartes empilées');
    expect(within(region).getByTestId('wc-agent')).toHaveTextContent('Écrit par l’agent');
    expect(within(region).getByRole('img', { name: 'atteint' })).toBeInTheDocument();
    expect(within(region).getByRole('img', { name: 'pas atteint' })).toBeInTheDocument();
    expect(region).toHaveTextContent('reste le raccrocher');

    const pages = await within(region).findAllByTestId('wc-page');
    expect(backend.calls.find((c) => c.cmd === 'ticket_spec')?.args).toEqual({ ticketId: 't1' });
    expect(pages.map((p) => p.dataset.path)).toEqual(SPEC.pages.map((p) => p.path));
    expect(pages[0]).toHaveTextContent('a-distance/en-voiture.md');
    expect(pages[0]).toHaveTextContent('+1');
    expect(pages[0]).toHaveTextContent('−1');
    // Its first changed lines under the first page only.
    expect(pages[0]).toHaveTextContent('La liste, comme des contacts');
    expect(pages[1]).not.toHaveTextContent('# Comptes');

    // By the keyboard: the second page, its diff opened on it.
    const user = userEvent.setup();
    const second = within(region).getByRole('button', { name: 'Ouvrir le diff de harness/comptes.md' });
    second.focus();
    await user.keyboard('{Enter}');
    expect(app.modal).toMatchObject({
      kind: 'diff',
      projectId: 'p1',
      title: 'La spec dans DEM-1',
      text: DIFF,
      focus: '.escouade/spec/harness/comptes.md',
    });
  });

  it('says when no page of the spec changes and nothing settled it', async () => {
    shown({ pages: [], diff: '' });
    expect(await screen.findByTestId('wc-no-page')).toHaveTextContent('Ce ticket ne change aucune page de la spec.');
    expect(screen.queryByTestId('wc-choice')).toBeNull();
  });

  it('on a server that does not serve the pages of a ticket, shows why alone and asks nothing (ESC-855)', async () => {
    connection.served = ['subscribe', 'inbox_list'];
    try {
      inbox.asks = [decided()];
      const backend = shown();
      const region = screen.getByRole('region', { name: 'Ce qui change' });
      expect(within(region).getByTestId('wc-choice')).toHaveTextContent('Cartes empilées');
      expect(within(region).queryByTestId('wc-spec')).toBeNull();
      expect(region).not.toHaveTextContent('non lu');
      await new Promise((r) => setTimeout(r, 20));
      expect(backend.calls.some((c) => c.cmd === 'ticket_spec')).toBe(false);
    } finally {
      connection.served = null;
    }
  });

  it('speaks English', async () => {
    setLang('en');
    inbox.asks = [decided()];
    shown();
    const region = screen.getByRole('region', { name: 'What changes' });
    expect(within(region).getByTestId('wc-choice')).toHaveTextContent('Your choice · “Your turn” a-56 · November 28');
    expect(region).toHaveTextContent('The spec, updated with the code');
    await waitFor(() => expect(within(region).getByRole('button', { name: 'Open the diff of a-distance/en-voiture.md' })).toBeVisible());
  });
});
