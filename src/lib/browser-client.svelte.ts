/**
 * The page `escouade-server --browser` serves, as a client (BC-2, ESC-711, docs/REMOTE.md « Le client navigateur,
 * BC-2 »): it pairs, connects, resumes, and comes back to the pairing when its device is revoked.
 *
 * - **At the start** (`main.ts`, the page served alone): the device of this origin read from IndexedDB; none, the
 *   pairing screen (`BrowserPairing.svelte`); one, the `RemoteTransport` of the page's WebSocket, which proves it.
 * - **The pairing**: a new key (not extractable), then `{"t":"pair"}` with the code, the name, the public key and the
 *   browser; the refusals of the code said (`none`, `expired`, `wrong`, `wait`). The key is kept once paired, never
 *   before: a refused pairing leaves nothing behind.
 * - **The refusals that stop the tries**: `token` (the device revoked, or unknown) erases the key and brings the
 *   pairing back with the trace of the revocation; `version` (the server was updated under the page) reloads the page
 *   once for that version of the server, never in a loop (what is kept for it in `sessionStorage` is the server's
 *   version, nothing of the device).
 * - **« Oublier ce serveur »**: the device revoked by a proof made to forget (as `unpair`, S15), then its key erased.
 * - **No service worker**: the page has none; any one of its origin (left by a page another server served on this port
 *   before) is unregistered at the start, before the key is read: one would serve its own page and sign with the key
 *   at each opening (the server, for its part, answers any service worker's script with one that unregisters).
 * - **A challenge not answered in time** (`challenge`) is no refusal of the device: the key is kept, the transport tries
 *   again with a new challenge.
 */

import { connection, type Refusal } from './connection.svelte';
import { t } from './i18n';
import { refuseDesk } from './poste/browser';
import {
  browserName,
  identitySupported,
  indexedDbStore,
  newKeys,
  proofMessage,
  signProof,
  type Identity,
  type KeyStore,
  type Purpose,
} from './poste/identity';
import { attachRemote, pageSocketUrl, RemoteTransport, remoteTransport, type RemoteLink, type Socket } from './transport';

/** Where the page stands as a client of its server. */
export interface BrowserClient {
  /** `pairing`: the pairing screen; `version`: reloaded once already for this server's version; `none`: the interface. */
  screen: 'none' | 'pairing' | 'version';
  /** The trace of a revocation that brought the pairing back. */
  revoked: Refusal['revoked'] | null;
  /** A notice above the form (the server forgotten). */
  notice: string;
  /** Why the last pairing failed. */
  error: string;
  busy: boolean;
  /** The versions of a refusal the page was reloaded for once already. */
  versions: { server: string; client: string } | null;
}

export const browserClient = $state<BrowserClient>({
  screen: 'none',
  revoked: null,
  notice: '',
  error: '',
  busy: false,
  versions: null,
});

/** What the client stands on: the page's, or a test's. */
export interface BrowserDeps {
  store: KeyStore;
  open: (url: string) => Socket;
  /** The page's origin (`location.origin`): what the proofs are bound to. */
  origin: string;
  url: string;
  version: string;
  reload: () => void;
  /** Where the version a reload was made for is kept (`sessionStorage`), none when the browser refuses it. */
  session: Pick<Storage, 'getItem' | 'setItem'> | null;
  supported: boolean;
  /** The service workers of the page's origin (`navigator.serviceWorker`), none when the browser has none. */
  workers: Pick<ServiceWorkerContainer, 'getRegistrations'> | null;
}

function pageDeps(): BrowserDeps {
  let session: BrowserDeps['session'] = null;
  try {
    session = sessionStorage;
  } catch {
    // No storage: a reload for a version may come again, the tries stop all the same.
  }
  return {
    store: indexedDbStore,
    open: (url) => new WebSocket(url) as unknown as Socket,
    origin: typeof location !== 'undefined' ? location.origin : '',
    url: typeof location !== 'undefined' ? pageSocketUrl() : '',
    version: import.meta.env.ESCOUADE_VERSION ?? '',
    reload: () => location.reload(),
    session,
    supported: identitySupported(),
    workers: typeof navigator !== 'undefined' && navigator.serviceWorker ? navigator.serviceWorker : null,
  };
}

let deps: BrowserDeps | null = null;
const D = (): BrowserDeps => (deps ??= pageDeps());

/** The tests' own (`browser-client.test.ts`). */
export function setBrowserDeps(next: BrowserDeps): void {
  deps = next;
}

/** What the transport proves the device with: the challenge signed for `purpose`, bound to the page's origin. */
function linkOf(id: Identity): RemoteLink {
  const { origin, url, version } = D();
  return {
    url,
    token: '',
    version,
    device: {
      id: id.device,
      prove: (purpose: Purpose, challenge: string) => signProof(id.keys, proofMessage(purpose, challenge, origin, id.device, version)),
    },
  };
}

/** The page on its server, by the device `id`: the transport put in place, or the page read again (a second one). */
function connectWith(id: Identity): void {
  const transport = new RemoteTransport(linkOf(id), D().open, refuseDesk, undefined, null, connection, onRefused);
  if (!attachRemote(transport)) {
    transport.close();
    D().reload();
  }
}

