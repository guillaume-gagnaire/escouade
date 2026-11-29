/**
 * The device of a browser (BC-2, ESC-711, docs/REMOTE.md « Le client navigateur, BC-2 »): a key of WebCrypto, ECDSA
 * P-256, made with `extractable: false` and kept in IndexedDB as the `CryptoKey` itself, never its bytes. The page can
 * sign with it while it is open; neither it, nor another page of the same origin, nor an extension can read it or carry
 * it away. No token: nothing of the device is in `localStorage`, `sessionStorage`, a cookie, a header or an address.
 *
 * - **Paired** by the WebSocket (`{"t":"pair"}`): the code, the device's name, the public key (SPKI) and the browser.
 * - **Connected** by a challenge: the server sends 32 bytes for this connection (`challenge`), the page signs
 *   `proofMessage` (the purpose, the challenge, the page's origin, the device, the version) and gives it back (`proof`).
 * - **Forgotten** (« Oublier ce serveur »): the device revoked by a proof made to forget, then the key erased here.
 *
 * `proofMessage` is `remoteapi::proof::message` of the core, byte for byte: changing one changes the other.
 */

/** What a proof is for: a connection, or the device forgetting the server. */
export type Purpose = 'connect' | 'forget';

/** The browser's device, as this origin keeps it. */
export interface Identity {
  /** The device's id on the server (`Paired.device.id`): not a secret. */
  device: string;
  /** Its name, as the user gave it. */
  name: string;
  /** The key pair; its private half is not extractable. */
  keys: CryptoKeyPair;
  /** The origin it was paired from. */
  origin: string;
  /** When (ms since the epoch). */
  at: number;
}

/** Where the identity is kept: IndexedDB in the page, memory in the tests. */
export interface KeyStore {
  get(): Promise<Identity | null>;
  put(identity: Identity): Promise<void>;
  clear(): Promise<void>;
}

const ALGORITHM: EcKeyGenParams = { name: 'ECDSA', namedCurve: 'P-256' };
const SIGNING: EcdsaParams = { name: 'ECDSA', hash: 'SHA-256' };
const SCHEME = 'escouade-browser-proof/v1';

/** Whether this browser can keep a device: WebCrypto (a secure context: http://127.0.0.1, https) and IndexedDB. */
export function identitySupported(): boolean {
  return typeof globalThis.crypto?.subtle?.generateKey === 'function' && typeof globalThis.indexedDB !== 'undefined';
}

/** A new key pair of the device: ECDSA P-256, its private half never extractable; its public half in SPKI, base64. */
export async function newKeys(subtle: SubtleCrypto = crypto.subtle): Promise<{ keys: CryptoKeyPair; publicKey: string }> {
  const keys = await subtle.generateKey(ALGORITHM, false, ['sign', 'verify']);
  const spki = await subtle.exportKey('spki', keys.publicKey);
  return { keys, publicKey: base64(new Uint8Array(spki)) };
}

/** What the page signs (`remoteapi::proof::message`): one line each. */
export function proofMessage(purpose: Purpose, challenge: string, origin: string, device: string, version: string): string {
  return [SCHEME, purpose, challenge, origin, device, version].join('\n');
}

/** `message` signed by the device's key: `r || s`, base64 (what the core checks). */
export async function signProof(keys: CryptoKeyPair, message: string, subtle: SubtleCrypto = crypto.subtle): Promise<string> {
  const signature = await subtle.sign(SIGNING, keys.privateKey, new TextEncoder().encode(message));
  return base64(new Uint8Array(signature));
}

export function base64(bytes: Uint8Array): string {
  let text = '';
  for (const b of bytes) text += String.fromCharCode(b);
  return btoa(text);
}

/** The browser this page runs in, as `escouade-server devices` says it: a name, never trusted. */
export function browserName(agent: string = typeof navigator !== 'undefined' ? navigator.userAgent : ''): string {
  if (/Firefox\//.test(agent)) return 'Firefox';
  if (/Edg\//.test(agent)) return 'Edge';
  if (/OPR\//.test(agent)) return 'Opera';
  if (/Chrome\//.test(agent)) return /Chromium\//.test(agent) ? 'Chromium' : 'Chrome';
  if (/Safari\//.test(agent)) return 'Safari';
  return '';
}

// ---------- IndexedDB ----------

const DB = 'escouade-browser-client';
const STORE = 'device';

function request<T>(r: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    r.onsuccess = () => resolve(r.result);
    r.onerror = () => reject(r.error);
  });
}

function openDb(): Promise<IDBDatabase> {
  const r = indexedDB.open(DB, 1);
  r.onupgradeneeded = () => {
    if (!r.result.objectStoreNames.contains(STORE)) r.result.createObjectStore(STORE);
  };
  return request(r);
}

async function inStore<T>(mode: IDBTransactionMode, f: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  const db = await openDb();
  try {
    const tx = db.transaction(STORE, mode);
    const out = await request(f(tx.objectStore(STORE)));
    await new Promise<void>((resolve, reject) => {
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
      tx.onabort = () => reject(tx.error);
    });
    return out;
  } finally {
    db.close();
  }
}

/**
 * An identity in this origin's IndexedDB under `key`: the `CryptoKey`s themselves (structured clone), never their bytes.
 * The browser's page keeps its own (`this`), the phone's app served as a PWA its own (`phone`, ESC-5): two devices of
 * their own scopes, never one taken for the other.
 */
export function keyStore(key: string): KeyStore {
  return {
    async get() {
      const got = (await inStore('readonly', (s) => s.get(key))) as Identity | undefined;
      return got && got.keys?.privateKey && typeof got.device === 'string' ? got : null;
    },
    async put(identity) {
      await inStore('readwrite', (s) => s.put(identity, key));
    },
    async clear() {
      await inStore('readwrite', (s) => s.delete(key));
    },
  };
}

/** The browser's page's identity (BC-2). */
export const indexedDbStore: KeyStore = keyStore('this');

/** An identity kept in memory (the tests). */
export function memoryStore(): KeyStore & { kept: Identity | null } {
  const self = {
    kept: null as Identity | null,
    async get() {
      return self.kept;
    },
    async put(identity: Identity) {
      self.kept = identity;
    },
    async clear() {
      self.kept = null;
    },
  };
  return self;
}
