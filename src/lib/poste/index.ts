/**
 * The façade `poste` (BC-2, ESC-711, docs/REMOTE.md « Le client navigateur, BC-2 »): what the interface asks of the
 * machine it is shown on, apart from the core (`transport.ts` stays the one way to the core). The window of the desktop
 * does it by Tauri (`window.ts`: its dialogs, the system's browser for a link, its window and webview, the events of its
 * windows); the page `escouade-server --browser` serves does it by its own means, or refuses and says so
 * (`browser.ts`); the tests give one of their own (`testing.ts`).
 *
 * - **Chosen once**, by the mark the server puts in the page it serves (`<meta name="escouade-served">`), never by the
 *   absence of Tauri: a window whose IPC is not there yet never believes it is in a browser.
 * - **No module but `window.ts` imports `@tauri-apps/*`**, besides `transport.ts` for the core's IPC: the test
 *   `transport-only` holds it.
 * - **A refusal is said**, never a `null` that would look like a success: what is not done in a browser yet (BC-3,
 *   BC-4) throws a `PosteRefusal`, whose text says what. `hasWindow` tells the interface there is no window to drive
 *   (no buttons of a title bar, no zoom of a webview), so it does not offer them.
 */

import { browserPoste } from './browser';
import { windowPoste } from './window';

/** A file or a folder asked of the user on this machine, as the desktop's dialog takes it. */
export interface PickOptions {
  directory?: boolean;
  multiple?: false;
  title?: string;
  defaultPath?: string;
  filters?: { name: string; extensions: string[] }[];
}

/** A new file asked of the user on this machine (« Enregistrer sous »), as the desktop's dialog takes it. */
export interface SaveOptions {
  title?: string;
  defaultPath?: string;
  filters?: { name: string; extensions: string[] }[];
}

/** The window the interface is in: its title bar's buttons, its theme, its size, its webview's zoom. */
export interface PosteWindow {
  isMaximized(): Promise<boolean>;
  onResized(f: () => void): Promise<() => void>;
  minimize(): Promise<void>;
  toggleMaximize(): Promise<void>;
  close(): Promise<void>;
  hide(): Promise<void>;
  /** Its theme (none: the system's). */
  setTheme(theme: 'light' | 'dark' | null): Promise<void>;
  /** Its size inside, in logical pixels. */
  innerSize(): Promise<{ width: number; height: number }>;
  /** Its webview zoomed to `factor`. */
  setZoom(factor: number): Promise<void>;
}

/** What the interface asks of the machine it is shown on. */
export interface Poste {
  /** Which one: Escouade's window, the browser's page, a test's. */
  readonly kind: 'window' | 'browser' | 'test';
  /** It has a window of its own to drive (the desktop's): a browser keeps its own. */
  readonly hasWindow: boolean;
  /** A file or a folder of this machine picked by the user, its path; null when they picked none. */
  pick(options: PickOptions): Promise<string | null>;
  /** Where to write a new file of this machine, picked by the user in a dialog « Enregistrer sous » (its path); null when
   * they picked none. */
  pickSave(options: SaveOptions): Promise<string | null>;
  /** `url` opened outside the interface (the system's browser, a tab). */
  openUrl(url: string): Promise<void>;
  /** The window (refuses where there is none: `hasWindow`). */
  window(): PosteWindow;
  /** `f` called with each payload of the desktop's event `name` (between its windows); what stops it. */
  listen<T>(name: string, f: (payload: T) => void): Promise<() => void>;
}

/** What a poste does not do (yet), said: `what` names it (`dialog`, `opener`, `window`, `events`, `desk`). */
export class PosteRefusal extends Error {
  override readonly name = 'PosteRefusal';
  constructor(
    readonly what: 'dialog' | 'opener' | 'window' | 'events' | 'desk',
    message: string,
  ) {
    super(message);
  }
}

/** The name of the mark the server puts in the page it serves (`remoteapi::page::SERVED_MARK`). */
export const SERVED_META = 'escouade-served';

/** Whether this page is the one `escouade-server --browser` serves: its mark, put there by the server alone. */
export function servedPage(doc: Document | undefined = typeof document !== 'undefined' ? document : undefined): boolean {
  const mark = doc?.querySelector(`meta[name="${SERVED_META}"]`);
  return mark?.getAttribute('content') === 'escouade-server';
}

let current: Poste = servedPage() ? browserPoste : windowPoste;

/** The poste of this page. */
export function poste(): Poste {
  return current;
}

/** The poste the tests give (`testing.ts`), and the one it replaced, to put back. */
export function setPoste(next: Poste): Poste {
  const before = current;
  current = next;
  return before;
}
