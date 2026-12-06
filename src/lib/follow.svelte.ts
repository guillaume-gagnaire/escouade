// La relecture en direct, LR-2 (ESC-54; docs/LIVE-REVIEW.md § 2): the editor that follows an agent. Without monaco and
// without the app's state: the conversation's eye and the agent's card turn it on (`set`), the app tells it each `review`
// event (`told`), the VS Code view says which agent its editor follows (`follow`) and lends it what shows a file in its
// workbench (`driver`); the view's bar reads its chip.
//
// - On, per agent (LR1), kept in this window's storage; the diff side by side, per project.
// - One agent followed per editor (LR5): the one whose eye is on and whose conversation is the active pane, else the one
//   chosen last.
// - Paused when the user takes the hand (LR4), with the count of the changes since; « Reprendre » (the chip,
//   Ctrl+Alt+R) shows the last one; never again by itself during the turn: the end of the turn lifts the pause.
// - LR-3 (ESC-55): the followed agent's request to edit opens in the editor on the content proposed (`proposal`), the
//   same request as the conversation's card; its blocks are included or left out (`dropped`), and it is answered here
//   (`accept`, `refuse`) or on the card, whichever comes first.

import { api } from './ipc';
import { lastOfTurn, lastWrite, shownAt, startCame, type Shown } from './follow';
import type { ConvOp, EditProposal, ReviewFile, TurnView } from './types';

/** What shows a file of the turn in the workbench (`vscode/turn.ts`, through the VS Code view). */
export interface FollowDriver {
  /** Opens `w` of the agent's turn in its tab; `background`: without showing it (paused). */
  show(agentId: string, w: Shown, background: boolean): Promise<void>;
  /** Opens the files of the request to edit `p` (LR-3), together; `background`: without showing them (paused). */
  propose?(agentId: string, p: EditProposal, background: boolean): Promise<void>;
  /** The request answered or gone: its tabs closed. */
  unpropose?(): Promise<void>;
  /** Its blocks' decisions changed: drawn again. */
  redraw?(): void;
}

/** The request to edit the editor shows, and whose. */
export type Proposal = EditProposal & { agent: string };

/** The storage of the agents followed and of the projects whose diff is side by side. */
export const FOLLOW_KEY = 'escouade.follow';

interface Kept {
  agents: string[];
  sideBySide: string[];
}

function read(): Kept {
  try {
    const k = JSON.parse(localStorage.getItem(FOLLOW_KEY) ?? 'null') as Partial<Kept> | null;
    return { agents: k?.agents ?? [], sideBySide: k?.sideBySide ?? [] };
  } catch {
    return { agents: [], sideBySide: [] };
  }
}

export type FollowChip = { kind: 'follows' } | { kind: 'paused'; since: number } | { kind: 'done' };

class Follow {
  /** The agents whose eye is on. */
  on = $state<Record<string, true>>({});
  /** The projects whose diff of the turn shows side by side (inline by default). */
  sideBySide = $state<Record<string, true>>({});
  /** The agent the editor follows, null: none. */
  agent = $state<string | null>(null);
  /** The user took the hand: the editor no longer moves. */
  paused = $state(false);
  /** The changes the agent made since the pause. */
  since = $state(0);
  /** The followed agent's turn is over (nothing to follow until the next one). */
  done = $state(false);
  /** The diff of a turn on screen in the view (its tab active): what the bar says of it. */
  shown = $state<{ agent: string; projectId: string; path: string } | null>(null);
  /** The followed agent's turn as last read (LR-6: the files it does not open, listed in the view). */
  turn = $state<TurnView | null>(null);

  /** The followed agent's request to edit, open in the editor (LR-3); null: none. */
  proposal = $state<Proposal | null>(null);
  /** Its blocks left out, by file (its path), their ids. */
  dropped = $state<Record<string, string[]>>({});
  /** Why, told to the agent with them, or with a refusal. */
  reason = $state('');
  /** « Refuser… »: its reason open. */
  refusing = $state(false);
  /** Its answer on its way. */
  answering = $state(false);
  /** A tab of the request on screen (`vscode/proposal.ts`): the bar says nothing is written. */
  proposedShown = $state(false);

