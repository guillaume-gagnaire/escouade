// « Partager » in the title bar (TU-4, direction C of docs/TEAM-UX.md): what the button says of the project open, read
// from the state of this device alone (its teams, the key `team` and the Kanban of the project, the names its tickets
// carry), never from the server; and the gesture of TU-1 (`src-tauri/src/teamshare.rs`): its one preview, its four
// steps as they go (`teamShare` events), its taking up after a stop, and what the user does after (commit, `git rm`).

import { invoke } from './transport';
import { filesToPour, type PourPreview, type Poured } from './teamboard';
import type { RepoView } from './team-projects';
import type { TeamView } from './teams.svelte';
import type { Project, Ticket, UiEvent } from './types';

export type ShareStep = 'list' | 'attach' | 'board' | 'pour';
export const SHARE_STEPS: ShareStep[] = ['list', 'attach', 'board', 'pour'];
export type StepStatus = 'running' | 'done' | 'already' | 'failed';

/** A remote of a repository of the project, as the preview shows it. */
export interface RemoteView extends RepoView {
  name: string;
  /** An https or ssh address the team can clone. */
  usable: boolean;
}

export interface RepoRemotes {
  /** Its folder in the project; empty: the project's own. */
  folder: string;
  remotes: RemoteView[];
  /** The address that goes in the list: the `origin`'s when usable, else the first usable one. */
  address: string | null;
}

export type BlockKind = 'notInTeam' | 'member' | 'private' | 'noRemote' | 'otherTeam' | 'docsInRepo';

/** What stops the gesture (`stops`), or a part of what goes. */
export interface Block {
  kind: BlockKind;
  reason: string;
  stops: boolean;
}

/** What the gesture takes: the main repository's address, the tickets of the files, those of this machine, the docs. */
export interface ShareChoice {
  address?: string | null;
  name?: string | null;
  files: boolean;
  tickets: string[];
  docs: boolean;
}

/** A gesture that stopped, kept until it is done. */
export interface ShareState {
  team: string;
  choice: ShareChoice;
  item: string | null;
  done: ShareStep[];
  stopped: { step: ShareStep; error: string } | null;
  at: number;
}

export interface SharePreview {
  project: string;
  name: string;
  team: string;
  teamName: string;
  repos: RepoRemotes[];
  address: string | null;
  pour: PourPreview;
  members: number;
  admin: boolean;
  listed: string | null;
  shared: boolean;
  blocks: Block[];
  resume: ShareState | null;
  /** This member's proposal of the project to the team (TU-3): waiting, accepted, or refused with its reason. */
  proposal: MyProposal | null;
}

/** A member's proposal of a project (TU-3, `src-tauri/src/teampropose.rs`), kept on their device. */
export interface MyProposal {
  team: string;
  id: string;
  name: string;
  choice: ShareChoice;
  state: 'pending' | 'accepted' | 'refused';
  /** Why it was refused (may be empty). */
  reason: string;
  at: number;
}

/** `.escouade.yml` to commit, with its diff. */
export interface CommitFile {
  path: string;
  /** New to git: all its lines added. */
  new: boolean;
  diff: string;
}

/** `.escouade/tickets/` to take out of the repository. */
export interface RemoveTickets {
  folder: string;
  /** Its files git follows (none: only on the disk). */
  tracked: string[];
  /** `git rm -r -- .escouade/tickets`; empty when git follows none of them. */
  command: string;
}

export interface FollowUps {
  commit: CommitFile | null;
  remove: RemoveTickets | null;
}

export interface ShareDone {
  project: Project;
  item: string;
  steps: { step: ShareStep; status: StepStatus }[];
  poured: Poured;
  followUps: FollowUps;
}

/** A file left where it was by « Ramener en local »: the project has it otherwise. */
export interface HomeLeft {
  path: string;
  why: string;
}

/** The confirmation of « Ramener en local » (MT-0): what is written in the project's folder, what is lost. */
export interface HomePreview {
  project: string;
  name: string;
  team: string;
  teamName: string;
  folder: string;
  tickets: { id: string; key: string; title: string; column: string; same: boolean }[];
  locals: number;
  docs: string[];
  docsSame: number;
  docsLeft: HomeLeft[];
  memories: { name: string; same: boolean }[];
  teamKey: boolean;
  lost: string[];
  nothing: boolean;
}

