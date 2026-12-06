import type { Tree } from '../types';

// The code editor: its tabs, the file tree, the searches.
export default {
  /** What a refused action says in a toast. */
  toast: {
    saveFailed: 'Enregistrement impossible : {error}',
    createFailed: 'Création impossible : {error}',
    copyFailed: 'Copie impossible : {error}',
    renameFailed: 'Renommage impossible : {error}',
    deleteFailed: 'Suppression impossible : {error}',
    revealFailed: 'Ouverture du gestionnaire de fichiers impossible : {error}',
    compareFailed: 'Comparaison impossible : {error}',
    navigateFailed: 'Navigation impossible : {error}',
    tabsKeepOldName: 'Les onglets restent à l’ancien nom : {error}',
    ignoredByGit: '{name} est ignoré par git : l’arborescence ne le montre pas.',
    noLongerIgnored: '{name} n’est plus ignoré par git : il peut être commité.',
    fileNotFound: 'Fichier introuvable : {path}',
    noDefinition: 'Aucune définition trouvée pour « {name} ».',
    newerOnDiskUnsaved: 'Le fichier a encore changé sur le disque : rien n’est enregistré, la comparaison montre sa nouvelle version.',
    nothingSaved: 'Rien n’a été enregistré : le fichier est revenu à la version que tu avais ouverte.',
    changedAgainKept: 'Le fichier a encore changé sur le disque : rien n’est enregistré, tes modifications sont toujours là.',
  },

  /** The bar above the editor. */
  head: {
    back: 'Conversation',
    unsaved: 'Non enregistré',
    saved: 'Enregistré',
  },

  /** « Relire en direct » (LR-2, ESC-54): the editor that follows an agent, its chip in the view's bar. */
  follow: {
    /** The eye of the conversation's header and of the card's menu. */
    eye: 'Relire en direct',
    eyeOn: 'Relire en direct : l’éditeur suit {name}',
    eyeTip: 'Relire en direct : l’éditeur s’ouvre à droite et montre chaque fichier que {name} écrit, en diff du tour',
    eyeOffTip: 'Arrêter de relire en direct : l’éditeur ne suit plus {name}',
    menuOn: 'Relire en direct',
    menuOff: 'Arrêter de relire en direct',
    /** The small eye of the card, while it is followed. */
    cardMark: 'Suivi dans l’éditeur',
    follows: 'Suit',
    pause: 'Mettre le suivi en pause',
    paused: 'En pause',
    since: { one: '{n} changement depuis', other: '{n} changements depuis' },
    resume: 'Reprendre',
    resumeTip: 'Reprendre le suivi au dernier changement ({key})',
    done: 'Tour fini',
    /** The diff of a turn, the tab's description and the bar's words. */
    turnStart: 'début du tour',
    fromStart: 'Depuis le début du tour',
    inline: 'En ligne',
    sideBySide: 'Côte à côte',
    sides: 'Affichage du diff du tour',
    /** A tab the follow opened while paused, not shown yet. */
    unseen: 'Pas encore vu',
    /** LR-3 (ESC-55): a request to edit, read in the editor before it writes. */
    eyeTipTerminal:
      'Relire en direct : l’éditeur s’ouvre à droite et montre chaque fichier que {name} écrit. Dans sa vue terminal (Vue Claude Code…), ses demandes d’éditer se répondent dans le terminal : rien ne s’y relit avant écriture.',
    proposed: 'Proposé · rien n’est écrit',
    wants: '{name} veut modifier ce fichier',
    wantsMany: '1 demande, {n} fichiers',
    refuse: 'Refuser…',
    refuseSend: 'Refuser',
    refuseCancel: 'Annuler',
    refuseReason: 'Pourquoi ? (facultatif, il le lira)',
    accept: 'Accepter',
    acceptBlocks: { one: 'Accepter {n} bloc', other: 'Accepter {n} blocs' },
    redo: { one: 'Lui demander de refaire sans ce bloc', other: 'Lui demander de refaire sans ces blocs' },
    toldPartial: { one: 'le bloc écarté lui sera dit', other: 'les blocs écartés lui seront dits' },
    toldRedo: 'sa demande est refusée : il refera la modification sans ce que tu écartes',
    allOut: 'Tous les blocs sont écartés : refuse la demande',
    block: 'Bloc {i} sur {n}',
    included: 'Inclus',
    leaveOut: 'Écarter',
    leftOut: 'Écarté',
    /** The conversation's card of the same request. */
    inEditor: 'Ouverte dans l’éditeur, à côté',
    allowedWithout: { one: 'Autorisé sans {n} bloc', other: 'Autorisé sans {n} blocs' },
    redoAsked: { one: 'Refusé : à refaire sans {n} bloc', other: 'Refusé : à refaire sans {n} blocs' },
  },

  /** Garder ou refuser un bloc écrit (LR-4, ESC-56): the line laid above each block of the diff of the turn. */
  review: {
    block: 'Bloc {n} sur {total}',
    toReview: 'À relire',
    kept: 'Gardé',
    refused: 'Refusé, défait sur le disque',
    keep: 'Garder',
    refuse: 'Refuser…',
    undo: 'Annuler',
    reasonPrompt: 'Pourquoi tu le refuses (l’agent le lira)',
    reasonPlaceholder: 'Pourquoi ? Facultatif, l’agent le lira.',
    sendHint: 'Le bloc est défait sur le disque, l’agent le lit sans arrêter son tour.',
    send: 'Refuser et le lui dire ({key})',
    leave: 'Laisser',
    blockRefused: 'Bloc de {file} défait, la note part à l’agent.',
    fileRefused: '{file} remis à son début du tour, la note part à l’agent.',
    refuseFile: 'Refuser le fichier…',
    folded: { one: '{n} ligne ajoutée', other: '{n} lignes ajoutées' },
    unfold: 'Déplier',
    refuseFileTitle: 'Refuser {file} : il revient à son contenu du début du tour',
    refuseNewTitle: 'Refuser {file} : ce nouveau fichier est supprimé',
  },

  /** Les limites de la relecture en direct (LR-6, ESC-58, § 5): the files of the turn the follow lists without opening them. */
  aside: {
    title: { one: '{n} fichier non suivi', other: '{n} fichiers non suivis' },
    tooLarge: 'Trop gros pour le suivre en direct',
    compare: 'Comparer',
    generated: 'Généré · relu d’office',
    image: 'Image',
    beforeAfter: 'Avant / après',
    binary: 'Binaire · {size}',
    refused: 'Refusé, remis à son début du tour',
    refuse: 'Refuser le fichier…',
    reasonPlaceholder: 'Pourquoi ? Facultatif, l’agent le lira.',
    send: 'Refuser et le lui dire',
    cancel: 'Laisser',
    before: 'Avant',
    after: 'Après',
    none: 'Pas là',
    close: 'Fermer',
    imagesOf: '{file}, avant et après le tour',
  },
  /** La relecture du tour (LR-5, ESC-57): the view « Relecture du tour » of VS Code's side bar, the floating bar. */
  turnList: {
    title: 'Relecture du tour',
    summary: { one: '{count} sur {total} relu', other: '{count} sur {total} relus' },
    refusedBlocks: { one: '{count} bloc refusé', other: '{count} blocs refusés' },
    empty:
      'Rien à relire ici : allume « Relire en direct » (l’œil de la conversation) ; les fichiers que l’agent écrit dans son tour viennent dans cette liste.',
    state: {
      toReview: 'à relire',
      reviewed: 'relu',
      partlyRefused: 'refusé en partie',
      refused: 'refusé',
      generated: 'généré',
      outside: 'modifié hors de son tour',
    },
    badge: { one: '{count} fichier à relire', other: '{count} fichiers à relire' },
    toReview: { one: '{count} à relire', other: '{count} à relire' },
    allReviewed: 'Tout est relu',
    at: '{n} sur {total}',
    keepAll: 'Tout garder',
    acceptAll: { one: 'Tout accepter ({count} demande)', other: 'Tout accepter ({count} demandes)' },
    keepAllTip: 'Marquer relus tous les fichiers du tour. Rien ne change sur le disque.',
    acceptAllTip: 'Accepter les demandes d’écriture qui attendent et marquer relus tous les fichiers du tour.',
    next: 'Fichier à relire suivant',
    prev: 'Fichier à relire précédent',
    open: 'Relire {path}',
    bar: 'Relecture du tour de {name}',
    keptFiles: { one: '{count} fichier gardé', other: '{count} fichiers gardés' },
    keptNone: 'Tout était déjà relu',
    acceptedAsks: { one: '{count} demande acceptée', other: '{count} demandes acceptées' },
    left: { one: '{count} fichier écrit depuis reste à relire', other: '{count} fichiers écrits depuis restent à relire' },
  },

  /** The VS Code view, the project's editor (ESC-447). */
  vscode: {
    what: 'VS Code',
    loading: 'Chargement de la vue VS Code…',
    failed: 'La vue VS Code n’a pas démarré : {error}',
    /** The language of Escouade changed after the view started (ESC-472): VS Code takes it when the window reloads. */
    langNote: 'VS Code change de langue au rechargement de la fenêtre.',
    reload: 'Recharger',
    reloadTip: 'Recharger la fenêtre : les fichiers modifiés sont demandés avant, les onglets se rouvrent.',
    /** The changes from the base in the view (ESC-476): its button in the bar, VS Code's commands, its list of the changes. */
    compare: 'Comparer',
    compareTip: 'Comparer « {name} » avec {reference} dans l’éditeur de diff de VS Code',
    compareBase: 'Comparer avec la base',
    compareSaved: 'Comparer avec le fichier enregistré',
    category: 'Escouade',
    changes: 'Changements',
    /** In the list of the changes, when the source has none: `reference` « main », « HEAD »… */
    noChanges: 'Aucun fichier modifié par rapport à la base.',
    /** The tooltip of a letter of the explorer. */
    letter: {
      added: 'Ajouté par rapport à {reference}',
      modified: 'Modifié par rapport à {reference}',
      deleted: 'Supprimé par rapport à {reference}',
      folder: 'Des fichiers modifiés par rapport à {reference}',
    },
    /** The base when its name is not known yet. */
    theBase: 'la base',
  },

  /** The extensions of Open VSX in the VS Code view (ESC-481): searched, downloaded and checked by Escouade. */
  ext: {
    open: 'Extensions',
    openTip: 'Chercher et gérer les extensions d’Open VSX',
    title: 'Extensions',
    source: 'Open VSX',
    close: 'Fermer les extensions',
    search: 'Chercher sur Open VSX',
    searching: 'Recherche…',
    none: 'Aucune extension trouvée pour « {query} ».',
    installed: 'Installées',
    noneInstalled: 'Aucune extension installée.',
    results: 'Résultats',
    verified: 'Vérifié',
    unverified: 'Non vérifié',
    verifiedTip: 'Open VSX a vérifié que cet espace de noms appartient à qui y publie.',
    unverifiedTip: 'Open VSX n’a pas vérifié qui possède cet espace de noms.',
    by: 'par {publisher}',
    version: 'Version {version}',
    downloads: '{count} téléchargements',
    install: 'Installer',
    installing: 'Installation…',
    update: 'Mettre à jour vers {version}',
    enable: 'Réactiver',
    disable: 'Couper',
    remove: 'Retirer',
    back: 'Retour à la liste',
    checkUpdates: 'Rechercher des mises à jour',
    checking: 'Recherche des mises à jour…',
    noUpdates: 'Tout est à jour.',
    updates: 'Mises à jour proposées',
    useTheme: 'Utiliser « {theme} »',
    escouadeTheme: 'Revenir au thème d’Escouade',
    themeOn: 'La vue a le thème « {theme} ».',
    signed: 'Somme SHA-256 et signature d’Open VSX vérifiées par Escouade.',
    thirdParty: 'Ce que montre une fiche vient d’Open VSX : ce sont les données de son éditeur.',
    noReadme: 'Pas de description.',
    readmeFailed: 'La description n’a pas pu être lue.',
    openVsxOnly:
      'Les extensions viennent d’Open VSX seulement. Escouade télécharge chacune, vérifie sa somme et sa signature, et ne fait tourner que les extensions déclaratives (thèmes, grammaires, extraits, langages, icônes).',
    imposed: 'Liste permise imposée {by}.',
    private:
      '« {name} » est un projet privé : Escouade ne demande rien à Open VSX depuis cette vue (ni recherche, ni fiche, ni mise à jour). Les extensions déjà installées marchent.',
    installedOk: '« {name} » est installée.',
    updatedOk: '« {name} » est passée en version {version}.',
    removedOk: '« {name} » est retirée.',
    trust: {
      title: 'Faites-vous confiance à l’éditeur « {publisher} » ?',
      verified: 'Open VSX a vérifié son espace de noms « {namespace} ».',
      unverified: 'Open VSX n’a pas vérifié son espace de noms « {namespace} » : n’importe qui a pu le prendre.',
      body: 'Ses extensions pourront s’installer sans que la question revienne. Escouade vérifie toujours la somme et la signature de chacune.',
      yes: 'Faire confiance et installer',
      no: 'Annuler',
    },
    status: {
      active: 'Active',
      off: 'Coupée',
      refused: 'Non permise',
      waitsHost: 'En attente de l’hôte',
      needsNode: 'Demande Node',
    },
    brings: {
      themes: { one: '{count} thème', other: '{count} thèmes' },
      iconThemes: { one: '{count} thème d’icônes', other: '{count} thèmes d’icônes' },
      grammars: { one: '{count} grammaire', other: '{count} grammaires' },
      snippets: { one: '{count} lot d’extraits', other: '{count} lots d’extraits' },
      languages: { one: '{count} langage', other: '{count} langages' },
    },
  },

  /** The previews of the VS Code view (ESC-473): images, audio and video, PDF, Word, Markdown, tables. */
  preview: {
    what: 'Aperçu',
    label: {
      image: 'Aperçu de l’image',
      audio: 'Lecteur audio',
      video: 'Lecteur vidéo',
      pdf: 'Lecteur de PDF',
      docx: 'Aperçu du document Word',
      markdown: 'Aperçu Markdown',
      csv: 'Aperçu en tableau',
      none: 'Pas d’aperçu',
    },
    command: {
      showPreview: 'Ouvrir l’aperçu',
      showPreviewToSide: 'Ouvrir l’aperçu sur le côté',
      showTable: 'Ouvrir l’aperçu en tableau',
    },
    titleOf: 'Aperçu {name}',
    markdownOf: 'Aperçu de {name}',
    loading: 'Chargement de l’aperçu…',
    failed: 'L’aperçu de ce fichier ne s’affiche pas : {error}',
    tooBig: 'Ce fichier est trop gros pour son aperçu ({size} ; {max} au plus).',
    readOnly: 'Lecture seule',
    zoomIn: 'Zoom avant',
    zoomOut: 'Zoom arrière',
    fit: 'Ajuster',
    actual: 'Taille réelle',
    imageSize: '{width} × {height} px',
    imageBroken: 'Cette image ne s’affiche pas : le fichier est abîmé, ou cette fenêtre ne lit pas son format.',
    mediaBroken: 'Ce fichier ne se lit pas dans cette fenêtre : son format ou son codec n’y est pas pris en charge.',
    source: 'Source',
    sourceBeside: 'Source à côté',
    remoteOf: 'Image de {host}, non chargée',
    remoteShow: 'Afficher l’image',
    imageOff: 'Image non affichée : {src}',
    imageMissing: 'Image introuvable dans la source : {src}',
    rows: { one: '{count} ligne', other: '{count} lignes' },
    moreRows: { one: '… et {count} ligne de plus, non affichée.', other: '… et {count} lignes de plus, non affichées.' },
    pdf: {
      page: 'Page',
      of: 'sur {count}',
      zoom: 'Zoom',
      fitWidth: 'Largeur de la page',
      fitPage: 'Page entière',
      find: 'Rechercher dans le PDF',
      findPrev: 'Résultat précédent',
      findNext: 'Résultat suivant',
      matchAt: '{current} sur {total}',
      noMatch: 'Aucun résultat',
      password: 'ce PDF est protégé par un mot de passe.',
    },
    docx: {
      notZip: 'ce fichier n’est pas un document Word lisible.',
      tooBig: 'ce document se décompresse en plus de {max}.',
    },
    none: {
      title: 'Pas d’aperçu pour les fichiers .{ext}',
      office: 'Escouade n’a pas encore d’aperçu de ce format bureautique.',
      legacy: 'C’est un ancien format binaire, qu’Escouade ne sait pas lire.',
      sheet: 'Escouade n’a pas encore d’aperçu des classeurs ; un tableau en .csv a le sien.',
      tiff: 'Cette fenêtre ne sait pas afficher les images TIFF.',
      openAsText: 'Ouvrir comme texte',
    },
  },

  /** What is asked before closing what shows files modified in the VS Code view (ESC-464): the view, its pane, a project, the app. */
  unsaved: {
    titleOne: 'Enregistrer les modifications de « {name} » ?',
    title: { one: 'Enregistrer les modifications de {count} fichier ?', other: 'Enregistrer les modifications de {count} fichiers ?' },
    bodyOne: 'Tes modifications de « {name} » seront perdues si tu ne les enregistres pas.',
    body: 'Tes modifications seront perdues si tu ne les enregistres pas : {names}.',
    save: 'Enregistrer',
    saveAll: 'Tout enregistrer',
    dontSave: 'Ne pas enregistrer',
    notSaved: 'Un fichier n’a pas été enregistré : rien n’est fermé. Regarde-le dans la vue VS Code.',
  },

  /** The left column: the files and the search. */
  side: {
    viewLabel: 'Vue de la colonne',
    searchFiles: 'Rechercher dans les fichiers',
    searchFilesKey: 'Rechercher dans les fichiers ({key})',
    newFile: 'Nouveau fichier',
    newFolder: 'Nouveau dossier',
    widthLabel: 'Largeur de la colonne des fichiers',
  },

  /** The right-click menu of the tree. */
  menu: {
    newFile: 'Nouveau fichier…',
    newFolder: 'Nouveau dossier…',
    openTerminal: 'Ouvrir un terminal ici',
    /** Shows the file or folder selected in the system's file manager, named as the system names it. */
    reveal: { windows: 'Afficher dans l’Explorateur', mac: 'Afficher dans le Finder', linux: 'Ouvrir le dossier contenant' },
    /** The same from the free space: the folder of the source opens, not the one holding it. */
    revealRoot: { windows: 'Afficher dans l’Explorateur', mac: 'Afficher dans le Finder', linux: 'Ouvrir le dossier' },
    rename: 'Renommer…',
    /** The Delete key, as written on the keyboard (shown in the menu). */
    deleteKey: 'Suppr',
    /** The same on macOS: Cmd+Backspace, as the Mac's menus write it. */
    deleteKeyMac: '⌘⌫',
    copyRelativePath: 'Copier le chemin relatif',
  },

  /** The line above the text: how the file differs from its reference version (`reference`: « main », « HEAD »…). */
  diff: {
    newFile: 'Nouveau fichier · absent de {reference}',
    /** « 5 lignes » in green, then « modifiées par rapport à main ». */
    changedCount: { one: '{n} ligne', other: '{n} lignes' },
    changedVs: { one: 'modifiée par rapport à {reference}', other: 'modifiées par rapport à {reference}' },
    same: 'Identique à {reference}',
    show: 'Voir les changements',
  },

  /** The banner when the file changed on the disk or was deleted. */
  banner: {
    newerOnDisk: 'Le fichier a encore changé sur le disque : la comparaison montre sa nouvelle version.',
    comparing: 'Comparaison avec la version du disque.',
    changed: 'Ce fichier a changé sur le disque.',
    reload: 'Recharger',
    compare: 'Comparer',
    keepMine: 'Garder ma version',
    deleted: 'Ce fichier a été supprimé.',
    recreate: 'Le recréer en enregistrant',
  },

  /** What is asked before a tab with unsaved changes closes. */
  save: {
    title: 'Enregistrer « {name} » ?',
    body: 'Ses modifications seront perdues si tu ne les enregistres pas.',
    dontSave: 'Ne pas enregistrer',
  },

  /** What is asked before a file or a folder of the tree goes to the trash. */
  remove: {
    title: 'Supprimer « {name} » ?',
    bodyFile: 'Il part dans la corbeille.',
    /** `n`: the files the folder holds. */
    bodyFolderFiles: {
      one: 'Le dossier et son fichier partent dans la corbeille.',
      other: 'Le dossier et ses {n} fichiers partent dans la corbeille.',
    },
    bodyFolderEmpty: 'Le dossier part dans la corbeille.',
  },

  /** What the pane says in place of the text. */
  empty: {
    selectFile: 'Sélectionne un fichier dans l’arborescence.',
    binary: 'Fichier binaire : pas d’aperçu.',
    tooLarge: 'Fichier trop volumineux pour l’éditeur ({size}).',
    missing: 'Ce fichier n’existe pas (ou plus).',
  },

  /** The status bar under the text (the encoding and the end of lines are written the same in every language). */
  status: {
    position: 'Ln {line}, Col {col}',
    tabs: 'Tabulations',
    spaces: 'Espaces : {size}',
  },

  tabs: {
    label: 'Fichiers ouverts',
    close: 'Fermer {name}',
    /** `folder` tells two tabs of the same name apart. */
    closeIn: 'Fermer {name} · {folder}',
    closeUnsaved: 'Fermer (non enregistré)',
  },

  /** The field naming a new file or folder, and renaming one, in the tree. */
  newField: {
    fileName: 'Nom du nouveau fichier',
    folderName: 'Nom du nouveau dossier',
    rename: 'Renommer « {name} »',
  },

  tree: {
    ignoredByGit: 'Ignoré par git',
  },

  /** The source of the editor: the project's branch, or the worktree of an agent. */
  source: {
    /** The name of the branch when git gives none. */
    noBranch: 'projet',
    label: 'Source : {name}',
    kindWorktree: 'worktree',
    kindBranch: 'branche',
    projectBranch: 'Branche du projet · {path}',
    delta: 'Δ {count}',
    clean: 'propre',
    worktree: 'worktree · {name}',
    branch: 'branche · {name}',
  },

  /** Counts of the tree and of the searches; `n` is `count` written with its thousands apart. */
  count: {
    files: { one: '{n} fichier', other: '{n} fichiers' },
    results: { one: '{n} résultat', other: '{n} résultats' },
    changes: { one: '{n} modif.', other: '{n} modif.' },
    listTruncated: 'liste tronquée',
  },

  /** The places a followed identifier may lead to. */
  targets: {
    title: 'Définitions de « {label} »',
  },

  /** Added to the question of a deletion that loses unsaved files (the sentence is added to a text). */
  lossNotice: {
    one: '{count} fichier non enregistré dans l’éditeur sera perdu.',
    other: '{count} fichiers non enregistrés dans l’éditeur seront perdus.',
  },

  buffers: {
    /** After « Comparaison impossible : ». */
    diskNotText: 'la version du disque n’est pas du texte',
  },

  rename: {
    openUnsaved: '« {name} » est ouvert avec des modifications non enregistrées.',
  },

  /** Why a name typed in the tree is refused. */
  name: {
    startsWithSlash: 'Un nom ne peut pas commencer par une barre oblique.',
    endsWithFile: 'Le nom doit finir par celui d’un fichier.',
    endsWithDir: 'Le nom doit finir par celui d’un dossier.',
    invalidFile: '« {name} » n’est pas un nom de fichier valide.',
    invalidDir: '« {name} » n’est pas un nom de dossier valide.',
    intoItself: 'Un dossier ne peut pas aller dans lui-même.',
    isAFile: '« {name} » est un fichier.',
    exists: '« {name} » existe déjà à cet endroit.',
    existsIgnored: '« {name} » existe déjà à cet endroit (ignoré par git).',
  },

  /** The button of a block of the text compared with another version (and CodeMirror's « Revert this chunk »). */
  compare: {
    revertBlock: 'Annuler ce bloc',
    takeBlock: 'Prendre ce bloc',
  },

  language: {
    /** A file whose language is not known. */
    text: 'Texte',
  },

  /** « Rechercher dans les fichiers », in the left column. */
  search: {
    invalidRegex: 'Expression régulière invalide.',
    title: 'Recherche',
    caseSensitive: 'Respecter la casse',
    wholeWord: 'Mot entier',
    regex: 'Expression régulière',
    results: 'Résultats',
    searching: 'Recherche…',
    /** `results` and `files` are counts written out (« 3 résultats », « 2 fichiers »). */
    found: '{results} dans {files}',
    none: 'Aucun résultat.',
    timedOut: 'Recherche arrêtée après 10 s : résultats partiels.',
    truncated: 'Résultats limités aux {max} premiers.',
    fileRow: '{name}, {results}',
    fileRowIn: '{name}, {dir}, {results}',
    lineRow: 'Ligne {line} : {text}',
  },

  /** « Ouvrir un fichier » (Ctrl+P). */
  quickOpen: {
    title: 'Ouvrir un fichier',
    placeholder: 'Nom du fichier, ou nom:42 pour une ligne',
    loading: 'Chargement des fichiers…',
    noMatch: 'Aucun fichier ne correspond.',
    firstResults: 'Les {max} premiers résultats : précise ta recherche.',
    opensAtLine: 'ouvre à la ligne {line}',
    listTruncated: 'liste tronquée',
    ignored: 'ignoré par git',
    keyChoose: 'choisir',
    keyOpen: 'ouvrir',
    keyClose: 'fermer',
  },

  /** The search in the file, floating over the text. */
  find: {
    label: 'Rechercher dans le fichier',
    find: 'Rechercher',
    replace: 'Remplacer',
    /** `i`: the match the cursor is on, `n`: how many there are (« 1000+ » past a thousand). */
    of: '{i} sur {n}',
    total: { one: '{n} résultat', other: '{n} résultats' },
    none: 'Aucun résultat',
    matchCase: 'Respecter la casse',
    regexp: 'Expression régulière',
    wholeWord: 'Mot entier',
    previous: 'Précédent',
    next: 'Suivant',
    close: 'Fermer',
    replaceOne: 'Remplacer',
    replaceAll: 'Tout',
    replaceAllLabel: 'Tout remplacer',
  },

  /** CodeMirror's own texts (search panel, merge view), by the English phrase it asks with. */
  cm: {
    accept: 'Accepter',
    reject: 'Rejeter',
    unchangedLines: '$ lignes inchangées',
    find: 'Rechercher',
    replace: 'Remplacer',
    next: 'suivant',
    previous: 'précédent',
    all: 'tout',
    matchCase: 'respecter la casse',
    byWord: 'mot entier',
    regexp: 'expression régulière',
    replaceVerb: 'remplacer',
    replaceAll: 'tout remplacer',
    close: 'fermer',
    currentMatch: 'occurrence courante',
    replacedMatches: '$ remplacements',
    replacedOnLine: 'remplacé à la ligne $',
    onLine: 'à la ligne',
    goToLine: 'Aller à la ligne',
    go: 'aller',
  },
} as const satisfies Tree;
