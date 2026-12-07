---
number: 430
id: "le-travail-entre-deux-messages-au-dessus"
title: "Le travail entre deux messages : la direction A « au-dessus de la réponse » plutôt que B « le récap sous ton message »"
date: "2026-12-03"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-12"
pages: ["conversation/conversation"]
tickets: ["ESC-12"]
documents: ["design/conv-work-2-3/README.md"]
supersedes: []
superseded_by: null
changes: []
accepted_at: "2026-12-07T08:48:07+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

Un tour montrait à la suite ses réflexions, ses outils, ses diffs et ses textes : un long tour noyait la réponse, et ce qui avait changé ne se lisait pas d'un coup d'œil (idée de Metalzoid). Deux directions rendues (design/conv-work-2-3, clair et sombre, 1440 × 900 et 1024 × 728) : A range le travail entre deux messages dans un bloc au-dessus de la réponse qu'il prépare ; B résume tout le tour dans une étiquette sous le message de l'utilisateur.

## Décision

Choisi par l'utilisateur le 2026-12-03 (a-74) : A « le travail au-dessus de la réponse ». Replié, une ligne (étapes, fichiers +/−, commandes, durée) et les fichiers modifiés en puces qui s'ouvrent en diff dans l'éditeur ; déplié, le fil dans l'ordre ; ouvert pendant le tour, replié à sa fin. Écartée : B, qui sépare le travail des textes qui l'expliquent (ils restent épars dans le fil) et cache un tour en cours, qu'on veut souvent suivre.

## Conséquences

Une question, une autorisation, une erreur, le plan, les fichiers envoyés et les pages montrées ne se replient jamais et coupent le travail en deux blocs. L'état de chaque bloc est gardé par conversation sur la machine ; `Ctrl+Maj+E` replie ou déplie tout. La carte « Tâche terminée » compte les fichiers sans les lister de nouveau quand les blocs du tour les montrent.
