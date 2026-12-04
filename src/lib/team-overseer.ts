// The screen « Overseer d'équipe » (OE-4, `src-tauri/src/teams_thread.rs`, docs/TEAM-OVERSEER.md §6): the team's
// thread, its Overseer's actions and their « Annuler », the administrators' instructions, where it runs. Pure functions
// here, the screen in `components/team/TeamOverseer.svelte`.

import { invoke } from './transport';
import { fDateTime, fTime } from './format';
import { t } from './i18n';

export type Role = 'admin' | 'member' | 'service';

export interface ActionLine {
  id: string;
  tool: string;
  outcome: 'done' | 'refused' | 'failed';
  why: string | null;
  undoUntil: number | null;
  /** `none`: it does not undo; `open`: it can be; `asked`, `undone`, `refused` (the machine did not), `over`. */
  undo: 'none' | 'open' | 'asked' | 'undone' | 'refused' | 'over';
  undoWhy: string | null;
  canUndo: boolean;
}

export interface ThreadLine {
  seq: number;
  /** « m-17 ». */
  id: string;
  /** Milliseconds. */
  at: number;
  kind: 'say' | 'answer' | 'action' | 'directive' | 'withdraw' | 'switch' | 'state';
  by: string;
  role: Role | string;
  mine: boolean;
  /** Its device is no longer in the team: kept, obeyed by none. */
  revoked: boolean;
  text: string;
  said: boolean;
  project: string | null;
  to: number | null;
  action: ActionLine | null;
}

export interface DirectiveLine {
  id: string;
  summary: string;
  quote: string;
  message: number;
  author: string;
  /** Its author is an administrator now: else it no longer holds. */
  authorAdmin: boolean;
  actions: string[];
  project: string | null;
  until: number | null;
  at: number;
  withdrawn: { by: string; at: number } | null;
  canWithdraw: boolean;
}

export interface LeaseLine {
  state: 'running' | 'waiting' | 'off';
  machine: string | null;
  machineMember: string | null;
  since: number | null;
  switchedBy: string | null;
  switchedAt: number | null;
}

export interface MachineLine {
  member: string;
  name: string;
}

export interface OverseerScreen {
  team: string;
  name: string;
  admin: boolean;
  speaks: boolean;
  me: string;
  items: ThreadLine[];
  directives: DirectiveLine[];
  lease: LeaseLine;
  machines: MachineLine[];
  alarm: 'rollback' | 'rewritten' | 'server' | 'fork' | null;
  refused: number;
  signerName: string;
}

export const teamOverseerApi = {
  get: (team: string) => invoke<OverseerScreen>('team_overseer_thread', { team }),
  say: (team: string, text: string, by: string, project: string | null = null) =>
    invoke<OverseerScreen>('team_overseer_say', { team, text, said: false, project, by }),
  undo: (team: string, action: string, by: string) => invoke<OverseerScreen>('team_overseer_undo', { team, action, by }),
  withdraw: (team: string, directive: string, by: string) => invoke<OverseerScreen>('team_overseer_withdraw', { team, directive, by }),
  switch: (team: string, machine: string | null, by: string) => invoke<OverseerScreen>('team_overseer_switch', { team, machine, by }),
  retry: (team: string) => invoke<OverseerScreen>('team_overseer_retry', { team }),
};

/** « tourne sur build-1 depuis 14:02 », « en attente de build-1 », « éteint ». */
export function leaseText(l: LeaseLine): string {
  if (l.state === 'running')
    return l.since
      ? t('teamOverseer.lease.runningSince', { machine: l.machine ?? '', at: fTime(l.since) })
      : t('teamOverseer.lease.running', { machine: l.machine ?? '' });
  if (l.state === 'waiting') return l.machine ? t('teamOverseer.lease.waitingOn', { machine: l.machine }) : t('teamOverseer.lease.waiting');
  return t('teamOverseer.lease.off');
}

/** Who switched it, and when: « allumé par Alice Martin le 3 déc. à 14:02 ». */
export function switchedText(l: LeaseLine): string {
  if (!l.switchedBy || !l.switchedAt) return '';
  return t(l.state === 'off' ? 'teamOverseer.lease.offBy' : 'teamOverseer.lease.onBy', {
    by: l.switchedBy,
    at: fDateTime(l.switchedAt),
  });
}

/** « administrateur », « membre », « Overseer d'équipe ». */
export function roleText(role: string): string {
  if (role === 'admin') return t('teamOverseer.role.admin');
  if (role === 'service') return t('teamOverseer.role.service');
  return t('teamOverseer.role.member');
}

/** What became of an action's « Annuler ». Empty while it can be undone or never could. */
export function undoText(a: ActionLine): string {
  switch (a.undo) {
    case 'asked':
      return t('teamOverseer.undo.asked');
    case 'undone':
      return t('teamOverseer.undo.undone');
    case 'refused':
      return a.undoWhy ? t('teamOverseer.undo.refusedWhy', { why: a.undoWhy }) : t('teamOverseer.undo.refused');
    case 'over':
      return t('teamOverseer.undo.over');
    default:
      return '';
  }
}

/** The instructions in force first, then those withdrawn. */
export function splitDirectives(ds: DirectiveLine[]): { live: DirectiveLine[]; gone: DirectiveLine[] } {
  return { live: ds.filter((d) => !d.withdrawn), gone: ds.filter((d) => !!d.withdrawn) };
}

/** The lines the discussion shows: the switches and the states said in it, the messages, the answers and the actions. */
export function shownLines(items: ThreadLine[]): ThreadLine[] {
  return items.filter((i) => i.kind !== 'withdraw' && i.kind !== 'directive');
}

/** What a line of a switch or a state says. */
export function eventText(i: ThreadLine, machines: MachineLine[]): string {
  if (i.kind === 'switch') {
    if (!i.text) return t('teamOverseer.event.off', { by: i.by });
    const name = machines.find((m) => m.member === i.text)?.name ?? i.text.slice(0, 8);
    return t('teamOverseer.event.on', { by: i.by, machine: name });
  }
  return i.text;
}
