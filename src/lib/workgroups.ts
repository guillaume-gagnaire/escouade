// The work of an agent between two messages, gathered in a block that folds (ESC-12, direction A): its thoughts, its
// tool calls and the texts it wrote between them, above the answer it ends on. What is said to the user never folds (a
// question, a permission, an error, the plan, the files and pages it sends them): it cuts the work in two blocks.
import { isAbsPath, relPath } from './format';
import { hasDiff, toolIcon } from './tools';
import type { ConvItem, ToolItem } from './types';

/** A file the work edited: its lines added and removed summed, `created` when its first change wrote it whole. */
export interface WorkFile {
  /** From the agent's folder (as the recap of a turn shows it). */
  path: string;
  /** Absolute, for the editor. */
  abs: string;
  add: number;
  del: number;
  created: boolean;
  /** The live review's state of the file (LR-5, `turnreview.withReview`): « à relire », « relu », « refusé en partie »,
   *  « refusé ». Left out here, and on a file the review says nothing of. */
  review?: 'toReview' | 'reviewed' | 'partlyRefused' | 'refused';
}

export interface WorkBlock {
  kind: 'work';
  /** Its first item's id: kept while items come after it. */
  id: string;
  items: ConvItem[];
  /** Thoughts and tool calls (the texts between them are no step). */
  steps: number;
  thoughts: number;
  /** Files read and searches. */
  reads: number;
  commands: number;
  /** Calls that failed: said on the block folded, which keeps them in. */
  failed: number;
  files: WorkFile[];
  add: number;
  del: number;
  /** When its first timed item came, and when what follows it came (null while it goes on). */
  startTs: number | null;
  endTs: number | null;
  /** The work of the turn under way: the agent works, and no end of a turn came after it (a permission asked keeps it open). */
  live: boolean;
}

export type WorkRow = { kind: 'item'; item: ConvItem } | WorkBlock;

/** Fewer steps than this draw as they are: a block for one read only adds a line. */
export const MIN_STEPS = 2;

export interface GroupOptions {
  cwd: string;
  /** The agent is at work (running, or waiting for an answer): its last block may be under way. */
  working: boolean;
  /** Whether an item draws anything (an empty text does not): one that does not neither cuts nor counts. */
  shows: (item: ConvItem) => boolean;
  /** A call that is said to the user and never folds (a page shown): it cuts the work like a question. */
  stays?: (item: ConvItem) => boolean;
}

/** The note of a refusal of the live review (LR-4, `origin: "review"`). */
export const isReviewNote = (item: ConvItem): boolean => item.kind === 'user' && item.origin === 'review';

/** Whether an item is work that folds: a thought, a text, a call that is not addressed to the user. */
export function folds(item: ConvItem, stays?: (item: ConvItem) => boolean): boolean {
  if (item.kind === 'thinking' || item.kind === 'text') return true;
  // The note of a refusal of the live review (LR-4): a line in the thread of the work, at its place, no step.
  if (isReviewNote(item)) return true;
  if (item.kind !== 'tool') return false;
  // The files it sends the user, the question it asks, the plan it proposes: theirs, never folded.
  if (item.name === 'SendUserFile' || item.name === 'AskUserQuestion' || item.name === 'ExitPlanMode') return false;
  return !stays?.(item);
}

const tsOf = (item: ConvItem): number | null => ('ts' in item && typeof item.ts === 'number' ? item.ts : null);

/**
 * The items of a conversation (top-level, in order), with each run of work gathered in a block: the run from the
 * first thought or call to its last step, the texts after that step left out of it (the answer it ends on, or what
 * leads to a question). A run of fewer than `MIN_STEPS` steps is left as it is.
 */
