# Données locales

Tout ce qu’Escouade garde sur ton disque : le dossier ~/.escouade/ et chacun de ses fichiers, l’endroit où vivent les jetons, ce qu’elle lit des données de Claude Code, et comment sauvegarder ou remettre à zéro.

## Le dossier de données

Escouade range ses données dans `~/.escouade/` (`C:\Users\<toi>\.escouade` sous Windows). Réglages › Avancé › Données locales le rappelle sur la ligne « Données locales ». Sous macOS et Linux, le dossier n’est lisible que de toi (mode `0700`) : Escouade le crée ainsi et le remet ainsi à chaque démarrage, pour qu’un autre compte de la machine ne lise pas tes conversations.

| Fichier ou dossier | Contenu |
|---|---|
| `settings.json` | Les réglages. |
| `state.json` | Les projets, les agents (avec l’identifiant de leur session Claude Code), les tickets du Kanban, la pause du pilote auto et l’état de l’interface. |
| `integrations.json` | Les comptes Jira, Trello, GitHub, Linear, ClickUp, GitLab et Azure Boards, et ceux des [hébergeurs de code](code-hosts), sans leurs jetons (voir [Les jetons](#les-jetons)). |
| `sync-queue.json` | Les synchronisations avec ces services qui attendent d’être retentées. |
| `tickets/<ticket>/` | Les images collées ou glissées dans la fenêtre d’un ticket, ou jointes par le serveur MCP, une par fichier : `state.json` n’a que leurs noms. Les autres fichiers joints au ticket sont des copies sous `files/<hasard>/<nom>`, dans ce même dossier (`state.json` n’en garde que le nom, l’emplacement et la taille). Le dossier n’existe que si le ticket a des images ou des fichiers ; effacé avec le ticket, ou quand l’historique de son projet fermé est effacé. |
| `attachments/<agent>/` | Les fichiers que tu joins aux messages d’un agent, ou que tu colles ou déposes dans son terminal (vue Claude Code), quand ils sont copiés : chacun dans un sous-dossier au nom tiré au hasard (8 caractères), sous son nom d’origine, nettoyé. `attachments/_drafts/` garde les copies d’un ticket pas encore enregistré, vidées après 24 h (au démarrage, puis chaque heure). Effacé avec l’agent, avec son projet quand tu le supprimes pour de bon, ou par la purge si tu l’as réglée (voir [Réglages › Avancé › Pièces jointes](settings-claude-code#pieces-jointes)). Un fichier joint à son emplacement d’origine n’est jamais ici. |
| `conversations/<agent>.jsonl` | Le journal de chaque conversation, nommé d’après l’identifiant de l’agent, à raison d’une opération (ajout ou correction d’un élément) par ligne. Effacé avec l’agent ; ceux d’un projet fermé restent avec son historique. |
| `closed-projects/<projet>.json` | L’historique d’un projet fermé, nommé d’après l’identifiant du projet : le projet entier (réglages, Kanban, intégrations, commandes), ses agents (archivés compris), ses tickets, l’agent affiché et la date de fermeture. Ses conversations restent dans `conversations/`, les images et les fichiers de ses tickets dans `tickets/`, les copies de fichiers joints à ses agents dans `attachments/`, ses statistiques dans `stats.db`. Le fichier disparaît quand le projet est rouvert ou que son historique est effacé (voir [Projets fermés](settings-projects#projets-fermes)). |
| `claude/<compte>/` | Le dossier de configuration de Claude Code de chaque compte ajouté dans Réglages › Comptes et harness : sa connexion et ses conversations. Le compte de la machine (Principal) n’en a pas : il utilise celui de ton propre Claude Code. |
| `mcp-token.json` | Le jeton du serveur MCP pour Claude hors Escouade, seulement quand le trousseau du système le refuse (sous Linux, quand il n’y a pas de service de secrets). |
| `plugin-secrets.json` | Les secrets des plugins, seulement si tu as choisi « Garder dans un fichier lisible de toi seul » sur un poste sans trousseau. En clair, lisible par toi seul, jamais copié dans `backups/`. |
| `mcp/<agent>.json` | La configuration MCP d’un agent d’Escouade, avec son jeton. Effacée quand son processus s’arrête, et à chaque démarrage et arrêt de l’app. |
| `tui/<agent>.json` | Les réglages de hooks que la vue Claude Code d’un agent passe à Claude Code. Le jeton n’y est pas : il passe par une variable d’environnement. |
| `logs/<agent>-setup.log` | La sortie complète de la dernière préparation du worktree d’un agent. Effacé avec l’agent ; celui d’un projet fermé reste avec son historique. |
| `barrier/posed.json` | Sous Windows, avec un projet privé : le registre de ce que la barrière a posé sur tes dossiers (chaque règle de refus, chaque étiquette d’intégrité basse et celle d’avant), pour le retirer quand un projet n’est plus privé, est retiré, ou à la désinstallation. `barrier/run/<agent>.json` : la configuration du lanceur de chaque agent clôturé. |
| `voice/models/` | Les modèles de Whisper téléchargés pour la dictée et la conversation vocale (`ggml-<modèle>.bin`). Chacun s’efface depuis [Réglages › Voix](settings-voice#les-modeles-de-whisper). |
| `voice/voices/` | Les voix de la conversation vocale téléchargées (`<voix>.onnx` et `<voix>.onnx.json`). Chacune s’efface depuis Réglages › Voix. |
| `voice/espeak-ng-data/` | Les données de prononciation d’eSpeak NG (français et anglais), écrites par l’app à la première lecture à voix haute et réécrites après une mise à jour. |
| `plugins/<id>/` | La copie de chaque plugin installé depuis un dossier ou un dépôt git, sans son historique git (voir [le manifeste](plugins/manifest#installer-un-plugin)). Effacée quand le plugin est désinstallé. |
| `plugins.json` | La liste des plugins installés : leur origine (dossier, dépôt et étiquette, dossier en développement) et leur empreinte. |
| `plugin-logs/<id>.log` | Le journal de chaque plugin qui a un programme : ses démarrages, ses arrêts, ses plantages, sa sortie d’erreur et ses messages, sans ses secrets (voir [le protocole](plugins/api#le-journal)). Au-delà de 1 Mo, il devient `<id>.log.1`. |
| `update.json` | La mise à jour en cours d’installation, notée pour le démarrage suivant puis effacée. |
| `stats.db` | Les statistiques (une base SQLite, avec ses fichiers `stats.db-wal` et `stats.db-shm` tant qu’Escouade tourne). |
| `telemetry-id` | L’identifiant tiré au hasard de cette installation, pour les statistiques d’usage. Créé quand tu les acceptes, supprimé quand tu les refuses ou les désactives. |
| `app.log` | Le journal de l’application. Au démarrage, s’il dépasse environ 5 Mo, il devient `app.old.log`. |
| `backups/` | Les copies de secours de ce qui ne se refait pas (`state.json`, `settings.json`, `plugins.json`, `integrations.json`, `ticket-accounts.json`, `sync-queue.json`, les historiques des projets fermés et le suivi des workflows), un sous-dossier par fichier (voir [Les copies de secours](#les-copies-de-secours)). |
| `state.before-restore-<date>.json`, `closed-projects/<projet>.before-restore-<date>.json`… | Le fichier d’avant une reprise de copie, gardé tel quel sous un nom daté (voir [Reprendre une copie](#reprendre-une-copie)). Escouade ne l’efface jamais. |
| `restore-pending.json` | La copie choisie pour le prochain démarrage, tant qu’elle n’est pas posée ou que tu n’as pas annulé. |
| `restored.json` | Les copies reprises à la main aux derniers démarrages, tant que tu n’as pas fermé l’annonce qui le dit. |
| `state.unreadable-<date>.json`, `settings.unreadable-<date>.json`… | Un fichier trouvé illisible au démarrage, gardé tel quel sous un nom daté (voir [Un fichier illisible](#un-fichier-illisible)). |
| `running.json` | Posé au lancement, retiré quand Escouade se ferme proprement : trouvé au lancement suivant, il dit un arrêt brutal. Il garde ce que faisait chaque agent (son tour, ses tâches de fond, sa question en attente) pour le reprendre (voir [Escouade s’est arrêtée brutalement](troubleshooting#escouade-s-est-arretee-brutalement)). |
| `crash.json` | L’annonce d’un arrêt brutal et ce qu’est devenu chaque agent coupé, tant que tu ne l’as pas fermée. |
| `recovered.json` | Ce que le démarrage a repris d’une copie, tant que tu n’as pas fermé l’annonce qui le dit. |

## L’ancien dossier de Claude Code Manager

Escouade s’appelait « Claude Code Manager » et gardait ses données dans `~/.claude-code-manager/`. Au premier lancement qui le trouve, elle le déplace en `~/.escouade/` et y laisse un fichier `.migrated-from-claude-code-manager`. Les dossiers du moteur web et de l’état de la fenêtre, nommés d’après l’identifiant de l’app, suivent le même chemin. En pratique, la mise à jour garde tes réglages, tes projets et tes conversations : voir les [mises à jour](updates).

Les cas rares sont traités sans rien perdre :

- Un dossier `~/.escouade/` déjà là sans ce fichier (créé par un lancement qui n’avait pas pu déplacer l’ancien dossier) n’est jamais effacé : il est mis de côté sous le nom `.escouade.before-migration-` suivi d’un nombre, et l’ancien dossier prend sa place.
- Si l’ancien dossier ne peut pas être déplacé parce qu’un fichier est encore ouvert, Escouade continue de l’utiliser et réessaie au lancement suivant.

## Choisir un autre dossier

La variable d’environnement `ESCOUADE_DATA_DIR`, quand elle est définie et non vide, remplace `~/.escouade/` par le dossier indiqué. L’ancienne variable `CCM_DATA_DIR` marche encore, mais `ESCOUADE_DATA_DIR` passe avant. Définis-la dans le terminal depuis lequel tu lances Escouade.

C’est fait pour les démonstrations et les essais. Avec un dossier à part :

- Escouade ne déplace rien de `~/.claude-code-manager/`.
- Les jetons vont dans une entrée du trousseau à part (le service `dev.gagnaire.escouade.sandbox`) : ils ne remplacent jamais les tiens.
- Une autre instance peut tourner à côté de celle qui utilise le dossier habituel.
- Le redémarrage automatique pour une mise à jour est désactivé.

## Les jetons

Les jetons ne sont pas dans les réglages :

- **Jira, Trello, GitHub, Linear, ClickUp.** Le jeton de chaque service est dans le trousseau du système : le Credential Manager de Windows, le Trousseau d’accès de macOS. Il y a une entrée par service (`jira`, `trello`, `github`, `linear`, `clickup`) sous le service `dev.gagnaire.escouade`. `integrations.json` garde le reste du compte. Quand le trousseau refuse l’entrée, Réglages › Services connectés le dit (« Trousseau du système indisponible : le jeton reste dans ~/.escouade/integrations.json. ») et le jeton reste dans ce fichier, lisible par toi seul sous macOS et Linux.
- **Linux.** Le service de secrets du bureau (GNOME Keyring, KWallet) sert de trousseau quand il répond au démarrage. Sans lui (WSL, un serveur sans bureau), les jetons des intégrations restent dans `integrations.json`.
- **Mot de passe du proxy.** Dans le trousseau (une entrée `proxy`), jamais dans `settings.json`, qui garde l’adresse sans lui ; sans trousseau, dans `settings.json`, à part de l’adresse. Voir [le réseau](settings-network#le-mot-de-passe-du-proxy).
- **Secrets des plugins.** Ils sont dans le trousseau, sous `plugin:<id>:<clé>`. Sans trousseau (Linux, WSL), « Garder » le dit à côté du champ et propose « Garder dans un fichier lisible de toi seul » : le secret va alors, en clair, dans `plugin-secrets.json`, lisible par toi seul. Ce choix vaut pour ce poste, jamais pour un projet ; Réglages › Plugins le montre et « Retirer le fichier » l’efface avec ses secrets. Un trousseau qui arrive ensuite ne déplace rien tout seul : la page du plugin propose « Déplacer vers le trousseau ».
- **Serveur MCP.** Le jeton de Claude hors Escouade est dans le trousseau (une entrée `mcp`), sinon dans `mcp-token.json`. Celui de chaque agent est dans son `mcp/<agent>.json`, qui disparaît avec son processus.
- **Dictée en ligne.** La clé de chaque service est dans le trousseau, une entrée par service (`dictation-openai`, `dictation-groq`, `dictation-mistral`, `dictation-elevenlabs`, `dictation-deepgram`), jamais dans un fichier : sous Linux sans service de secrets, elle ne peut pas être enregistrée. « Effacer la clé », dans Réglages › Voix, retire son entrée. Voir [la dictée](chat).
- **Connexion de Claude Code.** Elle n’est pas à Escouade : Claude Code la garde dans le dossier de chaque compte (le fichier `.credentials.json`), et sous macOS dans le trousseau. Voir [les comptes Claude](accounts).
- **Sur un serveur d’exécution.** Il n’a pas de trousseau : tous ces secrets, et les jetons des appareils appairés, sont dans `secrets.json` du dossier de données, lisible de son seul propriétaire, et les connexions des comptes vivent sur le serveur. Voir [Ce que garde le serveur](server#ce-que-garde-le-serveur).

Pour retirer un jeton, déconnecte le service dans Réglages › Services connectés : son entrée quitte le trousseau. Voir [les intégrations](integrations).

## Ce que lit Escouade de Claude Code

Escouade pilote Claude Code et garde ses propres conversations, mais elle s’appuie aussi sur ses données :

- **Les sessions.** Chaque agent a une session Claude Code. Escouade en note l’identifiant dans `state.json` et relance `claude --resume` sur cette session quand l’app redémarre ou qu’un processus arrêté reprend : l’agent retrouve tout son contexte. Les sessions elles-mêmes sont dans le dossier de configuration de Claude Code du compte de l’agent (`~/.claude` par défaut pour le compte de la machine, `~/.escouade/claude/<compte>/` pour les autres), sous `projects/`. Supprimer un agent retire sa conversation d’Escouade ; la session Claude Code reste sur le disque. Si une session a disparu, l’agent le dit (« Session Claude introuvable : une nouvelle session sera démarrée au prochain message. »).
- **La connexion, pour les quotas.** Escouade lit, sans l’écrire, la connexion que Claude Code garde pour chaque compte, et s’en sert pour demander ses quotas à Anthropic. Voir [les quotas](usage).
- **Le transcript, dans la vue Claude Code.** Pour suivre un agent qui tourne dans l’interface de Claude Code, Escouade lit la session qu’il écrit (`projects/<dossier>/<session>.jsonl`). Voir [la vue Claude Code](claude-code-view).
- **La configuration MCP.** Quand « Les agents peuvent piloter Escouade » est activé (Réglages › Agents › Piloter Escouade), Escouade déclare son serveur MCP dans la configuration de chaque compte actif de chaque harness installé (Claude Code, Codex, OpenCode, Copilot CLI), le jeton en clair. Voir [le serveur MCP](mcp).
- **Un nouveau compte** reprend du compte de la machine, par lien ou par copie, ses réglages, son `CLAUDE.md`, ses skills, agents, commandes, plugins, hooks et styles de sortie. Jamais sa connexion ni son `.claude.json`.

## Les statistiques d’usage

Si tu les as acceptées (question du premier démarrage, ou interrupteur de Réglages › Général), Escouade envoie des statistiques d’usage, sans rien qui t’identifie, à un serveur d’Escouade hébergé en France. Sur ton disque, elles ne laissent que `telemetry-id`, un UUID tiré au hasard, qui ne dérive de rien de ta machine ni de toi. Les événements attendent en mémoire et ne sont jamais écrits dans un fichier.

Le détail de ce qui est envoyé, de ce qui ne l’est jamais et de la façon de demander une suppression est sur la page [Confidentialité](/privacy/). Voir aussi les [réglages « À propos »](settings-about).

## Ce qui n’est pas dans le dossier

- **Tes projets et les worktrees des agents.** Ils sont chez toi, dans chaque projet : `.claude/worktrees` par défaut, ou le « Dossier des worktrees » réglé pour le projet. Fermer un projet ne les touche pas.
- **Les sessions de Claude Code**, vues plus haut.
- **La taille et la position de la fenêtre.** Le fichier `.window-state.json` est dans le dossier de configuration du système, sous `dev.gagnaire.escouade` : `%APPDATA%\dev.gagnaire.escouade` sous Windows, `~/Library/Application Support/dev.gagnaire.escouade` sous macOS, `~/.config/dev.gagnaire.escouade` sous Linux.
- **Quelques préférences d’affichage**, gardées par le moteur web de l’app : le texte que tu as commencé dans un champ de message (il survit à un redémarrage), la largeur de l’arborescence de l’éditeur, la hauteur du bandeau « Plan », la présentation des diffs, la période des statistiques.

## Sauvegarder

1. Quitte vraiment Escouade : fermer la fenêtre la laisse dans la zone de notification. Utilise « Quitter » dans le menu de son icône.
2. Copie le dossier `~/.escouade/`.

La copie contient tes réglages, tes projets, tes tickets, tes conversations et tes statistiques. Elle contient aussi, sous `claude/`, la connexion des comptes Claude que tu as ajoutés (sous Windows et Linux) : garde-la privée.

Pour la rétablir sur une autre machine, remets le dossier au même endroit, avec tes projets aux mêmes chemins (`state.json` retient des chemins complets). Trois choses ne suivent pas :

- Les jetons des intégrations (sauf sous Linux) : reconnecte chaque service.
- La connexion du compte de la machine : elle est dans ton Claude Code.
- Les sessions des agents, qui sont dans le dossier de Claude Code : sans elles, un agent repart d’une nouvelle session.

## Remettre à zéro

Quitte Escouade d’abord, puis :

| Pour… | Fais… |
|---|---|
| Retrouver les réglages par défaut | Supprime `settings.json`. |
| Effacer les statistiques | Supprime `stats.db`. |
| Repartir sans projet, agent ni ticket | Supprime `state.json`, et `conversations/` pour ne pas garder les journaux. Supprime aussi `closed-projects/` pour oublier les projets fermés. |
| Effacer l’historique d’un projet fermé | Dans Réglages › Tous les projets, « Projets fermés », « Effacer l’historique… » : il supprime son fichier de `closed-projects/` et les journaux de ses agents. Supprimer le fichier à la main laisserait ses journaux dans `conversations/`. |
| Tout effacer | Supprime le dossier `~/.escouade/`. Les connexions des comptes ajoutés dans `claude/` partent avec lui. |
| Retirer les jetons des intégrations | Déconnecte chaque service dans Réglages › Services connectés. |

Les fichiers de tes projets, les worktrees des agents et les sessions de Claude Code ne sont jamais touchés par une remise à zéro : supprime les worktrees dont tu ne veux plus avec git.

## Les copies de secours

Escouade écrit ses fichiers jusque sur le disque avant de s’en servir : après une coupure de courant ou un arrêt brutal du poste, un fichier garde son contenu d’avant ou le nouveau, jamais un fichier vide ou rempli de zéros. Seuls les caches, qu’elle refait d’elle-même, sont écrits sans attendre le disque.

Elle garde aussi des copies de ce qu’elle ne peut pas refaire dans `backups/` : une au démarrage, puis toutes les 10 minutes pour un fichier qui a changé. Une copie n’est faite que d’un fichier relu et trouvé entier ; elle est compressée (`backups/state/state-20261115T093600Z.json.gz`, l’heure en UTC, à ouvrir avec n’importe quel outil qui lit le gzip). Elle garde :

- les 6 dernières copies ;
- la première de chaque heure, sur 48 heures ;
- la première de chaque jour, sur 30 jours.

Au plus 84 copies par fichier, et jamais plus de 256 Mo pour un même fichier (les plus anciennes partent d’abord) : pour un état de 9 Mo, environ 1 Mo par copie. Comme une heure ou un jour garde sa première copie, un état vidé par erreur et copié encore et encore ne chasse jamais les copies des heures et des jours d’avant.

Ce qui a des copies, et pourquoi :

| Fichier | Copies | Pourquoi |
|---|---|---|
| `state.json` | oui | Tes projets, tickets et agents : rien ne les refait. |
| `settings.json`, `plugins.json`, `integrations.json` | oui | Tes réglages, tes plugins installés, tes comptes de tickets et d’hébergeurs. |
| `ticket-accounts.json` | oui | Tes autres comptes de tickets (après le premier de chaque service). |
| `sync-queue.json` | oui | Les synchronisations de tickets qui attendent encore leur service. |
| `closed-projects/<projet>.json` | oui | L’historique d’un projet fermé : ses tickets et ses agents n’existent nulle part ailleurs. |
| `projects/<projet>/workflow-tracks.json` | oui | Où en est chaque agent dans ses workflows. |
| `conversations/<agent>.jsonl` | non | Écrit ligne à ligne et forcé sur le disque à chaque tour ; trop gros pour être copié toutes les 10 minutes. |
| La mémoire partagée | non | Elle vit dans le dossier du projet (`.escouade/memory/`) et se partage par git. |
| `stats.db` | non | Les statistiques : une base SQLite qui a son propre journal. |
| Les caches (plugins compilés, catalogue du store, lecture des workflows, texte des documents, voix) | non | Escouade les refait quand ils manquent. |

Les autres fichiers ont au plus 32 Mo de copies chacun, et toutes les copies ensemble au plus 512 Mo : au-delà, les plus anciennes partent d’abord, jamais la plus récente d’un fichier. Les copies d’un fichier qui n’est plus là (un projet fermé rouvert ou effacé) restent 30 jours après la dernière, le temps de le retrouver.

Les copies de `integrations.json` et de `ticket-accounts.json` peuvent contenir un jeton que le trousseau du système a refusé : elles ne sont lisibles que par toi sous macOS et Linux.

## Reprendre une copie

« Copies des données », dans Réglages › Avancé, montre chaque fichier avec ce qu’il contient aujourd’hui, puis ses copies, de la plus récente à la plus ancienne : leur date, leur taille et ce qu’elles contiennent en clair (combien de projets, d’agents et de tickets pour l’état, de comptes pour les réglages, de plugins…), ou « Illisible ». Jamais la valeur d’un réglage ni un jeton : seulement des comptes et des noms. On y trouve aussi « Faire une copie maintenant », « Ouvrir le dossier des copies », la place totale des copies et les fichiers mis de côté, avec leur chemin sur le disque.

- **Comparer** dit, par nom, ce que la copie ramènerait (projets, tickets, agents, comptes, plugins qu’elle a et qu’aujourd’hui n’a plus) et ce qui serait perdu. Rien n’est écrit.
- **Reprendre** demande d’abord ta confirmation, en disant ce qui sera remplacé et ce qui serait perdu. La copie est relue et doit être lisible ; le fichier d’aujourd’hui est mis de côté sous un nom daté, à côté de lui (`state.before-restore-20261116T100000Z.json`), jamais perdu ni écrasé.
- L’état, les réglages, les plugins et les comptes sont tenus en mémoire par Escouade : leur copie est posée **au prochain démarrage**. « Redémarrer maintenant » le fait aussitôt, « Annuler la reprise » y renonce. Tant qu’un agent travaille (un tour en cours, une question, un worktree qui se prépare, une validation, une tâche de fond), la reprise est refusée : un redémarrage couperait son travail. Après le redémarrage, une annonce dit quelle copie a été reprise et où est gardé le fichier d’avant.
- L’historique d’un projet fermé est repris tout de suite, sans redémarrer.

Un projet fermé dont l’historique a disparu du disque, mais dont une copie reste, apparaît sous « Projets fermés à retrouver » : « Retrouver » le remet parmi les projets fermés, et « Rouvrir » le rouvre avec ses tickets et ses agents. Si l’état repris d’une copie a encore ouvert un projet fermé depuis, Escouade réunit au démarrage l’historique du projet fermé et le projet ouvert : ses tickets et ses agents ne se perdent pas.

Le serveur MCP n’a qu’un outil de lecture pour les copies (`list_backups`) : reprendre une copie reste ton geste dans la fenêtre.

## Un fichier illisible

Au démarrage, avant de lire quoi que ce soit, Escouade vérifie `state.json`, `settings.json`, `plugins.json` et `integrations.json`. Un fichier absent n’est pas illisible : c’est une installation neuve. Un fichier illisible (rien que des zéros, coupé avant sa fin, ou qui n’est pas du JSON qu’Escouade lit) est :

1. gardé tel quel, sous un nom daté qui n’écrase jamais un précédent (`state.unreadable-20261115T103600Z.json`) ;
2. remplacé par sa copie lisible la plus récente : une copie elle aussi illisible est sautée ;
3. dit dans la fenêtre, par une annonce qui reste jusqu’à ce que tu la fermes, même après un redémarrage : le fichier, ce qui lui est arrivé, la copie reprise et son heure, ce qui a pu se perdre depuis, et où sont le fichier gardé et les copies. `app.log` le dit aussi.

S’il n’a aucune copie lisible, Escouade démarre sans lui, avec les valeurs par défaut, le garde de la même façon et le dit dans la même annonce : jamais en silence.

Pour reprendre une autre copie, passe par [Reprendre une copie](#reprendre-une-copie) ; à défaut, quitte Escouade, décompresse la copie choisie de `backups/<fichier>/` et mets-la à la place du fichier. Un journal de conversation (`conversations/<agent>.jsonl`) n’a pas de copie : il est écrit ligne à ligne et forcé sur le disque à la fin de chaque tour, si bien qu’une coupure peut en perdre au plus la fin du tour en cours ; sa dernière ligne coupée est sautée et le journal se poursuit sur une ligne propre. Voir le [dépannage](troubleshooting).
