import { describe, expect, it } from 'vitest';
import type { ConvItem } from './types';
import { folds, groupWork, type WorkBlock } from './workgroups';

const cwd = 'C:/dev/app';
const user = (id: string, ts = 0): ConvItem => ({ kind: 'user', id, text: 'fais-le', images: 0, ts, queued: false });
const think = (id: string, text = 'je réfléchis'): ConvItem => ({ kind: 'thinking', id, text, streaming: false });
const text = (id: string, t = 'Voilà.'): ConvItem => ({ kind: 'text', id, text: t, streaming: false });
const tool = (id: string, name: string, extra: Partial<Extract<ConvItem, { kind: 'tool' }>> = {}): ConvItem => ({
  kind: 'tool',
  id,
  name,
  input: {},
  status: 'ok',
  ts: 1000,
  ...extra,
});
const edit = (id: string, file: string, add: number, del: number, name = 'Edit', ts = 1000): ConvItem =>
  tool(id, name, { ts, input: { file_path: file }, result: { isError: false, add, del, filePath: file } });
const turn = (id: string, ts: number, isError = false): ConvItem => ({
  kind: 'turn',
  id,
  ts,
  durationMs: 1000,
  cost: 0,
  tokens: 0,
  isError,
  interrupted: false,
  error: isError ? 'boom' : null,
});
const question = (id: string, ts: number): ConvItem => ({ kind: 'question', id, ts, questions: [], answered: true }) as unknown as ConvItem;
const permission = (id: string, ts: number): ConvItem => ({ kind: 'permission', id, ts, tool: 'Bash', input: {} }) as unknown as ConvItem;

const shows = (i: ConvItem) => (i.kind === 'text' || i.kind === 'thinking' ? !!i.text.trim() : true);
const group = (items: ConvItem[], working = false) => groupWork(items, { cwd, working, shows });
const blocks = (rows: ReturnType<typeof group>) => rows.filter((r): r is WorkBlock => r.kind === 'work');
const shape = (rows: ReturnType<typeof group>) =>
  rows.map((r) => (r.kind === 'work' ? `work(${r.items.map((i) => i.id).join(',')})` : r.item.id));

