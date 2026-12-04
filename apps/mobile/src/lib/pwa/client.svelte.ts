/**
 * The PWA as a client of the server that serves it (ESC-5, docs/REMOTE.md « L'app du téléphone en PWA »): one space,
 * this origin's, reached by `RemoteTransport` on `ws(s)://<origin>/remote`; its device is the browser's key of BC-2
 * (WebCrypto, not extractable, kept in IndexedDB under `phone`, apart from the browser's page's), which signs the
 * challenge of each connection. No token anywhere in the page.
 *
 * - **At the start**: the shell's service worker registered (`shell.ts`), the lock's availability read; then the key of
 *   this origin, or the pairing.
 * - **The pairing**: a new key, then `{"t":"pair"}` with the code of `escouade-server pair`, the phone's name, the
 *   public key, the browser, and `scope: "phone"`: the device is a phone's, as narrow as the app of the stores. The key is
 *   kept once paired, never before.
 * - **Refused** (`token`: revoked, or unknown): the key erased, the pairing again, saying it was revoked. Another
 *   version: the page reloaded once for that version of the server, never in a loop.
 * - **« Oublier ce serveur »**: the device revoked by a proof made to forget, then its key erased.
 */

import type { Refusal } from '$shared/lib/connection.svelte';
import { t } from '$shared/lib/i18n';
import {
  browserName,
  identitySupported,
  keyStore,
  newKeys,
  proofMessage,
  signProof,
  type Identity,
  type KeyStore,
} from '$shared/lib/poste/identity';
import { pageSocketUrl, type Socket } from '$shared/lib/transport';
import type { PairedSpace } from '../paired';
import { startSpaces, stopSpaces } from '../phone-spaces.svelte';
import { dropLocalPush } from './push.svelte';
import { registerShell } from './shell';
import { lockAvailable } from './webauthn';

/** The one space of the PWA: its server. */
export const SERVER_SPACE = 'server';

export interface PwaClient {
  /** `loading` until the key is read; `pairing`; `app`: the shell; `version`: reloaded once already for this version. */
  screen: 'loading' | 'pairing' | 'app' | 'version';
  revoked: boolean;
  notice: string;
  error: string;
  busy: boolean;
  /** The phone has no authenticator here: the gestures that make an agent act are refused (said in the shell). */
  noLock: boolean;
  versions: { server: string; client: string } | null;
}

export const pwaClient = $state<PwaClient>({
  screen: 'loading',
  revoked: false,
  notice: '',
  error: '',
  busy: false,
  noLock: false,
  versions: null,
});

export interface PwaDeps {
  store: KeyStore;
  open: (url: string) => Socket;
  origin: string;
  /** The page's WebSocket (`ws(s)://<host>/remote`). */
  url: string;
  /** The server's name, as the shell says it. */
  host: string;
  version: string;
  reload: () => void;
  session: Pick<Storage, 'getItem' | 'setItem'> | null;
  supported: boolean;
  shell: () => Promise<boolean>;
  lock: () => Promise<boolean>;
  connect: (spaces: PairedSpace[]) => void;
  disconnect: () => void;
}

declare const __ESCOUADE_VERSION__: string;

function pageDeps(): PwaDeps {
  let session: PwaDeps['session'] = null;
  try {
    session = sessionStorage;
  } catch {
    // No storage: a reload for a version may come again.
  }
  return {
    store: keyStore('phone'),
    open: (url) => new WebSocket(url) as unknown as Socket,
    origin: location.origin,
    url: pageSocketUrl(),
    host: location.hostname,
    version: typeof __ESCOUADE_VERSION__ === 'string' ? __ESCOUADE_VERSION__ : '0.0.0',
    reload: () => location.reload(),
    session,
    supported: identitySupported(),
    shell: () => registerShell(),
    lock: lockAvailable,
    connect: (spaces) => startSpaces(spaces, { onRefused, offlineReadOnly: true }),
    disconnect: stopSpaces,
  };
}

let deps: PwaDeps | null = null;
const D = (): PwaDeps => (deps ??= pageDeps());

/** The tests' own. */
export function setPwaDeps(next: PwaDeps | null): void {
  deps = next;
}

/** The server as a space of the phone, proved by the key of `id`. */
export function serverSpace(id: Identity, d: PwaDeps = D()): PairedSpace {
  return {
    id: SERVER_SPACE,
    name: d.host,
    here: false,
    url: d.url,
    token: '',
    device: {
      id: id.device,
      prove: (purpose, challenge) => signProof(id.keys, proofMessage(purpose, challenge, d.origin, id.device, d.version)),
    },
  };
}

function connect(id: Identity): void {
  pwaClient.screen = 'app';
  D().connect([serverSpace(id)]);
}

/** At the start: the shell kept offline, the lock read, then the key of this origin, or the pairing. */
export async function startPwa(): Promise<void> {
  const d = D();
  // Neither waits for the other: offline, the key is read all the same and the shell shows the last state.
  void d.shell();
  void d.lock().then((ok) => (pwaClient.noLock = !ok));
  if (!d.supported) {
    pwaClient.error = t('mobile.pwa.noCrypto');
    pwaClient.screen = 'pairing';
    return;
  }
  let id: Identity | null = null;
  try {
    id = await d.store.get();
  } catch (e) {
    console.error('phone device', e);
  }
  if (id && id.origin === d.origin) connect(id);
  else pwaClient.screen = 'pairing';
}

