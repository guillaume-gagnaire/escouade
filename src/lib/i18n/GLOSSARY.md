# Glossaire de l’interface

Les mots d’Escouade et leur traduction fixe : un même mot français se traduit toujours de la même façon, dans la fenêtre comme dans les textes du backend (`tr!`) et sur le site. Le mode d’emploi des catalogues est dans `README.md`, à côté.

Chaque tâche ajoute ses mots **dans sa section** (en bas), pour que les tâches menées en parallèle n’écrivent jamais les mêmes lignes. Les sections communes (en haut) ne bougent plus sans l’accord du contrôleur.

## Ton et typographie

- **Français :** tutoiement, phrases simples et concrètes, sans emphase ; apostrophe typographique ’ et guillemets « » (avec espaces insécables, comme le code existant).
- **Anglais :** même ton, « you » ; impératif pour les actions ; majuscule au premier mot seulement (« Add an account », pas « Add An Account ») ; apostrophe typographique ’ et guillemets “ ”.
- Une phrase entière par clé, jamais de morceaux recollés : l’ordre des mots change d’une langue à l’autre. Un mot de balisage au milieu d’une phrase passe par `<Rich k="…">`.
- « Aucun … » / « Rien à … » se disent « No … » / « Nothing to … ».
- Unités : les durées relatives s’écrivent avec une espace (« 5 min ago », « 3 h ago », « 4 days ago » ; « il y a 5 min ») ; les comptes à rebours et les durées sont compacts (« 4d 12h », « 1h48 », « 5m 12s » ; « 4j 12h »). Tout passe par `format.ts`.

## Noms propres (jamais traduits)

| Français | Anglais |
|---|---|
| Escouade | Escouade |
| Kanban | Kanban |
| Claude, Claude Code | Claude, Claude Code |
| Jira, Trello, GitHub, GitHub Issues | Jira, Trello, GitHub, GitHub Issues |
| isola | isola |

Un texte qui parle d’un agent le nomme comme son harness (ESC-31) : `{engine}`, le nom de ses agents (« {engine} attend ta réponse », `speakerOf` de `lib/engines.ts` : « Claude » pour Claude Code), ou `{harness}`, le nom du harness lui-même (« la session {harness} », `engineName`). Un texte qui vaut pour tous les agents dit « les agents » (« Langue des textes rédigés par les agents »). « Claude » écrit tel quel ne reste que pour Claude lui-même : comptes Claude, Remote Control, vue Claude Code et ce qui n’existe que chez lui (tâches de fond, sous-agents).

## Mots de l’app

| Français | Anglais | Note |
|---|---|---|
| agent | agent | |
| projet | project | |
| ticket | ticket | |
| worktree | worktree | |
| pilote auto | autopilot | |
| pilote auto en pause | autopilot paused | |
| en boucle | looping | un agent, un ticket |
| place (libre) | (free) slot | « 3 places libres » → “3 free slots” |
| Vue d’ensemble | Overview | |
| Réglages | Settings | |
| réglages du projet | project settings | |
| Éditeur | Editor | |
| onglet | tab | |
| arborescence | file tree | |
| source (de l’éditeur) | source | le projet ou le worktree d’un agent |
| Historique | History | |
| Non commités | Uncommitted | |
| Non enregistré / Enregistré | Unsaved / Saved | |
| Modifié / Ajouté / Supprimé | Modified / Added / Deleted | état git d’un fichier |
| commit, commiter | commit | |
| merger | merge | |
| pousser | push | |
| pull request (PR) | pull request (PR) | |
| branche, branche cible | branch, target branch | |
| conflit | conflict | |
| rebase | rebase | |
| dépôt | repository | |
| diff | diff | |
| tour | turn | d’une conversation |
| outil | tool | |
| conversation | conversation | |
| Réfléchit | Thinking | |
| question / réponse | question / answer | |
| autorisation, demande d’autorisation | permission, permission request | |
| Toujours autoriser | Always allow | carte de permission |
| Autoriser / Refuser | Allow / Deny | carte de permission |
| consignes | instructions | données à Claude |
| pièce jointe | attachment | |
| brouillon | draft | |
| file d’attente | queue | |
| étiquette | label | Jira, GitHub… |
| jeton | token | d’une intégration, d’une API |
| tokens | tokens | consommés par Claude |
| modèle | model | |
| effort | effort | |
| mode de permission | permission mode | |
| Coût | Cost | |
| quota | quota | |
| fenêtre de 5 h | 5-hour window | quota |
| hebdomadaire, Hebdo | weekly, Weekly | quota |
| 5h / 7j | 5h / W | libellés compacts des quotas |
| remise à zéro, réinitialisation | reset | quota, compteur |
| limite d’usage | usage limit | |
| reprise, reprise automatique | resume, auto-resume | après la limite d’usage |
| Pause au-delà du quota | Pause above quota | |
| Préparation / Démontage | Setup / Teardown | étapes d’un worktree, d’un lancement de test |
| critères | criteria | d’un ticket |
| Bilan des critères | Criteria report | |
| boucles | loops | d’un ticket |
| Valider (un ticket) | Approve | |
| Renvoyer (un ticket) | Send back | |
| Remplir automatiquement | Fill in automatically | |
| commande de lancement | launch command | |
| lancement de test | test launch | |
| Lancer (une commande) | Run | |
| Relancer (une commande) | Restart | |
| Lancer (un ticket) | Start | |
| Stopper | Stop | |
| journal (d’un lancement) | log | |
| terminal | terminal | |
| notification | notification | |
| mise à jour | update | |
| redémarrer | restart | l’app |
| compte | account | compte Claude |
| serveur MCP | MCP server | |
| statut d’un agent : En cours / Question / Prêt / Terminé / Erreur | Running / Question / Ready / Done / Error | « En cours » est « In progress » pour une colonne du Kanban, « Running » pour un agent (carte, en-tête de la conversation) |

## Colonnes du Kanban

| Français | Anglais | Id |
|---|---|---|
| À faire | To do | `todo` |
| En cours | In progress | `doing` |
| À tester | To review | `review` |
| Terminé | Done | `done` |

## Touches

| Français | Anglais |
|---|---|
| Ctrl | Ctrl |
| Maj | Shift |
| Entrée | Enter |
| Échap | Esc |
| Alt | Alt |

