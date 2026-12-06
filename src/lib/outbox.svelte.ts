// The messages typed during a turn, held by the window until their delay is over or the turn ends (Cursor, OpenCode),
// so they can be edited or cancelled. The backend only hears of one once it goes.
//
// The notes of the live review (LR-4, ESC-56) go through it too: a refusal of a block puts its note here, held the
// delay even at rest (« Annuler » can take it back), the refusals of a file held together in one note; modified in
// place, never given back to the draft (refusing without telling the agent does not exist); cancelled, its blocks are
// put back. It goes as the review's (`review_send`), a line of the turn's work in the conversation.

import type { DraftAttachment } from './attachments';
import { flushDrafts, giveBack } from './drafts';
import { conversationOf } from './conversations.svelte';
import { capsOf } from './engines';
import { api } from './ipc';
import { readPref, removePref, writePref } from './prefs';
import { errorText } from './refusal';
import { t } from './i18n';
import { reportRefusal, sendDraft } from './send.svelte';
import { app, atWork } from './state.svelte';
import type { Agent, NotePart, ReviewMeta } from './types';

export type HoldMode = 'delay' | 'turnEnd';

/** A refusal a held note tells: what « Annuler » gives the core back. */
export interface HeldRefusal {
  part: NotePart;
  undo: string;
  /** Until when the core can put it back (ms since the epoch). */
  until: number;
}

/** The note of a review (LR-4): the file, its refusals, whether the user wrote it again. */
export interface HeldReview {
  file: string;
  refusals: HeldRefusal[];
  /** Written again by the user: kept as it is, a later refusal of the file starts a note of its own. */
  edited: boolean;
}

export interface Held {
  id: string;
  agentId: string;
  body: string;
  files: DraftAttachment[];
  mode: HoldMode;
  /** When it goes (ms since the epoch); null when it waits for the end of the turn. */
  at: number | null;
  /** A note of the live review (LR-4). */
  review?: HeldReview;
  /** Being modified in place (a review's note): its delay waits. */
  editing?: boolean;
}

const KEPT = 'held';
let held = $state.raw<Record<string, Held[]>>({});
const timers = new Map<string, ReturnType<typeof setTimeout>>();
/** Each agent's sends, one after the other: a message never overtakes one held before it. */
const chains = new Map<string, Promise<void>>();
let seq = 0;

export function heldOf(agentId: string): Held[] {
  return held[agentId] ?? [];
}

/** Resolves once the messages of `agentId` let go of are sent or refused. */
export function settled(agentId: string): Promise<void> {
  return chains.get(agentId) ?? Promise.resolve();
}

/** How a message typed now for `agent` is held, or null when it goes at once. Behind a held one, it is held the same way. */
export function holdModeOf(agent: Agent): HoldMode | null {
  const before = heldOf(agent.id).at(-1);
  if (before) return before.mode;
  if (!atWork(agent) || agent.setup || agent.worktreePending) return null;
  const midTurn = capsOf(agent.engine)?.midTurn;
  switch (midTurn) {
    case 'turnEnd':
      return 'turnEnd';
    case 'queued':
    case 'immediate':
      return app.settings.midTurnDelaySecs > 0 ? 'delay' : null;
    default:
      return null;
  }
}

export function hold(agentId: string, body: string, files: DraftAttachment[], mode: HoldMode): Held {
  // Never before the one held before it, whatever the delay is now.
  const after = heldOf(agentId).at(-1)?.at ?? 0;
  const at = mode === 'delay' ? Math.max(Date.now() + Math.max(0, app.settings.midTurnDelaySecs) * 1000, after) : null;
  const h: Held = { id: `held-${++seq}`, agentId, body, files, mode, at };
  put(agentId, [...heldOf(agentId), h]);
  if (at !== null)
    timers.set(
      h.id,
      setTimeout(() => sendNow(h.id), at - Date.now()),
    );
  return h;
}

/** How the note of a review for `agent` is held (LR-4): behind a held one, the same way; at work for a harness that
 * reads a message only at the end of its turn (or refuses one during it), until then; else the delay, even at rest, so
 * that « Annuler » can take it back; null when there is no delay. */
export function reviewModeOf(agent: Agent): HoldMode | null {
  const before = heldOf(agent.id).at(-1);
  if (before) return before.mode;
  const midTurn = capsOf(agent.engine)?.midTurn;
  if (atWork(agent) && (midTurn === 'turnEnd' || midTurn === 'refused')) return 'turnEnd';
  return app.settings.midTurnDelaySecs > 0 ? 'delay' : null;
}

/** The held note of the review of `file` that a new refusal joins: still held, not written again by the user. */
export function reviewNoteOf(agentId: string, file: string): Held | undefined {
  return heldOf(agentId).find(
    (h) => h.review?.file === file && !h.review.edited && !h.editing && h.review.refusals.every((r) => r.part.kind !== 'putBack'),
  );
}

