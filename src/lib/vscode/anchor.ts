// La relecture en direct, LR-6 (ESC-58; docs/LIVE-REVIEW.md § 5): an agent that writes the file being reviewed. The diff
// is made again in place and the place read stays, anchored on the text, not on a line number: the first line on screen
// is followed through the write (the lines written above it push it down), and found again by its text when the file
// was replaced whole. Pure of monaco: `keepPlace` lays it on an editor.

/** The place read: the first line on screen (from 1), its text and how far into it the view is scrolled (px). */
export interface Anchor {
  line: number;
  text: string;
  offset: number;
  /** The model's version it was read at. */
  version: number;
}

/** A change of the model, as monaco tells it (its range in the text before the change). */
export interface LineChange {
  range: { startLineNumber: number; endLineNumber: number };
  text: string;
}

/**
 * Where the line `a` is after the changes (in the text before them, as monaco gives them): moved by what was written
 * and taken out above it. Null when a change touched it (to be found again by its text).
 */
export function moved(line: number, changes: readonly LineChange[]): number | null {
  let delta = 0;
  for (const c of changes) {
    const { startLineNumber: s, endLineNumber: e } = c.range;
    const added = c.text.split('\n').length - 1;
    if (e < line) delta += added - (e - s);
    else if (s <= line) return null;
  }
  return line + delta;
}

/** The line of `lines` (from 1) whose text is `text`, the nearest to `near`; null when none is. */
export function nearest(lines: readonly string[], text: string, near: number): number | null {
  const at = Math.min(Math.max(near, 1), Math.max(lines.length, 1)) - 1;
  for (let d = 0; d < lines.length; d++) {
    if (at - d >= 0 && lines[at - d] === text) return at - d + 1;
    if (at + d < lines.length && lines[at + d] === text) return at + d + 1;
  }
  return null;
}

/** Where the place read is after a write: moved with its line, else found again by its text, else where it was. */
export function placeAfter(a: Anchor, changes: readonly LineChange[] | null, lines: readonly string[]): number {
  const m = changes ? moved(a.line, changes) : null;
  if (m !== null && lines[m - 1] === a.text) return m;
  return nearest(lines, a.text, m ?? a.line) ?? Math.min(m ?? a.line, Math.max(lines.length, 1));
}

/**
 * The line at the top of the view scrolled to `top` px (from 1): the last of the `count` lines whose top (`topOf`, the
 * view zones above it counted) is not below it. Read from the layout, not from the lines drawn last: while the lines of
 * the review are laid again, the diff editor scrolls before it draws, and the lines drawn are those of the scroll before
 * (ESC-85: the place read one line too high, its offset negative).
 */
export function lineAt(top: number, count: number, topOf: (line: number) => number): number {
  let lo = 1;
  let hi = Math.max(count, 1);
  while (lo < hi) {
    const mid = Math.ceil((lo + hi) / 2);
    if (topOf(mid) <= top) lo = mid;
    else hi = mid - 1;
  }
  return lo;
}

type Model = {
  getVersionId(): number;
  getLineCount(): number;
  getLineContent(n: number): string;
  getLinesContent(): string[];
};
type Editor = {
  getModel(): Model | null;
  getScrollTop(): number;
  setScrollTop(top: number, scrollType?: number): void;
  getTopForLineNumber(line: number): number;
  onDidScrollChange(f: (e: { scrollTopChanged: boolean }) => void): { dispose(): void };
  onDidChangeModelContent(f: (e: { changes: LineChange[]; isFlush: boolean; versionId: number }) => void): {
    dispose(): void;
  };
  onDidChangeModel(f: () => void): { dispose(): void };
  onKeyDown(f: () => void): { dispose(): void };
  onMouseWheel(f: () => void): { dispose(): void };
  onMouseDown(f: () => void): { dispose(): void };
  onDidContentSizeChange(f: () => void): { dispose(): void };
  onDidPaste(f: () => void): { dispose(): void };
  onDidDispose(f: () => void): { dispose(): void };
};

/**
 * How long the place is held after the last move of the layout (the diff and the lines of the review laid again), and
 * at most after the move that began the hold.
 */
const SETTLE_MS = 1500;
const SETTLE_MAX_MS = 10_000;

/** The place read last on each editor (the e2e read it). */
const anchors = new WeakMap<object, Anchor>();
const kept = new WeakSet<object>();
/** How each editor kept lets its place go to a scroll the app makes (`letGo`). */
const goes = new WeakMap<object, () => void>();

