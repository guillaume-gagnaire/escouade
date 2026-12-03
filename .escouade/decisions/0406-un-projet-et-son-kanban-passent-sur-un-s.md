---
number: 406
id: "un-projet-et-son-kanban-passent-sur-un-s"
title: "Un projet et son Kanban passent sur un serveur par l'API distante : le serveur clone avec ses clés, le Kanban ne passe jamais par le dépôt"
date: "2026-12-03"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-8"
pages: ["a-distance/mode-serveur"]
tickets: ["ESC-8"]
documents: []
supersedes: []
superseded_by: null
changes: [{"page":"a-distance/mode-serveur","added":12,"removed":0}]
accepted_at: "2026-12-03T10:42:03+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

Pour passer un projet du poste sur un escouade-server, il fallait le cloner sur le serveur à la main, puis recréer ses tickets. Le Kanban du poste ne vit que dans ses données (sauf les tickets partagés par des `.yml`, ESC-190). Le pousser dans le dépôt aurait mis dans l'historique des tickets que l'utilisateur ne veut pas forcément y voir.

## Décision

« Envoyer sur un serveur… » est dans le menu du projet. C'est la fenêtre qui le porte : elle lit le poste (`send_*`) et écrit le serveur (`receive_*`) par sa connexion à cet espace.

- **Le dépôt.** Le serveur clone `origin` sur la branche courante, avec ses propres clés. Un projet qu'il a déjà (même origin, ou déjà reçu de ce poste) est « Déjà sur {serveur} ». Un accès refusé s'arrange dans le même écran, avec les commandes des clés SSH (ESC-4). Sans origin, le dépôt part en bundle git, en trames brutes, jusqu'à 60 Mo.
- **Le Kanban.** Il passe ticket par ticket par l'API distante, jamais par des fichiers du dépôt. Les clés, critères, dépendances et fichiers joints suivent ; un fichier de plus de 20 Mo reste sur le poste. Le serveur prend l'identité du poste, pour que les tickets restent ceux de l'utilisateur. Un ticket « En cours » arrive arrêté. Un ticket partagé, d'équipe ou déjà envoyé reste sur le poste.
- **Déplacer ou copier.** « Déplacer » marque chaque ticket « Sur {serveur} » sur le poste : il n'y est plus lancé, ni par le pilote auto ni à la main, jusqu'à « Reprendre ici ».
- **Portée.** Les commandes sont réservées à un poste et chaque réception est journalisée. Aucun outil MCP ne les expose.

## Conséquences

Un serveur prend l'identité du premier poste qui lui envoie un projet, si la sienne avait été tirée au hasard. Les comptes, l'intégration à un service de tickets, les secrets et les agents en cours ne suivent pas, et l'écran le dit. Un Kanban renvoyé ne double pas les tickets déjà là : ils sont reconnus par leur clé.
