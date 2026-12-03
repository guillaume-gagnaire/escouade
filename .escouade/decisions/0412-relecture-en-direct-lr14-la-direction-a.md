---
number: 412
id: "relecture-en-direct-lr14-la-direction-a"
title: "Relecture en direct, LR14 : la direction A « Dans le texte » plutôt que B « Le banc »"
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

Deux directions rendues (design/live-review-2-3, clair et sombre, 1440 × 900 et 1024 × 728) : A pose les décisions sur chaque bloc dans l'éditeur de VS Code et met la liste du tour dans une vue de sa barre latérale ; B ajoute une file des changements à gauche de l'éditeur, une gouttière de décisions et une barre en pied (docs/LIVE-REVIEW.md § 6).

## Décision

Choisi par l'utilisateur le 2026-12-03 (a-76 : la direction A et les recommandations LR1 à LR13, sans changement). A « Dans le texte » : la puce du suivi dans la barre de la vue, une ligne au-dessus de chaque bloc (Inclus / Écarter, Garder / Refuser…), la raison sous le bloc, la demande d'écrire en bande ambre en haut du texte, la vue « Relecture du tour » et une barre flottante « ‹ 3 sur 6 › · Tout garder ». Écartée : B, dont la file prend 236 px d'un volet de 660 et refait la liste du travail que la conversation montre déjà.

## Conséquences

Coût le plus bas (les widgets sont ceux de VS Code : view zones, une vue de la barre latérale) ; B coûterait 2 à 3 h d'agent de plus.
