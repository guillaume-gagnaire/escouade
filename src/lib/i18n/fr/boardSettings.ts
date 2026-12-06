import type { Tree } from '../types';

// The settings of the Kanban, and the sentences its header and cards build from them (`lib/board.ts`).
export default {
  // What the header says about the free places.
  places: {
    free: { one: '{count} place libre', other: '{count} places libres' },
    full: 'Toutes les places sont prises',
    quota: 'Quota atteint — reprise à {time}',
  },

  // Why no ticket starts: the autopilot is paused by the quota or by a usage limit.
  pause: {
    limit: "Pilote auto en pause : limite d'usage atteinte (reprise vers {time})",
    /** `{window}`: the window by its length, as `window` says it. */
    window: 'Pilote auto en pause : quota {window} à {pct} (reprise {when})',
    credits: 'Pilote auto en pause : crédits du mois à {pct} (reprise {when})',
    /** The day's budget of an account without a quota (OpenCode), reached: until midnight. */
    budget: 'Pilote auto en pause : budget du jour atteint ({pct}, reprise {when})',
  },

  // A window of the quota by its length, in the pause above.
  window: {
    week: 'hebdo',
    hours: 'de {n} h',
    days: 'de {n} jours',
  },

  // What validating a ticket does, in the header's button.
  summary: {
    merge: 'merge {strategy} → {target}',
    pr: 'PR → {target}',
    /** `{prefix}`: the project's « Préfixe des branches des tickets » (`ticket/`). */
    push: 'push {prefix}*',
    keep: "laisser en l'état",
  },

  // The button that validates a ticket, by what validating does.
  approve: {
    merge: 'Valider et merger',
    pr: 'Valider + PR',
    push: 'Valider et pousser',
    keep: 'Valider',
  },

  // When a ticket « À faire » starts.
  wait: {
    targetBranch: 'En attente de la branche cible',
    after: 'Après {keys}',
    pause: 'En attente : pilote auto en pause',
    redTarget: 'En attente : CI de la cible rouge',
    forced: 'Lancement demandé…',
    toAccept: 'À accepter : rien ne le lance avant',
    autopilotOff: 'Pilote auto désactivé',
    next: "Pris dès qu'une place se libère",
    place: "En attente d'une place ({busy}/{max})",
  },

  // What « Lancer » asks first on a ticket that waits for others.
  launchAnyway: {
    one: '{key} attend {keys}, pas encore terminé. Le lancer quand même ?',
    other: '{key} attend {keys}, pas encore terminés. Le lancer quand même ?',
  },

  cycle: '{dep} attend déjà {ticket} (directement ou non).',

  // The example of a generated commit message, in the settings.
  commit: {
    conventional: 'feat: limiter les tentatives de connexion [{key}]',
    plain: '{key} Limiter les tentatives de connexion',
  },

  // The tag of a ticket's agent in the sidebar and the overview.
  tag: {
    loop: '{key} · boucle {iteration}/{max}',
    review: '{key} · à tester',
  },

  // « 3 boucles · 0,42 $ » on a finished ticket.
  loops: { one: '{count} boucle · {cost}', other: '{count} boucles · {cost}' },

  // The Kanban tab of the project's settings.
  tab: {
    actionsTitle: 'Quand je valide un ticket « À tester »',
    actions: {
      merge: {
        label: 'Merger dans une branche',
        desc: "Fusionne le worktree de l'agent dans la branche cible, puis libère l'agent.",
      },
      pr: {
        label: 'Ouvrir une pull request',
        desc: 'Pousse {prefix}<clé>, ouvre sa PR vers la branche cible et la suit « En revue » jusqu’au merge.',
      },
      push: {
        label: 'Pousser la branche du ticket',
        desc: 'Commit et push sur {prefix}<clé>, sans merge ni PR.',
      },
      keep: {
        label: "Laisser en l'état",
        desc: 'Les modifications restent non commitées dans le worktree.',
      },
    },
    targetBranch: 'Branche cible',
    targetBranchChoose: 'Branche cible : {branch}. Choisir une autre branche',
    strategy: 'Stratégie',
    strategies: { merge: 'Merge commit', squash: 'Squash', rebase: 'Rebase' },
    draftPr: 'PR en brouillon',
    reviewers: 'Relecteurs',
    reviewersPlaceholder: 'ada, grace',
    labels: 'Étiquettes',
    labelsPlaceholder: 'escouade, à relire',
    replyThreads: 'Répondre sous les fils corrigés',
    replyThreadsDesc:
      '« Corrigé dans abc1234 » sous chaque fil donné à l’agent, une fois ses corrections poussées. Aucun fil n’est résolu par Escouade.',
    prUpdate: 'Mise à jour de la branche',
    prUpdates: { merge: 'Merge', rebase: 'Rebase' },
    prUpdateDesc: 'En conflit avec la cible : merge de la cible dans la branche, ou rebase poussé avec --force-with-lease.',

    beforeAfter: 'Avant et après',
    testCommand: 'Commande de tests',
    testCommandHint: 'lancée dans le worktree du ticket',
    testCommandPlaceholder: 'ex. npm test',
    testsFirst: 'Relancer les tests avant',
    testsFirstDesc: "Bloque l'action si un test échoue et renvoie le ticket à l'agent.",
    cleanup: "Supprimer le worktree d'un ticket terminé ou supprimé",
    cleanupDesc:
      "Après ses commandes de démontage, quelle que soit la validation. Un worktree avec des changements non commités ou des commits ni mergés ni poussés est gardé, et c'est dit. Mergée ou vide, sa branche part aussi ; poussée ou proposée en PR, elle reste.",
    commitMessage: 'Message de commit généré',
    onConflict: 'En cas de conflit',
    conflicts: { ask: 'Me demander', agent: "L'agent résout", abort: 'Annuler' },

    autopilot: 'Pilote auto',
    autoAssign: 'Attribuer les tickets automatiquement',
    autoAssignDesc: 'Un agent libre prend le prochain ticket « À faire »',

    redTargetPause: 'Pause quand la CI de la cible est rouge',
    redTargetPauseDesc:
      'Le pilote auto ne démarre aucun ticket tant que la CI de la branche cible est en échec. Un ticket lancé à la main part quand même.',
    reviewBeforeApprove: 'Relire avant de valider',
    reviewBeforeApproveDesc:
      '« Valider » demande une confirmation quand des fichiers du tour de l’agent ne sont pas relus dans l’éditeur. Ne bloque jamais ; le pilote auto et le serveur MCP n’en tiennent pas compte.',
    parallel: 'En parallèle',
    parallelDesc: 'Au-delà, les tickets « À faire » attendent une place libre',
    // ESC-620: up to 16 on a desktop, 64 on a server; the ceiling imposed, and beyond 6 what the machine holds.
    parallelRange: 'De 1 à {max}',
    parallelCeilingDevice: 'Plafond de {max}, imposé par la stratégie de ce poste',
    parallelCeilingTeam: 'Plafond de {max}, imposé par l’équipe {team}',
    parallelDesktop: 'ce poste',
    parallelServer: 'le serveur',
    parallelMachine: '{machine} ({cores} cœurs, {memory} Go)',
    parallelMachineCores: '{machine} ({cores} cœurs)',
    parallelWarn: {
      one: 'Au-delà de {above} : {machine} tient environ {count} agent qui compile et lance des tests (≈ {agent} Go chacun, mesuré sur le dépôt d’Escouade). Le quota du compte part aussi plus vite.',
      other:
        'Au-delà de {above} : {machine} tient environ {count} agents qui compilent et lancent des tests (≈ {agent} Go chacun, mesuré sur le dépôt d’Escouade). Le quota du compte part aussi plus vite.',
    },
    defaultModel: 'Par défaut ({model})',
    default: 'Par défaut',
    effort: 'Effort',
    mode: 'Mode',
  },
} as const satisfies Tree;
