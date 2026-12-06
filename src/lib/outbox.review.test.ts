// The notes of the live review in the outbox (LR-4, ESC-56): held the delay even at rest, the refusals of a file in one
// note, modified in place, cancelled with their blocks put back, sent as the review's.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { agent, BARE_ENGINE, CLAUDE_ENGINE, CURSOR_ENGINE, fakeBackend, project, SETTINGS } from '../test/ipc';
import { forgetDraft, getDraft } from './drafts';
import {
  beginEdit,
  cancelHeld,
  editHeld,
  endEdit,
  heldOf,
  holdReview,
  metaOf,
  reviewModeOf,
  sendNow,
  withdrawRefusal,
  type HeldRefusal,
} from './outbox.svelte';
import { app } from './state.svelte';
import type { Agent, InitialState, NotePart, UiEvent } from './types';

const part = (from: number, reason = '', kind: NotePart['kind'] = 'block'): NotePart => ({
  kind,
  from,
  to: from,
  old: `old ${from}`,
  new: `new ${from}`,
  reason,
  created: false,
});
const refusal = (n: number, reason = ''): HeldRefusal => ({ part: part(n, reason), undo: `u${n}`, until: Date.now() + 10_000 });

describe('the notes of the review in the outbox', () => {
  let emit: (e: UiEvent) => void;
  let backend: ReturnType<typeof fakeBackend>;
  let undone: string[];
  /** What `review_undo` refuses. */
  let late: Set<string>;

  async function start(agents: Agent[], delay = 5) {
    let channel: { onmessage: (e: UiEvent) => void } | null = null;
    const initial: InitialState = {
      projects: [project()],
      agents,
      ui: { activeProject: 'p1', view: 'project', selectedAgent: {} },
      settings: { ...SETTINGS, midTurnDelaySecs: delay },
      usage: { todayCost: 0, accounts: [], current: { claude: 'principal' } },
      git: {},
      shells: [],
      terminals: [],
      tickets: [],
      claudeFound: true,
      version: '0.1.0',
      models: [],
      engines: [
        CLAUDE_ENGINE,
        CURSOR_ENGINE,
        { ...BARE_ENGINE, id: 'codex', caps: { ...BARE_ENGINE.caps, midTurn: 'immediate' } },
        { ...BARE_ENGINE, id: 'opencode', caps: { ...BARE_ENGINE.caps, midTurn: 'refused' } },
      ],
    };
    backend = fakeBackend({
      subscribe: (args: any) => {
        channel = args.channel;
        return initial;
      },
      get_conversation: () => [],
      send_message: () => {},
      review_send: () => {},
      // The core's text: the file and the lines of each part, its reasons.
      review_note: (args: any) =>
        `note ${args.file}: ${args.parts.map((p: NotePart) => `${p.kind} ${p.from}${p.reason ? ` (${p.reason})` : ''}`).join(', ')}`,
      review_undo: (args: any) => {
        if (late.has(args.undo)) throw new Error('Plus rien à annuler : le délai de 10 s est passé.');
        undone.push(args.undo);
        return { agent: args.agent, open: true, files: [], reviewed: 0, total: 0 };
      },
    });
    await app.init();
    emit = (e) => channel!.onmessage(e);
  }
  const notes = () => backend.called('review_send').map((c) => c.args);
  const update = (id: string, over: Partial<Agent>) => emit({ type: 'agent', agent: { ...app.agents[id], ...over } });

  beforeEach(() => {
    localStorage.clear();
    undone = [];
    late = new Set();
    for (const id of ['c1', 'x1', 'k1', 'o1']) forgetDraft(id);
    vi.useFakeTimers();
  });
  afterEach(() => {
    window.dispatchEvent(new Event('pagehide'));
    vi.useRealTimers();
  });

  it('holds a note the delay even at rest, and sends it as the review’s with what its line says', async () => {
    await start([agent({ id: 'c1' })]);
    expect(reviewModeOf(app.agents.c1)).toBe('delay');
    await holdReview(app.agents.c1, 'src/a.ts', refusal(22, 'garde isoDate'));
    expect(heldOf('c1')).toHaveLength(1);
    expect(heldOf('c1')[0].body).toBe('note src/a.ts: block 22 (garde isoDate)');
    await vi.advanceTimersByTimeAsync(4_999);
    expect(notes()).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);
    expect(notes()).toEqual([
      {
        agent: 'c1',
        text: 'note src/a.ts: block 22 (garde isoDate)',
        review: { file: 'src/a.ts', kind: 'blocks', count: 1, reasons: ['garde isoDate'], created: false },
      },
    ]);
    // Never as a typed message.
    expect(backend.called('send_message')).toEqual([]);
  });

  it('gathers the refusals of a file in one note while it is held, another file in its own', async () => {
    await start([agent({ id: 'c1', status: 'running' })]);
    await holdReview(app.agents.c1, 'src/a.ts', refusal(5));
    await holdReview(app.agents.c1, 'src/b.ts', refusal(9));
    await holdReview(app.agents.c1, 'src/a.ts', refusal(40, 'non'));
    expect(heldOf('c1').map((h) => h.body)).toEqual(['note src/a.ts: block 5, block 40 (non)', 'note src/b.ts: block 9']);
    await vi.advanceTimersByTimeAsync(5_000);
    expect(notes().map((n) => n.review.count)).toEqual([2, 1]);
    // Once it went, a new refusal of the file is a note of its own.
    await holdReview(app.agents.c1, 'src/a.ts', refusal(50));
    expect(heldOf('c1').map((h) => h.body)).toEqual(['note src/a.ts: block 50']);
  });

  it('goes at once without a delay; at the end of the turn for a harness that reads a message only then', async () => {
    await start(
      [
        agent({ id: 'c1' }),
        agent({ id: 'k1', engine: 'cursor', status: 'running' }),
        agent({ id: 'o1', engine: 'opencode', status: 'running' }),
      ],
      0,
    );
    expect(reviewModeOf(app.agents.c1)).toBeNull();
    await holdReview(app.agents.c1, 'a.ts', refusal(1));
    await vi.advanceTimersByTimeAsync(0);
    expect(notes().map((n) => n.agent)).toEqual(['c1']);
    expect(reviewModeOf(app.agents.k1)).toBe('turnEnd');
    expect(reviewModeOf(app.agents.o1)).toBe('turnEnd');
    await holdReview(app.agents.k1, 'a.ts', refusal(2));
    await vi.advanceTimersByTimeAsync(60_000);
    expect(notes().map((n) => n.agent)).toEqual(['c1']);
    update('k1', { status: 'done' });
    await vi.advanceTimersByTimeAsync(0);
    expect(notes().map((n) => n.agent)).toEqual(['c1', 'k1']);
  });

  it('is held for an immediate harness too, for « Annuler » to take it back', async () => {
    await start([agent({ id: 'x1', engine: 'codex', status: 'running' })]);
    expect(reviewModeOf(app.agents.x1)).toBe('delay');
  });

  it('takes a refusal put back out of its note, and drops the note with its last one', async () => {
    await start([agent({ id: 'c1', status: 'running' })]);
    await holdReview(app.agents.c1, 'a.ts', refusal(5));
    await holdReview(app.agents.c1, 'a.ts', refusal(7));
    expect(await withdrawRefusal('c1', 'u5')).toBe(true);
    expect(heldOf('c1')[0].body).toBe('note a.ts: block 7');
    expect(await withdrawRefusal('c1', 'u7')).toBe(true);
    expect(heldOf('c1')).toEqual([]);
    expect(await withdrawRefusal('c1', 'u7')).toBe(false);
    await vi.advanceTimersByTimeAsync(10_000);
    expect(notes()).toEqual([]);
  });

  it('is modified in place, its delay waiting meanwhile, never given back to the draft', async () => {
    await start([agent({ id: 'c1', status: 'running' })]);
    await holdReview(app.agents.c1, 'a.ts', refusal(5));
    const id = heldOf('c1')[0].id;
    editHeld(id);
    expect(heldOf('c1')[0].editing).toBe(true);
    expect(getDraft('c1').text).toBe('');
    await vi.advanceTimersByTimeAsync(60_000);
    expect(notes()).toEqual([]);
    endEdit(id, 'Ma note à moi');
    expect(heldOf('c1')[0]).toMatchObject({ body: 'Ma note à moi', editing: false, review: { edited: true } });
    // Written again by the user: a new refusal of the file is a note of its own.
    await holdReview(app.agents.c1, 'a.ts', refusal(9));
    expect(heldOf('c1').map((h) => h.body)).toEqual(['Ma note à moi', 'note a.ts: block 9']);
    await vi.advanceTimersByTimeAsync(5_000);
    expect(notes().map((n) => n.text)).toEqual(['Ma note à moi', 'note a.ts: block 9']);
  });

  it('keeps the text when the modification is left', async () => {
    await start([agent({ id: 'c1', status: 'running' })]);
    await holdReview(app.agents.c1, 'a.ts', refusal(5));
    const id = heldOf('c1')[0].id;
    beginEdit(id);
    endEdit(id, null);
    expect(heldOf('c1')[0]).toMatchObject({ body: 'note a.ts: block 5', editing: false, review: { edited: false } });
    sendNow(id);
    await vi.advanceTimersByTimeAsync(0);
    expect(notes()).toHaveLength(1);
  });

  it('cancelled, puts its blocks back and says nothing; one the core can no longer put back keeps the note', async () => {
    await start([agent({ id: 'c1', status: 'running' })]);
    await holdReview(app.agents.c1, 'a.ts', refusal(5));
    await holdReview(app.agents.c1, 'a.ts', refusal(7));
    cancelHeld(heldOf('c1')[0].id);
    await vi.advanceTimersByTimeAsync(0);
    expect(undone).toEqual(['u7', 'u5']);
    expect(heldOf('c1')).toEqual([]);

    await holdReview(app.agents.c1, 'b.ts', refusal(1));
    late.add('u1');
    cancelHeld(heldOf('c1')[0].id);
    await vi.advanceTimersByTimeAsync(0);
    expect(heldOf('c1')).toHaveLength(1);
    expect(app.toasts.at(-1)?.text).toContain('La note reste');
    await vi.advanceTimersByTimeAsync(5_000);
    expect(notes()).toHaveLength(1);
  });

  it('says what its line tells: a file, a new file deleted, what was put back', () => {
    expect(metaOf('a.ts', [{ ...part(0), kind: 'file', created: true }])).toMatchObject({ kind: 'file', created: true });
    expect(metaOf('a.ts', [part(3, '', 'putBack')])).toMatchObject({ kind: 'putBack', count: 1, reasons: [] });
  });
});
