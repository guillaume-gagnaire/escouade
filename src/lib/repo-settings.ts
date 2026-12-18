// The settings a project's repository gives the harnesses (ESC-933): hooks, MCP servers, variables, permissions. They
// wait for the user's trust of the project: until then its agents start without them, and the mode and harness of its
// `.escouade.yml` are left out. The band says it once; Réglages › Projets › Équipe keeps the choice.
import type { Project } from './types';

/** What the repository carries that waits: its files, then the keys of its file held. */
export function waiting(project: Project | null | undefined): string[] {
  const s = project?.shared;
  if (!s?.repoUntrusted || !s.repoSettings) return [];
  return [...s.repoSettings.files, ...s.repoSettings.heldKeys.map((k) => `.escouade.yml : ${k}`)];
}

/** What the band shows for the project: what waits, or null (trusted, nothing to trust, or « Plus tard »). */
export function repoBand(project: Project | null | undefined): string[] | null {
  if (!project || project.shared?.repoBandDismissed) return null;
  const list = waiting(project);
  return list.length ? list : null;
}

/** Whether the project trusts its repository's settings. */
export function repoTrusted(project: Project | null | undefined): boolean {
  return !project?.shared?.repoUntrusted;
}

/** A short list of paths for a sentence: the first three, and how many more. */
export function shortList(list: string[], more: (n: number) => string): string {
  const shown = list.slice(0, 3).join(', ');
  return list.length > 3 ? `${shown} ${more(list.length - 3)}` : shown;
}
