import type { Tree } from '../types';

// « Les docs d'un projet d'équipe » (TS-9, docs/TEAM-SERVER.md §2.7, C4-B): la spec, les décisions et les documents sur
// le serveur d'équipe, chiffrés ; le choix par projet ; les conflits ; l'import depuis le dépôt.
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
  sync: {
    synced: 'Docs sur le serveur d’équipe',
    pending: {
      one: 'Docs sur le serveur d’équipe · {count} changement en attente',
      other: 'Docs sur le serveur d’équipe · {count} changements en attente',
    },
    offline: 'Hors ligne : tes changements partiront à la reconnexion',
    offlinePending: {
      one: 'Hors ligne · {count} changement partira à la reconnexion',
      other: 'Hors ligne · {count} changements partiront à la reconnexion',
    },
  },
  conflict: {
    text: 'La page « {title} » a été écrite ici et par un collègue en même temps, sur les mêmes lignes.',
    mine: 'Garder la mienne',
    theirs: 'Prendre la sienne',
    agent: 'Donner à l’agent rédacteur',
    agentBusy: 'L’agent rédacteur fusionne les deux versions.',
    compare: 'Comparer',
    mineTitle: 'La mienne',
    theirsTitle: 'La sienne',
  },
  refused: {
    page: 'Page de l’équipe ignorée : son chemin « {key} » sort du dossier de la spec.',
    decision: 'Décision de l’équipe ignorée : « {key} » n’est pas un id de décision.',
    by: 'Écrite par l’appareil {device}.',
    mine: 'Écrite par ce poste.',
  },
  lost: {
    text: 'Décision « {title} » : un collègue a changé « {field} » en même temps ; sa version a gagné. La tienne : « {mine} ».',
    ok: 'Compris',
  },
  repoFiles: {
    text: {
      one: 'Importé sur le serveur, {count} fichier reste dans .escouade/ : {files}{more}. Retire-le et commite si tu veux.',
      other: 'Importés sur le serveur, {count} fichiers restent dans .escouade/ : {files}{more}. Retire-les et commite si tu veux.',
    },
    more: ' et {count} de plus',
    remove: 'Retirer du dépôt',
  },
  tooLarge: {
    text: {
      one: '{count} document dépasse {max} Mo et reste sur ce poste ({files}).',
      other: '{count} documents dépassent {max} Mo et restent sur ce poste ({files}).',
    },
  },
  waiting: {
    text: {
      one: '{count} décision acceptée recevra son numéro à la reconnexion.',
      other: '{count} décisions acceptées recevront leur numéro à la reconnexion.',
    },
  },
} as const satisfies Tree;
