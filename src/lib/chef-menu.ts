// « Nommer chef d’escouade » / « Retirer le rôle de chef d’escouade » in an agent's menu (ESC-882).

import { t } from './i18n';
import type { MenuItem } from './menu.svelte';
import type { Agent, Project } from './types';

/**
 * The entry of an agent's menu about its project's squad lead: to name it when it is not (none named, or another),
 * to take the role back when it is. None for an archived agent. `inForce`: Réglages › Agents › « Les agents peuvent
 * répondre… » is on « Seulement le chef d’escouade »; otherwise naming it is still let, its tooltip says it leads
 * the Kanban but answers no request yet, as the page Équipe does. `set` saves the chef (an agent's id, or null for none).
 */
export function chefMenuItem(
  project: Pick<Project, 'chef'>,
  agent: Pick<Agent, 'id' | 'archived'>,
  inForce: boolean,
  set: (chef: string | null) => void,
): MenuItem | null {
  if (agent.archived) return null;
  if (project.chef === agent.id) return { label: t('nav.sidebar.menu.removeChef'), onClick: () => set(null) };
  return {
    label: t('nav.sidebar.menu.makeChef'),
    title: inForce ? undefined : t('mcp.section.chefOff'),
    onClick: () => set(agent.id),
  };
}
