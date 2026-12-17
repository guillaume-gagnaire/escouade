// La relecture en direct, LR-4 (ESC-56; docs/LIVE-REVIEW.md § 3.2 to 3.4, maquette `#refus`, direction A « Dans le
// texte »): the decisions on the blocks written, in the diff of the turn (`turn.ts`).
//
// - Above each block, a line laid in the text (a view zone of VS Code): « Bloc 2 sur 3 », its state, « Garder »,
//   « Refuser… ». « Refuser… » opens the reason under the block; « Refuser et le lui dire » (Ctrl+Entrée) undoes it on
//   the disk and puts the note in the agent's outbox (`reviewing.svelte.ts`).
// - A refused block keeps its line, « Refusé » and « Annuler » while the core can put it back.
// - « Refuser le fichier… », in the menu of the tab and the palette: the file back to its start, a new one deleted.
// - Ctrl+Z in the editor while the note of a refusal is held puts the last one back.
// The lines follow each `review` event and each diff computed again: a block the agent changed after the decision
// comes back « à relire » (its id is what it changes).

import { getService, ICodeEditorService } from '@codingame/monaco-vscode-api';
import * as vscode from 'vscode';
import { t } from '../i18n';
import { IS_MAC, keyLabel } from '../platform';
import { reviewing } from '../reviewing.svelte';
import { fInt } from '../format';
import type { ReviewBlock, ReviewFile } from '../types';
import { letGo } from './anchor';
import { TURN_SCHEME, turnOf } from './turn';

type Zone = {
  afterLineNumber: number;
  heightInPx: number;
  domNode: HTMLElement;
  ordinal?: number;
  showInHiddenAreas?: boolean;
};
type ZoneAccessor = { addZone(z: Zone): string; removeZone(id: string): void };
type CodeEditor = {
  changeViewZones(f: (a: ZoneAccessor) => void): void;
  getOption?(id: number): unknown;
  revealLinesInCenterIfOutsideViewport?(start: number, end: number): void;
};
type DiffEditor = {
  getModel(): { original: { uri: { scheme: string; query: string } }; modified: { uri: unknown } } | null;
  getModifiedEditor(): CodeEditor;
  getOriginalEditor(): CodeEditor;
  onDidUpdateDiff(f: () => void): { dispose(): void };
  onDidChangeModel(f: () => void): { dispose(): void };
  onDidDispose(f: () => void): { dispose(): void };
  renderSideBySide?: boolean;
  getContainerDomNode?(): HTMLElement;
};

/** The heights of the lines laid in the text. */
const BAR_PX = 28;
const FORM_PX = 116;

/** The diff editors that show a turn, and what is laid in them. */
interface Laid {
  agent: string;
  path: string;
  zones: string[];
  original: string[];
  unwatch: () => void;
}
const laid = new Map<DiffEditor, Laid>();
/**
 * The block whose reason is open, by `<agent>\n<path>`, with what was typed (kept across a redraw) and the file's hash
 * when « Refuser… » was pressed: what the user decided on. The agent writing the file since, the refusal is refused
 * (« Le bloc a changé depuis : relis-le »), the reason kept for a second look.
 */
const forms = new Map<string, { block: string; text: string; hash: string | null; reveal?: boolean }>();

const keyOf = (agent: string, path: string) => `${agent}\n${path}`;

/** LR-6 (§ 5): a block of more lines than this is folded, « 612 lignes ajoutées · Déplier ». */
export const FOLD_LINES = 400;
/** The blocks unfolded, by `<agent>\n<path>\n<block>`. */
const unfolded = new Set<string>();
const folded = (agent: string, path: string, b: ReviewBlock) =>
  b.state !== 'refused' && b.newLines > FOLD_LINES && !unfolded.has(`${keyOf(agent, path)}\n${b.id}`);
/** What hides the lines of the folded blocks (a source of its own: the diff editor's hidden regions stay its own). */
const FOLD_SOURCE = {};

