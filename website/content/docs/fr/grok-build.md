# Grok Build

Grok Build, le CLI de SpaceXAI qui succède à Cursor CLI, fait tourner tes agents dans Escouade. Cette page dit comment l’installer et le connecter, ce que font ses modes et son bac à sable, et ce qu’Escouade ne fait jamais avec lui.

> [!NOTE]
> Grok Build est là depuis Escouade 2.3, par le plugin « Grok Build » (`dev.escouade.grok`). Il a été essayé avec `grok` 2.0.13. Tu viens de Cursor ? Voir [Cursor CLI (ancien)](cursor-cli).

## Installer

Installe Grok Build avec son script :

- Windows (PowerShell) : `irm https://x.ai/cli/install.ps1 | iex`
- macOS et Linux : `curl -fsSL https://x.ai/cli/install.sh | bash`

Escouade le trouve dans le `PATH` sous le nom `grok`. Réglages › Comptes et harness montre l’exécutable trouvé et sa version.

Puis installe le plugin : ouvre la vue Plugins, cherche « Grok Build » dans le store et clique sur « Installer ». La fenêtre d’installation dit ce qu’il pourra faire, et la commande qu’Escouade lancera pour ses agents : `grok --no-auto-update agent stdio`. Le plugin est un module WASM, sans réseau ni fichier : c’est Escouade qui lance `grok`, jamais le plugin.

Escouade coupe la mise à jour automatique de `grok` (`--no-auto-update`), pour qu’il ne change pas de version au milieu d’un tour : `grok update` le met à jour quand tu le décides.

## Connecter un compte

Aucun compte n’existe au départ : un agent ne démarre que sur un compte que tu as ajouté. Dans Réglages › Comptes et harness, clique sur « Ajouter un compte… » et choisis Grok Build :

- **Le compte de la machine** : `~/.grok`, tel que `grok` l’a déjà.
- **Un nouveau compte**, avec son propre dossier (`GROK_HOME`), où `grok` garde sa connexion, ses sessions et sa configuration. Sa connexion est au choix :
  - **Compte xAI** : « Créer et se connecter » lance `grok login` dans un terminal de la fenêtre, qui ouvre ton navigateur. Sur un serveur Escouade, c’est `grok login --device-auth` : un code à taper sur un autre appareil.
  - **Clé d’API** : une clé xAI (`xai-…`, faite sur console.x.ai). Elle est gardée dans le trousseau du système et donnée à ses agents par `XAI_API_KEY`, jamais dans un fichier ni sur une ligne de commande.

Escouade ne lit jamais ta connexion ni tes identifiants. Au lancement, il dit à `grok` comment se connecter : par la clé pour un compte par clé, par la connexion de son dossier sinon. Si aucune ne va, l’agent dit « Connecte ce compte ».

## Les modèles

Le menu « Modèle » propose les modèles de ton compte : ceux que Grok annonce à l’ouverture d’une session, ou, avant le premier agent, ceux que `grok models` liste dans le dossier du compte. Avec `grok` 2.0.13, c’est `grok-4.7`, qui n’a pas de niveau d’effort : le menu « Effort » n’apparaît pas pour Grok Build. Les modèles des autres forfaits dépendent de ton abonnement.

## Les modes et les permissions

Ce que Grok demande est une carte, avec « Autoriser », « Toujours autoriser » et « Refuser ». Le mode fixe ce qu’il demande :

| Mode | Chez Grok Build |
|---|---|
| Demander | Son mode Agent, sans son mode Auto : chaque écriture (dans le dépôt ou hors du dépôt) et chaque commande qui ne fait pas que lire est une carte. |
| Édits auto | `--permission-mode acceptEdits` : il écrit dans le dépôt sans demander ; une écriture hors du dépôt et ses commandes sont des cartes. |
| Plan | Son mode Plan : il étudie et écrit son plan, ses tâches dans le bandeau « Plan ». |
| Bypass | `--always-approve` : il ne demande rien. Il faut « Autoriser le mode Bypass » dans les réglages. |

Escouade ne propose pas son mode Auto pour Grok : celui de Grok est coupé, pour que ses demandes viennent à toi. Grok n’a pas non plus d’outil pour poser une question : quand il lui faut ton choix, il finit son tour sur une carte de question, et ta réponse part avec le message suivant.

> [!NOTE]
> Dans tous les modes, Grok fait sans demander ses lectures, ainsi que `git status` et les autres commandes qui ne font que lire.

Le serveur MCP d’Escouade est donné à sa session : ses agents ont les outils d’Escouade (Kanban, mémoire, demandes…). Les serveurs MCP et les hooks écrits pour Claude Code et pour Cursor, que `grok` lit d’ordinaire, sont coupés pour ses agents.

## Le bac à sable

Dans un [projet privé](mcp#les-projets-prives), la clôture tient par le bac à sable de Grok lui-même :

- **Sous macOS et Linux** (WSL compris), Escouade écrit un profil à lui, `escouade-<empreinte>`, dans le `sandbox.toml` du dossier du compte, et lance `grok` avec `--sandbox`. Le profil refuse, en lecture comme en écriture, les dossiers des autres projets, et laisse écrire dans le dossier de l’agent et le `.git` de son dépôt. Tes propres profils sont gardés. Sous Linux, un refus de lecture demande `bubblewrap` installé.
- **Sous Windows**, Grok n’a pas de bac à sable : un agent de Grok ne démarre pas dans un projet privé, et la conversation dit pourquoi. Choisis un autre harness pour ce projet.

Hors d’un projet privé, Grok tourne sans bac à sable, comme dans ton terminal.

## La vue Grok Build

Le bouton de vue d’un agent ouvre l’interface de `grok` dans un terminal de la fenêtre, sur la même session, dans le dossier du compte de l’agent. Escouade la suit par des hooks HTTP écrits dans ce dossier, jamais dans le projet, et retirés à la fermeture : la carte dit quand l’agent travaille ou a fini, et la conversation se remplit. Escouade ne donne jamais sa confiance à un dossier à ta place (`--trust`). Dans la vue, l’agent n’a pas les outils MCP d’Escouade : la fenêtre le dit au lancement.

## Coût et quota

Grok ne donne pas son usage à Escouade : pas de jauge dans la barre d’état, mais « Usage sur grok.com » dans Réglages › Comptes et harness, qui ouvre grok.com/dashboard/usage, pour un abonnement comme pour une clé d’API. Une limite atteinte arrête le tour sur une carte qui le dit, avec, s’il y en a, le compte ou le harness où continuer.

## Remote Control

Grok Build a un Remote Control, pour suivre ses agents depuis l’app de Grok sur ton téléphone. Escouade ne l’allume jamais : ce serait une autre porte que la sienne vers tes agents. Pour suivre tes agents à distance, utilise [l’app mobile](mobile-app) d’Escouade.

## Ce qui n’est pas encore là

- La jauge d’usage : Grok n’en donne aucune qu’Escouade lise.
- Les projets privés sous Windows.
- Les outils MCP d’Escouade dans la vue Grok Build.
- Les PDF joints, les commandes `/` et les tâches de fond.