  driver: FollowDriver | null = null;
  private proposals: Promise<void> = Promise.resolve();
  /** The review of each agent's turn as last read, and where its last write was. */
  private views = new Map<string, TurnView>();
  private last = new Map<string, Shown>();
  /** The reads of each agent's review, one after the other: each `review` event against the one before it. */
  private reads = new Map<string, Promise<void>>();

  constructor() {
    const k = read();
    this.on = Object.fromEntries(k.agents.map((a) => [a, true as const]));
    this.sideBySide = Object.fromEntries(k.sideBySide.map((p) => [p, true as const]));
  }

  private keep() {
    try {
      localStorage.setItem(FOLLOW_KEY, JSON.stringify({ agents: Object.keys(this.on), sideBySide: Object.keys(this.sideBySide) }));
    } catch {
      // A storage refused: the eye holds for this window.
    }
  }

  isOn(agentId: string): boolean {
    return !!this.on[agentId];
  }

  /** The eye of an agent turned on or off (LR1). Off, the editor no longer follows it. */
  set(agentId: string, on: boolean) {
    if (on) this.on[agentId] = true;
    else delete this.on[agentId];
    this.keep();
    if (!on && this.agent === agentId) this.follow(null);
  }

  setSideBySide(projectId: string, on: boolean) {
    if (on) this.sideBySide[projectId] = true;
    else delete this.sideBySide[projectId];
    this.keep();
  }

  /** An agent gone: its eye with it. */
  forget(agentId: string) {
    this.views.delete(agentId);
    this.last.delete(agentId);
    if (this.on[agentId]) this.set(agentId, false);
  }

  /** What the view's bar says. */
  get chip(): FollowChip | null {
    if (!this.agent) return null;
    if (this.done) return { kind: 'done' };
    if (this.paused) return { kind: 'paused', since: this.since };
    return { kind: 'follows' };
  }

  /**
   * The editor follows `agentId` (null: none): its pause is its own, its last change shown at once (LR5: « passer à
   * leur conversation fait suivre leur travail, ouvert à leur dernier changement »).
   */
  follow(agentId: string | null) {
    if (agentId === this.agent) return;
    this.agent = agentId;
    this.turn = agentId ? (this.views.get(agentId) ?? null) : null;
    this.paused = false;
    this.since = 0;
    this.done = false;
    if (this.proposal) this.dropProposal();
    if (!agentId) return;
    void this.read(agentId, true).then(() => this.readEdit(agentId));
  }

  /** The workbench lent again (the view drawn): the file asked for meanwhile, else the followed agent's last change, unless paused. */
  reshow() {
    // The request to edit that waits opened again (LR-3): behind the file asked for, if one was.
    const p = this.proposal;
    const asked = this.asked;
    if (asked && this.driver) {
      this.asked = null;
      if (p) void this.driver.propose?.(p.agent, p, true);
      void this.driver.show(asked.agent, asked.w, false);
      return;
    }
    if (this.agent && !this.paused) void this.read(this.agent, true);
    if (p) void this.driver?.propose?.(p.agent, p, this.paused);
  }

  /** What the agent's conversation changed (`conv` ops): a request asked or answered, its request read again. */
  conv(agentId: string, ops: ConvOp[]) {
    if (agentId !== this.agent) return;
    const touches = ops.some(
      (o) =>
        (o.op === 'append' && o.item.kind === 'permission') ||
        (o.op === 'patch' && (o.id === this.proposal?.request || 'decision' in (o.patch ?? {}))),
    );
    if (touches) this.readEdit(agentId);
  }

