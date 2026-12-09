// Global application state (Svelte 5 runes) fed by the backend event channel.

import { loadPosteVoice, withPosteVoice } from './server-moves.svelte';
import { setLocks } from './locks.svelte';
import { openUrl } from './opener';
import { teams } from './teams.svelte';
import { teamShareRuns } from './team-share.svelte';
import { api } from './ipc';
import { onStale, transportReady } from './transport';
import { overseer } from './overseer.svelte';
import { applyConvOps, dropConversation, releaseIdle } from './conversations.svelte';
import { buffers } from './editor/buffers.svelte';
import { type Unsaved, viewUnsaved } from './vscode/unsaved.svelte';
import { navHistory } from './editor/history';
import { recentFiles } from './editor/quick-open';
import type { PrTab } from './prpage';
import { fileSearches } from './editor/search.svelte';
import { ancestors, movedPath } from './editor/tree';
import { trees } from './editor/trees.svelte';
import { bgRow } from './bgtasks';
import { diskChanged, gitChanged } from './disk-changes';
import type { DocsSpaceId } from './docs';
import { basename, isAbsPath, relPath } from './format';
import { setLang, t } from './i18n';
import { reopening, takeTabs } from './vscode/load';
import { shownAgents, sidebarItems, type SidebarItem } from './sidebar';
import { dictation } from './dictation.svelte';
import { conversation } from './conversation.svelte';
import { overseerVoice } from './overseer-voice.svelte';
import { micMeter } from './mic-meter.svelte';
import { mcp } from './mcp.svelte';
import { plugins } from './plugins-view.svelte';
import { storeApi, type DeepLink } from './store';
import { poste } from './poste';
import { readPref, writePref } from './prefs';
import { errorText, missingAccountOf, missingAccountProjectOf, notOpened } from './refusal';
import { parseTestId, parseWorktreeRunId, testCommand, worktreeCommand } from './recipe';
import type { IconName } from './icons';
import type { SettingsPage } from './settings-pages';
import type { FormFile } from './ticket-files';
import type { FormImage } from './ticket-images';
import { setSources } from './integrations';
import { applyTheme } from './theme';
import { hasTab } from './code-host';
import { newCount, opened, readSeen, seenOf, type PrSeen } from './prnew';
import { keptViewed } from './prfiles';
import { workflows } from './workflows.svelte';
import { takeView as takeOnboarding } from './onboarding.svelte';
import { hear as discoverHears, seen as discoverSeen } from './discover.svelte';
import { hear as offersHear } from './offers.svelte';
import { inboxViews } from './inbox/views.svelte';
import { follow } from './follow.svelte';
import {
  MAX_PANES,
  activeItem,
  close as closePane,
  flip as flipPane,
  has as paneHas,
  itemKey,
  leaves,
  neighbor,
  parseLayout,
  place as placePane,
  prune as prunePanes,
  setRatio as setPaneRatio,
  settle as settlePanes,
  type PaneItem,
  type PaneLayout,
  type PaneZone,
} from './panes';
import { featureOn } from './features';
import { PART_FEATURE, partOn } from './parts';
import type {
  Feature,
  Part,
  DeleteAsk,
  AccountView,
  InitialState,
  CodeHost,
  Agent,
  AgentStatus,
  AutopilotPause,
  BranchCi,
  CiOf,
  DiscussionPreset,
  DocsConflict,
  FileTree,
  GitInfo,
  LangInfo,
  LaunchState,
  ModelInfo,
  AccountModels,
  ToldModel,
  EngineDecl,
  EngineId,
  HarnessScope,
  LaunchHeld,
  PageEvent,
  AgentPageEvent,
  BrowserOpened,
  AgentReview,
  Project,
  ProjectEnvironments,
  Resources,
  Settings,
  SetupOutput,
  ShellInfo,
  TermInfo,
  Ticket,
  ScheduledTask,
  Rhythm,
  TicketDraft,
  UiEvent,
  UiState,
  Usage,
  OfferedMemory,
  Recovery,
  CrashNotice,
  Restored,
} from './types';

/** What an agent's header, too narrow, no longer shows (ESC-166): « … » offers it in its menu. */
export interface HeaderFolded {
  /** « Fichiers », the figure that opens the side panel. */
  files: boolean;
  /** The layouts, classic and side by side. */
  layout: boolean;
}

/** Where the focus goes back to when a subagent's conversation is left: the element that had it, and the call opened from. */
export interface SubFocus {
  agentId: string;
  call: string;
  el: HTMLElement | null;
  /**
   * The button it was, when it was one of those that open a subagent in the agent's conversation (the stack of dots of its
   * banner, the line of its call, a request it made): `data-open-from`, which the conversation drawn anew finds again.
   */
  opener: string | null;
}

export type Modal =
  /**
   * The window that adds a project, on `path` when it opens on one (read at once). `historyId`: of the folder's closed
   * projects, the one « Rouvrir » was clicked on; it holds only while the path typed is `path`. `projectId`: the assistant
   * opened again on an existing project (Réglages › Projets › Projet), to set it up anew.
   */
  | {
      kind: 'newProject';
      path?: string;
      historyId?: string;
      projectId?: string;
      /** « Cloner » of « Projets de l'équipe » (TS-8): the project of the team's list, its repositories to clone. */
      clone?: import('./team-projects').CloneFrom;
    }
  /** The question of the first start: the usage statistics. */
  | { kind: 'telemetry' }
  /** « Se connecter à un serveur » (ESC-537); `existing`: paired again, a server known whose token was revoked. */
  | { kind: 'connectServer'; existing?: string }
  /** « Envoyer sur un serveur… » (ESC-8): the project of this computer sent to a server with its Kanban. */
  | { kind: 'sendServer'; projectId: string }
  /** The first launch's other question (ESC-190): the user's name for the team; `then`, what waited for it (a share). */
  | { kind: 'teamName'; projectId?: string; then?: () => void }
  /** The teams of the team server (TS-3): at a step (the list by default), on a link opened (`escouade://team/join`). */
  | {
      kind: 'team';
      step?: import('../components/team/TeamModal.svelte').TeamStep;
      link?: string;
      teamId?: string;
      /** The host of the server a repository names (TS-7): shown on the screen of the entry, never reached. */
      expected?: string;
    }
  /** « Verser à l'équipe » (TS-7): the tickets of before poured into the team's Kanban, after a preview. */
  | { kind: 'teamPour'; projectId: string }
  /** « Passer à un collègue… » (TS-17): the agent of a ticket of the team passed to a teammate or to the team's machine. */
  | { kind: 'teamHandoff'; ticketId: string }
  /** « Choisis ton harness » to take an agent passed whose harness this machine does not have (TS-17). */
  | { kind: 'teamHandoffTake'; ticketId: string; engines: EngineId[]; onPick: (e: EngineId) => void; onCancel?: () => void }
  /** ESC-255: what Claude Code remembers of a project, offered once to its shared memory, memory by memory. */
  | { kind: 'claudeMemory'; projectId: string; offered: OfferedMemory[] }
  /**
   * On a page (« Comptes et harness » by default) and, for a project's pages, a project (the one on screen by default),
   * scrolled to a group of it; `resume`: with the draft it had, back from a modal it opened; `suggest`: Claude
   * reads the project at once to suggest its launch commands.
   */
  | {
      kind: 'settings';
      /** The page it opens on (the last one when left out). */
      page?: SettingsPage;
      /** The project of a project's page. */
      projectId?: string;
      /** The group of the page it opens on, scrolled to (its `anchor`): « Kanban (Workflow) ». */
      at?: string;
      resume?: boolean;
      suggest?: boolean;
    }
  /**
   * `commit`: what it changed; `refs`: what changes from `from` to `to` (branches, or commits); `wholeProject`: every
   * uncommitted file the project's list shows, worktrees of the agents included.
   */
  | {
      kind: 'diff';
      projectId: string;
      agentId: string | null;
      paths: string[];
      title: string;
      commit?: string;
      refs?: { from: string; to: string };
      wholeProject?: boolean;
      /** The repository `commit` and `refs` are of, in a project of several (ESC-169). */
      repo?: string;
      /** A diff already read, shown as it is (ESC-846). */
      text?: string;
      /** The file shown first. */
      focus?: string;
    }
  | {
      kind: 'confirm';
      title: string;
      body: string;
      confirm: string;
      danger?: boolean;
      option?: { label: string; value: boolean };
      /** A third choice, between cancelling and confirming. */
      alt?: { label: string; onClick: () => void | Promise<void> };
      /** Before the title, in amber. */
      icon?: IconName;
      onConfirm: (option: boolean) => void | Promise<void>;
      /** Where cancelling goes back to (no modal by default). */
      onCancel?: () => void;
    }
  /** « Supprimer le dossier » of a folder that holds agents: what becomes of them (docs/superpowers/specs/2026-11-06-dossiers-d-agents-design.md). */
  | { kind: 'deleteFolder'; projectId: string; folderId: string }
  /**
   * « Supprimer l'agent » (ESC-511): asked by the user, or opened from the card or the toast of a deletion the agent that
   * made it asks for (`Agent.deleteAsk`); it says what would be lost, read by git as it opens.
   */
  | { kind: 'deleteAgent'; agentId: string }
  | { kind: 'rename'; title: string; value: string; onSubmit: (v: string) => void | Promise<void> }
  /**
   * The agreement to a harness in a project (ESC-404): before the first agent of a private project on it, or from the card
   * of an agent or a ticket whose harness is off there. `onEnabled` once its plugin is on for the project.
   */
  | { kind: 'harnessConsent'; projectId: string; engine: EngineId; onEnabled: () => void | Promise<void>; onCancel?: () => void }
  /**
   * The agreement to the whole command of a harness a plugin of a third party describes (SEC-01, ESC-589): at its first
   * launch, for the agent `agentId` (its account's program), or again once its line changed.
   */
  | { kind: 'harnessLaunch'; engine: EngineId; agentId: string | null }
  /**
   * « Nouvelle discussion » of the Docs tab (ESC-261), its role and subject given by a gesture of the spec (« Mettre la spec
   * à jour », « Écrire une première spec ») with the first message it sends.
   */
  | { kind: 'newDiscussion'; projectId: string; preset?: DiscussionPreset }
  /** « Ajouter un compte… » (a new Claude account, then its sign-in), or « Se connecter… » for the account `accountId`. */
  /** `back`: the settings' tab it came from and goes back to (Comptes Claude by default). */
  /** `forAgent`: opened by `/login` typed to that agent (ESC-401), which goes on once signed in; closed, back to it. */
  | {
      kind: 'account';
      accountId?: string;
      back?: SettingsPage;
      engine?: EngineId;
      reserveFor?: string;
      forAgent?: string;
      /** Opened from the first launch's journey (ESC-504): closed, back to it. */
      onboarding?: boolean;
      /** « Connecter dans Grok Build » of this Cursor account (GB-6): a new Grok account of its name, nothing of it taken. */
      fromCursor?: string;
    }
  | { kind: 'testLaunch'; agentId: string }
  | { kind: 'import'; projectId: string }
  /** The update downloaded (`app.update`), which a restart installs; `back`, the settings' tab it was opened from and goes back to. */
  | { kind: 'update'; back?: SettingsPage }
  /** The release notes of the update installed since the last start. */
  | { kind: 'notes'; version: string; notes: string }
  /** « Rechercher dans les conversations » (Ctrl+K). */
  | { kind: 'convSearch' }
  /** « Ouvrir un fichier » (Ctrl+P): the files of `source` ('project' or an agent's id) in a project. */
  | { kind: 'quickOpen'; projectId: string; source: string }
  /**
   * A direct commit of the agent's changes; `agentId` null: of the project's own checkout. `resume`: what it had
   * written, back from a dialog that took its place.
   */
  | { kind: 'commit'; projectId: string; agentId: string | null; resume?: CommitDraft }
  /** « Ouvrir une PR » on an ordinary agent's branch (ESC-64): its title and description proposed, then read and edited. */
  | { kind: 'pullRequest'; agentId: string }
  /** The jobs of a CI (ESC-63): a project's target, a ticket's pushed branch or pull request; their logs, their re-run. */
  | { kind: 'ci'; of: CiOf; projectId: string }
  /** « Merger… » of an agent of several repositories (ESC-169): each repository checked, all or nothing. */
  | { kind: 'mergeRepos'; agentId: string }
  /**
   * « Nouvelle branche » on a project. `start`: where it starts (a branch, or the commit the graph gave), the current
   * branch by default; `resume`: what had been written, back from the question of the stash.
   */
  | { kind: 'newBranch'; projectId: string; start?: string; resume?: NewBranchDraft; repo?: string }
  /** « Branches mergées » : the local branches already in the project's base, to delete together. */
  | { kind: 'mergedBranches'; projectId: string; repo?: string }
  /**
   * The form of a ticket, new or (`ticket`) edited, in a large window. `onSubmit` saves it and tells whether it did (the
   * window closes then, else it stays with what was typed); `resume`: what had been typed, back from a dialog that took
   * its place (the confirmation of its closing).
   */
  | {
      kind: 'ticket';
      projectId: string;
      ticket?: Ticket;
      onSubmit: (d: TicketDraft) => boolean | Promise<boolean>;
      resume?: TicketFormDraft;
    }
  /** « Programmer » (ESC-448): the form of a scheduled task of the project, new or (its `task`) edited. */
  | { kind: 'schedule'; projectId: string; task?: ScheduledTask; resume?: TicketFormDraft };

/** What a commit's window had written when another dialog took its place: its message, and Haiku's proposal as it came. */
export interface CommitDraft {
  message: string;
  proposed: string;
}

/** What the form of a ticket had in its fields when another dialog took its place (the criteria as the text of their field). */
export interface TicketFormDraft {
  title: string;
  description: string;
  criteria: string;
  maxLoops: number;
  after: string[];
  branch: string;
  /** Its own target branch (ESC-552); absent: the ticket's. */
  target?: string;
  /** Its harness (null: the project's); absent: the ticket's. */
  engine?: EngineId | null;
  /** Its account, model and effort (empty: « Auto »); absent: the ticket's. */
  options?: { account: string; model: string; effort: string };
  /** Absent: those of the ticket. */
  images?: FormImage[];
  /** The files of the ticket's images as the window showed them, those gone from its folder left out; absent: the ticket's. */
  held?: string[];
  /**
   * Its other files, the very list of the window (not a copy of it): a copy still being written goes on meanwhile, and the
   * window back shows where it is. Absent: those of the ticket.
   */
  files?: FormFile[];
  /** Of a scheduled task (« Programmer »): its rhythm, its time field and « Lancer au retour d'Escouade ». */
  rhythm?: Rhythm;
  time?: string;
  catchUp?: boolean;
}

/** What the window of a new branch had written when the question of the stash took its place. */
export interface NewBranchDraft {
  name: string;
  start: string;
  switchTo: boolean;
}

export interface Toast {
  id: number;
  text: string;
  kind: 'info' | 'error' | 'ok';
  /** A button of the toast, which closes it. */
  action?: ToastAction;
}

export interface ToastAction {
  label: string;
  onClick: () => void;
}

/** Statuses that call for the user: a question, the end of a turn, an error. */
const ALERT: ReadonlySet<AgentStatus> = new Set(['waiting', 'done', 'error']);

/** Its turn is under way: working, or waiting for an answer. */
export const atWork = (a: Pick<Agent, 'status'>) => a.status === 'running' || a.status === 'waiting';

/** It waits for the user: a question or a permission, or a deletion its maker asks for (ESC-511). */
export const asksUser = (a: Pick<Agent, 'status' | 'deleteAsk'>) => a.status === 'waiting' || !!a.deleteAsk;

