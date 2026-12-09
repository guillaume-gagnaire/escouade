import { defineZone } from '../types';

// “A team project’s shared memory” (TS-9, TS-10, docs/TEAM-SERVER.md §2.7, C4-B): where the team keeps it, chosen per
// project. The spec, the decisions and the documents go there no more (ESC-848): they stay in the repository.
export default defineZone('teamDocs', {
  place: {
    label: 'Team project shared memory',
    desc: 'Where the team keeps this project’s shared memory. The spec stays in the repository’s .escouade/spec.',
    server: 'On the team server',
    repo: 'In the repository',
    serverNote: 'Encrypted on the server, with a copy on this machine for offline work.',
    repoNote: 'In the repository’s .escouade/memory, shared through git.',
    toServer: 'The repository’s memory will be copied to the server, without being removed from the repository.',
    toRepo: 'The server’s memory will be written to the repository, ready to commit.',
    noTeam: 'Not a team project: its memory is in its repository.',
    private: 'Private project: its memory never goes to the team server.',
    journal: 'Team journal',
    follow: 'Follow a teammate’s journal',
    followHint: 'The 32-character id shown on a teammate’s machine.',
    followGo: 'Follow',
    busy: 'One moment…',
  },
});
