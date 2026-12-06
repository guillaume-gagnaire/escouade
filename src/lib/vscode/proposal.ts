// La relecture en direct, LR-3 (ESC-55; docs/LIVE-REVIEW.md § 3.1, maquette design/live-review-2-3 A, `#suivi`): the
// followed agent's request to edit, read in the VS Code view before anything is written.
//
// - Each file of the request opens in VS Code's diff editor, the file now ↔ the content proposed, both served under a
//   scheme of their own, `escouade-proposed:` (read-only by nature): « Proposé · rien n'est écrit ». A patch on several
//   files (Codex) opens all its tabs together, the first in front.
// - On top of the text, the request in an amber band: « <agent> veut modifier ce fichier » (« 1 demande, 3 fichiers »),
//   « Refuser… » (its reason), « Accepter » (Ctrl+Entrée), which says « Accepter N blocs », or « Lui demander de refaire
//   sans ce bloc » for a harness that answers the whole request only.
// - Above each block, a line laid in the text (a view zone, its buttons an overlay widget at its top): « Bloc 2 sur 3 »,
//   « Inclus » / « Écarter »; a block left out is struck through.
// The answer is the follow's (`follow.accept`, `follow.refuse`): the same request as the conversation's card.

import { getService, ICodeEditorService, IEditorService } from '@codingame/monaco-vscode-api';
import * as vscode from 'vscode';
import { follow } from '../follow.svelte';
import { fInt } from '../format';
import { t } from '../i18n';
import { keyLabel } from '../platform';
import { app } from '../state.svelte';
import type { EditProposal, ProposedFile } from '../types';
import type { EscouadeFileSystem, Source } from './fs-provider';

/** The scheme of a request's files, now and proposed: read-only, held here. */
export const PROPOSED_SCHEME = 'escouade-proposed';

let fs: EscouadeFileSystem<vscode.Uri> | null = null;
const contents = new Map<string, string>();
const changed = new vscode.EventEmitter<vscode.Uri>();

type Side = 'now' | 'proposed';

/** The URI of the side `side` of the file `path` of the request `request`. */
export function proposedUri(file: vscode.Uri, request: string, path: string, side: Side): vscode.Uri {
  return file.with({ scheme: PROPOSED_SCHEME, query: new URLSearchParams({ request, path, side }).toString() });
}

/** The request, the file and the side a URI of the scheme names. */
export function proposedOf(uri: { query: string }): { request: string; path: string; side: Side } | null {
  const q = new URLSearchParams(uri.query);
  const request = q.get('request');
  const path = q.get('path');
  const side = q.get('side');
  return request && path && (side === 'now' || side === 'proposed') ? { request, path, side } : null;
}

const keyOf = (request: string, path: string, side: Side) => `${request}\n${path}\n${side}`;

const isProposedTab = (tab: vscode.Tab) => tab.input instanceof vscode.TabInputTextDiff && tab.input.modified.scheme === PROPOSED_SCHEME;

/** The request shown: its source in the view, its agent. */
let shown: { src: Source; agent: string; p: EditProposal } | null = null;

/** The provider of the scheme, and what keeps the decorations on the request's diff editors. */
export function followProposals(files: EscouadeFileSystem<vscode.Uri>) {
  fs = files;
  vscode.workspace.registerTextDocumentContentProvider(PROPOSED_SCHEME, {
    onDidChange: changed.event,
    provideTextDocumentContent: (u) => {
      const at = proposedOf(u);
      return at ? (contents.get(keyOf(at.request, at.path, at.side)) ?? '') : '';
    },
  });
  addSheet();
  vscode.window.tabGroups.onDidChangeTabs(() => {
    settle();
    void decorate();
  });
  vscode.window.onDidChangeActiveTextEditor(() => void decorate());
}

/** Whether a tab of the request is on screen: the bar says so. */
function settle() {
  let on = false;
  for (const g of vscode.window.tabGroups.all) for (const tab of g.tabs) if (tab.isActive && g.isActive && isProposedTab(tab)) on = true;
  follow.proposedShown = on;
}

/**
 * The request to edit `p` of `agent` (its source `src`) opened in the view: every file of it in a tab of its own, the
 * first in front (`background`: all behind, the tab on screen unmoved).
 */