export interface BroughtHome {
  project: Project;
  folder: string;
  tickets: number;
  ticketsSame: number;
  docs: string[];
  docsSame: number;
  docsLeft: HomeLeft[];
  memories: number;
  memoriesSame: number;
  teamKey: boolean;
}

export const teamShareApi = {
  /** « Ramener en local » (MT-0): its confirmation, then the gesture; the team server is neither read nor written. */
  homePreview: (project: string) => invoke<HomePreview>('team_home_preview', { project }),
  home: (project: string) => invoke<BroughtHome>('team_home', { project }),
  preview: (project: string, team: string) => invoke<SharePreview>('team_share_preview', { project, team }),
  share: (project: string, team: string, choice: ShareChoice | null) => invoke<ShareDone>('team_share', { project, team, choice }),
  resume: (project: string) => invoke<ShareDone>('team_share_resume', { project }),
  followUps: (project: string) => invoke<FollowUps>('team_share_follow_ups', { project }),
  /** « Proposer à … » (TU-3): a member's proposal; nothing else goes before an administrator answers. */
  propose: (project: string, team: string, choice: ShareChoice | null) =>
    invoke<MyProposal>('team_share_propose', { project, team, choice }),
};

/** The teams this device is in, that it can share with or propose to. */
export function shareTeams(list: TeamView[]): TeamView[] {
  return list.filter((x) => x.joined && (x.role === 'admin' || x.role === 'member'));
}

/** Someone of the team, as a face: their initials (no photo is kept), their name, whether it is this device's user. */
export interface Face {
  name: string;
  initials: string;
  me: boolean;
}

/** « Léa Moreau » → « LM »; « léa » → « L ». */
export function initialsOf(name: string): string {
  const words = name
    .trim()
    .split(/[\s\-_.]+/)
    .filter(Boolean);
  const letter = (w: string) => [...w].find((c) => /\p{L}|\p{N}/u.test(c)) ?? '';
  const out = words.length > 1 ? letter(words[0]) + letter(words[words.length - 1]) : letter(words[0] ?? '');
  return (out || '?').toLocaleUpperCase();
}

/**
 * The people of the team this device knows by name for a project, without the server: its user first, then those the
 * team's Kanban names on its tickets (who holds them, to whom they are assigned, who wrote them): members all. The
 * author of a ticket's file (ESC-190) is not taken: they may be no member of the team.
 */
export function facesOf(projectId: string, tickets: Iterable<Ticket>, me: string | null | undefined): Face[] {
  const out: Face[] = [];
  const seen = new Set<string>();
  const add = (name: string | null | undefined, mine = false) => {
    const n = name?.trim();
    if (!n) return;
    const k = n.toLocaleLowerCase();
    if (seen.has(k)) return;
    seen.add(k);
    out.push({ name: n, initials: initialsOf(n), me: mine });
  };
  add(me, true);
  for (const x of tickets) {
    if (x.projectId !== projectId) continue;
    const team = x.team;
    if (team?.holder && !team.holder.mine) add(team.holder.name);
    if (team && !team.assignedMe && !team.assignedMachine) add(team.assigneeName);
    for (const n of team?.writtenBy ?? []) add(n);
    add(team?.assignedBy);
  }
  return out;
}

/** What the button of the title bar is for the project open; null: no button (no team on this device). */
export type ShareButton =
  | { kind: 'share'; teams: TeamView[] }
  | {
      kind: 'shared';
      team: TeamView;
      /** The faces shown on the button (three at most). */
      faces: Face[];
      /** The members beyond them. */
      more: number;
    };

/** The faces the button shows. */
export const BUTTON_FACES = 3;

export function shareButton(
  project: Project | null | undefined,
  list: TeamView[],
  tickets: Iterable<Ticket>,
  me: string | null | undefined,
): ShareButton | null {
  if (!project) return null;
  const mine = shareTeams(list);
  if (!mine.length) return null;
  const team = project.team ? mine.find((x) => x.id === project.team) : undefined;
  if (team && project.teamProject) {
    const all = facesOf(project.id, tickets, me);
    const faces = all.slice(0, BUTTON_FACES);
    return { kind: 'shared', team, faces, more: Math.max(0, team.members - faces.length) };
  }
  return { kind: 'share', teams: mine };
}

/** The team the bubble offers first: the one the project is attached to, else the only one, else the first. */
export function defaultTeam(project: Project, teams: TeamView[]): TeamView | null {
  return teams.find((x) => x.id === project.team) ?? teams[0] ?? null;
}

