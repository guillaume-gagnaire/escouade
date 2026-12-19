import { signatures } from '../db/schema';
import type { Db } from './db';
import { sealRole, type PublicKey, type Role } from './minisign';
import { revoked, type RevocationList } from './revocation-list';

// Which versions are verified (docs/STORE.md, §4.4): a signature taken in for the version's very `version.json` (its
// SHA-256), by a key the store still has (`store/keys`) in a role that covers the plugin, that the revocation list
// does not revoke, and no `unverify` entry of the list for it. A key taken out of `store/keys` takes its seals off the
// store with it; the apps, which embed their keys, learn it from the list's `keys_revoked`. Read by the
// catalogue, the public pages and the author's space; the signatures themselves come from the review (review.ts).

export interface Signed {
  sha256: string;
  keyId: string;
  signedAt: Date;
  summary: { fr: string; en: string } | null;
}

export type SignatureIndex = Map<string, Signed>;

const at = (id: string, version: string) => `${id}@${version}`;

/** Every signature taken in, by `<id>@<version>`. */
export async function signatureIndex(db: Db): Promise<SignatureIndex> {
  const rows = await db.select().from(signatures);
  return new Map(
    rows.map((r) => [at(r.pluginId, r.version), { sha256: r.versionSha256, keyId: r.keyId, signedAt: r.signedAt, summary: r.summary }]),
  );
}

/**
 * The key that made the signature of a version of `id`, and the role it sealed in (audit SEC-03, ESC-592): what the
 * catalogue, the plugin's page and the app say of a seal. `role` is null for a key the store no longer has.
 */
export function sealKey(keys: readonly PublicKey[], keyId: string, id: string): { id: string; role: Role | null } {
  const key = keys.find((k) => k.id === keyId);
  return { id: keyId, role: key ? sealRole(key, id) : null };
}

/** The signature that makes version `version` of `id` (fingerprint `sha256`) verified, or null. */
export function verifiedBy(
  index: SignatureIndex,
  list: RevocationList | null,
  keys: readonly PublicKey[],
  id: string,
  version: string,
  sha256: string | null,
) {
  const s = index.get(at(id, version));
  if (!s || !sha256 || s.sha256 !== sha256) return null;
  if (!sealKey(keys, s.keyId, id).role) return null;
  if (list?.keys_revoked?.includes(s.keyId)) return null;
  if (revoked(list, id, version, 'unverify')) return null;
  return s;
}
