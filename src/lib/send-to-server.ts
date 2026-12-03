/**
 * « Envoyer sur un serveur… » (ESC-8, `docs/REMOTE.md`, « Envoyer un projet sur un serveur »): a project of this computer
 * and its Kanban sent to a server in one gesture, from the project's menu.
 *
 * The window carries it: what this computer's core gives (`send_*`) goes to the server's own commands (`receive_*`)
 * through the window's connection to that space (`callIn`), in the tunnel. The repository is cloned by the server with
 * its own keys (its `origin`, on its branch), or sent as a git bundle when it has none; the Kanban goes by the remote
 * API, never by files of the repository; the joined files follow one by one, raw.
 */

import { t } from './i18n';
import type { Ticket } from './types';

/** The columns offered: « En revue » goes with « À tester ». */
export type Part = 'todo' | 'doing' | 'review' | 'done';

export interface Identity {
  id: string;
  name: string;
}

/** What the screen says before the send (`sendproject::Plan`). */
export interface Plan {
  projectId: string;
  name: string;
  color: string;
  origin: string | null;
  branch: string;
  ahead: number;
  unpublished: boolean;
  dirty: number;
  multi: boolean;
  counts: { todo: number; doing: number; running: number; review: number; done: number };
  shared: number;
  team: number;
  sent: number;
  attachments: number;
  kept: number;
  identity: Identity;
  settings: Record<string, unknown>;
  bundleMax: number;
  fileMax: number;
}

export interface Existing {
  id: string;
  name: string;
  path: string;
}

/** What the server finds (`receiveproject::Probe`). */
export interface Probe {
  existing: Existing | null;
  parent: string;
  folder: string;
}

export type Arrived =
  | { outcome: 'ok'; project: Existing }
  | { outcome: 'noAccess'; error: string; host: string; port: number; ssh: boolean; unknownHost: boolean };

export interface SentTicket {
  ticket: Ticket;
  running: boolean;
  kept: string[];
}

export interface Made {
  source: string;
  id: string;
  key: string;
}

export interface BoardArrived {
  made: Made[];
  already: Made[];
  files: { source: string; ticket: string; file: string }[];
  identity: boolean;
}

/** The two machines: this computer's core, and the server's. */
export interface Calls {
  here<T>(cmd: string, args?: Record<string, unknown>): Promise<T>;
  there<T>(cmd: string, args?: Record<string, unknown> | Uint8Array, options?: { headers: Record<string, string> }): Promise<T>;
}

export interface Choices {
  /** The columns that go. */
  parts: Part[];
  /** « Déplacer »: each ticket sent is « Sur {serveur} » here; else « Copier ». */
  move: boolean;
}

/** The columns ticked at first: all but « Fait ». */
export const DEFAULT_PARTS: Part[] = ['todo', 'doing', 'review'];

/** How many tickets go with `parts`. */
export function ticketsFor(plan: Pick<Plan, 'counts'>, parts: Part[]): number {
  return parts.reduce((n, p) => n + plan.counts[p], 0);
}

/** The steps of a send, as the screen says them while it goes. */
export type Step = 'clone' | 'bundle' | 'board' | 'files' | 'mark';

/** What the send did. */
export type Sent =
  | {
      kind: 'done';
      project: Existing;
      made: number;
      already: number;
      files: number;
      failed: number;
      kept: number;
      moved: number;
      identity: boolean;
    }
  | { kind: 'noAccess'; access: Extract<Arrived, { outcome: 'noAccess' }> };

/** The project on the server: cloned (or from a bundle), or the one there already. */
export async function sendRepository(c: Calls, plan: Plan, probe: Probe, step: (s: Step) => void): Promise<Arrived> {
  if (probe.existing) return { outcome: 'ok', project: probe.existing };
  const base = {
    source: plan.projectId,
    branch: plan.branch,
    parent: probe.parent,
    folder: probe.folder,
    name: plan.name,
    color: plan.color,
    settings: plan.settings,
  };
  if (plan.origin) {
    step('clone');
    return c.there<Arrived>('receive_project', { incoming: { ...base, origin: plan.origin } });
  }
  step('bundle');
  const bytes = new Uint8Array(await c.here<ArrayBuffer>('send_bundle', { projectId: plan.projectId }));
  const bundle = await c.there<string>('receive_bundle', bytes, { headers: { 'x-name': 'bundle' } });
  step('clone');
  return c.there<Arrived>('receive_project', { incoming: { ...base, bundle } });
}

/** The Kanban (the columns `parts`) made on the server's project `target`, its joined files after it. */
export async function sendBoard(
  c: Calls,
  plan: Plan,
  target: string,
  parts: Part[],
  step: (s: Step) => void,
): Promise<{ arrived: BoardArrived; files: number; failed: number; kept: number; sources: string[] }> {
  step('board');
  const out = await c.here<{ tickets: SentTicket[] }>('send_export', { projectId: plan.projectId, parts });
  const arrived = await c.there<BoardArrived>('receive_board', {
    projectId: target,
    tickets: out.tickets,
    identity: plan.identity,
  });
  let files = 0;
  let failed = 0;
  if (arrived.files.length) step('files');
  for (const f of arrived.files) {
    try {
      const bytes = new Uint8Array(await c.here<ArrayBuffer>('send_file', { projectId: plan.projectId, ticketId: f.source, file: f.file }));
      await c.there('receive_file', bytes, { headers: { 'x-ticket': f.ticket, 'x-file': f.file } });
      files++;
    } catch {
      failed++;
    }
  }
  const kept = out.tickets.reduce((n, s) => n + s.kept.length, 0);
  return { arrived, files, failed, kept, sources: out.tickets.map((s) => s.ticket.id) };
}

/**
 * The whole send: the repository (unless the server has the project already), then the Kanban, then « Déplacer » here.
 * A refusal of access stops it before anything else, for the screen to help.
 */
export async function send(
  c: Calls,
  plan: Plan,
  probe: Probe,
  choices: Choices,
  server: { id: string; name: string },
  step: (s: Step) => void = () => {},
): Promise<Sent> {
  const arrived = await sendRepository(c, plan, probe, step);
  if (arrived.outcome === 'noAccess') return { kind: 'noAccess', access: arrived };
  const project = arrived.project;
  let made = 0;
  let already = 0;
  let files = 0;
  let failed = 0;
  let kept = 0;
  let moved = 0;
  let identity = false;
  if (choices.parts.length) {
    const b = await sendBoard(c, plan, project.id, choices.parts, step);
    made = b.arrived.made.length;
    already = b.arrived.already.length;
    identity = b.arrived.identity;
    ({ files, failed, kept } = b);
    if (choices.move && b.sources.length) {
      step('mark');
      moved = await c.here<number>('send_mark', { projectId: plan.projectId, ids: b.sources, server: server.id, name: server.name });
    }
  }
  return { kind: 'done', project, made, already, files, failed, kept, moved, identity };
}

/** Where to paste the server's public key for a host: the forge's page of the SSH keys, when it is a known one. */
export function keyPage(host: string): string | null {
  const h = host.toLowerCase();
  if (h === 'github.com' || h.endsWith('.github.com')) return 'https://github.com/settings/ssh/new';
  if (h === 'gitlab.com') return 'https://gitlab.com/-/user_settings/ssh_keys';
  if (h === 'bitbucket.org') return 'https://bitbucket.org/account/settings/ssh-keys/';
  if (h === 'codeberg.org') return 'https://codeberg.org/user/settings/keys';
  return null;
}

/** The line that says what does not follow the project. */
export const notFollowing = (): string => t('sendServer.notFollowing');
