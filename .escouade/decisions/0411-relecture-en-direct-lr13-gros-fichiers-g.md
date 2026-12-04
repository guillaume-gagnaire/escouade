---
number: 411
id: "relecture-en-direct-lr13-gros-fichiers-g"
title: "Relecture en direct, LR13 : gros fichiers, générés, binaires, écritures concurrentes, mode serveur et téléphone"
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
accepted_at: "2026-12-03T21:17:35+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

Les cas qui ne se relisent pas comme un fichier de code ordinaire (docs/LIVE-REVIEW.md § 5).

## Décision

Choisi par l'utilisateur le 2026-12-03 (a-76 : la direction A et les recommandations LR1 à LR13, sans changement). Au-delà de 1 Mo ou 20 000 lignes, le suivi n'ouvre pas le fichier ; un bloc de plus de 400 lignes est replié. Les fichiers générés (verrous, linguist-generated ou -diff du .gitattributes, dist, build, target) sont listés, jamais ouverts, relus d'office, refusables en entier. Les binaires ne sont jamais en diff (une image avant / après), refusables en entier. Une écriture de l'agent pendant la relecture refait le diff en gardant la position et les décisions des blocs inchangés ; l'envoi d'un refus vérifie l'empreinte. En mode serveur, le cœur du serveur fait tout et la page reçoit les fichiers par l'API distante. Sur le téléphone, la liste et le diff en lecture, et les demandes avant écriture acceptées ou refusées en entier ; pas de refus par bloc.

## Conséquences

Le seuil de 1 Mo borne aussi ce qui passe par le tunnel du mode serveur.
