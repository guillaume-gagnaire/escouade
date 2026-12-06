import { describe, expect, it } from 'vitest';
import { type FollowTab, lastOfTurn, lastWrite, resumeKey, startCame, tabsToClose, takesOver } from './follow';
import type { ReviewBlock, ReviewFile, TurnView } from './types';

const block = (id: string, newStart: number, newLines = 1, state: ReviewBlock['state'] = 'toReview'): ReviewBlock => ({
  id,
  state,
  oldStart: newStart,
  oldLines: 1,
  newStart,
  newLines,
  lines: [],
});

const file = (path: string, hash: string, blocks: ReviewBlock[], more: Partial<ReviewFile> = {}): ReviewFile => ({
  path,
  root: '/wt',
  created: false,
  deleted: false,
  add: 1,
  del: 1,
  state: 'toReview',
  hash,
  origin: 'kept',
  mark: null,
  size: null,
  blocks,
  ...more,
});

const turn = (...files: ReviewFile[]): TurnView => ({ agent: 'a1', open: true, files, reviewed: 0, total: files.length });

describe('takesOver: the gestures that take the hand (LR4)', () => {
  it('scrolling, a press and a key typed in the workbench, a file opened', () => {
    expect(takesOver({ type: 'wheel' })).toBe(true);
    expect(takesOver({ type: 'pointerdown' })).toBe(true);
    expect(takesOver({ type: 'open' })).toBe(true);
    for (const key of ['a', 'ArrowDown', 'PageDown', 'Tab', 'Escape', 'F1']) expect(takesOver({ type: 'keydown', key }), key).toBe(true);
    // Ctrl+Tab (another tab), Ctrl+P (a file), Ctrl+F (the search), Ctrl+Shift+P (the palette).
    expect(takesOver({ type: 'keydown', key: 'Tab', ctrlKey: true }, false)).toBe(true);
    expect(takesOver({ type: 'keydown', key: 'p', ctrlKey: true }, false)).toBe(true);
    expect(takesOver({ type: 'keydown', key: 'f', ctrlKey: true }, false)).toBe(true);
    expect(takesOver({ type: 'keydown', key: 'P', ctrlKey: true, shiftKey: true }, false)).toBe(true);
  });

  it('not a modifier held alone, nor « Reprendre » itself', () => {
    for (const key of ['Control', 'Shift', 'Alt', 'AltGraph', 'Meta']) expect(takesOver({ type: 'keydown', key }), key).toBe(false);
    expect(takesOver({ type: 'keydown', key: 'r', code: 'KeyR', ctrlKey: true, altKey: true }, false)).toBe(false);
    expect(takesOver({ type: 'keydown', key: '®', code: 'KeyR', metaKey: true, altKey: true }, true)).toBe(false);
  });
});

describe('resumeKey: Ctrl+Alt+R (⌘⌥R)', () => {
  it('by the place of the key, without Shift', () => {
    expect(resumeKey({ key: 'r', code: 'KeyR', ctrlKey: true, altKey: true }, false)).toBe(true);
    expect(resumeKey({ key: '¶', code: 'KeyR', ctrlKey: true, altKey: true }, false)).toBe(true);
    expect(resumeKey({ key: 'r', code: 'KeyR', ctrlKey: true, altKey: true, shiftKey: true }, false)).toBe(false);
    expect(resumeKey({ key: 'r', code: 'KeyR', ctrlKey: true }, false)).toBe(false);
    expect(resumeKey({ key: 'r', code: 'KeyR', ctrlKey: true, altKey: true }, true)).toBe(false);
    expect(resumeKey({ key: 'r', code: 'KeyR', metaKey: true, altKey: true }, true)).toBe(true);
  });
});

