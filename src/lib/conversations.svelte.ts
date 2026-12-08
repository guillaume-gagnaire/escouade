// Per-agent conversation items, kept in sync with the backend through append/patch/delta ops.

import { api } from './ipc';
import { cleanDeep, cleanText } from './cleantext';
import type { ConvItem, ConvOp, UserItem, EngineId } from './types';

/** Where the reader left a conversation, to put the view back there when the agent is opened again. */
export interface ReadingPlace {
  /** The view was at the bottom, following the conversation. */
  stick: boolean;
  /** How far it was scrolled, in pixels. */
  top: number;
  /**
   * The item whose block was at the top of the view and where its top edge was relative to the view's. Messages off
   * screen are not rendered at their real height (content-visibility): the same distance from the top would be another
   * message, so the place is told by the message. By its id, not its rank: the items drawn above it change.
   */
  anchor: { item: string; offset: number } | null;
  /** The first item the view drew, the older ones left out; null at the bottom, which draws the latest ones. */
  from: string | null;
}

let held = 0;

/** How long a conversation no view shows stays in the window's memory, its agent at rest (releaseIdle). */
export const RELEASE_AFTER_MS = 10 * 60_000;

export class Conversation {
  items = $state<ConvItem[]>([]);
  loaded = $state(false);
  error = $state<string | null>(null);
  /** Messages sent while the worktree is being prepared: the backend records them once it is over, they show until then. */
  waiting = $state<UserItem[]>([]);
  /** A message refused for want of an account of the agent's harness (ESC-128): said in a card until one is added (choice 19). */
  /** `project`: the harness has accounts, none serving that project (ESC-556). */
  noAccount = $state<{ engine: EngineId; text: string; project?: string | null } | null>(null);
  /** Not reactive: only read when the view opens. Goes with the conversation, which goes with its agent. */
  place: ReadingPlace | null = null;
  /**
   * The item to bring into view (a search result), by its id: kept until the view shows it, which may be made, or
   * the conversation loaded, after the request. It wins over `place`.
   */
  jump = $state<string | null>(null);
  /**
   * Items before those held, still in the backend (ESC-829): a long conversation is read the end first, a page at a
   * time as the reader goes up (`loadOlder`).
   */
  more = $state(false);
  /** The rank in the whole conversation of the first item held. */
  private first = 0;
  /** A page of older items on its way. */
  private older: Promise<void> | null = null;
  private index = new Map<string, number>();
  private buffer: ConvOp[] | null = null;
  /** Views showing the conversation now. */
  private views = 0;
  /** When the last view went, or when the conversation was made. */
  private hiddenSince = Date.now();
  /** Its items were let go of (releaseIdle): the next view reads them again. */
  private released = false;

  constructor(public agentId: string) {}

  /**
   * A view shows the conversation: it stays in memory while shown, and its items are read again if they were let go
   * of. Returns what tells that the view went.
   */
  show(): () => void {
    this.views++;
    if (this.released) {
      this.released = false;
      this.load();
    }
    let gone = false;
    return () => {
      if (gone) return;
      gone = true;
      this.views--;
      this.hiddenSince = Date.now();
    };
  }

  /**
   * Lets go of the items when no view has shown them for RELEASE_AFTER_MS and nothing is on its way: a read, a message
   * waiting for the worktree (its bubble is here). The place the reader left and the message asked for stay: they are
   * told by item ids, which the next read has again.
   */
  releaseIfIdle(now: number) {
    if (this.released || this.views > 0 || !this.loaded || this.buffer || this.waiting.length) return;
    if (now - this.hiddenSince < RELEASE_AFTER_MS) return;
    this.items = [];
    this.index = new Map();
    this.error = null;
    this.loaded = false;
    this.more = false;
    this.first = 0;
    this.released = true;
  }

  async load() {
    this.buffer = [];
    this.error = null;
    try {
      // Its latest page only (ESC-829): the ones before come as the reader goes up. Cleaned as they come in (ESC-290),
      // whatever the harness: `cleantext.ts`.
      const page = await api.getConversationPage(this.agentId);
      const items = cleanDeep(page?.items ?? []);
      this.items = items;
      this.index = new Map(items.map((it, i) => [it.id, i]));
      this.first = page?.start ?? 0;
      this.more = this.first > 0;
    } catch (e) {
      this.error = String(e);
    }
    const buffered = this.buffer ?? [];
    this.buffer = null;
    // Streaming deltas may already be included in the snapshot; final patches restore the text.
    for (const op of buffered) if (op.op !== 'delta') this.apply(op);
    // An item asked for before the conversation was read, older than its latest page: asked again once read.
    const wanted = this.jump && !this.index.has(this.jump) && this.more ? this.jump : null;
    if (wanted) this.jump = null;
    this.loaded = true;
    if (wanted) void this.loadOlder(wanted).then(() => (this.jump = wanted));
  }