/** How many of the last lines of the step running a worktree's setup the window keeps (as the backend does). */
const SETUP_LINES = 500;

/** How long after a Ctrl+C typed in a launch command's view its exit is taken for the user's stop (ESC-396). */
const INTERRUPT_WINDOW_MS = 10_000;

/** The title of the question asked on quitting, in the language of the interface (the open dialog is told by it). */
const quitTitle = () => t('shell.quit.title');

export interface UpdateInfo {
  version: string;
  /** Its release notes (markdown). */
  notes: string;
  /** Downloaded, its signature checked: a restart installs it. */
  ready: boolean;
}

/** What the editor shows for one source of a project. */
export interface EditorPlace {
  open: string[];
  active: string | null;
  /** Folders shown open in the tree. */
  expanded: Record<string, boolean>;
}

/** The editor of a project: shown or not, its source ('project' or an agent id) and, per source, its tabs. */
export interface EditorState {
  on: boolean;
  source: string;
  places: Record<string, EditorPlace>;
  /** A line to bring into view, the cursor on its column (in characters) when given (`seq` changes for each request). */
  reveal: { path: string; line?: number; col?: number; diff?: boolean; seq: number } | null;
}

/** The split screens read back from the settings, each checked (`parseLayout`): what is malformed is dropped. */
function readPanes(raw: unknown): Record<string, PaneLayout> {
  const out: Record<string, PaneLayout> = {};
  if (raw && typeof raw === 'object') {
    for (const [id, v] of Object.entries(raw)) {
      const l = parseLayout(v);
      if (l) out[id] = l;
    }
  }
  return out;
}