`keyLabel` (`src/lib/platform.ts`) écrit les touches d’un raccourci dans la langue de l’interface : on peut lui donner `Ctrl+Shift+F` ou `Ctrl+Maj+F`, `Ctrl+Enter` ou `Ctrl+Entrée` (écrire les nouveaux en anglais).

## L2 — langues, menus natifs

| Français | Anglais | Note |
|---|---|---|
| Application | Application | onglet des réglages |
| Langue de l’interface | Interface language | |
| Langue des textes rédigés par les agents | Language of texts written by the agents | |
| Système (Français) | System (French) | la langue du système, nommée dans celle de l’interface |
| Comme l’interface | Same as the interface | |
| Français, English | Français, English | une langue proposée est écrite dans elle-même (`LANG_NAMES`) |
| Afficher / Recharger l’interface / Quitter | Show / Reload the interface / Quit | menu de l’icône de la barre des tâches |
| Recharger / Annuler | Reload / Cancel | les deux boutons du dialogue natif qui demande avant de recharger l’interface, quand des fichiers de l’éditeur ne sont pas enregistrés |
| agent en attente | agent waiting | infobulle de l’icône |
| À propos d’Escouade, Masquer Escouade, Masquer les autres, Tout afficher, Quitter Escouade | About Escouade, Hide Escouade, Hide Others, Show All, Quit Escouade | menu de l’app sous macOS : les mots et les majuscules de macOS |
| Édition : Annuler, Rétablir, Couper, Copier, Coller, Tout sélectionner | Edit: Undo, Redo, Cut, Copy, Paste, Select All | idem |
| Fenêtre : Placer dans le Dock, Réduire/Agrandir, Fermer | Window: Minimize, Zoom, Close | idem |

## L3 — editor

| Français | Anglais | Note |
|---|---|---|
| Nouveau fichier / Nouveau dossier | New file / New folder | arborescence, menu |
| Ignoré par git | Ignored by git | fichier de l’arborescence |
| Voir les changements | Show changes | le texte comparé à sa version de référence |
| Comparer | Compare | le fichier comparé à la version du disque |
| Recharger | Reload | |
| Garder ma version | Keep my version | |
| bloc (d’une comparaison) | block | « Annuler ce bloc » → “Revert this block”, « Prendre ce bloc » → “Take this block” ; remplace le « chunk » de CodeMirror |
| corbeille | trash | « Il part dans la corbeille. » → “It goes to the trash.” |
| propre (un worktree sans modification) | clean | |
| modif. | change(s) | « 4 modif. » → “4 changes” |
| liste tronquée | list truncated | l’arborescence trop grande pour être lue en entier |
| Tabulations / Espaces | Tabs / Spaces | l’indentation, dans la barre d’état |
| Texte | Plain text | langue d’un fichier inconnu |
| Définitions | Definitions | liste des endroits où mène un identifiant |
| Suppr | Del | la touche, dans le menu de l’arborescence |
| Afficher dans l’Explorateur / Afficher dans le Finder / Ouvrir le dossier contenant | Reveal in File Explorer / Reveal in Finder / Open containing folder | menu de l’arborescence, nommé comme le système (Windows, macOS, Linux) ; sur l’espace libre sous Linux, « Ouvrir le dossier » → “Open the folder” |
| gestionnaire de fichiers | file manager | l’Explorateur, le Finder ou celui du bureau Linux, quand le texte vaut pour les trois |

## L4 — settings

| Français | Anglais | Note |
|---|---|---|
| Réseau / À propos | Network / About | onglets des réglages (les autres : Application, Claude Code, Notifications, Projets → Projects, Kanban, Intégrations → Integrations, Terminaux → Terminals) |
| Identité | Identity | le groupe « Nom, dossier, couleur » d’un projet |
| Zone sensible | Danger zone | « Fermer le projet » |
| Lancement (section des commandes de lancement) | Launch | la section de la barre latérale et du projet ; « Lancement de test » reste Test launch |
| Rédigé par l’agent / Direct, avec un message proposé | Written by the agent / Direct, with a suggested message | qui écrit les commits d’un projet |
| Remplacer les commandes / Ignorer | Replace the commands / Ignore | la proposition de Claude, lue en entier avant d’être prise |
| proposé, proposition (de Claude) | suggested, suggestion | « 2 commandes proposées » → “2 commands suggested” |
| écarté (une commande refusée pour ce qu’elle cacherait) | left out | « 1 écartée » → “1 left out” |
| vide = … | blank = … | ce que fait un champ laissé vide |
| introuvable | not found | un shell, un exécutable |
| Sous-dossier | Subfolder | le dossier, dans le worktree ou le projet, où une commande tourne |
| Me prévenir pour / Canaux | Notify me about / Channels | notifications |
| Processus (inactifs) | Processes (idle) | « Arrêter les processus des agents inactifs » → “Stop idle agent processes” |
| Ignorer la vérification des certificats TLS | Skip TLS certificate verification | |
| Exclusions (du proxy) | Exclusions | la liste NO_PROXY |
| Données locales | Local data | |

## L5 — integrations, boardSettings

| Français | Anglais | Note |
|---|---|---|
| Comptes connectés | Connected accounts | Jira, Trello, GitHub |
| Connecter / Déconnecter | Connect / Disconnect | un compte |
| trousseau (du système) | system keychain | là où le système garde les jetons |
| source (liée) | (linked) source | le projet Jira, le tableau Trello ou le dépôt GitHub associé à un projet d’Escouade |
| Projet / Tableau / Dépôt | Project / Board / Repository | ce que chaque service appelle l’endroit de ses tickets |
| Correspondance des statuts | Status mapping | l’état que prend le ticket externe selon la colonne |
| statut (d’un ticket externe) | status | |
| Commenter | Comment | un commentaire écrit sur le ticket externe |
| étiqueté | labeled | tickets importés par leur étiquette |
| Valider et merger / Valider + PR / Valider et pousser | Approve and merge / Approve + PR / Approve and push | le bouton d’un ticket « À tester » |
| Laisser en l’état | Leave as is | ce que fait « Valider » quand rien n’est fusionné ni poussé |
| Stratégie (de merge) | Strategy | Merge commit / Squash / Rebase restent tels quels |
| En cas de conflit | On conflict | Me demander / L’agent résout / Annuler → Ask me / Let the agent resolve / Cancel |
| En parallèle | In parallel | le nombre d’agents qui prennent des tickets en même temps |
| Relancer les tests avant | Re-run the tests first | |
| Commande de tests | Test command | |
| Message de commit généré | Generated commit message | |
| Pris dès qu’une place se libère | Picked up as soon as a slot is free | un ticket « À faire » |
| attend (un ticket attend un autre) | waits for / is waiting for | « DEM-5 attend DEM-3 » |
| Synchronisation | Sync | le groupe des réglages qui répercute le Kanban sur les tickets externes |
| Import automatique | Automatic import | |
| Vérifier toutes les | Check every | « Vérifier toutes les 15 min » → “Check every 15 min” |
| PR en brouillon | Draft PR | |

