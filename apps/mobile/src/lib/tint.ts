/**
 * The phone's tint (ESC-838, direction B): the light of the project in front, as the desktop tints its window
 * (`applyTheme`). An agent's conversation takes its project's colour, the Kanban the colour of the project it shows;
 * the views of all the spaces (« À toi », « Agents », « Réglages ») keep Escouade's own (null).
 */
import type { GlanceProject } from '$shared/lib/spaces.svelte';
import type { Choice } from './board.svelte';
import type { Talk } from './nav.svelte';
import type { PhoneSpace } from './phone-spaces.svelte';

export function tintOf(
  talk: Pick<Talk, 'space' | 'agent'> | null,
  tab: string,
  spaces: Pick<PhoneSpace, 'id' | 'glance'>[],
  choice: Choice | null,
  lists: Record<string, GlanceProject[]>,
): string | null {
  if (talk) {
    const g = spaces.find((s) => s.id === talk.space)?.glance;
    const agent = g?.agents.find((a) => a.id === talk.agent) ?? g?.resting?.find((a) => a.id === talk.agent);
    return g?.projects.find((p) => p.id === agent?.projectId)?.color ?? null;
  }
  if (tab === 'kanban' && choice) return lists[choice.space]?.find((p) => p.id === choice.project)?.color ?? null;
  return null;
}
