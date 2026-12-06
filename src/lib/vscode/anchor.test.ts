import { describe, expect, it } from 'vitest';
import { moved, nearest, placeAfter, type LineChange } from './anchor';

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