/**
 * The app is about to scroll the editor where it wants (the follow at the block written, a reason opened in view): the
 * place held lets go, and the scroll is read as the place, as a gesture of the user's would be.
 */
export function letGo(ed: object | null | undefined): void {
  if (ed) goes.get(ed)?.();
}

/**
 * The editor `ed` (the file's side of the diff of a turn) keeps its place through the writes of the file: the first line
 * on screen read at each scroll the user makes, followed through each change of its model that is not typed (a write
 * of the agent read from the disk); a change typed or pasted by the user moves it as usual.
 *
 * The place is also held through each move of the layout (ESC-85): the lines of the review laid again (a write of the
 * agent reaches the core before it reaches the editor: its block's line comes first, above the place, on a text not
 * written yet), and the scroll the diff editor makes to keep its two sides together. Monaco keeps the scroll top through
 * a view zone laid, so the text read went down (one line in the e2e on the CI's runner); and a scroll of the diff read
 * as the user's, in a layout half laid, took that line as the place. A scroll the app wants says so first (`letGo`).
 */
export function keepPlace(ed: Editor): void {
  if (kept.has(ed)) return;
  kept.add(ed);
  let key = 0;
  const typed = () => Date.now() - key < 1000;
  const read = () => {
    const m = ed.getModel();
    if (!m) return;
    const scroll = ed.getScrollTop();
    const top = lineAt(scroll, m.getLineCount(), (n) => ed.getTopForLineNumber(n));
    anchors.set(ed, {
      line: top,
      text: m.getLineContent(top),
      offset: scroll - ed.getTopForLineNumber(top),
      version: m.getVersionId(),
    });
  };
  /**
   * The place held, laid again at each move of the layout and at each scroll that is not the user's, until the user
   * moves or the layout has been still for SETTLE_MS (not a fixed time: on a slow machine the lines of the review come
   * late), then read again.
   */
  let settling: { line: number; offset: number; until: number; end: number } | null = null;
  const settle = (line: number, offset: number) => {
    const now = Date.now();
    settling = { line, offset, until: now + SETTLE_MS, end: now + SETTLE_MAX_MS };
    hold();
    for (const ms of [60, 200, 500, 1000, SETTLE_MS + 20]) setTimeout(hold, ms);
  };
  const hold = () => {
    if (!settling) return;
    if (Date.now() > settling.until) {
      settling = null;
      read();
      return;
    }
    ed.setScrollTop(ed.getTopForLineNumber(settling.line) + settling.offset, 1);
  };
  const release = () => {
    if (!settling) return;
    settling = null;
    read();
  };
  const subs = [
    ed.onDidScrollChange((e) => {
      // While the place is held, a scroll that is not the user's is laid back to it.
      if (settling) return hold();
      const m = ed.getModel();
      const a = anchors.get(ed);
      // A scroll the change of the model made (its version moved since the place was read) is not the user's.
      if (!e.scrollTopChanged || !m || (a && a.version !== m.getVersionId())) return;
      read();
    }),
    ed.onDidChangeModelContent((e) => {
      const a = anchors.get(ed);
      const m = ed.getModel();
      if (!a || !m || typed()) {
        settling = null;
        queueMicrotask(read);
        return;
      }
      const line = placeAfter(a, e.isFlush ? null : e.changes, m.getLinesContent());
      anchors.set(ed, { line, text: m.getLineContent(line), offset: a.offset, version: m.getVersionId() });
      settle(line, a.offset);
    }),
    ed.onDidContentSizeChange(() => {
      if (settling) {
        settling.until = Math.min(Date.now() + SETTLE_MS, settling.end);
        setTimeout(hold, settling.until - Date.now() + 20);
        return hold();
      }
      // The layout moved under the place: held where it was.
      const a = anchors.get(ed);
      const m = ed.getModel();
      if (a && m && a.version === m.getVersionId()) settle(a.line, a.offset);
    }),
    ed.onMouseWheel(release),
    ed.onMouseDown(release),
    ed.onDidChangeModel(() => {
      settling = null;
      anchors.delete(ed);
    }),
    ed.onKeyDown(() => {
      key = Date.now();
      release();
    }),
    ed.onDidPaste(() => (key = Date.now())),
  ];
  goes.set(ed, release);
  ed.onDidDispose(() => subs.forEach((s) => s.dispose()));
  read();
}

/** The place read on the editor (tests). */
export const placeOf = (ed: object) => anchors.get(ed) ?? null;