export function groupWork(items: ConvItem[], o: GroupOptions): WorkRow[] {
  const rows: WorkRow[] = [];
  let run: ConvItem[] = [];
  // The turn under way starts after the last end of a turn: its blocks stay open while the agent works.
  let lastEnd = -1;
  items.forEach((item, n) => {
    if (item.kind === 'turn') lastEnd = n;
  });
  let at = 0;
  const flush = (next: ConvItem | null) => {
    if (!run.length) return;
    // The texts after the last step stay out, drawn below the block.
    let last = run.length - 1;
    while (last >= 0 && (run[last].kind === 'text' || !o.shows(run[last]))) last--;
    const inside = run.slice(0, last + 1);
    const after = run.slice(last + 1);
    const block = inside.length ? summarize(inside, o) : null;
    if (block && block.steps >= MIN_STEPS) {
      block.endTs = next ? tsOf(next) : null;
      block.live = o.working && at > lastEnd;
      // Done, with nothing after it that tells when (an agent stopped): its last timed item.
      if (!next && !o.working) block.endTs = lastTs(inside);
      rows.push(block);
    } else for (const item of inside) rows.push({ kind: 'item', item });
    for (const item of after) rows.push({ kind: 'item', item });
    run = [];
  };
  for (const [n, item] of items.entries()) {
    at = n;
    if (!o.shows(item)) {
      // Drawing nothing, it goes with the run under way (its block keeps the whole of it), else alone.
      if (run.length) run.push(item);
      else rows.push({ kind: 'item', item });
      continue;
    }
    if (folds(item, o.stays)) {
      run.push(item);
      continue;
    }
    flush(item);
    rows.push({ kind: 'item', item });
  }
  at = items.length;
  flush(null);
  return rows;
}

function lastTs(items: ConvItem[]): number | null {
  for (let i = items.length - 1; i >= 0; i--) {
    const ts = tsOf(items[i]);
    if (ts !== null) return ts;
  }
  return null;
}

function summarize(items: ConvItem[], o: GroupOptions): WorkBlock {
  const b: WorkBlock = {
    kind: 'work',
    id: items[0].id,
    items,
    steps: 0,
    thoughts: 0,
    reads: 0,
    commands: 0,
    failed: 0,
    files: [],
    add: 0,
    del: 0,
    startTs: null,
    endTs: null,
    live: false,
  };
  const files = new Map<string, WorkFile>();
  for (const item of items) {
    if (b.startTs === null) b.startTs = tsOf(item);
    if (!o.shows(item)) continue;
    if (item.kind === 'thinking') {
      b.steps++;
      b.thoughts++;
    } else if (item.kind === 'tool') {
      b.steps++;
      if (item.status === 'error' || item.result?.isError) b.failed++;
      const icon = toolIcon(item.name);
      if (icon === 'read' || icon === 'search') b.reads++;
      else if (icon === 'bash') b.commands++;
      const edit = fileEdit(item, o.cwd);
      if (edit) {
        const seen = files.get(edit.path);
        if (seen) {
          seen.add += edit.add;
          seen.del += edit.del;
        } else files.set(edit.path, edit);
      }
    }
  }
  b.files = [...files.values()];
  for (const f of b.files) {
    b.add += f.add;
    b.del += f.del;
  }
  return b;
}

/** The file a call changed, with its lines; null for a call that changed none, or failed. */
function fileEdit(tool: ToolItem, cwd: string): WorkFile | null {
  if (!tool.result || tool.result.isError || tool.status === 'error') return null;
  // A file written whole without a patch (a new one): its lines are its content's.
  const content = tool.name === 'Write' && typeof tool.input?.content === 'string' ? tool.input.content : null;
  if (!hasDiff(tool) && content === null) return null;
  const file = tool.result.filePath ?? tool.input?.file_path;
  if (typeof file !== 'string' || !file) return null;
  const counted = hasDiff(tool) && ((tool.result.add ?? 0) > 0 || (tool.result.del ?? 0) > 0);
  const add = counted || content === null ? (tool.result.add ?? 0) : content.replace(/\n$/, '').split('\n').length;
  const del = counted ? (tool.result.del ?? 0) : 0;
  return {
    path: relPath(cwd, file),
    abs: isAbsPath(file) ? file : `${cwd.replace(/[\\/]+$/, '')}/${file}`,
    add,
    del,
    // A file written whole with nothing taken out: made by this work.
    created: tool.name === 'Write' && del === 0,
  };
}
