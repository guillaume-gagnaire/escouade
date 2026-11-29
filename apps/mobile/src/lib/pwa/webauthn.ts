/**
 * The lock of the PWA (ESC-5), in place of the system's lock of the app of the stores (M3, `lock.ts`): WebAuthn with
 * the phone's own authenticator (`platform`), `userVerification: "required"` — the fingerprint, the face or the phone's
 * code. Asked before each gesture that makes an agent act (an authorization, « Valider », « Lancer »), as M3.
 *
 * - **The first time**, a credential of this origin is made (`navigator.credentials.create`), which asks the lock
 *   already; then each gesture asks it again (`navigator.credentials.get`) with a new challenge.
 * - **Checked here**: the answer's `authenticatorData` must name this origin's `rpId` (its SHA-256) and carry the flags
 *   « user present » and « user verified »; else the gesture is not made. Its id is the credential's, kept (not a
 *   secret) in `localStorage`.
 * - **What it is not**: a proof for the server. As the system's lock of the app of the stores, it guards the gesture on
 *   this phone; the device itself is the browser's key, which never leaves it (BC-2).
 * - **Without an authenticator** (a browser without WebAuthn, an address that is not a domain: `127.0.0.1` has no
 *   `rpId`, `localhost` does), the lock cannot be asked: the gestures that need it are refused, and the app says so.
 */

import type { LockState } from '@escouade/capacitor-mobile';

const KEPT = 'escouade.pwa.lock';
/** The flags of `authenticatorData` (its byte 32): the user was present, and verified. */
const PRESENT = 0x01;
const VERIFIED = 0x04;

export interface WebAuthnDeps {
  credentials: Pick<CredentialsContainer, 'create' | 'get'> | null;
  /** Whether the phone has an authenticator that verifies its user. */
  available: () => Promise<boolean>;
  /** This origin's host (`location.hostname`). */
  rpId: string;
  store: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'> | null;
  random: (n: number) => Uint8Array<ArrayBuffer>;
  subtle: SubtleCrypto;
}

function pageDeps(): WebAuthnDeps {
  let store: WebAuthnDeps['store'] = null;
  try {
    store = localStorage;
  } catch {
    // A private window: a credential is made again at each opening.
  }
  const pkc = typeof PublicKeyCredential === 'undefined' ? null : PublicKeyCredential;
  return {
    credentials: typeof navigator !== 'undefined' && navigator.credentials && pkc ? navigator.credentials : null,
    available: async () => !!pkc && (await pkc.isUserVerifyingPlatformAuthenticatorAvailable().catch(() => false)),
    rpId: typeof location === 'undefined' ? '' : location.hostname,
    store,
    random: (n) => crypto.getRandomValues(new Uint8Array(n)),
    subtle: crypto.subtle,
  };
}

let deps: WebAuthnDeps | null = null;
const D = (): WebAuthnDeps => (deps ??= pageDeps());

/** A test's in place of the page's (none: the page's again). */
export function setWebAuthnDeps(next: WebAuthnDeps | null): void {
  deps = next;
}

/** An address WebAuthn takes as an `rpId`: a domain (`localhost` included), never an IP address. */
export function domainOf(host: string): boolean {
  return !!host && !/^\d{1,3}(\.\d{1,3}){3}$/.test(host) && !host.includes(':');
}

/** Whether this phone can be asked the lock here. */
export async function lockAvailable(): Promise<boolean> {
  const d = D();
  if (!d.credentials || !domainOf(d.rpId)) return false;
  try {
    return await d.available();
  } catch {
    return false;
  }
}

function b64url(bytes: Uint8Array): string {
  let s = '';
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '');
}

function unb64url(text: string): Uint8Array<ArrayBuffer> {
  const s = atob(text.replaceAll('-', '+').replaceAll('_', '/'));
  const out = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
  return out;
}

/** Whether `data` (an `authenticatorData`) is of `rpId`, its user present and verified. */
export async function verified(data: ArrayBuffer, rpId: string, subtle: SubtleCrypto = crypto.subtle): Promise<boolean> {
  const bytes = new Uint8Array(data);
  if (bytes.length < 37) return false;
  const hash = new Uint8Array(await subtle.digest('SHA-256', new TextEncoder().encode(rpId)));
  if (hash.some((b, i) => b !== bytes[i])) return false;
  return (bytes[32] & PRESENT) !== 0 && (bytes[32] & VERIFIED) !== 0;
}

class LockError extends Error {
  constructor(
    message: string,
    readonly code: 'NoLock' | 'Cancelled' | 'Unverified',
  ) {
    super(message);
  }
}

/** The lock asked: resolves once the user was verified by the phone's authenticator, throws else. */
export async function unlockByWebAuthn(): Promise<void> {
  const d = D();
  if (!(await lockAvailable())) throw new LockError('no authenticator', 'NoLock');
  const kept = d.store?.getItem(KEPT) ?? null;
  if (!kept) {
    let made: Credential | null;
    try {
      made = await d.credentials!.create({
        publicKey: {
          rp: { id: d.rpId, name: 'Escouade' },
          user: { id: d.random(16), name: 'escouade', displayName: 'Escouade' },
          challenge: d.random(32),
          pubKeyCredParams: [
            { type: 'public-key', alg: -7 },
            { type: 'public-key', alg: -257 },
          ],
          authenticatorSelection: { authenticatorAttachment: 'platform', userVerification: 'required', residentKey: 'discouraged' },
          attestation: 'none',
          timeout: 60_000,
        },
      });
    } catch {
      throw new LockError('cancelled', 'Cancelled');
    }
    const response = (made as PublicKeyCredential | null)?.response as AuthenticatorAttestationResponse | undefined;
    const data = response?.getAuthenticatorData?.();
    if (!made || !data || !(await verified(data, d.rpId, d.subtle))) throw new LockError('not verified', 'Unverified');
    try {
      d.store?.setItem(KEPT, b64url(new Uint8Array((made as PublicKeyCredential).rawId)));
    } catch {
      // Not kept: made again next time, the gesture goes all the same.
    }
    return;
  }
  let got: Credential | null;
  try {
    got = await d.credentials!.get({
      publicKey: {
        challenge: d.random(32),
        rpId: d.rpId,
        allowCredentials: [{ type: 'public-key', id: unb64url(kept) }],
        userVerification: 'required',
        timeout: 60_000,
      },
    });
  } catch (e) {
    // The credential gone (the browser's data cleared): made again at the next gesture.
    if (e instanceof DOMException && e.name === 'InvalidStateError') d.store?.removeItem(KEPT);
    throw new LockError('cancelled', 'Cancelled');
  }
  const pk = got as PublicKeyCredential | null;
  const response = pk?.response as AuthenticatorAssertionResponse | undefined;
  if (!pk || b64url(new Uint8Array(pk.rawId)) !== kept || !response || !(await verified(response.authenticatorData, d.rpId, d.subtle)))
    throw new LockError('not verified', 'Unverified');
}

/** The lock of the PWA, as `lock.ts` asks it of the system's. */
export const webAuthnLock = {
  async unlock(_options: { reason: string }): Promise<void> {
    await unlockByWebAuthn();
  },
  async lockState(): Promise<LockState> {
    return { screenLock: await lockAvailable(), biometry: 'none' };
  },
};
