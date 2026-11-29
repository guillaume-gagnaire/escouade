// The lock of the PWA (ESC-5): WebAuthn with the phone's authenticator, the user verified, before a gesture that makes an
// agent act. Simulated: the authenticator answers its `authenticatorData` (the rpId's hash, the flags).

import { afterEach, describe, expect, it, vi } from 'vitest';
import { domainOf, lockAvailable, setWebAuthnDeps, unlockByWebAuthn, verified, webAuthnLock, type WebAuthnDeps } from './webauthn';

const UP = 0x01;
const UV = 0x04;

async function authData(rpId: string, flags: number): Promise<ArrayBuffer> {
  const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(rpId)));
  const out = new Uint8Array(37);
  out.set(hash, 0);
  out[32] = flags;
  return out.buffer;
}

/** A phone's authenticator: its answers, and what it was asked. */
function phone(opts: { rpId?: string; flags?: number; available?: boolean; refuse?: boolean; answerRp?: string } = {}) {
  const rpId = opts.rpId ?? 'escouade.example.org';
  const store = new Map<string, string>();
  const raw = new Uint8Array([1, 2, 3, 4]).buffer;
  const asked: { create: any[]; get: any[] } = { create: [], get: [] };
  const flags = () => opts.flags ?? UP | UV;
  const deps: WebAuthnDeps = {
    credentials: {
      create: vi.fn(async (o: any) => {
        asked.create.push(o);
        if (opts.refuse) throw new DOMException('cancelled', 'NotAllowedError');
        const data = await authData(opts.answerRp ?? rpId, flags());
        return { rawId: raw, response: { getAuthenticatorData: () => data } } as unknown as Credential;
      }),
      get: vi.fn(async (o: any) => {
        asked.get.push(o);
        if (opts.refuse) throw new DOMException('cancelled', 'NotAllowedError');
        const data = await authData(opts.answerRp ?? rpId, flags());
        return { rawId: raw, response: { authenticatorData: data } } as unknown as Credential;
      }),
    },
    available: async () => opts.available ?? true,
    rpId,
    store: { getItem: (k) => store.get(k) ?? null, setItem: (k, v) => void store.set(k, v), removeItem: (k) => void store.delete(k) },
    random: (n) => new Uint8Array(n),
    subtle: crypto.subtle,
  };
  setWebAuthnDeps(deps);
  return { deps, asked, store, setFlags: (f: number) => (opts.flags = f), setRefuse: (r: boolean) => (opts.refuse = r) };
}

afterEach(() => setWebAuthnDeps(null));

describe('the lock of the PWA', () => {
  it('makes its credential at the first gesture (the phone’s own authenticator, the user verified), then asks it', async () => {
    const p = phone();
    await expect(unlockByWebAuthn()).resolves.toBeUndefined();
    const made = p.asked.create[0].publicKey;
    expect(made.rp.id).toBe('escouade.example.org');
    expect(made.authenticatorSelection).toMatchObject({ authenticatorAttachment: 'platform', userVerification: 'required' });
    expect(p.store.get('escouade.pwa.lock')).toBe('AQIDBA');
    await expect(unlockByWebAuthn()).resolves.toBeUndefined();
    const asked = p.asked.get[0].publicKey;
    expect(asked.userVerification).toBe('required');
    expect(asked.rpId).toBe('escouade.example.org');
    expect([...new Uint8Array(asked.allowCredentials[0].id)]).toEqual([1, 2, 3, 4]);
    expect(p.asked.create).toHaveLength(1);
  });

  it('refuses a user present but not verified, an answer of another site, a cancel', async () => {
    const p = phone({ flags: UP });
    await expect(unlockByWebAuthn()).rejects.toMatchObject({ code: 'Unverified' });
    p.setFlags(UP | UV);
    await unlockByWebAuthn();
    p.setFlags(UP);
    await expect(unlockByWebAuthn()).rejects.toMatchObject({ code: 'Unverified' });
    p.setRefuse(true);
    await expect(unlockByWebAuthn()).rejects.toMatchObject({ code: 'Cancelled' });
    phone({ answerRp: 'evil.example' });
    await expect(unlockByWebAuthn()).rejects.toMatchObject({ code: 'Unverified' });
  });

  it('cannot be asked without an authenticator, nor at an IP address, and says so', async () => {
    phone({ available: false });
    expect(await lockAvailable()).toBe(false);
    await expect(unlockByWebAuthn()).rejects.toMatchObject({ code: 'NoLock' });
    expect(await webAuthnLock.lockState()).toEqual({ screenLock: false, biometry: 'none' });
    phone({ rpId: '127.0.0.1' });
    expect(await lockAvailable()).toBe(false);
    expect(domainOf('localhost')).toBe(true);
    expect(domainOf('escouade.example.org')).toBe(true);
    expect(domainOf('192.168.1.4')).toBe(false);
    expect(domainOf('[::1]')).toBe(false);
  });

  it('reads the flags and the site of an answer', async () => {
    expect(await verified(await authData('a.example', UP | UV), 'a.example')).toBe(true);
    expect(await verified(await authData('a.example', UV), 'a.example')).toBe(false);
    expect(await verified(await authData('b.example', UP | UV), 'a.example')).toBe(false);
    expect(await verified(new ArrayBuffer(10), 'a.example')).toBe(false);
  });
});
