// The poste of the page escouade-server serves (BC-2, ESC-711): a browser keeps its own window, and what the desktop
// does by Tauri that this page does not do yet (picking a file of this machine: BC-3) is refused and said, never a
// `null` that would look like a success.
//
// A link (BC-4, ESC-715, the rule of the links of the study's § 6): `http` or `https` alone, opened in a new tab with
// `noopener,noreferrer`, so that the page it opens neither reaches this one (`window.opener`) nor learns its address
// (`Referer`); any other scheme (`javascript:`, `file:`, `escouade:`, `data:`…) is refused and said.

import { t } from '../i18n';
import { PosteRefusal, type Poste } from './index';

const refuse = (what: 'dialog' | 'opener' | 'window' | 'events'): PosteRefusal => new PosteRefusal(what, t(`browser.refused.${what}`));

/** `url` as the browser may open it: an absolute `http` or `https` address, written whole; null for any other. */
export function openableLink(url: string | URL): string | null {
  let parsed: URL;
  try {
    parsed = new URL(String(url).trim());
  } catch {
    return null;
  }
  return parsed.protocol === 'http:' || parsed.protocol === 'https:' ? parsed.href : null;
}

/** `url` opened in a new tab, the page it opens cut from this one; refused (and said) when it is not `http(s)`. */
export function openLink(url: string | URL, open: typeof window.open = (...a) => window.open(...a)): Promise<void> {
  const href = openableLink(url);
  if (!href) return Promise.reject(new PosteRefusal('opener', t('browser.refused.opener', { url: String(url) })));
  // With `noopener` the browser answers null whether or not the tab opened: nothing to tell from it.
  open(href, '_blank', 'noopener,noreferrer');
  return Promise.resolve();
}

export const browserPoste: Poste = {
  kind: 'browser',
  hasWindow: false,
  pick: () => Promise.reject(refuse('dialog')),
  openUrl: (url) => openLink(url),
  window: () => {
    throw refuse('window');
  },
  listen: () => Promise.reject(refuse('events')),
};

/** A command of the desktop (`desk`: its servers, its voice, its windows…), refused here: a browser has no desktop. */
export function refuseDesk<T>(cmd: string): Promise<T> {
  return Promise.reject(new PosteRefusal('desk', t('browser.refused.desk', { command: cmd })));
}
