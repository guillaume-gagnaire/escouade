// The window of the team (TU-5, docs/TEAM-UX.md § 1 « L'équipe », direction C): its tabs (Membres, Projets, Réglages,
// Administration), the members as the cards show them, the team's settings read in words, and what waits for the tile
// of the rail. Pure functions here, the screens in `components/team/TeamWindow*.svelte`.

import { invoke } from './transport';
import { fDateShort } from './format';
import { t } from './i18n';
import { locks } from './locks.svelte';
import { SETTINGS_ROWS } from './settings-pages';
import { chain, changesOf, applied, type Part, type TeamSettingsView } from './team-settings';
import type { TeamView } from './teams.svelte';

export type Tab = 'members' | 'projects' | 'settings' | 'admin';

/** What a tab may show in its place, with « Retour » to the tab: the full screens of before (TS-8 to TS-17, OE-4). */
export type Sub = 'history' | 'plugins' | 'overseer' | 'costs' | 'audit' | 'breakers';

/** The parts of « Administration », side by side. */
export type AdminPart = 'costs' | 'audit' | 'breakers';

export interface TeamDeviceView {
  id: string;
  kind: 'desktop' | 'phone' | 'server' | 'unknown';
  /** The day of its last passage on the server (seconds, midnight UTC); null before the server kept it. */
  lastSeen: number | null;
  me: boolean;
}

/** A member of the team (TU-2, `teams::TeamMemberView`). */
export interface TeamMemberView {
  id: string;
  name: string | null;
  role: 'admin' | 'member' | 'service';
  me: boolean;
  devices: TeamDeviceView[];
}

/** What « Retirer » gave: the person is out of the group; `codeError` says why the code is not replaced yet, when it was asked,
 *  `serverError` why the server is not known to have let go of all their devices yet (tried again on its own, ESC-917). */
export interface MemberRemoved {
  team: TeamView;
  codeError: string | null;
  serverError: string | null;
}

export const teamWindowApi = {
  members: (team: string) => invoke<TeamMemberView[]>('team_members', { team }),
  setRole: (team: string, member: string, role: 'admin' | 'member') => invoke<TeamView>('team_set_role', { team, member, role }),
  /** « Retirer » : with `newCode`, the team code they may know is replaced too. The desktop's only. */
  remove: (team: string, member: string, newCode: boolean) => invoke<MemberRemoved>('team_member_remove', { team, member, newCode }),
};

/** The tabs a member sees: « Administration » for the administrators alone. */
export function tabsOf(team: Pick<TeamView, 'role'>): Tab[] {
  return team.role === 'admin' ? ['members', 'projects', 'settings', 'admin'] : ['members', 'projects', 'settings'];
}

/** Where an older step of the window lands now: its tab, and the screen it shows in it. An administrator finds the costs,
 *  the audit and the breakers in « Administration »; a member in « Réglages ». */
export function placeOf(step: string, admin: boolean): { tab: Tab; sub: Sub | null; part: AdminPart | null } {
  switch (step) {
    case 'projects':
      return { tab: 'projects', sub: null, part: null };
    case 'overseer':
      return { tab: 'projects', sub: 'overseer', part: null };
    case 'settings':
      return { tab: 'settings', sub: 'history', part: null };
    case 'plugins':
      return { tab: 'settings', sub: 'plugins', part: null };
    case 'costs':
    case 'audit':
    case 'breakers':
      return admin ? { tab: 'admin', sub: null, part: step } : { tab: 'settings', sub: step, part: null };
    default:
      return { tab: 'members', sub: null, part: null };
  }
}

/** What waits in a team, for the pill of its tile and of « Membres »: the requests to enter. */
export function waitingOf(team: Pick<TeamView, 'admissions' | 'joined' | 'alarm' | 'requests'>): number {
  if (!team.joined || team.alarm) return 0;
  return (team.admissions?.length ?? 0) + (team.requests?.length ?? 0);
}

/** The letters of a plaque: « Acme » → « A », « Léa Moreau » → « LM ». */
export function initials(name: string, max = 2): string {
  const words = name
    .trim()
    .split(/[\s._-]+/)
    .filter(Boolean);
  const letters = words.slice(0, max).map((w) => [...w][0] ?? '');
  return letters.join('').toLocaleUpperCase() || '?';
}

/** A member's name; before they wrote one in a project of the team, « Membre 1a2b3c4d ». */
export function memberName(m: Pick<TeamMemberView, 'name' | 'id' | 'role'>): string {
  if (m.name?.trim()) return m.name.trim();
  return m.role === 'service'
    ? t('teamWindow.members.machine', { id: m.id.slice(0, 8) })
    : t('teamWindow.members.unnamed', { id: m.id.slice(0, 8) });
}

export function roleText(role: TeamMemberView['role']): string {
  return t(`teamWindow.roles.${role}`);
}

export function kindText(kind: TeamDeviceView['kind']): string {
  return t(`teamWindow.devices.${kind}`);
}

/** The day a device was last seen, as the server keeps it (a day, no hour): « aujourd'hui », « hier », « il y a 3 j ». */
export function seenText(lastSeen: number | null, nowMs: number): string {
  if (lastSeen === null) return t('teamWindow.devices.never');
  const day = (ms: number) => Math.floor(ms / 86_400_000);
  const d = day(nowMs) - day(lastSeen * 1000);
  if (d <= 0) return t('teamWindow.devices.today');
  if (d === 1) return t('teamWindow.devices.yesterday');
  return t('teamWindow.devices.days', { n: d });
}