/** The tickets of this machine that can go (not in the team's Kanban yet, readable). */
export function localsToPour(p: PourPreview) {
  return p.locals.filter((x) => !x.poured && !x.problem);
}

/** How many tickets « Verser » takes, files and this machine's together. */
export function ticketsToPour(p: PourPreview): { files: number; locals: number; total: number } {
  const files = filesToPour(p).length;
  const locals = localsToPour(p).length;
  return { files, locals, total: files + locals };
}

/** The notes of the shared memory that would go (zero when it does not): the spec, the decisions and the documents
 * stay in the repository, with the code (ESC-848). */
export function memoryToPour(p: PourPreview): number {
  return p.docs.memory === 'pending' ? (p.docs.memories ?? []).length : 0;
}

/** The choice the preview's checks make: all the tickets (files and this machine's) and the docs, or none of them. */
export function choiceOf(p: SharePreview, take: { tickets: boolean; docs: boolean; address?: string | null }): ShareChoice {
  const memories = memoryToPour(p.pour);
  return {
    address: take.address ?? p.address,
    files: take.tickets && filesToPour(p.pour).length > 0,
    tickets: take.tickets ? localsToPour(p.pour).map((x) => x.id) : [],
    docs: take.docs && memories > 0,
  };
}

/** The usable addresses of the main repository, for the choice between its remotes. */
export function addresses(p: SharePreview): RemoteView[] {
  return (p.repos[0]?.remotes ?? []).filter((r) => r.usable);
}

/** A member can propose the project (TU-3): only the rule « an administrator shares » stops them, the project is not in the
 *  list yet, and no proposal of theirs waits or was accepted. */
export function canPropose(p: SharePreview): boolean {
  const stopping = p.blocks.filter((b) => b.stops);
  return (
    !p.admin &&
    !p.listed &&
    stopping.length > 0 &&
    stopping.every((b) => b.kind === 'member') &&
    (!p.proposal || p.proposal.state === 'refused')
  );
}

/** The first block that stops the gesture, if any. */
export function stopper(p: SharePreview): Block | null {
  return p.blocks.find((b) => b.stops) ?? null;
}

/** A gesture of a project as it goes: each step's state, and the error it stopped on. */
export interface ShareRun {
  team: string;
  steps: Partial<Record<ShareStep, StepStatus>>;
  failed: { step: ShareStep; error: string } | null;
  /** Under way: a step runs, or the gesture was asked and no step ended it. */
  running: boolean;
}

/** The gestures of this session, by project: the bubble draws them, whether open or not while they run. */
class TeamShareRuns {
  runs = $state<Record<string, ShareRun>>({});

  /** A gesture asked: its steps blank (those done before, when it takes up a stop, come back « already »). */
  start(projectId: string, team: string, done: ShareStep[] = []) {
    const steps: Partial<Record<ShareStep, StepStatus>> = {};
    for (const s of done) steps[s] = 'already';
    this.runs[projectId] = { team, steps, failed: null, running: true };
  }

  /** A `teamShare` event: a step running, done, already done or failed. */
  take(e: Extract<UiEvent, { type: 'teamShare' }>) {
    const run = this.runs[e.projectId] ?? { team: e.team, steps: {}, failed: null, running: true };
    run.steps = { ...run.steps, [e.step]: e.status };
    if (e.status === 'failed') {
      run.failed = { step: e.step, error: e.error ?? '' };
      run.running = false;
    } else if (e.status === 'running') {
      run.failed = null;
      run.running = true;
    } else if (e.step === 'pour') run.running = false;
    this.runs[e.projectId] = { ...run };
  }

  /** The gesture ended (its answer came): done, or stopped with its error. */
  end(projectId: string, error: string | null, step: ShareStep | null = null) {
    const run = this.runs[projectId];
    if (!run) return;
    const failed = error
      ? (run.failed ?? { step: step ?? SHARE_STEPS.find((s) => run.steps[s] !== 'done' && run.steps[s] !== 'already') ?? 'list', error })
      : null;
    this.runs[projectId] = { ...run, running: false, failed };
  }

  clear(projectId: string) {
    delete this.runs[projectId];
  }
}

export const teamShareRuns = new TeamShareRuns();

/** Whether all four steps ended well. */
export function runDone(run: ShareRun | undefined): boolean {
  return !!run && SHARE_STEPS.every((s) => run.steps[s] === 'done' || run.steps[s] === 'already');
}
