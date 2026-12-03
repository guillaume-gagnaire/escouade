---
number: 410
id: "relecture-en-direct-lr11-et-lr12-la-list"
title: "Relecture en direct, LR11 et LR12 : la liste du tour, « Tout garder », et le compte des fichiers relus à la validation"
date: "2026-12-03"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-14"
pages: ["editeur/relecture-en-direct"]
tickets: ["ESC-14","ESC-53","ESC-54","ESC-55","ESC-56","ESC-57","ESC-58","ESC-59"]
documents: ["docs/LIVE-REVIEW.md"]
supersedes: []
superseded_by: null
changes: []
accepted_at: "2026-12-03T21:17:34+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

À la fin du tour, il faut voir ce qui a été relu ou non, tout accepter d'un geste, et le relier à la validation d'un ticket « À tester » (docs/LIVE-REVIEW.md § 4).

## Décision

Choisi par l'utilisateur le 2026-12-03 (a-76 : la direction A et les recommandations LR1 à LR13, sans changement). La liste du tour (dans l'éditeur, et sous le travail de l'agent dans la conversation, avec ESC-12) dit chaque fichier à relire, relu, refusé en partie, généré ou modifié hors de son tour ; « relu » est retenu par fichier et empreinte. « Tout garder » marque tout relu, et accepte les demandes qui attendent en le disant. La validation d'un ticket dit « 4 fichiers sur 6 relus » ; le réglage du projet « Relire avant de valider », éteint par défaut, ajoute une confirmation sans jamais bloquer ; le pilote auto et le serveur MCP n'en tiennent pas compte. Écartés : bloquer la validation, ne rien dire.

## Conséquences

Un clic sur un fichier du bloc de travail d'ESC-12 l'ouvre dans la relecture.
