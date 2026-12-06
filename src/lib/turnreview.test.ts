import { describe, expect, it } from 'vitest';
import {
  asksBeforeApprove,
  chipOf,
  expectedOf,
  isReviewed,
  position,
  step,
  summary,
  toReviewIn,
  withReview,
  writeRequests,
} from './turnreview';
import type { PendingRequest, ReviewBlock, ReviewFile, TurnView } from './types';
import type { WorkBlock, WorkRow } from './workgroups';

const block = (id: string, state: ReviewBlock['state'] = 'toReview'): ReviewBlock => ({
  id,
  state,
  oldStart: 1,
  oldLines: 1,
  newStart: 1,
  newLines: 1,
  lines: ['-a', '+b'],
});

const file = (path: string, state: ReviewFile['state'], o: Partial<ReviewFile> = {}): ReviewFile => ({
  path,
  root: '/w',
  created: false,
  deleted: false,
  size: null,
  add: 2,
  del: 1,
  state,
  hash: `h-${path}`,
  origin: 'kept',
  mark: null,
  blocks: [block(`${path}#1`, state === 'toReview' ? 'toReview' : 'kept')],
  ...o,
});

const turn = (files: ReviewFile[], open = false): TurnView => ({
  agent: 'a-1',
  open,
  files,
  reviewed: files.filter((f) => isReviewed(f.state)).length,
  total: files.length,
});

/** The six files of the maquette `#fin`: 4 reviewed (one refused in part, one generated), 2 to review (one new). */
const fin = turn([
  file('src/sepa/mandates.ts', 'reviewed'),
  file('src/sepa/pain008.ts', 'partlyRefused', { blocks: [block('p#1', 'kept'), block('p#2', 'refused')] }),
  file('tests/sepa/pain008.test.ts', 'toReview', { created: true }),
  file('tests/fixtures/lot-12.xml', 'toReview'),
  file('docs/sepa.md', 'reviewed'),
  file('package-lock.json', 'generated', { mark: 'generated', blocks: [] }),
]);

describe('the state reviewed (LR-5)', () => {
  it('counts what the maquette says: 4 of 6 reviewed, 2 to review of which 1 new, 1 block refused', () => {
    expect(summary(fin)).toEqual({ total: 6, reviewed: 4, toReview: 2, created: 1, refusedBlocks: 1 });
    expect(summary(null)).toEqual({ total: 0, reviewed: 0, toReview: 0, created: 0, refusedBlocks: 0 });
  });

  it('agrees with the core on what is reviewed: a file modified out of the turn is not', () => {
    expect(['reviewed', 'partlyRefused', 'refused', 'generated'].every((s) => isReviewed(s as ReviewFile['state']))).toBe(true);
    expect(isReviewed('toReview')).toBe(false);
    expect(isReviewed('outside')).toBe(false);
    expect(summary(turn([file('a', 'outside')])).toReview).toBe(1);
  });

  it('holds while the hash holds: the same file read again with a new block is to review again', () => {
    const kept = turn([file('a.ts', 'reviewed', { hash: 'h1' })]);
    expect(chipOf(kept.files[0])).toBe('reviewed');
    // The agent wrote it again: the core gives a new hash and a block it has not seen.
    const again = turn([file('a.ts', 'toReview', { hash: 'h2', blocks: [block('a#1', 'kept'), block('a#2')] })], true);
    expect(chipOf(again.files[0])).toBe('toReview');
    expect(expectedOf(again)).toEqual({ 'a.ts': 'h2' });
    expect(summary(again).toReview).toBe(1);
  });

  it('says on a chip « à relire », « relu », « refusé en partie », « refusé »', () => {
    expect(fin.files.map(chipOf)).toEqual(['reviewed', 'partlyRefused', 'toReview', 'toReview', 'reviewed', 'reviewed']);
    expect(chipOf({ state: 'refused' })).toBe('refused');
    expect(chipOf({ state: 'outside' })).toBe('toReview');
  });

  it('sends each file at the hash the window showed for « Tout garder », a file gone as empty', () => {
    const v = turn([file('a', 'toReview'), file('b', 'toReview', { hash: null, deleted: true })]);
    expect(expectedOf(v)).toEqual({ a: 'h-a', b: '' });
  });
});

