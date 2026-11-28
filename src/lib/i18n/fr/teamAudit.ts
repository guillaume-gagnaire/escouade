import type { Tree } from '../types';

// « Ce que l'audit de l'équipe reçoit de ce poste » (AU-4, docs/TEAM-AUDIT.md §3.3 et §6.2) : les faits que ce poste dit
// de lui-même, scellés pour la seule machine d'audit, et ce qui en est parti.
export default {
  title: 'Ce que l’audit de l’équipe reçoit de ce poste',
  off: 'L’audit de l’équipe est éteint : rien de ce poste ne lui part.',
  lead: 'Cette équipe envoie un journal d’audit à son outil de sécurité. Ce poste y dit ce qui n’arrive que sur lui, scellé pour la seule machine d’audit : le serveur n’en lit rien, et un autre membre non plus. Jamais un titre, un prompt, un fichier ni le texte d’une commande.',
  kinds: 'Les sortes d’événements',
  last: 'Les derniers partis',
  none: 'Rien n’est encore parti de ce poste.',
  pending: '{n} en attente de partir (hors ligne, ou la clé d’audit pas encore là)',
  loading: 'Lecture de l’audit…',
  failed: 'L’audit de l’équipe n’a pas pu être lu : {error}',
  event: {
    'team.fork': 'Fourche du journal vue',
    'team.rollback': 'Retour en arrière du serveur vu',
    'settings.sensitive.answered': 'Clé sensible acceptée ou refusée',
    'command.approved': 'Commande approuvée',
    'command.revoked': 'Commande retirée',
    'policy.applied': 'Stratégie du poste lue',
    'lock.refused': 'Réglage verrouillé refusé',
    'killswitch.applied': 'Coupe-circuit appliqué',
    'plugin.installed': 'Plugin installé',
    'plugin.removed': 'Plugin retiré',
    'plugin.updated': 'Plugin mis à jour',
    'plugin.refused': 'Plugin refusé',
    'ticket.approved': 'Ticket validé',
    'ticket.rejected': 'Ticket renvoyé',
    'permission.answered': 'Autorisation donnée ou refusée',
    'agent.mode.changed': 'Mode d’un agent élargi',
    'directive.added': 'Consigne de l’Overseer ajoutée',
    'directive.revoked': 'Consigne de l’Overseer retirée',
  },
} as const satisfies Tree;