/** People first (administrators, then members, by name), this device's member at the head; the machines apart. */
export function sortMembers(list: TeamMemberView[]): { people: TeamMemberView[]; machines: TeamMemberView[] } {
  const rank = (m: TeamMemberView) => (m.me ? 0 : m.role === 'admin' ? 1 : 2);
  const people = list.filter((m) => m.role !== 'service').sort((a, b) => rank(a) - rank(b) || memberName(a).localeCompare(memberName(b)));
  return { people, machines: list.filter((m) => m.role === 'service') };
}

/** « 5 membres, 7 appareils ». */
export function membersLine(people: TeamMemberView[]): string {
  const devices = people.reduce((n, m) => n + m.devices.length, 0);
  return t('teamWindow.members.count', {
    members: t('teamWindow.members.people', { count: people.length }),
    devices: t('teamWindow.members.devices', { count: devices }),
  });
}

// ---------- the settings, in words ----------

export type Consent = 'pending' | 'accepted' | null;

export interface SettingLine {
  part: Part;
  key: string;
  /** What it is, in words: the register's label of the row it sets, else a name of its own, else the key. */
  label: string;
  /** The key is shown as such: no word for it. */
  raw: boolean;
  value: string;
  reason: string | null;
  /** Who wrote it last: the author of the version that last changed it. */
  by: string | null;
  consent: Consent;
}

/** Keys with no row of the register, named here. */
const NAMED: Record<string, () => string> = {
  'proxy.url': () => t('teamWindow.settings.keys.proxyUrl'),
  'proxy.authorities': () => t('teamWindow.settings.keys.proxyAuthorities'),
  'proxy.exclusions': () => t('teamWindow.settings.keys.proxyExclusions'),
};

/** The label of a key of the team's file, in words. */
export function labelOf(key: string, team: string | null = null): { label: string; raw: boolean } {
  const named = NAMED[key];
  if (named) return { label: named(), raw: false };
  const rows = ((team && locks.teams[team]) || locks.current).rows ?? {};
  for (const r of SETTINGS_ROWS) if (rows[r.id]?.includes(key)) return { label: r.label, raw: false };
  return { label: key, raw: true };
}

/** A value as words: « Oui », « Non », a list joined, a text as it is. */
export function valueText(v: unknown): string {
  if (v === true) return t('teamWindow.settings.yes');
  if (v === false) return t('teamWindow.settings.no');
  if (v === null || v === undefined) return '—';
  if (Array.isArray(v)) return v.length ? v.map(valueText).join(', ') : t('teamWindow.settings.none');
  if (typeof v === 'object') return JSON.stringify(v);
  return String(v);
}

/** Who last changed each key of the chain (by part), from the oldest version to the one in force. */
export function authorsOf(s: TeamSettingsView): Map<string, string> {
  const out = new Map<string, string>();
  for (const version of [...chain(s.view)].reverse())
    for (const c of changesOf(s.view, version)) if (c.part !== 'team') out.set(`${c.part}:${c.key}`, version.by);
  return out;
}

/** The settings in force, a line each: what is imposed, what is recommended, what waits for (or has) this device's
 *  consent. Read from the effective view: what this device applies. */
export function settingLines(s: TeamSettingsView): { enforced: SettingLine[]; defaults: SettingLine[]; asked: SettingLine[] } {
  const e = s.view.effective;
  const authors = authorsOf(s);
  const pending = new Map(e.pending.map((p) => [`${p.part}:${p.key}`, p]));
  const line = (part: Part, key: string, value: unknown): SettingLine => {
    const consent: Consent = pending.has(`${part}:${key}`) ? 'pending' : key in (e.accepted ?? {}) ? 'accepted' : null;
    return {
      part,
      key,
      ...labelOf(key, s.team),
      value: valueText(value),
      reason: e.reasons[key] ?? null,
      by: authors.get(`${part}:${key}`) ?? null,
      consent,
    };
  };
  const sorted = (o: Record<string, unknown>) => Object.keys(o ?? {}).sort();
  const enforced = sorted(e.enforced).map((k) => line('enforced', k, e.enforced[k]));
  const defaults = sorted(e.defaults).map((k) => line('defaults', k, e.defaults[k]));
  const seen = new Set([...enforced, ...defaults].map((l) => `${l.part}:${l.key}`));
  // What waits for this device and is not yet among them (a proposed key, a sensitive one held back), then what it accepted.
  const asked = [
    ...e.pending.filter((p) => !seen.has(`${p.part}:${p.key}`)).map((p) => line(p.part, p.key, p.value)),
    ...sorted(e.accepted)
      .filter((k) => !seen.has(`enforced:${k}`) && !seen.has(`defaults:${k}`))
      .map((k) => line('proposed', k, e.accepted[k])),
  ];
  return { enforced, defaults, asked };
}

/** « Version 7, écrite par Claire Martin le 28 nov. · 2 signatures ». */
export function versionLine(s: TeamSettingsView, nowMs = Date.now()): string | null {
  const now = applied(s.view);
  if (!now) return null;
  return t('teamWindow.settings.version', {
    number: now.number,
    by: now.by,
    date: fDateShort(now.at * 1000, nowMs),
    signatures: t('team.settings.signatures', { count: now.signers.length }),
  });
}
