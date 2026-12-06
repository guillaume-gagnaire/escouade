// La relecture en direct, LR-2 (ESC-54; docs/LIVE-REVIEW.md § 2): the rules of the editor that follows an agent, pure of
// monaco and of the app's state, so that the tests run them alone. The store (`follow.svelte.ts`) and the workbench
// (`vscode/turn.ts`) apply them.
//
// - Taking the hand (LR4): scrolling in the editor, a press in it (the text, a tab, the explorer, a scrollbar), a key
//   typed in it, a file opened (the tree, Ctrl+P, a link of a conversation). Not hovering, not the conversation.
// - What a write showed (LR2): the file whose content changed since the review was last read, at the first block its
//   last call wrote.
// - The tabs (LR3): eight opened by the follow at most; past them the oldest reviewed goes first, then the oldest seen,
//   then the oldest; never a tab the user opened (it is not the follow's), pinned, modified or on screen.

import { IS_MAC } from './platform';
import type { ReviewFile, TurnView } from './types';

/** A gesture in the workbench, as its listeners see it. */
export interface Gesture {
  type: 'wheel' | 'pointerdown' | 'keydown' | 'open';
  key?: string;
  code?: string;
  ctrlKey?: boolean;
  altKey?: boolean;
  metaKey?: boolean;
  shiftKey?: boolean;
}

/** Keys pressed alone that type nothing and move nothing: holding a modifier is not taking the hand. */
const LONE = new Set(['Control', 'Shift', 'Alt', 'AltGraph', 'Meta', 'OS', 'CapsLock', 'NumLock', 'Fn', 'Dead', 'Unidentified']);

/** « Reprendre » (LR4): Ctrl+Alt+R (⌘⌥R on macOS), by the key's place. */
export function resumeKey(e: Omit<Gesture, 'type'>, mac = IS_MAC): boolean {
  const primary = mac ? !!e.metaKey : !!e.ctrlKey;
  return primary && !!e.altKey && !e.shiftKey && (e.code === 'KeyR' || e.key?.toLowerCase() === 'r');
}

/** Whether the gesture takes the hand from the follow: it pauses. */
export function takesOver(g: Gesture, mac = IS_MAC): boolean {
  if (g.type !== 'keydown') return true;
  if (!g.key || LONE.has(g.key)) return false;
  return !resumeKey(g, mac);
}

/** Where the follow shows a file of the turn: its path, the line to bring near the top, the lines just written. */
export interface Shown {
  path: string;
  /** From 1. */
  line: number;
  /** The lines written from `line` (0: lines gone only, nothing to light). */
  lines: number;
  /** Not there at the start of the turn: a new tab marked « A ». */
  created: boolean;
}

/** A file the follow never opens by itself (§ 5): too large, generated, binary, or gone. */
const unshown = (f: ReviewFile) => f.mark !== null || f.deleted || f.state === 'outside';

/**
 * A file of the turn opened from the review (LR-5: the view « Relecture du tour », ‹ ›, a chip of the block « Travail »,
 * a file not reviewed of « Valider »): at its first block to review, else its first block not refused.
 */
export function shownAt(f: ReviewFile): Shown {
  const b = f.blocks.find((x) => x.state === 'toReview');
  return b ? at(f, (id) => id === b.id) : at(f, () => false);
}

/** A file shown at its first block not refused (`fresh`: the ids its last call wrote, preferred). */
function at(f: ReviewFile, fresh: (id: string) => boolean): Shown {
  const live = f.blocks.filter((b) => b.state !== 'refused');
  const b = live.find((x) => fresh(x.id)) ?? live[0];
  return { path: f.path, line: Math.max(1, b?.newStart ?? 1), lines: b?.newLines ?? 0, created: f.created };
}

/**
 * The write a `review` event told: the last file of `next` whose content is not the one of `prev` (a file new to the
 * turn, or its hash changed), at the first block its call wrote (a block not in `prev`). Null when nothing it would show
 * changed (a block kept, a file it never opens by itself).
 */
