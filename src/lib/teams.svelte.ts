// The teams of the team server on this device (TS-3, `src-tauri/src/teams.rs`): what the screens of `components/team`
// read and ask. The backend reads each team every few seconds (an administrator online lets the invitees in) and says
// when one changed (`teams`), and the list is read again.

import { invoke } from './transport';
import { teamSettingsApi, type TeamSettingsView } from './team-settings';
import { teamBreakersApi, type BreakersView } from './team-breakers';
import { teamCostsApi } from './team-costs';
import type { TeamDeviceView, TeamMemberView } from './team-window';
import type { AskingView, EntryRequestView } from './team-entry';
import { app } from './state.svelte';
import { inboxViews } from './inbox/views.svelte';
import { serverManageApi, type ManagedServer } from './team-server-manage';

export interface AlarmView {
  kind: 'fork' | 'rollback' | 'rewritten' | 'journal';
  epoch: number | null;
  at: number;
}

export interface InvitationView {
  id: string;
  kind: 'member' | 'device';
  role: 'admin' | 'member' | 'service' | null;
  /** Seconds since the epoch. */
  expiresAt: number;
  used: boolean;
  ready: boolean;
  reusedAt: number | null;
  /** Cancelled: the six words of its request differed from the invitee's (SR2-08). */
  refused: boolean;
}

/** A request of one of this device's invitations, waiting for its six words to be confirmed (SR2-08). */
export interface AdmissionView {
  /** The invitation's id, hex. */
  invitation: string;
  kind: 'member' | 'device';
  role: 'admin' | 'member' | null;
  /** Drawn from the invitee's signed KeyPackage: to compare with the invitee's screen. */
  words: string[];
  /** The member the request says it is (hex): the projects its invitation chose open to it once let in (TU-6). */
  member: string;
}

/** An invitation cancelled because the six words differed (SR2-08), as the administrators are told. */
export interface RefusalView {
  invitation: string;
  kind: 'member' | 'device';
  byMe: boolean;
  byRole: 'admin' | 'member' | null;
  /** A request by the team code (MT-6): the name its author gave; none for an invitation. */
  asker?: string | null;
  /** Seconds since the epoch. */
  at: number;
}

/** A project's snapshot found unreadable and put aside (SR2-01): the copy reads the journal instead. */
export interface SnapshotAlertView {
  /** The project's stream, hex: `Project.teamProject` for a Kanban of the team. */
  project: string;
  upto: number;
  /** The device that posted it, hex, and its member's role when it is still in the team. */
  postedBy: string;
  postedByRole: 'admin' | 'member' | null;
  postedByMe: boolean;
  /** Seconds since the epoch. */
  postedAt: number;
  foundAt: number;
  foundHere: boolean;
}

/** An entry the server's operator removed from a stream of the team (`drop-entry`, SR2-02), as an administrator is told. */
/** A commit that won its epoch but that the team's rules refuse (SR2-02): every device read on past it. */
export interface NullAlertView {
  /** The project's own group, hex (`Project.teamProject` for a Kanban of the team); null for the team's. */
  project: string | null;
  seq: number;
  epoch: number;
  /** The device that posted it, hex, and its member's role when it is still in the team. */
  writtenBy: string;
  writtenByRole: 'admin' | 'member' | null;
  writtenByMe: boolean;
  /** Seconds since the epoch. */
  writtenAt: number;
  foundAt: number;
  /** An administrator's device declared it null to the server: the epoch was taken again. */
  voided: boolean;
  /** The operator was asked to remove it, and has not answered (MT-10). */
  asked?: boolean;
}

/** The entry that raised the alarm of a project's journal (MT-10), as an administrator is shown it. */
export interface BlockingEntryView {
  /** The project's stream, hex; null for the team's. */
  project: string | null;
  seq: number;
  /** The operator was asked to remove it, and has not answered. */
  asked: boolean;
}

