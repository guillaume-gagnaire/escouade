// La boîte « À toi » (ESC-513, docs/INBOX.md § 5, § 10.2, § 11) : ce qu’Escouade y verse de lui-même, des vues sur
// ce qui attend déjà ailleurs, et le résumé de ses notifications.
export default {
  // La sorte d’une vue, en tête de sa ligne.
  kind: {
    permission: 'Autorisation',
    question: 'Question',
    plan: 'Plan',
    ticketReview: 'Ticket à valider',
    ticketBlocked: 'Ticket bloqué',
    decision: 'Décision proposée',
    docs: 'Docs à partager',
    review: 'Relecture',
    handoff: 'Agent passé',
    teamAccept: 'Ticket à accepter',
    scheduled: 'Tâche programmée à accepter',
    teamProposal: 'Proposition de l’Overseer d’équipe',
    connector: 'Réseau privé coupé',
    teamProject: 'Projet proposé à l’équipe',
    teamAdmission: 'Demande d’entrée',
    serverRecovery: 'Récupération demandée',
    serverEntry: 'Entrée bloquante',
  },
  /** Ce qu’une demande bloquante dit de son agent. */
  stopped: 'l’agent s’est arrêté',
  /** The tooltip of the box's tile: the views it counts besides the requests and the agents stopped. */
  tileViews: {
    one: '{count} autre chose à régler (ticket, décision, docs, relecture)',
    other: '{count} autres choses à régler (tickets, décisions, docs, relectures)',
  },
  /** Le titre d’une vue qui n’en a pas. */
  docsTitle: { one: '{count} fichier des docs à partager', other: '{count} fichiers des docs à partager' },
  planTitle: 'Approuver le plan',
  prTitle: '{word} #{number} · {title}',
  since: 'depuis {since}',
  until: 'jusqu’à {when}',
  partial: 'sans tous ses critères',
  conflict: 'conflit',
  /** A ticket of its own target (ESC-552), on its line. */
  to: 'vers {branch}',
  // Les gestes, ceux de la source.
  act: {
    allow: 'Autoriser',
    always: 'Toujours autoriser',
    deny: 'Refuser',
    answer: 'Répondre',
    inConversation: 'Répondre dans la conversation',
    approvePlan: 'Approuver le plan',
    approve: 'Valider',
    reject: 'Renvoyer à l’agent',
    rejectSend: 'Renvoyer',
    rejectLabel: 'Ce qu’il faut changer',
    rejectPlaceholder: 'Ce qui ne va pas, ce qu’il faut refaire…',
    resume: 'Reprendre',
    resolve: 'L’agent résout',
    dismiss: 'Annuler',
    retarget: 'Viser {branch}',
    accept: 'Accepter',
    share: 'Partager',
    openPr: 'Ouvrir la {word}',
    agent: 'Aller à l’agent',
    board: 'Voir dans le Kanban',
    test: '▶ Tester',
    take: 'Prendre',
    decline: 'Refuser',
    openNetwork: 'Voir le réseau privé',
    restrict: 'Restreindre l’accès…',
    letIn: 'Faire entrer',
    refuse: 'Refuser',
    team: 'Ouvrir l’équipe',
    grant: 'Accorder',
    removeEntry: 'Retirer l’entrée',
    leaveEntry: 'Laisser',
    server: 'Gérer le serveur',
  },
  denyLabel: 'Un mot pour l’agent (facultatif)',
  answerLabel: 'Ta réponse',
  /** « Plus tard » et ses heures (§ 8.4). */
  later: {
    button: 'Plus tard',
    back: 'Remettre dans la boîte',
    blocking: 'Ton agent s’est arrêté pour cette demande : elle attend ta réponse, elle ne se reporte pas.',
  },
  /** Sous les gestes d’une vue : ce qu’ils font. */
  note: {
    request: 'Ta réponse part à {agent}, comme depuis sa conversation.',
    ticket: 'Les mêmes gestes que sa carte du Kanban : valider le merge selon les réglages du projet.',
    decision: 'Acceptée, elle prend son numéro dans le registre des décisions.',
    docs: 'Partager publie les changements des docs.',
    review: 'La relecture se fait chez l’hébergeur : Escouade l’a lue dans la dernière liste des PR.',
    teamAccept: 'Texte de {name}. Accepté, le pilote auto peut le lancer avec tes comptes. Changé par un collègue, il revient ici.',
    scheduled:
      'L’agent {name} l’a programmée : elle ne lance aucun ticket avant ton accord. Acceptée, elle lance un agent à chaque échéance, avec tes comptes ; changée ensuite par un agent, elle revient ici.',
    handoff:
      'La branche {branch} arrive dans un worktree, avec le travail en cours. L’agent reprend ici, sur ton harness et ton compte, avec un dossier de passation.',
    /** A proposal of the team's Overseer (OE-3), by what it proposes: what « Accepter » does. */
    proposal: {
      entrust: 'Acceptée, le ticket t’est assigné ; ton pilote auto le prend s’il tourne. Refusée, rien ne bouge.',
      review: 'Acceptée, la machine de l’équipe relit ta branche poussée, sur ses propres comptes.',
      resume: 'Ton bail a expiré. Acceptée, la machine de l’équipe reprend le ticket, sur ses propres comptes.',
      setting:
        'L’Overseer ne signe aucun réglage. Accepter lui dit que tu l’as vue ; le réglage, tu le changes toi-même dans Réglages de l’équipe.',
    },
    serverRecovery: 'Accorde seulement si tu sais qui demande : compare le code de vive voix. Sans les 24 mots, l’accord n’ouvre rien.',
    serverEntry: 'Retirée, elle est effacée du serveur. Les administrateurs de l’équipe voient qu’elle a été retirée.',
    teamAdmission:
      'Compare ces six mots avec l’écran de l’invité, de vive voix, jamais par le message du lien. Les mêmes : fais-le entrer.',
    teamProject:
      'Acceptée, le projet entre dans {team} avec son Kanban ; le poste du membre fait le partage. Refusée, le membre lit ta raison.',
    connector: {
      one: 'Un projet en a besoin : ses agents n’atteignent rien de ce réseau tant que le connecteur ne revient pas, chez l’entreprise (sa machine, son service, sa sortie par le proxy). Cette ligne part quand il revient.',
      other:
        '{count} projets en ont besoin : leurs agents n’atteignent rien de ce réseau tant que le connecteur ne revient pas, chez l’entreprise (sa machine, son service, sa sortie par le proxy). Cette ligne part quand il revient.',
    },
  },
  /** What a team asks of who runs its server (MT-10). */
  serverRecoveryTitle: 'Récupérer l’équipe {team} sur {server}',
  serverEntryTitle: 'Retirer l’entrée {seq} de {team} sur {server}',
  recoveryCode: 'Code à comparer',
  /** A connector of a private network cut for more than 10 minutes (RP-5). */
  connectorTitle: 'Le réseau privé de {name} est coupé depuis {since}',
  /** An agent a teammate passes (TS-17). */
  handoffTitle: '{name} te passe {key} · {title}',
  /** A ticket assigned to the user with a teammate's text (ESC-645). */
  teamAcceptTitle: '{key} · {title} · texte de {name}',
  /** A proposal of the team's Overseer (OE-3). */
  proposalTitle: '{name} te propose {key} · {title}',
  proposalSettingTitle: '{name} propose · {title}',
  /** A request to enter a team (TU-6). */
  teamAdmissionTitle: 'Nouveau membre dans {team} · {role}',
  teamAdmissionDevice: 'Un de tes appareils demande à entrer dans {team}',
  /** A project a member proposes to the team (TU-3). */
  teamProjectTitle: '{name} propose « {title} »',
  teamProject: {
    someone: 'Un membre',
    address: 'Adresse',
    name: 'Nom',
    goes: 'Ce qui partira',
    tickets: { one: '{count} ticket', other: '{count} tickets' },
    pages: { one: 'la spec ({count} page)', other: 'la spec ({count} pages)' },
    decisions: { one: '{count} décision', other: '{count} décisions' },
    documents: { one: '{count} document', other: '{count} documents' },
    memories: { one: '{count} souvenir', other: '{count} souvenirs' },
    nothing: 'Le projet seul, sans ticket ni doc.',
    access: 'Qui y a accès',
    proposer: 'a proposé',
    you: 'Toi',
    admin: 'administrateur',
    restrictSend: 'Accepter pour eux',
    declineLabel: 'La raison, pour le membre (facultatif)',
  },
  /** A scheduled task an agent made or changed (ESC-647). */
  scheduledTitle: '{name} programme « {title} »',
  scheduled: {
    project: 'Projet',
    rhythm: 'Rythme',
    prompt: 'Consigne',
    criteria: 'Critères',
  },
  settled: 'Réglé ailleurs : la boîte s’est mise à jour.',
  /** Ce que l’Overseer recommande d’une demande qu’il te laisse (ESC-646) : jamais une réponse. */
  advice: {
    allow: 'L’Overseer te recommande d’autoriser',
    deny: 'L’Overseer te recommande de refuser',
    none: 'L’Overseer te laisse la réponse',
    note: 'C’est toi qui réponds : il n’accorde que des lectures dans le projet de l’agent.',
  },
  /** Ce que le chef d’escouade en a dit (ESC-557) : pris en charge, ou coché comme réglé. */
  mark: {
    group: 'Le chef s’en occupe',
    claimed: '{name} s’en occupe · {when}',
    settled: 'Réglé par {name} · {when}',
    settledLine: 'Réglé par {name} : {note}',
    note: '« {note} »',
    reopen: 'Remettre dans la boîte',
    claimedNote: 'Ça ne compte plus comme t’attendant. Tu peux toujours la régler toi-même.',
    settledNote: 'Elle est sortie de ta boîte ; elle y revient d’elle-même si sa source change encore.',
    confirmTitle: '{name} est en train de la vérifier',
    confirmBody: 'Sa note : « {note} ». La régler toi-même quand même ?',
  },
  /** Le réglage du résumé, dans Réglages › Notifications. */
  /** « Ce qui change » d’un ticket à valider (ESC-846) : le pourquoi, la réponse qui l’a tranché, les pages de la spec. */
  changes: {
    title: 'Ce qui change',
    why: 'Pourquoi',
    choice: 'Ton choix · « À toi » {id} · {date}',
    agent: 'Écrit par l’agent',
    criteria: 'Critères',
    met: 'atteint',
    unmet: 'pas atteint',
    noWhy: 'Pas encore de bilan de l’agent.',
    spec: 'La spec, mise à jour avec le code',
    specNone: 'Ce ticket ne change aucune page de la spec.',
    specLoading: 'Lecture du diff…',
    specError: 'Diff de la spec non lu : {error}',
    specNote:
      'La spec, ce sont les fichiers Markdown de .escouade/spec, lus et écrits par les agents : elle se relit ici, dans le diff du ticket.',
    open: 'Ouvrir le diff de {page}',
    pages: 'Pages de la spec changées',
    diffTitle: 'La spec dans {key}',
    done: 'Fait',
    notDone: 'Pas fait',
  },
  summary: {
    title: 'Boîte « À toi »',
    label: 'Résumé de la boîte « À toi »',
    labelDesc:
      'Jamais une alerte par demande : un résumé de ce que tes agents attendent de toi sans s’arrêter, ni carillon ni clignotement. Les demandes de permission et les questions gardent leurs notifications.',
    every30: 'Un résumé, toutes les 30 min au plus',
    hourly: 'Un résumé par heure',
    never: 'Jamais (le compteur seul)',
  },
} as const;
