// The device of a browser (BC-2, ESC-711): a key of WebCrypto that cannot be read, its public half in SPKI, and the
// message it signs, byte for byte the core's (`remoteapi::proof::message`).

import { describe, expect, it } from 'vitest';
import { base64, browserName, memoryStore, newKeys, proofMessage, signProof } from './identity';

function bytesOf(b64: string): Uint8Array<ArrayBuffer> {
  return Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
}

describe('the device of a browser', () => {
  it('is a key of ECDSA P-256 whose private half cannot be exported, its public half in SPKI', async () => {
    const { keys, publicKey } = await newKeys();
    expect(keys.privateKey.extractable).toBe(false);
    expect(keys.privateKey.algorithm).toMatchObject({ name: 'ECDSA', namedCurve: 'P-256' });
    await expect(crypto.subtle.exportKey('pkcs8', keys.privateKey)).rejects.toThrow();
    await expect(crypto.subtle.exportKey('jwk', keys.privateKey)).rejects.toThrow();
    // The SPKI of P-256: its head (the curve named), then the point, uncompressed.
    const spki = bytesOf(publicKey);
    expect(spki.length).toBe(91);
    expect(Array.from(spki.slice(0, 4))).toEqual([0x30, 0x59, 0x30, 0x13]);
    expect(spki[26]).toBe(0x04);
  });

  it('signs the core’s message: the purpose, the challenge, the origin, the device and the version, a line each', async () => {
    expect(proofMessage('connect', 'Q2hhbGxlbmdl', 'http://127.0.0.1:8765', 'dev-1', '2.3.0')).toBe(
      'escouade-browser-proof/v1\nconnect\nQ2hhbGxlbmdl\nhttp://127.0.0.1:8765\ndev-1\n2.3.0',
    );
    const { keys, publicKey } = await newKeys();
    const message = proofMessage('forget', 'abc', 'https://escouade.example.org', 'dev-1', '2.3.0');
    const signature = bytesOf(await signProof(keys, message));
    // `r || s`, as the core checks it.
    expect(signature.length).toBe(64);
    const pub = await crypto.subtle.importKey('spki', bytesOf(publicKey), { name: 'ECDSA', namedCurve: 'P-256' }, false, ['verify']);
    const params = { name: 'ECDSA', hash: 'SHA-256' };
    expect(await crypto.subtle.verify(params, pub, signature, new TextEncoder().encode(message))).toBe(true);
    const other = proofMessage('connect', 'abc', 'https://escouade.example.org', 'dev-1', '2.3.0');
    expect(await crypto.subtle.verify(params, pub, signature, new TextEncoder().encode(other))).toBe(false);
  });

  it('is kept as its CryptoKey, never its bytes', async () => {
    const store = memoryStore();
    const { keys } = await newKeys();
    await store.put({ device: 'dev-1', name: 'Tablette', keys, origin: 'http://127.0.0.1:8765', at: 1 });
    const kept = await store.get();
    expect(kept?.keys.privateKey).toBeInstanceOf(CryptoKey);
    expect(JSON.stringify(kept)).not.toMatch(/[A-Za-z0-9+/]{40,}/);
    await store.clear();
    expect(await store.get()).toBeNull();
  });

  it('names its browser, base64 as btoa', () => {
    expect(browserName('Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0')).toBe('Firefox');
    expect(browserName('Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36')).toBe(
      'Chrome',
    );
    expect(browserName('Mozilla/5.0 AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0')).toBe('Edge');
    expect(browserName('curl/8.5.0')).toBe('');
    expect(base64(new Uint8Array([0, 255, 16]))).toBe('AP8Q');
  });
});
