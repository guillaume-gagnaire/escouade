// The Kanban's folded cards (ESC-73): a card folded shows a bar of its criteria met in place of their list, and hides its
// agent's steps; its chevron unfolds it. What the user chose is kept by ticket in the interface's state, with the default
// « Cartes repliées par défaut ». The component draws; these say.

import { t } from './i18n';
import { app } from './state.svelte';
import type { Ticket, UiState } from './types';

/** Whether the cards are folded unless the user unfolded one: true when never set. */
export const foldedByDefault = (ui: UiState) => ui.cardsFolded !== false;

/** Whether the card of `ticketId` shows its criteria and its steps: its own choice, else the default. */
export const isOpen = (ui: UiState, ticketId: string) => ui.cardsOpen?.[ticketId] ?? !foldedByDefault(ui);

/** What the bar of a folded card says: the criteria met, their total, and its name for a screen reader. */
export function criteriaBar(ticket: Pick<Ticket, 'criteria'>) {
  const total = ticket.criteria.length;
  const met = ticket.criteria.filter((c) => c.ok).length;
  return { met, total, label: t('board.card.fold.bar', { count: met, total }) };
}

/** The tone of the bar: as the card's state (under way, to test, blocked), else neutral. */
export function barTone(ticket: Pick<Ticket, 'column' | 'blocked'>): 'blocked' | 'doing' | 'review' | 'idle' {
  if (ticket.blocked) return 'blocked';
  if (ticket.column === 'doing') return 'doing';
  if (ticket.column === 'review') return 'review';
  return 'idle';
}

/** `open` kept for the card of `ticketId`; the choices of tickets gone are forgotten on the way. */
export function setCardOpen(ticketId: string, open: boolean) {
  const kept = forgetGone(app.ui.cardsOpen);
  kept[ticketId] = open;
  app.ui.cardsOpen = kept;
  app.persistUi();
}

/** « Tout déplier » / « Tout replier »: every card of `projectId` at once. */
export function setAllCards(projectId: string, open: boolean) {
  const kept = forgetGone(app.ui.cardsOpen);
  for (const x of Object.values(app.tickets)) if (x.projectId === projectId) kept[x.id] = open;
  app.ui.cardsOpen = kept;
  app.persistUi();
}

/** « Cartes repliées par défaut »: every card goes back to it, what was chosen card by card is forgotten. */
export function setFoldedByDefault(folded: boolean) {
  app.ui.cardsFolded = folded;
  app.ui.cardsOpen = {};
  app.persistUi();
}

function forgetGone(open: Record<string, boolean> | undefined): Record<string, boolean> {
  const kept: Record<string, boolean> = {};
  for (const [id, v] of Object.entries(open ?? {})) if (app.tickets[id]) kept[id] = v;
  return kept;
}
