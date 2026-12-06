/**
 * The review of an agent's turn on the phone (LR-6, ESC-58, `docs/LIVE-REVIEW.md` § 5): read only. The list of the
 * turn and a file's diff (the lines of PatchView), « À relire sur le poste »: no block kept nor refused on 390 px, on a
 * code seen only in part. Pure: the screen gives it the turn read from the core.
 */

import { patchLines, type DiffLine } from '$shared/lib/diff';
import type { ReviewFile, TurnView } from '$shared/lib/types';

/** What a file of the turn shows on the phone: its diff, or why it has none. */
export type TurnBody = { kind: 'diff'; lines: DiffLine[] } | { kind: 'tooLarge' } | { kind: 'binary' } | { kind: 'none' };

/** The files still to review (what the list's head counts). */
export const leftToReview = (v: TurnView) => v.files.filter((f) => f.state === 'toReview').length;

/** A file's diff of the turn, from its blocks (refused ones too, as they are on the disk). */
export function bodyOf(f: ReviewFile): TurnBody {
  if (f.mark === 'tooLarge') return { kind: 'tooLarge' };
  if (f.mark === 'binary') return { kind: 'binary' };
  if (!f.blocks.length) return { kind: 'none' };
  const hunks = f.blocks.filter((b) => b.state !== 'refused').map((b) => ({ oldStart: b.oldStart, newStart: b.newStart, lines: b.lines }));
  return hunks.length ? { kind: 'diff', lines: patchLines(hunks) } : { kind: 'none' };
}
