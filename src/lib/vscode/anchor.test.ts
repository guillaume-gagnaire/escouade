import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { keepPlace, letGo, lineAt, moved, nearest, placeAfter, placeOf, type LineChange } from './anchor';

const ch = (s: number, e: number, text: string): LineChange => ({ range: { startLineNumber: s, endLineNumber: e }, text });

describe('the place read through a write of the agent (LR-6)', () => {
  it('moves down with the lines written above it, up with those taken out', () => {
    expect(moved(40, [ch(3, 3, 'a\nb\nc\n')])).toBe(43);
    expect(moved(40, [ch(3, 6, '')])).toBe(37);
    expect(moved(40, [ch(50, 52, 'x\n')])).toBe(40);
    // A change of its own line: found again by its text.
    expect(moved(40, [ch(39, 41, 'x')])).toBeNull();
  });

  it('finds a line by its text, the nearest to where it was', () => {
    const lines = ['a', 'x', 'b', 'x', 'c'];
    expect(nearest(lines, 'x', 4)).toBe(4);
    expect(nearest(lines, 'x', 1)).toBe(2);
    expect(nearest(lines, 'z', 3)).toBeNull();
  });

  it('keeps the text on screen, whether the file was patched or replaced whole', () => {
    const after = ['zéro', 'moins un', 'un', 'deux', 'trois'];
    const a = { line: 2, text: 'deux', offset: 0, version: 1 };
    expect(placeAfter(a, [ch(1, 1, 'zéro\nmoins un\n')], after)).toBe(4);
    expect(placeAfter(a, null, after)).toBe(4);
    // Its text gone: where it would have been.
    expect(placeAfter({ ...a, text: 'deux bis' }, [ch(1, 1, 'zéro\nmoins un\n')], after)).toBe(4);
  });
});

/**
 * An editor as monaco lays it, for `keepPlace`: lines of `LINE` px, view zones (the lines of the review) between them,
 * a scroll top. A zone laid keeps the scroll top, as monaco does: the text below it moves.
 */
const LINE = 19;
function fakeEditor(lines: string[]) {
  type F = (e: never) => void;
  const on: Record<string, F[]> = {};
  const sub = (k: string) => (f: F) => ((on[k] ??= []).push(f), { dispose: () => {} });
  const fire = (k: string, e?: unknown) => (on[k] ?? []).forEach((f) => f(e as never));
  let version = 1;
  let scroll = 0;
  const zones: { after: number; px: number }[] = [];
  const topOf = (n: number) => (n - 1) * LINE + zones.filter((z) => z.after < n).reduce((s, z) => s + z.px, 0);
  const ed = {
    getModel: () => ({
      getVersionId: () => version,
      getLineCount: () => lines.length,
      getLineContent: (n: number) => lines[n - 1],
      getLinesContent: () => lines,
    }),
    getScrollTop: () => scroll,
    setScrollTop(top: number) {
      if (top === scroll) return;
      scroll = top;
      fire('scroll', { scrollTopChanged: true });
    },
    getTopForLineNumber: topOf,
    getVisibleRanges: () => [{ startLineNumber: lineAt(scroll, lines.length, topOf) }],
    onDidScrollChange: sub('scroll'),
    onDidChangeModelContent: sub('content'),
    onDidChangeModel: sub('model'),
    onKeyDown: sub('key'),
    onMouseWheel: sub('wheel'),
    onMouseDown: sub('down'),
    onDidContentSizeChange: sub('size'),
    onDidPaste: sub('paste'),
    onDidDispose: sub('dispose'),
  };
  return {
    ed,
    /** The user scrolls to `top`, at the wheel. */
    wheel(top: number) {
      fire('wheel');
      ed.setScrollTop(top);
    },
    /** The agent's write read from the disk: `text` put after the line `after`. */
    write(after: number, text: string[]) {
      lines.splice(after, 0, ...text);
      version++;
      fire('content', {
        changes: [{ range: { startLineNumber: after, endLineNumber: after }, text: text.map((t) => `\n${t}`).join('') }],
        isFlush: false,
        versionId: version,
      });
    },
    /** A line of the review laid after the line `after` (`decisions.ts`): the content's height changes. */
    zone(after: number, px: number) {
      zones.push({ after, px });
      fire('size');
    },
    /** The line of the review `i` (in the order laid) now `px` high: the content's height changes. */
    resize(i: number, px: number) {
      zones[i].px = px;
      fire('size');
    },
    /** The diff editor scrolls its two sides together again (its start's side laid again): not the user. */
    sync(dy: number) {
      ed.setScrollTop(scroll + dy);
    },
    /** The text of the first line whole on screen (what the e2e reads). */
    top: () => {
      const n = lineAt(scroll, lines.length, topOf);
      return lines[topOf(n) < scroll ? n : n - 1];
    },
  };
}

