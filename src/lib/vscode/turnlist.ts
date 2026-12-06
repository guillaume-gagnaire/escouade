// La relecture en direct, LR-5 (ESC-57; docs/LIVE-REVIEW.md § 4, maquette `#fin`, direction A « Dans le texte »): the
// view « Relecture du tour » of VS Code's side bar, its icon in the activity bar with a badge (the files to review).
//
// - Each file of the followed agent's turn, in the order it touched them: its state (an icon and its word), its folder
//   and +N −M. A click opens it in the diff of the turn at its first block to review (`follow.open`): the hand taken.
// - Its title says « 4 sur 6 relus · 1 bloc refusé »; its bar ‹ ›, and « Tout garder » (no key: a « Tout garder » by
//   mistake would review it all).
// - Alt+↓ / Alt+↑ in a diff of a turn go to the next file to review (`escouade.turnDiff`).
// - At the end of a turn with files to review, the view opens in a window of 1100 px or more; below, it stays behind its
//   icon (its badge says how many), the floating bar of the view (`TurnBar.svelte`) stays.

import { getService } from '@codingame/monaco-vscode-api';
import { IPaneCompositePartService } from '@codingame/monaco-vscode-api/vscode/vs/workbench/services/panecomposite/browser/panecomposite.service';
import * as vscode from 'vscode';
import { follow } from '../follow.svelte';
import { t } from '../i18n';
import { reviewing } from '../reviewing.svelte';
import { chipOf, summary } from '../turnreview';
import type { ReviewFile, TurnView } from '../types';
import type { EscouadeFileSystem, Source } from './fs-provider';
import { TURN_SCHEME } from './turn';

export const TURN_LIST_CONTAINER = 'escouade-review';
export const TURN_LIST_VIEW = 'escouade.turnReview';

/** Under this width of the window the view stays behind its icon (the rule of the panes: a conversation of 320 px). */
export const WIDE_PX = 1100;

/** The view, its commands, menus and keys, contributed by the page's extension. */
export function turnListContributions() {
  const category = t('editor.vscode.category');
  return {
    viewsContainers: { activitybar: [{ id: TURN_LIST_CONTAINER, title: t('editor.turnList.title'), icon: '$(checklist)' }] },
    views: { [TURN_LIST_CONTAINER]: [{ id: TURN_LIST_VIEW, name: t('editor.turnList.title') }] },
    viewsWelcome: [{ view: TURN_LIST_VIEW, contents: t('editor.turnList.empty') }],
    commands: [
      { command: 'escouade.review.keepAll', title: t('editor.turnList.keepAll'), category, icon: '$(check-all)' },
      { command: 'escouade.review.next', title: t('editor.turnList.next'), category, icon: '$(arrow-down)' },
      { command: 'escouade.review.prev', title: t('editor.turnList.prev'), category, icon: '$(arrow-up)' },
      { command: 'escouade.review.open', title: t('editor.turnList.title'), category },
    ],
    menus: {
      commandPalette: [
        { command: 'escouade.review.keepAll', when: 'escouade.turnFollowed' },
        { command: 'escouade.review.next', when: 'escouade.turnFollowed' },
        { command: 'escouade.review.prev', when: 'escouade.turnFollowed' },
        { command: 'escouade.review.open', when: 'false' },
      ],
      'view/title': [
        { command: 'escouade.review.prev', when: `view == ${TURN_LIST_VIEW} && escouade.turnFollowed`, group: 'navigation@1' },
        { command: 'escouade.review.next', when: `view == ${TURN_LIST_VIEW} && escouade.turnFollowed`, group: 'navigation@2' },
        { command: 'escouade.review.keepAll', when: `view == ${TURN_LIST_VIEW} && escouade.turnFollowed`, group: 'navigation@3' },
      ],
    },
    keybindings: [
      { command: 'escouade.review.next', key: 'alt+down', mac: 'alt+down', when: 'escouade.turnDiff' },
      { command: 'escouade.review.prev', key: 'alt+up', mac: 'alt+up', when: 'escouade.turnDiff' },
    ],
  };
}

/** Two contributions in one: their lists put end to end, their maps merged. */
export function mergeContributions<T extends Record<string, unknown>>(a: T, b: Record<string, unknown>): T {
  const out: Record<string, unknown> = { ...a };
  for (const [k, v] of Object.entries(b)) {
    const was = out[k];
    if (Array.isArray(was) && Array.isArray(v)) out[k] = [...was, ...v];
    else if (was && typeof was === 'object' && v && typeof v === 'object' && !Array.isArray(v))
      out[k] = mergeContributions(was as Record<string, unknown>, v as Record<string, unknown>);
    else out[k] = v;
  }
  return out as T;
}

let fs: EscouadeFileSystem<vscode.Uri> | null = null;
let tree: vscode.TreeView<ReviewFile> | null = null;
const changed = new vscode.EventEmitter<void>();
/** What the view shows: the followed agent's turn, in its source. */
let shown: { agent: string; source: Source; view: TurnView | null } | null = null;
/** The end of a turn already shown in the side bar (its view opened once, never again by itself). */
let opened = '';

