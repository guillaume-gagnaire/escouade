// La relecture en direct, LR-4 (ESC-56; docs/LIVE-REVIEW.md § 3.2 to 3.4): after a write, a block of the turn kept or
// refused. Without monaco: the editor's decisions (`vscode/decisions.ts`) and « Refuser le fichier… » call it.
//
// - « Garder » marks the block reviewed: nothing changes on the disk (`review_keep`).
// - « Refuser et le lui dire » undoes the block on the disk (`review_refuse`, against the hash the editor showed: else
//   « Le bloc a changé depuis : relis-le », the block to review again), then puts the note in the agent's outbox, the
//   refusals of a file in one note while it is held (`holdReview`).
// - « Annuler » (the notification of 10 s, Ctrl+Z in the editor while the note is held) puts the block back and takes
//   the refusal out of its note; once the note went, the agent is told the block is back.
// - The reviews of the agents whose turn the editor shows, read again at each `review` event.
// - LR-5 (ESC-57; § 4): a file opened in the review (the list, ‹ ›, a chip of the block « Travail », « Valider »), the
//   follow turned on; « Tout garder » keeps every file at the hash shown and accepts the writes the agent waits on.

import { follow } from './follow.svelte';
import { errorText } from './refusal';
import { t } from './i18n';
import { api } from './ipc';
import { heldRefusal, holdReview, withdrawRefusal, type HeldRefusal } from './outbox.svelte';
import { app } from './state.svelte';
import type { NotePart, ReviewBlock, ReviewFile, TurnView } from './types';
import { expectedOf, step, writeRequests } from './turnreview';

/** How long « Annuler » shows (the core puts back for 10 s). */
export const UNDO_SHOWN_MS = 10_000;

/** The note's part of a refusal: the lines the agent's block had in the file, what it took out and wrote. */
export function partOf(f: ReviewFile, block: ReviewBlock | 'file', reason: string): NotePart {
  if (block === 'file') return { kind: 'file', from: 0, to: 0, old: '', new: '', reason, created: f.created };
  const gone = block.lines.filter((l) => l.startsWith('-')).map((l) => l.slice(1));
  const written = block.lines.filter((l) => l.startsWith('+')).map((l) => l.slice(1));
  return {
    kind: 'block',
    from: block.newStart,
    to: block.newStart + block.newLines - 1,
    old: gone.join('\n'),
    new: written.join('\n'),
    reason,
    created: false,
  };
}

/** The file's name, for the notifications. */
const nameOf = (path: string) => path.split('/').pop() ?? path;

class Reviewing {
  /** The review of each agent watched (a diff of its turn in the editor), as last read. */
  views = $state<Record<string, TurnView>>({});
  /** The decisions being sent, by `<agent>\n<path>\n<block>`: their buttons wait. */
  busy = $state<Record<string, true>>({});
  /** The refusals of each agent, newest last: what « Annuler » and Ctrl+Z put back. */
  private refusals = new Map<string, { file: string; block: string; refusal: HeldRefusal }[]>();
  private watched = new Map<string, number>();
  private listeners = new Set<(agentId: string) => void>();

  /** The editor shows a diff of `agentId`'s turn: its review read, and read again at each `review` event. */
  watch(agentId: string): () => void {
    this.watched.set(agentId, (this.watched.get(agentId) ?? 0) + 1);
    if (!this.views[agentId]) void this.read(agentId);
    return () => {
      const n = (this.watched.get(agentId) ?? 1) - 1;
      if (n > 0) this.watched.set(agentId, n);
      else this.watched.delete(agentId);
    };
  }

  /** Called with the agent whose review changed. */
  onChange(f: (agentId: string) => void): () => void {
    this.listeners.add(f);
    return () => this.listeners.delete(f);
  }

  /** A `review` event (LR-1). */
  told(agentId: string) {
    if (this.watched.has(agentId) || this.views[agentId]) void this.read(agentId);
  }

  forget(agentId: string) {
    delete this.views[agentId];
    this.refusals.delete(agentId);
    this.watched.delete(agentId);
  }

  async read(agentId: string) {
    try {
      // Nothing to read (a backend that answers no turn): nothing shown.
      const view = await api.reviewTurn(agentId);
      if (view) this.set(view);
    } catch (e) {
      console.warn('[review]', e);
    }
  }

  private set(view: TurnView) {
    this.views[view.agent] = view;
    for (const f of this.listeners) f(view.agent);
  }

  fileOf(agentId: string, path: string): ReviewFile | undefined {
    return this.views[agentId]?.files.find((f) => f.path === path);
  }

  /** « Garder »: the block reviewed (`'all'`: the whole file). */
  async keep(agentId: string, path: string, block: string) {
    const key = `${agentId}\n${path}\n${block}`;
    if (this.busy[key]) return;
    this.busy[key] = true;
    try {
      this.set(await api.reviewKeep(agentId, path, block));
    } catch (e) {
      app.toast(errorText(e), 'error');
      void this.read(agentId);
    } finally {
      delete this.busy[key];
    }
  }