export function lastWrite(prev: TurnView | null, next: TurnView): Shown | null {
  for (let i = next.files.length - 1; i >= 0; i--) {
    const f = next.files[i];
    const before = prev?.files.find((x) => x.path === f.path && x.root === f.root);
    if (before && before.hash === f.hash) continue;
    if (unshown(f)) continue;
    const old = new Set(before?.blocks.map((b) => b.id) ?? []);
    return at(f, (id) => !old.has(id));
  }
  return null;
}

/**
 * The start of the file `path` shown last came after its write (the version of the branch's base, read in the background
 * when nothing could make it again, LR-1): until then the file seemed new, one block of it all. Where to show it now, its
 * content the same: its first block. Null otherwise.
 */
export function startCame(prev: TurnView | null, next: TurnView, path: string): Shown | null {
  const f = next.files.find((x) => x.path === path);
  const before = f && prev?.files.find((x) => x.path === f.path && x.root === f.root);
  if (!f || !before || unshown(f) || before.hash !== f.hash || !before.created || f.created) return null;
  return at(f, () => false);
}

/** Where to show a turn when the follow comes to it without a write told: its last file (the order it touched them). */
export function lastOfTurn(view: TurnView): Shown | null {
  for (let i = view.files.length - 1; i >= 0; i--) {
    const f = view.files[i];
    if (!unshown(f)) return at(f, () => false);
  }
  return null;
}

/** A tab the follow opened, as the workbench sees it. */
export interface FollowTab {
  key: string;
  /** When the follow opened it: the smaller, the older. */
  order: number;
  pinned: boolean;
  /** Modified and not saved. */
  dirty: boolean;
  /** Its file is reviewed (every block decided, LR-1). */
  reviewed: boolean;
  /** Shown once since it opened (a tab opened while paused is not). */
  seen: boolean;
  /** The tab on screen. */
  active: boolean;
}

/** The most tabs the follow keeps open. */
export const MAX_FOLLOW_TABS = 8;

/**
 * The follow's tabs to close for it to keep `max` at most: the oldest reviewed first, then the oldest seen, then the
 * oldest; never one pinned, modified or on screen (the user's tabs are not in `tabs`).
 */
export function tabsToClose(tabs: readonly FollowTab[], max = MAX_FOLLOW_TABS): string[] {
  const over = tabs.length - max;
  if (over <= 0) return [];
  const rank = (t: FollowTab) => (t.reviewed ? 0 : t.seen ? 1 : 2);
  return tabs
    .filter((t) => !t.pinned && !t.dirty && !t.active)
    .sort((a, b) => rank(a) - rank(b) || a.order - b.order)
    .slice(0, over)
    .map((t) => t.key);
}

/** What a file the follow does not open is (LR-6, § 5): too large (« Comparer »), generated, an image, another binary. */
export type Aside = 'tooLarge' | 'generated' | 'image' | 'binary';

const IMAGE = /\.(png|jpe?g|jfif|gif|webp|avif|bmp|ico|svg)$/i;

/**
 * The files of the turn the follow lists without opening them (LR-6, § 5), in the order the agent wrote them: past
 * 1 Mo or 20 000 lines, generated (reviewed by themselves), binary (an image shown before / after). A file deleted or
 * changed out of the turn is not one of them.
 */
export function asides(view: TurnView | null): { file: ReviewFile; kind: Aside }[] {
  if (!view) return [];
  const out: { file: ReviewFile; kind: Aside }[] = [];
  for (const f of view.files) {
    if (f.deleted || f.state === 'outside' || !f.mark || f.mark === 'deleted') continue;
    const kind: Aside = f.mark === 'binary' ? (IMAGE.test(f.path) ? 'image' : 'binary') : f.mark;
    out.push({ file: f, kind });
  }
  return out;
}
