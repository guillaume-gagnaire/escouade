# Permissions

Cette page dit ce que le plugin fait sur ta machine, et ce qu’il ne peut pas faire.

## Ce qu’il lance

Rien. Le plugin est un module WASM qu’Escouade fait tourner dans son hôte : il n’a ni process, ni commande, ni réseau, ni accès au disque. Son manifeste ne déclare aucune permission de fichier ni de réseau.

C’est le cœur d’Escouade qui trouve `grok` et lance `grok agent stdio --no-auto-update`, avec tes droits : c’est ce que la fenêtre d’installation montre. Le plugin décrit le lancement, et le cœur vérifie cette description avant de lancer quoi que ce soit : le jeton d’Escouade jamais dans les arguments, chaque variable posée déclarée par le manifeste. Une description qui ne tient pas est refusée et l’agent ne démarre pas.

## Les variables qu’il déclare

Son manifeste nomme les variables que ses lancements posent (`permissions.env`), et aucune autre :

| Variable | Valeur | Pourquoi |
|---|---|---|
| `GROK_HOME` | le dossier du compte | posée par le cœur : la connexion, les sessions et la configuration du compte |
| `XAI_API_KEY` | la clé du compte | posée par le cœur, pour un compte par clé |
| `GROK_DISABLE_AUTOUPDATER` | `1` | pas de mise à jour au milieu d’un tour ; `grok update` reste ton geste |
| `GROK_CLAUDE_MCPS_ENABLED`, `GROK_CURSOR_MCPS_ENABLED` | `0` | les serveurs MCP écrits pour Claude Code et Cursor ne partent pas avec Grok |
| `GROK_CLAUDE_HOOKS_ENABLED`, `GROK_CURSOR_HOOKS_ENABLED` | `0` | un hook d’Escouade écrit pour Claude Code ne part pas deux fois |
| `GROK_SANDBOX` | (non posée) | réservée au bac à sable des projets privés |

## Ce qu’il lit

Seulement ce qu’Escouade lui passe : les messages ACP que Grok écrit, et la sortie de `grok -p` d’un texte rédigé. Il ne lit aucun fichier : Grok lit et écrit les siens lui-même (`"fs": false`).

## Les secrets qu’il reçoit

- **Le jeton MCP de l’agent.** À chaque lancement, Escouade lui donne l’adresse et le jeton de son serveur MCP pour cet agent. Le plugin les donne à la session de Grok (`session/new`, le jeton dans un en-tête), sur l’entrée de Grok : jamais dans les arguments. Il n’a pas de réseau pour l’envoyer ailleurs.
- **Aucune clé de compte.** La clé d’un compte est donnée à Grok par le cœur (`XAI_API_KEY`). Le plugin sait seulement que le compte passe par une clé, pour choisir la méthode de connexion (`xai.api_key`, sinon `cached_token`) et dire le bon message quand Grok la refuse.

## Ce qu’il accepte seul, et ce qui va à la carte

Ce que Grok demande (`session/request_permission`) est une carte, avec « Autoriser », « Toujours » et « Refuser », sauf en Bypass, où Grok ne demande rien. Ce que Grok fait sans demander (ses lectures, et ses écritures en Édits auto) échappe à Escouade.

## Les projets privés

Le manifeste ne dit pas que Grok tient la clôture d’un projet privé : un agent de Grok ne démarre pas dans un projet privé, ni à côté d’un dossier clôturé.

## Ce qu’il ne peut pas faire

- lancer `grok` ou tout autre programme ;
- lire ou écrire un fichier, ouvrir une connexion réseau ;
- voir la clé d’API ou la connexion d’un compte ;
- mettre le jeton d’Escouade dans les arguments : le cœur refuse le lancement ;
- allumer le Remote Control de Grok, ou donner sa confiance à un dossier (`--trust`) ;
- passer en Always-approve sans que tu aies choisi le mode Bypass.