  /** The followed agent's request to edit read again: opened when new, closed when answered or gone (LR-3). */
  readEdit(agentId: string): Promise<void> {
    this.proposals = this.proposals.then(() => this.readProposal(agentId)).catch((e) => console.warn('[follow]', e));
    return this.proposals;
  }

  private async readProposal(agentId: string) {
    if (this.agent !== agentId) return;
    const p = await api.reviewProposal(agentId).catch(() => null);
    if (this.agent !== agentId) return;
    if (!p) {
      if (this.proposal) await this.dropProposal();
      return;
    }
    if (this.proposal?.agent === agentId && this.proposal.request === p.request) return;
    this.proposal = { ...p, agent: agentId };
    this.dropped = {};
    this.reason = '';
    this.refusing = false;
    await this.driver?.propose?.(agentId, this.proposal, this.paused);
  }

  private async dropProposal() {
    this.proposal = null;
    this.dropped = {};
    this.reason = '';
    this.refusing = false;
    await this.driver?.unpropose?.();
  }

  /** Whether the block `id` of the file `path` of the request is left out. */
  isDropped(path: string, id: string): boolean {
    return !!this.dropped[path]?.includes(id);
  }

  /** A block included or left out. */
  setDropped(path: string, id: string, out: boolean) {
    const now = this.dropped[path] ?? [];
    const next = out ? [...new Set([...now, id])] : now.filter((x) => x !== id);
    this.dropped = { ...this.dropped, [path]: next };
    this.driver?.redraw?.();
  }

  /** The blocks of the request, and how many are left out. */
  get counts(): { total: number; out: number } {
    const p = this.proposal;
    if (!p) return { total: 0, out: 0 };
    const total = p.files.reduce((n, f) => n + f.blocks.length, 0);
    const out = Object.values(this.dropped).reduce((n, ids) => n + ids.length, 0);
    return { total, out };
  }

  /** « Refuser… » opened or closed. */
  setRefusing(on: boolean) {
    this.refusing = on;
    this.driver?.redraw?.();
  }

  /**
   * « Accepter » (Ctrl+Entrée): the request accepted, the blocks left out told (Claude Code writes the rest; the others
   * are refused, asked to make it again without them). Every block left out: a refusal.
   */
  async accept(): Promise<void> {
    const p = this.proposal;
    if (!p || this.answering) return;
    const { total, out } = this.counts;
    if (total > 0 && out >= total) return this.refuse();
    this.answering = true;
    this.driver?.redraw?.();
    try {
      const reason = this.reason.trim() || null;
      await api.answerEdit(p.agent, p.request, out ? this.dropped : {}, out ? reason : null);
    } finally {
      this.answering = false;
      this.driver?.redraw?.();
    }
  }

  /** « Refuser » with its reason (optional): the same as the card's refusal. */
  async refuse(): Promise<void> {
    const p = this.proposal;
    if (!p || this.answering) return;
    this.answering = true;
    this.driver?.redraw?.();
    try {
      await api.answerPermission(p.agent, p.request, 'deny', this.reason.trim() || null);
    } finally {
      this.answering = false;
      this.driver?.redraw?.();
    }
  }

  /** A file asked for before the workbench was there (`open`), shown once it is. */
  private asked: { agent: string; w: Shown } | null = null;

  /**
   * A file of the agent's turn opened in the review (LR-5: the list, ‹ ›, a chip of the block « Travail », a file not
   * reviewed of « Valider »), at its first block to review. During the turn, opening a file is taking the hand (LR4):
   * the follow pauses. After what the follow had to show, never before it.
   */
  open(agentId: string, path: string): Promise<void> {
    const before = this.reads.get(agentId) ?? Promise.resolve();
    const next = before
      .then(async () => {
        const view = await api.reviewTurn(agentId);
        this.views.set(agentId, view);
        if (this.agent === agentId) this.turn = view;
        const f = view.files.find((x) => x.path === path);
        if (!f) return;
        const w = shownAt(f);
        if (this.agent === agentId && view.open && !this.done) {
          this.paused = true;
          this.since = 0;
        }
        if (!this.driver) {
          this.asked = { agent: agentId, w };
          return;
        }
        await this.driver.show(agentId, w, false);
      })
      .catch((e) => console.warn('[follow]', e));
    this.reads.set(agentId, next);
    return next;
  }