const ICONS: Record<ReviewFile['state'], [string, string | null]> = {
  toReview: ['circle-large-outline', 'editorWarning.foreground'],
  reviewed: ['pass', 'testing.iconPassed'],
  partlyRefused: ['discard', 'editorError.foreground'],
  refused: ['circle-slash', 'editorError.foreground'],
  generated: ['gear', 'descriptionForeground'],
  outside: ['warning', 'editorWarning.foreground'],
};

/** The view and its commands, from the workbench's start on. */
export function followTurnList(files: EscouadeFileSystem<vscode.Uri>) {
  fs = files;
  tree = vscode.window.createTreeView<ReviewFile>(TURN_LIST_VIEW, {
    treeDataProvider: {
      onDidChangeTreeData: changed.event,
      getChildren: (f) => (f ? [] : (shown?.view?.files ?? [])),
      getTreeItem: (f) => item(f),
    },
  });
  vscode.commands.registerCommand('escouade.review.open', (path: string) => {
    if (shown) reviewing.open(shown.agent, path);
  });
  vscode.commands.registerCommand('escouade.review.next', () => {
    if (shown) void reviewing.step(shown.agent, 1);
  });
  vscode.commands.registerCommand('escouade.review.prev', () => {
    if (shown) void reviewing.step(shown.agent, -1);
  });
  vscode.commands.registerCommand('escouade.review.keepAll', () => {
    if (shown) void reviewing.keepAll(shown.agent);
  });
  // A diff of a turn on screen: Alt+↓ / Alt+↑ go to the next file to review.
  const onTurn = () => {
    const tab = vscode.window.tabGroups.activeTabGroup.activeTab;
    const turn = tab?.input instanceof vscode.TabInputTextDiff && tab.input.original.scheme === TURN_SCHEME;
    void vscode.commands.executeCommand('setContext', 'escouade.turnDiff', turn);
  };
  vscode.window.tabGroups.onDidChangeTabs(onTurn);
  vscode.window.tabGroups.onDidChangeTabGroups(onTurn);
  onTurn();
}

function item(f: ReviewFile): vscode.TreeItem {
  const uri = shown && fs?.uriOf(shown.source, f.path);
  const name = f.path.split('/').pop() ?? f.path;
  const it = uri ? new vscode.TreeItem(uri, vscode.TreeItemCollapsibleState.None) : new vscode.TreeItem(name);
  it.label = name;
  const dir = f.path.includes('/') ? f.path.slice(0, f.path.lastIndexOf('/')) : '';
  const state = t(`editor.turnList.state.${f.state}`);
  // The counts first: a narrow side bar cuts the folder, never them.
  it.description = [`+${f.add} −${f.del}`, f.state === 'toReview' ? '' : state, dir].filter(Boolean).join('  ');
  it.tooltip = `${f.path} · ${state} · +${f.add} −${f.del}`;
  const [icon, color] = ICONS[f.state];
  it.iconPath = new vscode.ThemeIcon(icon, color ? new vscode.ThemeColor(color) : undefined);
  it.id = f.path;
  it.contextValue = `turnFile-${f.state}`;
  it.accessibilityInformation = { label: `${name}, ${state}, +${f.add} −${f.del}` };
  it.command = { command: 'escouade.review.open', title: t('editor.turnList.open', { path: f.path }), arguments: [f.path] };
  return it;
}

/**
 * The turn the view shows: the followed agent's (null: none), as last read. Its title, its badge, and at the end of a
 * turn with files to review, the view opened when the window is wide enough.
 */
export function showTurnList(agent: string | null, source: Source | null, view: TurnView | null) {
  shown = agent && source ? { agent, source, view } : null;
  changed.fire();
  void vscode.commands.executeCommand('setContext', 'escouade.turnFollowed', !!shown);
  if (!tree) return;
  const s = summary(view);
  tree.message = s.total
    ? [
        t('editor.turnList.summary', { count: s.reviewed, total: s.total }),
        s.refusedBlocks ? t('editor.turnList.refusedBlocks', { count: s.refusedBlocks }) : '',
      ]
        .filter(Boolean)
        .join(' · ')
    : undefined;
  tree.badge = s.toReview ? { value: s.toReview, tooltip: t('editor.turnList.badge', { count: s.toReview }) } : undefined;
  // The end of the turn, files to review: the list in sight once, when there is room for it.
  const end = agent && view && !view.open && s.toReview ? `${agent}\n${view.files.map((f) => f.hash).join()}` : '';
  if (end && end !== opened && follow.agent === agent) {
    opened = end;
    if (window.innerWidth >= WIDE_PX) void reveal();
  }
}

/** The view opened in the side bar, the keyboard left where it is (the conversation the user may be typing in). */
async function reveal() {
  const panes = await getService(IPaneCompositePartService);
  // ViewContainerLocation.Sidebar.
  await panes.openPaneComposite(`workbench.view.extension.${TURN_LIST_CONTAINER}`, 0, false);
}

/** The files the view lists now (the e2e read them): path and state. */
export const turnListFiles = () => (shown?.view?.files ?? []).map((f) => ({ path: f.path, state: f.state, chip: chipOf(f) }));
