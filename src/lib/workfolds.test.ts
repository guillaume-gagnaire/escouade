import { beforeEach, describe, expect, it, vi } from 'vitest';

describe('workFolds', () => {
  beforeEach(() => {
    localStorage.clear();
    vi.resetModules();
  });

  it('follows the work until the user touches a block: open under way, folded once done', async () => {
    const { workFolds } = await import('./workfolds.svelte');
    expect(workFolds.isOpen('a1', 'w1', true)).toBe(true);
    expect(workFolds.isOpen('a1', 'w1', false)).toBe(false);
    // Folded by hand while it worked: it stays folded.
    workFolds.set('a1', 'w1', false);
    expect(workFolds.isOpen('a1', 'w1', true)).toBe(false);
    // Opened once done: it stays open; another conversation is its own.
    workFolds.set('a1', 'w2', true);
    expect(workFolds.isOpen('a1', 'w2', false)).toBe(true);
    expect(workFolds.isOpen('a2', 'w2', false)).toBe(false);
  });

  it('keeps each conversation’s blocks after a restart', async () => {
    (await import('./workfolds.svelte')).workFolds.set('a1', 'w1', true);
    vi.resetModules();
    const { workFolds } = await import('./workfolds.svelte');
    expect(workFolds.isOpen('a1', 'w1', false)).toBe(true);
  });

  it('folds or unfolds the blocks of a conversation at once; one that comes later follows its work', async () => {
    const { workFolds } = await import('./workfolds.svelte');
    workFolds.set('a1', 'w1', false);
    workFolds.setAll('a1', ['w1', 'w2'], true);
    expect(workFolds.isOpen('a1', 'w1', false)).toBe(true);
    expect(workFolds.isOpen('a1', 'w2', false)).toBe(true);
    workFolds.setAll('a1', ['w1', 'w2'], false);
    expect(workFolds.isOpen('a1', 'w2', true)).toBe(false);
    // A block of the turn that came after: open while it works.
    expect(workFolds.isOpen('a1', 'w3', true)).toBe(true);
  });

  it('reads a storage it cannot parse as empty', async () => {
    localStorage.setItem('escouade.conv.workFolds', '{oops');
    const { workFolds } = await import('./workfolds.svelte');
    expect(workFolds.isOpen('a1', 'w1', false)).toBe(false);
  });
});
