// Réglages de l'espace › Réseau privé and Réglages du projet › Réseau privé (RP-5, ESC-601, docs/PRIVATE-NETWORK.md § 4):
// what the server serves (`private_network_*`, a computer's window alone, never an MCP tool) and what the two pages
// make of it — a connector's state and version, the code's countdown and the command to give the IT department, the
// journal filtered, the hosts a project may choose within each connector's ceiling, and where the list proposed by the
// `.escouade.yml` stands (accepted by its fingerprint, imposed by a team).

/** A connector's channel. */
export type ChannelState = 'connected' | 'down' | 'never';
/** What the server says of a connector's version. */
export type VersionState = 'current' | 'outdated' | 'tooOld' | 'tooNew';

/** A connector as `private_network_status` gives it. */
export interface ConnectorView {
  id: string;
  name: string;
  pairedAt: number;
  state: ChannelState;
  /** Connected since, or cut since. */
  since?: number;
  lastSeen?: number;
  version?: string;
  versionState?: VersionState;
  /** What to do about its version, in English (the connector's words). */
  advice?: string;
  /** Its ceiling as it sent it: `host:port`, `*.suffix:port`, and ranges of addresses (no port). */
  ceiling: string[];
}

export interface RemovedConnector {
  id: string;
  name: string;
  at: number;
  by: string;
  keyHash: string;
}

export interface NetworkStatus {
  served: boolean;
  /** Why the policies deny it (`servers.privateNetwork`). */
  denied?: string;
  /** The entry's address, while it is open. */
  entry?: string;
  gate: boolean;
  /** Whether the names on the loopback are on (`--gate-loopback`, RP-7). */
  loopback?: boolean;
  /** The Compose's `extra_hosts` for the projects' lists, `name:127.77.x.y` (`escouade-server gate-hosts`, EX-5). */
  extraHosts?: string[];
  connectors: ConnectorView[];
  pending: { name: string; expiresAt: number }[];
  removed: RemovedConnector[];
}

/** A code made for « Ajouter un connecteur »: shown once, kept nowhere but on screen. */
export interface PairCode {
  code: string;
  expiresAt: number;
  entry?: string;
}

/** A connection of the gate's journal. */
export interface JournalEntry {
  at: number;
  host: string;
  port: number;
  agent: string;
  project: string;
  by: 'http' | 'socks';
  route: 'connector' | 'direct' | 'proxy' | 'refused';
  connector?: string;
  allowed: boolean;
  refusal?: string;
  reason?: string;
  up: number;
  down: number;
  ms: number;
}

export interface Allowed {
  host: string;
  port: number;
  connector: string;
}

export interface Proposed {
  host: string;
  port: number;
  connector?: string;
}

export interface Proposal {
  by: 'repository' | 'team';
  team?: string;
  hash: string;
  hosts: Proposed[];
  accepted: boolean;
}

/** `private_network_project`. */
export interface ProjectNetwork {
  hosts: Allowed[];
  proposal?: Proposal;
  fixedBy?: string;
  fixed?: Proposed[];
}

// ---------- hosts and ceilings ----------

/** A host as the gate puts it in shape: trimmed, lower case, without its final dot nor an IPv6's brackets. */
export function shapeHost(host: string): string {
  let h = host.trim().toLowerCase();
  if (h.startsWith('[') && h.endsWith(']')) h = h.slice(1, -1);
  return h.replace(/\.+$/, '');
}

/** `host:port` as a list writes it (`[fd00::5]:22` for an IPv6). */
export function hostPort(h: { host: string; port: number }): string {
  return h.host.includes(':') ? `[${h.host}]:${h.port}` : `${h.host}:${h.port}`;
}

/** `host:port` read (an IPv6 in brackets): none for what is no host, a pattern or port 0. */
export function parseHostPort(text: string): { host: string; port: number } | null {
  const s = text.trim();
  if (!s || s.includes('*') || /\s/.test(s)) return null;
  const at = s.lastIndexOf(':');
  if (at <= 0) return null;
  const rawHost = s.slice(0, at);
  if (rawHost.includes(':') && !rawHost.startsWith('[')) return null;
  const portText = s.slice(at + 1);
  if (!/^\d{1,5}$/.test(portText)) return null;
  const port = Number(portText);
  const host = shapeHost(rawHost);
  if (!host || port < 1 || port > 65535) return null;
  return { host, port };
}

/** A ceiling read: its exact hosts (ticked), its patterns (a name typed under them), its ranges (shown). */
export interface Ceiling {
  exact: { host: string; port: number }[];
  patterns: { suffix: string; port: number }[];
  ranges: string[];
}

export function readCeiling(lines: string[]): Ceiling {
  const out: Ceiling = { exact: [], patterns: [], ranges: [] };
  for (const line of lines) {
    const l = line.trim();
    if (l.startsWith('*.')) {
      const t = parseHostPort(l.slice(2));
      if (t) out.patterns.push({ suffix: t.host, port: t.port });
      continue;
    }
    const t = parseHostPort(l);
    if (t) out.exact.push(t);
    else if (l) out.ranges.push(l);
  }
  return out;
}

/** Whether `name` is a name under `suffix` (not the suffix itself). */
export function isUnder(name: string, suffix: string): boolean {
  const n = shapeHost(name);
  return n.length > suffix.length + 1 && n.endsWith(`.${suffix}`) && !n.includes('*');
}

