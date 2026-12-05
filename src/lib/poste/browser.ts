// The poste of the page escouade-server serves (BC-2, ESC-711; BC-3, ESC-714): a browser keeps its own window, and
// does what changes machines by its own means (docs/REMOTE.md « Le client navigateur, BC-3 »):
//
// - **A link** (`openUrl`): `http`, `https`, `mailto` and `tel` alone, in a new tab by
//   `window.open(url, '_blank', 'noopener,noreferrer')`: the page it opens neither reaches this one nor learns its
//   address (the page also answers with `Referrer-Policy: no-referrer`, BC-1). An address of the server's loopback is
//   not rewritten: there is no relay here (the ports of the server go by a tunnel the user opens, `ssh -L`).
// - **A file of this machine** (`chooseFiles`): the browser's own picker (`<input type=file>`), the bytes read here and
//   sent; never a path, which would be this machine's and mean nothing to the server.
// - **The clipboard** (`clipboardImage`): `navigator.clipboard.read()` at the user's gesture (127.0.0.1 and HTTPS are
//   secure contexts); the paste's own files (`paste`) are taken first by the callers.
//
// The store's links (BC-4, ESC-715) keep their own stricter rule: `openLink`, `http` and `https` alone.
//
// What it does not do is refused and said, never a `null` that would look like a success: a path of this machine
// (`pick`: the folders are the server's, `ServerFolders`), the desktop's window and events, its commands (`desk`).

import { t } from '../i18n';
import { PosteRefusal, type Poste } from './index';

const refuse = (what: 'dialog' | 'opener' | 'window' | 'events'): PosteRefusal => new PosteRefusal(what, t(`browser.refused.${what}`));

/** The kinds of address a link of the page may open: a page of the web, a mail, a phone number. */
const OPENS = new Set(['http:', 'https:', 'mailto:', 'tel:']);

/** Whether the page opens `url` in a tab (`http`, `https`, `mailto`, `tel`). */
export function browserOpens(url: string): boolean {
  try {
    return OPENS.has(new URL(url.trim()).protocol);
  } catch {
    return false;
  }
}

/** What opens a tab: the page's `window.open`, or a test's. */
export type Opener = (url: string, target: string, features: string) => unknown;
let opener: Opener = (url, target, features) => window.open(url, target, features);

/** The tests' own `window.open`. */
export function setOpener(next: Opener): Opener {
  const before = opener;
  opener = next;
  return before;
}

/**
 * `url` in a new tab, cut from this page (`noopener,noreferrer`), written whole as the browser reads it; any other kind of
 * address refused, and said.
 */
export async function openInTab(url: string): Promise<void> {
  const href = url.trim();
  if (!browserOpens(href)) throw new PosteRefusal('opener', t('browser.refused.openerTab', { url: href }));
  opener(new URL(href).href, '_blank', 'noopener,noreferrer');
}

/** The files the user picks in the browser's picker; none when they picked none. */
export function chooseFiles(options: { accept?: string; multiple?: boolean } = {}, doc: Document = document): Promise<File[]> {
  return new Promise((resolve) => {
    const input = doc.createElement('input');
    input.type = 'file';
    if (options.accept) input.accept = options.accept;
    input.multiple = !!options.multiple;
    input.addEventListener('change', () => resolve([...(input.files ?? [])]), { once: true });
    input.addEventListener('cancel', () => resolve([]), { once: true });
    input.click();
  });
}

const IMAGE_TYPES: Record<string, string> = {
  'image/png': 'png',
  'image/jpeg': 'jpg',
  'image/gif': 'gif',
  'image/webp': 'webp',
};

/** The browser's clipboard (`navigator.clipboard`), or a test's. */
type Clipboard = Pick<globalThis.Clipboard, 'read'>;

/**
 * The image of this machine's clipboard, read by the browser at the user's gesture (`navigator.clipboard.read()`); null
 * when it has none, the browser refuses (no permission, no secure context) or has no such reading.
 */
export async function clipboardImage(
  clipboard: Clipboard | undefined = typeof navigator !== 'undefined' ? navigator.clipboard : undefined,
): Promise<File | null> {
  if (!clipboard?.read) return null;
  try {
    for (const item of await clipboard.read()) {
      const type = item.types.find((x) => x in IMAGE_TYPES);
      if (!type) continue;
      const blob = await item.getType(type);
      return new File([blob], `image.${IMAGE_TYPES[type]}`, { type });
    }
  } catch {
    // Refused (the permission, the focus): the paste's own files, if any, were taken already.
  }
  return null;
}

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
  pickSave: () => Promise.reject(refuse('dialog')),
  openUrl: openInTab,
  window: () => {
    throw refuse('window');
  },
  listen: () => Promise.reject(refuse('events')),
};

/** A command of the desktop (`desk`: its servers, its voice, its windows…), refused here: a browser has no desktop. */
export function refuseDesk<T>(cmd: string): Promise<T> {
  return Promise.reject(new PosteRefusal('desk', t('browser.refused.desk', { command: cmd })));
}
