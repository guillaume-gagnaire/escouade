// La relecture en direct, LR-5 (ESC-57; docs/LIVE-REVIEW.md § 4): the review of a turn, pure of monaco and of the
// app's state, so that the tests run it alone. The core says each file's state (LR-1: reviewed while what the agent left
// in it holds, its blocks' ids being what they change); this says what the view « Relecture du tour », its floating bar,
// the block « Travail » of the conversation and « Valider » show of it.
//
// - Reviewed: « relu » (every block kept), « refusé en partie » (a block undone), « refusé » (the file back to its
//   start), « généré » (reviewed by itself). To review: « à relire », and « modifié hors de son tour » (nothing of it to
//   keep until the agent writes it again).
// - ‹ › go to the next file to review, around the list; with none left, to the next file.
// - « Tout garder » keeps each file at the hash the window showed (`review_keep_all`), and accepts the writes the agent
//   waits on (the button says how many).

import type { PendingRequest, ReviewFile, TurnView } from './types';
import type { WorkFile, WorkRow } from './workgroups';

export type ReviewState = ReviewFile['state'];

/** What a chip of the block « Travail » says of its file (ESC-12's free field `review`). */
export type ReviewChip = 'toReview' | 'reviewed' | 'partlyRefused' | 'refused';

const REVIEWED: ReadonlySet<ReviewState> = new Set(['reviewed', 'partlyRefused', 'refused', 'generated']);

/** Whether a file is reviewed (the core's count). */
export const isReviewed = (state: ReviewState): boolean => REVIEWED.has(state);

/** The chip of a file: « à relire », « relu », « refusé en partie », « refusé ». */
export function chipOf(f: Pick<ReviewFile, 'state'>): ReviewChip {
  if (f.state === 'partlyRefused' || f.state === 'refused') return f.state;
  return isReviewed(f.state) ? 'reviewed' : 'toReview';
}

export interface ReviewSummary {
  total: number;
  reviewed: number;
  /** Not reviewed: to review, or modified out of the turn. */
  toReview: number;
  /** Of those, the files new to the turn (« dont 1 nouveau »). */
  created: number;
  /** The blocks undone on the disk, in all files. */
  refusedBlocks: number;
}

export function summary(view: TurnView | null | undefined): ReviewSummary {
  const files = view?.files ?? [];
  const left = files.filter((f) => !isReviewed(f.state));
  return {
    total: files.length,
    reviewed: files.length - left.length,
    toReview: left.length,
    created: left.filter((f) => f.created).length,
    refusedBlocks: files.reduce((n, f) => n + f.blocks.filter((b) => b.state === 'refused').length, 0),
  };
}

/** The place of `path` in the list, from 1 (0: not in it). */
export function position(view: TurnView | null | undefined, path: string | null | undefined): number {
  if (!view || !path) return 0;
  return view.files.findIndex((f) => f.path === path) + 1;
}

/**
 * ‹ (`-1`) or › (`1`) from `current`: the next file to review around the list, the shown one left out; with none to
 * review, the next file. From nowhere, the first (or the last) of them. Null for an empty list.
 */
export function step(view: TurnView | null | undefined, current: string | null | undefined, dir: 1 | -1): string | null {
  const files = view?.files ?? [];
  if (!files.length) return null;
  const n = files.length;
  const at = files.findIndex((f) => f.path === current);
  const left = files.some((f, i) => i !== at && !isReviewed(f.state));
  for (let k = 1; k <= n; k++) {
    const i = at < 0 ? (dir === 1 ? k - 1 : n - k) : (((at + dir * k) % n) + n) % n;
    const f = files[i];
    if (i === at && n > 1) continue;
    if (!left || !isReviewed(f.state)) return f.path;
  }
  return null;
}

/** What « Tout garder » sends: each file of the list at the hash the window showed (`''`: not there). */
export function expectedOf(view: TurnView): Record<string, string> {
  return Object.fromEntries(view.files.map((f) => [f.path, f.hash ?? '']));
}

/** The tools that write a file, as the core knows them (`review::written_by`). */
const WRITES = new Set(['write', 'edit', 'multiedit', 'notebookedit', 'create', 'str_replace', 'apply_patch']);

/** The requests to write a file the agent waits on: what « Tout garder » accepts (« Tout accepter (2 demandes) »). */
export function writeRequests(requests: readonly PendingRequest[] | null | undefined): PendingRequest[] {
  return (requests ?? []).filter((r) => r.kind === 'permission' && WRITES.has(r.tool.toLowerCase()));
}

/** A path as both lists write it: `/`, no `./`. */
const norm = (p: string) => p.replace(/\\/g, '/').replace(/^\.\//, '');

/**
 * The rows of a conversation with the review's state on the chips of the block « Travail » (ESC-12's `review`): each
 * file of the turn on the last block that changed it (an older block that wrote it says nothing: its work was read
 * since, or is in the newer one). The rows are left as they are when there is nothing to say.
 */
export function withReview(rows: WorkRow[], view: TurnView | null | undefined): WorkRow[] {
  if (!view?.files.length) return rows;
  const states = new Map(view.files.map((f) => [norm(f.path), chipOf(f)]));
  const last = new Map<string, number>();
  rows.forEach((r, i) => {
    if (r.kind !== 'work') return;
    for (const f of r.files) if (states.has(norm(f.path))) last.set(norm(f.path), i);
  });
  if (!last.size) return rows;
  return rows.map((r, i) => {
    if (r.kind !== 'work' || !r.files.some((f) => last.get(norm(f.path)) === i)) return r;
    const files: WorkFile[] = r.files.map((f) => (last.get(norm(f.path)) === i ? { ...f, review: states.get(norm(f.path)) } : f));
    return { ...r, files };
  });
}

/** The files of a block « Travail » still to review (its header's « · 2 à relire »). */
export const toReviewIn = (files: readonly WorkFile[]): number => files.filter((f) => f.review === 'toReview').length;

/**
 * Whether « Valider » asks first (« Relire avant de valider », off by default): files of the agent's turn are not
 * reviewed. It never blocks: the confirmation validates. The autopilot and the MCP server never come here.
 */
export function asksBeforeApprove(on: boolean | undefined, view: TurnView | null | undefined): boolean {
  return !!on && summary(view).toReview > 0;
}