class AppState {
  ready = $state(false);
  /** Counts the `escouade://` links told (STORE-11): the view Plugins takes them (App.svelte). */
  deepLinks = $state(0);
  /** How many plugins of the seed a gesture installed (ESC-373): the view Plugins reads them again. */
  pluginsSeeded = $state(0);
  projects = $state<Project[]>([]);
  agents = $state<Record<string, Agent>>({});
  ui = $state<UiState>({ activeProject: null, view: 'project', selectedAgent: {} });
  settings = $state<Settings>({} as Settings);
  /** Who takes the settings a policy brought within it while the app runs (the form of Réglages, TS-12). */
  #imposed: ((s: Settings) => void)[] = [];
  onImposed(f: (s: Settings) => void): void {
    this.#imposed.push(f);
  }
  /** Called at each `locks` event with the projects as the core brought them within the policies (ESC-564). */
  #locked: ((projects: Project[]) => void)[] = [];
  onLocked(f: (projects: Project[]) => void): void {
    this.#locked.push(f);
  }
  /** Settings the core changed by itself (a policy, « Activer » of a proposal at the right moment): taken, and by an open form. */
  takeSettings(s: Settings): void {
    this.settings = withPosteVoice(s);
    for (const f of this.#imposed) f(s);
  }
  usage = $state<Usage>({ todayCost: 0, accounts: [], current: {} });
  resources = $state<Resources>({ instances: 0, memory: 0, cpu: 0, agents: [] });
  git = $state<Record<string, GitInfo>>({});
  /** `git config user.name` in each project's folder, by project, once asked (ESC-243). */
  gitNames = $state<Record<string, string>>({});
  shells = $state<ShellInfo[]>([]);
  terminals = $state<TermInfo[]>([]);
  exitedTerms = $state<Record<string, number | null>>({});
  /** How many times the agent's interface was asked to start again from outside its view (« Outils d’Escouade au prochain démarrage »), by agent. */
  relaunched = $state<Record<string, number>>({});
  /** Terminals the window killed itself, whose exit is still to come: nobody reads it. */
  private droppedTerms = new Set<string>();
  /**
   * What the step running of each agent's worktree setup wrote, its last lines, by agent. Replaced whole at each
   * change (a few hundred lines, often): not made deeply reactive.
   */
  setupOutput = $state.raw<Record<string, SetupOutput>>({});
  /** Launch commands' latest runs, by command id. */
  launches = $state<Record<string, LaunchState>>({});
  selectedLaunch = $state<Record<string, string | null>>({});
  selectedTerm = $state<Record<string, string | null>>({});
  /** The browser (ESC-657) whose page fills the main area, by project: its key (`devpage.svelte.ts`). */
  selectedPage = $state<Record<string, string | null>>({});
  claudeFound = $state(true);
  /** The settings' own path to Claude Code leads to it (what its field's hint says, whatever the current account runs). */
  claudePathFound = $state(true);
  /** Claude Code's models as it last reported them: the version each alias runs. */
  models = $state<ModelInfo[]>([]);
  /** What each harness declares (its capabilities), as the backend gave it at the start. */
  engines = $state.raw<EngineDecl[]>([]);
  /** The models the harnesses that list them told (Codex: `model/list`): the composer's menu of their agents. */
  engineModels = $state.raw<Partial<Record<EngineId, ToldModel[]>>>({});
  /** What the `claude` of each account told of its models: which take the mode `auto` (`modelTakes`). */
  accountModels = $state.raw<Record<string, AccountModels>>({});
  /** The harnesses whose program is found: the only ones the interface offers (Réglages › Comptes et harness lists them all). */
  enginesFound = $state.raw<EngineId[]>([]);
  /** The harnesses whose plugin is off or not installed (ESC-391): found perhaps, but not offered. */
  enginesOff = $state.raw<EngineId[]>([]);
  /** The harnesses not on for a project, by project (ESC-404): left out of its menus, or asked for first. */
  harnessScope = $state.raw<Record<string, HarnessScope>>({});
  /** The harnesses of a third party whose command does not run now (SEC-01, ESC-589): awaiting the agreement, or refused. */
  harnessLaunches = $state.raw<Partial<Record<EngineId, LaunchHeld>>>({});
  version = $state('');
  filesOpen = $state(false);
  filesScope = $state<'agent' | 'project'>('agent');
  /** Tab of the side panel: uncommitted files, the repository history, the pull request with its CI (the workflows are in the « Workspace », ESC-689). */
  panelTab = $state<'files' | 'history' | 'hosts'>('files');
  /** A text to put in an agent's composer without sending it (a door of the Workflow tab): taken by its composer, which then clears it. */
  composerPut = $state<{ agentId: string; text: string; replace?: boolean } | null>(null);
  /** How many messages went back to each agent's draft (`giveBack`): its composer reads the draft again. */
  draftReturned = $state<Record<string, number>>({});
  /** Side-by-side diffs (else unified), shared by the diff dialog and the split layout. */
  diffSplit = $state(readPref('diffSplit') === '1');
  showArchived = $state(false);
  /** The plan banner of an agent's conversation, open or folded, by agent (kept for the session; absent: open if the window is tall enough). */
  planOpen = $state<Record<string, boolean>>({});
  /**
   * The subagent whose conversation fills the main area in place of its agent's, by agent: the id of the call that
   * launched it (ESC-13). Absent or null: the agent's own conversation. Kept for the session.
   */
  subView = $state<Record<string, string | null>>({});
  /**
   * What was typed to a subagent through its agent (« Lui écrire »), by `${agentId}:${call}`: kept when the view is left
   * and after the subagent ended, for the message that was not sent.
   */
  subDrafts = $state<Record<string, string>>({});
  /**
   * Where the focus goes back to when a subagent's conversation is left (not reactive: read once, by the conversation that
   * comes back). `from`: the element that had the focus when the first conversation was opened from the agent's own;
   * `back`: that, once the view was closed by its breadcrumb or Escape (selecting an agent drops it: the composer has the focus then).
   */
  subFocus: { from: SubFocus | null; back: SubFocus | null } = { from: null, back: null };
  /** The list of an agent's subagents under its card, unfolded or folded by the reader, by agent (absent: unfolded while one runs). */
  subsOpen = $state<Record<string, boolean>>({});
  /**
   * The background task whose view fills the main area in place of its agent's conversation, by agent: Claude Code's id of
   * the task (ESC-14). Absent or null: the agent's own conversation. Kept for the session; never at the same time as
   * `subView` (opening one closes the other), and they share the memory of where the focus goes back to (`subFocus`).
   */
  taskView = $state<Record<string, string | null>>({});
  /** The list of an agent's background tasks under its card, unfolded or folded by the reader, by agent (absent: unfolded while one runs). */
  bgOpen = $state<Record<string, boolean>>({});
  modal = $state<Modal | null>(null);
  toasts = $state<Toast[]>([]);
  now = $state(Date.now());
  gitTick = $state(0);
  /** Each project's shared memory changed this many times (ESC-255): its settings' list reads it again. */
  memoryTicks = $state<Record<string, number>>({});
  /** Counts the changes of the box « À toi » the core told (ESC-510): the box reads itself again (App.svelte). */
  inboxTick = $state(0);
  /** The scope the click of the box's summary opens it on (ESC-513): the box takes it (App.svelte). */
  inboxScopeAsked = $state<'all' | 'project' | null>(null);
  /** The download of the vectors' model under way (ESC-254): bytes so far, of `total`; null when none is. */
  vectorsProgress = $state<{ done: number; total: number } | null>(null);
  /** The pose of the Windows barrier at the switching on of « Projet privé » (W8, WB-6), by project: where it is, its end. */
  barrierPose = $state<Record<string, { path: string | null; done: number; total: number; finished: boolean; refusal: string | null }>>({});
  update = $state<UpdateInfo | null>(null);
  /** « Mode hors ligne » (ESC-596), as the core holds it: on, and imposed by a policy of this device. */
  offline = $state<{ on: boolean; imposed: boolean }>({ on: false, imposed: false });
  /** Reads the mode again from the core (at the start, after a save of the settings). */
  async loadOffline() {
    const s = await api.offlineState().catch(() => null);
    if (s) this.offline = s;
  }
  /** When the automatic restart for the update comes (the backend warned of it), if one is planned. */
  restartAt = $state<number | null>(null);
  /** A version that did not install at the last try: told of once it is downloaded again. */
  failedUpdate = $state<string | null>(null);
  /** The files found unreadable at a start and recovered from their copies (ESC-469): told by a band until closed. */
  recovered = $state<Recovery[]>([]);
  /** The notice of the last brutal stop (ESC-81): told by a band until closed. */
  crash = $state<CrashNotice | null>(null);
  /** The copies taken back by hand from the screen of the copies (ESC-487): told by the same band until closed. */
  restored = $state<Restored[]>([]);
  /** The last download of an update that failed, until one goes through: Réglages › À propos says it (choice 13). */
  updateTrouble = $state<{ version: string; message: string; page: string | null } | null>(null);
  focusComposer = $state(0);
  /** Counts the asks to give the focus to the active pane when it is no agent (a terminal, a launch log, the editor). */
  paneFocus = $state(0);
  /**
   * The page of an agent's launch (ESC-311), as `devpage.svelte.ts` (which imports this module) tells it: `open`, in
   * the window and not in the « Pages » one (it can then go into a pane, ESC-419); `view`, its agent's view switched to
   * its page or back to its conversation.
   */
  pages: { open: (key: string) => boolean; projectOf: (key: string) => string | null } = {
    open: () => false,
    projectOf: () => null,
  };
  /** The card of the agents' list to give the focus to (Ctrl+J), `n` counting the asks: the sidebar focuses it. */
  cardFocus = $state<{ id: string; n: number }>({ id: '', n: 0 });
  /** Ctrl+Shift+N: the menu « Harness » of « Nouvel agent » opens (the sidebar watches it). */
  newAgentMenu = $state(0);
  /** « … » in an agent's header: the sidebar opens the agent's menu (its card's right click) at this place. */
  agentMenuAsk = $state<{ id: string; x: number; y: number; seq: number; folded?: HeaderFolded } | null>(null);
  /** Counts the projects and agents chosen, the one on screen again included: its project's tab comes back into view. */
  chosen = $state(0);
  /**
   * Agents that asked a question, finished or failed while not on screen, and that the user
   * has not looked at since: their project tab and their card blink.
   */
  attention = $state<Record<string, true>>({});
  /** Every project's tickets, by id. */
  tickets = $state<Record<string, Ticket>>({});
  /** The scheduled tasks of every project (ESC-448), in the order they were made. */
  scheduled = $state<ScheduledTask[]>([]);
  /** Projects whose board fills the main area (not saved). */
  board = $state<Record<string, boolean>>({});
  /** Projects whose Docs tab (ESC-258) fills the main area, in place of the agents and the board (not saved). */
  docs = $state<Record<string, boolean>>({});
  /** Projects whose « Pull requests » view (ESC-65) fills the main area, in place of the agents (not saved). */
  prs = $state<Record<string, boolean>>({});
  /** Projects whose « Workspace » (the canvas of the agents) fills the main area, in place of the other views (not saved). */
  workspace = $state<Record<string, boolean>>({});
  /** « Vue d’ensemble » shows the « Workspace » of every project in place of its list (not saved). */
  overviewCanvas = $state(false);
  /**
   * The diagram of a workflow open over the « Workspace » (ESC-689): from an agent's card, with its path; from
   * « Workflows » of the floating bar, without an agent (`agentId` null). Gone with the canvas.
   */
  workflowDiagram = $state<{ projectId: string; workflow: string; agentId: string | null } | null>(null);
  /** The reviews written by an agent (ESC-66), by project then by pull request. */
  prReviews = $state<Record<string, Record<number, AgentReview>>>({});
  /** The pull request whose view (ESC-457) fills the « Pull requests » view, by project: its number, its repository when
   * not the target's, and the tab it opens on (« Fichiers » for an agent's review, ESC-490). */
  prOpen = $state<Record<string, { number: number; hostRepo?: string; tab?: PrTab } | null>>({});
  /** How many times each pull request changed on the host (`prChanged`), by `<project>#<number>`: its view reads it again. */
  prChanges = $state<Record<string, number>>({});
  /** The drafts of the comments and answers of the pull requests' views, by `prthreads.draftKey` (ESC-474): kept until sent,
   * whatever tab or pull request is shown. */
  prDrafts = $state<Record<string, string>>({});
  /** The word of each project's code host for a pull request (« PR », « MR » on GitLab), once read (ESC-65). */
  prWords = $state<Record<string, string>>({});
  /**
   * Each project's code host as last read (ESC-390): null for none, and then no « PR » tab in the sidebar nor
   * « Environnements » on the board; absent while it is not read yet.
   */
  codeHosts = $state<Record<string, CodeHost | null>>({});
  /** The space of the Docs tab each project shows: the spec, the decisions or the documents. */
  docsSpace = $state<Record<string, DocsSpaceId>>({});
  /** The page of the spec each project shows; none: the map of the subjects. */
  docsPage = $state<Record<string, string | null>>({});
  /** The discussion (its agent's id) each project's Docs tab shows (ESC-261); none: the space chosen. */
  docsDiscussion = $state<Record<string, string | null>>({});
  /** A page of the spec just made: it opens to be written. */
  docsEdit = $state<string | null>(null);
  /** Why no ticket of a project's board starts (its target branch has no commit yet, or is gone), by project. */
  boardIssues = $state<Record<string, string>>({});
  /** The environments of each project's host as last read (ESC-67), by project id. */
  environments = $state<Record<string, ProjectEnvironments>>({});
  /** The board of a project shows its view « Environnements » in place of its tickets (ESC-67), by project id. */
  envView = $state<Record<string, boolean>>({});
  /** The CI of each project's target branch as last read (ESC-63): the pill of its board's header. */
  targetCi = $state<Record<string, BranchCi>>({});
  /** Where « Réparer la barrière » is (WB-5), while it runs: the folder, done of total. */
  barrierRepair = $state<{ path: string; done: number; total: number } | null>(null);
  /** What each project's docs have to share (ESC-257), by project id: the status bar says « N changements à partager ». */
  docsShare = $state<Record<string, { pending: number; conflict: DocsConflict | null }>>({});
  /** The pages of each project being compared to the code (ESC-263). */
  docsComparing = $state<Record<string, string[]>>({});
  /** Each time a project's docs on the team server changed on this machine (TS-9): the Docs read them again. */
  teamDocsTick = $state<Record<string, number>>({});
  /** The projects whose docs are on the team server, as last read (TS-9): the status bar says so, not a branch. */
  teamDocsOn = $state<Record<string, boolean>>({});
  /** Why no ticket of any board starts for now (a quota window, a usage limit), as the backend says. */
  autopilotPause = $state<AutopilotPause | null>(null);
  /** The same for the paused projects that prefer an account, by project (they wait for that account alone). */
  projectPauses = $state<Record<string, AutopilotPause>>({});
  /** The external ticket systems' accounts (their secrets stay in the backend). */
  accounts = $state<AccountView[]>([]);
  editor = $state<Record<string, EditorState>>({});
  /** The languages as the backend resolved them from the settings (the system's is named in « Réglages »). */
  lang = $state<LangInfo>({ ui: 'fr', system: 'fr', claude: 'fr' });

  project = $derived(this.projects.find((p) => p.id === this.ui.activeProject) ?? null);
  /** Whether the feature `f` is on (F-1, ESC-550): the core's switches, in the settings (`lib/features.ts`). */
  feature(f: Feature): boolean {
    return featureOn(this.settings, f);
  }
  /**
   * Whether the part `part` of the project `projectId` is on (ESC-658): the feature of the app it is of, and its own
   * switch there (`lib/parts.ts`). A project unknown has every part the app has.
   */
  partOn(projectId: string | null | undefined, part: Part): boolean {
    const f = PART_FEATURE[part];
    if (f && !this.feature(f)) return false;
    return partOn(
      this.projects.find((p) => p.id === projectId),
      part,
    );
  }
  /**
   * The board of the project on screen is shown: never while the Kanban is off (F-1), nor its project's (ESC-658), nor
   * under its « Workspace ».
   */
  boardOn = $derived(
    this.ui.view === 'project' &&
      !!this.project &&
      !!this.board[this.project.id] &&
      !this.workspace[this.project.id] &&
      this.partOn(this.project.id, 'kanban'),
  );
  /** The Docs tab of the project on screen is shown (ESC-258): never while the Docs space is off (F-1), nor its project's. */
  docsOn = $derived(
    this.ui.view === 'project' &&
      !!this.project &&
      !!this.docs[this.project.id] &&
      !this.boardOn &&
      !this.workspace[this.project.id] &&
      this.partOn(this.project.id, 'docs'),
  );
  /** The « Pull requests » view of the project on screen is shown (ESC-65). */
  prsOn = $derived(
    this.ui.view === 'project' &&
      !!this.project &&
      !!this.prs[this.project.id] &&
      !this.boardOn &&
      !this.docsOn &&
      !this.workspace[this.project.id],
  );
  /** The « Workspace » of the project on screen is shown: the canvas of its agents. */
  workspaceOn = $derived(this.ui.view === 'project' && !!this.project && !!this.workspace[this.project.id]);
  /** The « Workspace » of every project is shown, over « Vue d’ensemble ». */
  overviewCanvasOn = $derived(this.ui.view === 'overview' && this.overviewCanvas);
  /** The editor of the project on screen is open, and on screen: the statistics hide it. */
  editorOn = $derived(
    this.ui.view === 'project' &&
      !!(this.project && this.editor[this.project.id]?.on) &&
      !this.workspace[this.project.id] &&
      this.feature('editor'),
  );
  split = $derived(this.ui.layout === 'split');
  /** Estimated cost of the turns running now (their exact cost joins `usage.todayCost` at their end). */
  liveCost = $derived(Object.values(this.agents).reduce((sum, a) => sum + (a.liveCost ?? 0), 0));
  /**
   * The harnesses the agents run on (archived ones aside), worked out once per change of an agent (ESC-829): the mark of
   * each card reads it, where each worked it out from all the agents, at each change of any of them.
   */
  engineSet = $derived(
    new Set(
      Object.values(this.agents)
        .filter((a) => !a.archived)
        .map((a) => a.engine ?? 'claude'),
    ),
  );
  /** Agents run on two harnesses at least: a yes or no, which the marks follow without running again at each change. */
  severalEngines = $derived(this.engineSet.size > 1);
  /**
   * Each agent's ticket (`ticketOf`), worked out once per change of the tickets (ESC-829): a card reads its own, where
   * each looked through all the tickets.
   */
  private ticketByAgent = $derived.by(() => {
    const m = new Map<string, Ticket>();
    for (const t of Object.values(this.tickets)) {
      if (!t.agentId) continue;
      const kept = m.get(t.agentId);
      // The first one « En cours » or « En revue », else the last one.
      if (!kept || (kept.column !== 'doing' && kept.column !== 'review')) m.set(t.agentId, t);
    }
    return m;
  });

  /** What the sidebar lists for the project on screen: its agents that are not archived, folders and order applied. */
  projectItems = $derived.by(() => {
    const p = this.project;
    if (!p) return [] as SidebarItem[];
    return sidebarItems(
      p,
      Object.values(this.agents).filter((a) => a.projectId === p.id && !a.archived),
    );
  });

  /** The agents of the project on screen, in the order the sidebar shows them. */
  projectAgents = $derived(shownAgents(this.projectItems));

  archivedAgents = $derived.by(() => {
    const p = this.project;
    if (!p) return [] as Agent[];
    return Object.values(this.agents)
      .filter((a) => a.projectId === p.id && a.archived)
      .sort((a, b) => b.lastActivity - a.lastActivity);
  });

  agent = $derived.by(() => {
    const p = this.project;
    if (!p) return null;
    const sel = this.ui.selectedAgent[p.id];
    const a = sel ? this.agents[sel] : undefined;
    if (a && a.projectId === p.id) return a;
    // The oldest agent that is not archived, as before the folders: not the first one drawn, which moves with what waits.
    return (
      Object.values(this.agents)
        .filter((x) => x.projectId === p.id && !x.archived)
        .sort((x, y) => x.createdAt - y.createdAt)[0] ?? null
    );
  });

  term = $derived.by(() => {
    const p = this.project;
    if (!p) return null;
    const id = this.selectedTerm[p.id];
    return this.terminals.find((t) => t.id === id) ?? null;
  });

  /** The browser whose page fills the main area (ESC-657), if any: its key, while it is open. */
  pageShown = $derived.by(() => {
    const p = this.project;
    if (!p) return null;
    const key = this.selectedPage[p.id];
    return key && this.pages.open(key) && this.pages.projectOf(key) === p.id ? key : null;
  });

  /** The launch command whose log fills the main area, if any: one of the project's, or a step of an agent's recipe. */
  runCommand = $derived.by(() => {
    const p = this.project;
    if (!p) return null;
    const id = this.selectedLaunch[p.id];
    if (!id) return null;
    return this.launchOf(p, id);
  });

  /** The launch command `id` of the project `p`: one of its own, or a step of an agent's recipe. */
  launchOf(p: Project, id: string) {
    return (
      p.runCommands.find((c) => c.id === id) ??
      worktreeCommand(id, p, this.agents) ??
      testCommand(id, this.agents, this.shells[0]?.id ?? '')
    );
  }

  /**
   * The split screen of the project on screen (ESC-392), without the contents gone since (an agent archived, a terminal
   * closed); null: one content fills the work area.
   */
  panes = $derived.by(() => {
    const p = this.project;
    const raw = p ? this.ui.panes?.[p.id] : undefined;
    return p && raw ? prunePanes(raw, (x) => this.paneExists(p, x)) : null;
  });
  /** The panes are on screen: the Kanban, the pull requests and the Docs cover them (they come back when those close). */
  panesOn = $derived(this.ui.view === 'project' && !!this.panes && !this.boardOn && !this.docsOn && !this.prsOn && !this.workspaceOn);
  /** The content shown alone in the work area, which a content dropped beside it splits (null: none, or a wide view). */
  singleItem = $derived.by((): PaneItem | null => {
    const p = this.project;
    if (!p || this.ui.view !== 'project' || this.panesOn || this.boardOn || this.docsOn || this.prsOn || this.workspaceOn) return null;
    if (this.editorOn) return { kind: 'editor' };
    if (this.runCommand) return { kind: 'launch', id: this.selectedLaunch[p.id]! };
    if (this.term) return { kind: 'term', id: this.term.id };
    if (this.pageShown) return { kind: 'page', id: this.pageShown };
    if (this.agent) return { kind: 'agent', id: this.agent.id };
    return null;
  });
  /** The editor is the content that has the keyboard: alone on screen, or in the active pane. */
  editorActive = $derived(this.panesOn ? this.panes?.active === 'editor' : this.editorOn);
  /**
   * The keys that answer a request go to `agentId`'s: shown alone, or in the active pane. On the « Workspace », to none:
   * several cards may wait at once, one answers them by a click or by Tab.
   */
  keysFor(agentId: string): boolean {
    if (this.workspaceOn || this.overviewCanvasOn) return false;
    return !this.panesOn || this.panes?.active === `agent:${agentId}`;
  }
  /** The agents on screen: the one shown alone, or those of the panes. */
  shownAgents = $derived.by((): string[] => {
    if (this.panesOn && this.panes) return leaves(this.panes.root).flatMap((x) => (x.kind === 'agent' ? [x.id] : []));
    return this.agentShown ? [this.agentShown.id] : [];
  });

  /** The agent whose conversation is on screen: its project's view, without the board, the editor, a run or a terminal over it. */
  agentShown = $derived(
    this.panesOn && this.panes
      ? this.panes.active.startsWith('agent:')
        ? (this.agents[this.panes.active.slice(6)] ?? null)
        : null
      : this.ui.view === 'project' &&
          !this.term &&
          !this.pageShown &&
          !this.runCommand &&
          !this.editorOn &&
          !this.boardOn &&
          !this.prsOn &&
          !this.workspaceOn
        ? this.agent
        : null,
  );

  /** What else goes when the backend removes an agent: what other modules (the launches' logs) hold of it. */
  private removalHooks = new Set<(agentId: string) => void>();
  /** What goes stale when an agent's launch recipe changes: its test launches, kept by the index of their step. */
  private recipeHooks = new Set<(agentId: string) => void>();
  /** What is over when an agent's ticket goes "Terminé": its test launches. */
  private ticketDoneHooks = new Set<(agentId: string) => void>();
  /** What follows a launch's page (ESC-311): its loads, its links opened outside. */
  private devPageHooks = new Set<(e: PageEvent) => void>();
  private agentPageHooks = new Set<(e: AgentPageEvent) => void>();
  /** What follows a browser an agent opened (ESC-678). */
  private browserOpenedHooks = new Set<(e: BrowserOpened) => void>();
  /** What must be written before the app restarts by itself for an update (the composers' drafts). */
  private restartHooks = new Set<() => void>();
  private turnEndHooks = new Set<(agentId: string) => void>();

  /** `f` runs when the backend removes an agent, before the state forgets it. Returns what unregisters it. */
  onAgentRemoved(f: (agentId: string) => void) {
    this.removalHooks.add(f);
    return () => void this.removalHooks.delete(f);
  }

  /** `f` runs when an agent's turn ends, after the state has its new self. Returns what unregisters it. */
  onTurnEnded(f: (agentId: string) => void) {
    this.turnEndHooks.add(f);
    return () => void this.turnEndHooks.delete(f);
  }

  /** `f` runs when an agent the window knows gets another launch recipe. Returns what unregisters it. */
  onRecipeChanged(f: (agentId: string) => void) {
    this.recipeHooks.add(f);
    return () => void this.recipeHooks.delete(f);
  }

  /** `f` runs at each event of an agent's page (AP-3). Returns what unregisters it. */
  onAgentPage(f: (e: AgentPageEvent) => void) {
    this.agentPageHooks.add(f);
    return () => void this.agentPageHooks.delete(f);
  }

  /** `f` runs at each event of a launch's page (ESC-311). Returns what unregisters it. */
  onDevPage(f: (e: PageEvent) => void) {
    this.devPageHooks.add(f);
    return () => void this.devPageHooks.delete(f);
  }

  /** `f` runs when an agent opened a browser, or showed one again (ESC-678). Returns what unregisters it. */
  onBrowserOpened(f: (e: BrowserOpened) => void) {
    this.browserOpenedHooks.add(f);
    return () => void this.browserOpenedHooks.delete(f);
  }

  /** `f` runs, with its agent, when a ticket goes "Terminé". Returns what unregisters it. */
  onTicketDone(f: (agentId: string) => void) {
    this.ticketDoneHooks.add(f);
    return () => void this.ticketDoneHooks.delete(f);
  }

  /**
   * The page's process ended while it showed a project (ESC-290): the page came back without it, and offers it again.
   * Never opened by itself, a page that crashes on it would crash again at each load.
   */
  tellPageCrash(crash: { projectId: string | null; agentId: string | null }) {
    const project = crash.projectId ? this.projects.find((p) => p.id === crash.projectId) : undefined;
    if (!project) {
      this.toast(t('shell.pageCrash.other'), 'error');
      return;
    }
    const reopen = () => {
      if (crash.agentId && this.agents[crash.agentId]) this.selectAgent(crash.agentId);
      else this.selectProject(project.id);
    };
    this.toast(
      t('shell.pageCrash.project', { project: project.name }),
      'error',
      { label: t('shell.pageCrash.reopen'), onClick: reopen },
      60_000,
    );
  }

  /** A version that did not install: the app restarts no more by itself for it, the user tries again or not. */
  tellFailedUpdate(version: string) {
    // The update's window, open, already says why its restart failed.
    if (this.modal?.kind === 'update') return;
    this.toast(t('shell.update.failed', { version }), 'error', {
      label: t('common.retry'),
      onClick: () => {
        // Its window shows an update downloaded only: without one, it would be an empty dialog keeping every key.
        if (!this.update?.ready) {
          this.toast(t('shell.update.notReady', { version }));
        } else if (!this.openFromToast({ kind: 'update' })) {
          this.tellFailedUpdate(version);
        }
      },
    });
  }

  /**
   * Opens `modal` from a toast's button, unless a dialog is open: the toasts are above the dialogs, and what is typed in
   * the one open (a commit's message) would be lost. False when it did not, the toast to be shown again for later.
   */
  private openFromToast(modal: Modal): boolean {
    if (this.modal) return false;
    this.modal = modal;
    return true;
  }

  /** Dialogs whose answer is given (a choice running or made, a commit under way or made), by identity. */
  private answered = new WeakSet<Modal>();

  /**
   * `modal` has its answer (`yes`), or has it no more (a commit git refused): once another dialog that took its place
   * is cancelled, an answered one does not come back to be answered twice.
   */
  markAnswered(modal: Modal | null, yes = true) {
    if (!modal) return;
    if (yes) this.answered.add(modal);
    else this.answered.delete(modal);
  }

  /** Whether `modal` comes back once a dialog that took its place is cancelled. */
  private comesBack(modal: Modal): boolean {
    if (this.answered.has(modal)) return false;
    // The update's window shows an update downloaded only: without one, an empty dialog keeping every key.
    return modal.kind !== 'update' || !!this.update?.ready;
  }

  /** `f` runs when the backend warns of an automatic restart, before the app stops. Returns what unregisters it. */
  onRestartWarned(f: () => void) {
    this.restartHooks.add(f);
    return () => void this.restartHooks.delete(f);
  }

  /** Each hook on its own: one that throws neither stops the others nor what the state does next. */
  private runHooks(hooks: Set<(agentId: string) => void>, agentId: string) {
    for (const f of hooks) {
      try {
        f(agentId);
      } catch (e) {
        console.error(e);
      }
    }
  }

  private uiTimer: ReturnType<typeof setTimeout> | undefined;
  /** The view « Vue d’ensemble » covers, which closing it goes back to (the project's, after a start on it). */
  private overviewFrom = 'project';
  /** The view the box « À toi » covers, which closing it goes back to. */
  private inboxFrom = 'project';
  /** Events received while the initial snapshot is in flight (newer than the snapshot). */
  private early: UiEvent[] | null = null;
  private toastId = 0;

  /** The band of the recovered files closed: forgotten here and in the data folder (the files set aside stay). */
  dismissRecovery() {
    this.recovered = [];
    this.restored = [];
    api.dismissRecovery().catch((e) => this.toast(errorText(e), 'error'));
  }

  /** The band of a brutal stop closed (ESC-81). */
  dismissCrash() {
    this.crash = null;
    api.dismissCrash().catch((e) => this.toast(errorText(e), 'error'));
  }

  /** « Reprendre » on the band of a brutal stop: one agent, or all those not resumed. */
  crashResume(agent: string | null) {
    api.crashResume(agent).catch((e) => this.toast(errorText(e), 'error'));
  }

  async init() {
    this.early = [];
    // On a server, the voice's settings are this computer's (ESC-538): read before the state is taken.
    await transportReady;
    await loadPosteVoice();
    const s = await api.subscribe((e) => (this.early ? this.early.push(e) : this.onEvent(e)));
    // First: what is shown from here on is written in it.
    if (s.lang) this.takeLang(s.lang);
    this.takeState(s);
    void overseer.load();
    // Read by the loop of the pull requests a little after the start: what it read already, those the events bring after.
    api
      .targetCis()
      .then((m) => (this.targetCi = { ...m, ...this.targetCi }))
      .catch(() => {});
    this.attention = {};
    this.ui = {
      ...s.ui,
      view: s.ui.view || 'project',
      selectedAgent: s.ui.selectedAgent ?? {},
      panes: readPanes(s.ui.panes),
      prSeen: readSeens(s.ui.prSeen),
      prViewed: keptViewed(s.ui.prViewed),
    };
    this.overviewFrom = 'project';
    if (!this.ui.activeProject || !this.projects.some((p) => p.id === this.ui.activeProject)) {
      // Never the one the page crashed on (ESC-290): it is offered again, not opened.
      this.ui.activeProject = this.projects.find((p) => p.id !== s.pageCrash?.projectId)?.id ?? null;
    }
    this.restartAt = s.restartAt ?? null;
    this.failedUpdate = s.failedUpdate ?? null;
    this.recovered = s.recovered ?? [];
    this.restored = s.restored ?? [];
    this.crash = s.crash ?? null;
    if (s.pageCrash) this.tellPageCrash(s.pageCrash);
    // The first launch's journey (ESC-504): open on a new installation, or left half-way; never imposed on a device set
    // up. It asks the mode of the new agents and the statistics itself; the user's name for the team waits for the first
    // share (choice O8). Out of it, the statistics not answered are asked as before: at each start on an installation
    // that never saw the journey, once more when they were passed in it.
    takeOnboarding(s.onboarding);
    if (!s.onboarding?.open) {
      if (s.onboarding?.askTelemetryAgain) {
        this.modal = { kind: 'telemetry' };
        void api.onboardingAct({ kind: 'telemetryAskedAgain' }).catch(() => {});
      } else if (!s.onboarding?.started && s.settings.telemetry === null) this.modal = { kind: 'telemetry' };
    }
    if (s.installed) {
      const { version, notes } = s.installed;
      const tell = () =>
        this.toast(t('shell.update.installed', { version }), 'ok', {
          label: t('shell.update.seeNotes'),
          onClick: () => {
            if (!this.openFromToast({ kind: 'notes', version, notes })) tell();
          },
        });
      tell();
    }
    const early = this.early;
    this.early = null;
    for (const e of early) this.onEvent(e);
    this.ready = true;
    // On the remote API, after a cut (or a queue the core let overflow): the state read again whole.
    onStale(() => void this.resync());
    void this.reopenView();
    setInterval(() => (this.now = Date.now()), 1000);
    // The conversations out of sight leave the window's memory after a while, read again when shown.
    setInterval(() => releaseIdle(Date.now(), (id) => this.atWork(id)), 60_000);
  }

  /** What the core holds, as a snapshot gives it (the start, and a reading again after a cut). */
  private takeState(s: InitialState) {
    this.projects = s.projects;
    this.agents = Object.fromEntries(s.agents.map((a) => [a.id, a]));
    this.tickets = Object.fromEntries((s.tickets ?? []).map((t) => [t.id, t]));
    this.scheduled = s.scheduled ?? [];
    this.boardIssues = { ...s.boardIssues };
    this.setupOutput = { ...s.setupOutput };
    this.autopilotPause = s.autopilotPause ?? null;
    this.projectPauses = s.projectPauses ?? {};
    this.accounts = s.accounts ?? [];
    this.settings = withPosteVoice(s.settings);
    // « Mode hors ligne » (ESC-596): as chosen, until the core says whether a policy imposes it.
    this.offline = { on: !!s.settings.offline, imposed: false };
    void this.loadOffline();
    this.usage = s.usage;
    this.git = s.git;
    this.shells = s.shells;
    this.claudeFound = s.claudeFound;
    this.claudePathFound = s.claudePathFound ?? s.claudeFound;
    this.version = s.version;
    setLocks(s.locks, s.teamLocks);
    this.models = s.models;
    this.engines = s.engines ?? [];
    this.engineModels = s.engineModels ?? {};
    this.accountModels = s.accountModels ?? {};
    this.enginesFound = s.enginesFound ?? (s.claudeFound ? ['claude'] : []);
    this.enginesOff = s.enginesOff ?? [];
    this.harnessScope = s.harnessScope ?? {};
    this.harnessLaunches = s.harnessLaunches ?? {};
    if (s.sources) setSources(s.sources);
  }

  /**
   * The state read again whole (ESC-495): the window on the remote API came back after a cut, or the core let events go
   * for a slow reading. The core's state as it is now, the window's own choices kept (the view, the agent chosen) and
   * given back to the core, whose memory of them for this client went with the connection; the terminals that ended
   * meanwhile said ended.
   */
  async resync() {
    this.early = [];
    let s: InitialState;
    try {
      s = await api.subscribe((e) => (this.early ? this.early.push(e) : this.onEvent(e)));
    } catch {
      // Cut again: the next connection reads it.
      this.early = null;
      return;
    }
    if (s.lang) this.takeLang(s.lang);
    this.takeState(s);
    for (const x of s.exitedTerminals ?? []) {
      if (this.terminals.some((term) => term.id === x.id) && !(x.id in this.exitedTerms)) {
        this.onEvent({ type: 'terminalExit', id: x.id, code: x.code });
      }
    }
    const early = this.early ?? [];
    this.early = null;
    for (const e of early) this.onEvent(e);
    api.setUi($state.snapshot(this.ui)).catch(() => {});
  }

  /**
   * The VS Code view's tabs, kept when the window was reloaded for VS Code to speak Escouade's new language (ESC-472):
   * the editor opened again on the tab shown last, the view opening the others of its project (`reopening`).
   */
  private async reopenView() {
    const tabs = takeTabs().filter((t) => this.projects.some((p) => p.id === t.projectId));
    const last = tabs.at(-1);
    if (!last) return;
    reopening.tabs = tabs.filter((t) => t.projectId === last.projectId);
    await this.openEditor({ projectId: last.projectId, source: last.source });
  }

  /** The languages the backend resolved: the interface switches to its own at once, without reloading. */
  private takeLang(lang: LangInfo) {
    this.lang = lang;
    setLang(lang.ui);
  }

  /**
   * An agent working, or waiting for an answer (a pending request always comes with « waiting »): its conversation
   * stays in the window's memory, out of sight too.
   */
  private atWork(id: string): boolean {
    const a = this.agents[id];
    return !!a && atWork(a);
  }

  private onEvent(e: UiEvent) {
    // The discovery of the features (ESC-506) read again when the real state may have done one.
    discoverHears(e.type);
    // A proposal of a feature switched off may be due (F-3, ESC-558).
    offersHear(e.type);
    // What Escouade puts in the box « À toi » follows its sources (ESC-513); the MCP server off, there is no box.
    if (this.settings.mcpEnabled) inboxViews.take(e);
    switch (e.type) {
      case 'agent': {
        const prev = this.agents[e.agent.id];
        const newRecipe = prev && JSON.stringify(prev.recipe ?? null) !== JSON.stringify(e.agent.recipe ?? null);
        this.agents[e.agent.id] = e.agent;
        // The task it shows is gone from its plan (a new session starts it again): the view has nothing to show.
        const shown = this.taskView[e.agent.id];
        if (shown && !bgRow(e.agent.plan, shown)) this.closeTask(e.agent.id);
        this.noteAttention(prev, e.agent);
        if (newRecipe) this.runHooks(this.recipeHooks, e.agent.id);
        if (prev && atWork(prev) && !atWork(e.agent)) this.runHooks(this.turnEndHooks, e.agent.id);
        // Its setup is over: what it wrote is in its log (and its failure in the conversation).
        if (!e.agent.setup) this.dropSetupOutput(e.agent.id);
        // Archived: its pane, if it has one, goes to another agent (ESC-399).
        if (e.agent.archived && !prev?.archived) this.settlePanes();
        // A deletion its maker asks for (ESC-511): told once, by a toast; its card keeps it, no dialog opens by itself.
        if (prev && !prev.deleteAsk && e.agent.deleteAsk) this.tellDeleteAsk(e.agent);
        break;
      }
      case 'review':
        // The review of its turn changed (LR-1): the editor that follows it shows what it wrote (LR-2).
        follow.told(e.agentId);
        break;
      case 'agentRemoved':
        this.runHooks(this.removalHooks, e.id);
        follow.forget(e.id);
        workflows.drop(e.projectId, e.id);
        delete this.agents[e.id];
        delete this.attention[e.id];
        this.dropSetupOutput(e.id);
        dropConversation(e.id);
        this.forgetEditorSource(e.projectId, e.id);
        this.settlePanes();
        break;
      case 'ticket': {
        const prev = this.tickets[e.ticket.id];
        this.tickets[e.ticket.id] = e.ticket;
        this.noteTicketDone(prev, e.ticket);
        break;
      }
      case 'workflowTrack':
        workflows.take(e.track);
        break;
      case 'ticketRemoved':
        delete this.tickets[e.id];
        break;
      case 'scheduled':
        this.scheduled = e.tasks;
        break;
      case 'overseer':
        overseer.take(e.view);
        break;
      case 'crash':
        this.crash = e.notice;
        break;
      case 'project':
        this.replaceProject(e.project);
        // A launch removed leaves its pane.
        this.settlePanes();
        break;
      case 'devPage':
        for (const f of this.devPageHooks) f(e.page);
        break;
      case 'agentPage':
        for (const f of this.agentPageHooks) f(e.page);
        break;
      case 'browserOpened':
        for (const f of this.browserOpenedHooks) f(e.browser);
        break;
      case 'openUrl':
        // The page a pull request needs (a compare page to finish it): a failure is told, not lost.
        this.run(openUrl(e.url));
        break;
      case 'focusBoard':
        // The click of a ticket's notification.
        this.openBoard(e.projectId);
        break;
      case 'inboxOpen': {
        // The click of the box's summary (ESC-513): the box, on the project when the summary was of one alone.
        const one = e.projectId && this.projects.some((p) => p.id === e.projectId) ? e.projectId : null;
        if (one) this.ui.activeProject = one;
        this.inboxScopeAsked = one ? 'project' : 'all';
        this.openInbox('notification', this.inboxScopeAsked);
        break;
      }
      case 'focusPrs':
        // The click of a review asked of the user.
        this.openPrs(e.projectId);
        break;
      case 'prsRead':
        this.prsRead(e.projectId, e.numbers);
        break;
      case 'pluginSeeded':
        this.toast(e.text, 'ok');
        this.pluginsSeeded++;
        break;
      case 'pluginsAutoUpdated':
        // Said on the page Mises à jour and the tab Versions, not in a toast (ESC-700).
        this.pluginsSeeded++;
        break;
      case 'toast':
        // For want of an account (ESC-128): with « Ajouter un compte… ».
        if (missingAccountOf(e.text)) this.refused(e.text);
        else this.toast(e.text, 'info');
        break;
      case 'language':
        this.takeLang(e.lang);
        break;
      case 'locks':
        setLocks(e.locks, e.teams);
        // A policy changed while the app runs brought the settings within it (TS-12): taken, and by an open form.
        if (e.settings) this.takeSettings(e.settings);
        // The projects it brought within it came before (`project` events): an open form takes them.
        for (const f of this.#locked) f($state.snapshot(this.projects) as Project[]);
        break;
      case 'mcpStatus':
      case 'mcpDeclared':
      case 'mcpActivity':
        mcp.take(e);
        break;
      case 'deepLink':
        this.deepLinks++;
        break;
      case 'teams':
        void teams.load();
        break;
      case 'discoverChanged':
      case 'featureOffer':
        break;
      case 'voice':
        dictation.take(e.voice);
        conversation.take(e.voice);
        overseerVoice.take(e.voice);
        micMeter.take(e.voice);
        break;
      case 'docsShare':
        this.docsShare[e.projectId] = { pending: e.pending, conflict: e.conflict };
        break;
      case 'teamShare':
        teamShareRuns.take(e);
        break;
      case 'teamDocs':
        this.teamDocsTick[e.projectId] = (this.teamDocsTick[e.projectId] ?? 0) + 1;
        break;
      case 'docsCompared':
        this.docsComparing[e.projectId] = e.comparing;
        break;
      case 'prReview':
        this.gotPrReview(e.review);
        break;
      case 'prChanged': {
        const key = `${e.projectId}#${e.number}`;
        this.prChanges[key] = (this.prChanges[key] ?? 0) + 1;
        break;
      }
      case 'prReviewGone':
        if (this.prReviews[e.projectId]) delete this.prReviews[e.projectId][e.number];
        break;
      case 'environments':
        this.environments[e.environments.projectId] = e.environments;
        break;
      case 'codeHosts':
        this.readCodeHosts();
        break;
      case 'boardIssue':
        if (e.issue) this.boardIssues[e.projectId] = e.issue;
        else delete this.boardIssues[e.projectId];
        break;
      case 'targetCi':
        if (e.ci) this.targetCi[e.projectId] = e.ci;
        else delete this.targetCi[e.projectId];
        break;
      case 'barrierRepair':
        this.barrierRepair = { path: e.path, done: e.done, total: e.total };
        break;
      case 'autopilotPause':
        this.autopilotPause = e.pause;
        this.projectPauses = e.projects ?? {};
        break;
      case 'setupOutput':
        this.takeSetupOutput(e.agentId, e);
        break;
      case 'conv':
        applyConvOps(e.agentId, e.ops);
        // A request to edit asked or answered: the editor that follows the agent opens or closes it (LR-3).
        follow.conv(e.agentId, e.ops);
        break;
      case 'fsChanged':
        diskChanged({ projectId: e.projectId, paths: e.paths });
        break;
      case 'memory':
        this.memoryTicks[e.projectId] = (this.memoryTicks[e.projectId] ?? 0) + 1;
        break;
      case 'inbox':
        this.inboxTick++;
        break;
      case 'barrier':
        this.barrierPose[e.projectId] = { path: e.path, done: e.done, total: e.total, finished: e.finished, refusal: e.refusal };
        break;
      case 'vectorsDownload':
        this.vectorsProgress = { done: e.done, total: e.total };
        break;
      case 'git': {
        const had = this.git[e.projectId]?.hasRemote;
        this.git[e.projectId] = e.git;
        gitChanged(e.projectId);
        // A remote added or removed (`git remote add` in a terminal): its code host read again (ESC-390).
        if (had !== undefined && had !== e.git.hasRemote && e.projectId in this.codeHosts) void this.readCodeHost(e.projectId);
        if (e.projectId === this.ui.activeProject) this.gitTick++;
        break;
      }
      case 'usage':
        this.usage = e.usage;
        break;
      case 'resources':
        this.resources = e.resources;
        break;
      case 'models':
        this.models = e.models;
        break;
      case 'accounts':
        this.settings = { ...this.settings, accounts: e.accounts, engineOrder: e.engineOrder };
        this.readCodeHosts();
        break;
      case 'engineModels':
        this.engineModels = { ...this.engineModels, [e.engine]: e.models };
        break;
      case 'accountModels':
        this.accountModels = { ...this.accountModels, [e.account]: e.models };
        break;
      case 'focus':
        this.selectProject(e.projectId);
        if (e.agentId) {
          this.selectAgent(e.agentId);
          // The agent is the point of the notification: show it, not the editor.
          this.closeEditor(e.projectId);
        }
        break;
      case 'terminalExit':
        if (this.droppedTerms.delete(e.id)) break;
        this.exitedTerms[e.id] = e.code;
        this.onLaunchExit(e.id, e.code);
        break;
      case 'quitRequested': {
        // Cancelled, it goes back to the dialog it takes the place of (a commit's window keeps its message in it), unless
        // that one got its answer meanwhile; asked again while it asks, back to that same one.
        const open = this.modal;
        const again = open?.kind === 'confirm' && open.title === quitTitle();
        this.modal = {
          kind: 'confirm',
          title: quitTitle(),
          body: t('shell.quit.unsaved', { count: e.unsaved }),
          // As VS Code asks (ESC-464): saved first, the app quits; a file that does not save keeps it open.
          confirm: t('shell.quit.save'),
          onConfirm: async () => {
            if (await viewUnsaved.save(viewUnsaved.files)) await api.quit();
            else this.toast(t('editor.unsaved.notSaved'), 'error');
          },
          alt: { label: t('shell.quit.confirm'), onClick: () => api.quit() },
          onCancel: again
            ? open.onCancel
            : open
              ? () => {
                  if (this.comesBack(open)) this.modal = open;
                }
              : undefined,
        };
        break;
      }
      case 'updateFailed':
        this.failedUpdate = e.version;
        this.tellFailedUpdate(e.version);
        break;
      case 'updateRestart':
        this.restartAt = e.at;
        if (e.at !== null) {
          for (const f of this.restartHooks) {
            try {
              f();
            } catch (err) {
              console.error(err);
            }
          }
        }
        break;
    }
  }

  /**
   * Lines the step `step` of an agent's worktree setup wrote, its `total` so far counting them. A new step, or one
   * starting (no line yet), replaces what the window had; otherwise only the lines it does not have yet are taken (one
   * written while the window opened comes in its first state and again in an event).
   */
  private takeSetupOutput(agentId: string, { step, total, lines }: SetupOutput) {
    const had = this.setupOutput[agentId];
    let next: SetupOutput;
    if (!had || had.step !== step || total === 0) {
      next = { step, total, lines: lines.slice(-SETUP_LINES) };
    } else {
      const fresh = Math.min(total - had.total, lines.length);
      if (fresh <= 0) return;
      next = { step, total, lines: [...had.lines, ...lines.slice(lines.length - fresh)].slice(-SETUP_LINES) };
    }
    this.setupOutput = { ...this.setupOutput, [agentId]: next };
  }

  private dropSetupOutput(agentId: string) {
    if (!(agentId in this.setupOutput)) return;
    const rest = { ...this.setupOutput };
    delete rest[agentId];
    this.setupOutput = rest;
  }

  /** True when the user can see `id`'s conversation: selected, shown, window in front. */
  private onScreen(id: string): boolean {
    return this.shownAgents.includes(id) && (typeof document === 'undefined' || document.hasFocus());
  }

  /** An agent that comes to ask, finish or fail out of sight needs a look. */
  private noteAttention(prev: Agent | undefined, next: Agent) {
    if (!ALERT.has(next.status) || next.archived) {
      delete this.attention[next.id];
    } else if (
      prev &&
      prev.status !== next.status &&
      !this.onScreen(next.id) &&
      (next.status === 'waiting' || !this.ticketDoing(next.id))
    ) {
      this.attention[next.id] = true;
    }
  }

  /** The agent on screen has been seen (called whenever what is on screen may have changed). */
  /**
   * The harnesses looked for again, the PATH of today read first (ESC-186): one installed while the app runs is offered
   * without a restart. The window back in front, the menu « Harness » opened. Nothing said when it fails: what was found stays.
   */
  async refreshEngines(): Promise<void> {
    // The harnesses a plugin describes (PLG-6): one installed, removed or turned off since.
    const declared = await api.enginesDeclared().catch(() => null);
    if (declared && declared.map((e) => e.id).join() !== this.engines.map((e) => e.id).join()) this.engines = declared;
    const found = await api.enginesFoundNow().catch(() => null);
    if (found && found.join() !== this.enginesFound.join()) this.enginesFound = found;
    // Their plugins (ESC-391): one turned off, removed or installed since.
    const off = await api.enginesOffNow().catch(() => null);
    if (off && off.join() !== this.enginesOff.join()) this.enginesOff = off;
    // Project by project (ESC-404): one turned on or off for a project since.
    await this.refreshHarnessScope();
    await this.refreshHarnessLaunches();
  }

  /** The harnesses of a third party whose command does not run now, read again (SEC-01). Nothing said when it fails. */
  async refreshHarnessLaunches(): Promise<void> {
    const launches = await api.harnessLaunches().catch(() => null);
    if (launches && JSON.stringify(launches) !== JSON.stringify(this.harnessLaunches)) this.harnessLaunches = launches;
  }

  /** « Voir la commande… » (SEC-01, ESC-589): the whole command of `engine` for the agent `agentId`, to agree to or refuse. */
  askHarnessLaunch(engine: EngineId, agentId: string | null) {
    this.modal = { kind: 'harnessLaunch', engine, agentId };
  }

  markSeen() {
    for (const id of this.shownAgents) if (this.attention[id] && this.onScreen(id)) delete this.attention[id];
  }

  /** Agents of `projectId` that need a look. */
  attentionIn(projectId: string): Agent[] {
    return Object.keys(this.attention)
      .map((id) => this.agents[id])
      .filter((a) => a && a.projectId === projectId && !a.archived);
  }

  persistUi() {
    clearTimeout(this.uiTimer);
    this.uiTimer = setTimeout(() => api.setUi($state.snapshot(this.ui)).catch(() => {}), 250);
  }

  /** The settings window holds the tint while it is open (SettingsModal): the app's own comes back when it closes. */
  tintHeld = false;

  applyTheme() {
    // The settings window tints itself by its page (its scope): a project changed under it leaves its tint, which closing
    // it gives back to the app.
    if (this.tintHeld) return;
    applyTheme(this.ui.view === 'project' && this.project ? this.project.color : null);
  }

  selectProject(id: string) {
    this.ui.activeProject = id;
    this.ui.view = 'project';
    this.chosen++;
    this.persistUi();
  }

  openStats() {
    if (!this.feature('stats')) return;
    this.ui.view = 'stats';
    this.persistUi();
  }

  /** The statistics left for the project on screen (their feature off, F-1). */
  closeStats() {
    if (this.ui.view !== 'stats') return;
    this.ui.view = 'project';
    this.persistUi();
  }

  /** Shows the view Plugins (PLG-4, choice 213) in place of the project or the statistics. */
  openPlugins() {
    this.ui.view = 'plugins';
    this.persistUi();
  }

  /** Shows « Vue d’ensemble » (every agent of every project) in place of the project or the statistics. */
  openOverview() {
    if (this.ui.view === 'overview') return;
    this.overviewFrom = this.ui.view;
    this.ui.view = 'overview';
    // Opened again, it shows its list: its canvas was left with it.
    this.overviewCanvas = false;
    this.persistUi();
  }

  /** Shows the « Workspace » of every project over « Vue d’ensemble ». */
  openOverviewCanvas() {
    this.openOverview();
    this.overviewCanvas = true;
  }

  /** Back from the canvas of every project to the list of « Vue d’ensemble ». */
  closeOverviewCanvas() {
    this.overviewCanvas = false;
    this.workflowDiagram = null;
  }

  /** Goes back from « Vue d’ensemble » to the view it covered. */
  closeOverview() {
    if (this.ui.view !== 'overview') return;
    this.ui.view = this.overviewFrom;
    this.persistUi();
  }

  /**
   * Shows the box « À toi » (ESC-510, direction B: a view of every project, from the rail) in place of the project, the
   * statistics or « Vue d’ensemble »; never while the MCP server is off (the box is its own, docs/INBOX.md § 6).
   */
  openInbox(from: 'tile' | 'shortcut' | 'settings' | 'notification' = 'tile', scope: 'all' | 'project' = 'all') {
    if (this.ui.view === 'inbox' || !this.settings.mcpEnabled) return;
    this.inboxFrom = this.ui.view;
    this.ui.view = 'inbox';
    this.persistUi();
    api.inboxTrack('opened', { from, scope }).catch(() => {});
  }

  /** Goes back from the box to the view it covered (the project's when it covered nothing else). */
  closeInbox() {
    if (this.ui.view !== 'inbox') return;
    this.ui.view = this.inboxFrom === 'inbox' ? 'project' : this.inboxFrom;
    this.persistUi();
  }

  /** Its tile and Ctrl+Shift+J open the box, and close it when it is open. */
  toggleInbox(from: 'tile' | 'shortcut' = 'tile', scope: 'all' | 'project' = 'all') {
    if (this.ui.view === 'inbox') this.closeInbox();
    else this.openInbox(from, scope);
  }

  /** Its button and Ctrl+Shift+A open « Vue d’ensemble », and close it when it is open. */
  toggleOverview() {
    if (this.ui.view === 'overview') this.closeOverview();
    else this.openOverview();
  }

  /**
   * Opens the menu of the agent `id` under `el` (« … » of its header): the sidebar, which draws it, watches this.
   * `folded`: what the header, too narrow, no longer shows, which the menu then offers (ESC-166).
   */
  askAgentMenu(id: string, el: HTMLElement, folded?: HeaderFolded) {
    const r = el.getBoundingClientRect();
    this.agentMenuAsk = { id, x: r.left, y: r.bottom + 4, seq: (this.agentMenuAsk?.seq ?? 0) + 1, folded };
  }

  toggleLayout() {
    this.ui.layout = this.split ? '' : 'split';
    this.persistUi();
  }

  setDiffSplit(on: boolean) {
    this.diffSplit = on;
    writePref('diffSplit', on ? '1' : '0');
  }

  /**
   * Opens the conversation of the subagent `call` of the agent `agentId` in place of the agent's (and selects the agent).
   * Opened from the agent's own conversation, the element that has the focus now is where it goes back to.
   */
  openSubagent(agentId: string, call: string) {
    const from = this.focusFrom(agentId, call);
    this.selectAgent(agentId);
    if (this.agents[agentId]) {
      this.subView[agentId] = call;
      this.subFocus.from = from;
    }
  }

  /**
   * Where the focus goes back to once the view opened on `call` is left: the element that has it now when no view of the
   * agent was open (the conversation is where it comes from), else the one remembered, whichever view it was.
   */
  private focusFrom(agentId: string, call: string): SubFocus | null {
    if (this.subView[agentId] || this.taskView[agentId]) return this.subFocus.from;
    const active = document.activeElement;
    return {
      agentId,
      call,
      el: active instanceof HTMLElement && active !== document.body ? active : null,
      opener: active instanceof HTMLElement ? (active.dataset.openFrom ?? null) : null,
    };
  }

  /** Back to the agent's own conversation, where the focus goes back to (`takeFocusBack`). */
  closeSubagent(agentId: string) {
    this.subView[agentId] = null;
    this.leaveView(agentId);
  }

  /**
   * A view of `agentId` is left. The memory of the focus is one for the whole window: it is touched only when it is that
   * agent's (`from`: it goes to `back`; `back` left behind is dropped). A view closed out of sight (the task of an agent in the
   * background is gone from its plan) leaves the memory of the view that is on screen as it is.
   */
  private leaveView(agentId: string) {
    const { from, back } = this.subFocus;
    const mine = from?.agentId === agentId;
    if (!mine && back?.agentId !== agentId) return;
    this.subFocus = { from: mine ? null : from, back: mine ? from : null };
  }

  /**
   * Opens the view of the background task `task` (a task of Claude Code, or a workflow) of the agent `agentId` in place of
   * the agent's conversation (and selects the agent), closing the conversation of a subagent if one was open.
   */
  openTask(agentId: string, task: string) {
    const from = this.focusFrom(agentId, task);
    this.selectAgent(agentId);
    if (this.agents[agentId]) {
      this.taskView[agentId] = task;
      this.subFocus.from = from;
    }
  }

  /** Back to the agent's own conversation, where the focus goes back to (`takeFocusBack`). */
  closeTask(agentId: string) {
    this.taskView[agentId] = null;
    this.leaveView(agentId);
  }

  /** Where the focus goes back to, once, when the conversation of `agentId` is drawn again after `closeSubagent`. */
  takeFocusBack(agentId: string): SubFocus | null {
    const { back } = this.subFocus;
    if (back?.agentId !== agentId) return null;
    this.subFocus.back = null;
    return back;
  }

  /** Selecting an agent shows its own conversation, not one of its subagents'. */
  selectAgent(id: string) {
    const a = this.agents[id];
    if (!a) return;
    // Opened is seen, even under the editor that stays open over it (`markSeen` sees nothing then).
    delete this.attention[id];
    if (this.subView[id]) this.subView[id] = null;
    if (this.taskView[id]) this.taskView[id] = null;
    this.subFocus = { from: null, back: null };
    if (this.ui.activeProject !== a.projectId) this.ui.activeProject = a.projectId;
    this.ui.view = 'project';
    this.ui.selectedAgent[a.projectId] = id;
    this.selectedTerm[a.projectId] = null;
    this.selectedPage[a.projectId] = null;
    this.selectedLaunch[a.projectId] = null;
    this.board[a.projectId] = false;
    this.docs[a.projectId] = false;
    this.workspace[a.projectId] = false;
    this.prs[a.projectId] = false;
    const ed = this.editor[a.projectId];
    if (ed?.on) {
      ed.source = a.worktree ? a.id : 'project';
      ed.places[ed.source] ??= { open: [], active: null, expanded: {} };
    }
    this.paneShow(a.projectId, { kind: 'agent', id });
    this.persistUi();
    this.focusComposer++;
    this.chosen++;
  }

  selectTerm(id: string | null) {
    const p = this.project;
    if (!p) return;
    this.selectedTerm[p.id] = id;
    if (id) {
      this.selectedPage[p.id] = null;
      this.selectedLaunch[p.id] = null;
      this.board[p.id] = false;
      this.docs[p.id] = false;
      this.workspace[p.id] = false;
      this.prs[p.id] = false;
      this.closeEditor(p.id);
      this.paneShow(p.id, { kind: 'term', id });
    }
  }

  selectLaunch(commandId: string | null) {
    const p = this.project;
    if (!p) return;
    this.selectedLaunch[p.id] = commandId;
    if (commandId) {
      this.selectedTerm[p.id] = null;
      this.selectedPage[p.id] = null;
      this.board[p.id] = false;
      this.docs[p.id] = false;
      this.workspace[p.id] = false;
      this.prs[p.id] = false;
      this.closeEditor(p.id);
      this.paneShow(p.id, { kind: 'launch', id: commandId });
    }
  }

  /** Shows the browser `key` (ESC-657) in the main area, as a terminal is: alone, or in the active pane. */
  selectPage(key: string | null) {
    const p = this.project;
    if (!p) return;
    this.selectedPage[p.id] = key;
    if (key) {
      this.selectedTerm[p.id] = null;
      this.selectedLaunch[p.id] = null;
      this.board[p.id] = false;
      this.docs[p.id] = false;
      this.workspace[p.id] = false;
      this.prs[p.id] = false;
      this.closeEditor(p.id);
      this.paneShow(p.id, { kind: 'page', id: key });
    }
  }

  // The split screen (ESC-392). The active pane's content is also the one selected the classic way (`selectAgent`,
  // `selectTerm`, `selectLaunch`, the editor): what reads `app.agent`, `app.term`… follows the active pane.

  /** A content of the project `p` still there to show. */
  paneExists(p: Project, x: PaneItem): boolean {
    if (x.kind === 'editor') return this.feature('editor');
    if (x.kind === 'agent') return this.agents[x.id]?.projectId === p.id && !this.agents[x.id].archived;
    if (x.kind === 'page') return this.pages.open(x.id) && this.pages.projectOf(x.id) === p.id;
    if (x.kind === 'term') return this.terminals.some((t) => t.id === x.id && t.projectId === p.id);
    return !!this.launchOf(p, x.id);
  }

  private setPanes(projectId: string, layout: PaneLayout | null) {
    const all = { ...(this.ui.panes ?? {}) };
    if (layout) all[projectId] = layout;
    else delete all[projectId];
    this.ui.panes = all;
    this.persistUi();
  }

  /**
   * Every project's split screen once the contents gone have left it (ESC-399): an agent archived or deleted (from its
   * menu, the board, the MCP server, another screen), a terminal closed, a launch removed. The pane of an agent gone
   * takes the agent the app shows in its place, the one it would show alone (the first of the project's not shown);
   * without one it closes. The other panes keep their place and share; the last one left is the one shown alone. The
   * selection follows the active pane.
   */
  settlePanes() {
    for (const [projectId, raw] of Object.entries(this.ui.panes ?? {})) {
      const p = this.projects.find((x) => x.id === projectId);
      if (!p) continue;
      const standIn = (_: PaneItem, shown: Set<string>): PaneItem | null => {
        const a = Object.values(this.agents)
          .filter((x) => x.projectId === projectId && !x.archived && !shown.has(`agent:${x.id}`))
          .sort((x, y) => x.createdAt - y.createdAt)[0];
        return a ? { kind: 'agent', id: a.id } : null;
      };
      const { layout, alone } = settlePanes(raw, (x) => this.paneExists(p, x), standIn);
      if (layout === raw) continue;
      this.setPanes(projectId, layout);
      if (alone) this.selectIn(projectId, alone);
      else if (layout && layout.active !== raw.active) this.selectIn(projectId, activeItem(layout));
    }
  }

  /** `item` selected the classic way in the project `projectId`, on screen or not: alone, or the active pane's. */
  private selectIn(projectId: string, item: PaneItem) {
    this.selectedTerm[projectId] = item.kind === 'term' ? item.id : null;
    this.selectedPage[projectId] = item.kind === 'page' ? item.id : null;
    this.selectedLaunch[projectId] = item.kind === 'launch' ? item.id : null;
    if (item.kind === 'agent') this.ui.selectedAgent[projectId] = item.id;
    if (item.kind === 'editor') {
      this.editorReady(projectId);
      if (!this.ui.panes?.[projectId]) this.editor[projectId].on = true;
    } else this.closeEditor(projectId);
    this.persistUi();
  }

  /** Shows `item` in the active pane of the project's split screen, if it has one: a content already in a pane makes it active. */
  private paneShow(projectId: string, item: PaneItem) {
    const p = this.projects.find((x) => x.id === projectId);
    const raw = this.ui.panes?.[projectId];
    if (!p || !raw) return;
    const l = prunePanes(raw, (x) => this.paneExists(p, x));
    if (!l) return this.setPanes(projectId, null);
    const k = itemKey(item);
    if (paneHas(l, item)) {
      if (l.active !== k || l !== raw) this.setPanes(projectId, { ...l, active: k });
      return;
    }
    this.setPanes(projectId, placePane(l, activeItem(l), 'center', item));
  }

  /** The editor of a project ready to draw (its state made, on its project's source), without showing it alone. */
  private editorReady(projectId: string) {
    this.editor[projectId] ??= { on: false, source: 'project', places: {}, reveal: null };
    const st = this.editor[projectId];
    st.places[st.source] ??= { open: [], active: null, expanded: {} };
  }

  /** Shows `item` alone in the work area of the project on screen, the classic way. */
  private showAlone(item: PaneItem) {
    const p = this.project;
    if (!p) return;
    if (item.kind === 'editor') {
      this.editorReady(p.id);
      this.selectedTerm[p.id] = null;
      this.selectedPage[p.id] = null;
      this.selectedLaunch[p.id] = null;
      this.editor[p.id].on = true;
      return;
    }
    this.closeEditor(p.id);
    if (item.kind === 'agent') this.selectAgent(item.id);
    else if (item.kind === 'page') this.selectPage(item.id);
    else if (item.kind === 'term') this.selectTerm(item.id);
    else this.selectLaunch(item.id);
  }

  /** The pane of `key` becomes active: its content is the one selected. */
  activatePane(key: string) {
    const p = this.project;
    const l = this.panes;
    if (!p || !l) return;
    const item = leaves(l.root).find((x) => itemKey(x) === key);
    if (!item) return;
    if (item.kind === 'page') this.selectPage(item.id);
    else if (item.kind === 'agent') {
      // Not `selectAgent`: a click in a conversation must not take the focus to its composer.
      this.ui.selectedAgent[p.id] = item.id;
      this.selectedTerm[p.id] = null;
      this.selectedPage[p.id] = null;
      this.selectedLaunch[p.id] = null;
      this.setPanes(p.id, { ...l, active: key });
    } else if (item.kind === 'term') this.selectTerm(item.id);
    else if (item.kind === 'launch') this.selectLaunch(item.id);
    else {
      this.editorReady(p.id);
      this.selectedTerm[p.id] = null;
      this.selectedPage[p.id] = null;
      this.selectedLaunch[p.id] = null;
      this.setPanes(p.id, { ...l, active: key });
    }
  }

  /**
   * Opens `item` beside the pane `target` (on `zone`) or in its place (`center`): dropped from the sidebar, or
   * « Ouvrir à côté ». Without a split screen, `target` is the content shown alone.
   */
  dropInPane(target: PaneItem, zone: PaneZone, item: PaneItem) {
    const p = this.project;
    if (!p || !this.paneExists(p, item)) return;
    const next = placePane(this.panes, target, zone, item);
    this.setPanes(p.id, next);
    if (!next) return this.showAlone(item);
    if (item.kind === 'editor') this.editorReady(p.id);
    this.activatePane(itemKey(item));
    if (item.kind === 'agent') this.focusComposer++;
    else this.paneFocus++;
  }

  /**
   * « Relire en direct » (LR-2, ESC-54): the eye of an agent turned on or off (`on`: the other way by default). On, its
   * conversation shows and the editor opens in a pane on its right (40 / 60), or the one open is used, on the agent's
   * source (its worktree, else the project's folder): nothing opens without this gesture. Off, the editor stays where it
   * is. Remembered per agent (`follow.svelte.ts`).
   */
  liveReview(agentId: string, on = !follow.isOn(agentId)) {
    const a = this.agents[agentId];
    if (!a || a.archived) return;
    follow.set(agentId, on);
    if (!on || !this.feature('editor')) return;
    const pid = a.projectId;
    const p = this.projects.find((x) => x.id === pid);
    if (!p) return;
    const conv: PaneItem = { kind: 'agent', id: agentId };
    const editor: PaneItem = { kind: 'editor' };
    const raw = this.ui.panes?.[pid];
    const shown = raw ? prunePanes(raw, (x) => this.paneExists(p, x)) : null;
    if (shown && paneHas(shown, editor)) {
      // The editor in a pane already: the conversation beside it if it is not there.
      this.ui.activeProject = pid;
      this.ui.view = 'project';
      this.board[pid] = this.docs[pid] = this.prs[pid] = this.workspace[pid] = false;
      this.setPanes(pid, paneHas(shown, conv) ? shown : (placePane(shown, editor, 'left', conv, 0.6) ?? shown));
    } else {
      // Its conversation on screen (alone or in the active pane), the editor shown alone over it closed, then beside it.
      this.selectAgent(agentId);
      this.closeEditor(pid);
      const l = this.ui.panes?.[pid] ?? null;
      const all = l ? leaves(l.root) : [];
      const next =
        all.length >= MAX_PANES
          ? placePane(l, [...all].reverse().find((x) => itemKey(x) !== itemKey(conv)) ?? conv, 'center', editor)
          : placePane(l, conv, 'right', editor, 0.4);
      if (next) this.setPanes(pid, next);
    }
    this.editorReady(pid);
    const st = this.editor[pid];
    st.source = a.worktree ? a.id : 'project';
    st.places[st.source] ??= { open: [], active: null, expanded: {} };
    // The conversation stays the active pane: the keyboard where the eye was pressed.
    this.activatePane(itemKey(conv));
    follow.follow(agentId);
    this.persistUi();
  }

  /** « Ouvrir à côté » (`right`) or « Ouvrir en dessous » (`bottom`) of the active pane, or of the content shown alone. */
  openBeside(item: PaneItem, zone: 'right' | 'bottom' = 'right') {
    const target = this.panes && this.panesOn ? activeItem(this.panes) : this.singleItem;
    if (!target) {
      if (item.kind !== 'editor') this.showAlone(item);
      return;
    }
    this.dropInPane(target, zone, item);
  }

  /**
   * Closes the pane `key`; the last one left fills the work area alone. The VS Code view's pane asks first for the
   * project's files modified in it (ESC-464).
   */
  closePaneOf(key: string) {
    const p = this.project;
    if (key === 'editor' && p) return void this.askUnsaved(viewUnsaved.of(p.id), () => this.dropPane(key));
    this.dropPane(key);
  }

  private dropPane(key: string) {
    const p = this.project;
    const l = this.panes;
    if (!p || !l) return;
    const next = closePane(l, key);
    if (!next) {
      const rest = leaves(l.root).find((x) => itemKey(x) !== key);
      this.setPanes(p.id, null);
      if (rest) this.showAlone(rest);
      return;
    }
    this.setPanes(p.id, next);
    this.activatePane(next.active);
  }

  /** Back to one content: the active pane's fills the work area. */
  unsplit() {
    const p = this.project;
    const l = this.panes;
    if (!p || !l) return;
    const item = activeItem(l);
    this.setPanes(p.id, null);
    this.showAlone(item);
  }

  /** The handle of the split at `path` dragged to `ratio`. */
  setPaneRatio(path: string, ratio: number) {
    const p = this.project;
    if (p && this.panes) this.setPanes(p.id, setPaneRatio(this.panes, path, ratio));
  }

  /** The split of the active pane turned the other way. */
  flipPanes() {
    const p = this.project;
    if (p && this.panes) this.setPanes(p.id, flipPane(this.panes, this.panes.active));
  }

  /** The focus to the pane on `side` of the active one; false without a split screen. */
  focusPane(side: Exclude<PaneZone, 'center'>): boolean {
    const l = this.panes;
    if (!l || !this.panesOn) return false;
    const k = neighbor(l, l.active, side);
    if (!k) return true;
    this.activatePane(k);
    if (k.startsWith('agent:')) this.focusComposer++;
    else this.paneFocus++;
    return true;
  }

  /** Ctrl+\ : without a split screen, the content shown alone and the next one not shown side by side; with one, back to one. */
  toggleSplit() {
    if (this.panesOn) return this.unsplit();
    const p = this.project;
    const single = this.singleItem;
    if (!p || !single) return;
    const shown = itemKey(single);
    const next: PaneItem | undefined = [
      ...this.projectAgents.map((a) => ({ kind: 'agent' as const, id: a.id })),
      ...this.terminals.filter((t) => t.projectId === p.id).map((t) => ({ kind: 'term' as const, id: t.id })),
    ].find((x) => itemKey(x) !== shown);
    if (next) this.dropInPane(single, 'right', next);
  }

  /** Shows the board of a project in the main area, in place of the agents, a terminal, a launch log and the editor. */
  openBoard(projectId = this.ui.activeProject) {
    if (!projectId || !this.partOn(projectId, 'kanban')) return;
    this.ui.activeProject = projectId;
    this.ui.view = 'project';
    this.board[projectId] = true;
    this.docs[projectId] = false;
    this.prs[projectId] = false;
    this.workspace[projectId] = false;
    this.selectedTerm[projectId] = null;
    this.selectedPage[projectId] = null;
    this.selectedLaunch[projectId] = null;
    this.closeEditor(projectId);
    this.persistUi();
  }

  closeBoard(projectId = this.ui.activeProject) {
    if (projectId) this.board[projectId] = false;
  }

  /**
   * Shows the « Workspace » of a project: the canvas of its agents, over every other view of its main area (they all give
   * way to it), which it leaves as they were: « Quitter » goes back to the view under it.
   */
  openWorkspace(projectId = this.ui.activeProject) {
    if (!projectId) return;
    this.ui.activeProject = projectId;
    this.ui.view = 'project';
    this.workspace[projectId] = true;
    this.persistUi();
  }

  closeWorkspace(projectId = this.ui.activeProject) {
    if (projectId) this.workspace[projectId] = false;
    this.workflowDiagram = null;
  }

  /**
   * The diagram of a project's workflow, enlarged over its « Workspace » (ESC-689), opened first when another view is
   * on screen (a divider of the conversation): with `agentId`'s path, or from a door to choose without one.
   */
  openWorkflowDiagram(projectId: string, workflow: string, agentId: string | null = null) {
    if (!this.overviewCanvasOn && !(this.workspaceOn && this.project?.id === projectId)) this.openWorkspace(projectId);
    this.workflowDiagram = { projectId, workflow, agentId };
  }

  /**
   * Shows the Docs tab of a project (ESC-258), on `space` when given (and on `page` of the spec), in place of the agents,
   * the board, a terminal, a launch log and the editor.
   */
  openDocs(projectId = this.ui.activeProject, space?: DocsSpaceId, page?: string | null) {
    if (!projectId || !this.partOn(projectId, 'docs')) return;
    this.ui.activeProject = projectId;
    this.ui.view = 'project';
    this.board[projectId] = false;
    this.docs[projectId] = true;
    this.prs[projectId] = false;
    this.workspace[projectId] = false;
    if (space) this.docsSpace[projectId] = space;
    if (page !== undefined) this.docsPage[projectId] = page;
    // A space chosen: the discussion open leaves the main area.
    if (space) this.docsDiscussion[projectId] = null;
    this.selectedTerm[projectId] = null;
    this.selectedPage[projectId] = null;
    this.selectedLaunch[projectId] = null;
    this.closeEditor(projectId);
    this.persistUi();
    discoverSeen('docs');
  }

  /** Shows the discussion `agentId` (ESC-261) in its project's Docs tab. */
  openDiscussion(projectId: string, agentId: string) {
    this.openDocs(projectId);
    this.docsDiscussion[projectId] = agentId;
  }

  /** « Nouvelle discussion » (Ctrl+B in the Docs tab). */
  newDiscussion(projectId = this.ui.activeProject, preset?: DiscussionPreset) {
    if (!projectId) return;
    this.modal = { kind: 'newDiscussion', projectId, preset };
  }

  closeDocs(projectId = this.ui.activeProject) {
    if (projectId) this.docs[projectId] = false;
  }

  /**
   * Shows the « Pull requests » view of a project (ESC-65): its open pull requests, in place of the agents, the board, the
   * Docs tab, a terminal, a launch log and the editor.
   */
  openPrs(projectId = this.ui.activeProject) {
    if (!projectId) return;
    // A project known to have no code host has no pull requests to show (ESC-390).
    if (projectId in this.codeHosts && !hasTab(this.codeHosts[projectId], 'pullRequests')) return;
    this.ui.activeProject = projectId;
    this.ui.view = 'project';
    this.board[projectId] = false;
    this.docs[projectId] = false;
    this.prs[projectId] = true;
    this.workspace[projectId] = false;
    this.selectedTerm[projectId] = null;
    this.selectedPage[projectId] = null;
    this.selectedLaunch[projectId] = null;
    this.closeEditor(projectId);
    this.persistUi();
  }

  /** The new pull requests of a project (ESC-403): the PR tab's badge. */
  prsNew(projectId: string) {
    return newCount(this.ui.prSeen?.[projectId]);
  }

  /** A reading of a project's list of pull requests, whoever made it (ESC-403): those Escouade opened, its tickets' and
   * its agents', are never new. */
  prsRead(projectId: string, numbers: number[]) {
    const escouade = new Set<number>();
    for (const tk of Object.values(this.tickets)) if (tk.projectId === projectId && tk.pr) escouade.add(tk.pr.number);
    for (const a of Object.values(this.agents)) if (a.projectId === projectId) for (const p of a.prs ?? []) escouade.add(p.number);
    const shown = this.prsOn && this.project?.id === projectId;
    this.setPrSeen(projectId, readSeen(this.ui.prSeen?.[projectId], numbers, escouade, shown));
  }

  /** The project's PR view came on screen (ESC-403): its badge back to zero, its new ones marked in the list. */
  prsOpened(projectId: string) {
    const next = opened(this.ui.prSeen?.[projectId]);
    if (next) this.setPrSeen(projectId, next);
  }

  private setPrSeen(projectId: string, seen: PrSeen) {
    this.ui.prSeen = { ...this.ui.prSeen, [projectId]: seen };
    this.persistUi();
  }

  /** The files marked « Vu » in a pull request's tab « Fichiers » (ESC-467), by `prfiles.viewedKey`; the oldest go past the bound. */
  setPrViewed(key: string, viewed: import('./types').PrViewed) {
    this.ui.prViewed = keptViewed({ ...this.ui.prViewed, [key]: viewed });
    this.persistUi();
  }

  closePrs(projectId = this.ui.activeProject) {
    if (projectId) this.prs[projectId] = false;
  }

  /**
   * Reads a project's code host again (ESC-390). One gone while its views are open takes them away: the agents in
   * place of the pull requests, the tickets in place of the environments.
   */
  async readCodeHost(projectId: string) {
    let host: CodeHost | null;
    try {
      host = await api.projectCodeHost(projectId);
    } catch {
      return;
    }
    this.codeHosts[projectId] = host;
    if (host) this.prWords[projectId] = host.word;
    if (!hasTab(host, 'pullRequests') && this.prs[projectId]) this.closePrs(projectId);
    if (!hasTab(host, 'deployments') && this.envView[projectId]) this.envView[projectId] = false;
  }

  /** The code hosts of the projects already read, read again (a host's plugin switched, an account connected). */
  readCodeHosts() {
    for (const id of Object.keys(this.codeHosts)) void this.readCodeHost(id);
  }

  /** A review as the backend has it; one that ends out of sight says so. */
  private gotPrReview(r: AgentReview) {
    const was = this.prReviews[r.projectId]?.[r.number];
    (this.prReviews[r.projectId] ??= {})[r.number] = r;
    const open = this.prOpen[r.projectId];
    const shown = this.prs[r.projectId] && open?.number === r.number && !open.hostRepo;
    if (was?.phase !== 'reading' || r.phase === 'reading' || shown) return;
    const params = { word: r.word, number: r.number };
    const action = { label: t('prs.review.open'), onClick: () => this.showPrReview(r.projectId, r.number) };
    if (r.phase === 'failed') this.toast(t('prs.review.failedToast', params), 'error', action);
    else this.toast(t('prs.review.ready', params), 'ok', action);
  }

  /** The reviews of a project, read again (a start finds its drafts). */
  async loadPrReviews(projectId: string) {
    const all = await api.prReviews(projectId);
    this.prReviews[projectId] = Object.fromEntries(all.map((r) => [r.number, r]));
  }

  /** The review of a pull request (ESC-490): its view, on the tab « Fichiers » where the agent's remarks are threads. */
  showPrReview(projectId: string, number: number) {
    this.prOpen[projectId] = { number, tab: 'files' };
    this.openPrs(projectId);
  }

  /**
   * Shows the view of a pull request of a project (ESC-457), in its « Pull requests » view in place of its list: from the
   * list, the Kanban's card « En revue », the tab « PR et CI » and an agent's pull request.
   */
  openPrView(projectId: string, pr: { number: number; hostRepo?: string }) {
    this.prOpen[projectId] = { number: pr.number, ...(pr.hostRepo ? { hostRepo: pr.hostRepo } : {}) };
    this.openPrs(projectId);
  }

  closePrView(projectId: string) {
    this.prOpen[projectId] = null;
  }

  /** « Faire relire par un agent »: the review, started by a click, in place of the one before. */
  async startPrReview(projectId: string, number: number) {
    try {
      await api.prReviewStart(projectId, number);
      this.showPrReview(projectId, number);
    } catch (e) {
      this.toast(errorText(e), 'error');
    }
  }

  /** The review of a pull request: the one it has, or a new one. Never replaces a draft by itself. */
  async askPrReview(projectId: string, number: number) {
    try {
      await this.loadPrReviews(projectId);
    } catch (e) {
      return this.toast(errorText(e), 'error');
    }
    if (this.prReviews[projectId]?.[number]) this.showPrReview(projectId, number);
    else await this.startPrReview(projectId, number);
  }

  /** A project as the backend now has it (its board settings, mostly). */
  replaceProject(p: Project) {
    const i = this.projects.findIndex((x) => x.id === p.id);
    if (i >= 0) this.projects[i] = p;
    // Made private or not (ESC-404): its harnesses not turned on there now ask first, or no longer. Read again whatever
    // changed: the settings' draft may have put its privacy in place already.
    void this.refreshHarnessScope();
  }

  /** The harnesses not on for a project, read again (ESC-404). Nothing said when it fails: what was read stays. */
  async refreshHarnessScope(): Promise<void> {
    const scope = await api.harnessScope().catch(() => null);
    if (scope && JSON.stringify(scope) !== JSON.stringify(this.harnessScope)) this.harnessScope = scope;
  }

  /** The ticket of an agent: the one it works on ("En cours", "À tester"), else its last one. */
  ticketOf(agentId: string): Ticket | undefined {
    return this.ticketByAgent.get(agentId);
  }

  /** The agent's ticket is "En cours": the board tells about its turns. */
  ticketDoing(agentId: string): boolean {
    return Object.values(this.tickets).some((t) => t.agentId === agentId && t.column === 'doing');
  }

  /** Tickets "À tester" of a project (the badge of "Kanban"). */
  reviewCount(projectId: string): number {
    return Object.values(this.tickets).filter((t) => t.projectId === projectId && t.column === 'review').length;
  }

  /**
   * Opens the editor of a project on `source`; with a file (`path` from the source's root, or an absolute `abs`), shows
   * it, at `line` and `col` when given (1-based, the column in characters: an emoji is one), or with `diff` against its
   * base (the files of an agent's work, ESC-12).
   */
  async openEditor(req: { projectId?: string; source: string; path?: string; abs?: string; line?: number; col?: number; diff?: boolean }) {
    const projectId = req.projectId ?? this.ui.activeProject;
    if (!projectId || !this.feature('editor')) return;
    // The file comes first: one outside the source's folder opens nothing, the editor stays as it was.
    let path = req.path;
    if (!path && req.abs) {
      const tree = trees.get(projectId, req.source) ?? (await trees.load(projectId, req.source).catch(() => undefined));
      if (tree) {
        const found = this.sourcePath(projectId, req.source, tree, req.abs);
        if (found === null) {
          this.toast(
            t(req.source === 'project' ? 'shell.openFile.outsideProject' : 'shell.openFile.outsideAgent', { name: basename(req.abs) }),
          );
          return;
        }
        path = found;
      }
    }
    this.ui.activeProject = projectId;
    this.ui.view = 'project';
    this.board[projectId] = false;
    this.docs[projectId] = false;
    this.prs[projectId] = false;
    this.workspace[projectId] = false;
    this.selectedTerm[projectId] = null;
    this.selectedPage[projectId] = null;
    this.selectedLaunch[projectId] = null;
    // Always work through the stored `$state` proxies, not the raw objects the `??=` expressions return:
    // a write on a raw object is lost for whoever already read the proxy.
    this.editor[projectId] ??= { on: true, source: req.source, places: {}, reveal: null };
    const st = this.editor[projectId];
    st.on = true;
    st.source = req.source;
    st.places[req.source] ??= { open: [], active: null, expanded: {} };
    const place = st.places[req.source];
    if (path) {
      recentFiles.note(projectId, req.source, path);
      if (!place.open.includes(path)) place.open.push(path);
      place.active = path;
      this.expandEditorDir(projectId, req.source, ancestors(path).at(-1) ?? '');
      // Each file asked for is a request of its own, at its line or not: the VS Code view shows it, even when it is
      // the one it showed last (ESC-464).
      const seq = (st.reveal?.seq ?? 0) + 1;
      st.reveal = req.line ? (req.col ? { path, line: req.line, col: req.col, seq } : { path, line: req.line, seq }) : { path, seq };
      if (req.diff) st.reveal.diff = true;
      discoverSeen('editor');
    }
    this.paneShow(projectId, { kind: 'editor' });
    this.persistUi();
  }

  /**
   * `abs` from the root of a source's tree, null when it is outside. The root is taken as git spells it, then as the
   * app does (the project's folder, the agent's worktree): the two differ with 8.3 short names or a junction.
   */
  private sourcePath(projectId: string, source: string, tree: FileTree, abs: string): string | null {
    const folder = source === 'project' ? this.projects.find((p) => p.id === projectId)?.path : this.agents[source]?.worktree?.path;
    for (const root of [tree.root, folder]) {
      if (!root) continue;
      const path = relPath(root, abs);
      if (isAbsPath(path) || path.split('/').includes('..')) continue;
      // Spelled in another case, the tree's file is the same one on Windows and macOS: not a second tab.
      if (tree.files.includes(path)) return path;
      const lower = path.toLowerCase();
      return tree.files.find((f) => f.toLowerCase() === lower) ?? path;
    }
    return null;
  }

  /**
   * Before closing what shows files modified in the VS Code view (ESC-464): the view, its pane, a project. Asked as
   * VS Code asks: « Enregistrer », « Ne pas enregistrer », « Annuler ». `close` runs once they are saved or given up
   * (read again from the disk), at once when there are none; « Annuler », or a file that does not save (a conflict, a
   * refusal of the core), leaves everything as it was.
   */
  askUnsaved(files: Unsaved[], close: () => void | Promise<void>, onCancel?: () => void): void | Promise<void> {
    if (!files.length) return close();
    const one = files.length === 1;
    const name = (f: Unsaved) => f.path.split('/').at(-1) ?? f.path;
    const names = `${files.slice(0, 5).map(name).join(', ')}${files.length > 5 ? '…' : ''}`;
    this.modal = {
      kind: 'confirm',
      title: one ? t('editor.unsaved.titleOne', { name: name(files[0]) }) : t('editor.unsaved.title', { count: files.length }),
      body: one ? t('editor.unsaved.bodyOne', { name: name(files[0]) }) : t('editor.unsaved.body', { names }),
      confirm: one ? t('editor.unsaved.save') : t('editor.unsaved.saveAll'),
      alt: {
        label: t('editor.unsaved.dontSave'),
        onClick: async () => {
          await viewUnsaved.revert(files);
          await close();
        },
      },
      onConfirm: async () => {
        if (await viewUnsaved.save(files)) await close();
        else this.toast(t('editor.unsaved.notSaved'), 'error');
      },
      onCancel,
    };
  }

  /** « Conversation » of the VS Code view: the project's files modified in it saved or given up first (ESC-464). */
  leaveEditor(projectId: string) {
    this.askUnsaved(viewUnsaved.of(projectId), () => {
      this.closeEditor(projectId);
      // The keyboard goes with the eye, to the conversation shown in its place.
      this.focusComposer++;
    });
  }

  closeEditor(projectId = this.ui.activeProject) {
    const st = projectId ? this.editor[projectId] : undefined;
    if (st) st.on = false;
  }

  closeEditorTab(projectId: string, source: string, path: string) {
    const place = this.editor[projectId]?.places[source];
    if (!place) return;
    place.open = place.open.filter((p) => p !== path);
    if (place.active === path) place.active = place.open.at(-1) ?? null;
  }

  /**
   * `from` (a file, or a folder holding files) renamed `to` in a source: its tabs and open folders follow, the same
   * files with their unsaved changes, and so do the history of the jumps and the files opened last.
   */
  renameEditorPath(projectId: string, source: string, from: string, to: string) {
    buffers.move(projectId, source, from, to);
    navHistory.rename(projectId, source, from, to);
    recentFiles.rename(projectId, source, from, to);
    const st = this.editor[projectId];
    const place = st?.places[source];
    if (!st || !place) return;
    const moved = (p: string) => movedPath(p, from, to) ?? p;
    // A tab left open at the new path (its file was deleted) is the one renamed now.
    place.open = [...new Set(place.open.map(moved))];
    if (place.active) place.active = moved(place.active);
    place.expanded = Object.fromEntries(Object.entries(place.expanded).map(([d, open]) => [moved(d), open]));
    if (st.reveal && st.source === source) st.reveal = { ...st.reveal, path: moved(st.reveal.path) };
  }

  /**
   * `path` (a file, or a folder holding files) deleted from a source: its tabs close, with the changes the user gave
   * up (`discarded`, see `buffers.closePath`). The tab of a file typed in since stays, its text with it.
   */
  closeEditorPath(projectId: string, source: string, path: string, discarded?: ReadonlyMap<string, string>) {
    const left = new Set(buffers.closePath(projectId, source, path, discarded));
    const place = this.editor[projectId]?.places[source];
    if (!place) return;
    const gone = (p: string) => movedPath(p, path, path) !== null && !left.has(p);
    place.open = place.open.filter((p) => !gone(p));
    if (place.active && gone(place.active)) place.active = place.open.at(-1) ?? null;
    place.expanded = Object.fromEntries(Object.entries(place.expanded).filter(([d]) => !gone(d)));
  }

  /** Opened, a folder opens the ones above it too: the tree may show them all on its row. Closed, it closes alone. */
  toggleEditorDir(projectId: string, source: string, dir: string) {
    const place = this.editor[projectId]?.places[source];
    if (!place) return;
    // A new object rather than a key written: the `$state` proxy drops a write of a key Object has (`constructor`).
    if (Object.hasOwn(place.expanded, dir) && place.expanded[dir]) place.expanded = { ...place.expanded, [dir]: false };
    else this.expandEditorDir(projectId, source, dir);
  }

  /** Opens a folder of the tree and the ones above it ('' is the root, always open). */
  expandEditorDir(projectId: string, source: string, dir: string) {
    const place = this.editor[projectId]?.places[source];
    if (!place || !dir) return;
    place.expanded = { ...place.expanded, ...Object.fromEntries([...ancestors(dir), dir].map((d) => [d, true])) };
  }

  collapseEditorDirs(projectId: string, source: string) {
    const place = this.editor[projectId]?.places[source];
    if (place) place.expanded = {};
  }

  /**
   * A ticket that goes "Terminé" ends what other modules hold of its agent's test (its launches), and one done by a
   * merge removing its worktree takes its agent's editor source with it.
   */
  private noteTicketDone(prev: Ticket | undefined, next: Ticket) {
    if (next.column !== 'done' || prev?.column === 'done' || !next.agentId) return;
    this.runHooks(this.ticketDoneHooks, next.agentId);
    const b = this.projects.find((p) => p.id === next.projectId)?.board;
    if (b?.action === 'merge' && b.cleanup) this.forgetEditorSource(next.projectId, next.agentId);
  }

  /** A deleted agent's worktree is no source any more: its files and tabs go, the editor shows the project instead. */
  private forgetEditorSource(projectId: string, agentId: string) {
    buffers.closeSource(projectId, agentId);
    trees.closeSource(projectId, agentId);
    recentFiles.closeSource(projectId, agentId);
    const st = this.editor[projectId];
    if (!st) return;
    delete st.places[agentId];
    if (st.source !== agentId) return;
    st.source = 'project';
    st.places.project ??= { open: [], active: null, expanded: {} };
    // The line was asked for in the worktree's file, not in the project's of the same name.
    st.reveal = null;
  }

  /** Forgets a project the backend removed, with its editor (unsaved files included: the close was confirmed). */
  forgetProject(id: string) {
    this.projects = this.projects.filter((x) => x.id !== id);
    // The last private project gone (SEC-02b): a third party’s harness is permitted again elsewhere, read again.
    void this.refreshHarnessScope();
    if (this.ui.activeProject === id) this.ui.activeProject = this.projects[0]?.id ?? null;
    delete this.editor[id];
    delete this.board[id];
    delete this.docs[id];
    delete this.prs[id];
    delete this.boardIssues[id];
    buffers.closeProject(id);
    void viewUnsaved.forget(id);
    trees.closeProject(id);
    recentFiles.closeProject(id);
    fileSearches.closeProject(id);
    this.persistUi();
  }

  /** A terminal the window kills (its sign-in terminal): its exit is not kept, whether it came already or comes after. */
  dropExit(id: string) {
    if (id in this.exitedTerms) delete this.exitedTerms[id];
    else this.droppedTerms.add(id);
  }

  /** A launch command's process is up; it may have ended, or been stopped, in the meantime. */
  launchStarted(commandId: string, ptyId: string) {
    const l = this.launches[commandId];
    if (!l || l.stopping) api.termKill(ptyId).catch(() => {});
    if (!l) {
      delete this.exitedTerms[ptyId];
      return;
    }
    l.ptyId = ptyId;
    if (ptyId in this.exitedTerms) this.onLaunchExit(ptyId, this.exitedTerms[ptyId]);
  }

  /** A launch command's process ended: stopped on purpose, finished, or crashed. */
  private onLaunchExit(ptyId: string, code: number | null) {
    const found = Object.entries(this.launches).find(([, x]) => x.ptyId === ptyId);
    if (!found) return;
    const [id, l] = found;
    delete this.exitedTerms[ptyId];
    // Ended soon after a Ctrl+C typed in its view (ESC-396): the user stopped it, as with « Stopper ».
    const interrupted = l.interruptedAt !== undefined && Date.now() - l.interruptedAt <= INTERRUPT_WINDOW_MS;
    const status = l.stopping || (code !== 0 && interrupted) ? 'stopped' : code === 0 ? 'done' : 'crashed';
    Object.assign(l, { status, code, ptyId: null, stopping: false, interruptedAt: undefined });
    if (status !== 'crashed') return;
    // « Voir le log »: its log in the main area, in its project.
    const projectId = this.launchProject(id);
    this.toast(
      t('runs.launch.crashed', { name: l.name, code: code ?? '?' }),
      'error',
      projectId ? { label: t('runs.launch.viewLog'), onClick: () => this.showLaunch(projectId, id) } : undefined,
    );
  }

  /** The project a launch runs for: its command's, or that of the agent whose test or worktree it runs in. */
  private launchProject(id: string): string | null {
    const of = parseTestId(id) ?? parseWorktreeRunId(id);
    if (of) return this.agents[of.agentId]?.projectId ?? null;
    return this.projects.find((p) => p.runCommands.some((c) => c.id === id))?.id ?? null;
  }

  /** The log of a launch, in the main area of its project. */
  showLaunch(projectId: string, id: string) {
    if (this.ui.view !== 'project' || this.ui.activeProject !== projectId) this.selectProject(projectId);
    this.selectLaunch(id);
  }

  /**
   * A new agent of the project, on `engine` (« Nouvel agent sur … »), else on the project's harness; `isolated`: in a
   * worktree of its own or not (« Nouvel agent dans un worktree », « sans worktree »), else as the project says; `base`:
   * the branch its worktree starts from (« Nouvel agent depuis une autre branche… », ESC-160), else the project's.
   */
  async newAgent(
    projectId = this.ui.activeProject,
    engine: EngineId | null = null,
    isolated: boolean | null = null,
    base: string | null = null,
  ) {
    if (!projectId) return;
    // A private project's harness not turned on yet (ESC-404): asked once, nothing made before « Activer ». One just made
    // private whose harnesses were not read again yet is read first.
    if (this.projects.find((p) => p.id === projectId)?.private && !this.harnessScope[projectId]) await this.refreshHarnessScope();
    if (this.harnessAsked(projectId, engine) && !(await this.harnessAgreed(projectId, engine))) return;
    try {
      const a = await api.createAgent(projectId, null, engine, isolated, base);
      this.agents[a.id] = a;
      // Its composer is what a new agent is for: closed first, the editor keeps the source it was on.
      this.closeEditor(projectId);
      this.selectAgent(a.id);
      // A harness of a third party whose command was never agreed to (SEC-01, ESC-589): asked at once, its whole command
      // said; refused, the agent does not start, and its conversation says so. Read again first: a plugin installed since
      // the last reading has its harness's command not agreed to yet.
      await this.refreshHarnessLaunches();
      if (this.harnessLaunches[a.engine ?? 'claude'] === 'asks') this.askHarnessLaunch(a.engine ?? 'claude', a.id);
    } catch (e) {
      this.refused(e);
    }
  }

  /**
   * Whether a new agent of the project may go on `engine` (its project's harness when null), asking first when it waits
   * for the user's agreement in a private project (ESC-404): true once its plugin is on there, false on « Annuler ». One
   * turned off for the project is the core's to refuse, with why.
   */
  harnessAgreed(projectId: string, engine: EngineId | null = null): Promise<boolean> {
    const on = this.harnessOf(projectId, engine);
    if (!this.harnessAsked(projectId, engine)) return Promise.resolve(true);
    return new Promise((resolve) => {
      this.modal = {
        kind: 'harnessConsent',
        projectId,
        engine: on,
        onEnabled: () => resolve(true),
        onCancel: () => resolve(false),
      };
    });
  }

  /** The harness a new agent of the project goes on: `engine`, else the project's, else the default one. */
  private harnessOf(projectId: string, engine: EngineId | null): EngineId {
    return engine ?? this.projects.find((p) => p.id === projectId)?.engine ?? this.engines[0]?.id ?? 'claude';
  }

  /** Whether a new agent of the project on `engine` waits for the user's agreement first (ESC-404). */
  harnessAsked(projectId: string, engine: EngineId | null = null): boolean {
    return !!this.harnessScope[projectId]?.asks.includes(this.harnessOf(projectId, engine));
  }

  /** « Activer » of the card of an agent or a ticket whose harness is off for its project (ESC-404), then `then`. */
  enableHarness(projectId: string, engine: EngineId, then?: () => void | Promise<void>) {
    this.modal = { kind: 'harnessConsent', projectId, engine, onEnabled: async () => await then?.() };
  }

  /** A copy of the agent (« Dupliquer la conversation »), shown at once, like a new agent. */
  async duplicateAgent(id: string) {
    try {
      const a = await api.duplicateAgent(id);
      this.agents[a.id] = a;
      // Its conversation is what the copy is for: the editor gives way to it.
      this.closeEditor(a.projectId);
      this.selectAgent(a.id);
    } catch (e) {
      this.refused(e);
    }
  }

  /**
   * The card of the next agent waiting for an answer or needing a look, across all projects (Ctrl+J): it gets the focus,
   * its question answered there by 1, 2…, and Enter opens it. The conversation open stays: its project's list is shown,
   * not the Kanban, and the project changes when the agent is another one's.
   */
  nextWaiting() {
    const list = Object.values(this.agents)
      .filter((a) => !a.archived && (asksUser(a) || this.attention[a.id]))
      .sort((a, b) => a.lastActivity - b.lastActivity);
    if (!list.length) return;
    const cur = list.some((a) => a.id === this.cardFocus.id) ? this.cardFocus.id : this.agent?.id;
    const idx = list.findIndex((a) => a.id === cur);
    const next = list[(idx + 1) % list.length];
    if (this.ui.view !== 'project' || this.ui.activeProject !== next.projectId) this.selectProject(next.projectId);
    this.board[next.projectId] = false;
    this.docs[next.projectId] = false;
    this.prs[next.projectId] = false;
    this.cardFocus = { id: next.id, n: this.cardFocus.n + 1 };
  }

  /** `ms` is for a toast with more to read and do than the usual time allows; without it, the time follows the toast's kind and button. */
  toast(text: string, kind: Toast['kind'] = 'info', action?: ToastAction, ms?: number) {
    const id = ++this.toastId;
    this.toasts.push(action ? { id, text, kind, action } : { id, text, kind });
    // One with a button stays long enough to reach it.
    setTimeout(() => this.dismissToast(id), ms ?? (action ? 12_000 : kind === 'error' ? 7000 : 3500));
  }

  /**
   * The links `escouade://` not yet taken: a plugin's page opened in the view Plugins (STORE-11), an agent's conversation
   * shown with its composer focused (PR #47), a link the app cannot read said; the last one wins. Navigation only: any page
   * or app may open such a link, so it never installs, sends, answers, starts nor stops anything. None reaches a browser
   * (BC-4, ESC-715): the system gives them to the desktop's app, so the page a server serves never asks for them.
   */
  async takeLinks() {
    if (poste().kind === 'browser') return;
    let links: DeepLink[] = [];
    try {
      links = (await storeApi.deepLinks()) ?? [];
    } catch {
      return;
    }
    for (const link of links) {
      if (link.kind === 'plugin') {
        this.openPlugins();
        plugins.openStorePlugin(link.id);
      } else if (link.kind === 'agent') {
        const a = this.agents[link.id];
        if (!a) {
          this.toast(t('nav.deepLink.agentUnknown', { id: link.id }), 'error');
          continue;
        }
        this.selectAgent(a.id);
        this.closeEditor(a.projectId);
        // `show_main` asked the system for the focus; a field focused before the window has it may not take the keys
        // (macOS): focused again once the window has it, if that comes soon.
        if (!document.hasFocus()) {
          const again = () => this.focusComposer++;
          window.addEventListener('focus', again, { once: true });
          setTimeout(() => window.removeEventListener('focus', again), 3000);
        }
      } else if (link.kind === 'overseer') {
        overseer.open = true;
      } else if (link.kind === 'teamJoin') {
        // Joining stays the user's gesture: the link is shown with its server and the team's six words.
        this.modal = { kind: 'team', step: 'join', link: link.link };
      } else this.toast(t('plugins.deepLink.bad', { url: link.url }), 'error');
    }
  }

  /** The deletion the agent that made `a` asks for, with that agent's name; none once that agent is gone (ESC-511). */
  deleteAskOf(a: Agent): (DeleteAsk & { name: string }) | null {
    const ask = a.deleteAsk;
    const by = ask && this.agents[ask.by];
    return ask && by ? { ...ask, name: by.name } : null;
  }

  /** « Voir » of a deletion asked for, or « Supprimer » of the user's: the dialog that says what would be lost. */
  askDelete(agentId: string) {
    this.modal = { kind: 'deleteAgent', agentId };
  }

  /** « Refuser » the deletion asked for `agentId`: it stays, and the agent that asked reads it with its next message. */
  refuseDelete(agentId: string) {
    this.run(api.refuseDelete(agentId));
  }

  /** A toast, once, with « Voir »: never a dialog over what the user is doing. */
  private tellDeleteAsk(a: Agent) {
    const ask = this.deleteAskOf(a);
    if (!ask) return;
    this.toast(t('nav.sidebar.deleteAsk.toast', { by: ask.name, name: a.name }), 'info', {
      label: t('nav.sidebar.deleteAsk.see'),
      onClick: () => void this.openFromToast({ kind: 'deleteAgent', agentId: a.id }),
    });
  }

  dismissToast(id: number) {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  async run<T>(p: Promise<T>): Promise<T | undefined> {
    try {
      return await p;
    } catch (e) {
      this.refused(e);
      return undefined;
    }
  }

  /**
   * « Ouvrir » of a file (`open`): a refusal to hand it to the system (a program, an installer, a disk, a shortcut, a page) says
   * why, with « Afficher dans le dossier » (`reveal`) on its toast; any other refusal is told as usual.
   */
  async openFile(open: Promise<void>, reveal: () => Promise<void>): Promise<void> {
    try {
      await open;
    } catch (e) {
      if (!notOpened(e)) return this.refused(e);
      this.toast(errorText(e), 'error', { label: t('conv.sent.reveal'), onClick: () => void this.run(reveal()) });
    }
  }

  /** A refusal told by a toast; one for want of an account of a harness (ESC-128) with « Ajouter un compte… » on it. */
  refused(e: unknown) {
    const engine = missingAccountOf(e);
    if (!engine) return this.toast(errorText(e), 'error');
    // Its project has no account because one is reserved elsewhere (ESC-556): « Partager à nouveau » on that one.
    const project = missingAccountProjectOf(e);
    const away = project
      ? (this.settings.accounts ?? []).find(
          (a) => a.active && (a.engine ?? 'claude') === engine && !!a.projects?.length && !a.projects.includes(project),
        )
      : undefined;
    if (project && away) {
      const a = $state.snapshot(away);
      return this.toast(errorText(e), 'error', {
        label: t('accounts.away.shareAgain'),
        onClick: () => void import('./accounts').then((m) => m.shareAgain(a, [project])),
      });
    }
    this.toast(errorText(e), 'error', { label: t('accounts.tab.add'), onClick: () => (this.modal = { kind: 'account', engine }) });
  }
}

export const app = new AppState();

/** What was seen of each project's pull requests, as the interface's state gave it back (ESC-403). */
function readSeens(v: unknown): Record<string, PrSeen> {
  const out: Record<string, PrSeen> = {};
  if (v && typeof v === 'object')
    for (const [id, raw] of Object.entries(v)) {
      const seen = seenOf(raw);
      if (seen) out[id] = seen;
    }
  return out;
}