/** At the start of the page served: its device, or the pairing. */
/** Every service worker of the page's origin unregistered: the page has none (BC-2). How many there were. */
export async function dropServiceWorkers(): Promise<number> {
  const workers = D().workers;
  if (!workers) return 0;
  try {
    const all = await workers.getRegistrations();
    await Promise.all(all.map((r) => r.unregister().catch(() => false)));
    if (all.length) console.warn(`escouade: ${all.length} service worker(s) of this origin unregistered: the page has none`);
    return all.length;
  } catch {
    // Not allowed here (a private window): there is none to fear either.
    return 0;
  }
}

export async function startBrowserClient(): Promise<void> {
  await dropServiceWorkers();
  if (!D().supported) {
    browserClient.error = t('browser.pair.noCrypto');
    browserClient.screen = 'pairing';
    return;
  }
  let id: Identity | null = null;
  try {
    id = await D().store.get();
  } catch (e) {
    console.error('browser device', e);
  }
  if (id && id.origin === D().origin) connectWith(id);
  else browserClient.screen = 'pairing';
}

const RELOADED = 'escouade-reloaded-for-server';

/** The tries stopped on a refusal: a device revoked brings the pairing back, another version reloads the page once. */
export function onRefused(refusal: Refusal): void {
  if (refusal.code === 'token') {
    void D()
      .store.clear()
      .catch(() => {});
    browserClient.revoked = refusal.revoked ?? null;
    browserClient.notice = '';
    browserClient.screen = 'pairing';
    return;
  }
  if (refusal.code === 'version') {
    const server = refusal.serverVersion ?? '';
    let before: string | null = null;
    try {
      before = D().session?.getItem(RELOADED) ?? null;
    } catch {
      // Unreadable: as if never reloaded; at worst one more reload for it, the next is held by its version.
    }
    if (before !== server) {
      try {
        D().session?.setItem(RELOADED, server);
      } catch {
        // Not kept: the reload is made all the same.
      }
      D().reload();
      return;
    }
    browserClient.versions = { server, client: refusal.clientVersion ?? D().version };
    browserClient.screen = 'version';
  }
}

/** The first answer of the server to `message` on a socket of its own, a challenge answered by `prove`; then closed. */
function once(message: Record<string, unknown>, prove?: (challenge: string) => Promise<string>): Promise<Record<string, any>> {
  return new Promise((resolve, reject) => {
    const socket = D().open(D().url);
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

/** Why a pairing was refused, in the page's words. */
function refusalText(m: Record<string, any>): string {
  const reason = String(m.reason ?? '');
  if (reason === 'none' || reason === 'expired' || reason === 'wrong' || reason === 'wait' || reason === 'key')
    return t(`browser.pair.reason.${reason}`);
  // Of a server of before ESC-654: too many tries.
  if (reason === 'tries') return t('browser.pair.reason.wait');
  return t('browser.pair.reason.other', { error: String(m.error ?? m.code ?? '') });
}

/** This browser paired by the code `code`, named `name`: true once it is (the page goes on its server). */
export async function pairBrowser(code: string, name: string): Promise<boolean> {
  browserClient.busy = true;
  browserClient.error = '';
  try {
    const { keys, publicKey } = await newKeys();
    let answer: Record<string, any>;
    try {
      answer = await once({ t: 'pair', code: code.trim().toUpperCase(), name: name.trim(), publicKey, browser: browserName() });
    } catch {
      browserClient.error = t('browser.pair.unreachable');
      return false;
    }
    if (answer.t !== 'paired' || typeof answer.device?.id !== 'string') {
      browserClient.error = answer.t === 'refused' ? refusalText(answer) : t('browser.pair.reason.other', { error: String(answer.t) });
      return false;
    }
    const id: Identity = { device: answer.device.id, name: String(answer.device.name ?? name), keys, origin: D().origin, at: Date.now() };
    await D().store.put(id);
    browserClient.revoked = null;
    browserClient.notice = '';
    browserClient.screen = 'none';
    connectWith(id);
    return true;
  } catch (e) {
    browserClient.error = e instanceof Error && e.message ? e.message : t('browser.pair.noCrypto');
    return false;
  } finally {
    browserClient.busy = false;
  }
}

/** « Oublier ce serveur »: the device revoked by its proof, then its key erased; false when the server could not revoke
 * it (the key is erased all the same, and the page says how to revoke it there). */
export async function forgetServer(): Promise<boolean> {
  let id: Identity | null = null;
  try {
    id = await D().store.get();
  } catch {
    // Nothing to read: nothing to revoke from here.
  }
  // The page's own connection closed first: its revocation, a moment later, must not start the tries again.
  remoteTransport()?.close();
  let revoked = false;
  if (id) {
    const keys = id.keys;
    const device = id.device;
    const { origin, version } = D();
    try {
      const answer = await once({ t: 'prove', version, device, forget: true }, (challenge) =>
        signProof(keys, proofMessage('forget', challenge, origin, device, version)),
      );
      revoked = answer.t === 'unpaired';
    } catch {
      revoked = false;
    }
  }
  await D()
    .store.clear()
    .catch(() => {});
  browserClient.revoked = null;
  browserClient.notice = revoked ? t('browser.pair.forgotten') : t('browser.forget.notRevoked');
  browserClient.screen = 'pairing';
  return revoked;
}
