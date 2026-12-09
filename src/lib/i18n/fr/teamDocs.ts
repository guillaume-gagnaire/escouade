import type { Tree } from '../types';

// « La mémoire partagée d'un projet d'équipe » (TS-9, TS-10, docs/TEAM-SERVER.md §2.7, C4-B) : où l'équipe la garde,
// choisi par projet. La spec, les décisions et les documents n'y vont plus (ESC-848) : ils restent dans le dépôt.
export default {
  place: {
    label: 'Mémoire partagée du projet d’équipe',
    desc: 'Où l’équipe garde la mémoire partagée de ce projet. La spec reste dans .escouade/spec du dépôt.',
    server: 'Sur le serveur d’équipe',
    repo: 'Dans le dépôt',
    serverNote: 'Chiffrée sur le serveur, avec une copie sur ce poste pour travailler hors ligne.',
    repoNote: 'Dans .escouade/memory du dépôt, partagée par git.',
    toServer: 'La mémoire du dépôt sera copiée sur le serveur, sans être retirée du dépôt.',
    toRepo: 'La mémoire du serveur sera écrite dans le dépôt, à commiter.',
    noTeam: 'Projet hors équipe : sa mémoire est dans son dépôt.',
    private: 'Projet privé : sa mémoire ne part jamais sur le serveur d’équipe.',
    journal: 'Journal de l’équipe',
    follow: 'Suivre le journal d’un collègue',
    followHint: 'L’identifiant de 32 caractères affiché chez un collègue.',
    followGo: 'Suivre',
    busy: 'Un instant…',
  },
} as const satisfies Tree;
