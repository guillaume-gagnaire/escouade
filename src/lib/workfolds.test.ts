import { beforeEach, describe, expect, it, vi } from 'vitest';

describe('workFolds', () => {
  beforeEach(() => {
    localStorage.clear();
    vi.resetModules();
  });

  it('folds a block the user never touched, under way as done; one they touched stays as they left it (ESC-88)', async () => {
    const { workFolds } = await import('./workfolds.svelte');
    expect(workFolds.isOpen('a1', 'w1')).toBe(false);
    // Opened by hand while it worked: it stays open, done as well.
    workFolds.set('a1', 'w1', true);
    expect(workFolds.isOpen('a1', 'w1')).toBe(true);
    // Folded by hand after that: it stays folded.
    workFolds.set('a1', 'w1', false);
    expect(workFolds.isOpen('a1', 'w1')).toBe(false);
    // Another conversation is its own.
    workFolds.set('a1', 'w2', true);
    expect(workFolds.isOpen('a1', 'w2')).toBe(true);
    expect(workFolds.isOpen('a2', 'w2')).toBe(false);
  });

  it('opens an untouched block when asked (the first launch, its work under way, ESC-101); one touched stays as left', async () => {
    const { workFolds } = await import('./workfolds.svelte');
    expect(workFolds.isOpen('a1', 'w1', true)).toBe(true);
    workFolds.set('a1', 'w1', false);
    expect(workFolds.isOpen('a1', 'w1', true)).toBe(false);
  });

  it('keeps each conversation’s blocks after a restart', async () => {
    (await import('./workfolds.svelte')).workFolds.set('a1', 'w1', true);
    vi.resetModules();
    const { workFolds } = await import('./workfolds.svelte');
    expect(workFolds.isOpen('a1', 'w1')).toBe(true);
    expect(workFolds.isOpen('a1', 'w2')).toBe(false);
  });

  it('folds or unfolds the blocks of a conversation at once; one that comes later is folded', async () => {
    const { workFolds } = await import('./workfolds.svelte');
    workFolds.set('a1', 'w1', false);
    workFolds.setAll('a1', ['w1', 'w2'], true);
    expect(workFolds.isOpen('a1', 'w1')).toBe(true);
    expect(workFolds.isOpen('a1', 'w2')).toBe(true);
    workFolds.setAll('a1', ['w1', 'w2'], false);
    expect(workFolds.isOpen('a1', 'w2')).toBe(false);
    workFolds.setAll('a1', ['w1', 'w2'], true);
    // A block of the turn that came after: folded, even while it works.
    expect(workFolds.isOpen('a1', 'w3')).toBe(false);
  });

  it('reads a storage it cannot parse as empty', async () => {
    localStorage.setItem('escouade.conv.workFolds', '{oops');
    const { workFolds } = await import('./workfolds.svelte');
    expect(workFolds.isOpen('a1', 'w1')).toBe(false);
  });
});
