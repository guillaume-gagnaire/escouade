// « Gérer le serveur » of a team server (MT-10, `src-tauri/src/teams_server.rs`, `teams_asks.rs`, `teams_transfer.rs`):
// what its owner and its operators read and set, by this computer's account there. Always this computer's core (`local`),
// even on the space of an execution server: the role is this computer's. The server decides who may.

import { invoke, local } from './transport';
import type { MachineView } from './team-audit';
import type { Created, FoundTeam, RecoverChoice, TeamView } from './teams.svelte';

export interface RecoveryAsked {
  id: string;
  team: string;
  /** The team's name, when this device is in it. */
  teamName: string | null;
  /** The eight characters the asker sees too (`7F3A-91C2`). */
  check: string;
  /** Seconds since the epoch. */
  at: number;
}

export interface EntryAsked {
  /** Its SHA-256. */
  id: string;
  team: string;
  teamName: string | null;
  /** The project's stream, hex; null for the team's. */
  project: string | null;
  seq: number;
  kind: 'commit' | 'message' | 'void';
  epoch: number | null;
  device: string;
  writtenAt: number;
  size: number;
  askedBy: string;
  askedAt: number;
}

export interface ManagedServer {
  server: string;
  role: 'owner' | 'operator';
  recoveries: RecoveryAsked[];
  entries: EntryAsked[];
  /** It presents a certificate its pin refuses: installed again, to prove (`reprove`). */
  certificateChanged: boolean;
}

export interface ServerPolicyView {
  creators: 'allowed' | 'anyone';
  signup: 'gesture';
  teamBytes: number;
  serverBytes: number;
  maxTeams: number;
  teamsPerAccount: number;
  maxFile: number | null;
  usedBytes: number;
}
export type PolicyAsk = Omit<ServerPolicyView, 'signup' | 'usedBytes'>;

export interface ServerRoleView {
  account: string;
  role: 'owner' | 'operator' | 'creator';
  since: number;
  me: boolean;
}

export interface ServerTeamRow {
  id: string;
  name: string | null;
  accounts: number;
  devices: number;
  bytes: number;
  createdAt: number;
  suspendedAt: number | null;
  quota: number | null;
}

export interface ServerSetup {
  version: string;
  listen: string | null;
  tls: string | null;
  behindProxy: boolean;
  database: string;
  files: string;
  s3: string | null;
  audit: string[];
  auditIp: string;
  certificate: string | null;
  certificateNames: string[];
  certificateRenewed: number | null;
  backupAt: number | null;
}

export interface ServerManageView {
  server: string;
  role: 'owner' | 'operator';
  account: string;
  policy: ServerPolicyView;
  roles: ServerRoleView[];
  people: { account: string; name: string }[];
  teams: ServerTeamRow[];
  setup: ServerSetup;
  auditKey: { emitter: string; publicKey: string } | null;
  recoveries: RecoveryAsked[];
  entries: EntryAsked[];
}

export interface ServerUpdate {
  current: string;
  latest: string | null;
  newer: boolean;
  way: 'program' | 'staged' | 'image' | 'coolify' | 'none';
  error: string | null;
  restarts: boolean | null;
}

export interface ServerTransfer {
  what: 'backup' | 'restore';
  step: 'server' | 'moving' | 'done' | 'failed';
  moved: number;
  size: number;
  teams: number;
  error: string | null;
}

export interface RecoveryPending {
  id: string;
  server: string;
  team: string;
  check: string;
  /** Seconds since the epoch. */
  askedAt: number;
  state: 'waiting' | 'granted' | 'refused' | 'needsProof';
}

export type TeamAct = 'suspend' | 'resume' | 'quota' | 'erase';

export const serverManageApi = {
  managed: () => local<ManagedServer[]>('team_servers_managed'),
  get: (server: string) => local<ServerManageView>('team_server_manage', { server }),
  policy: (server: string, policy: PolicyAsk) => local<ServerManageView>('team_server_policy', { server, policy }),
  role: (server: string, account: string, role: 'operator' | 'creator', on: boolean) =>
    local<ServerManageView>('team_server_role', { server, account, role, on }),
  team: (server: string, team: string, act: TeamAct, quota: number | null = null, confirm: string | null = null) =>
    local<ServerManageView>('team_server_team', { server, team, act, quota, confirm }),
  /** « Accorder »/« Refuser » a recovery, « Retirer l'entrée »/« Laisser ». */
  settle: (server: string, id: string, grant: boolean) => local<void>('team_server_settle', { server, id, grant }),
  /** The fingerprint pinned from now on. */
  rotate: (server: string) => local<string>('team_server_rotate', { server }),
  update: (server: string) => local<ServerUpdate>('team_server_update', { server }),
  updateTo: (server: string, to: string | null) => local<ServerUpdate>('team_server_update_to', { server, to }),
  backup: (server: string, path: string) => local<ServerTransfer>('team_server_backup', { server, path }),
  restore: (server: string, path: string) => local<ServerTransfer>('team_server_restore', { server, path }),
  transfer: (server: string) => local<ServerTransfer | null>('team_server_transfer', { server }),
  reprove: (server: string, pasted: string) => local<void>('team_server_reprove', { server, pasted }),
  recoveryAsk: (server: string, team: string, pasted: string | null) =>
    invoke<RecoveryPending>('team_recovery_ask', { server, team, pasted }),
  recoveries: () => invoke<RecoveryPending[]>('team_recoveries'),
  recoverLookAsked: (id: string, words: string, teamWords: string) =>
    invoke<FoundTeam>('team_recover_look_asked', { id, words, teamWords }),
  recoverAsked: (id: string, words: string, teamWords: string, name: string, choice: RecoverChoice) =>
    invoke<Created>('team_recover_asked', { id, words, teamWords, name, choice }),
  recoveryForget: (id: string) => invoke<void>('team_recovery_forget', { id }),
  askDrop: (team: string, project: string | null, seq: number) => invoke<TeamView>('team_ask_drop', { team, project, seq }),
  inscribeServer: (team: string) => invoke<MachineView>('team_audit_inscribe_server', { team }),
};

export const GIB = 1024 ** 3;
export const MIB = 1024 ** 2;

/** A size typed in `unit`, in bytes: a number greater than zero (a comma or a point), else null. */
export function bytesTyped(text: string, unit: number): number | null {
  const s = text.trim().replace(',', '.');
  if (!/^\d+(\.\d+)?$/.test(s)) return null;
  const n = Math.round(Number(s) * unit);
  return Number.isSafeInteger(n) && n > 0 ? n : null;
}

/** Bytes as typed in `unit`: at most two decimals. */
export const inUnit = (bytes: number, unit: number): string => String(Math.round((bytes / unit) * 100) / 100);

/** An id of the server (a team, an account, a device) as a line shows it: its ends. */
export const shortId = (id: string): string => (id.length > 12 ? `${id.slice(0, 6)}…${id.slice(-4)}` : id);

/** How many requests wait for this account on a server. */
export const toSettle = (s: Pick<ManagedServer, 'recoveries' | 'entries'>): number => s.recoveries.length + s.entries.length;

export const BACKUP_EXTENSION = 'escouade-team-backup';

/** The name a backup is offered under: `team.acme.fr-2026-12-17.escouade-team-backup`. */
export function backupName(server: string, at = new Date()): string {
  const day = [at.getFullYear(), at.getMonth() + 1, at.getDate()].map((n) => String(n).padStart(2, '0')).join('-');
  return `${server.replace(/[^A-Za-z0-9.-]/g, '-')}-${day}.${BACKUP_EXTENSION}`;
}
