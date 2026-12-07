// La relecture en direct, LR-2 (ESC-54; docs/LIVE-REVIEW.md § 2): the diff of an agent's turn in the VS Code view.
//
// - The start of the turn of a file is served under a scheme of its own, `escouade-turn:` (beside `escouade-base:`),
//   read-only by nature, by the core (`review_start`): its URI is the file's, with the agent and the path in its query.
// - A file written opens in VS Code's diff editor, start of the turn ↔ the file, in a tab of its own (pinned: never a
//   preview), at the first block of the last call brought near the top, its lines lit a moment (nothing with
//   prefers-reduced-motion). Inline by default; side by side as the project chose (`follow.sideBySide`).
// - The follow's tabs (LR3): eight at most (`tabsToClose`), a tab opened while paused marked « pas encore vu » (a dot by
//   the letter of its file) until it shows.

import { getService, ICodeEditorService, IEditorService } from '@codingame/monaco-vscode-api';
import * as vscode from 'vscode';
import { follow } from '../follow.svelte';
import { tabsToClose, type FollowTab, type Shown } from '../follow';
import { t } from '../i18n';
import { api } from '../ipc';
import { keepPlace, letGo } from './anchor';
import type { EscouadeFileSystem, Source } from './fs-provider';

/** The scheme of the starts of the turns: read-only, served by the core. */
export const TURN_SCHEME = 'escouade-turn';

/** The badge of a tab the follow opened and that never showed. */
export const UNSEEN = '●';

let fs: EscouadeFileSystem<vscode.Uri> | null = null;
const starts = new vscode.EventEmitter<vscode.Uri>();
const decorated = new vscode.EventEmitter<vscode.Uri[]>();

/** A tab the follow opened: when, whether it showed, whose and which file. */
interface Opened {
  order: number;
  seen: boolean;
  agent: string;
  path: string;
  uri: vscode.Uri;
}
const opened = new Map<string, Opened>();
let order = 0;

/** The URI of the start of the turn of `file` (`rel` of the agent's turn). */
export function turnUri(file: vscode.Uri, agent: string, rel: string): vscode.Uri {
  return file.with({ scheme: TURN_SCHEME, query: new URLSearchParams({ agent, path: rel }).toString() });
}

/** The agent and the path a URI of the scheme names. */
export function turnOf(uri: { query: string }): { agent: string; path: string } | null {
  const q = new URLSearchParams(uri.query);
  const agent = q.get('agent');
  const path = q.get('path');
  return agent && path ? { agent, path } : null;
}

const isTurnTab = (tab: vscode.Tab) => tab.input instanceof vscode.TabInputTextDiff && tab.input.original.scheme === TURN_SCHEME;
const keyOfTab = (tab: vscode.Tab) => (tab.input instanceof vscode.TabInputTextDiff ? tab.input.modified.toString() : '');

/** The diff of the turns followed: the provider of the starts, the marks of the tabs, the sides of the diff editors. */
export function followTurns(files: EscouadeFileSystem<vscode.Uri>) {
  fs = files;
  vscode.workspace.registerTextDocumentContentProvider(TURN_SCHEME, {
    onDidChange: starts.event,
    provideTextDocumentContent: async (u) => {
      const at = turnOf(u);
      if (!at) return '';
      return (await api.reviewStart(at.agent, at.path).catch(() => null)) ?? '';
    },
  });
  vscode.window.registerFileDecorationProvider({
    onDidChangeFileDecorations: decorated.event,
    provideFileDecoration: (u) => {
      const o = opened.get(u.toString());
      // No colour: the letter's (A, M) stays.
      return o && !o.seen ? new vscode.FileDecoration(UNSEEN, t('editor.follow.unseen')) : undefined;
    },
  });
  vscode.window.tabGroups.onDidChangeTabs(() => {
    settleTabs();
    void applySides();
  });
  vscode.window.onDidChangeActiveTextEditor(() => void applySides());
}

/** The tabs closed by the user forgotten, the tab on screen seen, the turn shown told to the bar. */
function settleTabs() {
  const open = new Set<string>();
  const seen: vscode.Uri[] = [];
  let shown: typeof follow.shown = null;
  for (const g of vscode.window.tabGroups.all)
    for (const tab of g.tabs) {
      if (!isTurnTab(tab)) continue;
      const key = keyOfTab(tab);
      open.add(key);
      const o = opened.get(key);
      if (o && tab.isActive && g.isActive) {
        if (!o.seen) {
          o.seen = true;
          seen.push(o.uri);
        }
      }
      if (tab.isActive && g.isActive && tab.input instanceof vscode.TabInputTextDiff) {
        const at = turnOf(tab.input.original);
        const src = fs?.sourceOf(tab.input.modified);
        if (at && src) shown = { agent: at.agent, projectId: src.source.projectId, path: at.path };
      }
    }
  for (const key of [...opened.keys()]) if (!open.has(key)) opened.delete(key);
  follow.shown = shown;
  if (seen.length) decorated.fire(seen);
}

/** Whether a diff editor shows a turn, and side by side or inline as its project chose; the others as VS Code's setting says. */
async function applySides() {
  const editors = await getService(ICodeEditorService);
  const usual = vscode.workspace.getConfiguration('diffEditor').get<boolean>('renderSideBySide', true);
  for (const d of editors.listDiffEditors()) {
    const m = d.getModel();
    if (!m) continue;
    const turn = m.original.uri.scheme === TURN_SCHEME;
    const src = turn ? fs?.sourceOf(m.modified.uri as unknown as vscode.Uri) : null;
    const want = turn ? !!(src && follow.sideBySide[src.source.projectId]) : usual;
    d.updateOptions({ renderSideBySide: want });
    // LR-6: a write of the agent during the review keeps the place read, anchored on its text.
    if (turn) keepPlace(d.getModifiedEditor() as unknown as Parameters<typeof keepPlace>[0]);
  }
}

