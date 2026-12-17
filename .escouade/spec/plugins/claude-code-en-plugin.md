---
title: "Claude Code en plugin"
subject: "plugins"
sources: ["docs/PLUGINS-DESIGN.md §4 (INT-10.5)","docs/PLUGINS-DESIGN.md §8.27 (ESC-347)","docs/TODO-2.2.md, INT-10.1 à 10.5","Ticket ESC-226","plugins/claude/README.en.md"]
tickets: ["ESC-226","ESC-347","ESC-352","ESC-364","ESC-369","ESC-553","ESC-896"]
decisions: [292]
compared: null
---

# Claude Code en plugin

La conversation des agents de Claude Code passe par le plugin de première main `dev.escouade.claude-code` (INT-10.5) : un module WASM depuis ESC-347 (`run.wasm`, sa crate `escouade-plugin-claude` dans `plugins/claude/`), avec sa version à lui, joué dans l'hôte de l'app. Il est au registre des plugins livrés et sur le store (sa page pointe vers ce dossier). Pour l'utilisateur, rien ne change : mêmes agents, mêmes comptes, mêmes modèles par compte, même quota et même changement de compte au seuil, même passation, mêmes textes rédigés, même vue terminal.

## Ce que fait le plugin

- Il décrit le lancement (le flux stream-json, le modèle, l'effort et le mode, les consignes ajoutées, la session à reprendre ou copier, les dossiers lus sans question, le serveur d'Escouade par un fichier privé de l'agent) ; le cœur trouve `claude`, vérifie la description et le lance, chaque compte dans son `CLAUDE_CONFIG_DIR`.
- Il pose `initialize` comme première ligne, puis dit au cœur les commandes et les modèles du compte, et que l'agent est prêt.
- Ce que Claude Code écrit lui arrive et repart en éléments de la conversation : textes et raisonnements au fil de l'écriture, appels avec leur diff, sous-agents et tâches de fond, cartes de permission et questions, estimation du tour en cours, fin de tour avec le coût par modèle, quota, limite d'usage, connexion perdue.
- Un changement de modèle, d'effort ou de mode, une interruption, un titre, une tâche arrêtée et le lien à claude.ai passent par le protocole de contrôle : le cœur attend la réponse de Claude Code, comme avant.
- Il décrit aussi le lancement de la vue terminal (`terminal/launch`) : ses arguments et son fichier de réglages privé (`--settings`), où il met ses hooks et, depuis la 2.2.8, le bloc `env` de ses fonctionnalités expérimentales (voir *Pilotage de Claude Code*, « Fonctionnalités expérimentales »).

Son manifeste déclare une seule variable que ses lancements posent (`permissions.env` : `CLAUDE_CODE_ARTIFACT`) ; ni réseau, ni secret, ni fichier, ni commande. L'hôte l'applique. Il demande seulement les plafonds de mémoire et de temps d'un tour (`limits`) : un message peut porter 24 Mio en base64. Ses fonctionnalités expérimentales ne sont pas des variables du process : elles vont dans le fichier de réglages privé de la vue terminal, que Claude Code lit.

Ses réglages (2.2.8) : le groupe « Fonctionnalités expérimentales » (`experimental.codeMode`, `experimental.agentTeams`, `experimental.others`, pour tous les projets), et les mêmes pour un projet (`experimental.project.*`, portée `project`), tous `repo: false`.

## Ce qui reste au cœur

Le moteur `Claude` du registre garde ce qui n'est pas la conversation : ses capacités, les comptes, les modèles d'un compte sans agent, les textes rédigés (`claude -p`), la vue terminal et ses hooks, le serveur MCP d'Escouade. L'état de chaque agent reste au cœur : sa conversation, son plan, ses demandes en attente, et sa marque de Code Mode (lue dans le transcript, `repl-mode`), qui lui refuse le flux stream-json. Une lecture d'un fichier que l'utilisateur a joint reste acceptée sans carte, par le cœur.

La lecture d'une connexion (ce que Claude Code garde dans son dossier et, sous macOS, son trousseau, l'empreinte d'une connexion) est au cœur seul, dans la crate `escouade-engines` (`signin.rs`, réexportée par `src-tauri/src/engine/claude/mod.rs`) : le plugin ne voit jamais une connexion. Il ne garde que les mots d'un tour qui l'a perdue, pour les traduire. Le cœur garde aussi ce qui décide : relancer un agent une fois sa connexion bonne, et le quota lu au point d'accès OAuth avec les réglages réseau de l'app.

**Ce que `terminal/launch` reçoit en plus (ESC-553).** Un module ne peut pas demander ses réglages pendant un tour : le cœur les lui passe avec l'appel (`settings`, ceux du plugin pour le projet de l'agent, par leurs rangs), avec la version du harness qu'il a lue (`version`), le nom de ce qui route le compte ailleurs que l'API d'Anthropic (`gateway`, jamais une valeur) et si la session ne se reprend que dans son terminal (`terminalOnly`). Le plugin les lit dans les paramètres bruts : il se compile toujours contre le protocole 0.1.2 publié, qui ne les a pas, et un cœur d'avant ne les donne pas (rien n'est passé).

**La vue Claude Code passe par le module** (`view/translate`, ESC-352) : le cœur lit le transcript et passe ses lignes au plugin, une seule traduction pour les deux vues. Le coût d'un tour de la vue reste calculé par le cœur, sur l'usage de ses messages aux prix publics, et rendu au plugin avec la fin du tour. Voir *Le contrat des harness en process*.

## Un arrêt se dit

Coupé pour l'app ou pas chargé, un agent de Claude Code dit au lancement « Le plugin Claude Code (dev.escouade.claude-code) est coupé ou n'est pas chargé : rallume-le dans la vue Plugins… » et garde sa session ; rallumé, il reprend. Un plugin qui plante pendant un tour est relancé comme tout plugin de harness et la conversation le dit (voir *Le contrat des harness en process*). Les textes rédigés et le quota d'un compte ne passent pas par lui. Sa vue terminal marche plugin coupé, mais la conversation ne la suit plus, et le dit.

## Écrire dans la configuration d'un agent demande toujours (ESC-896)

Une écriture dans `.claude`, `.gemini`, `.vibe`, `.cursor`, `.opencode`, `.agents`, `.husky`, `.githooks`, `.mcp.json` ou `.goose*`, à tout niveau, a toujours sa carte, en « Accepter les modifications » et en « Auto » aussi ; « Tout accepter » ne change pas. Claude Code ne le fait de lui-même que pour `.claude`, `.husky` et `.mcp.json`. Le plugin (2.2.9) pose deux choses dans la session, jamais dans les réglages de l'utilisateur ou du projet :

- **un hook `PreToolUse`** déclaré dans `initialize`, auquel il répond « ask » pour un outil qui écrit là et pour une commande qui y écrit (les verbes connus, une redirection). Une règle `allow` de l'utilisateur ne l'annule pas ; sans réponse, l'appel est refusé ;
- **des règles `ask`** (`apply_flag_settings`), posées à la première écriture gardée et retirées en « Tout accepter » : en « Auto », elles seules tiennent devant le classifieur de Claude Code pour les trois dossiers qu'il garde déjà.

**Un worktree n'est pas de la configuration** : `.claude/worktrees/<nom>/` est la racine d'un worktree, et ce qui suit se juge comme depuis elle. Un sous-agent en `isolation: worktree`, ou un chef qui corrige le fichier d'un ticket, y écrit donc sans carte (`.claude/worktrees/x/src/a.rs`), en « Auto » et dans la vue Claude Code aussi ; `.claude/worktrees/x/.claude/settings.json` ou `.claude/worktrees/x/.mcp.json` demandent, comme un `..` qui en sort, un nom court de Windows et un fichier posé directement dans `.claude/worktrees`. Les règles couvrent tout `.claude` sauf `worktrees` : elles restent en place pour la session, aucune n'est retirée pour une écriture dans un worktree.

La carte n'offre pas « Toujours autoriser ». Limites connues : un script qui écrit là lui-même n'est pas vu ; en « Auto », dans la vue Claude Code aussi, une commande qui écrit dans `.claude`, `.husky` ou `.mcp.json` reste jugée par le classifieur, et pas par une règle (les outils qui écrivent un fichier demandent) ; Claude Code demande de lui-même pour un worktree dans un worktree ; dans la vue Claude Code, seules les règles sont posées, au lancement et selon le mode de ce moment, et une redirection n'y est pas vue.

## Un agent en lecture seule ne lance rien (ESC-364)

Un agent en lecture seule (l'Overseer, depuis le retrait des discussions des Docs) perd les outils qui écrivent ou lancent une commande, et ceux qui lui restent sont refusés d'office s'ils arrivent : `Edit`, `Write`, `MultiEdit`, `NotebookEdit`, `Bash`, `PowerShell` (le shell ordinaire de Claude Code sous Windows), `Monitor` et `EnterWorktree`, qui crée un worktree. La liste est tenue des deux côtés, le plugin et le cœur, qui ne se lient pas : un test du cœur vérifie qu'elles sont les mêmes. Le Code Mode, qui lance du code, ne lui est jamais passé.