## L6 — board, stats

| Français | Anglais | Note |
|---|---|---|
| Après validation | After approval | résumé de ce que fait « Valider », dans l’en-tête du Kanban |
| Passer en tête | Move to top | menu d’un ticket à faire |
| Après (un ticket) | After | les tickets que celui-ci attend |
| Boucles max | Max loops | |
| Critères d’acceptation | Acceptance criteria | le formulaire d’un ticket |
| Objectif partiel | Partial goal | |
| Modèle de ce ticket : Opus, effort Max (avant celui du Kanban) | This ticket’s model: Opus, effort Max (over the Kanban’s) | l’étiquette d’une carte dont le ticket a son propre modèle ou effort (donnés par `start_ticket` du serveur MCP), à côté de sa clé : « Opus · Max » |
| Ce qui a été fait | What was done | |
| Avancement | Progress | |
| Resynchroniser | Resync | ticket importé |
| Lancer quand même | Start anyway | |
| L’agent résout | Let the agent resolve | conflit de merge |
| Tester (▶) | Test | lancement de test |
| Arrêter (les tests) | Stop | |
| Abandonner (les modifications) | Discard | |
| Abandonner les modifications ? | Discard your changes? | |
| Entrée / Cache / Sortie | Input / Cache / Output | les séries de tokens |
| prompt | prompt | |
| Tout voir / Réduire | Show all / Show less | les listes des statistiques |
| Jour / Semaine / Mois | Day / Week / Month | la période des statistiques |

## L7 — nav, git

| Français | Anglais | Note |
|---|---|---|
| Cet agent / Tout le projet | This agent / Whole project | les deux portées du panneau des fichiers non commités |
| Voir le diff | Show diff | bouton du panneau des fichiers |
| Commit… / Commit tout… | Commit… / Commit all… | « Commiter » (le bouton de la fenêtre de commit) → “Commit” |
| Régénérer | Regenerate | le message de commit proposé par Haiku |
| Unifié / Côte à côte | Unified / Side by side | les deux présentations d’un diff |
| Jamais commité | Never committed | les fichiers copiés dans les worktrees que le commit laisse de côté |
| Abandonner les modifications | Discard changes | menu d’un fichier non commité et sa confirmation |
| Basculer (sur la branche de base) | Switch (to the base branch) | avant un merge : « Basculer et merger » → “Switch and merge” |
| Squash (un seul commit) | Squash (a single commit) | option du merge |
| Archiver / Restaurer / Archivés | Archive / Restore / Archived | un agent |
| Dupliquer la conversation | Duplicate the conversation | menu d’un agent |
| remote control | remote control | écrit en minuscules, comme dans la conversation |
| activé à la main / par le réglage du projet / par le réglage de tous les agents | turned on by hand / by the project’s setting / by the setting for all agents | d’où vient le remote control d’un agent, à la fin de l’infobulle de son icône ; « Remote control pour tous les agents » → “Remote control for all agents”, « … pour les agents de ce projet » → “… for this project’s agents” (réglages) |
| Terminaux / terminal terminé | Terminals / exited | un terminal dont le shell s’est arrêté |
| À voir (un agent à regarder) | Needs a look | l’info-bulle d’un onglet de projet qui clignote |
| Réduire / Agrandir / Restaurer (la fenêtre) | Minimize / Maximize / Restore | boutons de la barre de titre |
| Dans le worktree d’un agent | In an agent’s worktree | entrée du menu du + des Terminaux : son sous-menu liste les agents du projet qui ont un worktree, pour y ouvrir un terminal |

## L8 — conv, composer

| Français | Anglais | Note |
|---|---|---|
| sous-agent | subagent | |
| tâche de fond | background task | |
| Bas / Moyen / Élevé / Très élevé / Max | Low / Medium / High / Very high / Max | niveaux d’effort |
| Demander / Plan / Édits auto / Bypass | Ask / Plan / Accept edits / Bypass | modes de permission (« Auto » reste « Auto ») |
| Approuver le plan | Approve the plan | carte de permission d’un plan |
| Continuer à planifier | Keep planning | refus d’un plan |
| Valider (les réponses à une question) | Submit | carte de question |
| Tester | Test | bouton d’un agent, lance son worktree |
| Préparer le lancement | Prepare launch | |
| Disposition | Layout | classique / côte à côte → classic / side by side |
| archivé | archived | |
| Terminal | Terminal | bouton de l’en-tête d’un agent à worktree : ouvre un terminal dans son worktree |

## L9 — runs, shell

| Français | Anglais | Note |
|---|---|---|
| Lancement (la section des commandes) | Launch | comme dans les réglages : « Commandes de lancement… » → “Launch commands…” |
| Tout lancer / Tout arrêter | Run all / Stop all | |
| Proposer des commandes | Suggest commands | |
| Configurer | Configure | |
| prêt / en cours / arrêt… / arrêté / terminé / planté | ready / running / stopping… / stopped / done / crashed | l’état d’une commande de lancement, en minuscules (« planté (code 2) » → “crashed (code 2)”) |
| recette | recipe | les commandes que l’agent propose pour tester son travail |
| Préparation n / processus n | Setup n / process n | les noms donnés aux étapes d’une recette quand l’agent n’en a pas donné |
| non attendu | skipped | une étape qu’un test en échec n’attend plus |
| Rouvrir | Reopen | le navigateur d’un test |
| Voir le log / Voir les logs | View log / View logs | |
| racine du worktree | worktree root | |
| Processus terminé | Process exited | un terminal dont le shell s’est arrêté |
| Aperçu de l’onglet | Tab preview | fenêtre d’un nouveau projet |
| Nouveautés (d’une version) | What’s new | notes d’une mise à jour |
| prête · Redémarrer (mise à jour) | ready · Restart | barre d’état |
| Quitter quand même | Quit anyway | quand des fichiers ne sont pas enregistrés |

