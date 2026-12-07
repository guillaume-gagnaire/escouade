---
number: 426
id: "le-serveur-s-administre-depuis-un-poste-a"
title: "Le serveur s'administre depuis un poste appairé : plus de terminal après l'installation, chaque geste confirmé et journalisé"
date: "2026-12-03"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-1"
pages: ["a-distance/mode-serveur","a-distance/api-distante"]
tickets: ["ESC-1"]
documents: []
supersedes: []
superseded_by: null
changes: [{"page":"a-distance/mode-serveur","added":30,"removed":4}]
accepted_at: "2026-12-07T08:34:07+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

Après avoir monté `escouade-server` sur Coolify, l'utilisateur a dû ouvrir le terminal du conteneur pour chaque geste : un code d'appairage, la liste des appareils, l'état, les journaux, un harness. Il veut ne plus toucher le terminal après l'installation.

## Décision

1. Seuls restent au terminal l'installation, le premier code, la nouvelle image (tirée sur l'hôte), la sauvegarde du volume et les lignes `extra_hosts` du Compose. Tout le reste se fait dans les réglages de l'espace du serveur.
2. Ces gestes sont d'un poste seulement : portée `computer`, vérifiée encore dans la commande ; le refus d'un autre appareil est journalisé.
3. Un geste qui change quelque chose demande une confirmation et va dans le journal du serveur ; ceux des appareils aussi dans `server-admin.jsonl` des données, jamais avec un code.
4. L'état et la fin du journal du serveur se lisent dans Réglages › Général de l'espace (`server_overview`, `server_logs`).
5. Dans l'image, la commande donnée est `docker compose pull && docker compose up -d`, qui reprend l'étiquette du Compose ; sur Coolify, Escouade donne son bouton (Advanced › Pull Latest Images & Restart) et pas de commande.

## Conséquences

Un deuxième appareil, un retrait, un coup d'œil au journal se font sans shell. Le journal du serveur, qui nomme appareils et projets, est lisible de tout poste appairé : il ne porte toujours ni code, ni jeton, ni secret. L'entrée d'une machine dans l'équipe et l'Overseer d'équipe (ESC-L767), la sauvegarde (ESC-L768) restent à faire.