  /** What else hears of each `review` event (LR-4: the decisions on the blocks). */
  private toldHooks = new Set<(agentId: string) => void>();
  onTold(f: (agentId: string) => void): () => void {
    this.toldHooks.add(f);
    return () => this.toldHooks.delete(f);
  }

  /** A `review` event of the agent (LR-1): its review read again, its last write shown if the editor follows it. */
  told(agentId: string) {
    for (const f of this.toldHooks) f(agentId);
    if (!this.on[agentId] && this.agent !== agentId) {
      // Not followed: what it wrote is read when the follow comes to it.
      this.views.delete(agentId);
      return;
    }
    void this.read(agentId, false);
  }

  private read(agentId: string, arriving: boolean): Promise<void> {
    const before = this.reads.get(agentId) ?? Promise.resolve();
    const next = before.then(() => this.readNow(agentId, arriving)).catch((e) => console.warn('[follow]', e));
    this.reads.set(agentId, next);
    return next;
  }

  private async readNow(agentId: string, arriving: boolean) {
    const view = await api.reviewTurn(agentId);
    const prev = this.views.get(agentId) ?? null;
    this.views.set(agentId, view);
    if (this.agent === agentId) this.turn = view;
    if (arriving) {
      const w = this.last.get(agentId) ?? lastOfTurn(view);
      if (w) this.last.set(agentId, w);
      if (this.agent !== agentId) return;
      this.done = !view.open;
      if (w && view.files.length) await this.driver?.show(agentId, w, false);
      return;
    }
    const w = prev || view.open ? lastWrite(prev, view) : null;
    if (w) this.last.set(agentId, w);
    // The same write, its start come since (the file seemed new): shown again at its block, not counted.
    const shownLast = this.last.get(agentId);
    const again = !w && shownLast ? startCame(prev, view, shownLast.path) : null;
    if (again) this.last.set(agentId, again);
    if (this.agent !== agentId) return;
    if (again && view.open) {
      await this.driver?.show(agentId, again, this.paused);
      return;
    }
    if (!view.open) {
      // The turn is over: its pause is lifted, the next turn is followed again.
      if (prev?.open || !this.done) {
        this.paused = false;
        this.since = 0;
        this.done = true;
      }
      return;
    }
    if (!w) return;
    this.done = false;
    if (this.paused) {
      this.since++;
      await this.driver?.show(agentId, w, true);
      return;
    }
    await this.driver?.show(agentId, w, false);
  }

  /** The user took the hand (LR4): the editor stops moving. Nothing to pause once the turn is over. */
  takeOver() {
    if (!this.agent || this.paused || this.done) return;
    this.paused = true;
    this.since = 0;
  }

  /** « Reprendre », the chip's or Ctrl+Alt+R: the last change shown, the follow going on. */
  resume() {
    if (!this.agent || !this.paused) return;
    this.paused = false;
    this.since = 0;
    const w = this.last.get(this.agent);
    if (w) void this.driver?.show(this.agent, w, false);
  }

  /** « Comparer » of a file too large to follow (LR-6): its diff of the turn opened on demand, the follow paused. */
  compare(agentId: string, f: ReviewFile) {
    this.takeOver();
    void this.driver?.show(agentId, { path: f.path, line: 1, lines: 0, created: f.created }, false);
  }

  /** The reviewed state of a file of the agent's turn, as last read: the tabs the follow closes first. */
  reviewed(agentId: string, path: string): boolean {
    const f = this.views.get(agentId)?.files.find((x) => x.path === path);
    return !!f && ['reviewed', 'generated', 'refused', 'partlyRefused'].includes(f.state);
  }
}

export const follow = new Follow();
