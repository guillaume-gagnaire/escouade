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

type Model = { getVersionId(): number; getLineContent(n: number): string; getLinesContent(): string[] };
type Editor = {
  getModel(): Model | null;
  getScrollTop(): number;
  setScrollTop(top: number, scrollType?: number): void;
  getTopForLineNumber(line: number): number;
  getVisibleRanges(): { startLineNumber: number }[];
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

/** How long the place is held after a write, while the diff and the lines of the review are laid again. */
const SETTLE_MS = 1500;

/** The place read last on each editor (the e2e read it). */
const anchors = new WeakMap<object, Anchor>();
const kept = new WeakSet<object>();

/**
 * The editor `ed` (the file's side of the diff of a turn) keeps its place through the writes of the file: the first line
 * on screen read at each scroll the user makes, followed through each change of its model that is not typed (a write
 * of the agent read from the disk); a change typed or pasted by the user moves it as usual.
 */
export function keepPlace(ed: Editor): void {
  if (kept.has(ed)) return;
  kept.add(ed);
  let key = 0;
  const typed = () => Date.now() - key < 1000;
  const read = () => {
    const m = ed.getModel();
    const top = ed.getVisibleRanges()[0]?.startLineNumber;
    if (!m || !top) return;
    anchors.set(ed, {
      line: top,
      text: m.getLineContent(top),
      offset: ed.getScrollTop() - ed.getTopForLineNumber(top),
      version: m.getVersionId(),
    });
  };
  /**
   * After a write, while the diff is computed again and the lines of the review laid again (their zones move the text):
   * the place held, laid again at each change of the content's height, until the user moves or it is settled.
   */
  let settling: { line: number; offset: number; until: number } | null = null;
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
      const m = ed.getModel();
      const a = anchors.get(ed);
      // A scroll the change of the model made (its version moved since the place was read), or ours while the place is
      // held, is not the user's.
      if (settling || !e.scrollTopChanged || !m || (a && a.version !== m.getVersionId())) return;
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
      settling = { line, offset: a.offset, until: Date.now() + SETTLE_MS };
      hold();
      for (const ms of [60, 200, 500, 1000, SETTLE_MS + 20]) setTimeout(hold, ms);
    }),
    ed.onDidContentSizeChange(hold),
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
  ed.onDidDispose(() => subs.forEach((s) => s.dispose()));
  read();
}

/** The place read on the editor (tests). */
export const placeOf = (ed: object) => anchors.get(ed) ?? null;