describe('‹ › (LR-5)', () => {
  const paths = fin.files.map((f) => f.path);

  it('go to the next file to review around the list, the one shown left out', () => {
    expect(step(fin, paths[2], 1)).toBe(paths[3]);
    expect(step(fin, paths[3], 1)).toBe(paths[2]);
    expect(step(fin, paths[2], -1)).toBe(paths[3]);
    expect(step(fin, paths[0], 1)).toBe(paths[2]);
    expect(step(fin, paths[5], 1)).toBe(paths[2]);
    expect(step(fin, paths[0], -1)).toBe(paths[3]);
  });

  it('start at the first (or last) file to review from nowhere', () => {
    expect(step(fin, null, 1)).toBe(paths[2]);
    expect(step(fin, 'ailleurs.ts', -1)).toBe(paths[3]);
  });

  it('go through every file once all is reviewed, and stay on the only one', () => {
    const all = turn([file('a', 'reviewed'), file('b', 'reviewed'), file('c', 'generated')]);
    expect(step(all, 'a', 1)).toBe('b');
    expect(step(all, 'a', -1)).toBe('c');
    expect(step(turn([file('a', 'toReview')]), 'a', 1)).toBe('a');
    expect(step(turn([]), null, 1)).toBeNull();
  });

  it('give the place of the file shown: « 3 sur 6 »', () => {
    expect(position(fin, paths[2])).toBe(3);
    expect(position(fin, 'ailleurs.ts')).toBe(0);
    expect(position(null, paths[2])).toBe(0);
  });
});

describe('« Tout garder » accepts the writes waiting (LR-5)', () => {
  const req = (id: string, tool: string, kind: PendingRequest['kind'] = 'permission'): PendingRequest => ({
    id,
    kind,
    tool,
    arg: '',
    description: null,
    reason: null,
    questions: [],
    cut: false,
    defaultNo: false,
  });

  it('counts the requests to write a file, not a command nor a question', () => {
    const asks = [req('1', 'Edit'), req('2', 'Write'), req('3', 'Bash'), req('4', 'AskUserQuestion', 'question'), req('5', 'apply_patch')];
    expect(writeRequests(asks).map((r) => r.id)).toEqual(['1', '2', '5']);
    expect(writeRequests(undefined)).toEqual([]);
  });
});

describe('the block « Travail » (ESC-12) and the review (LR-5)', () => {
  const work = (id: string, paths: string[]): WorkBlock => ({
    kind: 'work',
    id,
    items: [],
    steps: 3,
    thoughts: 0,
    reads: 0,
    commands: 0,
    failed: 0,
    files: paths.map((path) => ({ path, abs: `/w/${path}`, add: 1, del: 0, created: false })),
    add: paths.length,
    del: 0,
    startTs: null,
    endTs: null,
    live: false,
  });

  it('puts each file’s state on the last block that changed it, and counts its header’s « à relire »', () => {
    const rows: WorkRow[] = [
      work('w1', ['src/sepa/pain008.ts', 'README.md']),
      work('w2', ['src/sepa/pain008.ts', 'tests/sepa/pain008.test.ts']),
    ];
    const out = withReview(rows, fin) as WorkBlock[];
    expect(out[0].files.map((f) => f.review)).toEqual([undefined, undefined]);
    expect(out[1].files.map((f) => f.review)).toEqual(['partlyRefused', 'toReview']);
    expect(toReviewIn(out[1].files)).toBe(1);
    // What it was given is left as it was.
    expect((rows[1] as WorkBlock).files[1].review).toBeUndefined();
  });

  it('leaves the rows alone with no review, and reads a path written with backslashes', () => {
    const rows: WorkRow[] = [work('w1', ['src\\sepa\\mandates.ts'])];
    expect(withReview(rows, null)).toBe(rows);
    expect((withReview(rows, fin)[0] as WorkBlock).files[0].review).toBe('reviewed');
  });
});

describe('« Relire avant de valider » (LR-5)', () => {
  it('asks only when it is on and files are not reviewed; never otherwise', () => {
    expect(asksBeforeApprove(true, fin)).toBe(true);
    expect(asksBeforeApprove(false, fin)).toBe(false);
    expect(asksBeforeApprove(undefined, fin)).toBe(false);
    expect(asksBeforeApprove(true, turn([file('a', 'reviewed')]))).toBe(false);
    expect(asksBeforeApprove(true, null)).toBe(false);
  });
});
