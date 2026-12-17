import type { Tree } from '../types';

// L'entrée par le code d'équipe (MT-6, docs/TEAM-MULTI.md § 6.4 à § 6.6, design/team-multi `rejoindre`, `attente`,
// `demande`, `b-attente`, `b-demande`).
export default {
  /** « Rejoindre avec un code » : la carte que le code ouvre, puis la demande. */
  card: {
    change: 'Modifier',
    reading: 'Lecture du code…',
    on: 'sur {server}',
    admins: 'administrateurs : {names}',
    opened: 'C’est bien l’équipe de ton lien.',
    words: 'Ses six mots, à comparer si tu veux',
    /** Un code tapé ne dit pas de quelle équipe il est : le lien, si. */
    wordsToCompare: 'Ses six mots',
    compare: 'Avant d’envoyer, demande à un administrateur les six mots de son équipe : ce doit être ceux-ci. Avec le lien, pas besoin.',
    compared: 'Ce sont les mêmes six mots',
    name: 'Ton nom',
    message: 'Un mot pour eux',
    messagePlaceholder: 'Qui tu es, ce que tu viens faire',
    readers: 'Seuls les administrateurs de l’équipe lisent ton nom et ton mot.',
    ask: 'Demander à entrer',
    asking: 'Envoi de la demande…',
    needName: 'Donne ton nom : c’est lui que les administrateurs reconnaîtront.',
    inTeam: 'Cet appareil est déjà dans {team}.',
    open: 'Ouvrir l’équipe',
  },
  /** Quand la demande est partie : l'heure du jour même, sinon le jour. */
  when: { at: 'à {time}', on: 'le {date}' },
  /** La demande attend un administrateur. */
  wait: {
    title: 'Demande envoyée à {team}',
    lead: 'Un administrateur doit la valider. Tu peux fermer cette page : la demande attend ici.',
    leadVerify: '{team} vérifie chaque arrivée : un administrateur te fera entrer quand il aura retrouvé tes six mots.',
    bound: 'Ta demande est liée au code : ils savent qu’elle vient de quelqu’un qui l’a reçu.',
    boundText: 'Ils liront ton nom et ton mot, puis te feront entrer. Rien d’autre à faire.',
    sendWords: 'Envoie ces six mots à un administrateur de l’équipe',
    sendWordsText:
      'Par un canal où il te reconnaît : de vive voix, ou ta messagerie d’équipe. Il les retrouvera dans ta demande. Ils ne sont pas secrets.',
    words: 'Tes six mots',
    copy: 'Copier les six mots',
    copied: 'Six mots copiés.',
    row: 'En attente de validation',
    sent: 'Envoyée {when} · expire le {date} si personne ne répond',
    cancel: 'Annuler la demande',
    cancelled: 'Demande annulée.',
    after: 'Une fois validée, {team} apparaît dans la barre des projets, avec ses projets à cloner.',
    refused: 'Demande refusée',
    refusedText: 'Un administrateur de l’équipe a refusé ta demande. Si c’est une erreur, vois avec lui avant de demander de nouveau.',
    gone: 'Demande expirée',
    goneText: 'Personne n’a répondu à temps. Demande un code à un administrateur de l’équipe, puis recommence.',
    otherTeam: 'Le serveur montre une autre équipe que celle du code.',
    otherTeamText: 'Rien n’a été envoyé à cette autre équipe. Préviens qui t’a donné le code.',
    oldCard: 'Ce code n’est plus à jour.',
    oldCardText:
      'L’administrateur qui l’avait signé ne l’est plus. Demande à un administrateur de te retirer de l’équipe, puis refais ta demande avec le code actuel.',
    remove: 'Retirer de la liste',
    entered: 'Tu es dans {team}.',
  },
  /** La demande telle qu'un administrateur la traite, dans « À toi » et dans Membres. */
  ask: {
    title: '{name} veut entrer dans {team}',
    titlePlain: '{name} veut entrer',
    arrival: 'Arrivée : {role}',
    byCode: 'Par le code d’équipe',
    oldCode: 'Faite avec l’ancien code',
    newOn: 'Nouveau sur {server}',
    knownOn: 'Déjà dans une équipe de {server}',
    noMessage: 'Aucun mot laissé.',
    proven: 'Liée au code d’équipe : vérifié sur ce poste. Le serveur ne peut ni l’écrire ni y glisser sa clé.',
    doubt: 'Le code peut avoir circulé : si tu ne reconnais pas {name}, refuse.',
    letIn: 'Faire entrer {name}',
    refuse: 'Refuser',
    refuseMenu: 'Autres refus',
    block: 'Refuser et bloquer ce compte',
    refuseOld: 'Refuser toutes celles de l’ancien code',
    question: '{team} vérifie chaque arrivée. Quels sont les six mots que {name} t’a envoyés ?',
    /** Le code donne le rôle d'administrateur : la vérification est d'office. */
    questionAdmin:
      '{name} deviendra administrateur : vérifie d’abord que c’est la bonne personne. Quels sont les six mots que {name} t’a envoyés ?',
    none: 'Aucune de ces suites',
    suitesHint: 'Une seule suite est la sienne ; les deux autres sont tirées au hasard sur ce poste. Une autre suite refuse la demande.',
    refuseNone: 'Refuser la demande',
    entered: '{name} est dans {team}.',
    refused: 'Demande de {name} refusée.',
    blocked: 'Demande de {name} refusée, son compte bloqué.',
    oldRefused: 'Demandes de l’ancien code refusées.',
    wrongWords: 'Les mots ne sont pas les siens : la demande est refusée. Ce n’est peut-être pas la bonne personne.',
    /** Sur le téléphone : il refuse, l'ordinateur fait entrer. */
    onComputer: 'On fait entrer quelqu’un depuis l’ordinateur. Ici, tu peux refuser.',
  },
  /** Les mots différaient : ce que les administrateurs en voient. */
  alert: 'Demande de {name} · refusée le {date}, les six mots n’étaient pas les siens',
} as const satisfies Tree;