/** Whether a ceiling lets `h` through, as the gate judges it (an unknown ceiling, empty, says nothing). */
export function inCeiling(lines: string[], h: { host: string; port: number }): boolean {
  const c = readCeiling(lines);
  return (
    c.exact.some((e) => e.host === h.host && e.port === h.port) || c.patterns.some((p) => p.port === h.port && isUnder(h.host, p.suffix))
  );
}

/** The hosts of a list tied to `connector`. */
export const hostsOf = (hosts: Allowed[], connector: string) => hosts.filter((h) => h.connector === connector);

/** Whether `hosts` has `h` through `connector`. */
export const has = (hosts: Allowed[], connector: string, h: { host: string; port: number }) =>
  hosts.some((x) => x.connector === connector && x.host === h.host && x.port === h.port);

/** The list with `h` (through `connector`) put in, or taken out. */
export function toggled(hosts: Allowed[], connector: string, h: { host: string; port: number }, on: boolean): Allowed[] {
  const rest = hosts.filter((x) => !(x.host === h.host && x.port === h.port));
  return on ? [...rest, { host: h.host, port: h.port, connector }] : rest;
}

/** The hosts of the list that their connector's ceiling no longer holds, or whose connector is gone. */
export function outside(hosts: Allowed[], connectors: ConnectorView[]): Allowed[] {
  return hosts.filter((h) => {
    const c = connectors.find((x) => x.id === h.connector);
    return !c || (c.ceiling.length > 0 && !inCeiling(c.ceiling, h));
  });
}

// ---------- a connector ----------

/** What a connector's line says of its channel: its key in the catalog and the time it names. */
export function channelLine(c: Pick<ConnectorView, 'state' | 'since'>): { key: 'connected' | 'down' | 'never'; at?: number } {
  if (c.state === 'connected') return { key: 'connected', at: c.since };
  if (c.state === 'down') return { key: 'down', at: c.since };
  return { key: 'never' };
}

/** What its version calls for: nothing when current. */
export function versionNote(c: Pick<ConnectorView, 'versionState'>): 'outdated' | 'tooOld' | 'tooNew' | null {
  return c.versionState && c.versionState !== 'current' ? c.versionState : null;
}

/** The command the IT department runs on the connector's machine. */
export function pairCommand(entry: string, code: string): string {
  return `escouade-connector pair ${entry} ${code}`;
}

/** The `extra_hosts` to paste under the service of the Compose, as `escouade-server gate-hosts` writes them (EX-5). */
export function extraHostsYaml(lines: string[]): string {
  return ['extra_hosts:', ...lines.map((l) => `  - '${l}'`)].join('\n');
}

/** The time a code has left, `m:ss`; null once it expired. */
export function countdown(expiresAt: number, now: number): string | null {
  const left = Math.ceil((expiresAt - now) / 1000);
  if (left <= 0) return null;
  return `${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')}`;
}

/** Whether the connector named `name` was paired since the code was made: its code is then of no more use. */
export function pairedSince(status: NetworkStatus | null, name: string, since: number): boolean {
  return !!status?.connectors.some((c) => c.name === name && c.pairedAt >= since - 1000);
}

// ---------- the journal ----------

export interface JournalFilter {
  /** All, the allowed ones or the refused ones. */
  show: 'all' | 'allowed' | 'refused';
  /** Words in the host, the project's name or id, the agent. */
  text: string;
  /** A connector's id, or empty for all. */
  connector: string;
}

/** The journal as the page lists it: the newest first, filtered; `projectName` names a project by its id. */
export function filterJournal(entries: JournalEntry[], f: JournalFilter, projectName: (id: string) => string = (id) => id): JournalEntry[] {
  const words = f.text.trim().toLowerCase().split(/\s+/).filter(Boolean);
  return entries
    .filter((e) => (f.show === 'all' ? true : f.show === 'allowed' ? e.allowed : !e.allowed))
    .filter((e) => !f.connector || e.connector === f.connector)
    .filter((e) => {
      if (!words.length) return true;
      const hay = `${hostPort(e)} ${e.project} ${projectName(e.project)} ${e.agent} ${e.reason ?? ''}`.toLowerCase();
      return words.every((w) => hay.includes(w));
    })
    .sort((a, b) => b.at - a.at);
}

/** A size in bytes, short: 512 o, 3,2 Kio, 1,5 Mio. */
export function fBytes(n: number, lang: string): string {
  const units = lang === 'fr' ? ['o', 'Kio', 'Mio', 'Gio'] : ['B', 'KiB', 'MiB', 'GiB'];
  let v = n;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  const s = i === 0 ? String(v) : v.toLocaleString(lang, { maximumFractionDigits: 1 });
  return `${s} ${units[i]}`;
}

// ---------- the proposal ----------

/** Where the project's list stands against its files: nothing proposed, a proposal to accept, accepted, imposed. */
export function proposalState(v: ProjectNetwork | null): 'none' | 'pending' | 'accepted' | 'fixed' {
  if (!v) return 'none';
  if (v.fixedBy) return 'fixed';
  if (!v.proposal) return 'none';
  return v.proposal.accepted ? 'accepted' : 'pending';
}

/** The start of a fingerprint, as the page says it. */
export const shortHash = (hash: string) => hash.slice(0, 8);
