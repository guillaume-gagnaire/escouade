import type { Tree } from '../types';

// The window on the remote API of the core (ESC-495, docs/REMOTE.md « La fondation 2b »): the band of a lost connection,
// the errors the API names, what a terminal lost during a cut.
export default {
  band: {
    lost: 'Connexion au cœur perdue · nouvel essai…',
    stopped: 'Connexion au cœur refusée : {reason}',
  },
  error: {
    deskOnly: '« {command} » ne se fait que sur le poste lui-même.',
    notServedYet: '« {command} » n’est pas encore disponible à distance.',
    policy: 'La stratégie de ce poste interdit l’accès à distance.',
    token: 'Cet appareil n’est plus reconnu. Appaire-le de nouveau.',
    version: 'Versions différentes entre le cœur et cette fenêtre. Mets les deux à jour.',
    notServed: '« {command} » n’est pas servi à distance par ce serveur.',
    serverTooOld: 'Le serveur est en {server}, ce client en {client} : mettre à jour le serveur.',
    serverBeforeProtocols:
      'Le serveur est en {server}, d’avant la compatibilité par protocole : mets le serveur à jour une fois, en {client} ou plus récent.',
    tooMany: 'Trop de connexions ouvertes. Ferme une fenêtre, puis réessaie.',
    busy: 'Cœur occupé. Réessaie dans un instant.',
    tooLarge: 'Envoi trop gros pour le cœur.',
    challenge: 'Connexion trop lente. Nouvel essai…',
    lost: 'Connexion perdue : « {command} » n’a peut-être pas abouti. Vérifie avant de recommencer.',
    offline: 'Connexion perdue : « {command} » n’a pas été envoyée. Réessaie à la reconnexion.',
  },
  term: {
    lost: '[{size} perdus pendant la coupure]',
  },
} as const satisfies Tree;
