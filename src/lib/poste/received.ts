// The files an agent sends, received in the browser (BC-3, ESC-714, docs/REMOTE.md « Le client navigateur, BC-3 »):
// downloaded, never navigated to. The rule of « Ce qui change de machine »: nothing the server sends opens or runs on
// this machine without a gesture, and a gesture on a file of an agent is a download, nothing more.
//
// - **Its bytes in a `Blob` of type `application/octet-stream`**, whatever the file says it is: the browser has no type
//   to render, it can only save it. A link `<a download>` made for it alone, never put in the document (the guard of
//   the links would stop it, and no page's script sees it), its name made safe, clicked, its address revoked at once.
// - **Never a navigation** to a `blob:` or a `data:` of an agent (`location`, `window.open`, an `<iframe>`, an
//   `<object>`): an HTML page or an SVG opened in the page's origin would run its script there, with the page's device.
// - **What it is, read in its bytes** as `received_save` does on a desktop (`servers::received::kind_of`): a program
//   (PE, ELF, Mach-O), a script (`#!`), a page (HTML, SVG) is one whatever its name; a name of one is one whatever its
//   bytes (`sentfiles::RUNNABLE`). Such a file is only downloaded, with a warning, never offered to open.

import { opensOutside } from '../runnable';

/** What a file received is, as far as this machine goes. */
export type ReceivedKind = 'program' | 'script' | 'page' | 'image' | 'pdf' | 'file';

/** A file of an agent downloaded by the browser. */
export interface Downloaded {
  /** The name it was saved under (made safe). */
  name: string;
  kind: ReceivedKind;
  /** A program, a script or a page, by its bytes or its name: never opened, only downloaded, with a warning. */
  runnable: boolean;
}

const MACHO = [
  [0xfe, 0xed, 0xfa, 0xce],
  [0xfe, 0xed, 0xfa, 0xcf],
  [0xce, 0xfa, 0xed, 0xfe],
  [0xcf, 0xfa, 0xed, 0xfe],
  [0xca, 0xfe, 0xba, 0xbe],
];

const starts = (b: Uint8Array, head: number[] | string): boolean => {
  const h = typeof head === 'string' ? [...head].map((c) => c.charCodeAt(0)) : head;
  return b.length >= h.length && h.every((x, i) => b[i] === x);
};

/** The start of `b` as text, its BOM left, for a look at what it opens with. */
function headText(b: Uint8Array): string {
  const head = b.subarray(0, 4096);
  const from = starts(head, [0xef, 0xbb, 0xbf]) ? 3 : 0;
  return new TextDecoder('utf-8', { fatal: false }).decode(head.subarray(from)).trimStart().toLowerCase();
}

/** What the bytes `b` are (`servers::received::kind_of`, and a page of the web besides). */
export function kindOfBytes(bytes: ArrayBuffer | Uint8Array): ReceivedKind {
  const b = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  if (starts(b, 'MZ') || starts(b, [0x7f, 0x45, 0x4c, 0x46]) || MACHO.some((m) => starts(b, m))) return 'program';
  const text = headText(b);
  if (text.startsWith('#!')) return 'script';
  if (starts(b, '%PDF-')) return 'pdf';
  if (
    starts(b, [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]) ||
    starts(b, [0xff, 0xd8, 0xff]) ||
    starts(b, 'GIF87a') ||
    starts(b, 'GIF89a') ||
    (b.length >= 12 && starts(b, 'RIFF') && String.fromCharCode(...b.subarray(8, 12)) === 'WEBP')
  )
    return 'image';
  // An SVG, a page of the web: what a browser runs the scripts of.
  if (text.startsWith('<') && /<(svg|html|script|!doctype html|body|iframe)\b/.test(text)) return 'page';
  return 'file';
}

/**
 * Whether `name` is one of a file a system runs, installs, mounts or follows, or a page (`runnable.ts`, kept equal to
 * the core's `sentfiles::RUNNABLE`): whatever its case, its final dots and spaces, its stream (`a.txt:b.exe`).
 */
export const runnableName = (name: string): boolean => opensOutside(name);

const DEVICES = /^(con|prn|aux|nul|conin\$|conout\$|com[0-9¹²³]|lpt[0-9¹²³])$/i;

/**
 * `name` made safe to save (`attachfiles::safe_name`): its last part only, the characters Windows reserves, the controls
 * and the marks that turn text around replaced, no final dot or space, never a device's name, 150 characters at most
 * (its extension kept), « fichier » when nothing is left.
 */
export function safeName(name: string): string {
  const last = name.split(/[\\/]/).pop() ?? '';
  // eslint-disable-next-line no-control-regex
  let safe = last.replace(/[<>:"/\\|?*\u0000-\u001f\u007f-\u009f\u2028\u2029\u202a-\u202e\u2066-\u2069]/g, '_');
  safe = safe.trimStart().replace(/[. ]+$/, '');
  if (!safe) return 'fichier';
  if (DEVICES.test(safe.split('.')[0].trimEnd())) safe = `_${safe}`;
  if (safe.length > 150) {
    const at = safe.lastIndexOf('.');
    const ext = at > 0 && safe.length - at <= 21 ? safe.slice(at) : '';
    safe = safe.slice(0, 150 - ext.length).replace(/[. ]+$/, '') + ext;
  }
  return safe || 'fichier';
}

/** What a download stands on: the page's, or a test's. */
export interface DownloadDeps {
  doc: Pick<Document, 'createElement'>;
  urls: Pick<typeof URL, 'createObjectURL' | 'revokeObjectURL'>;
}

const pageDeps = (): DownloadDeps => ({ doc: document, urls: URL });

/**
 * The bytes of the file `name` an agent sent, saved by the browser as a download: a `Blob` of type
 * `application/octet-stream`, a link `<a download>` of its own, out of the document, clicked, its address revoked at
 * once. Never a navigation, never an « open ». What it is, read in its bytes and its name.
 */
export function downloadReceived(name: string, bytes: ArrayBuffer | Uint8Array, deps: DownloadDeps = pageDeps()): Downloaded {
  const b = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  const kind = kindOfBytes(b);
  const saved = safeName(name);
  const blob = new Blob([b as Uint8Array<ArrayBuffer>], { type: 'application/octet-stream' });
  const href = deps.urls.createObjectURL(blob);
  try {
    const a = deps.doc.createElement('a') as HTMLAnchorElement;
    a.href = href;
    a.download = saved;
    a.rel = 'noopener noreferrer';
    a.click();
  } finally {
    deps.urls.revokeObjectURL(href);
  }
  const runnable = kind === 'program' || kind === 'script' || kind === 'page' || runnableName(name);
  return { name: saved, kind, runnable };
}
