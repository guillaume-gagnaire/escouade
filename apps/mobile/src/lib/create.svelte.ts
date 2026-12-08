/**
 * What the « + » makes from the phone (MO-10, docs/MOBILE.md § 3.12, M16): a project on a server space, cloned from a
 * repository's address or taken from a folder of the server, and an agent with its first message.
 *
 * - **A project, on a server**: never on « Ce poste » (its folders are the computer's: it is made there). The clone runs
 *   on the server, by its git and its keys (`clone_start`): nothing of it passes through the phone. Its progress comes
 *   pushed on a channel while the phone is there, and is read again (`clone_jobs`) when it comes back; the sheet may
 *   close, the clone goes on, and the app says when the project is ready (`ready`), until MO-6's notification does.
 * - **An agent**: the project and its space, the first message typed or dictated (M9), a file joined, and « Comment »
 *   folded on what the project does by habit (`agent_habits`); « Lancer l'agent » under the system's lock (M3). Never in
 *   Bypass: the core refuses it from a phone, and the phone never offers it.
 */

import { t } from '$shared/lib/i18n';
import type { GlanceProject } from '$shared/lib/spaces.svelte';
import { PROJECT_COLORS } from '$shared/lib/theme';
import { Channel } from '$shared/lib/transport';
import type { Attachment } from '$shared/lib/types';
import { confirmByLock } from './lock';
import { nav } from './nav.svelte';
import { callIn, phone, stateOf, type PhoneSpace } from './phone-spaces.svelte';
import { serves } from '$shared/lib/connection.svelte';

/** How often the clones under way are read again, when no channel tells (the app came back). */
export const CLONES_EVERY = 2000;

/** A clone, as the core tells it (`clones::CloneJob`). */
export interface CloneJob {
  id: string;
  url: string;
  path: string;
  name: string;
  state: 'running' | 'ready' | 'failed';
  percent: number;
  received?: number;
  line: string;
  error?: string;
  noAccess: boolean;
  projectId?: string;
  startedAt: number;
  endedAt?: number;
}

/** A clone followed by this phone, with its space. */
export interface Followed {
  space: string;
  job: CloneJob;
}

/** A folder of the server, as `fs_browse` lists it. */
export interface Listing {
  path: string;
  parent?: string;
  home: string;
  repo: boolean;
  branch?: string;
  project?: string;
  entries: { name: string; path: string; repo: boolean; branch?: string; project?: string }[];
  more: number;
  free?: number;
  total?: number;
}

/** What a project does by habit for a new agent made from the phone (`phonecreate::AgentHabits`). */
export interface AgentHabits {
  engine: string;
  harness: string;
  model: string;
  effort: string;
  mode: string;
  modes: string[];
  isolated: boolean;
  refused?: string;
}

/** The most characters of a first message (`phonecreate::MAX_FIRST`). */
export const MAX_FIRST = 8000;
/** The most a file joined weighs (a PDF, a text): under the core's 18 MB of a message, through the phone's network. */
export const MAX_FILE = 8 * 1024 * 1024;

export const making = $state<{
  /** The clones this phone started, the latest first. */
  clones: Followed[];
  /** Each space's projects, as it said them last (`readProjects`). */
  projects: Record<string, GlanceProject[]>;
  /** A clone that became ready (or failed) while its sheet was closed: the band that says so. */
  told: Followed | null;
}>({ clones: [], told: null, projects: {} });

// ---------- pure ----------

/** The folder a clone of `url` goes in, as git names it (`serverfolders::folder_of`). */
export function folderOf(url: string): string {
  const u = url.trim().replace(/\/+$/, '');
  const last = u.split(/[/:]/).pop() ?? '';
  return last.replace(/\.git$/, '');
}

/** Whether `url` looks like an address a server clones (https or ssh); the core checks it again, wholly. */
export function cloneable(url: string): boolean {
  const u = url.trim();
  return /^https:\/\/[^\s/]+\/\S+$/.test(u) || /^ssh:\/\/\S+$/.test(u) || /^[\w.-]+@[\w.-]+:\S+$/.test(u);
}

/** The spaces a project is made on: the servers that answer. « Ce poste » never (its reason said apart). */
export const serverSpaces = (spaces: PhoneSpace[]): PhoneSpace[] => spaces.filter((s) => !s.here);