/** The project's choice of sides changed: laid on the diffs of its turns. */
export const relaySides = () => void applySides();

const still = matchMedia('(prefers-reduced-motion: reduce)');

/** How long the lines just written stay lit. */
const LIT_MS = 1200;

/**
 * The file `w` of the agent's turn (in the source `src`) in the diff editor of the turn, in its tab: brought to the front
 * at the first block of the last call (`background`: opened behind, the tab on screen unmoved, « pas encore vu »).
 */
export async function showTurn(src: Source, agent: string, w: Shown, background: boolean): Promise<void> {
  const file = fs?.uriOf(src, w.path);
  if (!file) return;
  const start = turnUri(file, agent, w.path);
  // A new turn has a new start: read again.
  starts.fire(start);
  const key = file.toString();
  const was = opened.get(key);
  // Written again while paused: a change not seen yet.
  opened.set(key, { order: was?.order ?? ++order, seen: !background, agent, path: w.path, uri: file });
  decorated.fire([file]);
  const editors = await getService(IEditorService);
  const name = w.path.split('/').pop() ?? w.path;
  // Paused, a tab already open is not moved (LR-6: the place read stays, anchored on its text).
  const stay = background && was !== undefined;
  const pane = await editors.openEditor({
    original: { resource: start as never },
    modified: { resource: file as never },
    label: name,
    description: t('editor.follow.turnStart'),
    options: {
      pinned: true,
      preserveFocus: true,
      inactive: background,
      revealIfOpened: true,
      ...(stay
        ? {}
        : {
            selection: { startLineNumber: w.line, startColumn: 1 },
            // TextEditorSelectionRevealType.NearTop: the block near the top of the editor, not in its middle.
            selectionRevealType: 2,
          }),
    },
  });
  await applySides();
  if (!background) {
    reveal(pane?.getControl(), w.line);
    if (w.lines > 0 && !still.matches) light(pane?.getControl(), w.line, w.lines);
  }
  await closeOver();
}

type Modified = {
  setSelection: (r: unknown) => void;
  revealLineNearTop: (line: number, scrollType?: number) => void;
};
type Diff = { getModifiedEditor?: () => Modified; onDidUpdateDiff?: (f: () => void) => { dispose: () => void } };

/**
 * The block brought near the top of the file's side: at once, and again once the diff is computed (the start of the
 * turn is read after the editor opens, and the diff editor moves to its first change then), unless the hand was taken.
 */
function reveal(control: unknown, line: number) {
  // The diff editor is the same from a file to the next: the wait of the one shown before goes.
  revealing?.dispose();
  revealing = undefined;
  const diff = control as Diff | undefined;
  const ed = diff?.getModifiedEditor?.();
  if (!ed) return;
  const go = () => {
    // The place held (LR-6) lets go: the follow shows the block written.
    letGo(ed);
    ed.setSelection({ startLineNumber: line, startColumn: 1, endLineNumber: line, endColumn: 1 });
    // ScrollType.Immediate.
    ed.revealLineNearTop(line, 1);
  };
  go();
  const sub = diff?.onDidUpdateDiff?.(() => {
    sub?.dispose();
    if (revealing === sub) revealing = undefined;
    if (!follow.paused) go();
  });
  revealing = sub;
  setTimeout(() => {
    sub?.dispose();
    if (revealing === sub) revealing = undefined;
  }, 3000);
}

/** The wait of the last block revealed for its diff to be computed. */
let revealing: { dispose: () => void } | undefined;

/** The lines just written, lit a moment in the file's side of the diff. */
function light(control: unknown, line: number, lines: number) {
  const diff = control as
    { getModifiedEditor?: () => { createDecorationsCollection: (d: unknown[]) => { clear: () => void } } } | undefined;
  const ed = diff?.getModifiedEditor?.();
  if (!ed) return;
  const lit = ed.createDecorationsCollection([
    {
      range: { startLineNumber: line, startColumn: 1, endLineNumber: line + lines - 1, endColumn: 1 },
      options: { isWholeLine: true, className: 'escouade-follow-lit', description: 'escouade-follow-lit' },
    },
  ]);
  setTimeout(() => lit.clear(), LIT_MS);
}

/** The follow's tabs past eight closed (LR3), never the user's, a pinned, a modified or the one on screen. */
async function closeOver() {
  const mine: { tab: vscode.Tab; info: FollowTab }[] = [];
  for (const g of vscode.window.tabGroups.all)
    for (const tab of g.tabs) {
      if (!isTurnTab(tab)) continue;
      const o = opened.get(keyOfTab(tab));
      if (!o) continue;
      mine.push({
        tab,
        info: {
          key: keyOfTab(tab),
          order: o.order,
          pinned: tab.isPinned,
          dirty: tab.isDirty,
          reviewed: follow.reviewed(o.agent, o.path),
          seen: o.seen,
          active: tab.isActive,
        },
      });
    }
  const close = new Set(tabsToClose(mine.map((m) => m.info)));
  const tabs = mine.filter((m) => close.has(m.info.key)).map((m) => m.tab);
  if (tabs.length) await vscode.window.tabGroups.close(tabs, true);
}

/** The follow's tabs open now, oldest first (the e2e read them). */
export const followTabs = () =>
  [...opened.values()].sort((a, b) => a.order - b.order).map((o) => ({ path: o.path, seen: o.seen, agent: o.agent }));
