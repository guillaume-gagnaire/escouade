# Grok Build

Ce plugin fait de Grok Build, le CLI `grok` de SpaceXAI (qui succède à Cursor CLI), un harness d’Escouade, par ACP. Tes agents tournent sur le `grok` de ta machine, avec ton compte, et leur conversation s’affiche dans Escouade : réponses et raisonnement en direct, outils, cartes de permission et de question, plan.

Il s’adresse à qui a un compte Grok Build ou une clé d’API xAI.

## Ce qu’il demande

- Grok Build installé sur la machine (essayé sur Grok Build 2.0.13, sur un vrai compte ; les tests passent par un faux `grok` calé sur ses flux réels), trouvé sous le nom `grok`.
- Un compte Grok Build ajouté dans Réglages › Comptes et harness : un dossier connecté par `grok login`, ou une clé d’API xAI.

## Ce qu’il peut faire

- Il tourne dans Escouade, isolé : c’est un module WASM, sans réseau, sans fichier et sans commande.
- Il décrit à Escouade comment lancer `grok --no-auto-update agent stdio`, puis traduit ce que Grok écrit. C’est Escouade qui lance le programme, jamais le plugin.
- Il coupe ce que `grok` reprend d’autres outils : les serveurs MCP et les hooks de Claude Code et de Cursor, et sa propre mise à jour.
- Il reçoit le jeton du serveur MCP d’Escouade de chaque agent, pour le donner à la session de Grok, jamais dans les arguments.
- Il fait rédiger des textes (nom d’un agent, message de commit…) par `grok -p`, sans outil qui écrive.
- Il décrit la vue Grok Build : l’interface de `grok` qui reprend la session de l’agent, suivie par des hooks HTTP écrits dans le `GROK_HOME` du compte, jamais dans le projet.
- Il lit les modèles d’un compte par `grok models`.

Grok lit et écrit les fichiers lui-même, sans les faire passer par Escouade : ce qu’il ne demande pas, Escouade ne peut pas l’empêcher. Dans un projet privé, sous macOS et Linux, son propre bac à sable tient la clôture (un profil d’Escouade, `--sandbox`) ; sous Windows, où il n’en a pas, un agent de Grok n’y démarre pas.

## Venir de Cursor

Un compte Cursor ne se recopie pas : dans la carte Cursor CLI, « Connecter dans Grok Build » crée pour chacun un compte Grok Build neuf, du même nom, avec son `GROK_HOME` (sa clé Cursor n’est pas reprise ; Grok prend une connexion xAI ou une clé `xai-`). Un agent de Cursor passe ici par « Continuer sur Grok Build », un à un, ses consignes redonnées ; rien n’est effacé côté Cursor.

## Les onglets

- **Installer** : Grok Build, le plugin, un compte.
- **Utiliser** : ce que fait chaque mode sur Grok, la vue Grok Build, les textes rédigés.
- **Permissions** : ce que le plugin lit, reçoit et décide.
- **Dépannage** : les messages et quoi faire.
- **Développer** : le dossier, le faux `grok`, les tests.
