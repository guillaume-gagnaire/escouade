import type { Tree } from '../types';

// The settings window and the settings of a project.
export default {
  // The pages of the window: their name and what they set (under the title, in the header).
  pages: {
    general: { label: 'Général', desc: 'Thème, zoom, langue, mises à jour et ce qui te concerne' },
    features: { label: 'Fonctionnalités', desc: 'Ce qu’Escouade te montre : chaque fonctionnalité s’allume ou se coupe en entier.' },
    servers: {
      label: 'Serveurs',
      desc: 'Les serveurs d’équipe et d’exécution que ce poste connaît.',
    },
    phone: {
      label: 'Téléphone',
      desc: 'L’accès depuis le téléphone : le tunnel WireGuard intégré, son port UDP, la box, l’adresse publique, Tailscale, les téléphones.',
    },
    devices: {
      label: 'Appareils',
      desc: 'Les appareils appairés au serveur de cet espace : les lister, en retirer un, créer un code pour un nouveau.',
    },
    network: {
      label: 'Réseau privé',
      desc: 'Les connecteurs qui ouvrent aux agents de ce serveur le réseau d’une entreprise : leur état, leur plafond, leur appairage et le journal de la porte.',
    },
    agents: {
      label: 'Agents',
      desc: 'Les nouveaux agents, leurs permissions, les textes rédigés, le remote control et le pilotage d’Escouade',
    },
    sshKeys: {
      label: 'Clés SSH',
      desc: 'Les clés SSH de la machine de l’espace, ses hôtes connus et sa config par hôte : pour git, sans terminal.',
    },
    accounts: {
      label: 'Comptes et harness',
      desc: 'Les harness de ce poste, leurs comptes, et ce qui se passe à la limite',
    },
    services: {
      label: 'Services connectés',
      desc: 'Hébergeurs de code et sources de tickets (Jira, Trello, GitHub, Linear, ClickUp, GitLab, Azure Boards)',
    },
    overseer: {
      label: 'Overseer',
      desc: 'L’agent qui pilote tous tes projets : son harness, son compte, son modèle et tes consignes',
    },
    voice: { label: 'Voix', desc: 'Dictée et conversation vocale, sur ta machine ou en ligne' },
    notifications: { label: 'Notifications', desc: 'Ce qui te prévient, et comment' },
    plugins: { label: 'Plugins', desc: 'Ce qu’ils ajoutent à Escouade, d’où ils viennent et ce qu’ils peuvent faire' },
    advanced: { label: 'Avancé', desc: 'Réseau, terminaux, pièces jointes, recherche par le sens et données locales' },
    about: { label: 'À propos', desc: 'Version, crédits et liens' },
    project: { label: 'Projet', desc: 'Ce projet seulement : son nom, sa tuile, son harness et son compte' },
    parts: {
      label: 'Parties du projet',
      desc: 'Ce que ce projet prend d’Escouade : sa mémoire partagée, son Kanban, son lancement et ses navigateurs',
    },
    git: { label: 'Git et worktrees', desc: 'Les worktrees de ses agents, leurs branches, leurs commits et ses dépôts' },
    launch: { label: 'Lancement', desc: 'Les commandes qui lancent ce projet, et où s’ouvrent ses pages' },
    board: { label: 'Kanban', desc: 'Les tickets validés, le pilote auto, les agents des tickets et le workflow' },
    tickets: { label: 'Tickets importés', desc: 'Les sources liées à ce projet et la correspondance de leurs statuts' },
    projectPlugins: {
      label: 'Plugins',
      desc: 'Ce que les plugins actifs dans ce projet te demandent pour lui. Les autres réglages d’un plugin sont dans sa page.',
    },
    team: { label: 'Équipe', desc: 'Le Kanban partagé, les réglages partagés (.escouade.yml) et la mémoire partagée' },
    projectNetwork: {
      label: 'Réseau privé',
      desc: 'Les hôtes du réseau d’une entreprise que ce projet atteint, dans le plafond de chaque connecteur',
    },
    privacy: { label: 'Confidentialité', desc: 'Ce que ce projet garde pour lui : ses fichiers, ses comptes, ses plugins' },
    allProjects: { label: 'Tous les projets', desc: 'Ce que reçoit un nouveau projet, le fetch automatique et les projets fermés' },
  },

  // The bar of the window: the search (R8), Escouade's pages, the projects with the one chosen unfolded on its pages.
  nav: {
    search: 'Rechercher un réglage',
    projects: 'Projets',
    results: 'Réglages trouvés',
    none: 'Aucun réglage ne répond à « {query} »',
    inAdvanced: '{page} › Avancé',
    // The amber dot of a page that has a problem: its reason, in the tooltip.
    alerts: {
      noAccount: '{harness} n’a aucun compte : aucun agent ni ticket n’y démarre',
      projectNoAccount: 'Aucun compte {harness} ne sert ce projet : ses agents et ses tickets ne démarrent pas',
      unread: 'Jeton illisible dans le trousseau · {label}',
      sourcePaused: 'Source {service} « {name} » en pause : son compte est déconnecté',
      plugin: '{name} : {state}',
    },
  },

  // « Avancé » at the foot of a page: folded, it names what it hides.
  fold: {
    advanced: 'Avancé',
  },

  // The groups of Escouade's pages (PROPOSITION.md §2) that no tab of the 2.0 window had.
  groups: {
    appearance: 'Apparence',
    updates: 'Mises à jour',
    you: 'Toi',
    newAgents: 'Nouveaux agents',
    remote: 'Remote control',
    pilot: 'Piloter Escouade',
    network: 'Réseau',
    terminals: 'Terminaux',
    localData: 'Données locales',
  },

  // The window itself.
  modal: {
    noProject: 'Aucun projet ouvert.',
  },

  // What cannot be saved as typed, said on its row (ESC-380): what was saved before stays.
  problem: {
    projectName: 'Un projet garde un nom : « {name} » reste enregistré.',
    command:
      'Chaque commande demande un nom et une ligne de commande : les commandes enregistrées restent celles d’avant tant qu’il en manque.',
    /** `{value}`: the number saved, which stays. */
    number: 'Un nombre entier, 0 ou plus : {value} reste enregistré.',
  },

  // « Remplir automatiquement »: what is said when Claude has read the project.
  suggest: {
    nothing: "Claude n'a trouvé aucune commande à lancer pour ce projet.",
    proposed: {
      one: '1 commande proposée : relis-la avant de remplacer les commandes.',
      other: '{count} commandes proposées : relis-les avant de remplacer les commandes.',
    },
    /** One command was left out, for what it would hide. */
    proposedLeftOne: {
      one: '1 commande proposée, 1 écartée (caractères invisibles ou trop longue) : relis-la avant de remplacer les commandes.',
      other: '{count} commandes proposées, 1 écartée (caractères invisibles ou trop longue) : relis-les avant de remplacer les commandes.',
    },
    /** Several were left out: `refused` of them. */
    proposedLeftMany: {
      one: '1 commande proposée, {refused} écartées (caractères invisibles ou trop longues) : relis-la avant de remplacer les commandes.',
      other:
        '{count} commandes proposées, {refused} écartées (caractères invisibles ou trop longues) : relis-les avant de remplacer les commandes.',
    },
  },

  // A shell, and what is asked of a folder, in a project's commands.
  fields: {
    shell: 'Shell',
    /** A shell the draft names that this machine does not have: « bash (introuvable) ». */
    shellNotFound: '{name} (introuvable)',
    subfolder: 'Sous-dossier',
    addCommand: '+ Ajouter une commande',
    /** In Réglages › Projets › Lancement, after the icon « + ». */
    addLaunch: 'Ajouter une commande',
  },

  // The « Application » tab.
  app: {
    display: 'Affichage',
    theme: 'Thème',
    themeDesc: 'Système suit le thème de Windows, macOS ou Linux, et ses changements. Appliqué tout de suite, barre de titre comprise.',
    themeSystem: 'Système',
    themeLight: 'Clair',
    themeDark: 'Sombre',
    // « Couleurs » (PLG-7): Escouade's, or a plugin's theme.
    colors: 'Couleurs',
    colorsDesc:
      'Celles d’Escouade, ou celles d’un thème apporté par un plugin, en clair comme en sombre. Ce qu’un thème ne donne pas garde la couleur d’Escouade.',
    colorsEscouade: 'Escouade',
    colorsNone: 'Aucun thème installé. Un plugin peut en apporter un : ses couleurs et sa palette de projets.',
    colorsFind: 'Voir les thèmes',
    colorsGone: 'Le thème choisi n’est plus là : son plugin ({plugin}) est désactivé ou désinstallé. Escouade a repris ses couleurs.',
    colorsDropped: {
      one: 'Une valeur de ce thème est écartée : ce n’est pas un jeton ou une couleur permise.',
      other: '{count} valeurs de ce thème sont écartées : ce ne sont pas des jetons ou des couleurs permises.',
    },
    zoom: 'Zoom de l’interface',
    zoomDesc:
      'Le texte, les espacements et les icônes de toute l’application grandissent ensemble, terminaux et éditeur compris. Appliqué et enregistré tout de suite.',
    /** The shortcuts of the zoom, as written on this system. */
    zoomKeys: 'Aussi au clavier : {in} pour agrandir, {out} pour réduire, {reset} pour revenir à 100 %.',
    zoomTooBig: 'Trop grand pour la taille de la fenêtre',
    /** The zoom chosen is too big for the window as it is now. */
    zoomHeld: 'La fenêtre est trop petite pour {zoom} : l’interface est à {shown} tant qu’elle ne grandit pas.',
    /** A step of the zoom: « 125 % ». */
    percent: '{n} %',
    terminalFontSize: 'Taille du texte des terminaux',
    editorFontSize: 'Taille du texte de l’éditeur',
    fontSizeHint: 'en pixels, {n} par défaut',
    fontSizeDesc: 'De 9 à 24, avant le zoom de l’interface, qui s’y ajoute.',
    language: 'Langue',
    uiLanguage: 'Langue de l’interface',
    /** The system's language, named in the interface's: « Système (Français) ». */
    system: 'Système ({lang})',
    claudeLanguage: 'Langue des textes rédigés par les agents',
    sameAsUi: 'Comme l’interface (par défaut)',
    claudeLanguageHelp:
      'Messages de commit et descriptions de pull request proposés, commentaires publiés dans Jira, Trello, GitHub, Linear, ClickUp, GitLab et Azure Boards, consignes données aux agents (par défaut, le message de commit proposé reprend la langue des derniers commits du dépôt).',
    /** A language named in the interface's (the choices name each in itself: `LANG_NAMES`). */
    langName: { fr: 'Français', en: 'Anglais' },
    /** « Modèle des textes rédigés »: the harness the texts written by a model go to, among those found. */
    writing: 'Textes rédigés',
    writer: 'Modèle des textes rédigés',
    writerHelp:
      'Nom donné à un nouvel agent, messages de commit et descriptions de pull request proposés, commandes du worktree remplies automatiquement. Seuls les harness utilisables sont proposés : programme installé, plugin actif et au moins un compte.',
    /** For a harness whose models are those of the providers connected to it (OpenCode). */
    writerModel: 'Modèle',
    writerModelHelp:
      'Un modèle des fournisseurs connectés à OpenCode, toujours donné : sans lui, OpenCode en choisirait un lui-même. Sans aucun modèle, pas de texte rédigé.',
    writerModelDefault: 'Par défaut ({model})',
    writerModelNone: 'Par défaut (lu au premier texte)',
  },

  // The « Harness » tab (Claude Code, Codex, Copilot CLI, Cursor CLI, OpenCode: « Harness » in French too).
  /** The harness already chosen in a menu « Harness » that cannot be used any more, and why (ESC-391). */
  /** A part of the settings that no installed plugin brings anything to (ESC-407): one line, and the way to Plugins. */
  noPlugin: {
    open: 'Ouvrir Réglages › Plugins',
    harnesses: 'Aucun harness installé : un harness s’installe avec son plugin.',
    forges: 'Aucun hébergeur de code installé : un hébergeur s’installe avec son plugin.',
    sources: 'Aucune source de tickets installée : une source s’installe avec son plugin.',
    voice: 'Aucun service de voix en ligne installé : un service s’installe avec son plugin.',
  },
  engineWhy: {
    notFound: '{name} (programme introuvable)',
    pluginOff: '{name} (plugin coupé)',
    noAccount: '{name} (aucun compte)',
    projectOff: '{name} (coupé pour ce projet)',
    thirdParty: '{name} (plugin tiers : un projet privé existe)',
  },
  /** Réglages › Agents › Permissions, and the question of the first start (SEC-09). */
  permissions: {
    title: 'Permissions',
    agentMode: 'Mode par défaut des agents',
    agentModeDesc: 'Le mode des nouveaux agents d’un compte qui n’en dit pas. Les agents et les tickets en cours gardent le leur.',
    allowBypass: 'Autoriser le mode Bypass',
    allowBypassDesc:
      'En mode Bypass, le harness n’attend aucune permission : il lit, écrit et lance des commandes sans rien te montrer, y compris ce qu’un contenu piégé lui ferait faire. Éteint, aucun agent n’y passe et Claude Code ne reçoit pas --allow-dangerously-skip-permissions. À réserver à une machine ou un conteneur jetable.',
    firstTitle: 'Comment tes agents demandent-ils ?',
    firstBody: 'Le mode de permission des nouveaux agents. Tu le changeras agent par agent, et dans Réglages › Agents.',
    recommended: 'Recommandé',
    choose: 'Choisir',
    first: {
      acceptEdits:
        'Les modifications dans le dossier de l’agent passent sans demander (elles restent dans son worktree, visibles dans son diff) ; chaque commande demande ton accord. Le plus prudent qui laisse un ticket avancer.',
      default: 'Chaque action sensible demande ton accord, modifications comprises : un ticket s’arrête à chaque fichier.',
      plan: 'L’agent analyse et propose un plan, sans rien modifier ni lancer, jusqu’à ce que tu l’approuves.',
      auto: 'Un classifieur approuve ce qu’il juge sûr, commandes comprises, et ne demande que pour le reste.',
    },
  },

  claude: {
    /** The models of a harness that lists those of its providers (OpenCode). */
    models: {
      label: 'Modèles',
      desc: 'Ceux des fournisseurs connectés à {engine}. Les favoris (★) viennent en premier dans le menu du composer, puis les autres par fournisseur.',
      search: 'Rechercher un modèle',
      none: 'Aucun modèle lu pour l’instant : ils le sont au premier agent de ce harness.',
    },
    /** A harness not found on this machine. */
    states: {
      absent: 'Introuvable',
      /** A harness an agent or an account names that this version does not have (a later version's, a plugin's gone, INT-3). */
      missing: '{id} (harness absent)',
      /** Beside its name, before its version (2.0 design): « Prêt · 2.1.301 ». */
      ready: 'Prêt',
      notConnected: 'Aucun compte',
      tooOld: 'Trop ancienne',
      unsupported: 'Non prise en charge',
    },
    /** The group of what holds for every harness, after each one's. */
    allHarnesses: 'Tous les harness',
    allHarnessesNote:
      'Le modèle, l’effort et le mode des nouveaux agents se règlent compte par compte, dans Réglages › Comptes et harness, où chaque compte se connecte.',
    /** Under « Remote control pour tous les agents », in the group of the harness that has it. */
    remoteOnly: '{harness} seulement : les autres harness n’ont pas de remote control.',
    install: 'Installation',
    installDesc: 'Introuvable sur ce poste : installe-le avec cette commande, puis indique son chemin ici s’il n’est pas dans le PATH.',
    /** In a server's space (ESC-733): the command is the server's system's, run on it. */
    installDescServer:
      'Introuvable sur {machine} : « Installer » y lance cette commande, ou lance-la toi-même dans un terminal du serveur.',
    /** « Installer » of a harness not found (ESC-733). */
    installRun: {
      button: 'Installer',
      buttonLabel: 'Installer {harness}',
      title: 'Installer {harness} sur {machine} ?',
      runs: 'Escouade lance cette commande sur {machine}, dans le dossier personnel du compte qui le fait tourner (jamais root) :',
      fromEscouade: 'Commande donnée par le plugin {plugin}, publié par Escouade.',
      fromEscouadeNoId: 'Commande donnée par son plugin, publié par Escouade.',
      journal: 'Le geste est écrit dans le journal des installations de {machine}.',
      confirm: 'Installer',
      running: 'Installation de {harness} en cours…',
      output: 'Sortie de l’installation de {harness}',
      done: 'Installé. Escouade a relu le harness.',
      doneFound: 'Installé : {harness} {version}, {path}.',
      doneNotFound:
        'La commande a fini sans erreur, mais {harness} reste introuvable : son dossier n’est peut-être pas dans le PATH. Indique son chemin, ou relance Escouade.',
      failed: 'L’installation a échoué (code {code}) : voir sa sortie.',
      failedNoCode: 'L’installation a échoué : {error}',
      thisComputer: 'ce poste',
      theServer: 'le serveur',
    },
    executable: 'Exécutable',
    path: "Chemin de l'exécutable",
    pathHint: 'vide = détection automatique',
    pathFound: 'claude (trouvé dans le PATH)',
    pathMissing: 'introuvable — indique le chemin de claude.exe',
    /** Under the path: where its `claude` is. */
    located: 'Trouvé : {path}',
    locatedWsl: 'Trouvé dans WSL ({distro}) : {path}',
    nat: 'Le réseau de WSL est en NAT : le serveur MCP d’Escouade et le suivi de la vue Claude Code ne joignent pas l’app. Passe-le en mode miroir (networkingMode=mirrored sous [wsl2] dans %UserProfile%\\.wslconfig), puis lance wsl --shutdown.',
    notLocated:
      'Introuvable. Indique le chemin de claude.exe, ou de Claude Code installé dans WSL : ~/.local/bin/claude, /home/<utilisateur>/…, ou \\\\wsl.localhost\\<distribution>\\….',
    notLocatedHere: 'Introuvable. Indique le chemin de claude.',
    /** Another harness than Claude Code: its path is not set in this tab. */
    notLocatedOther: 'Introuvable.',
    /** The version found of the saved path, alone: no word of the tested versions (ESC-159). */
    version: 'Version',
    versionUnknown: 'Version inconnue : claude ne l’a pas donnée.',
    versionNotConnected: 'Aucun compte connecté : connecte l’un de ses comptes ci-dessous, ou ajoutes-en un.',
    processes: 'Processus',
    autoResume: 'Reprise automatique après la limite d’usage',
    autoResumeDesc: '« continue » envoyé une fois le quota réinitialisé',
    idleStop: 'Arrêter les processus des agents inactifs après',
    idleStopHint: 'minutes, 0 = jamais',
    idleStopLabel: 'Arrêter les processus des agents inactifs après (minutes)',
    agentsMcp: 'Serveurs MCP des agents',
    agentsMcpDesc:
      'Seulement Escouade : Claude Code ne charge que le serveur d’Escouade (--strict-mcp-config), ni ceux de ta configuration, ni le .mcp.json du projet, ni les connecteurs de ton compte claude.ai. Chaque agent pèse moins. Les autres harness gardent leur configuration. Vaut au prochain lancement de chaque agent.',
    agentsMcpAll: 'Tous les miens',
    agentsMcpEscouade: 'Seulement Escouade',
    midTurnDelay: 'Délai avant l’envoi pendant un tour',
    midTurnDelayDesc:
      'Un message envoyé pendant qu’un agent travaille attend ce délai : tu peux le modifier ou l’annuler d’ici là. Cursor et OpenCode le gardent jusqu’à la fin du tour, quel que soit ce réglage.',
    midTurnDelayOff: 'Désactivé',
    /** `{s}`: seconds. */
    midTurnDelaySecs: '{s} s',
    terminalView: 'Vue des nouveaux agents',
    terminalViewDesc:
      'Escouade : la conversation d’Escouade. Terminal du harness : l’interface du harness elle-même (celle de Claude Code…), dans un terminal. Chaque agent change de vue depuis son en-tête ; les agents de ticket, et ceux d’un harness sans vue terminal, restent dans la vue d’Escouade.',
    terminalViewEscouade: 'Escouade',
    terminalViewHarness: 'Terminal du harness',
    /** Escouade's update of Claude Code (ESC-133). */
    selfUpdate: 'Mettre à jour Claude Code automatiquement',
    selfUpdateDesc:
      'Escouade lance claude update à son démarrage puis chaque jour, à part de ses agents. Les process de Claude Code qu’il lance ne se mettent plus à jour seuls : leur arrêt pouvait couper une installation à mi-chemin.',
    selfUpdateStates: {
      waiting: 'Pas encore lancée depuis le démarrage d’Escouade.',
      running: 'Mise à jour en cours…',
      upToDate: 'À jour ({version}).',
      upToDateNoVersion: 'À jour.',
      updated: 'Mis à jour en {version} (depuis la {from}).',
      failed: 'Échec de la mise à jour : {line}',
      off: 'Coupée : Claude Code n’est plus mis à jour, ni par Escouade ni par lui-même. Lance claude update de temps en temps.',
      userOff: 'Coupée dans Claude Code lui-même ({line}) : Escouade ne le met pas à jour non plus.',
    },
    resumeAfterCrash: 'Reprendre les agents coupés par un arrêt brutal',
    resumeAfterCrashDesc:
      'Après un plantage, une coupure de courant ou un arrêt forcé d’Escouade, chaque agent qui travaillait repart seul au lancement, un à la fois, et apprend ce qui a été perdu. Éteint, l’annonce propose « Reprendre ».',
    todoTools: 'Les agents tiennent une liste de tâches',
    todoToolsDesc:
      'Donne aux agents l’outil de liste de tâches de Claude Code : s’ils la tiennent, Escouade montre leur avancée dans le bandeau « Plan » (le modèle n’est pas obligé de s’en servir). S’applique aux agents lancés ensuite.',
    attachments: 'Pièces jointes',
    attachmentsNote:
      'Les images, les PDF et les textes dans leurs limites partent dans le message. Tout autre fichier, ou un fichier trop gros pour le message, est joint par son chemin : l’agent le lit avec ses outils.',
    attachMax: 'Taille maximale d’un fichier joint',
    attachMaxHint: 'Mo, 0 = aucune limite',
    attachMaxLabel: 'Taille maximale d’un fichier joint (Mo)',
    attachWarn: 'Avertir au-delà de',
    attachWarnHint: 'Mo, 0 = jamais',
    attachWarnLabel: 'Avertir pour un fichier joint de plus de (Mo)',
    attachOrigin: 'Joindre le fichier d’origine',
    attachOriginDesc:
      'Un fichier déposé est joint là où il est, sans copie : l’agent le lit à son emplacement. Désactivé, Escouade en garde toujours une copie. Les tickets et la vue Claude Code copient toujours.',
    attachBigText: 'Texte de plus de 256 Ko',
    attachBigTextDesc: 'Un fichier texte trop gros pour le message est joint par son chemin, ou refusé.',
    attachBigTextPath: 'Joint par son chemin',
    attachBigTextRefuse: 'Refusé',
    attachKeep: 'Purger les copies après',
    attachKeepHint: 'jours, 0 = tant que leur propriétaire existe',
    attachKeepLabel: 'Purger les copies après (jours)',
    /** A harness that does not tell what its turns cost (Codex): Escouade estimates it. */
    cost: 'Coût',
    costEstimated:
      'Estimé d’après les tokens et les tarifs publics : {engine} ne donne pas le coût de ses tours. Il est écrit « ≈ » partout.',
    /** What it cannot do, beside: joined by « · », the first one capitalised. */
    costNoPdf: 'pas de PDF joint',
    costNoBackground: 'pas de tâches de fond',
    /** The group of the remote control of every agent, after the MCP server’s. */
    remoteTitle: 'Remote control',
    remoteAll: 'Remote control pour tous les agents',
    remoteKeepMax: 'Process gardés au plus',
    remoteKeepMaxDesc:
      'Process d’agents non actifs que le remote control garde lancés. Au-delà, les moins récemment actifs s’arrêtent : leur session distante reste, et revient à leur prochain message.',
    remoteKeepMaxLabel: 'Process gardés au plus par le remote control',
    remoteKeepMaxHint: 'process',
    remoteAllDesc:
      'Chaque agent de chaque projet, existant ou nouveau (agents des tickets compris), est accessible depuis claude.ai et l’app Claude. Escouade lance le process claude des agents actifs ; un agent terminé ou inactif garde sa session distante, qu’il retrouve à son prochain message. La session apparaît sur claude.ai sous le nom « projet · agent » (pour un agent de ticket, son nom vient du ticket). En vue Claude Code, une interface déjà ouverte ne le prend qu’à son prochain lancement. Pour mettre un agent à part : clic droit, « Désactiver le remote control ».',
  },

  // The « Notifications » tab.
  notifications: {
    notifyFor: 'Me prévenir pour',
    /** Under the types of notification; the system names the place the app shows in (the Dock, the taskbar). */
    noteMac: 'Désactivé : ni notification système ni carillon pour ce type ; l’onglet, la carte et le Dock signalent toujours l’agent.',
    noteOther:
      'Désactivé : ni notification système ni carillon pour ce type ; l’onglet, la carte et la barre des tâches signalent toujours l’agent.',
    questions: 'Questions et autorisations',
    done: 'Tâches terminées',
    errors: 'Erreurs',
    tickets: 'Tickets (prêt à tester, bloqué)',
    /** The news of the code hosts, one by one (ESC-68): read from what Escouade follows, nothing more. */
    hosts: 'Pull requests et déploiements',
    hostsNote:
      'Escouade les signale quand elle relit ce qu’elle suit : les PR des tickets en revue, celles de l’agent affiché, celles du projet tant que leur vue ou la vue d’ensemble est ouverte. Un type désactivé ne dit plus rien.',
    prCiFailed: 'CI en échec',
    prChanges: 'Changements demandés',
    prApproved: 'PR approuvée',
    prMerged: 'PR mergée',
    prConflict: 'Conflit',
    prReview: 'Relecture demandée',
    deployOk: 'Déploiement en production réussi',
    deployFailed: 'Déploiement en échec',
    channels: 'Canaux',
    /** `os`: « macOS » or « Windows ». */
    system: "Notifications {os} quand l'app n'est pas au premier plan",
    /** Its name in the register (« Avancé », the search). */
    systemName: 'Notifications du système',
    systemLabel: 'Notifications système',
    sound: 'Son',
    soundOn: 'Son activé',
    soundOnDesc: 'Question d’un agent, fin de tour',
    soundTest: 'Tester le son',
    soundTestButton: 'Tester le son',
  },

  // The « Terminaux » tab.
  terminals: {
    paths: 'Chemins',
    detected: 'Détectés : {list}',
    none: 'aucun',
    auto: 'vide = auto',
    wsl: 'Distribution WSL',
    wslHint: 'vide = distribution par défaut',
  },

  // The « Réseau » tab.
  network: {
    proxy: 'Proxy',
    proxyNote:
      "Le proxy est transmis aux processus Claude Code, à la lecture des quotas, aux intégrations et aux mises à jour. Il s'applique aux agents au prochain (re)démarrage de leur processus.",
    proxyUrl: 'Proxy HTTP(S)',
    proxyUrlHint: 'ex. http://utilisateur:motdepasse@proxy:3128',
    proxyUrlNone: 'aucun',
    /** Under the address: where its password went (SEC-10). */
    proxyPasswordNote:
      'Le mot de passe de l’adresse est gardé dans le trousseau du système, jamais dans les réglages : l’adresse s’affiche sans lui. Pour le changer, écris l’adresse avec le nouveau.',
    neverDirect: 'Ne jamais sortir sans le proxy',
    neverDirectDesc:
      'Allumé d’office avec un proxy. Si le proxy ne répond pas, une mise à jour ou un téléchargement échoue avec sa raison au lieu de partir en connexion directe.',
    neverDirectNoProxy: 'Sans proxy configuré, rien à imposer : toutes les connexions sont directes.',
    exclusions: 'Exclusions',
    exclusionsHint: 'NO_PROXY, séparées par des virgules',
    proxyTerminals: 'Appliquer aussi le proxy aux terminaux intégrés',
    offline: 'Mode hors ligne',
    offlineDesc:
      "Escouade ne contacte plus de lui-même ni les mises à jour, ni le store, ni la liste de révocation, ni les statistiques. Ce que vous demandez d'un geste (installer un plugin, afficher une image) et le travail des agents ne changent pas.",
    offlineImposed: 'Imposé par la stratégie de ce poste.',
    certificates: 'Certificats',
    certificatesNote:
      "Escouade fait confiance aux certificats reconnus, à ceux installés sur ce système et à ceux du fichier d'autorités. Les agents reçoivent ce fichier au prochain démarrage de leur processus.",
    extraCa: 'Autorités de certification supplémentaires',
    extraCaDesc:
      "Avec Zscaler ou un proxy d'entreprise : choisis son certificat racine (un fichier .pem). Escouade, ses plugins et ses agents lui font confiance en plus du magasin du système.",
    extraCaHint: 'chemin d’un fichier .pem',
    extraCaChoose: 'Choisir…',
    extraCaClear: 'Retirer',
    extraCaTitle: 'Certificat racine du proxy',
    extraCaFilter: 'Certificats PEM',
    extraCaCount: { one: '1 certificat lu', other: '{count} certificats lus' },
    insecureTls: 'Ignorer la vérification des certificats TLS',
    insecureTlsDesc:
      "Seulement pour les connexions qui passent par le proxy ci-dessus ; sans proxy, elle n'a aucun effet. Une connexion interceptée, jetons compris, ne serait plus détectée : préfère le fichier d'autorités.",
    insecureBanner: 'Certificats TLS non vérifiés par le proxy {proxy} : une interception, jetons compris, passerait inaperçue.',
    insecureBannerNoProxy: '« Ignorer la vérification des certificats TLS » est cochée, sans proxy : elle n’a pas d’effet.',
    insecureBannerAction: 'Choisir le certificat racine',
  },

  // The « À propos » tab.
  about: {
    /** A download of an update that failed, kept in sight while it lasts. */
    updateTrouble: 'Mise à jour {version}',
    updateTroubleDesc: 'Téléchargement impossible : {error}',
    /** An update found, by « Rechercher une mise à jour » or the automatic check (ESC-250): downloading, then ready. */
    updateFound: 'Escouade {version} disponible',
    updateDownloading: 'Téléchargement…',
    updateReady: 'Escouade {version} prête',
    updateReadyDesc: 'Elle s’installe au redémarrage d’Escouade.',
    /** What a screen reader hears of it as it comes. */
    updateFoundLive: 'Escouade {version} disponible : téléchargement…',
    updateReadyLive: 'Escouade {version} prête : redémarre pour l’installer.',
    seeNotes: 'Voir les nouveautés',
    hideNotes: 'Masquer les nouveautés',
    credits: 'Crédits et licences',
    creditsDesc: 'Piper, eSpeak NG, ONNX Runtime, whisper.cpp, tokensave, et la licence et le crédit de chaque voix',
    creditsOpen: 'Ouvrir',
    /** `{list}`: the harnesses found, by name. */
    enginesFound: 'Harness détectés : {list}',
    noEngine: 'Aucun harness trouvé',
    checking: 'Recherche…',
    check: 'Rechercher une mise à jour',
    noUpdate: 'Aucune mise à jour disponible.',
    autoUpdate: 'Installer les mises à jour automatiquement',
    autoUpdateDesc: 'Escouade redémarre d’elle-même quand aucun agent ne travaille et que tout est enregistré.',
    /** ESC-374: saved at once, and a check follows when it is switched on. */
    betaUpdates: 'Recevoir les versions bêta',
    betaUpdatesDesc:
      'Les bêtas arrivent avant tout le monde et peuvent avoir des défauts. Décochée, Escouade reste sur sa bêta jusqu’à la version stable qui la suit.',
    localData: 'Données locales',
    telemetry: 'Statistiques d’usage',
    telemetryDesc:
      'Les fonctionnalités utilisées, la version d’Escouade et le système, sous un identifiant tiré au hasard : rien qui t’identifie, ni tes projets ni ton code.',
    telemetryMore: 'En détail',
    site: 'Site web',
    siteDesc: 'escouade.dev : la documentation, les nouveautés et la feuille de route',
    siteOpen: 'Ouvrir',
    siteOpenLabel: 'Ouvrir le site',
    discord: 'Discord',
    discordDesc: 'Poser une question, signaler un problème, suivre ce qui arrive',
    discordJoin: 'Rejoindre',
    discordJoinLabel: 'Rejoindre le Discord',
    support: 'Soutenir Escouade',
    supportDesc: 'Escouade est gratuite et open source : un café aide à la faire avancer',
    supportOpen: 'Offrir un café',
  },

  // The « Projets » tab: one project's own settings.
  project: {
    pluginFields: 'Profils et réglages des plugins pour ce projet',
    pluginFieldsDesc: 'Ce que les plugins actifs dans ce projet te demandent pour lui : un profil, une route, un salon.',
    identity: 'Identité',
    nameLabel: 'Nom du projet',
    engine: 'Harness par défaut',
    colorDesc: 'Elle teinte toute la fenêtre quand le projet est ouvert.',
    engineDesc: 'Celui des nouveaux agents et des tickets du projet, sauf s’ils en choisissent un autre.',
    colorN: 'Couleur {n}',
    /** ESC-167: what the project's tile on the rail shows. */
    lettersLabel: 'Lettres de la tuile',
    lettersDesc: 'Une à trois lettres ou chiffres, ou un emoji. Vide : les initiales du nom.',
    logoLabel: 'Logo',
    logoDesc: 'PNG, JPEG, WebP, SVG ou ICO, 1 Mo au plus. Il remplace les lettres ; Escouade en garde une copie.',
    logoChoose: 'Choisir une image…',
    logoRemove: 'Retirer',
    /** « Libellé sous la tuile » (ESC-168). */
    labelLabel: 'Libellé sous la tuile',
    labelDesc:
      'Le nom du projet, ou un texte plus court (12 caractères au plus). Élargie, la barre le montre à droite de la tuile, allumé ou non.',
    labelText: 'Texte du libellé',
    logoTitle: 'Logo du projet',
    logoFilter: 'Images',
    tilePreview: 'Tuile du projet',
    /** The group of the remote control of the project’s agents, after its identity. */
    remoteTitle: 'Remote control',
    remote: 'Remote control pour les agents de ce projet',
    remoteDesc:
      'Chaque agent de ce projet, existant ou nouveau (agents des tickets compris), est accessible depuis claude.ai et l’app Claude. Escouade lance le process claude des agents actifs ; un agent terminé ou inactif garde sa session distante, qu’il retrouve à son prochain message. La session apparaît sur claude.ai sous le nom « projet · agent » (pour un agent de ticket, son nom vient du ticket). En vue Claude Code, une interface déjà ouverte ne le prend qu’à son prochain lancement. Pour mettre un agent à part : clic droit, « Désactiver le remote control ».',
    /** Under the switch, shown on and disabled: the setting for all agents covers the project already. */
    remoteGlobal: 'Activé pour tous les projets dans Réglages › Agents',
    private: 'Projet privé',
    privateDesc:
      'Les agents des autres projets ne le voient pas par le serveur MCP d’Escouade : ni dans les listes, ni par son nom, ses tickets ou ses agents. Les siens ne voient que lui. Toi, Claude hors Escouade et les vues de l’app voyez tout.',
    /**
     * Under « Projet privé » on Windows (SEC-08, revised by WB-6): where the barrier applies (the core says it), what it
     * closes and what stays a guard; else, as before it, a fence that is an instruction.
     */
    privateWindows:
      'Sous Windows, les agents des harness d’Escouade tournent derrière une barrière du système : Windows refuse à toutes leurs commandes les dossiers des autres projets. Seul ce qui reste un garde-fou (les fichiers qu’un harness tient lui-même pour tous les projets) est une consigne qu’une commande peut contourner. Pour séparer deux clients, un compte Windows par client reste une séparation de plus : le presse-papiers, le réseau et les fenêtres restent communs à un même compte.',
    privateWindowsGuard:
      'Sous Windows, la clôture d’un agent est une consigne donnée à son harness, pas un cloisonnement du système : une commande peut la contourner. Pour séparer deux clients, un compte Windows par client.',
    /** W8 (WB-6): said once, when « Projet privé » is switched on under Windows, without a consent of its own. */
    barrierOn:
      'Sous Windows, Escouade pose sur les dossiers des projets une règle de refus pour les agents des autres projets, et une étiquette d’intégrité basse là où ses agents écrivent.',
    /** The pose of that rule, as it goes (a big folder: a repository and its node_modules). */
    barrierPosing: 'Pose de la règle : {done} sur {total} éléments',
    barrierPosingStart: 'Pose de la règle…',
    barrierPosed: 'Règle posée.',
    /** Why the barrier can’t hold (W3): the core’s words, with the gesture. */
    barrierRefused: 'La barrière ne tient pas pour ce projet. {why}',
    /** Under « Projet privé » (SEC-02, ESC-590): a third party’s harness is not launched there. */
    privateThirdParty:
      'Un harness d’un plugin tiers ne peut pas garantir la clôture d’un projet privé : tant qu’il en existe un sur ce poste, il n’est lancé dans aucun projet, et un agent qui en a un s’arrête.',
    /** Under « Projet privé »: what keeps its files from the other projects' agents, harness by harness (ESC-140). */
    fenceTitle: 'Ses fichiers',
    fenceDesc:
      'Les agents des autres projets ne lisent ni n’écrivent son dossier, ses worktrees, ses données dans le dossier d’Escouade ni ses sessions de harness. Les siens ne lisent rien de tout cela pour les autres projets, ni le reste du dossier d’Escouade. Un garde-fou est une règle du harness, qu’une commande peut contourner ; une barrière tient pour toutes ses commandes.',
    fenceKind: { guard: 'Garde-fou', barrier: 'Barrière', refused: 'Pas lancé' },
    /**
     * Under native Windows, the barrier holding for the project (the core says it, WB-6): what it closes for an
     * Escouade harness, then what stays a guard for that harness.
     */
    fenceBarrier:
      'Sous Windows, il tourne derrière la barrière du système, avec tout ce qu’il lance : Windows refuse ces chemins à toutes ses commandes, et il n’écrit que dans le dossier de l’agent, son dossier temporaire et le dossier de son compte.',
    fenceLeft: {
      claude:
        'Reste un garde-fou : ce que Claude Code tient lui-même pour tous les projets dans le dossier de son compte (.claude.json, history.jsonl, file-history, todos…), refusé à ses outils seulement.',
      codex:
        'Reste ouvert sur un compte partagé avec d’autres projets : ses sessions et son historique (sessions, history.jsonl, ses bases), car sous la barrière Codex tourne sans son propre bac à sable. Un compte réservé à ce projet les sépare.',
      opencode:
        'Reste un garde-fou : ce qu’OpenCode tient lui-même pour tous les projets (storage, log, snapshot, ses bases), refusé à ses outils seulement.',
      perAgent: 'Son dossier de configuration est à l’agent : rien de commun aux projets n’y reste, hors sa connexion et son quota.',
    },
    /** Copilot CLI, not started while a private project exists under Windows (no network under the barrier). */
    fenceCopilotWindows:
      'Sous Windows, tant qu’un projet privé existe, Copilot CLI n’est lancé dans aucun projet : derrière la barrière, Windows refuse son réseau (son TLS). Prends un autre harness d’Escouade.',
    /** Under the list, the barrier holding: what it does not close. */
    fenceBarrierNote:
      'La barrière ne ferme ni le presse-papiers, ni le réseau, ni les fenêtres du même compte Windows. Dans l’onglet Sécurité d’un dossier de projet, l’entrée « Compte inconnu (S-1-9-…) » refusée est la sienne. Un agent déjà lancé prend ce réglage avant son prochain tour (son process repart derrière la barrière, sa conversation reste) ; une vue terminal, à son prochain lancement.',
    /** The row of a Claude Code of WSL (ESC-710), whose sandbox Escouade turns on. */
    fenceClaudeWsl: 'Claude Code (WSL)',
    fenceHow: {
      claude:
        'Refusés à ses outils de fichiers et aux commandes qu’il reconnaît (cat, sed…), pas à un script qui ouvre un fichier lui-même. Avec son bac à sable activé (macOS, Linux), toutes ses commandes sont refusées aussi ; dans WSL, Escouade l’active lui-même.',
      /** Claude Code of Windows, beside one of WSL (ESC-710). */
      claudeWindows:
        'Sous Windows : refusés à ses outils de fichiers et aux commandes qu’il reconnaît (cat, sed…), pas à un script qui ouvre un fichier lui-même. Escouade n’y active pas son bac à sable.',
      /** Claude Code of WSL (ESC-710): what its sandbox refuses, what it cuts, what it needs. */
      claudeWsl:
        'Escouade active son bac à sable pour un agent clôturé : toutes ses commandes se voient refuser ces chemins, sans repli hors du bac à sable, et l’interop vers cmd.exe et powershell.exe est fermée. Pour ses commandes, il coupe aussi le réseau hors des domaines permis, les sockets Unix (Docker, ssh-agent), un serveur qu’il lance (joignable du bac à sable seul) et l’écriture hors du dossier de l’agent et du .git de son dépôt. Le serveur MCP d’Escouade reste joignable, en réseau miroir de WSL. Il faut bubblewrap et socat dans la distribution : sans eux, Claude Code ne démarre pas.',
      codex: 'Son bac à sable les refuse à toutes ses commandes, sauf en mode Bypass, qui n’en a pas.',
      opencode: 'Refusés à ses outils et aux commandes qui les nomment. Il n’a pas de bac à sable.',
      copilot:
        'Escouade refuse d’office ce qu’il demande sur ces chemins. Rien n’est garanti en mode Bypass, ni en vue Copilot CLI, où ses demandes ne passent pas par Escouade.',
      cursor:
        'Escouade refuse d’office ses commandes qui nomment ces chemins, et ce qu’il soumet sur eux, même en mode Bypass. Ses lectures et ses écritures ne demandent rien, même hors du dossier de l’agent : Cursor ne les fait pas passer par Escouade, qui ne peut donc pas les garder.',
      vibe: 'Refusés à ses outils de lecture et d’écriture par la config de l’agent, et Escouade refuse d’office ce qu’il demande sur eux. En mode Bypass, Vibe reste dans son agent ask pour que ces refus tiennent. Une commande de sa liste (cat, ls…) qui les lit sans demander n’est pas gardée.',
      agy: 'Refusés à la lecture (et donc à l’écriture) par les règles de l’agent, que son mode Bypass ne lève pas, et Escouade refuse d’office ce qu’il demande sur eux. Ses commandes qui les liraient ne sont pas gardées.',
      gemini:
        'Refusés à ses outils de fichiers et à ses commandes qui les nomment par les règles de l’agent (--policy), que son mode Bypass (yolo) ne lève pas, et Escouade refuse d’office ce qu’il demande sur eux. Un script qui ouvre un fichier lui-même n’est pas gardé ; pas encore essayé avec un compte.',
    },
    fenceNote:
      'Une barrière pour tous les harness demanderait un compte système par projet : Escouade ne le propose pas, les harness et leurs comptes n’y suivraient pas. Un agent déjà lancé prend ce réglage avant son prochain tour (son process repart, sa conversation reste) ; une vue terminal, à son prochain lancement.',
    /** « Réparer la barrière » (WB-5), under « Ses fichiers » on Windows. */
    repairBarrier: 'Réparer la barrière',
    repairBarrierDesc:
      'Un fichier déplacé dans un dossier refusé depuis le même disque garde ses droits d’avant, sans la règle de la barrière. Escouade la repose sur le haut de chaque dossier au démarrage d’un agent ; ceci la repose sur tous les dossiers refusés, en entier.',
    repairBarrierRunning: '{done} sur {total} · {path}',
    repairBarrierDone: '{paths} dossiers refusés repris, {objects} fichiers et dossiers parcourus.',
    repairBarrierFailed: 'Pas repris : {list}',
    /** « Prendre la propriété » (ESC-82): a refused folder whose owner is the Administrators group, given back to the user. */
    takeOwnership: 'Prendre la propriété',
    takeOwnershipTitle: 'Prendre la propriété de ce dossier ?',
    takeOwnershipBody:
      'Escouade fera de ton compte le propriétaire de {path}, à la place du groupe Administrateurs. Seul le propriétaire change : les droits d’accès du dossier et ce qu’il contient restent tels quels.',
    takeOwnershipDone: '{path} est à ton compte : la barrière y tiendra au prochain lancement d’un agent.',
    worktreePerAgent: 'Un worktree par agent',
    worktreePerAgentDesc: 'Isole les modifications de chaque nouvel agent dans sa propre branche.',
    worktreeAtFirstMessage: 'Créer le worktree au premier message, au nom de l’agent',
    worktreeAtFirstMessageDesc:
      'Le premier message nomme l’agent, puis sa branche et son dossier prennent ce nom avant la préparation. Éteint, le worktree est créé tout de suite, en agent-N.',
    /** « Branche de départ des nouveaux worktrees » (ESC-160): where a new agent’s worktree starts, its base. */
    worktreeBase: 'Branche de départ des nouveaux worktrees',
    worktreeBaseDesc:
      'Le worktree d’un nouvel agent part de cette branche, qui est aussi sa base : « Intégrer », son merge et sa PR vont vers elle. « Nouvel agent » peut en choisir une autre pour un agent.',
    worktreeBases: {
      head: 'Branche actuelle du dossier',
      target: 'Branche cible du Kanban',
      /** Before a branch is chosen. */
      branch: 'Une branche…',
    },
    /** The chip of the branch named, `{branch}`: it opens the picker again. */
    worktreeBaseBranch: '{branch}',
    worktreeBaseChoose: 'Branche de départ : {branch}. Choisir une autre branche',
    /** What each choice means, under the chips. `{branch}`: the board’s target or the branch named. */
    worktreeBaseHeadAt: 'Ils partent de la branche sur laquelle est le dossier du projet au moment de leur création.',
    worktreeBaseTargetAt: 'Ils partent de {branch}, mise à jour depuis le distant si elle n’est qu’en retard.',
    worktreeBaseBranchAt:
      'Ils partent de {branch}, mise à jour depuis le distant si elle n’est qu’en retard. Une branche distante seule passe par la branche locale créée pour la suivre ; une branche disparue fait partir de la branche du dossier, l’agent le dit.',
    worktreeDir: 'Dossier des worktrees',
    worktreeDirDesc:
      'Relatif au dossier du projet (../app-worktrees, .worktrees), à ton dossier personnel (~/worktrees/app) ou complet. Vide : .claude/worktrees, comme claude --worktree. Les worktrees déjà créés restent où ils sont ; hors du projet, la vue Claude Code demande d’abord ta confiance pour chacun.',
    /** `{path}`: where the next one goes, `<nom>` standing for its name. */
    worktreeDirAt: 'Le prochain : {path}',
    worktreeDirItself: 'C’est le dossier du projet lui-même.',
    worktreeDirContains: 'Ce dossier contient celui du projet : choisis-en un à côté (../app-worktrees) ou dedans (.worktrees).',
    worktreeDirGit: 'Ce dossier est dans un dossier .git.',
    worktreeDirPartial: 'Écris un chemin relatif au dossier du projet, ou un chemin complet (C:\\…).',
    agentPrefix: 'Préfixe des branches des agents',
    agentPrefixDesc: 'Branche d’un nouvel agent : {prefix}<nom>. Vide : son nom seul.',
    ticketPrefix: 'Préfixe des branches des tickets',
    ticketPrefixDesc: 'Branche d’un ticket, celle de sa PR : {prefix}<clé>. Vide : sa clé seule.',
    /** `{at}`: the characters `@{`, which a text of the catalog cannot hold. */
    prefixInvalid:
      'Aucun nom de branche ne commence ainsi : ni espace, ni « .. », « ~ », « ^ », « : », « ? », « * », « [ », « \\ » ou « {at} », ni « - » ou « / » au début, ni « // », ni une partie qui commence par « . » ou finit par « .lock ».',
    /** Stands for the name of the next agent in `worktreeDirAt`. */
    nextName: '<nom>',
    copy: 'Fichiers copiés dans les worktrees',
    copyDesc: 'Seuls ceux que git ignore, jamais commités ; un motif par ligne : .env* à la racine, **/.env* partout.',
    codexCommands: 'Commandes de Codex sans demander',
    codexCommandsDesc:
      'Derrière la barrière, Codex demande pour presque chaque commande. Celles qui commencent ainsi passent ; une par ligne.',
    commit: 'Commit',
    commitDesc: 'Direct : Escouade propose un message, tu le relis et tu commites toi-même.',
    pagesOpen: 'Ouvrir les pages des lancements',
    pagesOpenDesc:
      'Quand « ▶ Tester » ou une commande de lancement est prêt, la page s’ouvre toute seule. Dans Escouade, c’est sa ligne de la section « Navigateurs », à part : ni les commandes d’Escouade, ni tes cookies.',
    agentPagesGroup: 'Pages des agents',
    customPage: 'Page à soi',
    customPageDesc:
      'Un document .html que tes agents remplissent de leurs données (show_page, modèle custom). Il est copié et montré dans la même cloison que leurs pages : sans réseau, sans accès à Escouade ni à tes fichiers. Gardé sur ce poste, il passe devant celui de .escouade.yml.',
    customPagePlaceholder: 'design/ma-revue.html',
    customPagePick: 'Choisir un fichier…',
    customPagePickTitle: 'Page à soi',
    customPageFilter: 'Document HTML',
    customPageClear: 'Retirer',
    customPageNone: 'Aucune page à soi : un agent qui la demande est invité à prendre review, diagram, compare ou html.',
    customPageRepo: 'Proposée par le dépôt (.escouade.yml) : {path}',
    customPageWaiting: 'Proposée par le dépôt (.escouade.yml) : {path}, en attente de ton accord (.escouade.yml, plus haut).',
    customPageAhead: 'Réglage de ce poste : il passe devant la page que propose .escouade.yml ({path}).',
    customPageNotHtml: 'La page à soi est un document .html.',
    pagesOpens: {
      agent: 'Dans Escouade',
      system: 'Dans le navigateur du système',
    },
    commitModes: {
      agent: "Rédigé par l'agent",
      direct: 'Direct, avec un message proposé',
    },
    worktrees: 'Worktrees',
    worktreesNote:
      "Variables disponibles : ESCOUADE_PROJECT_DIR (le projet), ESCOUADE_WORKTREE_DIR, ESCOUADE_BRANCH, et les ports réservés d'un ticket (ESCOUADE_PORT_BASE, ESCOUADE_PORT_END). Un échec est signalé dans la conversation de l'agent.",
    fill: 'Remplir automatiquement',
    fillButton: '✦ Remplir automatiquement',
    /** The same, after its icon (2.0 design). */
    fillAuto: 'Remplir automatiquement',
    filling: 'Claude lit le projet…',
    fillWorktreesDesc:
      'Claude lit le projet (manifestes, lockfiles, README…) sans rien modifier et propose les commandes. Relis-les avant de remplacer les tiennes.',
    fillLaunchDesc:
      'Claude lit le projet (manifestes, scripts, docker-compose, README…) sans rien modifier et propose les commandes à lancer. Relis-les avant de remplacer les tiennes.',
    proposedWorktrees: 'Commandes de worktree proposées',
    proposedWorktreesNote:
      "Proposition de Claude : relis chaque commande en entier. Elles remplacent les deux listes et, une fois prises, tournent seules : la préparation à l'ouverture de chaque nouveau worktree, le démontage avant sa suppression.",
    proposedLaunch: 'Commandes de lancement proposées',
    proposedLaunchNote: 'Proposition de Claude : relis chaque commande en entier. Elles remplacent celles de la liste.',
    ignore: 'Ignorer',
    replace: 'Remplacer les commandes',
    noCommands: 'Aucune commande.',
    worktreeRoot: 'la racine du worktree',
    projectFolder: 'le dossier du projet',
    setupTitle: "À l'ouverture d'un worktree",
    setupDesc: "Dans l'ordre, avant le premier message de son agent : dépendances, code généré… Les messages attendent la fin.",
    teardownTitle: 'Avant sa suppression',
    teardownDesc: 'Ce que la préparation a créé hors du worktree (base de données, conteneurs…) ; souvent rien.',
    leftovers: 'Worktrees restés',
    leftoversDesc:
      'Supprime ceux des agents archivés, après leurs commandes de démontage, sauf ceux qui gardent des changements non commités ou des commits ni mergés ni poussés.',
    leftoversButton: 'Nettoyer',
    leftoversRunning: 'Nettoyage…',
    leftoversNone: 'Aucun worktree à supprimer.',
    leftoversRemoved: { one: '1 worktree supprimé.', other: '{count} worktrees supprimés.' },
    leftoversKept: { one: '1 gardé :', other: '{count} gardés :' },
    launch: 'Lancement',
    launchNote:
      'Chaque commande tourne dans son propre terminal, en lecture seule. Lance-les depuis la section « Lancement » de la barre latérale.',
    commandN: 'Commande {n}',
    namePlaceholder: 'ex. Front',
    commandPlaceholder: 'ex. npm run dev',
    subfolderHint: '(vide = dossier du projet)',
    /** « Ouvrir à son lancement » of a launch command (ESC-560). `{example}`: an address that follows a worktree's ports. */
    openOnLaunch: 'Ouvrir à son lancement',
    openUrl: 'Adresse à ouvrir',
    openUrlPlaceholder: 'http://localhost:3000',
    openUrlHint:
      'Ouverte dès qu’elle répond, comme « ▶ Tester » ; rien ne s’ouvre si la commande s’arrête avant. Dans le worktree d’un agent, la commande reçoit ses ports : {example} suit son ESCOUADE_PORT_BASE (ESCOUADE_PORT_END aussi), 3000 dans le projet.',
    openIn: 'Où l’ouvrir',
    openIns: { page: 'Page de lancement', browser: 'Navigateur' },
    subfolderPlaceholder: 'ex. apps/web',
    noCommandsYet: "Aucune commande pour l'instant.",
    close: 'Fermer le projet',
    closeDesc:
      "Le projet quitte l'application : ses agents, ses terminaux et ses lancements s'arrêtent. Son historique (conversations, tickets, réglages) est gardé : rouvrir ce dossier le retrouve. Les fichiers et les worktrees sur le disque ne sont pas touchés.",
    closeButton: 'Fermer le projet…',
  },

  // The projects closed with their history kept (under the « Projets » tab).
  /** The « Projets » tab, for every project: what a project added starts with. */
  newProjects: {
    title: 'Nouveaux projets',
    private: 'Nouveaux projets privés',
    privateDesc: 'Chaque projet ajouté est privé dès le départ. Ceux qui existent gardent leur réglage.',
  },

  closed: {
    title: 'Projets fermés',
    /** Le champ qui filtre la liste, à partir de 6 projets. */
    search: 'Rechercher un projet fermé',
    found: { one: '{count} projet trouvé', other: '{count} projets trouvés' },
    noMatch: 'Aucun projet fermé ne correspond',
    note: 'Leur historique est gardé : ajouter un projet dans leur dossier le retrouve.',
    /** `{size}`: what the history takes on the disk; `{date}`: its last activity. */
    detail: '{size} · dernière activité le {date}',
    erase: "Effacer l'historique…",
    eraseTitle: "Effacer l'historique de « {name} » ?",
    eraseBody:
      'Ses conversations, ses tickets et ses réglages sont effacés pour de bon. Les fichiers et les worktrees sur le disque ne sont pas touchés.',
    eraseConfirm: "Effacer l'historique",
    /** Ouvre la fenêtre d'ajout sur le dossier du projet fermé et sur cet historique-là. */
    reopen: 'Rouvrir',
    /** Un fichier de projet fermé que l'application ne sait pas lire : il ne peut qu'être effacé, lui seul. */
    unreadable: 'Historique illisible',
    eraseFile: 'Effacer',
    /** `{file}` : le nom du fichier (`abc123.json`). */
    eraseFileTitle: 'Effacer le fichier « {file} » ?',
    eraseFileBody:
      "Ce fichier, que l'application ne peut pas lire, est effacé pour de bon. Les autres historiques, les fichiers et les worktrees sur le disque ne sont pas touchés.",
    eraseFileConfirm: 'Effacer le fichier',
  },

  // The commands run in a project's worktrees (their setup, their teardown), in order.
  steps: {
    /** The keys that move a command, as the system writes Alt (`alt`: « Alt+ », or macOS's sign). */
    upKeys: '{alt}↑',
    downKeys: '{alt}↓',
    altMac: '⌥',
    setup: {
      group: 'Commande de préparation {n}',
      add: 'Ajouter une commande de préparation',
    },
    teardown: {
      group: 'Commande de démontage {n}',
      add: 'Ajouter une commande de démontage',
    },
    commandPlaceholder: 'ex. npm ci',
    subfolderTitle: 'Sous-dossier du worktree (vide : sa racine)',
    subfolderPlaceholder: 'sous-dossier',
    /** `keys`: the shortcut, as the system writes it. */
    up: 'Monter ({keys})',
    upN: 'Monter la commande {n}',
    down: 'Descendre ({keys})',
    downN: 'Descendre la commande {n}',
    deleteN: 'Supprimer la commande {n}',
  },
  // The settings a repository gives the harnesses (ESC-933): their trust, in Réglages › Projets › Équipe and on a band.
  repoTrust: {
    title: 'Réglages d’agent du dépôt',
    label: 'Faire confiance aux réglages d’agent du dépôt',
    descOn:
      'Les agents de ce projet prennent les réglages que le dépôt donne à leur harness (hooks, serveurs MCP, variables, permissions), ainsi que le mode et le harness de .escouade.yml.',
    descOff: 'Les agents de ce projet démarrent sans les réglages du dépôt. Un harness qui ne sait pas s’en passer attend ta confiance.',
    found: 'Dans ce dépôt : {files}.',
    none: 'Ce dépôt n’en a pas pour l’instant.',
    address: '{setting} change l’adresse de l’API : Escouade ne le prend jamais d’un dépôt, même de confiance.',
    trusted: 'Réglages du dépôt pris au prochain démarrage de chaque agent.',
    untrusted: 'Les agents démarreront sans les réglages du dépôt.',
    /** The band, once, on a project whose repository carries settings not trusted yet. */
    band: 'Le dépôt de {name} a ses propres réglages d’agent ({files}) : ses agents démarrent sans eux.',
    /** The band again, when those settings changed since the trust (ESC-945). */
    bandChanged: 'Les réglages d’agent du dépôt de {name} ont changé ({files}) : ses agents démarrent sans eux.',
    more: { one: 'et {count} autre', other: 'et {count} autres' },
    see: 'Voir ce qui tournerait',
    trust: 'Leur faire confiance',
    later: 'Plus tard',
    /** Since the trust, files changed (ESC-945). */
    changed: 'Changé depuis ta confiance : {files}.',
    // The question, with what would run harness by harness (ESC-945).
    askTitle: 'Faire confiance aux réglages d’agent du dépôt ?',
    askBody: 'Une fois la confiance donnée, les agents de {name} lancent ceci sous ton compte, à leur prochain démarrage.',
    askAgain: 'Si ces fichiers changent, par un git pull par exemple, la question revient.',
    nothing: 'Rien qui se lance : des réglages seulement.',
    kinds: {
      hook: 'Hook',
      server: 'Serveur',
      variable: 'Variable',
      command: 'Commande',
      plugin: 'Plugin',
      program: 'Programme',
      permission: 'Permissions',
    },
  },
  // The project’s .escouade.yml (ESC-146): what it sets, its commands waiting, the settings kept on this machine.
  shared: {
    title: 'Réglages partagés',
    /** Under the title: the file they are in. */
    file: '.escouade.yml',
    /** What the group says of the file, by its state. */
    none: 'Ce dépôt n’a pas de .escouade.yml. Exporte les réglages de ce projet pour les partager avec ton équipe : le fichier se commite avec le code.',
    read: {
      one: 'Réglages lus dans .escouade.yml (version {version}) : {count} réglage défini par le fichier.',
      other: 'Réglages lus dans .escouade.yml (version {version}) : {count} réglages définis par le fichier.',
    },
    error: '.escouade.yml illisible, rien n’en est appliqué : {text}',
    /** A warning of the file, `{line}` its line. */
    warningAt: 'Ligne {line} : {text}',
    warningsTitle: 'À vérifier dans le fichier',
    pendingTitle: 'Commandes en attente de ton accord',
    pendingDesc:
      'Ces commandes viennent de .escouade.yml. Escouade ne les lance pas tant que tu ne leur as pas fait confiance : lis-les en entier. Si le fichier les change, il te le redemandera.',
    trust: 'Faire confiance à ces commandes',
    trusted: 'Commandes approuvées : elles s’appliquent au projet.',
    /** The keys of the commands, as the list names them. */
    keys: {
      setup: 'Préparation des worktrees',
      teardown: 'Démontage des worktrees',
      launch: 'Lancement',
      test: 'Commande de tests',
      page: 'Page à soi (pages des agents)',
    },
    export: 'Exporter vers .escouade.yml',
    exportDesc:
      'Écrit les réglages partageables de ce projet dans le fichier, à la racine du dépôt (commentaires et clés inconnues gardés). Rien de personnel : ni nom, ni couleur, ni compte, ni remote control, ni projet privé.',
    exported: '.escouade.yml écrit. Commite-le pour le partager.',
    /** The marks of a setting. */
    fromFile: 'Défini par .escouade.yml',
    fromFilePending: 'Défini par .escouade.yml, en attente de ton accord',
    local: 'Réglage local de cette machine : il passe devant .escouade.yml.',
    writeKey: 'Écrire dans .escouade.yml',
    useFile: 'Reprendre la valeur du fichier',
    written: 'Écrit dans .escouade.yml.',
    /** On the project’s board, while its commands wait. */
    banner: 'Les commandes de .escouade.yml attendent ton accord : elles ne tournent pas encore.',
    bannerButton: 'Les lire',
  },
  /** A setting imposed by the policies of this device or by a team (TS-11): greyed, with who imposes it. */
  locks: {
    byDevice: 'Imposé par la stratégie de ce poste',
    byTeam: 'Imposé par l’équipe {team}',
    deniedDevice: 'non permis par la stratégie de ce poste',
    deniedTeam: 'non permis par l’équipe {team}',
    byBreaker: 'Retiré par le coupe-circuit de {by} (équipe {team}) : {reason}',
    deniedBreaker: 'retiré par le coupe-circuit de {by} (équipe {team})',
    byWithdrawn: 'Retiré par la liste de révocation de l’équipe {team} : {reason}',
    deniedWithdrawn: 'retiré par la liste de révocation de l’équipe {team}',
    warnings: 'Stratégies de ce poste',
    warningsDesc: 'Ce que le service informatique a posé et qu’Escouade n’a pas pu appliquer.',
  },
  // « Extensions permises de l'éditeur » (Général › Avancé, ESC-481): VS Code's `extensions.allowed`, held by the core.
  extensions: {
    title: 'Extensions permises de l’éditeur',
    titleDesc:
      'Comme extensions.allowed de VS Code : un objet JSON dont les clés sont * (toutes), un éditeur d’Open VSX ou une extension (éditeur.nom), et les valeurs true, false, stable ou la liste des versions permises. Vide : toutes. Le .escouade.yml d’un projet, l’équipe et le poste géré ajoutent leur liste : une extension doit être permise par chacune.',
    placeholder: 'Par exemple : {example}',
    invalid: 'Ce n’est pas un objet JSON : {error}',
    saved: 'Liste prise en compte.',
  },
  // « Serveurs de langage » (Général › Avancé, ESC-446): what the editor starts to read the code.
  lsp: {
    title: 'Serveurs de langage',
    titleDesc:
      'Ce que l’éditeur lance pour comprendre le code, un par langage, trouvé sur le poste. Rien n’est téléchargé. Le .escouade.yml d’un projet peut en régler.',
    on: 'Allumé',
    path: 'Chemin',
    pathPlaceholder: 'trouvé tout seul',
    args: 'Arguments',
    argsPlaceholder: 'ceux du catalogue',
    /** Where it was found: « Trouvé : C:\…\rust-analyzer.exe (PATH) ». */
    found: 'Trouvé : {program} ({origin})',
    origin: {
      manual: 'réglé à la main',
      projectFile: '.escouade.yml du projet',
      nodeModules: 'node_modules du projet',
      path: 'PATH',
      standard: 'emplacement de son outil',
    },
    absent: 'Introuvable. Pour l’installer : {install}',
    manualMissing: 'Le chemin réglé ne mène à aucun programme : {path}',
    fileMissing: 'Le chemin du .escouade.yml ne mène à aucun programme du dépôt : {path}',
    byProject: 'Allumé ou coupé par le .escouade.yml du projet.',
    needsTrust:
      'Ce serveur vient du projet : il ne se lance qu’une fois que tu fais confiance au projet, car un dépôt cloné peut contenir un faux serveur.',
    trust: 'Faire confiance au projet',
    untrust: 'Ne plus faire confiance',
    trusted: 'Tu fais confiance à ce projet pour ses serveurs.',
    /** A server that runs code of the project (`what`: `runs.<id>`), even installed on the computer. */
    runsProjectCode:
      'Ce serveur exécute du code du projet ({what}) : il ne se lance dans un projet qu’une fois que tu fais confiance au projet.',
    runs: {
      rust: 'build.rs, macros',
      typescript: 'le tsserver du node_modules du projet',
      go: 'la toolchain de son go.mod, cgo',
    },
    running: 'En marche',
    state: {
      starting: 'Démarre',
      running: 'En marche',
      restarting: 'Relance dans {s} s',
      failed: 'Arrêté après trop de plantages',
      stopped: 'Arrêté',
    },
    log: 'Journal',
    closeLog: 'Fermer le journal',
    noLog: 'Rien dans le journal.',
    restart: 'Relancer',
  },
} as const satisfies Tree;