const RELOADED = 'escouade-pwa-reloaded-for-server';

/** The tries stopped on a refusal: revoked, the pairing again; another version, reloaded once. */
export function onRefused(_space: string, refusal: Refusal): void {
  const d = D();
  if (refusal.code === 'token') {
    d.disconnect();
    void d.store.clear().catch(() => {});
    // Revoked: the server forgot its subscription with it (ESC-6); the browser's goes too.
    void dropLocalPush().catch(() => {});
    Object.assign(pwaClient, { revoked: true, notice: '', screen: 'pairing' });
    return;
  }
  if (refusal.code === 'version') {
    const server = refusal.serverVersion ?? '';
    let before: string | null = null;
    try {
      before = d.session?.getItem(RELOADED) ?? null;
    } catch {
      // Unreadable: reloaded once more at worst.
    }
    if (before !== server) {
      try {
        d.session?.setItem(RELOADED, server);
      } catch {
        // Reloaded all the same.
      }
      d.reload();
      return;
    }
    pwaClient.versions = { server, client: refusal.clientVersion ?? d.version };
    pwaClient.screen = 'version';
  }
}

/** The first answer of the server to `message` on a socket of its own (a challenge answered by `prove`); then closed. */
function exchange(message: Record<string, unknown>, prove?: (challenge: string) => Promise<string>): Promise<Record<string, any>> {
  const d = D();
  return new Promise((resolve, reject) => {
    const socket = d.open(d.url);
    let done = false;
    const end = (f: () => void) => {
      if (done) return;
      done = true;
      clearTimeout(timer);
      f();
      socket.close(1000, 'done');
    };
    const timer = setTimeout(() => end(() => reject(new Error('timeout'))), 15_000);
    socket.binaryType = 'arraybuffer';
    socket.onopen = () => socket.send(JSON.stringify(message));
    socket.onmessage = (e) => {
      let m: Record<string, any>;
      try {
        m = JSON.parse(String(e.data));
      } catch {
        return;
      }
      if (m.t === 'challenge' && prove && typeof m.challenge === 'string') {
        const challenge = m.challenge;
        prove(challenge).then(
          (signature) => socket.send(JSON.stringify({ t: 'proof', challenge, signature })),
          (err) => end(() => reject(err)),
        );
        return;
      }
      end(() => resolve(m));
    };
    socket.onerror = () => {};
    socket.onclose = () => end(() => reject(new Error('closed')));
  });
}

/** Why a pairing was refused, in the words of the browser's page (the same refusals). */
function refusalText(m: Record<string, any>): string {
  const reason = String(m.reason ?? '');
  if (reason === 'none' || reason === 'expired' || reason === 'wrong' || reason === 'wait' || reason === 'key')
    return t(`browser.pair.reason.${reason}`);
  if (reason === 'tries') return t('browser.pair.reason.wait');
  return t('browser.pair.reason.other', { error: String(m.error ?? m.code ?? '') });
}

/** This phone paired by `code`, named `name`, a phone's scope: true once it is (the shell opens). */
export async function pairPwa(code: string, name: string): Promise<boolean> {
  const d = D();
  pwaClient.busy = true;
  pwaClient.error = '';
  try {
    const { keys, publicKey } = await newKeys();
    let answer: Record<string, any>;
    try {
      answer = await exchange({
        t: 'pair',
        code: code.trim().toUpperCase(),
        name: name.trim(),
        publicKey,
        browser: browserName(),
        scope: 'phone',
      });
    } catch {
      pwaClient.error = t('browser.pair.unreachable');
      return false;
    }
    if (answer.t !== 'paired' || typeof answer.device?.id !== 'string') {
      pwaClient.error = answer.t === 'refused' ? refusalText(answer) : t('browser.pair.reason.other', { error: String(answer.t) });
      return false;
    }
    const id: Identity = { device: answer.device.id, name: String(answer.device.name ?? name), keys, origin: d.origin, at: Date.now() };
    await d.store.put(id);
    Object.assign(pwaClient, { revoked: false, notice: '' });
    connect(id);
    return true;
  } catch (e) {
    pwaClient.error = e instanceof Error && e.message ? e.message : t('mobile.pwa.noCrypto');
    return false;
  } finally {
    pwaClient.busy = false;
  }
}

/** « Oublier ce serveur »: the device revoked by its proof, then its key erased; false when the server could not. */
export async function forgetPwa(): Promise<boolean> {
  const d = D();
  let id: Identity | null = null;
  try {
    id = await d.store.get();
  } catch {
    // Nothing to revoke from here.
  }
  d.disconnect();
  let revoked = false;
  if (id) {
    const { keys, device } = id;
    try {
      const answer = await exchange({ t: 'prove', version: d.version, device, forget: true }, (challenge) =>
        signProof(keys, proofMessage('forget', challenge, d.origin, device, d.version)),
      );
      revoked = answer.t === 'unpaired';
    } catch {
      revoked = false;
    }
  }
  await d.store.clear().catch(() => {});
  // Its notifications (ESC-6): forgotten by the server with the device, the browser's subscription dropped here.
  await dropLocalPush().catch(() => {});
  Object.assign(pwaClient, {
    revoked: false,
    notice: revoked ? t('mobile.pwa.forgotten') : t('browser.forget.notRevoked'),
    screen: 'pairing',
  });
  return revoked;
}
