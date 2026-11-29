---
number: 395
id: "cles-ssh-du-serveur-gerees-depuis-l-espa"
title: "Clés SSH du serveur gérées depuis son espace : générées ici, jamais rendues, hôtes acceptés sur empreinte, un bloc à Escouade dans ~/.ssh/config"
date: "2026-11-29"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-4"
pages: ["a-distance/mode-serveur"]
tickets: ["ESC-4"]
documents: []
supersedes: []
superseded_by: null
changes: [{"page":"a-distance/mode-serveur","added":10,"removed":0}]
accepted_at: "2026-11-29T11:56:11+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

Avec `escouade-server` sous Docker (`HOME=/data`), cloner ou pousser en SSH demandait d'ouvrir un terminal du conteneur pour faire une clé, la copier, accepter l'hôte et écrire `~/.ssh/config`. L'utilisateur ne veut plus de terminal après l'installation (« UX des serveurs et de l'équipe »).

## Décision

1. Une page Réglages de l'espace › Clés SSH, après Comptes et harness, sur la machine du cœur de l'espace (le serveur, ou le poste).
2. La clé est générée par Escouade (ed25519, format OpenSSH, sans phrase de passe : le serveur s'en sert seul), en `0600`. Une clé importée est écrite telle quelle et jamais relue ; une clé sous phrase de passe est refusée. Aucune commande ne rend une clé privée.
3. Un hôte n'entre dans `known_hosts` qu'après « Accepter » sur ses empreintes montrées (comparées à celles de GitHub et GitLab) ; ce qui est écrit est exactement ce qui a été lu, gardé par son id.
4. La config par hôte s'écrit dans un bloc à Escouade en tête de `~/.ssh/config`, entre deux marqueurs et fermé par `Host *` ; les lignes de l'utilisateur ne sont jamais touchées.
5. Un hôte de la liste d'un projet du réseau privé peut passer par la porte (`ProxyCommand <escouade-server> via %h %p`), seulement quand elle tourne.
6. Toutes les commandes sont de la portée `computer`, vérifiée encore dans la commande ; aucun outil MCP ; chaque geste dans `ssh-keys.jsonl`, sans clé.

## Conséquences

Git en SSH se règle sur le serveur sans terminal. Les agents tournent sous le même compte et peuvent lire `~/.ssh` (git en a besoin) : la page le dit et conseille une clé de déploiement par dépôt. Un agent garde, par son `GIT_SSH_COMMAND`, le `ProxyCommand` de la porte, qui l'emporte sur celui ou le `ProxyJump` d'un hôte du bloc.
