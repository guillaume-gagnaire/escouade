# Utiliser

## Lancer un agent

Choisis « Grok Build » dans le menu « Harness » de « Nouvel agent », ou fais-en le harness par défaut d’un projet (Réglages › Projets › Projet, « Harness par défaut »). Chaque agent a son `grok agent stdio`, dans le dossier de son compte.

Ses consignes (celles d’Escouade, du ticket, du projet) partent avec son premier message. Le serveur MCP d’Escouade est donné à sa session : l’agent y a les outils d’Escouade (Kanban, mémoire, demandes à l’utilisateur…). Les serveurs MCP et les hooks écrits pour Claude Code (`~/.claude.json`, `.mcp.json`, `.claude/settings.json`) et pour Cursor (`.cursor/mcp.json`, `.cursor/hooks.json`), que `grok` lit d’ordinaire, sont coupés pour ses agents.

Le menu « Modèle » propose les modèles de ton compte : ceux que Grok annonce à l’ouverture d’une session (ACP), et, avant le premier agent, ceux que `grok models` liste dans le dossier du compte, lu dès qu’il est connecté. En 2.0.13, Grok 4.7 (`grok-4.7`) est le seul, sans niveau d’effort : Escouade n’en propose pas. Le modèle et le mode changent tout de suite.

Un agent arrêté reprend sa session (`session/load`) avec son contexte. Si Grok ne la retrouve plus, une session neuve s’ouvre, Escouade le dit et redonne ses consignes avec un résumé de ce qui a été fait.

Le remplissage du contexte d’un agent est ce que Grok dit à la fin de chaque tour (les jetons du tour), sur la fenêtre de son modèle telle que Grok la donne (256 000 jetons pour Grok 4.7) ; les jetons du tour comptent dans ses statistiques.

Grok n’a pas d’outil pour poser une question : quand il lui faut ton choix, il finit son tour sur une carte de question, et ta réponse part avec le message suivant.

## Venir de Cursor

Un compte Cursor ne se recopie pas : dans la carte Cursor CLI, « Connecter dans Grok Build » crée pour chacun un compte Grok Build neuf, du même nom, avec son `GROK_HOME` (sa clé Cursor n’est pas reprise ; Grok prend une connexion xAI ou une clé `xai-`). Un agent de Cursor passe ici par « Continuer sur Grok Build », un à un, ses consignes redonnées ; rien n’est effacé côté Cursor.

## Les modes

Grok Build 2.0.13 a trois modes de session par ACP : « Agent », « Plan » et « Ask » (lecture seule). Seul, il reprendrait le `permissions.defaultMode` des réglages de Claude Code (`~/.claude/settings.json`) et passerait dans son mode Auto, qui approuve à ta place ; Escouade coupe cet Auto pour ses agents (`GROK_AUTO_PERMISSION_MODE=0`). Ce que fait chaque mode :

| Mode | Chez Grok Build 2.0.13 |
|---|---|
| Demander | Son mode Agent. Chaque écriture, dans le dépôt comme hors du dépôt, et chaque commande qui ne fait pas que lire est une carte. Une commande qui ne fait que lire (`git status`) passe sans carte. |
| Édits auto | Son mode Agent, lancé avec `--permission-mode acceptEdits` : il écrit dans le dépôt sans demander ; une écriture hors du dépôt et chaque commande qui ne fait pas que lire restent des cartes. |
| Plan | Son mode Plan : il étudie et écrit son plan ; ses tâches s’affichent dans le bandeau « Plan ». |
| Bypass | Son mode Agent, lancé avec `--always-approve` : il ne demande rien. Il faut « Autoriser le mode Bypass » dans les réglages, sinon l’option est retirée. |

Édits auto et Bypass passent par une option posée au lancement de `grok`. Changer le mode d’un agent qui tourne vers l’un d’eux, ou depuis l’un d’eux, relance donc `grok` avec les options du nouveau mode, sur sa session (`session/load`) : la conversation continue, une ligne le dit. Vers un mode qui permet moins (de Bypass ou d’Édits auto vers Demander ou Plan, de Bypass vers Édits auto), c’est tout de suite : un tour en cours est arrêté, jamais attendu. Vers un mode qui permet plus, c’est à la fin du tour en cours ; d’ici là Grok demande comme avant. Un message envoyé entre-temps part au nouveau `grok`. Si le relancement échoue, l’agent s’arrête et le dit, sans continuer avec les droits de son ancien mode ; ton message suivant le relance dans le nouveau mode. Entre Demander et Plan, rien n’est relancé : seul le mode de sa session change.

Un agent qui doit rester en lecture seule est mis sur Ask : il lit et répond, il ne change rien.

## La vue Grok Build

Le bouton de vue d’un agent (ou « Vue terminal » par défaut dans Réglages › Agents) ouvre l’interface de `grok` dans un terminal de la fenêtre, sur la même session :

- `grok --resume <session> --no-auto-update` dans le `GROK_HOME` du compte de l’agent ; un agent neuf y commence sa session sous l’id qu’Escouade lui donne (`--session-id`). Le modèle et le mode partent avec (`-m`, `--plan`, `--permission-mode acceptEdits`, et `--always-approve` en Bypass seulement s’il est autorisé).
- Escouade suit l’agent par des **hooks HTTP** : le fichier `hooks/escouade.json` du `GROK_HOME` du compte (des hooks personnels, que `grok` lance sans demander de confiance), jamais dans le projet, jamais avec `--trust`. Ils postent `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `Notification`, `Stop` et `SessionEnd` à l’adresse locale d’Escouade, avec un jeton lu dans la variable `ESCOUADE_HOOK_TOKEN` de ce seul process : le jeton n’est jamais écrit. La carte dit quand il travaille, attend une permission ou a fini, et la conversation se remplit.
- À la fermeture de la vue, le fichier est retiré, et `grok agent stdio` reprend la même session dans Escouade.
- Dans un projet privé, l’interface tourne dans le même bac à sable que son process (`--sandbox escouade-<empreinte>`, voir Permissions › Les projets privés) ; sous Windows, elle ne s’ouvre pas, comme l’agent n’y démarre pas.

Dans la vue, l’agent n’a pas les outils MCP d’Escouade : la fenêtre le dit au lancement.

## Les textes rédigés

Choisis Grok Build dans Réglages › Agents › Textes rédigés pour qu’il écrive le nom des agents, les messages de commit, la description d’une pull request. Chaque texte est une question à `grok -p --output-format json`, dans le dossier du compte, la question sur son entrée (jamais sur la ligne de commande), sans outil (`--permission-mode dontAsk`) ; une question qui lit le dossier a `Read`, rien d’autre.

## Ce qui n’est pas encore là

- Les outils MCP d’Escouade dans la vue Grok Build.
- Les projets privés sous Windows : Grok n’y a pas de bac à sable, un agent de Grok n’y démarre pas (sous macOS et Linux, voir Permissions › Les projets privés).

Escouade n’allume jamais le Remote Control de Grok Build (le suivi depuis l’app iOS de Grok) : ce serait une autre porte que la sienne vers tes agents.
