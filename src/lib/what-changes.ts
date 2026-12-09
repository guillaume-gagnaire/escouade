// « Ce qui change » (ESC-846, Docs B2, design/docs-etude-2-3/PROPOSITIONS.md § B): what a ticket's validation shows of
// why it changed. The answers of « À toi » that settled it (a request `decision: true` of the ticket: its `tickets`, or
// the ticket of its author), and the pages of `.escouade/spec/` its work changes, read in its diff as code.
import { fList } from './format';
import { t } from './i18n';
import type { WindowAsk } from './types';

/** The folder of the product's spec, in the repository. */
export const SPEC_DIR = '.escouade/spec/';

/** The requests that settled the ticket `ticketId`: answered, a decision, tied to it; the oldest first. */
export function settledBy(asks: readonly WindowAsk[], ticketId: string): WindowAsk[] {
  return asks
    .filter((a) => a.decision && a.answer && (a.ticketId === ticketId || a.tickets.includes(ticketId)))
    .sort((a, b) => (a.answer?.at ?? 0) - (b.answer?.at ?? 0));
}

/** What the user chose, as words: the options picked, a yes or a no, a text, a task done. */
export function choiceOf(a: WindowAsk): string {
  const an = a.answer;
  if (!an) return '';
  if (an.options.length) {
    const labels = an.options.map((id) => a.options.find((o) => o.id === id)?.label ?? id);
    return fList(labels);
  }
  if (an.yes !== null) return an.yes ? a.yesLabel || t('inbox.answer.yes') : a.noLabel || t('inbox.answer.no');
  if (an.text) return an.text;
  if (an.done !== null) return t(an.done ? 'inboxViews.changes.done' : 'inboxViews.changes.notDone');
  return '';
}

/** A page's name, from the spec's folder: `a-distance/en-voiture.md`. */
export const pageName = (path: string) => (path.startsWith(SPEC_DIR) ? path.slice(SPEC_DIR.length) : path);