describe('keepPlace: the place read held on the editor (LR-6, ESC-85)', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());
  const file = () => Array.from({ length: 60 }, (_, i) => `export const ligne${i + 1} = ${i + 1};`);
  const five = ['// un', '// deux', '// trois', '// quatre', '// cinq'];

  it('finds the line at a scroll top from the layout, the lines of the review counted', () => {
    const top = (n: number) => (n - 1) * LINE + (n > 10 ? 28 : 0);
    expect(lineAt(0, 60, top)).toBe(1);
    expect(lineAt(LINE * 5 + 3, 60, top)).toBe(6);
    // The line of the review above line 11 (28 px): its top at 218 px.
    expect(lineAt(9 * LINE + 20, 60, top)).toBe(10);
    expect(lineAt(10 * LINE + 28, 60, top)).toBe(11);
    expect(lineAt(10_000, 60, top)).toBe(60);
    expect(lineAt(5, 0, top)).toBe(1);
  });

  it('holds the place read while the lines of the review are still laid after the write, on a slow machine', () => {
    const f = fakeEditor(file());
    keepPlace(f.ed);
    f.wheel(27 * LINE + 5);
    expect(f.top()).toBe('export const ligne29 = 29;');
    // Five lines written above while the user reads: the same text at the top.
    f.write(2, five);
    expect(f.top()).toBe('export const ligne29 = 29;');
    // The review's line of the new block laid late (1.4 s), then the diff's sides aligned again (2 s): neither the
    // user's, the text read stays.
    vi.advanceTimersByTime(1400);
    f.zone(2, 28);
    expect(f.top()).toBe('export const ligne29 = 29;');
    vi.advanceTimersByTime(600);
    f.sync(-28);
    expect(f.top()).toBe('export const ligne29 = 29;');
    // Settled: the place read is that text, and a scroll of the user moves it again.
    vi.advanceTimersByTime(2000);
    expect(placeOf(f.ed)).toMatchObject({ line: 33, text: 'export const ligne28 = 28;', offset: 5 });
    f.wheel(f.ed.getTopForLineNumber(40));
    expect(f.top()).toBe('export const ligne35 = 35;');
    expect(placeOf(f.ed)).toMatchObject({ line: 40, text: 'export const ligne35 = 35;', offset: 0 });
  });

  it('reads no place in a layout half laid: the lines of the review laid again just before the write', () => {
    const f = fakeEditor(file());
    keepPlace(f.ed);
    f.wheel(27 * LINE + 14);
    expect(f.top()).toBe('export const ligne29 = 29;');
    // The user reads, the wheel still.
    vi.advanceTimersByTime(3000);
    // The write reaches the core first: the lines of the review laid again above, the diff scrolls its sides together
    // while they are half laid (58 px, then 28), the text on screen in the end where it was.
    f.zone(5, 58);
    f.sync(28);
    f.resize(0, 28);
    expect(f.top()).toBe('export const ligne29 = 29;');
    // Then it reaches the editor: five lines above, the same text at the top.
    vi.advanceTimersByTime(100);
    f.write(2, five);
    vi.advanceTimersByTime(3000);
    expect(f.top()).toBe('export const ligne29 = 29;');
    expect(placeOf(f.ed)).toMatchObject({ line: 33, text: 'export const ligne28 = 28;', offset: 14 });
  });

  it('holds the place when a line of the review is laid above it; a scroll the app wants lets it go', () => {
    const f = fakeEditor(file());
    keepPlace(f.ed);
    f.wheel(20 * LINE);
    vi.advanceTimersByTime(3000);
    expect(f.top()).toBe('export const ligne21 = 21;');
    f.zone(5, 28);
    expect(f.top()).toBe('export const ligne21 = 21;');
    // The diff's sides scrolled together again: not the user, laid back.
    f.sync(28);
    expect(f.top()).toBe('export const ligne21 = 21;');
    vi.advanceTimersByTime(2000);
    expect(placeOf(f.ed)).toMatchObject({ line: 21, offset: 0 });
    // A line laid below: nothing moves.
    const at = f.ed.getScrollTop();
    f.zone(50, 28);
    expect(f.ed.getScrollTop()).toBe(at);

    // A place the follow scrolled to is held too; the follow showing the next block lets it go, even while it is held.
    const g = fakeEditor(file());
    keepPlace(g.ed);
    g.sync(20 * LINE);
    g.zone(5, 28);
    expect(g.top()).toBe('export const ligne21 = 21;');
    letGo(g.ed);
    g.sync(g.ed.getTopForLineNumber(40) - g.ed.getScrollTop());
    expect(g.top()).toBe('export const ligne40 = 40;');
    g.zone(8, 28);
    expect(g.top()).toBe('export const ligne40 = 40;');
    vi.advanceTimersByTime(3000);
    expect(placeOf(g.ed)).toMatchObject({ line: 40, offset: 0 });
  });

  it('lets the user scroll while the place is held', () => {
    const f = fakeEditor(file());
    keepPlace(f.ed);
    f.wheel(20 * LINE);
    f.write(2, five);
    f.wheel(f.ed.getTopForLineNumber(45));
    vi.advanceTimersByTime(100);
    f.zone(1, 28);
    expect(f.top()).toBe('export const ligne40 = 40;');
    vi.advanceTimersByTime(3000);
    expect(placeOf(f.ed)).toMatchObject({ line: 45, text: 'export const ligne40 = 40;', offset: 0 });
  });
});
