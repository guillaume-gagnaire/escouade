/**
 * « Nouveau ticket » on the phone (MO-11, `docs/MOBILE.md` § 3.12, M16): the project and its column (« À faire »), the
 * system's dictation live, the title and the criteria drawn from it (`dictation.ts`), to read again and correct; then
 * « Créer dans À faire » (`ticket_create`) or « Créer et lancer » (the system's lock first, M3, then `ticket_create`
 * and `ticket_start`). Neither files, dependencies nor a branch to take up: the ticket is written whole at the computer.
 *
 * The dictation is the system's, on the device (M9): the plugin's `listen` and its `heard` events. The keyboard's own
 * microphone works too, in the field of what was said. The audio never reaches Escouade's core: only the ticket's text.
 */

import type { PluginListenerHandle } from '@capacitor/core';
import { locale, t } from '$shared/lib/i18n';
import { EscouadeMobile, type EscouadeMobilePlugin, type Heard, type ListenEnded } from '@escouade/capacitor-mobile';
import { choose, kanban, showColumn, type Choice } from './board.svelte';
import { joinHeard, splitDictation } from './dictation';
import { confirmByLock } from './lock';
import { goTab } from './nav.svelte';
import { callIn, phone } from './phone-spaces.svelte';
import { serves } from '$shared/lib/connection.svelte';

type Dictation = Pick<EscouadeMobilePlugin, 'listen' | 'stopListening' | 'addListener'>;
let plugin: Dictation = EscouadeMobile;

/** A test's plugin in place of the app's; the app's again with none. */
export function useDictation(fake: Dictation | null): void {
  plugin = fake ?? EscouadeMobile;
}

/** The ticket being dictated. */
export const ticket = $state<{
  /** Its project, and its space. */
  choice: Choice | null;
  /** What was said and settled (the field, which the keyboard can change too). */
  said: string;
  /** The phrase under way, while the dictation hears it. */
  partial: string;
  listening: boolean;
  /** When the dictation began (ms), for its time. */
  since: number;
  /** No dictation on this phone (or the microphone refused): the keyboard's remains. */
  noDictation: boolean;
  /** The title and the criteria as the user corrected them; null: they follow what is said. */
  title: string | null;
  criteria: string[] | null;
  /** The gesture under way. */
  busy: 'create' | 'launch' | null;
  error: string | null;
}>({
  choice: null,
  said: '',
  partial: '',
  listening: false,
  since: 0,
  noDictation: false,
  title: null,
  criteria: null,
  busy: null,
  error: null,
});

// ---------- what the screen reads ----------

/** All that was heard, the phrase under way included. */
export const heardNow = (): string => joinHeard(ticket.said, ticket.partial);

/** The ticket as it will be created: what the user corrected, else what was said. */
export function current(): { title: string; description: string; criteria: string[] } {
  const split = splitDictation(heardNow());
  return {
    title: (ticket.title ?? split.title).trim(),
    description: split.description,
    criteria: (ticket.criteria ?? split.criteria).map((c) => c.trim()).filter(Boolean),
  };
}

/** Whether it can be created: a project and a title. */
export const ready = (): boolean => ticket.choice !== null && current().title !== '' && ticket.busy === null;

/** The project to create it in: the Kanban's when it has one, else the first project of the first space. */
export function defaultChoice(): Choice | null {
  const chosen = kanban.choice && phone.spaces.find((s) => s.id === kanban.choice?.space);
  if (kanban.choice && (!chosen || serves(chosen.conn, 'ticket_create'))) return kanban.choice;
  for (const s of phone.spaces) {
    if (!serves(s.conn, 'ticket_create')) continue;
    const first = kanban.lists[s.id]?.[0];
    if (first) return { space: s.id, project: first.id };
  }
  return null;
}

// ---------- the form ----------

/** A new ticket begun: nothing said yet, in the project of the Kanban. */
export function begin(): void {
  Object.assign(ticket, {
    choice: defaultChoice(),
    said: '',
    partial: '',
    listening: false,
    since: 0,
    noDictation: false,
    title: null,
    criteria: null,
    busy: null,
    error: null,
  });
}

/** The title corrected by hand: it no longer follows what is said. */
export function setTitle(value: string): void {
  ticket.title = value;
}

