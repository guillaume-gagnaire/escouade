---
number: 428
id: "le-serveur-se-sauvegarde-en-marche-depu"
title: "Le serveur se sauvegarde en marche depuis un poste appairé : l'archive passe par l'espace et se chiffre sur le poste, jamais écrite sur le serveur"
date: "2026-12-05"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-35"
pages: ["a-distance/mode-serveur"]
tickets: ["ESC-35"]
documents: []
supersedes: []
superseded_by: null
changes: [{"page":"a-distance/mode-serveur","added":16,"removed":2}]
accepted_at: "2026-12-07T08:36:52+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

Sauvegarder `escouade-server` demandait encore l'hôte : `docker stop`, puis un `tar -czf` du volume, conteneur arrêté. L'utilisateur ne veut plus de terminal après l'installation (ESC-1). La sauvegarde contient les comptes connectés des harness et les secrets du serveur.

## Décision

1. La sauvegarde se lance depuis un poste appairé, dans Réglages › Général de l'espace du serveur. Elle demande une phrase de passe tapée deux fois, puis le choix du fichier. Elle est de la portée `computer`, vérifiée encore dans la commande, et journalisée dans `server-admin.jsonl`.
2. Le serveur s'archive en marche, sans s'arrêter : l'état est enregistré d'abord, chaque fichier est lu en entier et relu s'il change, les bases SQLite sont copiées par SQLite, les verrous de git sont laissés. Ce qu'un agent en plein tour écrit pendant ce temps peut être pris à moitié : l'écran le dit avant de commencer.
3. L'archive garde ce qui ne se refait pas : les données d'Escouade, les secrets, les appareils, les comptes des harness, `.ssh`, et par défaut les projets et leurs worktrees. Elle laisse les caches, `node_modules`, les dossiers marqués `CACHEDIR.TAG` et les harness installés.
4. L'archive passe par morceaux dans la connexion de l'espace et n'est jamais écrite sur le serveur. Le poste la chiffre avec la phrase de passe, qui ne le quitte pas : PBKDF2-HMAC-SHA256 (600 000 tours), puis ChaCha20-Poly1305 par blocs.
5. « Ouvrir une sauvegarde… » la déchiffre en `tar.gz` sur le poste. La restauration se fait ensuite sur l'hôte, dans un volume neuf, conteneur arrêté. La faire depuis Escouade sur un serveur neuf est choisi (a-92, A) : décision `la-restauration-du-serveur-se-fait-aus`, ticket ESC-L811.

## Conséquences

Plus de terminal pour sauvegarder ; il en reste un pour restaurer, jusqu'à ESC-L811. C'est une nouvelle fonction de confidentialité, faite d'algorithmes déjà déclarés : la déclaration ANSSI est à mettre à jour. Une sauvegarde prise pendant un tour peut contenir un fichier à moitié écrit, comme après une coupure de courant ; l'écran le dit.