export interface DropAlertView {
  /** The project's stream, hex (`Project.teamProject` for a Kanban of the team); null for the team's own stream. */
  project: string | null;
  seq: number;
  commit: boolean;
  epoch: number | null;
  /** The device that wrote it, hex, and its member's role when it is still in the team. */
  writtenBy: string;
  writtenByRole: 'admin' | 'member' | null;
  writtenByMe: boolean;
  /** Seconds since the epoch. */
  writtenAt: number;
  droppedAt: number;
}

export interface TeamView {
  id: string;
  name: string;
  server: string;
  joined: boolean;
  role: 'admin' | 'member' | 'recovery' | 'service' | 'none';
  admins: number;
  /** The people of the team (administrators and members): its machines apart. */
  members: number;
  /** The machines of the team (role of service, OE-1), ranked apart: « Machines de l’équipe ». */
  machines?: MachineView[];
  epoch: number | null;
  fingerprint: string[];
  head: string[];
  escrow: string | null;
  keysInFile: boolean;
  recoveryConfirmed: boolean;
  wordsPending: boolean;
  /** The recovery key was made before its anchor (SR2-09): it brings nothing back, a new one is to make. */
  recoveryOutdated: boolean;
  /** An administrator under the current recovery key no longer is one: a new key and sheet are advised. */
  recoveryStale: boolean;
  alarm: AlarmView | null;
  invitations: InvitationView[];
  /** The requests of this device's invitations waiting for their six words to be confirmed (SR2-08). */
  admissions: AdmissionView[];
  /** The invitations of the team cancelled because the six words differed (SR2-08), the newest first. */
  refusals: RefusalView[];
  /** While this device waits to be let in: the six words of its request, to tell the person who invites. */
  joinWords: string[];
  /** This device asked to enter by the team code and is not in (MT-6). */
  asking?: AskingView | null;
  /** The requests to enter by the team code, checked on this computer, an administrator's (MT-6). */
  requests?: EntryRequestView[];
  /** The projects' snapshots put aside (SR2-01), the newest first. */
  snapshotAlerts: SnapshotAlertView[];
  dropAlerts: DropAlertView[];
  /** The commits found null (SR2-02), the newest first: shown to the administrators. */
  nullAlerts: NullAlertView[];
  /** The projects members proposed that wait for an answer (TU-3), an administrator's: they count in the team's badge. */
  projectProposals?: number;
  lastError: string | null;
  /** A team of protocol 1 left on this device (MT-3): this Escouade no longer opens it, its window says to remove it. */
  legacy?: boolean;
  /** The entry that blocks the team (MT-10), to an administrator. */
  blocking?: BlockingEntryView | null;
  /** The server presents another certificate, that nothing proves yet (MT-10): its fingerprint may be pasted. */
  certificateChanged?: boolean;
  /** The file of the fingerprints was lost (ESC-909): the server is proved again before anything goes to it. */
  pinsLost?: boolean;
  /** A device refused or given up is still in the account there: the server did not answer yet (ESC-909). */
  accountOwed?: boolean;
  /**
   * « Quitter », « Effacer l'équipe » (MT-4), or taken out of it (ESC-914): nothing of it is read any more, its copies
   * stay until it is removed here.
   */
  ended?: 'left' | 'erased' | 'removed' | null;
}

/** This device's account on a team server (`GET /v2/me`, MT-3). */
export interface ServerAccountView {
  server: string;
  /** The devices that wait for their six words to be compared: no right until then (ESC-909). */
  pending?: string[];
  account: string;
  devices: string[];
  /** This device's own id, hex: never offered to « Retirer » (MT-8). */
  me: string;
  teams: { id: string; role: 'admin' | 'member' | 'service'; onThisDevice: boolean }[];
}

/** A machine of the team (OE-1): its own id in the roster, tied to the team and to no member, and its devices. */
export interface MachineView {
  id: string;
  devices: string[];
  /** This device is that machine. */
  me: boolean;
}

