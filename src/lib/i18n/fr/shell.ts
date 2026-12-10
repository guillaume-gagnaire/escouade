import type { Tree } from '../types';

// The frame of the app: status bar, welcome screen, modals, toasts, updates.
export default {
  /** The window when it has nothing else to show. */
  app: {
    /** `{error}`: what the backend answered, as received. */
    cantStart: 'Impossible de démarrer : {error}',
    noAgent: 'Aucun agent dans ce projet.',
    newAgent: 'Nouvel agent',
    projectPrs: 'PR et CI du projet',
  },
  welcome: {
    intro: 'Ajoute un projet pour y lancer des agents, suivre leurs questions et ouvrir des terminaux.',
    /** No harness found: the first start lists each one with the command that installs it. */
    noEngine: 'Aucun harness trouvé',
    /** ESC-128: harnesses found, no account added yet. */
    noAccount: 'Aucun compte',
    noAccountDesc: 'Ajoute un compte : celui déjà connecté sur cette machine, ou un nouveau. Seuls les comptes ajoutés lancent des agents.',
    /** `{where}`: « Réglages › Comptes et harness », in bold. */
    noEngineDesc:
      'Escouade fait travailler des agents de code. Installe l’un d’eux, puis indique son chemin dans {where} s’il n’est pas dans le PATH.',
    harnessSettings: 'Réglages › Comptes et harness',
    harnessSettingsButton: 'Réglages › Comptes et harness…',
    /** `{harness}`: its name. */
    copy: 'Copier la commande de {harness}',
    copied: 'Commande copiée',
    /** The machine's own account of a harness found: signed in (as whom), or not. */
    machine: 'Connecté sur cette machine',
    machineAs: 'Connecté sur cette machine · {email}',
    notConnected: 'Installé, pas connecté',
    searchAgain: 'Chercher à nouveau',
    searched: 'Cherché dans le PATH',
    searchedWsl: 'Cherché dans le PATH et dans WSL ({distro})',
    /** The panel with no project, once a harness and an account are there. */
    title: 'Un premier projet',
    addProject: 'Ajouter un projet…',
    /** The way to the teams with no project yet (TU-5): « Avancé » no longer has it. */
    team: 'Rejoindre ou créer une équipe…',
  },
  /** The window that adds a project. */
  newProject: {
    title: 'Nouveau projet',
    folderTitle: 'Dossier du projet',
    pathPlaceholder: 'C:\\chemin\\vers\\le\\projet',
    browse: 'Parcourir…',
    tabPreview: "Aperçu de l'onglet",
    untitled: 'nouveau-projet',
    colorN: 'Couleur {n}',
    firstAgent: 'Créer un premier agent',
    firstAgentDesc: 'Ouvre directement une conversation dans ce projet',
    worktree: 'Un worktree git par agent',
    worktreeDesc: 'Isole le travail de chaque agent et permet de voir ses fichiers modifiés séparément',
    create: 'Créer le projet',
    creating: 'Création…',
    /** The folder was a project, closed with its history kept: adding it brings the history back. */
    history: {
      /** `{agents}`, `{tickets}`: the counts, each with its noun; `{date}`: its last activity. */
      found: 'Historique retrouvé : {agents}, {tickets}, dernière activité le {date}',
      fresh: "Partir d'un projet vierge",
      freshDesc: "L'historique reste dans Réglages › Tous les projets, où l'effacer.",
      reopen: 'Rouvrir le projet',
      reopening: 'Réouverture…',
    },
    /** What is known of the folder chosen. */
    git: {
      choose: 'Choisis le dossier du projet',
      missing: 'Dossier introuvable',
      repoClean: 'Dépôt git détecté · branche {branch} · propre',
      repoDirty: {
        one: 'Dépôt git détecté · branche {branch} · {count} fichier modifié',
        other: 'Dépôt git détecté · branche {branch} · {count} fichiers modifiés',
      },
      none: 'Aucun dépôt git · un dépôt sera initialisé',
    },
  },
  /** The page's process ended while it showed a project (ESC-290): loaded again without it. */
  pageCrash: {
    project: 'L’interface s’est arrêtée en affichant « {project} » : elle a été rechargée sans ce projet.',
    other: 'L’interface s’est arrêtée : elle a été rechargée.',
    reopen: 'Rouvrir',
  },
  /** A brutal stop of Escouade (ESC-81): the agents it cut, resumed or not; the band stays until closed. */
  crash: {
    title: 'Escouade s’est arrêtée brutalement le {date} à {time}',
    cause: {
      memory: 'Le système manquait de mémoire.',
      panic: 'Erreur interne : {message}',
    },
    looped: 'Elle s’était déjà arrêtée peu après la reprise précédente : rien n’est reparti seul.',
    off: 'La reprise automatique est éteinte dans les réglages des agents : rien n’est reparti seul.',
    none: 'Aucun agent n’était au travail.',
    state: {
      resumed: 'repris',
      queued: 'reprise en attente',
      waiting: 'reprend à la fin de son quota, à {time}',
      manual: 'à reprendre',
      failed: 'reprise échouée',
      skipped: 'pas repris',
    },
    why: {
      gone: 'supprimé depuis',
      projectClosed: 'projet fermé',
      archived: 'archivé',
      ticketBlocked: 'ticket bloqué',
      overseerOff: 'Overseer éteint',
      signIn: 'son compte attend une nouvelle connexion',
    },
    terminal: 'vue terminal',
    resume: 'Reprendre',
    resumeAll: 'Tout reprendre',
    close: 'Fermer',
  },
  /** A file of the data folder unreadable at a start (ESC-469): its copy taken back, or none; the band stays until closed. */
  recovery: {
    title: 'Des données d’Escouade étaient illisibles au démarrage',
    what: {
      state: 'tes projets, tickets et agents',
      settings: 'tes réglages',
      plugins: 'tes plugins installés',
      integrations: 'tes comptes de tickets et d’hébergeurs',
    },
    restored: {
      zeros:
        'Le fichier {file} ({what}) ne contenait que des zéros, comme après une coupure du poste : Escouade a repris sa copie du {at}.',
      cut: 'Le fichier {file} ({what}) était coupé : Escouade a repris sa copie du {at}.',
      invalid: 'Le fichier {file} ({what}) n’était pas lisible : Escouade a repris sa copie du {at}.',
    },
    lost: {
      zeros:
        'Le fichier {file} ({what}) ne contenait que des zéros, comme après une coupure du poste, et aucune copie lisible n’existe : Escouade est partie sans.',
      cut: 'Le fichier {file} ({what}) était coupé et aucune copie lisible n’existe : Escouade est partie sans.',
      invalid: 'Le fichier {file} ({what}) n’était pas lisible et aucune copie lisible n’existe : Escouade est partie sans.',
    },
    since: 'Ce qui a changé entre le {from} et le {to} est perdu.',
    sinceOpen: 'Ce qui a changé après le {from} est perdu.',
    skipped: {
      one: '{count} copie plus récente, illisible elle aussi, a été sautée.',
      other: '{count} copies plus récentes, illisibles elles aussi, ont été sautées.',
    },
    kept: 'Le fichier illisible est gardé sous {path}.',
    where: 'Les copies sont dans {path} : les dernières, une par heure sur 48 heures, une par jour sur 30 jours.',
    open: 'Ouvrir le dossier des copies',
    close: 'Fermer',
    /** A copy taken back by hand from the screen of the copies (ESC-487), told after the start that put it in place. */
    titleByHand: 'Une copie de tes données a été reprise',
    byHand: 'Escouade a repris la copie du {at} de {file} ({what}), comme tu l’as demandé.',
    byHandKept: 'Le fichier d’avant est gardé sous {path}.',
    byHandFailed: 'La copie du {at} de {file} n’a pas pu être reprise ({error}) : le fichier est resté tel quel.',
    /** The file a start had set aside as unreadable, found to read with this version and put back by itself. */
    titleFoundAgain: 'Tes données ont été retrouvées',
    foundAgain:
      'La version d’avant n’avait pas su lire {file} ({what}) et avait repris une copie plus ancienne. Escouade l’a retrouvé tel qu’il était le {at} et l’a remis en place.',
    foundAgainKept: 'Ce qui a changé depuis sur la copie plus ancienne est gardé sous {path}.',
  },
  /** The update downloaded, its notes once installed, and the toasts about it. */
  update: {
    /** A beta's version, wherever the app says it (ESC-374). */
    betaVersion: '{version} (bêta)',
    /** The notice of a beta in its window, ready or installed (ESC-586): what it is, and how to go back. */
    beta: {
      what: 'C’est une version bêta : une version d’essai, pas la version stable. Elle peut avoir des défauts que la version stable n’aura plus.',
      back: 'Revenir à la {stable} : décoche « Recevoir les versions bêta » (Réglages › Général), puis réinstalle la dernière {stable} depuis la page des versions. Tes projets, tes tickets et tes réglages restent.',
      backStable:
        'Revenir à la version stable : décoche « Recevoir les versions bêta » (Réglages › Général), puis réinstalle la dernière version stable depuis la page des versions. Tes projets, tes tickets et tes réglages restent.',
      releases: 'Page des versions',
    },
    ready: 'Escouade {version} est prête',
    notes: 'Nouveautés d’Escouade {version}',
    saveFirst: {
      one: 'Enregistre d’abord tes fichiers : {count} fichier n’est pas enregistré.',
      other: 'Enregistre d’abord tes fichiers : {count} fichiers ne sont pas enregistrés.',
    },
    working: {
      one: '{count} agent travaille ou attend ta réponse : son tour en cours sera interrompu. S’il travaille sur un ticket, il reprend de lui-même ; sinon, il attend ton prochain message.',
      other:
        '{count} agents travaillent ou attendent ta réponse : leur tour en cours sera interrompu. Les agents de ticket reprennent d’eux-mêmes ; les autres attendent ton prochain message.',
    },
    restartNow: 'Redémarrer maintenant',
    restarting: 'Redémarrage…',
    failed: 'La mise à jour vers {version} n’a pas pu s’installer.',
    notReady: 'La mise à jour vers {version} n’est plus prête : Escouade te la proposera de nouveau une fois téléchargée.',
    installed: 'Escouade {version} est installée.',
    seeNotes: 'Voir les nouveautés',
    /** `{error}`: the cause the backend gives, already in the language of the interface (or what the call answered, as received). */
    downloadFailed: 'Téléchargement de la mise à jour impossible : {error}',
    checkFailed: 'Vérification des mises à jour impossible : {error}',
    /** The button of a failed download: the page of the release, where the installer can be taken from. */
    openInBrowser: 'Télécharger dans le navigateur',
  },
  /** The question of the first start: the usage statistics (`telemetry`). */
  telemetry: {
    title: 'Aider à améliorer Escouade ?',
    body: 'Escouade peut envoyer des statistiques d’usage, sans rien qui t’identifie : quelles fonctionnalités servent, avec quelle version d’Escouade et quel système. Jamais tes projets, ton code, tes conversations ni ton nom.',
    detail:
      'Elles partent vers un serveur d’Escouade hébergé en France (Aptabase, open source), sous un identifiant tiré au hasard, et sont gardées 25 mois. Tu peux changer d’avis à tout moment dans Réglages › Général.',
    more: 'Ce qui est envoyé, en détail',
    yes: 'Partager les statistiques',
    no: 'Non merci',
  },
  /** The question asked when the window is closed with files unsaved. */
  quit: {
    title: 'Quitter Escouade ?',
    unsaved: {
      one: '{count} fichier n’est pas enregistré dans l’éditeur : ses modifications seront perdues si tu ne l’enregistres pas.',
      other: '{count} fichiers ne sont pas enregistrés dans l’éditeur : leurs modifications seront perdues si tu ne les enregistres pas.',
    },
    save: 'Enregistrer et quitter',
    confirm: 'Quitter sans enregistrer',
  },
  /** A file the editor was asked to open, outside the folder of its source. */
  openFile: {
    outsideProject: '{name} est en dehors du dossier du projet.',
    outsideAgent: '{name} est en dehors du dossier de cet agent.',
  },
  /** What an agent has spent. */
  spend: {
    estimateHint: 'Estimation (tarifs publics) pendant le tour ; coût exact à sa fin',
    /** `{pct}`: written as a percentage; `{used}` and `{size}`: counts of tokens. */
    context: 'Contexte : {pct} de la fenêtre du modèle ({used} tokens sur {size})',
  },
  /** The bar at the bottom of the window. */
  status: {
    /** After the count, in bold: « 4 actifs ». */
    activeWord: { one: 'actif', other: 'actifs' },
    waitingWord: 'en attente',
    /** « Mode hors ligne » (ESC-596), while it lasts. */
    offline: 'Hors ligne',
    offlineTip: 'Mode hors ligne : ni mises à jour, ni store, ni liste de révocation, ni statistiques. Cliquer pour le réglage.',
    offlineImposedTip:
      'Mode hors ligne, imposé par la stratégie de ce poste : ni mises à jour, ni store, ni liste de révocation, ni statistiques.',
    doneWord: { one: 'terminé', other: 'terminés' },
    /** A group of quota gauges, as its tooltip and a screen reader name it; with several accounts, the account shown. */
    harnessAccount: '{harness}, {account}',
    /** Beside a harness whose account answers as extra usage, billed apart. */
    overage: 'usage supplémentaire',
    /** `{key}`: the shortcut. */
    nextWaiting: 'Aller à la carte du prochain agent en attente ou à voir ({key})',
    procsTitle: 'Processus des agents en cours (avec les outils et serveurs MCP qu’ils lancent)',
    /** `{memory}` and `{cpu}`: the amounts, in code style. */
    procs: { one: '{count} agent · {memory} · {cpu} CPU', other: '{count} agents · {memory} · {cpu} CPU' },
    /** One line of the tooltip: `{name}`: the agent; `{memory}` and `{cpu}`: the amounts. */
    procRow: '{name} : {memory} · {cpu}',
    today: "Aujourd'hui",
    /** A harness without a quota (OpenCode): its account's cost of the day, in the place of the bars. */
    dayCostTip: '{harness} n’a pas de quota : son compte a coûté {cost} aujourd’hui, sans budget par jour.',
    dayBudgetTip:
      '{harness} n’a pas de quota : son compte a coûté {cost} aujourd’hui, sur un budget de {budget} par jour (atteint, le pilote auto attend minuit).',
    /** After it, the day's cost at midnight at the pace since midnight; `{amount}`: « 3,40 $ ». */
    dayProjectedTip: 'Projection à minuit : {amount}.',
    /** The first line of the branch button's tooltip while an agent open works in a folder of its own. */
    agentBranch: 'Branche de l’agent {agent}, dans son worktree',
    /** After the pull request of the branch shown: how many more it has. */
    morePrs: { one: '+{count} autre', other: '+{count} autres' },
    /** The branch against its remote. */
    sync: {
      tracked: 'Suit {upstream} : {behind} à tirer, {ahead} à pousser',
      gone: "La branche suivie {upstream} n'existe plus sur le dépôt distant",
      unpublished: 'Branche pas encore publiée sur le dépôt distant',
      lastFetch: 'Dernier fetch : {when}',
      never: 'jamais',
      goneShort: 'distante supprimée',
      unpublishedShort: 'non publiée',
      /** The commits to pull and to push, beside their arrows, to a screen reader. */
      behindShort: { one: '{count} commit à tirer', other: '{count} commits à tirer' },
      aheadShort: { one: '{count} commit à pousser', other: '{count} commits à pousser' },
    },
    restartIn: 'Redémarrage dans {seconds} s',
    /** `{restart}`: « Redémarrer », in bold. */
    updateReady: 'Mise à jour {version} prête · {restart}',
    restart: 'Redémarrer',
    updating: 'Mise à jour {version}…',
    sound: 'Son des notifications',
    /** `{state}`: On or Off. */
    soundTip: 'Son des notifications : {state}',
    soundOn: 'On',
    soundOff: 'Off',
  },
  /** The split screen (ESC-392): panes of the work area, filled by dragging from the sidebar. */
  panes: {
    region: 'Volet : {name}',
    close: 'Fermer le volet',
    closeTip: 'Fermer le volet ({shortcut})',
    handle: 'Taille des volets',
    handleTip: 'Tirer pour régler · double clic : moitié-moitié',
    editor: 'Éditeur',
    openBeside: 'Ouvrir à côté',
    openBelow: 'Ouvrir en dessous',
    /** After the key of Ctrl+clic, in a menu's hint. */
    click: 'clic',
    zone: {
      left: 'À gauche',
      right: 'À droite',
      top: 'En haut',
      bottom: 'En bas',
      center: 'Remplacer',
    },
    full: 'Plus de place pour un volet de plus',
    hintSides: 'Bord : à côté',
    hintMiddle: 'Milieu : remplacer',
    hintCancel: 'Échap : annuler',
  },
} as const satisfies Tree;
