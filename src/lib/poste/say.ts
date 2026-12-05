// What the interface asks of its poste from a gesture (BC-2, ESC-711): a refusal of the poste (in the browser, what is
// not done there yet) is said in a toast, never thrown away nor taken for a success.

import { app } from '../state.svelte';
import { poste, PosteRefusal, type PickOptions, type SaveOptions } from './index';

/** A refusal of the poste said; any other error thrown on. */
function said(e: unknown): void {
  if (e instanceof PosteRefusal) app.toast(e.message, 'error');
  else throw e;
}

/** A file or a folder of this machine picked by the user (`pick`); null when none was, or the poste refused it (said). */
export async function pickHere(options: PickOptions): Promise<string | null> {
  try {
    return await poste().pick(options);
  } catch (e) {
    said(e);
    return null;
  }
}

/** `url` opened outside the interface; a refusal of the poste said. */
export async function openOutside(url: string): Promise<void> {
  try {
    await poste().openUrl(url);
  } catch (e) {
    said(e);
  }
}

/** Where to write a new file of this machine (`pickSave`); null when none was picked, or the poste refused it (said). */
export async function pickSaveHere(options: SaveOptions): Promise<string | null> {
  try {
    return await poste().pickSave(options);
  } catch (e) {
    said(e);
    return null;
  }
}