/** Whether a space can be chosen now: it answers, and serves what makes a project (ESC-834: a core of before them not). */
export const reachable = (s: PhoneSpace): boolean =>
  !s.here && stateOf(s) === 'open' && serves(s.conn, 'clone_start') && serves(s.conn, 'fs_browse');

/** A colour no project of the space has yet, else the first. */
export function freeColor(projects: Pick<GlanceProject, 'color'>[]): string {
  const used = new Set(projects.map((p) => p.color));
  return PROJECT_COLORS.find((c) => !used.has(c)) ?? PROJECT_COLORS[0];
}

/** « 38 Mo », « 512 Ko »: bytes as the progress says them. */
export function sizeOf(bytes: number): string {
  if (bytes >= 1024 * 1024 * 1024) return t('mobile.newProject.gb', { n: (bytes / 1024 ** 3).toFixed(1) });
  if (bytes >= 1024 * 1024) return t('mobile.newProject.mb', { n: Math.round(bytes / 1024 ** 2) });
  return t('mobile.newProject.kb', { n: Math.max(1, Math.round(bytes / 1024)) });
}

/** Why a clone failed, as the phone says it: no access names the space, and what to do. */
export function failureOf(space: string, job: CloneJob): string {
  if (job.noAccess) return t('mobile.newProject.noAccess', { space });
  return job.error ?? t('mobile.newProject.failed');
}

/** The projects of every space that answers, each with its space, to make an agent in: as each said them (`lists`). */
export function agentProjects(
  spaces: PhoneSpace[],
  lists: Record<string, GlanceProject[]>,
): { space: PhoneSpace; project: GlanceProject }[] {
  const out: { space: PhoneSpace; project: GlanceProject }[] = [];
  for (const s of spaces) {
    // A space that does not serve the launch of an agent (ESC-834): its projects not offered.
    if (stateOf(s) !== 'open' || !serves(s.conn, 'agent_launch')) continue;
    for (const p of lists[s.id] ?? []) out.push({ space: s, project: p });
  }
  return out;
}

/** Each space's projects read (`board_glance`, its projects all, the glance naming only those with an agent or a request). */
export async function readProjects(): Promise<void> {
  await Promise.all(
    phone.spaces
      .filter((s) => stateOf(s) === 'open')
      .map(async (s) => {
        try {
          const g = await callIn<{ projects: GlanceProject[] }>(s.id, 'board_glance', {});
          making.projects = { ...making.projects, [s.id]: g.projects };
        } catch {
          // Cut meanwhile: what it said last stays.
        }
      }),
  );
}

// ---------- the clones ----------

function follow(space: string, job: CloneJob): void {
  const at = making.clones.findIndex((c) => c.space === space && c.job.id === job.id);
  const before = at >= 0 ? making.clones[at].job : null;
  // A late message never takes a clone back (its share never goes down, an end stays an end).
  if (before && before.state !== 'running') return;
  if (before && job.state === 'running' && job.percent < before.percent) return;
  if (at >= 0) making.clones[at] = { space, job };
  else making.clones.unshift({ space, job });
  // Ended while its sheet is closed: the band says so (open, the sheet does).
  if (before && job.state !== 'running' && nav.sheet !== 'newProject') making.told = { space, job };
}

/** « Cloner »: `url` cloned on `space` into `parent/folder`, the project `name` made of it once ready. */
export async function startClone(
  space: string,
  url: string,
  parent: string,
  folder: string,
  name: string,
  color: string,
): Promise<CloneJob> {
  const progress = new Channel<CloneJob>();
  progress.onmessage = (job) => follow(space, job);
  const job = await callIn<CloneJob>(space, 'clone_start', {
    url: url.trim(),
    parent,
    folder: folder.trim(),
    project: { name: name.trim() || folderOf(url), color },
    progress,
  });
  // The channel may have spoken first.
  if (!making.clones.some((c) => c.space === space && c.job.id === job.id)) making.clones.unshift({ space, job });
  return making.clones.find((c) => c.space === space && c.job.id === job.id)?.job ?? job;
}

