// « Ce que l'audit de l'équipe reçoit de ce poste » (AU-4, `src-tauri/src/teamaudit.rs`): whether the team's audit is
// on, the sorts of facts this device says of itself, what waits, and the last facts that went, exactly as they went.

import { invoke } from './transport';

export interface SentFact {
  event: string;
  /** This device's hour of the fact (ms). */
  at: number;
  target: Record<string, unknown>;
  detail: Record<string, unknown>;
}

export interface TeamAuditView {
  on: boolean;
  kinds: string[];
  pending: number;
  /** The newest first. */
  sent: SentFact[];
}

export const teamAuditApi = {
  get: (team: string) => invoke<TeamAuditView>('team_audit', { team }),
};

/** What went of a fact, as it went: its target and its detail, on one line. */
export function partsOf(f: SentFact): string {
  const text = (v: Record<string, unknown>) => (Object.keys(v).length ? JSON.stringify(v) : '');
  return [text(f.target), text(f.detail)].filter(Boolean).join(' · ');
}

// ---------- The audit machine (AU-5, `src-tauri/src/teamauditor.rs`): Réglages › Équipe › Audit ----------

/** Where the machine's audit goes (the team server's options: `--audit-file`, `--audit-syslog`…). */
export interface OutputConfig {
  file: string | null;
  stdout: boolean;
  syslog: string | null;
  syslogCa: string | null;
  cef: boolean;
}

export interface MachineConfig {
  on: boolean;
  outputs: OutputConfig;
  /** The server's audit keys to inscribe: `server-…` → `ed25519:…`. */
  serverKeys: Record<string, string>;
}

export interface MachineStatus {
  emitter: boolean;
  emitting: boolean;
  device: string;
  outputs: string[];
  failing: string[];
  events: number;
  waiting: number;
  seq: number;
  /** Milliseconds. */
  lastPass: number | null;
  checkpointAt: number | null;
  error: string | null;
  projects: number;
  unfollowed: string[];
}

export interface AuditScreen {
  on: boolean;
  /** Who switched it on or off last, named. */
  switchedBy: string | null;
  /** The team's machine switched it. */
  switchedByMachine: boolean;
  /** This device emits the team's audit (its machine, else an administrator's). */
  emitter: boolean;
  admin: boolean;
  /** The team has a machine of service. */
  machine: boolean;
  serverKeys: string[];
  heads: number;
}

export interface MachineView {
  team: string;
  screen: AuditScreen;
  kinds: string[];
  config: MachineConfig;
  status: MachineStatus;
}

export interface Exports {
  keys: string;
  checkpoints: string;
}

export const teamAuditMachineApi = {
  get: (team: string) => invoke<MachineView>('team_audit_machine', { team }),
  set: (team: string, config: MachineConfig) => invoke<MachineView>('team_audit_machine_set', { team, config }),
  exports: (team: string) => invoke<Exports>('team_audit_exports', { team }),
  serverKey: (team: string, emitter: string, pub: string) => invoke<MachineView>('team_audit_server_key', { team, emitter, public: pub }),
};

/** The families of events, in the order of docs/TEAM-AUDIT.md §1. */
export const FAMILIES = ['members', 'access', 'settings', 'killswitch', 'store', 'tickets', 'audit'] as const;
export type Family = (typeof FAMILIES)[number];

/** The family of an event, by its name. */
export function familyOf(event: string): Family {
  const head = event.split('.')[0];
  if (['team', 'member', 'device', 'role', 'epoch', 'invitation', 'recovery', 'escrow'].includes(head)) return 'members';
  if (['session', 'rate', 'client', 'request', 'project', 'stream'].includes(head)) return 'access';
  if (['settings', 'command', 'policy', 'lock'].includes(head)) return 'settings';
  if (head === 'killswitch') return 'killswitch';
  if (['store', 'plugin'].includes(head)) return 'store';
  if (head === 'audit') return 'audit';
  return 'tickets';
}

/** The events by family, each family in the order of the list. */
export function byFamily(kinds: string[]): [Family, string[]][] {
  return FAMILIES.map((f) => [f, kinds.filter((k) => familyOf(k) === f)] as [Family, string[]]).filter(([, ks]) => ks.length > 0);
}

/** An empty setting of the outputs. */
export function noOutputs(): OutputConfig {
  return { file: null, stdout: false, syslog: null, syslogCa: null, cef: false };
}

/** A field typed, trimmed: null when empty. */
export function given(v: string | null | undefined): string | null {
  const s = (v ?? '').trim();
  return s ? s : null;
}

/** What is wrong with the outputs before they are sent (the core checks them again). */
export function outputsProblem(o: OutputConfig): 'none' | 'syslog' | 'ca' | 'cef' | null {
  if (!o.file && !o.stdout && !o.syslog) return 'none';
  if (o.syslog && !/^(tls|tcp):\/\/[^:/\s]+(:\d+)$/.test(o.syslog) && !/^(tls|tcp):\/\/\[[^\]]+\]:\d+$/.test(o.syslog)) return 'syslog';
  if (o.syslogCa && !o.syslog) return 'ca';
  if (o.cef && !o.syslog) return 'cef';
  return null;
}

/** `server-…:ed25519:…`, as `escouade-team-server audit-key` prints its two lines: the emitter and the key, else null. */
export function serverKeyOf(text: string): { emitter: string; key: string } | null {
  const emitter = /server-[0-9a-f]{16}/.exec(text)?.[0];
  const key = /ed25519:[A-Za-z0-9+/]{43}=/.exec(text)?.[0];
  return emitter && key ? { emitter, key } : null;
}
