# Cursor CLI (ancien)

Cursor est devenu Grok Build (annonce du 30 novembre 2026) : le CLI de Grok Build (`grok`) est servi par le plugin Grok Build. Ce plugin garde l’ancien Cursor CLI (`agent`), encore publié, sans date de fin annoncée.

Ce plugin fait de l’ancien Cursor CLI un harness d’Escouade, par ACP. Tes agents tournent sur le `agent` de ta machine, avec ton compte Cursor, et leur conversation s’affiche dans Escouade : réponses et raisonnement en direct, outils avec leurs diffs, cartes de permission, de question et de plan, tâches et sous-agents.

Il s’adresse à qui a un compte Cursor, Free compris.

## Passer à Grok Build

Rien ne bouge tout seul : tes agents, tes comptes et tes projets restent sur Cursor tant que tu ne les passes pas.

1. Dans Réglages › Comptes et harness, la carte Cursor CLI dit « Cursor CLI est devenu Grok Build. ». « Passer à Grok Build » ouvre la fenêtre d’installation du plugin Grok Build : rien n’est installé avant « Installer ».
2. Chaque compte Cursor offre alors « Connecter dans Grok Build » : un compte Grok Build neuf, du même nom, avec son propre `GROK_HOME`, connecté par `grok login` ou une clé `xai-`. La clé d’un compte Cursor n’est pas reprise, et rien n’est effacé côté Cursor.
3. Un agent passe sur Grok Build par « Continuer sur Grok Build », dans son menu : une passation, ses consignes redonnées, son dossier de passation en premier message. Un à un ; les autres restent sur Cursor, et un projet qui a Cursor par défaut le garde.

## Ce qu’il demande

- Cursor CLI installé sur la machine (essayé avec la 2026.10.22), connecté par `agent login`.
- Un compte Cursor CLI ajouté dans Réglages › Comptes et harness : le compte de la machine, ou un autre par sa clé d’API.
- Un `agent` resté Cursor CLI. Passé à Grok Build (`cursor-agent update --channel grok`), il est dit « Non pris en charge » et n’est jamais lancé : installe le plugin Grok Build, ou reviens à Cursor CLI par `cursor-agent update --channel cursor`.

## Ce qu’il peut faire

- Il tourne dans Escouade, isolé : c’est un module WASM, sans réseau, sans fichier et sans commande.
- Il décrit à Escouade comment lancer `agent acp`, puis traduit ce que Cursor écrit. C’est Escouade qui lance le programme, jamais le plugin.
- Il accepte seul, en Édits auto, les écritures que Cursor soumet dans le dossier de l’agent (hors `.git`), et tout en Bypass.
- Il refuse aussitôt une demande qui nomme un chemin d’un autre projet quand l’un des deux est privé.
- Il reçoit le jeton du serveur MCP d’Escouade de chaque agent qu’il décrit, pour le donner à la session de Cursor, jamais dans les arguments.

Cursor lit et écrit les fichiers lui-même, sans les faire passer par Escouade : ce qu’il ne demande pas, Escouade ne peut pas l’empêcher.

## Les onglets

- **Installer** : Cursor CLI, le plugin, un compte.
- **Utiliser** : les modes, la vue Cursor CLI, les projets privés.
- **Permissions** : ce que le plugin lit, reçoit et décide, mode par mode.
- **Dépannage** : les messages et quoi faire.
- **Développer** : le dossier, les tests, le lancer seul.
