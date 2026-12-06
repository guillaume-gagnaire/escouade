// The invitation of the team (TU-6, docs/TEAM-UX.md § 1 « Inviter »): a role, the projects, an expiration (72 h by
// default), then « Copier le lien » and the team's six words said aloud. `team_invite` takes the role and the life alone:
// the projects chosen are kept in the core's settings, by invitation, on the device that invites (the one that lets the
// invitee in), and opened to the newcomer once let in — from « Membres » or from « À toi ». A project open to the whole
// team needs nothing; one kept to some members gets the newcomer in its list.

import { api } from './ipc';
import { app } from './state.svelte';
import type { Settings } from './types';
import { teamProjectsApi, draftOf, listedOf, type TeamProjectView } from './team-projects';

/** The lives an invitation offers, in hours: 72 h first chosen. */
export const LIVES = [24, 72, 168] as const;
export const DEFAULT_LIFE = 72;

/** A choice is forgotten after the longest life of a link, and a day. */
const KEEP_MS = (168 + 24) * 3600 * 1000;

type Kept = NonNullable<Settings['teamInviteProjects']>;

function read(): Kept {
  return app.settings?.teamInviteProjects ?? {};
}

/** Kept in the settings of the core: they live past a restart, on the device that lets the invitee in. */
function write(all: Kept) {
  if (!app.settings) return;
  app.settings.teamInviteProjects = all;
  app.run(api.saveSettings(JSON.parse(JSON.stringify(app.settings)) as Settings));
}

/** The invitation's id (hex), read from its link: `escouade://team/join/<server>/<id>#…`. */
export function invitationOf(url: string): string | null {
  return /\/([0-9a-f]{32})#/.exec(url)?.[1] ?? null;
}

/** The projects kept to some members: those an invitation chooses. The others are open to the whole team. */
export const restricted = (projects: TeamProjectView[]) => projects.filter((p) => p.access.kind === 'members');

/** What the invitation will open, from « Tous » or « Choisir… »: the ids of the projects kept to some members. */
export function chosen(projects: TeamProjectView[], all: boolean, picked: string[]): string[] {
  return restricted(projects)
    .filter((p) => all || picked.includes(p.id))
    .map((p) => p.id);
}

/** Keeps the projects an invitation chose; none: nothing to keep. */
export function remember(invitation: string, team: string, projects: string[], now = Date.now()) {
  const all = { ...read() };
  for (const [k, v] of Object.entries(all)) if (now - v.at > KEEP_MS) delete all[k];
  if (projects.length) all[invitation] = { team, projects, at: now };
  else delete all[invitation];
  write(all);
}

/** The projects an invitation chose, as kept. */
export function chosenFor(invitation: string): string[] {
  return read()[invitation]?.projects ?? [];
}

/** Forgets an invitation's choice: refused, or done. */
export function forget(invitation: string) {
  const all = { ...read() };
  if (!(invitation in all)) return;
  delete all[invitation];
  write(all);
}

/**
 * The newcomer let in (`member`, hex): the projects its invitation chose, kept to some members, open to it now. Answers
 * the names of the projects opened; a project that went meanwhile, or opened already, is left.
 */
export async function openProjects(team: string, invitation: string, member: string): Promise<string[]> {
  const ids = chosenFor(invitation);
  forget(invitation);
  if (!ids.length || !member) return [];
  const view = await teamProjectsApi.get(team);
  const opened: string[] = [];
  for (const p of view.projects) {
    if (!ids.includes(p.id) || p.access.kind !== 'members' || p.access.members.includes(member)) continue;
    const draft = draftOf(p);
    draft.access = { kind: 'members', members: [...p.access.members, member] };
    await teamProjectsApi.put(team, p.id, listedOf(draft));
    opened.push(p.name);
  }
  return opened;
}
