/**
 * What changes machines when the window is on a server (ESC-538, `docs/REMOTE.md` « Ce qui change de machine »,
 * `docs/SERVER-UX.md` § 4, S12, S13). On this computer, nothing here changes anything.
 *
 * - **The files of the agents** (S12): downloaded when the user opens one, never ahead, into
 *   `Téléchargements/Escouade/<espace>` by this computer's core (`received_save`), which reads their kind from their
 *   bytes and opens only an image or a PDF (ESC-629); plain text, Markdown, CSV and JSON open in Escouade's editor,
 *   anything else is only downloaded, and shown in its folder, with why.
 * - **The ports of the server** (a test server of an agent, the return of a sign-in on `localhost`, S13): relayed to
 *   this computer's 127.0.0.1 through the SSH tunnel's host (`server_relay`); the address the window opens is the one
 *   of this computer.
 * - **What the server's host publishes** (`host` messages of the remote API): a chime, the taskbar's flash, a
 *   notification named by its space (« Travail · … »), the count of what waits, shown by this computer's core
 *   (`server_alert`); a click on the notification asks the server what it does (`host_notification_click`). Nothing a
 *   server sends is run or opened here without the user's gesture: what it asks to open is not opened.
 * - **The voice**: this computer's microphone, transcription and keys; its settings are this computer's
 *   (`local_voice_get`, `local_voice_set`), only the text goes to the server.
 */

import { coreMachine, inBrowserPage, onServer } from './connection.svelte';
import { t } from './i18n';
import { downloadReceived } from './poste/received';
import { Channel, invoke, local } from './transport';
import type { Settings, VoiceSettings } from './types';

/** The name of the space the window is on (« Travail »); in the browser's page, the server's machine (BC-3). */
export const spaceName = (): string => coreMachine()?.name ?? '';

// ---------- the files received (S12) ----------

/** A file received on this computer (`servers::received::Received`). */
export interface Received {
  path: string;
  folder: string;
  name: string;
  kind: 'program' | 'script' | 'page' | 'image' | 'pdf' | 'file';
  runnable: boolean;
  /**
   * How Escouade opens it (ESC-629): `system` (an image, a PDF: with what reads that type), `editor` (plain text,
   * Markdown, CSV, JSON: in Escouade's editor), `folder` (anything else: only shown in its folder).
   */
  opens: Opening;
  opened: boolean;
}

/** How a file received from a server opens on this computer (`servers::received::Opening`). */
export type Opening = 'system' | 'editor' | 'folder';

const SYSTEM = new Set(['png', 'jpg', 'jpeg', 'jfif', 'gif', 'webp', 'pdf']);
const EDITOR = new Set(['txt', 'md', 'markdown', 'csv', 'json']);

/**
 * How a file of the server named `name` would open, before it is downloaded (the list Escouade opens, ESC-629): the core
 * decides again on its bytes once it is here.
 */
export function openingOf(name: string): Opening {
  const ext = /\.([^./\\]+)$/.exec(name.trim().replace(/[. ]+$/, ''))?.[1]?.toLowerCase() ?? '';
  return SYSTEM.has(ext) ? 'system' : EDITOR.has(ext) ? 'editor' : 'folder';
}

/** The copies made here, by what they are a copy of (`<agent>|<item>|<index>`, `local|<agent>|<src>`). */
export const received = $state<Record<string, Received>>({});

/** What is downloading now, by the same keys. */
export const downloading = $state<Record<string, boolean>>({});

/**
 * The file `name` of the server (its bytes, read by `bytes`) kept on this computer, then opened (`open`: never a
 * program nor a script, shown in its folder instead), shown in its folder (`reveal`), or only kept (`keep`).
 *
 * In the browser's page (BC-3, ESC-714): downloaded by the browser, whatever `mode` (`poste/received.ts`: a `Blob` of
 * type `application/octet-stream`, never a navigation, never opened); its kind read in its bytes.
 */
