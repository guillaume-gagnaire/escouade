import { defineZone } from '../types';

// “A team project’s docs” (TS-9, docs/TEAM-SERVER.md §2.7, C4-B): the spec, the decisions and the documents on the
// team server, encrypted; the choice per project; the conflicts; the import from the repository.
export default defineZone('teamDocs', {
  place: {
    label: 'Team project docs',
    desc: 'Where the team keeps this project’s spec, decisions and documents.',
    server: 'On the team server',
    repo: 'In the repository',
    serverNote: 'Encrypted on the server, with a copy on this machine for offline work.',
    repoNote: 'In the repository’s .escouade/, shared through git.',
    toServer: 'The repository’s docs will be copied to the server, without being removed from the repository.',
    toRepo: 'The server’s docs will be written to the repository, ready to commit.',
    noTeam: 'Not a team project: its docs are in its repository.',
    private: 'Private project: its docs never go to the team server.',
    journal: 'Team journal',
    follow: 'Follow a teammate’s journal',
    followHint: 'The 32-character id shown on a teammate’s machine.',
    followGo: 'Follow',
    busy: 'One moment…',
  },
  sync: {
    synced: 'Docs on the team server',
    pending: {
      one: 'Docs on the team server · {count} change waiting',
      other: 'Docs on the team server · {count} changes waiting',
    },
    offline: 'Offline: your changes will be sent once reconnected',
    offlinePending: {
      one: 'Offline · {count} change will be sent once reconnected',
      other: 'Offline · {count} changes will be sent once reconnected',
    },
  },
  conflict: {
    text: 'The page “{title}” was written here and by a teammate at the same time, on the same lines.',
    mine: 'Keep mine',
    theirs: 'Take theirs',
    agent: 'Hand it to the writer agent',
    agentBusy: 'The writer agent is merging both versions.',
    compare: 'Compare',
    mineTitle: 'Mine',
    theirsTitle: 'Theirs',
  },
  refused: {
    page: 'Team page ignored: its path “{key}” leaves the spec’s folder.',
    decision: 'Team decision ignored: “{key}” is not a decision id.',
    by: 'Written by the device {device}.',
    mine: 'Written by this machine.',
  },
  lost: {
    text: 'Decision “{title}”: a teammate changed “{field}” at the same time; their version won. Yours: “{mine}”.',
    ok: 'Got it',
  },
  repoFiles: {
    text: {
      one: 'Imported to the server, {count} file stays in .escouade/: {files}{more}. Remove it and commit if you want.',
      other: 'Imported to the server, {count} files stay in .escouade/: {files}{more}. Remove them and commit if you want.',
    },
    more: ' and {count} more',
    remove: 'Remove from the repository',
  },
  tooLarge: {
    text: {
      one: '{count} document is over {max} MB and stays on this machine ({files}).',
      other: '{count} documents are over {max} MB and stay on this machine ({files}).',
    },
  },
  waiting: {
    text: {
      one: '{count} accepted decision will get its number once reconnected.',
      other: '{count} accepted decisions will get their numbers once reconnected.',
    },
  },
});
