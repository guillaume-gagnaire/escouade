import { describe, expect, it } from 'vitest';
import type { ReviewFile, TurnView } from '$shared/lib/types';
import { bodyOf, dirOf, leftToReview, toneOf } from './turn';

const file = (over: Partial<ReviewFile> = {}): ReviewFile => ({
  path: 'src/a.ts',
  root: '/w',
  created: false,
  deleted: false,
  add: 1,
  del: 1,
  state: 'toReview',
  hash: 'h',
  origin: 'kept',
  mark: null,
  size: 10,
  blocks: [
    { id: 'b1', state: 'toReview', oldStart: 3, oldLines: 1, newStart: 3, newLines: 1, lines: ['-deux', '+DEUX'] },
    { id: 'b2', state: 'refused', oldStart: 7, oldLines: 1, newStart: 7, newLines: 1, lines: ['-sept'] },
  ],
  ...over,
});

describe('the review of the turn on the phone (LR-6)', () => {
  it('shows a file’s blocks as the lines of a patch, the refused ones left out', () => {
    const b = bodyOf(file());
    expect(b.kind).toBe('diff');
    expect(b.kind === 'diff' && b.lines).toEqual([
      { kind: 'del', text: 'deux', oldNo: 3, newNo: null },
      { kind: 'add', text: 'DEUX', oldNo: null, newNo: 3 },
    ]);
  });

  it('says why a file too large, binary or generated has no diff', () => {
    expect(bodyOf(file({ mark: 'tooLarge', blocks: [] })).kind).toBe('tooLarge');
    expect(bodyOf(file({ mark: 'binary', blocks: [] })).kind).toBe('binary');
    expect(bodyOf(file({ mark: 'generated', blocks: [] })).kind).toBe('none');
  });

  it('counts the files still to review', () => {
    const v: TurnView = {
      agent: 'a',
      open: false,
      files: [file(), file({ state: 'generated' }), file({ state: 'reviewed' })],
      reviewed: 2,
      total: 3,
    };
    expect(leftToReview(v)).toBe(1);
  });
});

describe('a file’s row of the turn (ESC-842)', () => {
  it('colours its state as « Agents » does: amber for what is left, green once read, red when refused', () => {
    expect(toneOf('toReview')).toBe('wait');
    expect(toneOf('reviewed')).toBe('run');
    expect(toneOf('generated')).toBe('run');
    expect(toneOf('refused')).toBe('refused');
    expect(toneOf('partlyRefused')).toBe('refused');
    expect(toneOf('outside')).toBe('idle');
  });

  it('puts its folder under its name, nothing at the root', () => {
    expect(dirOf('src/lib/turn.ts')).toBe('src/lib/');
    expect(dirOf('README.md')).toBe('');
  });
});