/** A member of the state a recovery found (ESC-908, `teams::FoundMemberView`). */
export interface FoundMember extends TeamMemberView {
  devices: (TeamDeviceView & { knownGone: boolean })[];
  /** This device had seen them leave the team since: ticked to go. */
  knownGone: boolean;
}

/** The state of the team a recovery would start from, read before anything is written. */
export interface FoundTeam {
  team: string;
  /** What the choice is made on: the recovery is refused if the server shows another meanwhile. */
  state: string;
  /** Seconds. Signed by the team's devices, else the server's word alone. */
  at: number | null;
  signed: boolean;
  /** This device knew a later state, or another version of this one. */
  against: 'earlier' | 'other' | null;
  knownAt: number | null;
  members: FoundMember[];
}

/** Who leaves the team as it comes back, chosen on `state`. */
export interface RecoverChoice {
  state: string;
  members: string[];
  devices: string[];
}

export interface Created {
  team: TeamView;
  words: string[];
}

export interface InviteView {
  /** `escouade://team/join/<server>/<id>#…`: opens Escouade, never a web page (SR2-08). */
  url: string;
  expiresAt: number;
  ready: boolean;
  /** The link's QR code, SVG (made by the backend: dark on light). */
  qr: string;
}

export interface JoinPreview {
  server: string;
  fingerprint: string[];
  ownDevice: boolean;
}

export type PairState = 'waiting' | 'waitingForToken' | 'sent' | 'wrongCode';

export interface PairView {
  code: string;
  server: string;
  expiresAt: number;
  state: PairState;
}

/** « Ajouter un appareil à mon compte » (MT-8), on the device in the account: the code shown, then the six words. */
export interface AccountPairView {
  code: string;
  server: string;
  expiresAt: number;
  state: 'waiting' | 'sent' | 'words' | 'admitted' | 'refused' | 'expired' | 'wrongCode';
  /** Refused or expired while the server did not answer: the device is taken out of the account as soon as it does. */
  owed?: boolean;
  words: string[];
  /** How many teams of the account the new device enters. */
  teams: number;
}

/** The new device, entered in the account by the code: its teams, its six words, the pins of other servers it got. */
export interface AccountJoinView {
  server: string;
  words: string[];
  teams: TeamView[];
  pins: number;
}

export interface EscrowPair {
  public: string;
  secret: string;
  holder: string;
}

