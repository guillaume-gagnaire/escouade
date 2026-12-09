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

/** The tone of a file's state on the phone (ESC-842): the dot and the word of « Agents », amber for what is left. */
export type TurnTone = 'wait' | 'run' | 'refused' | 'idle';
export function toneOf(state: ReviewFile['state']): TurnTone {
  if (state === 'toReview') return 'wait';
  if (state === 'reviewed' || state === 'generated') return 'run';
  if (state === 'refused' || state === 'partlyRefused') return 'refused';
  return 'idle';
}

/** The folder of a path, without its file (« src/lib/ »), or '' at the root. */
export function dirOf(path: string): string {
  const i = path.lastIndexOf('/');
  return i > 0 ? path.slice(0, i + 1) : '';
}
