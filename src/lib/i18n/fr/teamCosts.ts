import type { Tree } from '../types';

// « Coûts » de l'équipe (TS-16, docs/TEAM-SERVER.md §10): des totaux par jour chiffrés pour les seuls administrateurs,
// le tableau par membre (si l'équipe l'a choisi), projet, ticket, harness et modèle, les budgets, et ce que chaque
// membre voit de ce qui remonte de lui.
export default {
  open: 'Coûts',
  title: 'Coûts et quotas',
  leadAdmin: 'Les totaux par jour de chaque poste de l’équipe, lisibles par les seuls administrateurs.',
  leadMember: 'Tes totaux par jour et ceux de chaque projet.',
  loading: 'Lecture des coûts…',
  empty: 'Aucune activité sur les projets de l’équipe pour cette période.',
  period: {
    label: 'Période',
    week: 'Semaine',
    month: 'Mois',
    custom: 'Période choisie',
    from: 'Du',
    to: 'au',
  },
  by: {
    label: 'Regrouper',
    member: 'Par membre',
    project: 'Par projet',
    ticket: 'Par ticket',
    model: 'Par harness et modèle',
  },
  col: {
    name: 'Nom',
    tokens: 'Tokens',
    cost: 'Coût',
    quota: 'Quota max',
  },
  total: 'Total',
  member: {
    me: 'Toi',
    other: 'Membre {id}',
    unnamed: 'Sans nom (par projet)',
    machine: 'Machine de l’équipe {id}',
  },
  overseer: 'Overseer d’équipe',
  plan: {
    only: 'équivalent API',
    some: 'en partie un équivalent API',
    hint: 'Pour un abonnement (Claude Max, ChatGPT Pro), le quota consommé est compté au prix de l’API.',
  },
  budgets: {
    title: 'Budgets du mois',
    none: 'Aucun budget. Un administrateur peut en fixer dans les réglages de l’équipe (costs.budgets).',
    stop: 'Au-delà d’un budget, le pilote auto s’arrête (imposé par l’équipe).',
    spent: '{spent} sur {budget}',
  },
  summary: {
    title: 'Le mois de l’équipe',
    team: 'Toute l’équipe',
  },
  key: {
    none: 'En attente de la clé des coûts d’un administrateur. Tes totaux restent sur ce poste.',
    stale: 'Un administrateur est parti : la clé des coûts doit être changée. Tes totaux restent sur ce poste.',
    epoch: 'Clé des administrateurs n° {epoch}',
  },
  mine: {
    title: 'Ce qui remonte de toi',
    lead: 'Une fois par heure, tes totaux du jour : tokens, coût estimé, quota et total par ticket.',
    pending: {
      one: '{count} jour attend d’être envoyé.',
      other: '{count} jours attendent d’être envoyés.',
    },
    none: 'Rien n’est encore parti de ce poste.',
    show: 'Voir ce qui est parti',
    hide: 'Masquer',
    send: 'Envoyer maintenant',
  },
  grain: {
    project: 'L’équipe {team} voit les totaux par projet : les tiens partent sans ton nom.',
    member: 'L’équipe {team} voit les totaux par membre : ses administrateurs voient tes totaux par jour, à ton nom.',
    memberUntold: 'L’équipe {team} voit les totaux par membre. Tes totaux restent anonymes jusqu’à ce que tu l’aies lu.',
  },
  told: {
    title: 'Ton équipe voit tes totaux par jour',
    body: 'Les administrateurs de l’équipe {team} voient désormais tes totaux par jour à ton nom : tokens, coût estimé, quota, total par ticket.',
    never: 'Jamais de prompt, de réponse ni de nom de fichier.',
    where: 'Ce qui est envoyé se voit dans Équipe › Coûts.',
    ok: 'J’ai compris',
    see: 'Voir ce qui remonte',
  },
  notice: {
    launchBody: '{text}. Le lancer quand même ?',
    launchStops: '{text} : l’équipe {team} a arrêté le pilote auto de ce projet. Lancer quand même ?',
    stopped: 'Pilote auto arrêté : {text}.',
  },
} as const satisfies Tree;