export const teamsApi = {
  list: () => invoke<TeamView[]>('team_list'),
  /** « Créer une équipe » under its server (MT-4): no token, the server decides whether this account may (M1). */
  create: (server: string, name: string, escrowPublic: string | null, escrowHolder: string | null) =>
    invoke<Created>('team_create', { server, name, escrowPublic, escrowHolder }),
  escrowNew: (holder: string) => invoke<EscrowPair>('team_escrow_new', { holder }),
  confirmWords: (team: string, typed: [number, string][]) => invoke<boolean>('team_confirm_words', { team, typed }),
  newRecovery: (team: string) => invoke<string[]>('team_new_recovery', { team }),
  invite: (team: string, role: 'admin' | 'member', hours: number) => invoke<InviteView>('team_invite', { team, role, hours }),
  ownDevice: (team: string) => invoke<InviteView>('team_own_device', { team }),
  /** « Faire entrer »: the six words shown, given back (SR2-08). The desktop's only. */
  admit: (team: string, invitation: string, words: string[]) => invoke<TeamView>('team_admit', { team, invitation, words }),
  /** « Refuser »: the request refused, the invitation cancelled. */
  refuse: (team: string, invitation: string) => invoke<TeamView>('team_refuse', { team, invitation }),
  joinPreview: (link: string) => invoke<JoinPreview>('team_join_preview', { link }),
  join: (link: string, name: string) => invoke<TeamView>('team_join', { link, name }),
  /** A short code for another device of one's own, or (`service`, an administrator's) for a machine of the team. */
  pairStart: (team: string, service = false) => invoke<PairView>('team_pair_start', { team, service }),
  /** « Retirer » a machine of the team (OE-1): an administrator's, the desktop's only. */
  removeMachine: (team: string, machine: string) => invoke<TeamView>('team_machine_remove', { team, machine }),
  pairStep: (team: string) => invoke<PairView>('team_pair_step', { team }),
  pairCancel: (team: string) => invoke<void>('team_pair_cancel', { team }),
  pairJoin: (server: string, code: string, name: string) => invoke<TeamView>('team_pair_join', { server, code, name }),
  /** The state a recovery would bring back (ESC-908): read, nothing written. */
  recoverLook: (server: string, token: string, words: string, teamWords: string) =>
    invoke<FoundTeam>('team_recover_look', { server, token, words, teamWords }),
  recover: (server: string, token: string, words: string, teamWords: string, name: string, choice: RecoverChoice) =>
    invoke<Created>('team_recover', { server, token, words, teamWords, name, choice }),
  sync: (team: string) => invoke<TeamView>('team_sync', { team }),
  /** « Quitter l'équipe » (MT-4): every device of this account goes out of it. The desktop's only. */
  leave: (team: string) => invoke<TeamView>('team_leave', { team }),
  /** « Effacer l'équipe » (MT-4), an administrator's: its name typed back, compared by the core. The desktop's only. */
  erase: (team: string, name: string) => invoke<TeamView>('team_delete', { team, name }),
  forget: (team: string) => invoke<void>('team_forget', { team }),
  /** « Retirer le serveur » of this device (MT-3): its teams and the key of its account go from here, not from the server. */
  forgetServer: (server: string) => invoke<void>('team_forget_server', { server }),
  /** This device's account on a team server: its devices and its teams (MT-3; shown by Réglages › Serveurs, MT-7). */
  serverAccount: (server: string) => invoke<ServerAccountView>('team_server_account', { server }),
  /** « Ajouter un appareil à mon compte » (MT-8): one code for every team of this device's account on the server. */
  accountPairStart: (server: string) => invoke<AccountPairView>('team_account_pair_start', { server }),
  accountPairStep: (server: string) => invoke<AccountPairView>('team_account_pair_step', { server }),
  accountPairCancel: (server: string) => invoke<void>('team_account_pair_cancel', { server }),
  /** « Faire entrer »: the six words shown, given back; admitted in every team. The desktop's only. */
  accountPairAdmit: (server: string, words: string[]) => invoke<AccountPairView>('team_account_pair_admit', { server, words }),
  accountPairRefuse: (server: string) => invoke<AccountPairView>('team_account_pair_refuse', { server }),
  /** The new device: the code the other shows. */
  accountJoin: (server: string, code: string) => invoke<AccountJoinView>('team_account_join', { server, code }),
  /** « Retirer » a device of the account: out of every team, refused by the server. The desktop's only. */
  accountRemoveDevice: (server: string, device: string) => invoke<ServerAccountView>('team_account_remove_device', { server, device }),
  removeSnapshot: (team: string, project: string, upto: number) => invoke<TeamView>('team_remove_snapshot', { team, project, upto }),
  dismissSnapshot: (team: string, project: string, upto: number) => invoke<TeamView>('team_dismiss_snapshot', { team, project, upto }),
};

/** A backend error as text (the commands answer French sentences). */
export function errorText(e: unknown): string {
  return typeof e === 'string' ? e : e instanceof Error ? e.message : String(e);
}

class Teams {
  list = $state<TeamView[]>([]);
  loaded = $state(false);
  /** The signed settings of each team this device is in (TS-13), by team id: the band and the screen read them. */
  settings = $state<Record<string, TeamSettingsView>>({});
  /** The circuit breakers of each team this device is in (TS-15), by team id: the band and the screen read them. */
  breakers = $state<Record<string, BreakersView>>({});
  /** The team servers this computer's account owns or operates (MT-10), and what waits there for them. */
  managed = $state<ManagedServer[]>([]);