export async function showProposal(src: Source, agent: string, p: EditProposal, background: boolean): Promise<void> {
  if (!fs) return;
  shown = { src, agent, p };
  const editors = await getService(IEditorService);
  const files = p.files.filter((f) => f.inside);
  // The last opened is in front: the first file opened last.
  for (let i = files.length - 1; i >= 0; i--) {
    const f = files[i];
    const file = fs.uriOf(src, f.path);
    if (!file) continue;
    const now = proposedUri(file, p.request, f.path, 'now');
    const proposed = proposedUri(file, p.request, f.path, 'proposed');
    contents.set(keyOf(p.request, f.path, 'now'), f.current);
    contents.set(keyOf(p.request, f.path, 'proposed'), f.proposed);
    changed.fire(now);
    changed.fire(proposed);
    await editors.openEditor({
      original: { resource: now as never },
      modified: { resource: proposed as never },
      label: f.path.split('/').pop() ?? f.path,
      description: t('editor.follow.proposed'),
      options: {
        pinned: true,
        preserveFocus: true,
        inactive: background || i > 0,
        revealIfOpened: true,
        selection: f.blocks[0] ? { startLineNumber: Math.max(1, f.blocks[0].newStart), startColumn: 1 } : undefined,
        selectionRevealType: 2,
      },
    });
  }
  settle();
  await decorate();
  // The diff editor gets its model a moment after it opens.
  setTimeout(() => void decorate(), 300);
}

/** The request answered or gone: its tabs closed, its decorations with them. */
export async function closeProposal(): Promise<void> {
  shown = null;
  for (const d of decors.values()) d.dispose();
  decors.clear();
  const tabs: vscode.Tab[] = [];
  for (const g of vscode.window.tabGroups.all) for (const tab of g.tabs) if (isProposedTab(tab)) tabs.push(tab);
  if (tabs.length) await vscode.window.tabGroups.close(tabs, true);
  contents.clear();
  settle();
}

/** The decisions changed: every decorated editor drawn again. */
export function redrawProposal() {
  for (const d of decors.values()) d.draw();
}

// ---------------------------------------------------------------------------------------------------------------------
// The band and the lines of the blocks, in the diff editors of the request.

interface ZoneAccessor {
  addZone(z: { afterLineNumber: number; heightInPx: number; domNode: HTMLElement; onDomNodeTop?: (top: number) => void }): string;
  removeZone(id: string): void;
  layoutZone(id: string): void;
}
interface ModifiedEditor {
  changeViewZones(f: (a: ZoneAccessor) => void): void;
  addOverlayWidget(w: { getId(): string; getDomNode(): HTMLElement; getPosition(): null }): void;
  removeOverlayWidget(w: { getId(): string }): void;
  createDecorationsCollection(d: unknown[]): { set(d: unknown[]): void; clear(): void };
  getLayoutInfo(): { width: number; verticalScrollbarWidth: number; minimap: { minimapWidth: number } };
  onDidLayoutChange(f: () => void): { dispose(): void };
  onKeyDown(f: (e: { ctrlKey: boolean; metaKey: boolean; browserEvent: KeyboardEvent; preventDefault(): void }) => void): {
    dispose(): void;
  };
  getModel(): { uri: { scheme: string; query: string; toString(): string } } | null;
}
interface DiffEditor {
  getModifiedEditor(): ModifiedEditor;
  getModel(): { modified: { uri: { scheme: string; query: string; toString(): string } } } | null;
}

interface Decor {
  key: string;
  draw(): void;
  dispose(): void;
}
/** The decorations laid, by diff editor (the same diff editor shows one file, then another). */
const decors = new Map<DiffEditor, Decor>();
let seq = 0;

const BAND_PX = 74;
const LINE_PX = 28;

async function decorate() {
  const editors = await getService(ICodeEditorService);
  const live = new Set<DiffEditor>();
  for (const raw of editors.listDiffEditors()) {
    const d = raw as unknown as DiffEditor;
    const uri = d.getModel()?.modified.uri;
    const at = uri && uri.scheme === PROPOSED_SCHEME ? proposedOf(uri) : null;
    const p = shown?.p;
    const file = at && p && at.request === p.request ? p.files.find((f) => f.path === at.path) : undefined;
    const key = file && p ? `${p.request}\n${file.path}` : '';
    const was = decors.get(d);
    if (was && was.key !== key) {
      was.dispose();
      decors.delete(d);
    }
    if (!file || !p) continue;
    live.add(d);
    if (decors.get(d)) {
      decors.get(d)!.draw();
      continue;
    }
    decors.set(d, lay(d, p, file, key));
  }
  for (const [d, decor] of decors)
    if (!live.has(d)) {
      decor.dispose();
      decors.delete(d);
    }
}