/** The decisions laid in every diff of a turn, from the workbench's start on. */
export async function followDecisions() {
  const editors = (await getService(ICodeEditorService)) as unknown as {
    listDiffEditors(): readonly DiffEditor[];
    onDiffEditorAdd(f: (d: DiffEditor) => void): void;
  };
  const track = (d: DiffEditor) => {
    const redraw = () => draw(d);
    d.onDidChangeModel(redraw);
    d.onDidUpdateDiff(redraw);
    d.onDidDispose(() => {
      laid.get(d)?.unwatch();
      laid.delete(d);
    });
    redraw();
  };
  for (const d of editors.listDiffEditors()) track(d);
  editors.onDiffEditorAdd(track);
  reviewing.onChange((agent) => {
    for (const [d, l] of laid) if (l.agent === agent) draw(d);
    void turnFilesContext();
  });
  vscode.commands.registerCommand('escouade.refuseFile', (uri?: unknown) => refuseFile(uri instanceof vscode.Uri ? uri : undefined));
  vscode.window.tabGroups.onDidChangeTabs(() => void turnFilesContext());
  // Before VS Code's own keys (its undo of the text).
  window.addEventListener('keydown', undoKey, true);
}

/** The files of the turns open in tabs, for the menu of the tab (`resource in escouade.turnFiles`). */
async function turnFilesContext() {
  const files: string[] = [];
  for (const g of vscode.window.tabGroups.all)
    for (const tab of g.tabs)
      if (tab.input instanceof vscode.TabInputTextDiff && tab.input.original.scheme === TURN_SCHEME)
        files.push(tab.input.modified.toString());
  await vscode.commands.executeCommand('setContext', 'escouade.turnFiles', files);
}

/** The agent's turn and the file a tab of a turn shows (its file's URI, or the active tab). */
function turnTab(uri?: vscode.Uri): { agent: string; path: string } | null {
  for (const g of vscode.window.tabGroups.all)
    for (const tab of g.tabs) {
      if (!(tab.input instanceof vscode.TabInputTextDiff) || tab.input.original.scheme !== TURN_SCHEME) continue;
      const mine = uri ? tab.input.modified.toString() === uri.toString() : tab.isActive && g.isActive;
      if (mine) return turnOf(tab.input.original);
    }
  return null;
}

/** « Refuser le fichier… »: its reason asked, then the file back to its start (a new file deleted). */
async function refuseFile(uri?: vscode.Uri) {
  const at = turnTab(uri);
  if (!at) return;
  await reviewing.read(at.agent);
  const f = reviewing.fileOf(at.agent, at.path);
  if (!f) return;
  const name = at.path.split('/').pop() ?? at.path;
  const reason = await vscode.window.showInputBox({
    title: t(f.created ? 'editor.review.refuseNewTitle' : 'editor.review.refuseFileTitle', { file: name }),
    prompt: t('editor.review.reasonPrompt'),
    placeHolder: t('editor.review.reasonPlaceholder'),
  });
  if (reason === undefined) return;
  await reviewing.refuse(at.agent, f, 'file', reason);
}

/** Ctrl+Z (⌘Z) in the workbench, out of a field of its own: the last refusal whose note is held put back. */
function undoKey(e: KeyboardEvent) {
  const primary = IS_MAC ? e.metaKey : e.ctrlKey;
  if (!primary || e.shiftKey || e.altKey || (e.code !== 'KeyZ' && e.key.toLowerCase() !== 'z')) return;
  const target = e.target instanceof Element ? e.target : null;
  if (!target?.closest('.monaco-workbench') || target.closest('.escouade-review-form')) return;
  const at = turnTab();
  if (!at || !reviewing.undoLast(at.agent)) return;
  e.preventDefault();
  e.stopImmediatePropagation();
}

/** What a diff editor shows of a turn, if it does. */
function shownTurn(d: DiffEditor): { agent: string; path: string } | null {
  const m = d.getModel();
  if (!m || m.original.uri.scheme !== TURN_SCHEME) return null;
  return turnOf(m.original.uri);
}