/** What the line of the conversation says of a note. */
export function metaOf(file: string, parts: NotePart[]): ReviewMeta {
  const kind = parts.some((p) => p.kind === 'file') ? 'file' : parts.every((p) => p.kind === 'putBack') ? 'putBack' : 'blocks';
  return {
    file,
    kind,
    count: parts.length,
    reasons: parts.map((p) => p.reason.trim()).filter(Boolean),
    created: parts.some((p) => p.kind === 'file' && p.created),
  };
}

/**
 * The refusal `r` of `file` told to the agent (LR-4): joined to the note of that file still held, else a note of its
 * own, held as `reviewModeOf` says (sent at once without a delay). Its text is the core's, in the language of the
 * texts for the agent.
 */
export async function holdReview(agent: Agent, file: string, r: HeldRefusal): Promise<void> {
  // What « Annuler » put back after its note went is a note of its own.
  const joined = r.part.kind === 'putBack' ? undefined : reviewNoteOf(agent.id, file);
  if (joined) {
    const refusals = [...joined.review!.refusals, r];
    const body = await api.reviewNote(
      agent.id,
      file,
      refusals.map((x) => x.part),
    );
    const still = find(joined.id);
    if (still && still.review && !still.review.edited && !still.editing) {
      replace({ ...still, body, review: { ...still.review, refusals } });
      return;
    }
    // Gone meanwhile (sent, cancelled, being modified): a note of its own.
  }
  const body = await api.reviewNote(agent.id, file, [r.part]);
  const review: HeldReview = { file, refusals: [r], edited: false };
  const mode = reviewModeOf(agent);
  if (mode === null) {
    const h: Held = { id: `held-${++seq}`, agentId: agent.id, body, files: [], mode: 'delay', at: Date.now(), review };
    put(agent.id, [...heldOf(agent.id), h]);
    release(h);
    return;
  }
  const h = hold(agent.id, body, [], mode);
  replace({ ...find(h.id)!, review });
}

/** Whether the note of a refusal (its `undo`) is still held: « Annuler » then takes it out, nothing is said. */
export function heldRefusal(agentId: string, undo: string): Held | undefined {
  return heldOf(agentId).find((h) => h.review?.refusals.some((r) => r.undo === undo));
}

/** The refusal `undo` taken out of its held note (its block put back): the note written again, or gone when it was its last. */
export async function withdrawRefusal(agentId: string, undo: string): Promise<boolean> {
  const h = heldRefusal(agentId, undo);
  if (!h?.review) return false;
  const refusals = h.review.refusals.filter((r) => r.undo !== undo);
  if (!refusals.length) {
    drop(h);
    return true;
  }
  // Written again by the user: their words stay, the refusal is out of what goes with it.
  const body = h.review.edited
    ? h.body
    : await api.reviewNote(
        agentId,
        h.review.file,
        refusals.map((r) => r.part),
      );
  const still = find(h.id);
  if (still?.review) replace({ ...still, body, review: { ...still.review, refusals } });
  return true;
}

/** The text of a held note modified in place (a review's): its delay waits meanwhile. */
export function beginEdit(id: string) {
  const h = find(id);
  if (!h) return;
  clearTimeout(timers.get(h.id));
  timers.delete(h.id);
  replace({ ...h, editing: true });
}

/** The text modified kept: its delay starts again (no sooner than the one held before it). */
export function endEdit(id: string, body: string | null) {
  const h = find(id);
  if (!h) return;
  const text = body?.trim() ? body : h.body;
  const edited = body !== null && text !== h.body;
  const list = heldOf(h.agentId);
  const after = list[list.indexOf(h) - 1]?.at ?? 0;
  const at = h.mode === 'delay' ? Math.max(Date.now() + Math.max(0, app.settings.midTurnDelaySecs) * 1000, after) : null;
  const next: Held = {
    ...h,
    body: text,
    editing: false,
    at,
    review: h.review ? { ...h.review, edited: h.review.edited || edited } : undefined,
  };
  replace(next);
  if (at !== null)
    timers.set(
      h.id,
      setTimeout(() => sendNow(h.id), at - Date.now()),
    );
  // Its turn ended while it was being modified: it goes now.
  else if (app.agents[h.agentId] && !atWork(app.agents[h.agentId]) && heldOf(h.agentId)[0]?.id === h.id) release(next);
}

/** Sends the message `id` now, after the ones held before it. */
export function sendNow(id: string) {
  const h = find(id);
  if (!h) return;
  const list = heldOf(h.agentId);
  for (const m of list.slice(0, list.indexOf(h) + 1)) release(m);
}

export function editHeld(id: string) {
  const h = find(id);
  if (!h) return;
  // A review's note is modified in place: given back to the draft, it could be dropped there unsaid.
  if (h.review) return beginEdit(id);
  drop(h);
  giveBack(h.agentId, h.body, h.files);
  app.focusComposer++;
}

