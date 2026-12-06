// LR-3 (ESC-55): the followed agent's request to edit in the follow: read when the conversation asks or answers it,
// opened by the workbench, its blocks left out, its answer (`answer_edit`, or the card's refusal), and let go once
// answered.

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fakeBackend, resetApp } from '../test/ipc';
import { follow } from './follow.svelte';
import type { EditProposal } from './types';

const PROPOSAL: EditProposal = {
  request: 'req-7',
  tool: 'Edit',
  partial: true,
  files: [
    {
      path: 'src/a.ts',
      inside: true,
      created: false,
      deleted: false,
      current: 'a\nb\nc\n',
      proposed: 'A\nb\nC\n',
      blocks: [
        { id: 'b1', oldStart: 1, oldLines: 1, newStart: 1, newLines: 1, lines: ['-a', '+A'] },
        { id: 'b2', oldStart: 3, oldLines: 1, newStart: 3, newLines: 1, lines: ['-c', '+C'] },
      ],
    },
  ],
};

const flush = () => new Promise((r) => setTimeout(r, 0));

describe('the request to edit of the followed agent', () => {
  let waiting: EditProposal | null;
  let backend: ReturnType<typeof fakeBackend>;
  const driver = {
    show: vi.fn(async () => {}),
    propose: vi.fn(async () => {}),
    unpropose: vi.fn(async () => {}),
    redraw: vi.fn(),
  };

  beforeEach(() => {
    resetApp();
    waiting = null;
    backend = fakeBackend({
      review_turn: () => ({ agent: 'a1', open: true, files: [], reviewed: 0, total: 0 }),
      review_proposal: () => waiting,
    });
    for (const f of Object.values(driver)) f.mockClear();
    follow.driver = driver;
    follow.follow(null);
  });
  afterEach(() => {
    follow.follow(null);
    follow.driver = null;
  });

  it('opens when the conversation asks it, and goes once it is answered', async () => {
    follow.follow('a1');
    await follow.readEdit('a1');
    expect(driver.propose).not.toHaveBeenCalled();
    waiting = PROPOSAL;
    follow.conv('a1', [{ op: 'append', item: { kind: 'permission', id: 'req-7' } as never }]);
    await follow.readEdit('a1');
    expect(follow.proposal?.request).toBe('req-7');
    expect(driver.propose).toHaveBeenCalledTimes(1);
    // Another agent's conversation changes nothing.
    follow.conv('a2', [{ op: 'patch', id: 'req-7', patch: { decision: 'allow' } }]);
    await flush();
    // Answered (on the card or here): let go, its tabs closed.
    waiting = null;
    follow.conv('a1', [{ op: 'patch', id: 'req-7', patch: { decision: 'deny' } }]);
    await follow.readEdit('a1');
    expect(follow.proposal).toBeNull();
    expect(driver.unpropose).toHaveBeenCalled();
  });

  it('accepts with the blocks left out, or refuses when all of them are', async () => {
    waiting = PROPOSAL;
    follow.follow('a1');
    await follow.readEdit('a1');
    expect(follow.counts).toEqual({ total: 2, out: 0 });
    // Nothing left out: allowed whole.
    await follow.accept();
    expect(backend.called('answer_edit').at(-1)?.args).toEqual({ agent: 'a1', requestId: 'req-7', dropped: {}, message: null });
    follow.setDropped('src/a.ts', 'b2', true);
    expect(follow.isDropped('src/a.ts', 'b2')).toBe(true);
    expect(follow.counts).toEqual({ total: 2, out: 1 });
    expect(driver.redraw).toHaveBeenCalled();
    follow.reason = 'pas encore';
    await follow.accept();
    expect(backend.called('answer_edit').at(-1)?.args).toEqual({
      agent: 'a1',
      requestId: 'req-7',
      dropped: { 'src/a.ts': ['b2'] },
      message: 'pas encore',
    });
    // Included again, then every block left out: « Accepter » is a refusal.
    follow.setDropped('src/a.ts', 'b2', false);
    expect(follow.counts.out).toBe(0);
    follow.setDropped('src/a.ts', 'b1', true);
    follow.setDropped('src/a.ts', 'b2', true);
    const before = backend.called('answer_edit').length;
    await follow.accept();
    expect(backend.called('answer_edit')).toHaveLength(before);
    expect(backend.called('answer_permission').at(-1)?.args).toEqual({
      id: 'a1',
      requestId: 'req-7',
      decision: 'deny',
      message: 'pas encore',
    });
  });
});