## L10 — errors, backend

| Français | Anglais | Note |
|---|---|---|
| introuvable | not found | « {path} introuvable » → “{path} not found” ; une erreur du backend, en minuscules comme en français |
| existe déjà | already exists | |
| en lecture seule | read-only | |
| chemin hors du dossier | path outside the folder | |
| racine (de la source) | root (of the source) | |
| dépôt distant / branche distante | remote / remote branch | « Plusieurs dépôts distants » → “Several remotes” |
| tirer (des commits) | pull | « 3 commits à tirer » → “3 commits to pull” |
| Fetch terminé | Fetch done | |
| Déjà à jour | Already up to date | |
| mettre de côté (des modifications) | stash | |
| HEAD détachée | detached HEAD | |
| janv., févr. … / S12 / 27/09 | Jan, Feb … / W12 / Sep 27 | les étapes des statistiques, écrites par le backend |
| Autoriser Bash : npm test ? | Allow Bash: npm test? | notification du système ; « Approuver le plan » → “Approve the plan” |
| Tâche terminée | Task done | notification du système |
| activité d’un agent : Lit, Cherche, Modifie, Écrit, Lance, Délègue, Rédige, Réfléchit | Reading, Searching, Editing, Writing, Running, Delegating, Replying, Thinking | le verbe seul est le début du verbe suivi de ce qu’il touche (« Lit src/a.ts » → “Reading src/a.ts”) |
| Contexte compacté / Nouvelle conversation Claude (contexte vidé) | Context compacted / New Claude conversation (context cleared) | notices de la conversation |
| Implémentation conforme au ticket / Tests verts | Implementation matches the ticket / Tests pass | critères par défaut d’un ticket |
| aucun ticket ne démarre | no tickets will start | ce que dit le Kanban (`BoardIssue`), comme `board.claudeMissing` |
| Interrompu / Erreur : … / Bilan des critères manquant | Interrupted / Error: … / Criteria report missing | pourquoi un ticket est bloqué |
| Validation… / Validation interrompue / Validation en cours | Approving… / Approval interrupted / Approval under way | l’étape d’un ticket « À tester » qu’on valide |
| prêt à tester / bloqué | ready to review / blocked | notification d’un ticket |
| ⤵ Mergé dans … / ⇡ Poussé sur … / ◇ Laissé dans le worktree / ∅ Aucune modification | ⤵ Merged into … / ⇡ Pushed to … / ◇ Left in the worktree / ∅ No changes | ce que devient un ticket validé |
| recette (de lancement) | recipe | ce que l’agent propose pour lancer son worktree |
| (copie), (copie 2) | (copy), (copy 2) | le nom d’un agent dupliqué |
| La préparation / le démontage du worktree a échoué sur … | The worktree setup / the worktree teardown failed on … | |
| Worktree préparé (3 commandes, 12 s). | Worktree set up (3 commands, 12 s). | |
| Ko / Mo | KB / MB | tailles écrites par le backend |
| Assignés à moi / Sprint actif / À faire / Mes cartes | Assigned to me / Active sprint / To do / My cards | filtres de l’import |
| Ouverte / Fermée | Open / Closed | états d’une issue GitHub |
| Carte | Card | type d’un ticket Trello dans l’import ; « Tâche », « Sous-tâche » de Jira restent “Task”, “Sub-task” |
| Non assigné(e) | Unassigned | |
| refuse ces identifiants / refuse l’accès / limite les requêtes | refuses these credentials / denies access / limits the requests | refus d’un service (401, 403, 429) |
| injoignable / réponse illisible | can’t be reached / unreadable answer | |
| trousseau du système illisible | the system keychain can’t be read | |
| Synchro interrompue | Sync interrupted | |
| Plus tard | Later | bouton de la notification d’un redémarrage pour une mise à jour |
| Enregistre d’abord tes fichiers | Save your files first | |
| shell « … » introuvable | shell “…” not found | |
| terminal fermé | terminal closed | |

## L11 — textes pour Claude

