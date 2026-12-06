---
number: null
id: "la-restauration-du-serveur-se-fait-aus"
title: "La restauration du serveur se fera aussi depuis Escouade, d'un poste appairé, sur un serveur neuf"
date: "2026-12-05"
state: "proposed"
origin: "ticket"
origin_ref: "ESC-35"
pages: ["a-distance/mode-serveur"]
tickets: ["ESC-35", "ESC-L811", "ESC-78"]
documents: []
supersedes: []
superseded_by: null
changes: [{"page":"a-distance/mode-serveur","added":1,"removed":1}]
accepted_at: ""
accepted_by: ""
---

## Contexte

ESC-35 sauvegarde le serveur depuis un poste, sans terminal. La restauration restait une commande sur l'hôte. « Ouvrir une sauvegarde… » donne le `tar.gz` sur le poste, puis on le verse dans un volume neuf, conteneur arrêté. La question a été posée à l'utilisateur dans « À toi » (a-92) : la restauration doit-elle aussi se faire dans Escouade ?

## Décision

L'utilisateur a choisi **A · restaurer aussi depuis Escouade**, dans un ticket à la suite (ESC-L811, fait par ESC-78 : docs/REMOTE.md « Restaurer le serveur »).

1. La restauration se fait depuis un poste appairé, sur un serveur neuf : il vient d'être installé et appairé, il n'a ni projet ni agent. Le geste est réservé aux postes, confirmé et journalisé dans `server-admin.jsonl`, comme la sauvegarde.
2. La sauvegarde se déchiffre sur le poste, et la phrase de passe ne le quitte pas. L'archive monte ensuite par morceaux dans la connexion de l'espace.
3. Le serveur vérifie l'archive avant d'écrire : les noms, les liens, la place libre. Il écrit à part, jamais sur ses données vivantes, puis bascule au redémarrage en gardant l'ancien dossier tant que le nouveau n'a pas démarré.
4. La restauration sur l'hôte, documentée par ESC-35, reste le geste de secours.
5. Les appareils appairés au serveur neuf sont gardés dans le serveur restauré : le poste qui restaure se reconnecte seul. L'utilisateur peut encore en décider autrement (« À toi », a-93).

## Pourquoi

L'utilisateur ne veut plus de terminal après l'installation (ESC-1, ESC-35). Une sauvegarde qu'on ne sait restaurer qu'en ligne de commande laisse le terminal au moment le plus délicat, quand le serveur est perdu. Restaurer sur un serveur neuf seulement évite de mêler deux états. Écrire à part puis basculer protège les données d'un serveur qui redémarre mal.

## Conséquences

Il ne restera au terminal que l'installation et le premier code. La restauration par l'hôte reste dans la doc comme secours. Si ESC-L811 garde les algorithmes d'ESC-35, il n'y a rien de nouveau à déclarer à l'ANSSI.