export function cancelHeld(id: string) {
  const h = find(id);
  if (!h) return;
  // A review's note cancelled puts its blocks back: refusing without telling the agent does not exist.
  if (h.review) return void cancelReview(h);
  drop(h);
  for (const f of h.files) if (f.file && !f.file.origin) api.attachDiscard(h.agentId, f.file.path).catch(() => {});
}

/** Gives every message held for `agentId` back to its draft, in their order, sending none. */
export function returnHeld(agentId: string) {
  // `giveBack` puts each before the draft: newest first, so the oldest ends at its head.
  for (const h of [...heldOf(agentId)].reverse()) {
    drop(h);
    giveBack(agentId, h.body, h.files);
  }
}

/** Its refusals undone, newest first, then the note dropped; one the core can no longer put back keeps the note. */
async function cancelReview(h: Held) {
  for (const r of [...h.review!.refusals].reverse()) {
    try {
      await api.reviewUndo(h.agentId, r.undo);
      await withdrawRefusal(h.agentId, r.undo);
    } catch (e) {
      app.toast(t('conv.held.reviewKept', { error: errorText(e) }), 'error');
      return;
    }
  }
}

function replace(h: Held) {
  put(
    h.agentId,
    heldOf(h.agentId).map((m) => (m.id === h.id ? h : m)),
  );
}

function find(id: string): Held | undefined {
  for (const list of Object.values(held)) {
    const h = list.find((m) => m.id === id);
    if (h) return h;
  }
}

function put(agentId: string, list: Held[]) {
  const { [agentId]: _, ...rest } = held;
  const had = agentId in held;
  held = list.length ? { ...rest, [agentId]: list } : rest;
  // The backend then skips the « done » alert and holds off an update's restart.
  if (had !== list.length > 0) api.setHeld(Object.keys(held)).catch(() => {});
  keep();
}

/** The texts held, in the preferences: a quit or a crash before they go leaves them for the next start. */
function keep() {
  const texts = Object.entries(held)
    .map(([agentId, list]) => [
      agentId,
      list
        .map((h) => h.body)
        .filter(Boolean)
        .join('\n\n'),
    ])
    .filter(([, text]) => text);
  if (texts.length) writePref(KEPT, JSON.stringify(Object.fromEntries(texts)));
  else removePref(KEPT);
}

/** Gives the texts held when the app last stopped back to their drafts. */
export function restoreHeld() {
  const kept = readPref(KEPT);
  if (!kept) return;
  removePref(KEPT);
  try {
    for (const [agentId, text] of Object.entries(JSON.parse(kept) as Record<string, string>)) giveBack(agentId, text, []);
  } catch {
    // Not written by this version: dropped.
  }
}

function drop(h: Held) {
  clearTimeout(timers.get(h.id));
  timers.delete(h.id);
  put(
    h.agentId,
    heldOf(h.agentId).filter((m) => m.id !== h.id),
  );
}

function release(h: Held) {
  if (h.editing) return;
  drop(h);
  const before = chains.get(h.agentId) ?? Promise.resolve();
  const mine = before.then(() => deliver(h)).catch((e) => console.error(e));
  chains.set(h.agentId, mine);
  void mine.then(() => {
    if (chains.get(h.agentId) === mine) chains.delete(h.agentId);
  });
}

async function deliver(h: Held) {
  const agent = app.agents[h.agentId];
  if (!agent) return;
  if (agent.archived) return giveBack(h.agentId, h.body, h.files);
  try {
    if (h.review)
      await api.reviewSend(
        h.agentId,
        h.body,
        metaOf(
          h.review.file,
          h.review.refusals.map((r) => r.part),
        ),
      );
    else await sendDraft(h.agentId, h.body, h.files);
    conversationOf(h.agentId).noAccount = null;
  } catch (e) {
    if (!app.agents[h.agentId]) return;
    giveBack(h.agentId, h.body, h.files);
    reportRefusal(h.agentId, e);
    // Refused, it started no turn: the next one waiting for a turn end goes now.
    if (h.mode === 'turnEnd' && !atWork(app.agents[h.agentId])) turnEnded(h.agentId);
  }
}

function turnEnded(agentId: string) {
  if (app.agents[agentId]?.archived) return returnHeld(agentId);
  const first = heldOf(agentId).find((m) => m.mode === 'turnEnd');
  if (first) release(first);
}

/** The window closing or reloading: what is held goes to the drafts. */
function returnAll() {
  for (const agentId of Object.keys(held)) returnHeld(agentId);
  flushDrafts();
}

restoreHeld();
app.onTurnEnded(turnEnded);
app.onAgentRemoved((agentId) => {
  for (const h of heldOf(agentId)) drop(h);
});
if (typeof window !== 'undefined') window.addEventListener('pagehide', returnAll);