describe('groupWork', () => {
  it('keeps the note of a refusal of the review in the thread of the work, at its place, no step (LR-4)', () => {
    const note: ConvItem = {
      ...(user('n', 1500) as Extract<ConvItem, { kind: 'user' }>),
      origin: 'review',
      review: { file: 'src/a.ts', kind: 'blocks', count: 1, reasons: ['non'], created: false },
    };
    expect(folds(note)).toBe(true);
    const rows = group([
      user('u'),
      edit('e1', 'C:/dev/app/src/a.ts', 5, 2, 'Edit', 1000),
      note,
      edit('e2', 'C:/dev/app/src/b.ts', 1, 0, 'Edit', 2000),
      text('answer'),
      turn('t', 9000),
    ]);
    expect(shape(rows)).toEqual(['u', 'work(e1,n,e2)', 'answer', 't']);
    expect(blocks(rows)[0].steps).toBe(2);
    // A typed message still cuts the work.
    expect(folds(user('u2'))).toBe(false);
  });

  it('gathers the work of a turn above the answer it ends on', () => {
    const rows = group([
      user('u'),
      think('th'),
      tool('r', 'Read', { ts: 1000 }),
      text('mid', 'Je corrige.'),
      edit('e', 'C:/dev/app/src/a.ts', 5, 2, 'Edit', 2000),
      tool('b', 'Bash', { ts: 3000 }),
      text('answer'),
      turn('t', 9000),
    ]);
    expect(shape(rows)).toEqual(['u', 'work(th,r,mid,e,b)', 'answer', 't']);
    const [b] = blocks(rows);
    // Steps count the thoughts and calls, not the texts between them.
    expect(b).toMatchObject({ id: 'th', steps: 4, thoughts: 1, reads: 1, commands: 1, add: 5, del: 2, failed: 0, live: false });
    expect(b.startTs).toBe(1000);
    expect(b.endTs).toBe(9000);
    expect(b.files).toEqual([{ path: 'src/a.ts', abs: 'C:/dev/app/src/a.ts', add: 5, del: 2, created: false }]);
  });

  it('never folds a question, a permission, an error, the plan or what the agent sends', () => {
    const rows = group([
      user('u'),
      tool('r1', 'Read'),
      tool('g1', 'Grep'),
      text('lead', 'Une question avant d’écrire.'),
      tool('ask', 'AskUserQuestion'),
      question('q', 2000),
      tool('r2', 'Read'),
      tool('r3', 'Read'),
      permission('p', 3000),
      tool('plan', 'ExitPlanMode'),
      tool('w1', 'Read'),
      tool('w2', 'Read'),
      tool('send', 'SendUserFile'),
      tool('w3', 'Read'),
      tool('w4', 'Read'),
      turn('t', 9000, true),
    ]);
    expect(shape(rows)).toEqual([
      'u',
      'work(r1,g1)',
      'lead',
      'ask',
      'q',
      'work(r2,r3)',
      'p',
      'plan',
      'work(w1,w2)',
      'send',
      'work(w3,w4)',
      // The error of the turn: its card, out of every block.
      't',
    ]);
    expect(folds(tool('x', 'AskUserQuestion'))).toBe(false);
    expect(folds(tool('x', 'ExitPlanMode'))).toBe(false);
    expect(folds(tool('x', 'SendUserFile'))).toBe(false);
    expect(folds(question('q', 0))).toBe(false);
    expect(folds(permission('p', 0))).toBe(false);
    expect(folds(turn('t', 0, true))).toBe(false);
  });

  it('cuts the work at a call said to the user (a page shown)', () => {
    const rows = groupWork([tool('a', 'Read'), tool('b', 'Read'), tool('page', 'show_page'), tool('c', 'Read'), tool('d', 'Read')], {
      cwd,
      working: false,
      shows,
      stays: (i) => i.kind === 'tool' && i.name === 'show_page',
    });
    expect(shape(rows)).toEqual(['work(a,b)', 'page', 'work(c,d)']);
  });

  it('leaves a single step as it is', () => {
    expect(shape(group([user('u'), tool('r', 'Read'), text('a'), turn('t', 5)]))).toEqual(['u', 'r', 'a', 't']);
  });

  it('keeps the turn under way open, and live until something follows it', () => {
    const live = group([user('u'), think('th'), tool('r', 'Read', { status: 'running' }), text('so-far', 'Je regarde…')], true);
    expect(shape(live)).toEqual(['u', 'work(th,r)', 'so-far']);
    expect(blocks(live)[0]).toMatchObject({ live: true, endTs: null });
    // A permission asked cuts it, and the turn goes on: the work before it stays open, timed to it.
    const asked = group([user('u'), think('th'), tool('r', 'Read'), permission('p', 4000)], true);
    expect(blocks(asked)[0]).toMatchObject({ live: true, endTs: 4000 });
    // An earlier turn's work is done, the agent at work on the next one.
    const later = group([think('a'), tool('b', 'Read'), turn('t', 5000), user('u2'), think('c'), tool('d', 'Read')], true);
    expect(blocks(later).map((b) => b.live)).toEqual([false, true]);
    // The agent at rest: nothing is under way.
    expect(blocks(group([think('th'), tool('r', 'Read', { ts: 700 })], false))[0]).toMatchObject({ live: false, endTs: 700 });
  });

  it('sums the edits of a file and counts what failed', () => {
    const [b] = blocks(
      group([
        edit('w', 'src/new.ts', 64, 0, 'Write'),
        edit('e1', 'C:/dev/app/src/b.ts', 10, 3),
        tool('fail', 'Bash', { status: 'error', result: { isError: true, text: '1 failed' } }),
        edit('e2', 'C:/dev/app/src/new.ts', 4, 1),
        tool('bad', 'Edit', { input: { file_path: 'src/c.ts' }, result: { isError: true, add: 1, del: 1 } }),
        // Written whole with no patch: its content's lines.
        tool('made', 'Write', { input: { file_path: 'C:/dev/app/doc.md', content: 'a\nb\nc\n' }, result: { isError: false } }),
        turn('t', 1),
      ]),
    );
    expect(b.files).toEqual([
      { path: 'src/new.ts', abs: 'C:/dev/app/src/new.ts', add: 68, del: 1, created: true },
      { path: 'src/b.ts', abs: 'C:/dev/app/src/b.ts', add: 10, del: 3, created: false },
      { path: 'doc.md', abs: 'C:/dev/app/doc.md', add: 3, del: 0, created: true },
    ]);
    expect(b).toMatchObject({ add: 81, del: 4, failed: 2, commands: 1, steps: 6 });
  });

  it('lets an item that draws nothing neither cut nor count', () => {
    const rows = group([think('a'), think('empty', '   '), tool('b', 'Read'), text('x', ''), tool('c', 'Read')]);
    expect(shape(rows)).toEqual(['work(a,empty,b,x,c)']);
    expect(blocks(rows)[0].steps).toBe(3);
  });
});