/** A button of the band or of a block's line. */
function button(label: string, testid: string, onclick: () => void, extra = ''): HTMLButtonElement {
  const b = document.createElement('button');
  b.type = 'button';
  b.className = `esc-prop-btn ${extra}`.trim();
  b.dataset.testid = testid;
  b.textContent = label;
  // The editor would take the press for a gesture in its text (its selection).
  b.addEventListener('mousedown', (e) => e.stopPropagation());
  b.addEventListener('click', (e) => {
    e.preventDefault();
    e.stopPropagation();
    onclick();
  });
  return b;
}

/** The band and the blocks' lines on the file `file` of the request `p`, in the diff editor `d`. */
function lay(d: DiffEditor, p: EditProposal, file: ProposedFile, key: string): Decor {
  const ed = d.getModifiedEditor();
  const id = `escouade.proposal.${++seq}`;
  const zones: string[] = [];
  const widgets: { getId(): string; getDomNode(): HTMLElement; getPosition(): null }[] = [];
  const subs: { dispose(): void }[] = [];
  const struck = ed.createDecorationsCollection([]);
  // Across the editor's width, its scrollbar and minimap left free: a narrow editor keeps its buttons in view.
  const place = (node: HTMLElement) => {
    const l = ed.getLayoutInfo();
    node.style.left = '8px';
    node.style.width = `${Math.max(160, l.width - l.verticalScrollbarWidth - l.minimap.minimapWidth - 16)}px`;
  };
  // The band's zone grows with the band when its row wraps.
  const bandZone = {
    afterLineNumber: 0,
    heightInPx: BAND_PX,
    domNode: document.createElement('div'),
    onDomNodeTop: (top: number) => (band.style.top = `${top}px`),
  };
  const fit = () => {
    const h = Math.max(BAND_PX, band.offsetHeight + 10);
    if (!zones[0] || Math.abs(h - bandZone.heightInPx) < 2) return;
    bandZone.heightInPx = h;
    ed.changeViewZones((acc) => acc.layoutZone(zones[0]));
  };
  const overlay = (node: HTMLElement, n: number) => {
    const w = { getId: () => `${id}.${n}`, getDomNode: () => node, getPosition: () => null };
    node.style.position = 'absolute';
    place(node);
    ed.addOverlayWidget(w);
    widgets.push(w);
    return w;
  };

  // The band, above the first line.
  const band = document.createElement('div');
  band.className = 'esc-prop-band';
  band.dataset.testid = 'proposal-band';
  band.setAttribute('role', 'group');
  overlay(band, 0);
  // The blocks' lines.
  const lines = file.blocks.map((b, i) => {
    const node = document.createElement('div');
    node.className = 'esc-prop-line';
    node.dataset.testid = 'proposal-block';
    node.dataset.block = b.id;
    node.dataset.index = String(i + 1);
    overlay(node, i + 1);
    return node;
  });
  ed.changeViewZones((acc) => {
    zones.push(acc.addZone(bandZone));
    file.blocks.forEach((b, i) => {
      zones.push(
        acc.addZone({
          afterLineNumber: Math.max(0, b.newStart - 1),
          heightInPx: LINE_PX,
          domNode: document.createElement('div'),
          onDomNodeTop: (top) => (lines[i].style.top = `${top}px`),
        }),
      );
    });
  });
  subs.push(
    ed.onDidLayoutChange(() => {
      place(band);
      for (const l of lines) place(l);
      fit();
    }),
    // Ctrl+Entrée accepts, from the request's text.
    ed.onKeyDown((e) => {
      if ((e.ctrlKey || e.metaKey) && e.browserEvent.key === 'Enter') {
        e.preventDefault();
        void follow.accept().catch((err) => app.toast(String(err), 'error'));
      }
    }),
  );

  const draw = () => {
    const name = app.agents[shown?.agent ?? '']?.name ?? '';
    const { total, out } = follow.counts;
    const kept = total - out;
    const many = p.files.length > 1;
    band.replaceChildren();
    band.classList.toggle('busy', follow.answering);
    const head = document.createElement('div');
    head.className = 'esc-prop-head';
    const title = document.createElement('b');
    title.textContent = t('editor.follow.wants', { name });
    head.append(title);
    if (many) {
      const n = document.createElement('span');
      n.className = 'esc-prop-many';
      n.dataset.testid = 'proposal-many';
      n.textContent = t('editor.follow.wantsMany', { n: fInt(p.files.length) });
      head.append(n);
    }
    band.append(head);
    const row = document.createElement('div');
    row.className = 'esc-prop-row';
    if (follow.refusing) {
      const reason = document.createElement('input');
      reason.className = 'esc-prop-reason';
      reason.dataset.testid = 'proposal-reason';
      reason.placeholder = t('editor.follow.refuseReason');
      reason.value = follow.reason;
      reason.addEventListener('mousedown', (e) => e.stopPropagation());
      reason.addEventListener('input', () => (follow.reason = reason.value));
      reason.addEventListener('keydown', (e) => {
        // Its keys are its own, not the editor's.
        e.stopPropagation();
        if (e.key === 'Enter') void follow.refuse().catch((err) => app.toast(String(err), 'error'));
        if (e.key === 'Escape') follow.setRefusing(false);
      });
      row.append(
        reason,
        button(
          t('editor.follow.refuseSend'),
          'proposal-refuse-send',
          () => void follow.refuse().catch((e) => app.toast(String(e), 'error')),
          'danger',
        ),
        button(t('editor.follow.refuseCancel'), 'proposal-refuse-cancel', () => follow.setRefusing(false)),
      );
      band.append(row);
      setTimeout(() => reason.focus(), 0);
    } else {
      const said = document.createElement('span');
      said.className = 'esc-prop-said';
      said.dataset.testid = 'proposal-said';
      if (out && kept === 0) said.textContent = t('editor.follow.allOut');
      else if (out && p.partial) said.textContent = t('editor.follow.toldPartial', { count: out });
      else if (out) said.textContent = t('editor.follow.toldRedo');
      const label =
        out && kept === 0
          ? t('editor.follow.refuse')
          : out && !p.partial
            ? t('editor.follow.redo', { count: out })
            : out
              ? t('editor.follow.acceptBlocks', { count: kept, n: fInt(kept) })
              : t('editor.follow.accept');
      const accept = button(
        label,
        'proposal-accept',
        () => {
          if (out && kept === 0) follow.setRefusing(true);
          else void follow.accept().catch((e) => app.toast(String(e), 'error'));
        },
        'primary',
      );
      if (!(out && kept === 0)) {
        const k = document.createElement('kbd');
        k.textContent = keyLabel('Ctrl+Enter');
        accept.append(k);
      }
      accept.disabled = follow.answering;
      const refuse = button(t('editor.follow.refuse'), 'proposal-refuse', () => follow.setRefusing(true));
      refuse.disabled = follow.answering;
      if (out) row.append(said);
      if (out) {
        // Why, told with the blocks left out (optional).
        const why = document.createElement('input');
        why.className = 'esc-prop-reason small';
        why.dataset.testid = 'proposal-why';
        why.placeholder = t('editor.follow.refuseReason');
        why.value = follow.reason;
        why.addEventListener('mousedown', (e) => e.stopPropagation());
        why.addEventListener('input', () => (follow.reason = why.value));
        why.addEventListener('keydown', (e) => {
          e.stopPropagation();
          if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) void follow.accept().catch((err) => app.toast(String(err), 'error'));
        });
        band.append(row);
        const whyRow = document.createElement('div');
        whyRow.className = 'esc-prop-row';
        whyRow.append(why);
        band.append(whyRow);
      }
      const acts = document.createElement('div');
      acts.className = 'esc-prop-row esc-prop-acts';
      acts.append(refuse, accept);
      band.append(acts);
    }
    // Each block: included or left out.
    const struckLines: unknown[] = [];
    file.blocks.forEach((b, i) => {
      const node = lines[i];
      const isOut = follow.isDropped(file.path, b.id);
      node.replaceChildren();
      node.classList.toggle('out', isOut);
      node.dataset.state = isOut ? 'out' : 'in';
      const lbl = document.createElement('span');
      lbl.className = 'esc-prop-lbl';
      lbl.textContent = t('editor.follow.block', { i: fInt(i + 1), n: fInt(file.blocks.length) });
      const inc = button(t('editor.follow.included'), 'proposal-include', () => follow.setDropped(file.path, b.id, false), 'seg');
      inc.setAttribute('aria-pressed', String(!isOut));
      const lo = button(
        isOut ? t('editor.follow.leftOut') : t('editor.follow.leaveOut'),
        'proposal-leave-out',
        () => follow.setDropped(file.path, b.id, true),
        'seg',
      );
      lo.setAttribute('aria-pressed', String(isOut));
      inc.disabled = lo.disabled = follow.answering;
      node.append(lbl, inc, lo);
      if (isOut && b.newLines > 0)
        struckLines.push({
          range: { startLineNumber: b.newStart, startColumn: 1, endLineNumber: b.newStart + b.newLines - 1, endColumn: 1 },
          options: {
            isWholeLine: true,
            className: 'esc-prop-struck',
            inlineClassName: 'esc-prop-struck-text',
            description: 'escouade-proposal',
          },
        });
    });
    struck.set(struckLines);
    fit();
  };
  draw();
  return {
    key,
    draw,
    dispose() {
      for (const s of subs) s.dispose();
      struck.clear();
      ed.changeViewZones((acc) => {
        for (const z of zones) acc.removeZone(z);
      });
      for (const w of widgets) ed.removeOverlayWidget(w);
    },
  };
}