export async function receive(
  key: string,
  name: string,
  bytes: () => Promise<ArrayBuffer>,
  mode: 'open' | 'reveal' | 'keep',
): Promise<Received> {
  downloading[key] = true;
  try {
    const body = new Uint8Array(await bytes());
    if (inBrowserPage()) {
      const d = downloadReceived(name, body);
      const got: Received = { path: '', folder: '', name: d.name, kind: d.kind, runnable: d.runnable, opens: 'folder', opened: false };
      received[key] = got;
      return got;
    }
    const headers: Record<string, string> = {
      'x-space': encodeURIComponent(spaceName()),
      'x-name': encodeURIComponent(name),
    };
    if (mode === 'open') headers['x-open'] = '1';
    if (mode === 'reveal') headers['x-reveal'] = '1';
    const got = await local<Received>('received_save', body, { headers });
    received[key] = got;
    return got;
  } finally {
    delete downloading[key];
  }
}

/** A copy made before, opened again (only an image or a PDF) or shown in its folder. */
export function showReceived(r: Received, reveal: boolean): Promise<void> {
  return local<void>('received_show', { path: r.path, reveal: reveal || r.opens !== 'system' });
}

/** What the window says of a copy made: where it went, and why it was only shown in its folder. */
export function receivedText(r: Received): string {
  const words = { name: r.name, folder: r.folder };
  // In the browser's page (BC-3): a download of the browser, never opened from here.
  if (inBrowserPage()) return t(r.runnable ? 'browser.files.runnableSaved' : 'browser.files.saved', words);
  if (r.runnable) return t('moves.files.scriptSaved', words);
  if (r.opens === 'editor') return t('moves.files.editorSaved', words);
  if (r.opens === 'folder') return t('moves.files.typeSaved', words);
  return t('moves.files.saved', words);
}

// ---------- the ports relayed ----------

/** A port of the server relayed to this computer (`servers::Relayed`). */
export interface Relayed {
  local: number;
  remote: number;
}

type Outcome<T> = { outcome: 'ok'; value: T } | { outcome: 'problem'; problem: { kind: string; message?: string; output?: string } };

const LOOPBACK = new Set(['localhost', '127.0.0.1', '[::1]', '::1', '0.0.0.0']);

/** The address names the machine itself (its loopback): on a server, the server's. */
export function isLoopback(address: string): boolean {
  try {
    const u = new URL(address);
    return ['http:', 'https:', 'ws:', 'wss:'].includes(u.protocol) && LOOPBACK.has(u.hostname.toLowerCase());
  } catch {
    return false;
  }
}

/** The ports of this computer that relay one of the server's: an address of theirs is this computer's already. */
const relayedHere = new Set<number>();

/** The port `port` of the server relayed here (`same`: only on that port); why not, in the window's words. */
export async function relay(port: number, same = false): Promise<Relayed> {
  const r = await local<Outcome<Relayed>>('server_relay', { port, same });
  if (r.outcome === 'ok') {
    if (r.value.local !== r.value.remote) relayedHere.add(r.value.local);
    return r.value;
  }
  throw r.problem.message ?? r.problem.output ?? r.problem.kind;
}

/**
 * `address` as this computer reaches it: on a server, an address of its loopback (a test server of an agent) relayed
 * to a port of this computer's, the same one when it is free; anything else as it is.
 */
export async function onThisComputer(address: string): Promise<string> {
  if (!onServer() || !isLoopback(address)) return address;
  const u = new URL(address);
  const port = Number(u.port) || (u.protocol === 'https:' || u.protocol === 'wss:' ? 443 : 80);
  if (relayedHere.has(port)) return address;
  const r = await relay(port);
  if (u.hostname === '0.0.0.0') u.hostname = '127.0.0.1';
  u.port = String(r.local);
  return u.toString();
}

/**
 * In the browser's page (BC-3, ESC-714), a port of the server is not relayed: the user opens a tunnel from the machine
 * the browser is on, by this line, the same port on both sides (a sign-in's return waits on it). The server's account
 * and machine, as its `welcome` said them; `<serveur>` when it said none.
 */
export function tunnelLine(port: number): string {
  const m = coreMachine();
  const at = m && m.host.includes('@') ? m.host : '<serveur>';
  return `ssh -N -L ${port}:127.0.0.1:${port} ${at}`;
}

/** The port of an address of the server's loopback, or null for any other address. */
export function loopbackPortOf(address: string): number | null {
  return isLoopback(address) ? loopbackPort(address) : null;
}

// ---------- the sign-in of an account (S13) ----------

