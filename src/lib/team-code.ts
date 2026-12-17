// The team code (MT-5, docs/TEAM-MULTI.md §6.3, §7.1): Membres › « Code d'équipe » and the team's Réglages, « Vérifier chaque
// arrivée ». The code is drawn and kept by an administrator's device; the server holds its card under its lookup alone.
// Pure functions here, the panel in `components/team/TeamCode.svelte`.

import { invoke } from './transport';
import { fDateTime } from './format';
import { t } from './i18n';

export type Arrival = 'member' | 'admin';
export type Expiry = 'never' | 'day' | 'week' | 'month';

export interface CodeView {
  /** In four groups: `K7Q4-M2XZ-8PRT-W9HB`. */
  code: string;
  compact: string;
  generation: number;
  role: Arrival;
  /** Seconds; null: never. */
  expires: number | null;
  expired: boolean;
  setAt: number;
}

export interface TeamCodeView {
  admin: boolean;
  name: string;
  server: string;
  /** `escouade://team/code/<server>/<code>/<founder>`; null without a code this device reads. */
  link: string | null;
  view: {
    holds: boolean;
    code: CodeView | null;
    ended: { generation: number; endedAt: number; until: number }[];
    verifyArrivals: boolean;
    published: boolean;
    unreadable: boolean;
    alarm: string | null;
    refused: number;
  };
}

export const EXPIRIES: Expiry[] = ['never', 'day', 'week', 'month'];

/** The expiries a code of this role may have: one that makes administrators always stops (ESC-910). The core holds it. */
export const expiriesOf = (role: Arrival): Expiry[] => (role === 'admin' ? EXPIRIES.filter((e) => e !== 'never') : EXPIRIES);

export const teamCodeApi = {
  get: (team: string) => invoke<TeamCodeView>('team_code', { team }),
  /** « Nouveau code »: the first, or one that retires the one before. */
  renew: (team: string, role: Arrival, expiry: Expiry) => invoke<TeamCodeView>('team_code_change', { team, gesture: 'new', role, expiry }),
  /** « Arrivée comme » or « Expire » on the code in place; no expiry keeps the one it has. */
  settings: (team: string, role: Arrival, expiry: Expiry | null) =>
    invoke<TeamCodeView>('team_code_change', { team, gesture: 'settings', role, expiry }),
  disable: (team: string) => invoke<TeamCodeView>('team_code_change', { team, gesture: 'disable' }),
  verify: (team: string, on: boolean) => invoke<TeamCodeView>('team_code_change', { team, gesture: 'verify', on }),
};

/** What « Copier l'invitation » puts in the clipboard: the team, its server, the code, the link. */
export function invitationText(v: TeamCodeView): string {
  const code = v.view.code;
  if (!code || !v.link) return '';
  return t('teamWindow.code.invitationText', { team: v.name, server: v.server, code: code.code, link: v.link });
}

/** The offer closest to how long a code was given: « Nouveau code » keeps it for the next one. */
export function presetOf(code: CodeView): Expiry {
  if (code.expires === null) return 'never';
  const span = code.expires - code.setAt;
  if (span <= 24 * 3600) return 'day';
  if (span <= 7 * 24 * 3600) return 'week';
  return 'month';
}

/** « Expire le 14 déc. à 10:20 », « N'expire pas », « Expiré ». */
export function expiryLine(code: CodeView): string {
  if (code.expired) return t('teamWindow.code.expired');
  if (code.expires === null) return t('teamWindow.code.neverExpires');
  return t('teamWindow.code.expiresOn', { date: fDateTime(code.expires * 1000) });
}
