// LR-4 (ESC-56): « Garder », « Refuser et le lui dire », « Annuler » and Ctrl+Z, without monaco.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { agent, CLAUDE_ENGINE, fakeBackend, project, SETTINGS } from '../test/ipc';
import { heldOf } from './outbox.svelte';
import { partOf, reviewing } from './reviewing.svelte';
import { app } from './state.svelte';
import type { InitialState, ReviewBlock, ReviewFile, TurnView, UiEvent } from './types';

const block: ReviewBlock = {
  id: 'b40',
  state: 'toReview',
  oldStart: 40,
  oldLines: 1,
  newStart: 40,
  newLines: 2,
  lines: ['-export const ligne40 = 40;', '+export const ligne40 = 4000;', '+export const mandatLigne40 = true;'],
};
const file: ReviewFile = {
  path: 'src/sepa/pain008.ts',
  root: '/repo',
  created: false,
  deleted: false,
  add: 2,
  del: 1,
  state: 'toReview',
  hash: 'h1',
  origin: 'kept',
  mark: null,
  size: null,
  blocks: [block],
};
const view = (over: Partial<ReviewFile> = {}): TurnView => ({
  agent: 'c1',
  open: true,
  files: [{ ...file, ...over }],
  reviewed: 0,
  total: 1,
});

describe('reviewing', () => {
  let backend: ReturnType<typeof fakeBackend>;
  let changed: boolean;
  let n: number;

  beforeEach(async () => {
    localStorage.clear();
    vi.useFakeTimers();
    changed = false;
    n = 0;
    let channel: { onmessage: (e: UiEvent) => void } | null = null;
    const initial: InitialState = {
      projects: [project()],
      agents: [agent({ id: 'c1', status: 'running' })],
      ui: { activeProject: 'p1', view: 'project', selectedAgent: {} },
      settings: { ...SETTINGS, midTurnDelaySecs: 5 },
      usage: { todayCost: 0, accounts: [], current: { claude: 'principal' } },
      git: {},
      shells: [],
      terminals: [],
      tickets: [],
      claudeFound: true,
      version: '0.1.0',
      models: [],
      engines: [CLAUDE_ENGINE],
    };
    backend = fakeBackend({
      subscribe: (args: any) => {
        channel = args.channel;
        return initial;
      },
      get_conversation: () => [],
      review_turn: () => view(),
      review_keep: () => view({ blocks: [{ ...block, state: 'kept' }], state: 'reviewed' }),
      review_refuse: (args: any) => {
        if (changed) throw new Error('Le bloc a changé depuis : relis-le.');
        n++;
        return { undo: `u${n}`, until: Date.now() + 10_000, turn: view({ blocks: [{ ...block, state: 'refused' }] }) };
      },
      review_undo: () => view(),
      review_note: (args: any) => `note ${args.parts.map((p: any) => `${p.kind} ${p.from}-${p.to}`).join(', ')}`,
      review_send: () => {},
    });
    await app.init();
    void channel;
  });
  afterEach(() => {
    window.dispatchEvent(new Event('pagehide'));
    vi.useRealTimers();
  });

  it('makes the note’s part of a block: the lines it wrote, what it took out and wrote, the reason', () => {
    expect(partOf(file, block, 'non')).toEqual({
      kind: 'block',
      from: 40,
      to: 41,
      old: 'export const ligne40 = 40;',
      new: 'export const ligne40 = 4000;\nexport const mandatLigne40 = true;',
      reason: 'non',
      created: false,
    });
    expect(partOf({ ...file, created: true }, 'file', '')).toMatchObject({ kind: 'file', created: true });
  });

  it('keeps a block: reviewed, its view kept', async () => {
    await reviewing.keep('c1', file.path, 'b40');
    expect(backend.called('review_keep')[0].args).toEqual({ agent: 'c1', file: file.path, block: 'b40' });
    expect(reviewing.fileOf('c1', file.path)?.blocks[0].state).toBe('kept');
  });

  it('refuses against the hash shown, holds the note, offers « Annuler » for 10 s', async () => {
    expect(await reviewing.refuse('c1', file, block, ' Garde la ligne 40 ')).toBe(true);
    expect(backend.called('review_refuse')[0].args).toEqual({ agent: 'c1', file: file.path, block: 'b40', expectedHash: 'h1' });
    expect(heldOf('c1').map((h) => h.body)).toEqual(['note block 40-41']);
    expect(heldOf('c1')[0].review?.refusals[0].part.reason).toBe('Garde la ligne 40');
    const t = app.toasts.at(-1)!;
    expect(t.text).toBe('Bloc de pain008.ts défait, la note part à l’agent.');
    expect(t.action?.label).toBe('Annuler');
    expect(reviewing.undoOf('c1', file.path, 'b40')).toBe('u1');
    // « Annuler » before the note went: the block back, the note gone, nothing sent.
    t.action!.onClick();
    await vi.advanceTimersByTimeAsync(0);
    expect(backend.called('review_undo')[0].args).toEqual({ agent: 'c1', undo: 'u1' });
    expect(heldOf('c1')).toEqual([]);
    await vi.advanceTimersByTimeAsync(10_000);
    expect(backend.called('review_send')).toEqual([]);
  });

  it('says the block changed since when the core refuses the hash, and holds nothing', async () => {
    changed = true;
    expect(await reviewing.refuse('c1', file, block, 'non')).toBe(false);
    expect(app.toasts.at(-1)?.text).toContain('Le bloc a changé depuis : relis-le.');
    expect(heldOf('c1')).toEqual([]);
  });

  it('once the note went, « Annuler » tells the agent the block is back', async () => {
    await reviewing.refuse('c1', file, block, 'non');
    await vi.advanceTimersByTimeAsync(5_000);
    expect(backend.called('review_send')).toHaveLength(1);
    expect(reviewing.undoLast('c1')).toBe(false);
    await reviewing.undo('c1', 'u1');
    expect(heldOf('c1').map((h) => h.body)).toEqual(['note putBack 40-41']);
    await vi.advanceTimersByTimeAsync(5_000);
    expect(backend.called('review_send').at(-1)?.args.review).toMatchObject({ kind: 'putBack' });
  });

  it('Ctrl+Z puts back the last refusal whose note is held', async () => {
    await reviewing.refuse('c1', file, block, 'un');
    await reviewing.refuse('c1', file, block, 'deux');
    expect(heldOf('c1').map((h) => h.body)).toEqual(['note block 40-41, block 40-41']);
    expect(reviewing.undoLast('c1')).toBe(true);
    await vi.advanceTimersByTimeAsync(0);
    expect(backend.called('review_undo').map((c) => c.args.undo)).toEqual(['u2']);
    expect(heldOf('c1')[0].review?.refusals.map((r) => r.part.reason)).toEqual(['un']);
  });
});
