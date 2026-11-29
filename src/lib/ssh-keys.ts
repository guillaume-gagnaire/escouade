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

export type Outcome =
  { kind: 'connected'; account?: string } | { kind: 'keyRefused' | 'unknownHost' | 'hostChanged' | 'notFound' | 'unreachable' | 'other' };

export interface Tested {
  target: string;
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
export function outcomeText(o: Outcome): string {
  switch (o.kind) {
    case 'connected':
      return o.account ? t('sshKeys.test.connected', { account: o.account }) : t('sshKeys.test.connectedNoName');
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
