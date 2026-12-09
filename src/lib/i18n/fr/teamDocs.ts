import type { Tree } from '../types';

// « Les docs d'un projet d'équipe » (TS-9, docs/TEAM-SERVER.md §2.7, C4-B): la spec, les décisions et les documents sur
// le serveur d'équipe, chiffrés : le choix par projet (le reste est parti avec l'onglet Docs, ESC-847).
export default {
  place: {
    label: 'Docs du projet d’équipe',
    desc: 'Où l’équipe garde la spec, les décisions et les documents de ce projet.',
    server: 'Sur le serveur d’équipe',
    repo: 'Dans le dépôt',
    serverNote: 'Chiffrées sur le serveur, avec une copie sur ce poste pour travailler hors ligne.',
    repoNote: 'Dans .escouade/ du dépôt, partagées par git.',
    toServer: 'Les docs du dépôt seront copiées sur le serveur, sans être retirées du dépôt.',
    toRepo: 'Les docs du serveur seront écrites dans le dépôt, à commiter.',
    noTeam: 'Projet hors équipe : ses docs sont dans son dépôt.',
    private: 'Projet privé : ses docs ne partent jamais sur le serveur d’équipe.',
    journal: 'Journal de l’équipe',
    follow: 'Suivre le journal d’un collègue',
    followHint: 'L’identifiant de 32 caractères affiché chez un collègue.',
    followGo: 'Suivre',
    busy: 'Un instant…',
  },
} as const satisfies Tree;
