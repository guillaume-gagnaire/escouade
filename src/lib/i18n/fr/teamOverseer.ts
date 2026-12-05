import type { Tree } from '../types';

// L'écran « Overseer d'équipe » (OE-4, docs/TEAM-OVERSEER.md §6) : le fil de l'équipe, les actions de son Overseer et
// leur « Annuler », les consignes des administrateurs, où il tourne.
export default {
  open: 'Overseer d’équipe',
  title: 'Overseer d’équipe',
  loading: 'Lecture du fil…',
  back: 'Retour',
  lease: {
    label: 'Où tourne l’Overseer d’équipe',
    running: 'Tourne sur {machine}',
    runningSince: 'Tourne sur {machine} (dit à {at})',
    waiting: 'En attente d’une machine',
    waitingOn: 'En attente : {machine} va le lancer',
    off: 'Éteint',
    onBy: 'Activé par {by} le {at}',
    offBy: 'Éteint par {by} le {at}',
  },
  switch: {
    machine: 'Machine',
    on: 'Activer l’Overseer d’équipe',
    off: 'Éteindre',
    adminOnly: 'Seul un administrateur l’active ou l’éteint.',
    noMachine: 'Aucune machine dans l’équipe. Inscris-en une pour y lancer l’Overseer.',
  },
  role: {
    admin: 'administrateur',
    member: 'membre',
    service: 'Overseer d’équipe',
    overseerOn: 'Overseer · {machine}',
  },
  thread: {
    title: 'Le fil',
    empty: 'Aucun message. Écris à l’Overseer d’équipe ci-dessous.',
    revoked: 'appareil retiré de l’équipe : ignoré',
    refused: {
      one: '{count} entrée refusée (signature ou droits invalides).',
      other: '{count} entrées refusées (signature ou droits invalides).',
    },
  },
  event: {
    on: '{by} a activé l’Overseer d’équipe sur {machine}',
    off: '{by} a éteint l’Overseer d’équipe',
  },
  outcome: {
    done: 'fait',
    refused: 'refusé par Escouade',
    failed: 'échoué',
  },
  undo: {
    button: 'Annuler',
    asked: 'annulation demandée',
    undone: 'annulée',
    refused: 'annulation refusée',
    refusedWhy: 'annulation refusée : {why}',
    over: 'ne s’annule plus',
  },
  directives: {
    title: 'Consignes en vigueur',
    none: 'Aucune consigne. Les actions qui sortent du projet attendent l’accord d’un administrateur.',
    by: '{author}, le {at}',
    void: 'son auteur n’est plus administrateur',
    withdraw: 'Retirer',
    gone: { one: '{count} consigne retirée', other: '{count} consignes retirées' },
    withdrawnBy: 'De {author}, retirée par {by}',
    rule: 'Seul un administrateur donne une consigne durable.',
  },
  composer: {
    label: 'Message à l’Overseer d’équipe',
    placeholder: 'Demande quelque chose à l’Overseer d’équipe…',
    by: 'Signé',
    send: 'Envoyer',
    hintAdmin: 'Une permission comme « tu peux merger sur api » devient une consigne durable.',
    hintMember: 'Ta demande vaut une fois, dans la limite de tes droits.',
    reader: 'Lecture seule : seuls les membres écrivent ici.',
  },
} as const satisfies Tree;
