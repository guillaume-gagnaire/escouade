/**
 * The servers this computer knows (ESC-537, `docs/SERVER-UX.md`), each reached by its https address: read from this
 * computer's own core (`local`, whichever core the window speaks to), and what moves the window from one machine to
 * another. The window is on one machine at a time: going to a server, or back on this computer, loads it again on that
 * machine's core (`transport.ts` asks `server_link` as it starts).
 */

import { connection, type ServerInfo, type ServerProblem } from './connection.svelte';
import { locale, setLang, t } from './i18n';
import { app } from './state.svelte';
import type { LangInfo, Locks } from './types';
import { local, remoteTransport } from './transport';

export interface ServersView {
  servers: ServerInfo[];
  active: string | null;
  tokensInFile: boolean;
  thisDevice: string;
  /** This computer's policies (ESC-539), whichever core the window speaks to. */
  locks?: Locks;
  /** The languages of this computer's settings (ESC-893): the window's while the space it is on gives no state. */
  lang?: LangInfo;
}

/** The answer of a step of the dialog (`servers::Outcome`). */
export type Outcome<T> = { outcome: 'ok'; value: T } | { outcome: 'problem'; problem: ServerProblem };

export const servers = $state<{ view: ServersView | null }>({ view: null });

/** The servers read again. */
export async function loadServers(): Promise<ServersView | null> {
  try {
    servers.view = await local<ServersView>('servers_view');
    // A space that does not answer (a server to add again, out of reach, being joined) gives no state, nor its
    // language (ESC-893): the window speaks the one chosen on this computer until a state comes, whose language wins.
    if (servers.view.lang && !app.ready) setLang(servers.view.lang.ui);
  } catch {
    servers.view = null;
  }
  return servers.view;
}

/** Whether this computer knows a server: the machine is said from then on (the title bar, the rail). */
export const knowsServers = (): boolean => (servers.view?.servers.length ?? 0) > 0 || connection.server !== null;

/**
 * « Ajouter un serveur » (EX-1, ESC-873): Réglages › Serveurs on its one field, the kind recognized by the core;
 * `address` written in it already (a server to pair again).
 */
export function openConnect(address = ''): void {
  joining.open = false;
  managing.server = '';
  creating.open = false;
  installing.open = false;
  adding.address = address;
  adding.open = true;
  app.modal = { kind: 'settings', page: 'servers' };
}

/** « Installer un serveur » (EX-4, ESC-878) open in Réglages › Serveurs. */
export const installing = $state<{ open: boolean }>({ open: false });

/** « Installer un serveur »: Réglages › Serveurs on its form, or on the installation that goes. */
export function openInstall(): void {
  adding.open = false;
  adding.address = '';
  joining.open = false;
  managing.server = '';
  creating.open = false;
  installing.open = true;
  app.modal = { kind: 'settings', page: 'servers' };
}

/** « Ajouter un serveur » open in Réglages › Serveurs, and the address it opens on. */
export const adding = $state<{ open: boolean; address: string }>({ open: false, address: '' });

/**
 * « Rejoindre avec un code » open in Réglages › Serveurs (MT-7, docs/TEAM-MULTI.md § 6.4): under a team server
 * (`server`, its host), or from « Rejoindre une équipe… » with none (a link says its server). `code` is what it opens
 * on (a link of the system, MT-6), read once the user says so; `team`, the request sent, whose wait it shows.
 */
export const joining = $state<{ open: boolean; server: string; code: string; team: string }>({
  open: false,
  server: '',
  code: '',
  team: '',
});

/** « Gérer le serveur » open in Réglages › Serveurs (MT-10), on the team server `server` (its host); empty: closed. */
export const managing = $state<{ server: string }>({ server: '' });

/**
 * « Créer une équipe » open in Réglages › Serveurs (MT-4, docs/TEAM-MULTI.md § 6.2, design/team-multi `creer`) under its
 * server (`server`, its host), at one of its three steps: the name, the recovery key, the team code. `name`: the team's,
 * once made.
 */
export const creating = $state<{ open: boolean; server: string; step: 'name' | 'words' | 'code'; name: string }>({
  open: false,
  server: '',
  step: 'name',
  name: '',
});

/**
 * Réglages › Serveurs (MT-7, § 12.2): where the entries of the teams go — the list (« Toutes les équipes »,
 * « À découvrir »), « Ajouter un serveur », « Rejoindre avec un code » (under `server` when given, on a code or on
 * the request of a team), « Créer une équipe » under `server` (MT-4), or « Gérer le serveur » of `server`
 * (MT-10).
 */
export function openServers(
  gesture: 'list' | 'add' | 'join' | 'create' | 'manage' = 'list',
  server = '',
  on: { code?: string; team?: string } = {},
): void {
  if (gesture === 'add') return openConnect();
  installing.open = false;
  managing.server = gesture === 'manage' ? server : '';
  adding.open = false;
  adding.address = '';
  joining.open = gesture === 'join';
  joining.server = gesture === 'join' ? server : '';
  joining.code = (gesture === 'join' && on.code) || '';
  joining.team = (gesture === 'join' && on.team) || '';
  Object.assign(creating, { open: gesture === 'create', server: gesture === 'create' ? server : '', step: 'name', name: '' });
  app.modal = { kind: 'settings', page: 'servers' };
}

