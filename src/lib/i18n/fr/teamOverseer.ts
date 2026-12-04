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
    noMachine: 'Aucune machine dans l’équipe : appaire-en une pour y faire tourner l’Overseer.',
  },
  role: {
    admin: 'administrateur',
    member: 'membre',
    service: 'Overseer d’équipe',
    overseerOn: 'Overseer · {machine}',
  },
  thread: {
    title: 'Le fil',
    empty: 'Personne n’a encore écrit à l’Overseer d’équipe.',
    revoked: 'appareil retiré de l’équipe : ignoré',
    refused: {
      one: '{count} entrée refusée : signature fausse ou auteur sans droit.',
      other: '{count} entrées refusées : signature fausse ou auteur sans droit.',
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
    none: 'Aucune consigne : ce qui sort attend une consigne d’un administrateur.',
    by: '{author}, le {at}',
    void: 'n’est plus administrateur : ne vaut plus',
    withdraw: 'Retirer',
    gone: { one: '{count} consigne retirée', other: '{count} consignes retirées' },
    withdrawnBy: 'De {author}, retirée par {by}',
    rule: 'Seul un administrateur donne une consigne durable, et elle ne vaut que tant qu’il l’est.',
  },
  composer: {
    label: 'Message à l’Overseer d’équipe',
    placeholder: 'Demande quelque chose à l’Overseer d’équipe…',
    by: 'Signé',
    send: 'Envoyer',
    hintAdmin: 'Tu es administrateur : « tu peux merger sur api » devient une consigne durable.',
    hintMember: 'Il fait ce que tes droits permettent, une fois. Une consigne durable vient d’un administrateur.',
    reader: 'Tu lis le fil : seuls les membres et les administrateurs y écrivent.',
  },
} as const satisfies Tree;
