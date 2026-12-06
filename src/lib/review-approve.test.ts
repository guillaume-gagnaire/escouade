import { beforeEach, describe, expect, it, vi } from 'vitest';
import { fakeBackend, resetApp } from '../test/ipc';
import { reviewFirst } from './review-approve';
import { reviewing } from './reviewing.svelte';
import { app } from './state.svelte';
import type { ReviewFile, TurnView } from './types';

const file = (path: string, state: ReviewFile['state']): ReviewFile => ({
  path,
  root: '/w',
  created: false,
  deleted: false,
  size: null,
  add: 1,
  del: 0,
  state,
  hash: 'h',
  origin: 'kept',
  mark: null,
  blocks: [],
});
const turn = (files: ReviewFile[]): TurnView => ({ agent: 'a1', open: false, files, reviewed: 0, total: files.length });
const board = (on: boolean) => ({ board: { reviewBeforeApprove: on } }) as never;
const ticket = { key: 'FAC-91', agentId: 'a1' };

describe('« Relire avant de valider » (LR-5)', () => {
  beforeEach(() => {
    resetApp();
    delete reviewing.views.a1;
  });

  it('validates at once when it is off, whatever is not reviewed', async () => {
    reviewing.views.a1 = turn([file('a', 'toReview'), file('b', 'toReview')]);
    const go = vi.fn();
    expect(await reviewFirst(ticket, board(false), go)).toBe(true);
    expect(go).toHaveBeenCalledOnce();
    expect(app.modal).toBeNull();
  });

  it('asks « 2 fichiers ne sont pas relus. Valider quand même ? » when on, and validates on the confirmation', async () => {
    fakeBackend({ review_turn: () => turn([file('a', 'toReview'), file('b', 'outside'), file('c', 'reviewed')]) });
    const go = vi.fn();
    const went = reviewFirst(ticket, board(true), go);
    await vi.waitFor(() => expect(app.modal?.kind).toBe('confirm'));
    const m = app.modal as Extract<typeof app.modal, { kind: 'confirm' }>;
    expect(m.title).toBe('Valider FAC-91 sans tout relire ?');
    expect(m.body).toBe('2 fichiers ne sont pas relus. Valider quand même ?');
    expect(m.confirm).toBe('Valider quand même');
    expect(go).not.toHaveBeenCalled();
    await m.onConfirm(false);
    expect(await went).toBe(true);
    expect(go).toHaveBeenCalledOnce();
  });

  it('never blocks: cancelled, nothing is validated, and it can be validated again', async () => {
    reviewing.views.a1 = turn([file('a', 'toReview')]);
    const go = vi.fn();
    const went = reviewFirst(ticket, board(true), go);
    const m = app.modal as Extract<typeof app.modal, { kind: 'confirm' }>;
    m.onCancel?.();
    expect(await went).toBe(false);
    expect(go).not.toHaveBeenCalled();
  });

  it('does not ask when all is reviewed, nor for a ticket without an agent', async () => {
    reviewing.views.a1 = turn([file('a', 'reviewed')]);
    const go = vi.fn();
    expect(await reviewFirst(ticket, board(true), go)).toBe(true);
    expect(await reviewFirst({ key: 'X-1', agentId: null }, board(true), go)).toBe(true);
    expect(go).toHaveBeenCalledTimes(2);
    expect(app.modal).toBeNull();
  });
});