  /**
   * « Refuser et le lui dire »: the block (or the whole file) undone on the disk against the hash the editor showed,
   * then its note in the agent's outbox and « Annuler » for 10 s. False when the core refused it (the block changed
   * since: to review again).
   */
  async refuse(agentId: string, f: ReviewFile, block: ReviewBlock | 'file', reason: string): Promise<boolean> {
    const agent = app.agents[agentId];
    if (!agent) return false;
    const id = block === 'file' ? 'file' : block.id;
    const key = `${agentId}\n${f.path}\n${id}`;
    if (this.busy[key]) return false;
    this.busy[key] = true;
    try {
      const r = await api.reviewRefuse(agentId, f.path, id, f.hash ?? '');
      this.set(r.turn);
      const held: HeldRefusal = { part: partOf(f, block, reason.trim()), undo: r.undo, until: r.until };
      const list = this.refusals.get(agentId) ?? [];
      list.push({ file: f.path, block: id, refusal: held });
      this.refusals.set(agentId, list);
      try {
        await holdReview(agent, f.path, held);
      } catch (e) {
        // The note could not be written: the block put back, nothing is left unsaid.
        await api
          .reviewUndo(agentId, r.undo)
          .then((v) => this.set(v))
          .catch(() => {});
        app.toast(errorText(e), 'error');
        return false;
      }
      const name = nameOf(f.path);
      app.toast(
        t(block === 'file' ? 'editor.review.fileRefused' : 'editor.review.blockRefused', { file: name }),
        'info',
        { label: t('editor.review.undo'), onClick: () => void this.undo(agentId, r.undo) },
        Math.max(1000, Math.min(UNDO_SHOWN_MS, r.until - Date.now())),
      );
      return true;
    } catch (e) {
      app.toast(errorText(e), 'error');
      void this.read(agentId);
      return false;
    } finally {
      delete this.busy[key];
    }
  }

  /** « Annuler »: the refusal `undo` put back on the disk and taken out of its note; once the note went, the agent is told. */
  async undo(agentId: string, undo: string): Promise<boolean> {
    const list = this.refusals.get(agentId) ?? [];
    const at = list.findIndex((x) => x.refusal.undo === undo);
    try {
      this.set(await api.reviewUndo(agentId, undo));
    } catch (e) {
      app.toast(errorText(e), 'error');
      return false;
    }
    const done = at >= 0 ? list.splice(at, 1)[0] : null;
    if (await withdrawRefusal(agentId, undo)) return true;
    // The note went: the agent hears its block is back.
    const agent = app.agents[agentId];
    if (done && agent) {
      const part: NotePart = { ...done.refusal.part, kind: 'putBack', reason: '' };
      await holdReview(agent, done.file, { part, undo: '', until: 0 }).catch((e) => app.toast(errorText(e), 'error'));
    }
    return true;
  }

  /**
   * A file of the agent's turn opened in the review: the follow turned on (the editor beside its conversation), the
   * file at its first block to review (LR-5).
   */
  open(agentId: string, path: string) {
    if (!app.agents[agentId]) return;
    app.liveReview(agentId, true);
    void follow.open(agentId, path);
  }

  /** ‹ (`-1`) or › (`1`): the next file to review of the agent's turn, from the one shown. */
  async step(agentId: string, dir: 1 | -1) {
    const view = this.views[agentId] ?? (await this.read(agentId), this.views[agentId]);
    const current = follow.shown?.agent === agentId ? follow.shown.path : null;
    const path = step(view, current, dir);
    if (path) void follow.open(agentId, path);
  }

  /** The requests to write a file the agent waits on: « Tout accepter (2 demandes) ». */
  asks(agentId: string): number {
    return writeRequests(app.agents[agentId]?.requests).length;
  }

  /**
   * « Tout garder »: the writes the agent waits on accepted (the button said how many), then every file of its turn
   * kept at the hash the window showed (nothing changes on the disk); a file written since stays to review, and the
   * toast says so.
   */
  async keepAll(agentId: string) {
    const key = `${agentId}
*
all`;
    if (this.busy[key]) return;
    this.busy[key] = true;
    try {
      // What the window shows, taken before the writes accepted land: a file they write is never kept unseen.
      const expected = expectedOf(this.views[agentId] ?? (await api.reviewTurn(agentId)));
      let accepted = 0;
      for (const r of writeRequests(app.agents[agentId]?.requests)) {
        await api.answerPermission(agentId, r.id, 'allow');
        accepted++;
      }
      const done = await api.reviewKeepAll(agentId, expected);
      this.set(done.turn);
      const parts = [done.kept ? t('editor.turnList.keptFiles', { count: done.kept }) : t('editor.turnList.keptNone')];
      if (accepted) parts.push(t('editor.turnList.acceptedAsks', { count: accepted }));
      if (done.left.length) parts.push(t('editor.turnList.left', { count: done.left.length }));
      app.toast(parts.join(' · '), done.left.length ? 'info' : 'ok');
    } catch (e) {
      app.toast(errorText(e), 'error');
      void this.read(agentId);
    } finally {
      delete this.busy[key];
    }
  }

  /** What « Annuler » takes for the refused block `block` of `path`, while the core can put it back. */
  undoOf(agentId: string, path: string, block: string): string | null {
    const list = this.refusals.get(agentId) ?? [];
    for (let i = list.length - 1; i >= 0; i--) {
      const x = list[i];
      if (x.file === path && x.block === block && x.refusal.until >= Date.now()) return x.refusal.undo;
    }
    return null;
  }

  /** Ctrl+Z in the editor: the last refusal of `agentId` whose note is still held, put back. False when there is none. */
  undoLast(agentId: string): boolean {
    const list = this.refusals.get(agentId) ?? [];
    for (let i = list.length - 1; i >= 0; i--) {
      const { undo, until } = list[i].refusal;
      if (until < Date.now() && !list[i].refusal.part.created) continue;
      if (!heldRefusal(agentId, undo)) continue;
      void this.undo(agentId, undo);
      return true;
    }
    return false;
  }
}

export const reviewing = new Reviewing();
follow.onTold((agentId) => reviewing.told(agentId));
app.onAgentRemoved((agentId) => reviewing.forget(agentId));