/** The clones of this phone that run, read again in their space (the channel is gone after a cut). */
export async function readClones(): Promise<void> {
  const spaces = new Set(making.clones.filter((c) => c.job.state === 'running').map((c) => c.space));
  await Promise.all(
    [...spaces].map(async (space) => {
      try {
        const jobs = await callIn<CloneJob[]>(space, 'clone_jobs', {});
        for (const job of jobs) if (making.clones.some((c) => c.space === space && c.job.id === job.id)) follow(space, job);
      } catch {
        // Cut: read again at the next turn.
      }
    }),
  );
}

/** The clones under way read every few seconds; stopped by the function returned. */
export function watchClones(every = CLONES_EVERY): () => void {
  const timer = setInterval(() => {
    if (making.clones.some((c) => c.job.state === 'running')) void readClones();
  }, every);
  return () => clearInterval(timer);
}

/** The band of a clone ended put away. */
export function dismissTold(): void {
  making.told = null;
}

/** The latest clone of `space`, if any. */
export const latestClone = (space: string): CloneJob | null => making.clones.find((c) => c.space === space)?.job ?? null;

// ---------- a folder of the server ----------

/** A folder of `space` listed (none: where its browser opens, `~/projets`). */
export const browse = (space: string, path?: string): Promise<Listing> => callIn<Listing>(space, 'fs_browse', path ? { path } : {});

/** « Créer le projet » from the folder `path` of `space`. */
export async function projectFromFolder(space: string, path: string, name: string, color: string): Promise<{ id: string; name: string }> {
  return callIn<{ id: string; name: string }>(space, 'folder_project', {
    path,
    name: name.trim() || (path.split(/[/\\]/).filter(Boolean).pop() ?? path),
    color,
  });
}

// ---------- an agent ----------

/** What the project does by habit for a new agent. */
export const habitsOf = (space: string, projectId: string): Promise<AgentHabits> =>
  callIn<AgentHabits>(space, 'agent_habits', { projectId });

/** A file's bytes or text, by a `FileReader` (what every WebView has). */
function read(file: File, bytes: boolean): Promise<ArrayBuffer | string> {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(r.result as ArrayBuffer | string);
    r.onerror = () => reject(r.error);
    if (bytes) r.readAsArrayBuffer(file);
    else r.readAsText(file);
  });
}

/** A file of the phone as an attachment: a picture made smaller, a PDF, a text; why not, else. */
export async function fileAttachment(
  file: File,
  photo: (f: File) => Promise<(Attachment & { url?: string }) | null>,
): Promise<Attachment | string> {
  if (file.type.startsWith('image/')) {
    const a = await photo(file);
    return a ? { name: a.name, mediaType: a.mediaType, data: a.data } : t('mobile.newAgent.fileTooBig');
  }
  if (file.size > MAX_FILE) return t('mobile.newAgent.fileTooBig');
  if (file.type === 'application/pdf') {
    const bytes = new Uint8Array((await read(file, true)) as ArrayBuffer);
    let bin = '';
    for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
    return { name: file.name, mediaType: 'application/pdf', data: btoa(bin) };
  }
  if (file.type.startsWith('text/') || /\.(md|txt|csv|json|log|ya?ml|toml)$/i.test(file.name)) {
    return { name: file.name, mediaType: 'text/plain', data: (await read(file, false)) as string };
  }
  return t('mobile.newAgent.fileKind');
}

/**
 * « Lancer l'agent »: under the system's lock, the agent made in `projectId` of `space` with its first message; its id
 * and name, for its conversation opened at once (ESC-7).
 */
export async function launchAgent(
  space: PhoneSpace,
  project: GlanceProject,
  text: string,
  attachments: Attachment[],
  isolated: boolean,
  mode: string,
): Promise<{ id: string; name: string } | 'cancelled'> {
  if (mode === 'bypassPermissions') throw t('mobile.newAgent.noBypass');
  const reason = t('mobile.lock.reason', { what: t('mobile.newAgent.lock', { project: project.name }), space: space.name });
  if (!(await confirmByLock(reason))) return 'cancelled';
  const a = await callIn<{ id: string; name?: string }>(space.id, 'agent_launch', {
    projectId: project.id,
    text: text.trim(),
    attachments,
    isolated,
    mode,
  });
  return { id: a.id, name: a.name ?? '' };
}

/** A space by its id. */
export const spaceById = (id: string): PhoneSpace | undefined => phone.spaces.find((s) => s.id === id);
