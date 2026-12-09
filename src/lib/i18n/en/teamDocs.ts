import { defineZone } from '../types';

// “A team project’s docs” (TS-9, docs/TEAM-SERVER.md §2.7, C4-B): the spec, the decisions and the documents on the
// team server, encrypted: the choice per project (the rest left with the Docs tab, ESC-847).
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
});