/** A criterion corrected, added or removed by hand: they no longer follow what is said. */
export function setCriterion(i: number, value: string): void {
  const list = [...(ticket.criteria ?? splitDictation(heardNow()).criteria)];
  list[i] = value;
  ticket.criteria = list;
}

export function addCriterion(): void {
  ticket.criteria = [...(ticket.criteria ?? splitDictation(heardNow()).criteria), ''];
}

export function removeCriterion(i: number): void {
  ticket.criteria = (ticket.criteria ?? splitDictation(heardNow()).criteria).filter((_, j) => j !== i);
}

// ---------- the dictation ----------

let handles: PluginListenerHandle[] = [];

function onHeard(e: Heard): void {
  if (!ticket.listening) return;
  if (e.final) {
    ticket.said = joinHeard(ticket.said, e.text);
    ticket.partial = '';
  } else ticket.partial = e.text;
}

function onEnded(_e: ListenEnded): void {
  // A phrase left under way is kept as it was heard last.
  if (ticket.partial) ticket.said = joinHeard(ticket.said, ticket.partial);
  ticket.partial = '';
  ticket.listening = false;
  void unlisten();
}

async function unlisten(): Promise<void> {
  const old = handles;
  handles = [];
  await Promise.all(old.map((h) => h.remove().catch(() => {})));
}

/** The system's dictation begun; `false` when this phone has none (or refused the microphone). */
export async function listen(): Promise<boolean> {
  if (ticket.listening) return true;
  await unlisten();
  handles = [await plugin.addListener('heard', onHeard), await plugin.addListener('listenEnded', onEnded)];
  ticket.listening = true;
  ticket.since = Date.now();
  ticket.noDictation = false;
  try {
    await plugin.listen({ lang: locale.ui === 'en' ? 'en-US' : 'fr-FR' });
    return true;
  } catch {
    ticket.listening = false;
    ticket.noDictation = true;
    await unlisten();
    return false;
  }
}

/** The dictation ended by the user: its last words come, then its end. */
export async function stopListening(): Promise<void> {
  if (ticket.listening) await plugin.stopListening().catch(() => onEnded({ reason: 'error' }));
}

/** The form left (« Annuler », the system's back): the dictation stops, nothing is created. */
export function leave(): void {
  if (ticket.listening) {
    void plugin.stopListening().catch(() => {});
    ticket.listening = false;
    ticket.partial = '';
    void unlisten();
  }
}

// ---------- creating ----------

const nameOf = (space: string): string => phone.spaces.find((s) => s.id === space)?.name ?? space;

/**
 * The ticket created in « À faire » of its project; with `launch`, under the system's lock first (a cancel creates
 * nothing), then started. Its key once created, null when nothing was created. The Kanban then shows it.
 */
export async function create(launch: boolean): Promise<string | null> {
  const choice = ticket.choice;
  if (!choice || !ready()) return null;
  if (ticket.listening) await stopListening();
  const draft = current();
  ticket.error = null;
  if (launch) {
    const what = t('mobile.ticket.lockLaunch', { title: draft.title });
    if (!(await confirmByLock(t('mobile.lock.reason', { what, space: nameOf(choice.space) })))) return null;
  }
  ticket.busy = launch ? 'launch' : 'create';
  let made: { id: string; key: string };
  try {
    made = await callIn<{ id: string; key: string }>(choice.space, 'ticket_create', {
      projectId: choice.project,
      draft: { ...draft, maxLoops: 5, after: [], branch: '' },
    });
  } catch (e) {
    ticket.error = t('mobile.ticket.failed', { reason: String(e) });
    ticket.busy = null;
    return null;
  }
  let column: 'todo' | 'doing' = 'todo';
  let failed: string | null = null;
  if (launch) {
    try {
      await callIn(choice.space, 'ticket_start', { id: made.id });
      column = 'doing';
    } catch (e) {
      // Created, not started: it waits in « À faire », where the Kanban shows it.
      failed = t('mobile.ticket.notStarted', { key: made.key, reason: String(e) });
    }
  }
  ticket.busy = null;
  begin();
  choose(choice);
  showColumn(column);
  kanban.error = failed;
  goTab('kanban');
  return made.key;
}
