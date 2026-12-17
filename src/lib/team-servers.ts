// The team servers of Réglages › Serveurs (MT-7, docs/TEAM-MULTI.md § 12.1): this computer's teams grouped by their
// server, each server with its teams entered and the requests of this account still waiting; and what « Rejoindre avec
// un code » reads in what is pasted (§ 6.4): an invitation link, a team code (`K7Q4-M2XZ-8PRT-W9HB`) or its link
// `escouade://team/code/<server>/<code>/<founder>`, whose end says which team it is (ESC-910).

import type { ManagedServer } from './team-server-manage';
import type { TeamView } from './teams.svelte';

export interface TeamServerGroup {
  /** The server's host, as the teams name it (`team.acme.fr`). */
  host: string;
  /** Its teams entered on this computer, by name. */
  teams: TeamView[];
  /** The requests of this account waiting for an administrator (a team not entered yet). */
  pending: TeamView[];
  /** The teams left or erased (MT-4) whose copies are still on this computer. */
  ended: TeamView[];
  /** Connecté, injoignable (a team that could not be read), or d'une version d'avant (a team of protocol 1). */
  state: 'ok' | 'unreachable' | 'before';
  /** What the last reading said, when it failed. */
  error: string | null;
  /** This computer's account owns or operates it (MT-10), with what waits there. */
  managed: ManagedServer | null;
  /** It presents another certificate, that nothing proves yet (MT-10). */
  certificateChanged: boolean;
  /** The file of the fingerprints was lost: proved again before anything goes to it (ESC-909). */
  pinsLost: boolean;
  /** A device refused is still to be taken out of the account there, as soon as it answers (ESC-909). */
  accountOwed: boolean;
}

const byName = (a: TeamView, b: TeamView) => a.name.localeCompare(b.name);

/** The teams of this computer, by their server, and the servers it manages (one claimed has no team yet): in the order
 *  of their host. */
export function teamServers(list: readonly TeamView[], managed: readonly ManagedServer[] = []): TeamServerGroup[] {
  const hosts = new Map<string, TeamView[]>();
  for (const s of managed) hosts.set(s.server, []);
  for (const team of list) {
    const host = team.server.trim();
    if (!host) continue;
    hosts.set(host, [...(hosts.get(host) ?? []), team]);
  }
  return [...hosts.entries()]
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([host, all]) => {
      const failed = all.find((t) => t.lastError);
      const mine = managed.find((s) => s.server === host) ?? null;
      return {
        host,
        teams: all.filter((t) => t.joined).sort(byName),
        pending: all.filter((t) => !t.joined && !t.ended).sort(byName),
        ended: all.filter((t) => !!t.ended).sort(byName),
        state: all.some((t) => t.legacy) ? 'before' : failed ? 'unreachable' : 'ok',
        error: failed?.lastError ?? null,
        managed: mine,
        certificateChanged: !!mine?.certificateChanged || all.some((t) => t.certificateChanged),
        pinsLost: all.some((t) => t.pinsLost),
        accountOwed: all.some((t) => t.accountOwed),
      };
    });
}

/** What « Rejoindre avec un code » read in what was pasted. */
export type JoinInput =
  | { kind: 'empty' }
  | { kind: 'link'; link: string }
  | { kind: 'code'; code: string; server: string | null }
  | { kind: 'oldLink' }
  | { kind: 'bad' };

/** The characters of a team code (§ 7.1): 16 of them, said in four groups of four. */
const CODE = /^[0-9A-Z]{16}$/;

/** What was pasted: an invitation link (`escouade://team/join/…`), a team code or its link, else nothing known. A link
 *  goes to the core whole, which checks the team it names; one of before ESC-910 names none, and is said as such, never
 *  taken for a code typed. */
export function readJoin(text: string): JoinInput {
  const s = text.trim();
  if (!s) return { kind: 'empty' };
  if (/^escouade:\/\/team\/join\//i.test(s)) return { kind: 'link', link: s };
  const linked = /^escouade:\/\/team\/code\/([^/\s]+)\/([0-9A-Za-z-]+)(?:\/([0-9A-Za-z-]+))?\/?$/i.exec(s);
  if (linked) {
    const [, server, code, founder] = linked;
    const whole = (part: string) => CODE.test(part.replace(/-/g, '').toUpperCase());
    if (!whole(code)) return { kind: 'bad' };
    if (founder === undefined) return { kind: 'oldLink' };
    return whole(founder) ? { kind: 'code', code: s, server } : { kind: 'bad' };
  }
  const code = s.replace(/[\s-]/g, '').toUpperCase();
  return CODE.test(code) ? { kind: 'code', code, server: null } : { kind: 'bad' };
}