/** The lines of the decisions laid again in `d` from the review as last read. */
function draw(d: DiffEditor) {
  const at = shownTurn(d);
  let l = laid.get(d);
  if (l && (!at || l.agent !== at.agent || l.path !== at.path)) {
    clear(d, l);
    l.unwatch();
    laid.delete(d);
    l = undefined;
  }
  if (!at) return;
  if (!l) {
    l = { agent: at.agent, path: at.path, zones: [], original: [], unwatch: reviewing.watch(at.agent) };
    laid.set(d, l);
  }
  clear(d, l);
  const f = reviewing.fileOf(at.agent, at.path);
  const fold = d.getModifiedEditor() as CodeEditor & { setHiddenAreas?(r: unknown[], source?: unknown): void };
  if (!f || f.mark || f.state === 'outside' || !f.blocks.length) {
    fold.setHiddenAreas?.([], FOLD_SOURCE);
    return;
  }
  // The blocks past 400 lines folded: their lines hidden under their bar.
  fold.setHiddenAreas?.(
    f.blocks
      .filter((b) => folded(at.agent, at.path, b))
      .map((b) => ({ startLineNumber: b.newStart, startColumn: 1, endLineNumber: b.newStart + b.newLines - 1, endColumn: 1 })),
    FOLD_SOURCE,
  );
  // Side by side, the start's side has a width; inline, none.
  const orig = d.getOriginalEditor() as CodeEditor & { getLayoutInfo?(): { width: number } };
  const sides = (orig.getLayoutInfo?.().width ?? 0) > 0;
  const form = forms.get(keyOf(at.agent, at.path));
  const zones: string[] = [];
  const original: string[] = [];
  const total = f.blocks.length;
  const spacers: { after: number; px: number; ordinal: number }[] = [];
  const shown: { lines?: [number, number] } = {};
  d.getModifiedEditor().changeViewZones((acc) => {
    f.blocks.forEach((b, i) => {
      const above = b.newStart - 1;
      zones.push(acc.addZone({ afterLineNumber: above, heightInPx: BAR_PX, domNode: bar(at.agent, f, b, i + 1, total), ordinal: 0 }));
      spacers.push({ after: Math.max(0, b.oldStart - 1), px: BAR_PX, ordinal: 0 });
      if (form?.block === b.id && b.state !== 'refused') {
        const below = b.newLines > 0 ? b.newStart + b.newLines - 1 : above;
        zones.push(acc.addZone({ afterLineNumber: below, heightInPx: FORM_PX, domNode: reasonForm(at.agent, f, b), ordinal: 20000 }));
        if (form.reveal) shown.lines = [Math.max(1, b.newStart), Math.max(1, below)];
        spacers.push({ after: b.oldLines > 0 ? b.oldStart + b.oldLines - 1 : Math.max(0, b.oldStart - 1), px: FORM_PX, ordinal: 20000 });
      }
    });
  });
  // Side by side: the same heights on the start's side, for its lines to stay in front of theirs.
  if (sides)
    d.getOriginalEditor().changeViewZones((acc) => {
      for (const s of spacers)
        original.push(
          acc.addZone({ afterLineNumber: s.after, heightInPx: s.px, domNode: document.createElement('div'), ordinal: s.ordinal }),
        );
    });
  l.zones = zones;
  l.original = original;
  // A reason just opened: in view (VS Code draws only the zones in its view), where its field takes the keys.
  if (shown.lines && form) {
    form.reveal = false;
    const [from, to] = shown.lines;
    letGo(d.getModifiedEditor());
    d.getModifiedEditor().revealLinesInCenterIfOutsideViewport?.(from, to + 1);
  }
}

function clear(d: DiffEditor, l: Laid) {
  if (l.zones.length) d.getModifiedEditor().changeViewZones((acc) => l.zones.forEach((z) => acc.removeZone(z)));
  if (l.original.length) d.getOriginalEditor().changeViewZones((acc) => l.original.forEach((z) => acc.removeZone(z)));
  l.zones = [];
  l.original = [];
}

/** The editor's own handling of a press or a key kept out of what is laid in the text (its buttons, its field). */
function own(el: HTMLElement) {
  // Not the wheel: it still scrolls the editor.
  for (const type of ['mousedown', 'pointerdown', 'mouseup', 'pointerup', 'dblclick', 'keydown', 'keyup', 'keypress'])
    el.addEventListener(type, (e) => e.stopPropagation());
}

function button(text: string, testid: string, onClick: () => void, kind = ''): HTMLButtonElement {
  const b = document.createElement('button');
  b.type = 'button';
  b.textContent = text;
  b.className = `escouade-review-btn ${kind}`;
  b.dataset.testid = testid;
  b.addEventListener('click', (e) => {
    e.preventDefault();
    onClick();
  });
  return b;
}

