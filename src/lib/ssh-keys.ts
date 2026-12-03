// Réglages de l'espace › Clés SSH (ESC-4): what the page reads of the core (`commands::SshState`) and how it says it.
// The private half of a key is never here: the core returns its public half alone.
import { t } from './i18n';

export interface SshKey {
  name: string;
  kind: string;
  fingerprint: string;
  comment: string;
  /** The public key, the line to copy. */
  public: string;
  /** Whether its private half is there. */
  private: boolean;
  createdAt: number;
  usedBy: string[];
  /** Whether ssh offers it to every host by itself (id_ed25519, id_rsa…); else only a host that names it (ESC-10). */
  offeredByDefault: boolean;
}

export interface KnownHost {
  line: number;
  hosts: string;
  hashed: boolean;
  kind: string;
  fingerprint: string;
  marker?: string;
}

export interface HostEntry {
  alias: string;
  hostName: string;
  port?: number;
  user?: string;
  key?: string;
  proxyJump?: string;
  privateNetwork: boolean;
}

export interface PrivateHost {
  host: string;
  port: number;
  projectId: string;
  projectName: string;
}

export interface SshState {
  dir: string;
  keys: SshKey[];
  known: KnownHost[];
  hosts: HostEntry[];
  gate: boolean;
  proxyCommand?: string;
  privateHosts: PrivateHost[];
  /** The name « Générer une clé » proposes: id_ed25519 while it is free (ESC-10). */
  suggestedName: string;
}

export interface ScannedKey {
  kind: string;
  fingerprint: string;
  published?: boolean;
  state: 'new' | 'known' | 'changed';
}

export interface Scan {
  id: string;
  host: string;
  port: number;
  keys: ScannedKey[];
  publishedBy?: string;
  publishedPage?: string;
  privateNetwork: boolean;
}

export interface OfferedKey {
  name: string;
  fingerprint: string;
}

/** What « Tester » found; a refusal says why (ESC-10): the keys offered and refused, or none offered and the ones to link. */
export type Outcome =
  | { kind: 'connected'; account?: string }
  | { kind: 'keyRefused'; offered: OfferedKey[] }
  | { kind: 'noKeyOffered'; unlinked: string[] }
  | { kind: 'unknownHost' | 'hostChanged' | 'notFound' | 'unreachable' | 'other' };

export interface Tested {
  target: string;
  /** The host a key would be linked to: the alias of a host of the config, else the target's host. */
  host: string;
  outcome: Outcome;
  detail: string;
}

/** The host of a project's list of the private network a host of the form names, when there is one. */
export function privateHostOf(state: Pick<SshState, 'privateHosts'>, hostName: string, port: number | undefined): PrivateHost | null {
  const h = hostName.trim().toLowerCase().replace(/\.$/, '');
  if (!h) return null;
  return state.privateHosts.find((p) => p.host === h && p.port === (port || 22)) ?? null;
}

/** What « Tester » says, simply. */
export function outcomeText(o: Outcome, host = ''): string {
  switch (o.kind) {
    case 'connected':
      return o.account ? t('sshKeys.test.connected', { account: o.account }) : t('sshKeys.test.connectedNoName');
    case 'keyRefused':
      return o.offered.length && host ? t('sshKeys.test.keyRefusedBy', { host }) : t('sshKeys.test.keyRefused');
    case 'noKeyOffered':
      return o.unlinked.length ? t('sshKeys.test.noKeyOffered', { host }) : t('sshKeys.test.noKeyNone', { host });
    default:
      return t(`sshKeys.test.${o.kind}`);
  }
}

/** How git names a repository of a host of the config: `git@<alias>:org/repo.git`. */
export function gitUrl(e: HostEntry): string {
  return t('sshKeys.config.aliasHint', { alias: e.alias });
}

/** The `ssh -T` target of a host of the config: its alias. */
export const testTarget = (e: HostEntry) => e.alias;

/** An empty host of the form. */
export const blankHost = (): HostEntry => ({ alias: '', hostName: '', user: 'git', privateNetwork: false });

/** The names ssh offers to every host by itself (sshkeys::DEFAULT_NAMES). */
export const DEFAULT_NAMES = ['id_rsa', 'id_ecdsa', 'id_ecdsa_sk', 'id_ed25519', 'id_ed25519_sk', 'id_xmss', 'id_dsa'];

/** A host a key may be linked to (« Utiliser pour… »). */
export interface LinkHost {
  host: string;
  port?: number;
}

/** The hosts « Utiliser pour… » offers for `key`: GitHub, GitLab, the known hosts and the hosts of the config, each once, none that already offers it. */
export function linkHosts(state: Pick<SshState, 'known' | 'hosts'>, key: SshKey): LinkHost[] {
  const out: LinkHost[] = [];
  const add = (host: string, port?: number) => {
    const h = host.trim().toLowerCase();
    if (!h || key.usedBy.includes(h) || out.some((o) => o.host === h)) return;
    out.push(port && port !== 22 ? { host: h, port } : { host: h });
  };
  add('github.com');
  add('gitlab.com');
  for (const k of state.known) {
    if (k.hashed || k.marker) continue;
    for (const field of k.hosts.split(',')) {
      const m = /^\[(.+)\]:(\d+)$/.exec(field);
      if (m) add(m[1], Number(m[2]));
      else add(field);
    }
  }
  for (const h of state.hosts) add(h.alias);
  return out;
}

/** The ssh target of a repository's address (`git@host` of `git@host:org/repo.git` or `ssh://git@host/…`); none for https. */
export function sshTargetOf(url: string): string | null {
  const u = url.trim();
  const m = /^ssh:\/\/([^/:]+)/.exec(u) ?? (u.includes('://') ? null : /^([^/:]+):/.exec(u));
  return m ? m[1] : null;
}

/** Whether a clone failed for want of a key: git's `Permission denied (publickey)`. */
export const refusedForKey = (error: string) => /publickey/i.test(error);

/** A test to run as Réglages › Clés SSH opens, asked by another page (a clone refused): its target, taken once. */
let pendingTest: string | null = null;
export function askTest(target: string | null) {
  pendingTest = target;
}
export function takeTest(): string | null {
  const t = pendingTest;
  pendingTest = null;
  return t;
}