/** The look of the band and of the blocks' lines (the app's tokens: amber while the agent waits). */
function addSheet() {
  const sheet = document.createElement('style');
  sheet.textContent = `
.vscode-host .esc-prop-band { box-sizing: border-box; z-index: 5; padding: 8px 12px; border-radius: 8px; display: grid; gap: 6px;
  background: var(--wait-bg, rgba(240, 170, 40, 0.12)); box-shadow: inset 0 0 0 1px var(--wait-line, rgba(240, 170, 40, 0.5));
  color: var(--fg, inherit); font: 12.5px/1.35 var(--font, system-ui), sans-serif; }
.vscode-host .esc-prop-band.busy { opacity: 0.7; }
.vscode-host .esc-prop-head { display: flex; gap: 10px; align-items: baseline; min-width: 0; }
.vscode-host .esc-prop-head b { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.vscode-host .esc-prop-many { color: var(--wait, #d29922); white-space: nowrap; }
.vscode-host .esc-prop-row { display: flex; flex-wrap: wrap; gap: 6px 8px; align-items: center; min-width: 0; }
.vscode-host .esc-prop-acts { justify-content: flex-end; }
.vscode-host .esc-prop-said { flex: 1 1 100%; min-width: 0; color: var(--soft, inherit); }
.vscode-host .esc-prop-reason { flex: 1; min-width: 80px; height: 24px; padding: 0 8px; border-radius: 6px; border: 0;
  background: var(--bg, transparent); color: inherit; box-shadow: inset 0 0 0 1px var(--line-2, rgba(128,128,128,.4)); font: inherit; }
.vscode-host .esc-prop-reason.small { flex: 1 1 100%; }
.vscode-host .esc-prop-btn { min-height: 24px; max-width: 100%; padding: 2px 10px; text-align: start; border-radius: 6px; border: 0; cursor: pointer; font: inherit;
  display: inline-flex; gap: 6px; align-items: center; background: rgba(var(--fg-rgb, 128,128,128), 0.08); color: inherit; }
.vscode-host .esc-prop-btn:disabled { cursor: default; opacity: 0.6; }
.vscode-host .esc-prop-btn.primary { background: var(--wait, #d29922); color: var(--on-wait, #1b1300); font-weight: 600; }
.vscode-host .esc-prop-btn.danger { color: var(--del, #f85149); }
.vscode-host .esc-prop-btn kbd { font: 11px var(--mono, monospace); opacity: 0.75; }
.vscode-host .esc-prop-line { box-sizing: border-box; z-index: 4; height: 24px; margin-top: 2px; padding: 0 8px; display: flex; gap: 6px;
  align-items: center; border-radius: 6px; font: 12px/1 var(--font, system-ui), sans-serif; color: var(--soft, inherit);
  background: rgba(var(--fg-rgb, 128,128,128), 0.05); }
.vscode-host .esc-prop-line .esc-prop-lbl { margin-right: auto; }
.vscode-host .esc-prop-line .esc-prop-btn { min-height: 20px; padding: 0 8px; white-space: nowrap; background: transparent; }
.vscode-host .esc-prop-line .esc-prop-btn[aria-pressed='true'] { background: rgba(var(--fg-rgb, 128,128,128), 0.14); color: var(--fg, inherit); }
.vscode-host .esc-prop-line.out { background: color-mix(in oklch, var(--del, #f85149) 12%, transparent); }
.vscode-host .esc-prop-line.out .esc-prop-btn[aria-pressed='true'] { color: var(--del, #f85149); }
.vscode-host .esc-prop-struck { opacity: 0.55; }
.vscode-host .esc-prop-struck-text { text-decoration: line-through; }
`;
  document.head.append(sheet);
}