/** The line above a block: its rank, its state, « Garder » and « Refuser… » (« Annuler » once refused). */
function bar(agent: string, f: ReviewFile, b: ReviewBlock, n: number, total: number): HTMLElement {
  const el = document.createElement('div');
  el.className = `escouade-review-bar ${b.state}`;
  el.dataset.testid = 'review-block';
  el.dataset.block = b.id;
  el.dataset.state = b.state;
  const label = document.createElement('span');
  label.className = 'escouade-review-n';
  label.textContent = t('editor.review.block', { n, total });
  el.append(label);
  const state = document.createElement('span');
  state.className = 'escouade-review-state';
  state.textContent =
    b.state === 'kept' ? t('editor.review.kept') : b.state === 'refused' ? t('editor.review.refused') : t('editor.review.toReview');
  el.append(state);
  const fold = folded(agent, f.path, b);
  if (fold) {
    const lines = document.createElement('span');
    lines.className = 'escouade-review-state';
    lines.dataset.testid = 'review-folded';
    lines.textContent = t('editor.review.folded', { count: b.newLines, n: fInt(b.newLines) });
    el.append(lines);
  }
  const actions = document.createElement('span');
  actions.className = 'escouade-review-actions';
  if (fold)
    actions.append(
      button(t('editor.review.unfold'), 'review-unfold', () => {
        unfolded.add(`${keyOf(agent, f.path)}\n${b.id}`);
        redrawFile(agent, f.path);
      }),
    );
  if (b.state === 'refused') {
    const undo = reviewing.undoOf(agent, f.path, b.id);
    if (undo) actions.append(button(t('editor.review.undo'), 'review-undo', () => void reviewing.undo(agent, undo)));
  } else {
    if (b.state !== 'kept')
      actions.append(button(t('editor.review.keep'), 'review-keep', () => void reviewing.keep(agent, f.path, b.id), 'keep'));
    actions.append(
      button(t('editor.review.refuse'), 'review-refuse', () => {
        forms.set(keyOf(agent, f.path), { block: b.id, text: '', hash: f.hash, reveal: true });
        redrawFile(agent, f.path);
      }),
    );
  }
  el.append(actions);
  own(el);
  return inZone(el);
}

/** VS Code writes its own display and height on the node of a zone: what is laid in it goes inside. */
function inZone(el: HTMLElement): HTMLElement {
  const zone = document.createElement('div');
  zone.className = 'escouade-review-zone';
  zone.append(el);
  return zone;
}

/** The field of a reason, kept across the redraws while it is open (what is typed and where the caret is stay). */
const formNodes = new Map<string, { block: string; el: HTMLElement }>();

/** The reason under a block: « Refuser et le lui dire » (Ctrl+Entrée), « Laisser » (Échap). */
function reasonForm(agent: string, f: ReviewFile, b: ReviewBlock): HTMLElement {
  const key = keyOf(agent, f.path);
  const kept = formNodes.get(key);
  if (kept?.block === b.id) return kept.el;
  const el = document.createElement('div');
  el.className = 'escouade-review-form';
  el.dataset.testid = 'review-reason';
  const field = document.createElement('textarea');
  field.rows = 2;
  field.placeholder = t('editor.review.reasonPlaceholder');
  field.setAttribute('aria-label', t('editor.review.reasonPrompt'));
  field.value = forms.get(key)?.text ?? '';
  field.addEventListener('input', () => {
    const open = forms.get(key);
    if (open) open.text = field.value;
  });
  const close = () => {
    forms.delete(key);
    formNodes.delete(key);
    redrawFile(agent, f.path);
  };
  const send = async () => {
    // Sent already, or refused and the file being read again: the hash to decide on is not known yet.
    if (go.disabled) return;
    const reason = field.value;
    const open = forms.get(key);
    go.disabled = true;
    // The file and the block as last read (the lines may have moved), against the hash the decision was made on.
    const now = reviewing.fileOf(agent, f.path) ?? f;
    const block = now.blocks.find((x) => x.id === b.id) ?? b;
    const done = await reviewing.refuse(agent, { ...now, hash: open ? open.hash : now.hash }, block, reason);
    if (done) {
      forms.delete(key);
      formNodes.delete(key);
    } else {
      // Refused (the file changed since): the reason stays, against the file as it is now, once read again.
      await reviewing.read(agent);
      const still = forms.get(key);
      if (still) still.hash = reviewing.fileOf(agent, f.path)?.hash ?? null;
      go.disabled = false;
    }
    redrawFile(agent, f.path);
  };
  field.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && (IS_MAC ? e.metaKey : e.ctrlKey)) {
      e.preventDefault();
      void send();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      close();
    }
  });
  const row = document.createElement('div');
  row.className = 'escouade-review-row';
  const hint = document.createElement('span');
  hint.className = 'escouade-review-hint';
  hint.textContent = t('editor.review.sendHint');
  const go = button(t('editor.review.send', { key: keyLabel('Ctrl+Enter') }), 'review-send', () => void send(), 'refuse');
  row.append(hint, button(t('editor.review.leave'), 'review-leave', close), go);
  el.append(field, row);
  own(el);
  const zone = inZone(el);
  formNodes.set(key, { block: b.id, el: zone });
  // Once VS Code laid the zone in the page (a frame or two after it is added).
  let tries = 0;
  const focus = () => {
    if (field.isConnected) field.focus();
    if (document.activeElement !== field && ++tries < 20) requestAnimationFrame(focus);
  };
  requestAnimationFrame(focus);
  return zone;
}