export type ServerKind = 'team' | 'run';

/** A server proved again once the file of the fingerprints was lost (ESC-909): by the fingerprint of its log, or with
 * none for a public certificate. */
export function proveAgain(url: string, pasted?: string): Promise<void> {
  return local<void>('servers_prove_again', { url, pasted });
}

/** What a step of the recognition found (`servers::recognize::Tried`). */
export interface Tried {
  step: 'reach' | 'certificate' | 'wellKnown' | 'teamBefore' | 'page' | 'hello';
  ok: boolean;
  detail?: string;
}

export interface Recognized {
  kind: ServerKind;
  url: string;
  host: string;
  by: 'wellKnown' | 'teamBefore' | 'page' | 'hello';
  protocol?: number;
  minProtocol?: number;
  claimable?: boolean;
  /** The owner's key it waits for (EX-2, `ESCOUADE_OWNER`), and whether it is this computer's. */
  owner?: string;
  ownerMine?: boolean;
  /** It waits for its setup key (ESC-977, `setup` in `/.well-known/escouade`): « en attente d'installation ». */
  setup?: boolean;
  certificate: 'public' | 'own' | 'pinned' | 'local';
  needsProof?: string;
  tried: Tried[];
}

/** Why an address is not added (`servers::recognize::AddProblem`, § 4.4). */
export type AddProblem =
  | { kind: 'empty' | 'ssh' | 'http' | 'link' }
  | { kind: 'policy'; message: string }
  | { kind: 'noName' | 'certificate' | 'certificateChanged' | 'notEscouade'; host: string }
  | { kind: 'redirect'; host: string; to: string }
  | { kind: 'pinsLost'; host: string; own: boolean }
  | { kind: 'unreachable'; host: string; detail: string }
  | { kind: 'proxy'; host: string; reason: string }
  | { kind: 'teamBefore'; host: string; protocol: number }
  | { kind: 'version'; host: string; serverKind: ServerKind; update: 'client' | 'server' }
  | { kind: 'kindChanged'; host: string; was: ServerKind; now: ServerKind; message: string };

export type Recognition =
  | { outcome: 'link'; link: string }
  | ({ outcome: 'recognized' } & Recognized)
  | { outcome: 'problem'; problem: AddProblem; tried: Tried[] };

/** The two lines that inscribe this computer in a new server's configuration (EX-2): `ESCOUADE_OWNER`, public, and
 * `ESCOUADE_CLAIM_KEY`, a secret of one use. */
export interface ClaimLines {
  owner: string;
  claimKey: string;
}

export function claimLines(): Promise<ClaimLines> {
  return local<ClaimLines>('servers_claim_lines', {});
}

/** The setup key the user posed (ESC-977, `ESCOUADE_SETUP_KEY`): a UUID v4, any case. */
const UUID_V4 = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;

/** A setup key as typed (its line `ESCOUADE_SETUP_KEY=…` too, quotes and spaces passed over): the UUID v4, or null for
 * any other form. The core reads it again before anything leaves. */