  async load() {
    try {
      this.managed = (await serverManageApi.managed()) ?? [];
    } catch {
      this.managed = [];
    }
    try {
      this.list = (await teamsApi.list()) ?? [];
    } catch {
      this.list = [];
    }
    this.loaded = true;
    this.requestsMoved();
    await Promise.all([this.loadSettings(), this.loadBreakers()]);
    await this.tellGrain();
  }

  async loadBreakers() {
    const next: Record<string, BreakersView> = {};
    for (const team of this.list.filter((x) => x.joined)) {
      try {
        next[team.id] = await teamBreakersApi.get(team.id);
      } catch {
        // A team that does not open: its card says why.
      }
    }
    this.breakers = next;
  }

  putBreakers(b: BreakersView) {
    this.breakers = { ...this.breakers, [b.team]: b };
  }

  /** The teams whose « par membre » this session offered to tell already (TS-16, C15). */
  private told = new Set<string>();

  /** A team gone « par membre » is told to its member at the next opening, before its totals carry its name. */
  async tellGrain() {
    if (!this.list.some((x) => x.joined)) return;
    let untold: [string, string][] = [];
    try {
      untold = (await teamCostsApi.untold()) ?? [];
    } catch {
      return;
    }
    const next = untold.find(([id]) => !this.told.has(id));
    if (!next || app.modal) return;
    this.told.add(next[0]);
    app.modal = { kind: 'team', step: 'told', teamId: next[0] };
  }

  async loadSettings() {
    const next: Record<string, TeamSettingsView> = {};
    for (const team of this.list.filter((x) => x.joined)) {
      try {
        next[team.id] = await teamSettingsApi.get(team.id);
      } catch {
        // A team that does not open: its card says why.
      }
    }
    this.settings = next;
  }

  putSettings(s: TeamSettingsView) {
    this.settings = { ...this.settings, [s.team]: s };
  }

  byId(id: string | null | undefined): TeamView | undefined {
    return this.list.find((t) => t.id === id);
  }

  /** One team, as the backend answered it: in place of the one listed, or added. */
  put(team: TeamView) {
    const i = this.list.findIndex((t) => t.id === team.id);
    if (i >= 0) this.list[i] = team;
    else this.list = [...this.list, team];
    this.requestsMoved();
  }

  /** The requests to enter as last told to « À toi ». */
  private requests = '';

  /** A request to enter (TU-6), or one to settle on a server managed here (MT-10), came or went: « À toi » reads its
   *  lines again. The box may have been read before the teams opened, at the start, and the backend tells no change
   *  then. */
  private requestsMoved() {
    const mark = [
      ...this.list.flatMap((t) => [
        ...(t.admissions ?? []).map((a) => `${t.id}:${a.invitation}:${a.words.join('-')}`),
        ...(t.requests ?? []).map((r) => `${t.id}:${r.id}:${r.oldCode}:${r.verify}`),
      ]),
      ...this.managed.flatMap((s) => [...s.recoveries, ...s.entries].map((x) => `${s.server}:${x.id}`)),
    ].join('|');
    if (mark === this.requests) return;
    this.requests = mark;
    if (app.settings?.mcpEnabled) inboxViews.soon();
  }
}

export const teams = new Teams();

/** A gesture of the account asked from a team server's menu (MT-8), for Réglages › Serveurs to show: « Ajouter un
 *  appareil à mon compte » (`add`) or « Appareils du compte » (`devices`) on `host`. `n` counts the asks. */
export const accountAsk = $state<{ host: string | null; what: 'add' | 'devices' | null; n: number }>({ host: null, what: null, n: 0 });

export function askAccount(host: string, what: 'add' | 'devices') {
  accountAsk.host = host;
  accountAsk.what = what;
  accountAsk.n += 1;
}
