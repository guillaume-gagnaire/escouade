/**
 * Where the app is (MO-1, MO-5, direction B): its four tabs (À toi, Agents, Kanban, Réglages: ESC-835, direction A of
 * design/mobile-menu-2-3/), the line unfolded in the thread,
 * an agent's conversation opened above the tabs, and the sheet open above everything (the « + » of the header; a
 * render in the viewer, a PDF, a command read in full screen, a file). The system's back goes one step back: it closes
 * the sheet, then the conversation, then folds the line, then brings « À toi » back, then leaves the app (Android
 * puts it in the background, as its other apps do at their first screen). A space's screen (ESC-80), opened from the
 * « Réglages » tab, goes back to it; the question before its car mode turns on closes first. The « + » creates, nothing else.
 *
 * Android's back button comes from Capacitor (`native.ts`); a browser's (the e2e, `npm run dev`) from its history: the
 * page keeps one entry above its own, and each back that comes there is one step.
 */

import { cancelCar, car } from './car.svelte';

export type Tab = 'inbox' | 'agents' | 'kanban' | 'settings';
export const TABS: Tab[] = ['inbox', 'agents', 'kanban', 'settings'];
export type Sheet = 'create' | 'project' | 'viewer' | 'pdf' | 'command' | 'file' | 'newProject' | 'newAgent' | 'ticket' | 'space';

/** An agent's conversation, in its space. */
export interface Talk {
  space: string;
  agent: string;
  /** Its name when the one who opens it knows it (just created: no glance named it yet). */
  name?: string;
}

export const nav = $state<{ tab: Tab; sheet: Sheet | null; talk: Talk | null; open: string | null }>({
  tab: 'inbox',
  sheet: null,
  talk: null,
  open: null,
});

/** The tab a page's address names (`#kanban`: the development's and the tests' way to open one), if any. */
export function tabOf(hash: string): Tab | null {
  const asked = hash.replace(/^#/, '');
  return (TABS as string[]).includes(asked) ? (asked as Tab) : null;
}

/** The agent a page's address names (`#agent/<project>/<agent>`: a notification touched, ESC-6), if any. */
export function talkOf(hash: string): string | null {
  const m = /^#agent\/[A-Za-z0-9_-]{1,80}\/([A-Za-z0-9_-]{1,80})$/.exec(hash);
  return m ? m[1] : null;
}

const ENTRY = /^teamadmission:[0-9a-f]{32}:[0-9a-f]{32}$/;

/** A line of « À toi » a notification may name: a request to enter a team (MT-6), by its ids alone. */
export const isEntryKey = (key: unknown): key is string => typeof key === 'string' && ENTRY.test(key);

/** The line of « À toi » a page's address names (`#inbox/<key>`: a notification touched, MT-6), if any. */
export function lineOf(hash: string): string | null {
  const key = /^#inbox\/(.+)$/.exec(hash)?.[1];
  return isEntryKey(key) ? key : null;
}

/** The line of the thread to unfold as soon as it is there (a notification touched before the box was read). */
export const wanted = $state<{ line: string | null }>({ line: null });

/** « À toi » on a line of the space, unfolded once the box has it. */
export function goLine(space: string, key: string): void {
  goTab('inbox');
  wanted.line = `${space}:view:${key}`;
}

export function goTab(tab: Tab): void {
  nav.sheet = null;
  nav.talk = null;
  nav.tab = tab;
}

export function openSheet(sheet: Sheet): void {
  nav.sheet = sheet;
}

export function closeSheet(): void {
  nav.sheet = null;
}

/** The space whose screen is open (ESC-80): its settings on this phone, its car mode. */
export const spaceScreen = $state<{ id: string | null }>({ id: null });

/** A space's screen, from the « Réglages » tab. */
export function openSpace(id: string): void {
  cancelCar();
  spaceScreen.id = id;
  nav.sheet = 'space';
}

/** Back from a space's screen to the « Réglages » tab. */
export function closeSpace(): void {
  cancelCar();
  nav.sheet = null;
  nav.tab = 'settings';
}

/** An agent's conversation opened (from a line, the « Agents » tab). */
export function openTalk(space: string, agent: string, name?: string): void {
  nav.sheet = null;
  nav.talk = name ? { space, agent, name } : { space, agent };
}

export function closeTalk(): void {
  nav.talk = null;
}

/** A line of the thread unfolded (none: all folded). */
export function unfold(key: string | null): void {
  nav.open = key;
}

/** One step back: whether the app stays (`false`: it is at its first screen, it leaves). */
export function back(): boolean {
  if (car.asking) {
    cancelCar();
    return true;
  }
  if (nav.sheet === 'space') {
    closeSpace();
    return true;
  }
  if (nav.sheet) {
    nav.sheet = null;
    return true;
  }
  if (nav.talk) {
    nav.talk = null;
    return true;
  }
  if (nav.open && nav.tab === 'inbox') {
    nav.open = null;
    return true;
  }
  if (nav.tab !== 'inbox') {
    nav.tab = 'inbox';
    return true;
  }
  return false;
}

const GUARD = { escouade: 'back' };

/**
 * A browser's back, through its history: an entry above the page's own; each back that lands there is a step, and the
 * entry is put back while the app stays. At its first screen, the back goes on out of the page.
 */
export function followHistory(win: Window = window): () => void {
  const guarded = () => win.history.state?.escouade === 'back';
  if (!guarded()) win.history.pushState(GUARD, '');
  const onPop = () => {
    if (guarded()) return;
    if (back()) win.history.pushState(GUARD, '');
    else win.history.back();
  };
  win.addEventListener('popstate', onPop);
  return () => win.removeEventListener('popstate', onPop);
}