export function readSetupKey(text: string): string | null {
  const key = text
    .trim()
    .replace(/^ESCOUADE_SETUP_KEY=/, '')
    .trim()
    .replace(/^["']|["']$/g, '');
  return UUID_V4.test(key) ? key : null;
}

/** A setup key drawn on this computer (a UUID v4), to pose in a new server's configuration. Kept nowhere. */
export function drawSetupKey(): string {
  if (typeof crypto.randomUUID === 'function') return crypto.randomUUID();
  const b = crypto.getRandomValues(new Uint8Array(16));
  b[6] = (b[6] & 0x0f) | 0x40;
  b[8] = (b[8] & 0x3f) | 0x80;
  const h = Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
}

/** « Prendre le serveur » (EX-2): by this computer's key (`pasted`: the fingerprint of its log, when no claim key proves
 * its own certificate), by the line of its log (`code`), or by the setup key posed in its configuration (`setup`,
 * ESC-977: proved, never sent). The new server's id, or the problem. */
export function claimServer(ask: {
  url: string;
  name: string;
  device: string;
  code?: string;
  pasted?: string;
  setup?: string;
}): Promise<Outcome<string>> {
  return local<Outcome<string>>('servers_claim', { ask });
}

/** A team server claimed by this computer (MT-2): its host, and the fingerprint pinned. */
export interface TeamClaimed {
  server: string;
  fingerprint?: string | null;
}

/** « Prendre le serveur » of a new team server (MT-2): the same ways as an execution server's, this computer then its
 * owner (no team yet). Its host and pin, or the problem. */
export function claimTeamServer(ask: { url: string; code?: string; pasted?: string; setup?: string }): Promise<Outcome<TeamClaimed>> {
  return local<Outcome<TeamClaimed>>('servers_claim_team', { ask });
}

/** The steps of « Installer un serveur » (`servers::install::Step`), in their order. */
export type InstallStep = 'created' | 'pulled' | 'started' | 'reachable' | 'taken';

/** Why a server is not installed (`servers::install::InstallProblem`): the words of others masked and bounded. */
export type InstallProblem =
  | { kind: 'noToken' | 'token' | 'badDomain' | 'noMachine' }
  | { kind: 'address'; http: boolean }
  | { kind: 'permission' | 'policy' | 'keychain'; message: string }
  | { kind: 'domain'; domain: string; resource?: string | null }
  | { kind: 'unreachable'; host: string; detail: string }
  | { kind: 'notCoolify'; host: string }
  | { kind: 'machines'; machines: { uuid: string; name: string; host: string }[] }
  | { kind: 'coolify'; status: number; message: string }
  | { kind: 'failed'; status: string; log?: string | null; logRefused: boolean }
  | { kind: 'unreached'; address: string; detail: string }
  | { kind: 'elsewhere'; address: string; changed: boolean }
  | { kind: 'claim'; problem: ServerProblem };

/** What « Installer » asks; without `token`, the one the keychain keeps for this address. */
export interface InstallAsk {
  kind: ServerKind;
  coolify: string;
  token?: string;
  project: string;
  domain: string;
  port?: number;
  machine?: string;
  forgetToken: boolean;
}

/** « Installer un serveur » as this computer's core holds it: no secret. */
export interface InstallState {
  coolify: string;
  project: string;
  tokenKept: boolean;
  install?: {
    kind: ServerKind;
    domain: string;
    port: number | null;
    steps: { step: InstallStep; state: 'done' | 'current' | 'waiting' | 'failed' }[];
    running: boolean;
    address?: string;
    problem?: InstallProblem;
    /** Taken: the execution server's id on this computer, or the team server's host. */
    server?: string;
  };
}

export const installState = (): Promise<InstallState> => local<InstallState>('servers_install_state');
export const installServer = (ask: InstallAsk): Promise<InstallState> => local<InstallState>('servers_install', { ask });
/** The installation no longer followed, or its outcome closed: what is on Coolify stays there. */
export const closeInstall = (): Promise<InstallState> => local<InstallState>('servers_install_close');
/** « Oublier le jeton »: out of the keychain. */
export const forgetCoolifyToken = (): Promise<InstallState> => local<InstallState>('servers_coolify_forget');

/** « Appairer ce poste » (EX-3): a server already taken, by the code its owner made (`ABCD-EFGH · AB3D-…`, the short
 * fingerprint with it); this computer's device there one of its key. The server's id, or the problem. */
export function pairServer(ask: { url: string; code: string; name: string; device: string; pasted?: string }): Promise<Outcome<string>> {
  return local<Outcome<string>>('servers_pair', { ask });
}

/** « Renouveler le certificat » (EX-0, EX-3) of the server `id`, reached by its https address: the new fingerprint. */
export function rotateCertificate(id: string): Promise<string> {
  return local<string>('server_rotate_certificate', { id });
}

/** The kind of the server at `input`, recognized by this computer's core (the probe carries nothing secret). */
export function recognize(input: string): Promise<Recognition> {
  return local<Recognition>('servers_recognize', { input });
}

/** The window loads again, on the machine the core says. */
function reload(): void {
  location.reload();
}

/** The window to the server `id`: its tunnel up and this computer's token accepted, then loaded again on it. */
export async function goToServer(id: string): Promise<ServerProblem | null> {
  const r = await local<Outcome<null>>('server_open', { id });
  if (r.outcome === 'problem') {
    void loadServers();
    return r.problem;
  }
  reload();
  return null;
}

/** Back on this computer. */
export async function goHome(): Promise<void> {
  await local('server_leave');
  reload();
}

/** « Réessayer »: the tunnel and the socket tried again now. */
export async function retryNow(): Promise<void> {
  await local('server_retry').catch(() => {});
  remoteTransport()?.retryNow();
}

/** « Retirer » (S15): asked to revoke this computer, then forgotten here. Whether the server revoked it. */
export async function forgetServer(id: string): Promise<boolean> {
  const onIt = connection.server?.id === id;
  const revoked = await local<boolean>('server_forget', { id });
  if (onIt) {
    reload();
    return revoked;
  }
  await loadServers();
  return revoked;
}

/** The ordinal of a try: « 6ᵉ », « 6th ». */
export function nth(n: number): string {
  if (locale.ui === 'fr') return n === 1 ? '1ʳᵉ' : `${n}ᵉ`;
  const rule = new Intl.PluralRules('en', { type: 'ordinal' }).select(n);
  const suffix = { one: 'st', two: 'nd', few: 'rd', other: 'th', zero: 'th', many: 'th' }[rule];
  return `${n}${suffix}`;
}

export { plateOf } from './plate';

/** The name the window says of the machine it is on. */
export function machineName(): string {
  return connection.server?.name ?? t('servers.thisComputer');
}

/** Where a server's agents run, as its terminal and its headings say it: « escouade@vps.example.net ». */
export function serverWhere(): string {
  const m = connection.machine ?? connection.server?.machine;
  if (m?.host) return m.user ? `${m.user}@${m.host}` : m.host;
  return connection.server?.host ?? '';
}
