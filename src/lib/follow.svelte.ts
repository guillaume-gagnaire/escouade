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

import { api } from './ipc';
import { lastOfTurn, lastWrite, shownAt, startCame, type Shown } from './follow';
import type { TurnView } from './types';

/** What shows a file of the turn in the workbench (`vscode/turn.ts`, through the VS Code view). */
export interface FollowDriver {
  /** Opens `w` of the agent's turn in its tab; `background`: without showing it (paused). */
  show(agentId: string, w: Shown, background: boolean): Promise<void>;
}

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

  driver: FollowDriver | null = null;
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
    this.paused = false;
    this.since = 0;
    this.done = false;
    if (!agentId) return;
    void this.read(agentId, true);
  }

  /** The workbench lent again (the view drawn): the file asked for meanwhile, else the followed agent's last change, unless paused. */
  reshow() {
    const asked = this.asked;
    if (asked && this.driver) {
      this.asked = null;
      void this.driver.show(asked.agent, asked.w, false);
      return;
    }
    if (this.agent && !this.paused) void this.read(this.agent, true);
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

  /** The reviewed state of a file of the agent's turn, as last read: the tabs the follow closes first. */
  reviewed(agentId: string, path: string): boolean {
    const f = this.views.get(agentId)?.files.find((x) => x.path === path);
    return !!f && ['reviewed', 'generated', 'refused', 'partlyRefused'].includes(f.state);
  }
}

export const follow = new Follow();
