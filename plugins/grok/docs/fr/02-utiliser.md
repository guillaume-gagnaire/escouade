# Utiliser

## Lancer un agent

Choisis « Grok Build » dans le menu « Harness » de « Nouvel agent », ou fais-en le harness par défaut d’un projet (Réglages › Projets › Projet, « Harness par défaut »). Chaque agent a son `grok agent stdio`, dans le dossier de son compte.

Ses consignes (celles d’Escouade, du ticket, du projet) partent avec son premier message. Le serveur MCP d’Escouade est donné à sa session : l’agent y a les outils d’Escouade (Kanban, mémoire, demandes à l’utilisateur…). Les serveurs MCP et les hooks écrits pour Claude Code (`~/.claude.json`, `.mcp.json`, `.claude/settings.json`) et pour Cursor (`.cursor/mcp.json`, `.cursor/hooks.json`), que `grok` lit d’ordinaire, sont coupés pour ses agents.

Le menu « Modèle » propose Grok Build (`grok-build`), le modèle par défaut de Grok ; la liste des modèles de ton offre viendra avec la gestion des comptes. L’effort (Bas, Moyen, Élevé) règle son niveau de raisonnement, quand le modèle en a un. Le modèle, l’effort et le mode changent tout de suite.

Un agent arrêté reprend sa session (`session/load`) avec son contexte. Si Grok ne la retrouve plus, une session neuve s’ouvre, Escouade le dit et redonne ses consignes avec un résumé de ce qui a été fait.

Grok n’a pas d’outil pour poser une question : quand il lui faut ton choix, il finit son tour sur une carte de question, et ta réponse part avec le message suivant.

## Les modes

Escouade donne ses quatre modes à Grok, chacun sur un des siens :

| Mode | Chez Grok Build |
|---|---|
| Demander | Son mode Ask : chaque demande de Grok (commande, outil MCP, écriture qu’il soumet) est une carte. |
| Édits auto | Son mode `acceptEdits` : il modifie les fichiers sans demander ; le reste est une carte. |
| Plan | Son mode Plan : il étudie et écrit son plan ; ses tâches s’affichent dans le bandeau « Plan ». |
| Bypass | Son mode Always-approve : il ne demande rien. Il faut « Autoriser le mode Bypass » dans les réglages. |

Grok n’a pas de mode qui ne change rien : il ne tient pas de discussion de l’onglet Docs.

## Les textes rédigés

Choisis Grok Build dans Réglages › Agents › Textes rédigés pour qu’il écrive le nom des agents, les messages de commit, la description d’une pull request. Chaque texte est une question à `grok -p --output-format json`, dans le dossier du compte, la question sur son entrée (jamais sur la ligne de commande), sans outil (`--permission-mode dontAsk`) ; une question qui lit le dossier a `Read`, rien d’autre.

## Ce qui n’est pas encore là

- La vue terminal (l’interface de `grok` dans un terminal de la fenêtre) et la connexion d’un compte depuis Escouade.
- Les projets privés sous Windows : Grok n’y a pas de bac à sable, un agent de Grok n’y démarre pas (sous macOS et Linux, voir Permissions › Les projets privés).
- La jauge d’usage : Grok n’en donne aucune à lire.

Escouade n’allume jamais le Remote Control de Grok Build (le suivi depuis l’app iOS de Grok) : ce serait une autre porte que la sienne vers tes agents.
