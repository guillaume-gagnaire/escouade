// The devices paired to a server (Réglages de l'espace › Appareils, ESC-539), as `remote_devices` gives them, and who
// was paired from whom (`pairedBy`, SR1-02). Revoked by another device, a device takes with it the devices born of it;
// leaving of itself (« Retirer » a space, « Oublier ce serveur »), it goes alone and they stay paired (ESC-892).

export interface Device {
  id: string;
  name: string;
  createdAt: number;
  lastSeen?: number | null;
  pairedBy?: string | null;
  /** What it may call (ESC-570): `computer` when the server does not say (before the scopes). */
  scope?: 'computer' | 'phone';
}

/** The devices paired from `id`, and from them, as far as it goes (not `id` itself; a loop stops it). */
export function bornOf(all: readonly Device[], id: string): Device[] {
  const found: Device[] = [];
  const from = [id];
  while (from.length) {
    const parent = from.pop();
    for (const x of all)
      if (x.pairedBy === parent && x.id !== id && !found.includes(x)) {
        found.push(x);
        from.push(x.id);
      }
  }
  return found;
}

/** The devices paired from this computer's device on the server, the one paired under `name`: they stay when it goes. */
export function bornOfMine(all: readonly Device[], name: string): Device[] {
  const mine = all.find((d) => d.name === name);
  return mine ? bornOf(all, mine.id) : [];
}