describe('lastWrite: what a write shows (LR2)', () => {
  it('a file new to the turn, at its first block', () => {
    const next = turn(file('src/a.ts', 'h1', [block('x', 3, 2), block('y', 9)]));
    expect(lastWrite(null, next)).toEqual({ path: 'src/a.ts', line: 3, lines: 2, created: false });
  });

  it('a file written again: at the first block its last call wrote, not the first of the file', () => {
    const prev = turn(file('src/a.ts', 'h1', [block('x', 3)]));
    const next = turn(file('src/a.ts', 'h2', [block('x', 3), block('z', 20, 4)]));
    expect(lastWrite(prev, next)).toEqual({ path: 'src/a.ts', line: 20, lines: 4, created: false });
  });

  it('of several files, the one whose content changed; the last one when several did', () => {
    const prev = turn(file('a.ts', 'h1', [block('x', 1)]), file('b.ts', 'h2', [block('y', 1)]));
    const next = turn(
      file('a.ts', 'h1', [block('x', 1)]),
      file('b.ts', 'h3', [block('y', 1), block('w', 7)]),
      file('c.ts', 'h4', [block('v', 2)], { created: true }),
    );
    expect(lastWrite(prev, next)).toEqual({ path: 'c.ts', line: 2, lines: 1, created: true });
    expect(lastWrite(prev, turn(next.files[0], next.files[1]))?.path).toBe('b.ts');
  });

  it('nothing when no content changed (a block kept), nor for a file it never opens by itself', () => {
    const prev = turn(file('a.ts', 'h1', [block('x', 1)]));
    expect(lastWrite(prev, turn(file('a.ts', 'h1', [block('x', 1, 1, 'kept')])))).toBeNull();
    expect(lastWrite(null, turn(file('package-lock.json', 'h', [], { mark: 'generated' })))).toBeNull();
    expect(lastWrite(null, turn(file('big.json', 'h', [], { mark: 'tooLarge' })))).toBeNull();
    expect(lastWrite(null, turn(file('gone.ts', 'h', [], { deleted: true })))).toBeNull();
    expect(lastWrite(null, turn(file('a.ts', 'h', [], { state: 'outside' })))).toBeNull();
  });

  it('a refused block is passed over; a file of deletions only lights nothing', () => {
    const next = turn(file('a.ts', 'h1', [block('r', 2, 1, 'refused'), block('x', 5, 0)]));
    expect(lastWrite(null, next)).toEqual({ path: 'a.ts', line: 5, lines: 0, created: false });
  });

  it('startCame: the start read after the write (the base of the branch), the file shown again at its block', () => {
    // Until its start came, the file seemed new: one block of it all; then the same content, its real block.
    const seemedNew = turn(file('src/p.ts', 'h1', [block('all', 1, 61)], { created: true }));
    const came = turn(file('src/p.ts', 'h1', [block('b40', 40, 2)]));
    expect(lastWrite(seemedNew, came)).toBeNull();
    expect(startCame(seemedNew, came, 'src/p.ts')).toEqual({ path: 'src/p.ts', line: 40, lines: 2, created: false });
    // Not for another file, nor once written again (a write, told by lastWrite), nor for a file really new.
    expect(startCame(seemedNew, came, 'src/q.ts')).toBeNull();
    expect(startCame(seemedNew, turn(file('src/p.ts', 'h2', [block('b40', 40, 2)])), 'src/p.ts')).toBeNull();
    expect(startCame(seemedNew, seemedNew, 'src/p.ts')).toBeNull();
    expect(startCame(null, came, 'src/p.ts')).toBeNull();
  });

  it('lastOfTurn: the last file the turn touched, at its first block', () => {
    const v = turn(
      file('a.ts', 'h1', [block('x', 4)]),
      file('b.ts', 'h2', [block('y', 8), block('z', 12)]),
      file('l.json', 'h', [], { mark: 'generated' }),
    );
    expect(lastOfTurn(v)).toEqual({ path: 'b.ts', line: 8, lines: 1, created: false });
    expect(lastOfTurn(turn())).toBeNull();
  });
});

describe('tabsToClose: eight tabs of the follow at most (LR3)', () => {
  const tab = (key: string, order: number, more: Partial<FollowTab> = {}): FollowTab => ({
    key,
    order,
    pinned: false,
    dirty: false,
    reviewed: false,
    seen: true,
    active: false,
    ...more,
  });

  it('none up to eight', () => {
    expect(tabsToClose([...Array(8)].map((_, i) => tab(`t${i}`, i)))).toEqual([]);
  });

  it('past eight, the oldest goes', () => {
    expect(tabsToClose([...Array(9)].map((_, i) => tab(`t${i}`, i)))).toEqual(['t0']);
    expect(tabsToClose([...Array(10)].map((_, i) => tab(`t${i}`, i)))).toEqual(['t0', 't1']);
  });

  it('the oldest reviewed first, then the oldest seen, then the oldest not yet seen', () => {
    const tabs = [
      tab('unseen', 0, { seen: false }),
      tab('seen', 1),
      tab('reviewed', 5, { reviewed: true }),
      ...[...Array(7)].map((_, i) => tab(`t${i}`, 10 + i)),
    ];
    expect(tabsToClose(tabs)).toEqual(['reviewed', 'seen']);
    expect(tabsToClose(tabs, 7)).toEqual(['reviewed', 'seen', 't0']);
    const unseen = [...Array(9)].map((_, i) => tab(`u${i}`, i, { seen: false }));
    expect(tabsToClose(unseen)).toEqual(['u0']);
  });

  it('never one pinned, modified or on screen: the next one goes in its place', () => {
    const tabs = [
      tab('pinned', 0, { pinned: true, reviewed: true }),
      tab('dirty', 1, { dirty: true, reviewed: true }),
      tab('active', 2, { active: true }),
      ...[...Array(6)].map((_, i) => tab(`t${i}`, 3 + i)),
    ];
    expect(tabsToClose(tabs)).toEqual(['t0']);
    // All of them kept: none closes, the follow keeps more than eight.
    expect(tabsToClose([...Array(9)].map((_, i) => tab(`p${i}`, i, { pinned: true })))).toEqual([]);
  });
});
