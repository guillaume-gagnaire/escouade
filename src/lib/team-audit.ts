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