  /**
   * Reads the page before the items held (ESC-829), and with `until`, back to the item that shows that one. One read at
   * a time: a second ask waits for the first. An item held already (an append that came meanwhile) keeps its place.
   */
  loadOlder(until: string | null = null): Promise<void> {
    if (this.older) return this.older.then(() => (until && !this.index.has(until) ? this.loadOlder(until) : undefined));
    if (!this.more || !this.loaded) return Promise.resolve();
    this.older = (async () => {
      try {
        const page = await api.getConversationPage(this.agentId, this.first, until);
        if (!page || this.released) return;
        const older = cleanDeep(page.items).filter((it) => !this.index.has(it.id));
        this.items = [...older, ...this.items];
        this.index = new Map(this.items.map((it, i) => [it.id, i]));
        this.first = page.start;
        this.more = page.start > 0;
      } catch (e) {
        this.error = String(e);
      } finally {
        this.older = null;
      }
    })();
    return this.older;
  }

  /**
   * Asks the view to bring the item `id` into view and highlight it: read first if it is older than the items held, the
   * view waiting for it (it shows the request once the conversation is read).
   */
  reveal(id: string) {
    if (this.loaded && !this.index.has(id) && this.more) {
      void this.loadOlder(id).then(() => (this.jump = id));
      return;
    }
    this.jump = id;
  }

  /**
   * The item the conversation shows `id` in: itself, or the call of the subagent that wrote it (its first ancestor
   * without a parent: a subagent's items are drawn inside it). Null for an item it does not have.
   */
  shownAs(id: string): string | null {
    let item = this.itemOf(id);
    // A depth limit rather than trust: a damaged log could loop.
    for (let depth = 0; item?.parent && depth < 16; depth++) item = this.itemOf(item.parent);
    return item && !item.parent ? item.id : null;
  }

  private itemOf(id: string): ConvItem | undefined {
    const i = this.index.get(id);
    return i === undefined ? undefined : this.items[i];
  }

  /** Shows a message that waits for the worktree's preparation; returns what takes it off (sent, or refused). */
  holdMessage(message: Pick<UserItem, 'text' | 'images' | 'files'>): () => void {
    const item: UserItem = { ...message, kind: 'user', id: `waiting-${++held}`, ts: Date.now(), queued: false };
    this.waiting.push(item);
    return () => {
      const i = this.waiting.findIndex((w) => w.id === item.id);
      if (i >= 0) this.waiting.splice(i, 1);
    };
  }

  apply(op: ConvOp) {
    // Items let go of: the next read has what comes meanwhile, which the backend records.
    if (this.released) return;
    if (this.buffer) {
      this.buffer.push(op);
      return;
    }
    switch (op.op) {
      case 'append': {
        cleanDeep(op.item);
        const i = this.index.get(op.item.id);
        if (i !== undefined) this.items[i] = op.item;
        else {
          this.index.set(op.item.id, this.items.length);
          this.items.push(op.item);
        }
        break;
      }
      case 'patch': {
        const i = this.index.get(op.id);
        if (i !== undefined) Object.assign(this.items[i], cleanDeep(op.patch));
        break;
      }
      case 'delta': {
        const i = this.index.get(op.id);
        if (i !== undefined) {
          const it = this.items[i] as { text?: string };
          it.text = (it.text ?? '') + cleanText(op.text);
        }
        break;
      }
    }
  }
}

const conversations = new Map<string, Conversation>();

export function conversationOf(agentId: string): Conversation {
  let c = conversations.get(agentId);
  if (!c) {
    c = new Conversation(agentId);
    conversations.set(agentId, c);
    c.load();
  }
  return c;
}

export function applyConvOps(agentId: string, ops: ConvOp[]) {
  const c = conversations.get(agentId);
  if (c) for (const op of ops) c.apply(op);
}

export function dropConversation(agentId: string) {
  conversations.delete(agentId);
}

/**
 * Lets go of the items of the conversations no view has shown for RELEASE_AFTER_MS, but those of the agents `busy`
 * tells (at work, waiting for an answer), whose view the reader is likely back to soon: the window's memory is that
 * of the agents in use, however long the others' conversations. Their next view reads them again.
 */
export function releaseIdle(now: number, busy: (agentId: string) => boolean) {
  for (const c of conversations.values()) if (!busy(c.agentId)) c.releaseIfIdle(now);
}