function redrawFile(agent: string, path: string) {
  for (const [d, l] of laid) if (l.agent === agent && l.path === path) draw(d);
}

/** The styles of what is laid in the text, from the theme of VS Code; its zones above the lines' layer, which else takes their clicks. */
export const DECISIONS_STYLE = `
.vscode-host .view-zones > .escouade-review-zone { z-index: 1; }
.vscode-host .escouade-review-bar { display: flex; align-items: center; gap: 10px; height: 26px; margin-top: 1px; padding: 0 10px;
  font: 12px var(--vscode-font-family, system-ui); color: var(--vscode-descriptionForeground);
  border-top: 1px solid var(--vscode-editorWidget-border, rgba(127,127,127,.25)); box-sizing: border-box; }
.vscode-host .escouade-review-bar.kept .escouade-review-state { color: var(--vscode-testing-iconPassed, #3fb950); }
.vscode-host .escouade-review-bar.refused .escouade-review-state { color: var(--vscode-errorForeground, #f85149); }
.vscode-host .escouade-review-n { font-weight: 600; color: var(--vscode-foreground); }
.vscode-host .escouade-review-n { flex: none; white-space: nowrap; }
.vscode-host .escouade-review-state { min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
.vscode-host .escouade-review-actions { flex: none; margin-left: auto; display: flex; gap: 6px; }
.vscode-host .escouade-review-btn { font: inherit; padding: 1px 8px; border-radius: 4px; cursor: pointer;
  border: 1px solid var(--vscode-button-border, var(--vscode-editorWidget-border, rgba(127,127,127,.4)));
  background: var(--vscode-button-secondaryBackground, transparent); color: var(--vscode-button-secondaryForeground, inherit); }
.vscode-host .escouade-review-btn:hover { background: var(--vscode-button-secondaryHoverBackground, rgba(127,127,127,.15)); }
.vscode-host .escouade-review-btn.refuse { background: var(--vscode-button-background); color: var(--vscode-button-foreground); border-color: transparent; }
.vscode-host .escouade-review-btn:focus-visible { outline: 1px solid var(--vscode-focusBorder); outline-offset: 1px; }
.vscode-host .escouade-review-form { display: flex; flex-direction: column; gap: 6px; padding: 8px 10px; box-sizing: border-box; height: 112px;
  font: 12px var(--vscode-font-family, system-ui); background: var(--vscode-editorWidget-background);
  border: 1px solid var(--vscode-editorWidget-border, rgba(127,127,127,.3)); border-radius: 4px; }
.vscode-host .escouade-review-form textarea { flex: 1; resize: none; font: inherit; padding: 4px 6px; border-radius: 3px;
  color: var(--vscode-input-foreground); background: var(--vscode-input-background);
  border: 1px solid var(--vscode-input-border, rgba(127,127,127,.4)); }
.vscode-host .escouade-review-form textarea:focus { outline: 1px solid var(--vscode-focusBorder); }
.vscode-host .escouade-review-row { display: flex; align-items: center; gap: 6px; }
.vscode-host .escouade-review-hint { margin-right: auto; color: var(--vscode-descriptionForeground); }
`;