Ce qu’Escouade dit à Claude ou lui fait écrire suit « Langue des textes rédigés par Claude » (`Core::lang().claude` côté Rust, `tIn(app.lang.claude, …)` côté fenêtre). Les clés du JSON que le code relit dans ses réponses restent les mêmes dans les deux langues : `criteres`, `n`, `ok`, `note`, `avancement`, `lancement`, `preparation`, `processus`, `nom`, `commande`, `dossier`, `env`, `url`, `ouvrir`, `demontage`, `commandes`, et la clôture ```` ```escouade ````.

| Français | Anglais | Note |
|---|---|---|
| Tu travailles en autonomie sur le ticket … | You are working autonomously on Escouade ticket … | protocole d’un ticket |
| bilan (des critères), termine par le bilan | (criteria) report, end with the report | |
| Boucle 2/5 / Critères non atteints | Loop 2/5 / Criteria not met | |
| Reprends … là où tu en étais | Pick up … where you left off | |
| revérifie les critères | check the criteria again | |
| Retour de test sur … | Test feedback on … | « Renvoyer » un ticket |
| Prépare le lancement de test / Ports réservés | Prepare the test launch / Ports reserved | |
| L’utilisateur a refusé cette action. | The user refused this action. | refus sans message |
| Continue à planifier : … | Keep planning: … | refus d’un plan |
| Cette conversation a été copiée depuis … | This conversation was copied from … | consigne d’une copie |
| est pris par un agent / est revenu « À faire » | is picked up by an agent / is back in “To do” | commentaires publiés dans Jira, Trello, GitHub |
| est prêt à tester / est terminé / critères atteints | is ready to review / is done / criteria met | idem |
| balises `<tache>`, `<fichiers>`, `<sujets-recents>`, `<lancement>` | `<task>`, `<files>`, `<recent-subjects>`, `<launch>` | cadres des questions ; le faux `claude` reconnaît les deux |

## K — accounts

| Français | Anglais | Note |
|---|---|---|
| Principal | Main | le compte Claude habituel de l’utilisateur |
| connexion (d’un compte Claude) | sign-in | « Pas connecté » → “Not signed in” ; « Connexion expirée » → “Sign-in expired” |
| relancer Claude Code (pour un compte) | run Claude Code again | « relance Claude Code pour ce compte » → “run Claude Code again for this account” |
| compte en cours | current account | celui sur lequel partiraient les nouveaux agents |
| Comptes Claude | Claude accounts | l’onglet des réglages |
| Se connecter… / Connecté · … / Pas connecté | Sign in… / Signed in · … / Not signed in | un compte Claude ; « Connecté au compte ada@… » → “Signed in as ada@…” |
| Actif / Inactif | Active / Inactive | un compte sur lequel les nouveaux agents peuvent partir, ou non |
| Celui des réglages | The one in the settings | l’exécutable d’un compte qui n’a pas le sien |
| Partager avec Principal | Share with Main | ce qu’un nouveau compte reprend du dossier de Principal |
| Lier / Copier | Link / Copy | « Lier (un changement vaut pour les deux comptes) » → “Link (a change applies to both accounts)” |
| styles de sortie | output styles | le dossier `output-styles` de Claude Code |
| seuil de pause | pause threshold | « Pause au-delà du quota » |
| Compte préféré | Preferred account | le réglage d’un projet ; « Automatique » → “Automatic” |
| Automatique (Pro) | Automatic (Pro) | le choix du Composer qui laisse Escouade choisir, avec le compte qu’elle choisirait |
| a passé le seuil | is past the threshold | un compte dont une fenêtre de quota atteint « Pause au-delà du quota » |
| 5h … reset 3h01 · 7j … reset 4j 12h | 5h … reset 3h01 · W … reset 4d 12h | les quotas du compte en cours dans la barre d’état : « reset » est le même mot dans les deux langues, le pourcentage est dans l’infobulle |
| Quota sur 5 heures / Quota sur 7 jours | 5-hour quota / 7-day quota | le nom de la barre d’un quota (pour les lecteurs d’écran) |
| 42 % · remise à zéro le 10/10 à 18:00 | 42% · resets on 10/10 at 6:00 PM | l’infobulle d’une barre de quota ; jour et mois en chiffres (`fDayMonth`) |
| Quotas par compte | Quota by account | le bouton de la barre d’état avec plusieurs comptes, qui ouvre le panneau des quotas de chaque compte |
| en cours | current | le compte en cours, marqué dans le panneau des quotas |
| au-delà du seuil de pause | past the pause threshold | un compte dont une fenêtre a passé « Pause au-delà du quota », dans le panneau des quotas |
| Tous les comptes | All accounts | le choix en haut des statistiques (avec plusieurs comptes) : les totaux de tous les comptes, ou ceux d’un seul |
| Par compte | By account | les statistiques des comptes côte à côte : « Tokens », « Coût », « Tours » → “Turns” (les réponses de Claude), « Agents » |
| Compte supprimé (ancien) | Deleted account (ancien) | un compte que les réglages ne listent plus, dont les tours restent dans les statistiques ; l’identifiant entre parenthèses |
| Aujourd'hui : 1,20 $ | Today: $1.20 | ce qu’un compte a dépensé aujourd’hui, dans le panneau des quotas (« ≈ » tant qu’un tour tourne) |
| Reprendre sur Pro | Resume on Pro | le bouton de la carte d’un tour arrêté par la limite d’usage : l’agent repart avec sa session sur un autre compte ; « Reprendre sur un autre compte » → “Resume on another account” (le menu des autres comptes) |
| La reprise sur Pro a échoué : … | Resuming on Pro failed: … | le tour qui suit la reprise a échoué sur le nouveau compte ; « Revenir sur Principal » → “Go back to Main” |
| Reprendre sur un autre compte un agent de ticket arrêté par la limite | Resume a ticket’s agent stopped by the usage limit on another account | le réglage de l’onglet « Claude Code » (avec plusieurs comptes) ; « Sinon il attend la remise à zéro de son compte » → “Otherwise it waits for its account to reset” |

## M — mcp

| Français | Anglais | Note |
|---|---|---|
| Claude (hors Escouade) | Claude (outside Escouade) | qui appelle le serveur MCP sans être un agent d’Escouade |
| client inconnu | unknown client | une requête refusée avant que son jeton dise d’où elle vient |
| journal d’activité | activity log | ce que le serveur MCP a reçu et répondu |
| requête refusée | request refused | « Requête refusée : jeton inconnu » → “Request refused: unknown token” |
| en-tête (HTTP) | (HTTP) header | « en-tête Host », “Host header” |
| Escouade · Créer un ticket | Escouade · Create a ticket | badge d’un outil du serveur d’Escouade : « Lister les projets / agents / tickets » → “List the projects / agents / tickets”, « Lire un ticket / le quota / les réglages du Kanban » → “Read a ticket / the quota / the Kanban settings”, « Régler le Kanban » → “Set the Kanban”, « Résumer un agent » → “Sum up an agent”, « Modifier / Déplacer un ticket » → “Edit / Move a ticket”, « Lancer un ticket / un agent » → “Start a ticket / an agent”, « Envoyer un message » → “Send a message”, « Arrêter un agent » → “Stop an agent”, « Lister les demandes en attente » → “List the waiting requests”, « Répondre à une demande d’autorisation / une question » → “Answer a permission request / a question”, « Donner son avancement » → “Report progress”, « Découper son ticket » → “Split its ticket” |
| ligne d’état (d’un agent) | status line | ce qu’un agent annonce faire par `report_progress`, sous son nom et sur la carte de son ticket : « Ce que l’agent dit faire » → “What the agent says it is doing” |
| le pilote auto est en pause jusqu’à 14:30 | the autopilot is paused until 14:30 | refus d’un outil du serveur MCP : « 2026-10-12 14:30 » un autre jour (une heure ou une date, pas une durée) |
| le maximum de tickets en parallèle / d’agents qui travaillent en même temps | the most tickets in parallel / agents working at once | réglage « En parallèle » → “In parallel” |
| Les agents peuvent piloter Escouade | Agents can drive Escouade | l’interrupteur unique du groupe « Serveur MCP » → “MCP server” (onglet « Harness ») : les agents d’Escouade et chaque harness installé hors d’Escouade (« Claude et les agents peuvent piloter Escouade » → “Claude and the agents can drive Escouade” jusqu’à ESC-119, « Claude peut piloter Escouade » → “Claude can drive Escouade” jusqu’à la 1.7) |
| Outils d’Escouade au prochain démarrage | Escouade’s tools at the next start | bandeau d’un agent dont le process a démarré sans les outils d’Escouade ; « Relancer » → “Restart” (grisé tant que l’agent travaille ou qu’une tâche de fond tourne : la phrase dit alors qu’il pourra être relancé à la fin de ce qu’il fait, ou qu’il faut d’abord arrêter ses tâches de fond depuis leur vue, « Arrêter » → “Stop”) ; « 2 agents déjà lancés auront les outils au prochain démarrage de leur process » → “2 agents already running get the tools the next time their process starts” |
| Claude · compte Principal — Déclaré | Claude · Main account — Declared | une ligne de la liste « Déclarations dans les harness » → “Declarations in the harnesses” : harness, compte, fichier, état « Déclaré / Pas déclaré » → “Declared / Not declared” ; « Pas déclaré pour le compte Pro : … » → “Not declared for the Pro account: …” ; « Déclaration dans les harness installés… » → “Declaring in the harnesses installed…” |
| Activité MCP | MCP activity | le journal des appels au serveur ; résultat « Fait / Refusé / Erreur » → “Done / Refused / Error” |
| Créé par <auteur> via Escouade | Created by <author> through Escouade | dernière ligne de la description d’un ticket créé ou découpé par le serveur MCP |
| Modifié par <auteur> via Escouade | Modified by <author> through Escouade | dernière ligne de la description d’un ticket modifié par le serveur MCP (titre, description ou critères), à la place de « Créé par… » |
| Autorisé / Refusé par <auteur> via Escouade | Allowed / Denied by <author> through Escouade | ligne d’une demande de permission à laquelle un client du serveur MCP a répondu (`answer_permission`), et non l’utilisateur dans la fenêtre ; l’auteur est un agent ou « Claude (hors Escouade) » → “Claude (outside Escouade)” |
| Répondu par <auteur> via Escouade | Answered by <author> through Escouade | carte d’une question à laquelle un client du serveur MCP a répondu (`answer_question`) |
| <réponse> (réponse de <auteur> via Escouade) | <answer> (answer from <author> through Escouade) | ce que Claude Code reçoit de chaque réponse donnée par le serveur MCP à une de ses questions (`answer_question`), dans la langue des textes pour Claude ; la carte de la conversation garde la réponse telle quelle |
| Refusé par <auteur> via Escouade : … | Refused by <author> through Escouade: … | ce que Claude lit d’un refus donné par le serveur MCP (`answer_permission`), dans la langue des textes pour Claude |
| Message de <auteur> : … | Message from <author>: … | en-tête d’un message qui vient du serveur MCP (`send_message`, premier message de `create_agent`), l’auteur étant un agent ou « Claude (hors Escouade) » → “Claude (outside Escouade)” |

## G — branches

| Français | Anglais | Note |
|---|---|---|
| Locales / Distantes | Local / Remote | les deux groupes du sélecteur de branche |
| Mettre de côté (stash) et changer | Stash and switch | changer de branche avec des changements non commités |
| utilisée par l’agent X | used by agent X | la branche prise par le worktree d’un agent |
| Récupérer / Pousser / Publier / Fetch | Pull / Push / Publish / Fetch | la synchro, au pied du sélecteur ; « Récupérer » est le pull |
| Nouvelle branche / et y passer | New branch / and switch to it | « Créer » reste Create |
| À partir de | Start from | le point de départ d’une nouvelle branche |
| Branches mergées | Merged branches | le nettoyage des branches déjà dans la base du projet |
| base (du projet) | base | la branche cible du Kanban, sinon la branche du dossier |
| Supprimer quand même | Delete anyway | une branche pas mergée |
| Passer sur une branche | Switch to a branch | le menu d’un commit du graphe ; « Basculer » reste pour le merge |
| Nouvel agent sur une branche… / Lancer un agent sur cette branche | New agent on a branch… / Start an agent on this branch | un agent dont le worktree est sur une branche qui existe déjà |
| Intégrer <base> | Integrate <base> | la base du projet entre dans la branche de l’agent (merge ou rebase, selon la stratégie du Kanban) ; « Merger » reste merge |
| Reprendre une branche existante… | Take up an existing branch… | le champ « Branche » du formulaire d’un ticket → “Branch” |
| Comparer avec la branche courante | Compare with the current branch | le menu d’un commit du graphe ; sur une HEAD détachée : « Comparer avec HEAD » → “Compare with HEAD” |

## P — plan

| Français | Anglais | Note |
|---|---|---|
| Plan | Plan | le bandeau de la conversation d’un agent et la ligne de sa carte ; comme le mode de permission « Plan » |
| Planifier | Plan tickets | le bouton de l’onglet Docs qui fait créer les tickets d’une spec modifiée (ESC-262) ; « Plan » seul est déjà le mode de permission |
| tâche (d’un plan) | task | « 2/7 tâches » → “2/7 tasks” ; les titres des tâches sont les mots de l’agent, jamais traduits |
| liste de tâches | task list | l’outil de Claude Code que le réglage « Les agents tiennent une liste de tâches » donne aux agents |
| sous-agents actifs | subagents running | « 3 sous-agents actifs » → “3 subagents running” ; « Sous-agents » → “Subagents” quand l’agent n’a pas de liste de tâches |
| Terminé / En cours / À faire / Bloqué | Done / In progress / To do / Blocked | l’état d’une tâche du plan (« En cours » reste “In progress” comme pour une colonne du Kanban) |
| En attente de ta réponse | Waiting for your answer | une tâche bloquée : l’agent a posé une question ou demande une autorisation |
| après 03, 05 | after 03, 05 | les rangs des tâches qu’une tâche à faire attend |
| étapes (d’une tâche) | steps | « 2/3 étapes » → “2/3 steps” : les cases cochées du plan |

## H — historique des projets fermés (ESC-89)

| Français | Anglais | Note |
|---|---|---|
| projet fermé | closed project | un projet retiré de l’app dont l’historique est gardé |
| historique (d’un projet) | history | ses conversations, ses tickets et ses réglages ; « Historique » (onglet de l’éditeur) reste History |
| Historique retrouvé | History found | la fenêtre d’ajout, quand le dossier est celui d’un projet fermé |
| Partir d’un projet vierge | Start from a blank project | l’historique reste là, le projet est un nouveau |
| Rouvrir le projet | Reopen project | le bouton de la fenêtre d’ajout quand l’historique revient |
| Effacer l’historique | Erase history | pour de bon ; « Supprimer » reste pour un fichier, un agent, un ticket |
| dernière activité | last activity | |
| Rouvrir | Reopen | la ligne d’un projet fermé (Réglages › Projets) : ouvre la fenêtre d’ajout sur son dossier et sur cet historique-là |
| Historique illisible | Unreadable history | un fichier de projet fermé que l’app ne sait pas lire : seul « Effacer » (“Erase”) est proposé |
| {nom} (fermé) | {name} (closed) | un projet fermé auquel un compte reste réservé (Réglages › Comptes Claude) |

## S — sous-agents

La liste sous la carte d’un agent et la conversation de chaque sous-agent (`subagents`). Les titres, consignes et rapports des sous-agents sont les mots de l’agent : jamais traduits.

| Français | Anglais | Note |
|---|---|---|
| Sous-agents de <agent> | Subagents of <agent> | le groupe sous la carte d’un agent : « Sous-agents de agent-2 » → “Subagents of agent-2” (son nom pour un lecteur d’écran ; le titre visible est « Sous-agents » → “Subagents”) |
| N en cours / N finis | N running / N finished | les comptes du groupe ; « 3 sous-agents finis » → “3 finished subagents” |
| N autres en cours / N de plus / Réduire | N more running / N more / Show fewer | ce qui reste d’une liste de sous-agents (5 en cours, 10 finis), et le bouton qui la replie |
| Lancé / En cours / Terminé / Échoué / Arrêté / Interrompu | Launched / Running / Done / Failed / Stopped / Interrupted | l’état d’un sous-agent ; « Lancé » : lancé en arrière-plan, rien d’autre n’en est connu |
| consigne (d’un sous-agent) | prompt | ce qu’on lui a demandé (le `prompt` de son appel) : « Voir toute la consigne » → “Show the whole prompt” ; « consignes » (données à Claude) reste “instructions” |
| Rapport | Report | ce qu’un sous-agent rend à l’agent à la fin ; « Ce sous-agent n’a pas rendu de rapport. » → “This subagent handed back no report.” |
| Fil d’Ariane | Breadcrumb | « agent › sous-agent », en haut de la conversation d’un sous-agent |
| Arrêter (un sous-agent) | Stop | arrête ce sous-agent seul ; l’infobulle dit pourquoi il est grisé |
| Lui écrire, par <agent> | Write to it, through <agent> | le champ qui envoie un message à l’agent, pour qu’il le transmette au sous-agent ; « Envoyer à agent-2 » → “Send to agent-2” |
| Ouvrir sa conversation | Open its conversation | le bouton au-dessus d’une demande d’un sous-agent, et le bouton ↗ de la ligne de son appel (« Ouvrir la conversation du sous-agent … » → “Open the conversation of the subagent …”) |
| Ouvrir la conversation d’un sous-agent | Open the conversation of a subagent | le bouton de la pile de points du bandeau « Plan » quand plusieurs sous-agents tournent (il ouvre un menu pour choisir lequel) ; avec un seul, il porte le nom de ce sous-agent (« Ouvrir la conversation du sous-agent … ») |
| Demande du sous-agent « nom » | Request of the subagent “name” | la ligne au-dessus d’une question ou d’une autorisation qu’un sous-agent a posée |

## F — fichiers joints (ESC-95)

| Français | Anglais | Note |
|---|---|---|
| joint par son chemin | attached by its path | un fichier que le message ne porte pas : Claude en reçoit le chemin et le lit avec ses outils |
| fichier d’origine | original file | le fichier lui-même, joint là où il est, sans copie ; « sans copie » → “not copied” |
| Fichier d’origine, lu là où il est | Original file, read where it is | la marque (et son infobulle) de la puce d’un fichier joint là où il est, sans copie |
| copie (d’un fichier joint) | copy | ce qu’Escouade garde sur le disque pour un agent, un projet ou un ticket |
| Copie de film.mkv | Copying film.mkv | le nom de la barre de progression d’une copie |
| Gros fichier : 250 Mo, copié sur le disque | Big file: 250 MB, copied to the disk | l’avertissement d’un fichier au-delà du seuil des réglages |
| Purger les copies après N jours | Purge copies after N days | « 0 = tant que leur propriétaire existe » → “0 = as long as their owner exists” (propriétaire : l’agent, le projet ou le ticket) |

## B — tâches de fond (ESC-14)

La liste sous la carte d’un agent, la puce de sa carte et la vue de chaque tâche que Claude Code lance en arrière-plan (`bgtasks`). Les titres, commandes, phases, résumés et la sortie des tâches sont les mots de l’agent et de Claude Code : jamais traduits. « tâche de fond » (“background task”) est déjà dans la section L8 ; elle désigne ici toute tâche de la liste : commande, surveillance, workflow, agent distant, coéquipier (les sous-agents ont leur propre liste, voir S).

| Français | Anglais | Note |
|---|---|---|
| Tâches de fond de <agent> | Background tasks of <agent> | le groupe sous la carte d’un agent, après ses sous-agents : « Tâches de fond de agent-2 » → “Background tasks of agent-2” (son nom pour un lecteur d’écran ; le titre visible est « Tâches de fond » → “Background tasks”) |
| N en fond | N in background | la puce de la carte d’un agent qui a des tâches en cours ; en entier pour un lecteur d’écran : « 2 tâches de fond en cours » → “2 background tasks running” |
| N en cours / N finies | N running / N finished | les comptes du groupe ; « 3 tâches finies » → “3 finished tasks” (« finies », au féminin, comme les tâches) |
| N autres en cours / N de plus / Réduire | N more running / N more / Show fewer | ce qui reste d’une liste de tâches (5 en cours, 10 finies), et le bouton qui la replie |
| Commande en fond | Background command | une commande lancée en arrière-plan (`Bash` avec `run_in_background`) |
| Surveillance | Monitor | l’outil `Monitor` de Claude Code, qui suit une sortie et prévient l’agent |
| Workflow | Workflow | un workflow de Claude Code (même mot dans les deux langues) |
| Agent distant | Remote agent | une tâche confiée à un agent qui tourne ailleurs |
| Coéquipier | Teammate | un coéquipier du même process |
| En cours / Terminée / En échec / Arrêtée / Interrompue | Running / Done / Failed / Stopped / Interrupted | l’état d’une tâche, au féminin (« Interrompue » : le process qui la faisait tourner n’est plus là) ; ce sont les mêmes états que ceux d’un sous-agent, accordés avec « tâche » |
| code 3 | code 3 | le code de sortie d’une commande, après son état : « En échec (code 3) » → “Failed (code 3)” ; « Code de sortie » → “Exit code” |
| Lancée par <sous-agent> | Launched by <subagent> | le sous-agent à qui appartient la tâche, si la liste du plan le connaît encore |
| Phase en cours | Current phase | la phase et l’agent d’un workflow qui tourne |
| Commande / Description | Command / Description | le bloc de la vue d’une tâche : sa ligne de commande, ou à défaut la description que l’outil lui a donnée ; « Voir toute la commande » → “Show the whole command” |
| Résumé | Summary | le dernier mot de Claude Code sur une tâche finie |
| Sortie | Output | ce que la commande ou la surveillance écrit : la fin, suivie en direct, en lecture seule |
| Suivre la fin | Follow the end | le bouton qui ramène la sortie à sa fin quand le lecteur est remonté dedans |
| Début tronqué : seule la fin de la sortie est montrée | Start cut off: only the end of the output is shown | la sortie lue est la fin de la sortie (8 Kio au plus pendant que la tâche tourne, 256 Kio une fois finie) : aucune taille n’est dite |
| lue dans le fichier de sortie | read from the output file | la source de la sortie quand le process n’est plus là, ou en vue Claude Code |
| Pas de sortie à suivre pour ce type de tâche | No output to follow for this type of task | un workflow, un agent distant ou un coéquipier n’écrivent pas dans une sortie à eux |
| Arrêter (une tâche) | Stop | arrête cette tâche seule (`stop_task`) ; l’infobulle dit que Claude Code l’annonce ensuite à l’agent, ce qui lui coûte un tour ; absent en vue Claude Code, où la tâche s’arrête « depuis l’interface de Claude Code » (“from Claude Code’s own interface”) |

## Le Kanban partagé (ESC-190)

| Français | English | Note |
| --- | --- | --- |
| Partager avec l’équipe | Share with the team | un ticket : son fichier `.escouade/tickets/<id>.yml` dans le dossier du projet |
| Arrêter le partage | Stop sharing | |
| Ajouté par Alice | Added by Alice | un ticket partagé par un autre |
| Pris par Bob | Taken by Bob | celui qui l’a lancé |
| Masquer chez moi | Hide for me | le fichier reste, l’équipe le voit toujours |
| Supprimer pour l’équipe | Delete for the team | supprime son fichier, à commiter |
| Garder le mien / Prendre le sien | Keep mine / Take theirs | un fichier en conflit git |
| Ton nom | Your name | Réglages › Général › Toi (“You”), et par projet |
| Kanban partagé | Shared Kanban | le groupe de Réglages › Projets |

## Ajouter un serveur (EX-1, ESC-873)

Règle : jamais « serveur » seul quand la sorte compte.

| Français | Anglais | Note |
|---|---|---|
| Ajouter un serveur | Add a server | l’entrée de Réglages › Serveurs (avant : « Se connecter à un serveur » → “Connect to a server”) |
| serveur d’équipe | team server | Kanban, docs et mémoire partagés |
| serveur d’exécution | execution server | `escouade-server`, où tournent les agents |
| Adresse du serveur | Server address | le seul champ |
| Reconnu | Recognized | la pastille de la sorte reconnue |
| Ce qu’Escouade a essayé | What Escouade tried | les étapes de la reconnaissance |

## L’onglet Serveurs (MT-7, ESC-866)

« Serveur d’équipe » et « serveur d’exécution » sont les mots de l’interface (`docs/TEAM-MULTI.md` § 12.3) : jamais « serveur » seul quand la sorte compte. « Le mode serveur » garde son nom (la fonction) ; la machine s’y appelle « serveur d’exécution ». Plus aucun texte ne demande un jeton de création : le serveur décide si le compte peut créer une équipe.

| Français | Anglais | Note |
|---|---|---|
| Serveurs d’équipe | Team servers | le bloc de Réglages › Serveurs |
| Serveurs d’exécution | Execution servers | le bloc de Réglages › Serveurs (les espaces) |
| Créer une équipe | Create a team | sous son serveur d’équipe, sans jeton |
| Quitter {équipe} / Effacer l’équipe | Leave {team} / Erase the team | tous les appareils du compte sortent ; « effacer » retire tout du serveur |
| Rejoindre avec un code | Join with a code | un code d’équipe ou un lien escouade:// |
| code d’équipe | team code | `K7Q4-M2XZ-8PRT-W9HB` |
| Rejoindre une équipe… | Join a team… | le menu « + » de la barre des projets |
| En attente | Pending | une demande de ce compte qu’un administrateur doit valider |
| Ta demande attend un administrateur | Your request is waiting for an administrator | |
| Ajouter un appareil à mon compte | Add a device to my account | le menu « … » d’un serveur d’équipe |
| Récupérer une équipe | Recover a team | |
| Retirer de ce poste | Remove from this computer | |
| Machine de l’équipe {team} | Machine of the {team} team | un serveur d’exécution entré dans une équipe |
| Propriétaire / Opérateur | Owner / Operator | le rôle du compte sur un serveur d’équipe (montré quand le serveur le dit, MT-2) |
| Injoignable | Unreachable | |
| D’une version d’avant | From an older version | |