/** What a sign-in's terminal gave to open: the page, the port of `localhost` its return waits on, a code of a device. */
export interface LoginLink {
  url: string;
  /** The port of `localhost` the harness waits on for the page's return (relayed on the same port), if any. */
  port: number | null;
  /** A code of a device (GitHub's, Microsoft's): typed on the page, nothing comes back to a port. */
  device: boolean;
}

// eslint-disable-next-line no-control-regex
const ANSI = /\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(\x07|\x1b\\)/g;
const URLS = /https?:\/\/[^\s"'<>`\x1b]+/g;

/** The port of `localhost` in `address`, if it names one. */
function loopbackPort(address: string): number | null {
  try {
    const u = new URL(address);
    if (!LOOPBACK.has(u.hostname.toLowerCase())) return null;
    return Number(u.port) || (u.protocol === 'https:' ? 443 : 80);
  } catch {
    return null;
  }
}

/**
 * The page a sign-in's terminal gives to open (its output, `text`), and how its end comes back: to a port of
 * `localhost` (a parameter `redirect_uri` that names one, or the harness's « local login server » said before), a code of
 * a device, or a code to paste (none of these). Null until the terminal has given an address of the web.
 */
export function loginLink(text: string): LoginLink | null {
  const plain = text.replace(ANSI, '');
  const found = [...plain.matchAll(URLS)].map((m) => m[0].replace(/[.,;:)\]]+$/, ''));
  let listening: number | null = null;
  for (const url of found) {
    const port = loopbackPort(url);
    if (port !== null) {
      listening = port;
      continue;
    }
    let u: URL;
    try {
      u = new URL(url);
    } catch {
      continue;
    }
    let back: number | null = null;
    for (const key of ['redirect_uri', 'redirect_url', 'redirect', 'callback', 'callback_url']) {
      const v = u.searchParams.get(key);
      if (v) back = loopbackPort(v) ?? back;
    }
    const device = /\/(login\/)?device(login)?\b/i.test(u.pathname);
    return { url, port: back ?? (device ? null : listening), device };
  }
  return null;
}

// ---------- what the server's host publishes ----------

/** A `HostEvent` of the server (`host::HostEvent`). */
export type HostEvent =
  | { type: 'chime' }
  | { type: 'flash' }
  | { type: 'notify'; id: number; title: string; body: string }
  | { type: 'waiting'; count: number }
  | { type: 'open'; kind: string; target: string };

/** What the server's host published, shown on this computer, named by its space. */
export function showHostEvent(e: HostEvent): void {
  const clicked = new Channel<boolean>();
  switch (e.type) {
    case 'chime':
    case 'flash':
      void local('server_alert', { kind: e.type, clicked }).catch(() => {});
      return;
    case 'waiting':
      void local('server_alert', { kind: 'waiting', count: e.count, clicked }).catch(() => {});
      return;
    case 'notify':
      clicked.onmessage = () => void invoke('host_notification_click', { id: e.id }).catch(() => {});
      void local('server_alert', {
        kind: 'notify',
        title: t('moves.notify.title', { name: spaceName(), title: e.title }),
        body: e.body,
        clicked,
      }).catch(() => {});
      return;
    default:
      // What the server would open (a link, a file of its own) is never opened here without the user's gesture.
      return;
  }
}

// ---------- the voice, this computer's ----------

/** The voice's settings of this computer, read when the window is on a server. */
export const posteVoice = $state<{ value: VoiceSettings | null }>({ value: null });

/** Read once the window knows it is on a server. */
export async function loadPosteVoice(): Promise<void> {
  if (!onServer()) return;
  posteVoice.value = await local<VoiceSettings>('local_voice_get').catch(() => null);
}

/** `settings` with the voice of this computer in place of the server's, when the window is on one. */
export function withPosteVoice<S extends Pick<Settings, 'voice'>>(settings: S): S {
  return onServer() && posteVoice.value ? { ...settings, voice: posteVoice.value } : settings;
}

/** The voice's settings saved on this computer. */
export async function savePosteVoice(voice: VoiceSettings): Promise<void> {
  await local('local_voice_set', { voice });
  posteVoice.value = voice;
}

// ---------- a logo sent ----------

/** The bytes of a `data:` URL (the preview of a logo read on this computer). */
export function bytesOfDataUrl(url: string): Uint8Array {
  const b64 = url.slice(url.indexOf(',') + 1);
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

/** The last part of a path of this computer. */
export const baseName = (path: string): string => path.split(/[\\/]/).pop() ?? path;
