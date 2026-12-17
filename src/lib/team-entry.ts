// The entry by the team code (MT-6, docs/TEAM-MULTI.md § 6.4 to § 6.6): what a code opens, this device's request while it
// waits, and the requests an administrator answers. The core does it all (`teams_requests.rs`): the request proved by
// the code on this computer, the name and the message opened here, the three suites drawn here.

import { currentId, HERE } from './spaces.svelte';
import { invoke, local } from './transport';
import type { TeamView } from './teams.svelte';

/** The team a code opens, before anything is asked of it (`teams::CodeCardView`). */
export interface CodeCardView {
  team: string;
  name: string;
  server: string;
  admins: string[];
  /** The team's six words. */
  words: string[];
  /** « Vérifier chaque arrivée ». */
  verify: boolean;
  /** The code was typed: nothing but these words says which team it is, to compare before asking (ESC-910). A link says it. */
  compare: boolean;
  /** This device is in the team, or its request waits there already. */
  here: boolean;
}

/** This device's request to a team it is not in (`teams::AskingView`). */
export interface AskingView {
  state: 'waiting' | 'refused' | 'gone' | 'otherTeam' | 'oldCard';
  /** Seconds since the epoch. */
  at: number;
  expires: number;
  admins: string[];
  /** The six words to send to an administrator; none when the team does not verify the arrivals (it always does for a
   *  code that makes administrators). */
  words: string[];
}

/** A request to enter, as an administrator reads it (`teams::EntryRequestView`). */
export interface EntryRequestView {
  id: string;
  /** Seconds since the epoch. */
  at: number;
  name: string;
  message: string;
  role: 'admin' | 'member';
  oldCode: boolean;
  /** Its account is in a team of this server already. */
  known: boolean;
  verify: boolean;
  /** Three suites of six words, one of them the newcomer's; none but in this computer's window. */
  suites: string[];
}

/** A request to enter, as its line in « À toi » has it (`teams::TeamRequestAsk`). */
export interface TeamRequestAsk {
  team: string;
  teamName: string;
  server: string;
  request: EntryRequestView;
}

/** The newcomer's gestures, on this computer's own core whatever space the window shows: the page of its team servers
 *  lists this computer's teams. */
const mine: typeof invoke = (cmd, args) => (currentId() === HERE ? invoke(cmd, args) : local(cmd, args));

export const teamEntryApi = {
  /** The code typed, with its server, or its link alone. */
  card: (server: string, code: string) => mine<CodeCardView>('team_code_card', { server, code }),
  /** `words`: the team's six words the newcomer compared, for a code typed; null for a link. */
  ask: (server: string, code: string, name: string, message: string, words: string[] | null) =>
    mine<TeamView>('team_ask_by_code', { server, code, name, message, words }),
  /** This computer's teams, where the request waits. */
  mine: () => mine<TeamView[]>('team_list'),
  cancel: (team: string) => mine<void>('team_ask_cancel', { team }),
  /** « Faire entrer »: with `words`, the suite chosen (empty: none of them). The desktop's only. */
  admit: (team: string, request: string, words: string | null) =>
    invoke<{ entered: boolean; team: TeamView }>('team_request_admit', { team, request, words }),
  refuse: (team: string, request: string, block: boolean) => invoke<TeamView>('team_request_refuse', { team, request, block }),
  refuseOld: (team: string) => invoke<TeamView>('team_requests_refuse_old', { team }),
};

/** What a button calls someone: the first word of their name (« Malik Benali » → « Malik »). */
export function firstName(name: string): string {
  return name.trim().split(/\s+/)[0] || name;
}

/** This device asked for this team by a code and is not in: it has no tile, its place is under its server. */
export const isAsking = (team: Pick<TeamView, 'joined' | 'asking'>): boolean => !team.joined && !!team.asking;
