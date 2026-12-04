---
number: 415
id: "relecture-en-direct-lr8-a-lr10-apres-ecr"
title: "Relecture en direct, LR8 à LR10 : après écriture, refuser un bloc le défait sur le disque et le dit à l'agent sans arrêter son tour"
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
accepted_at: "2026-12-03T21:17:36+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

Quand les écritures sont acceptées d'office, refuser un changement doit le défaire et le dire à l'agent, sans casser son tour, et sans toucher aux blocs voisins (docs/LIVE-REVIEW.md § 3.2 à 3.4).

## Décision

Choisi par l'utilisateur le 2026-12-03 (a-76 : la direction A et les recommandations LR1 à LR13, sans changement). « Refuser… » sur un bloc le défait tout de suite sur le disque, par le cœur, si le fichier n'a pas changé depuis ce que montre l'éditeur (empreinte) ; sinon le bloc redevient « à relire ». La raison part par l'outbox de l'agent (modifiable et annulable pendant le délai avant l'envoi pendant un tour, les refus d'un fichier regroupés), selon MidTurn : en file pour Claude Code, tout de suite pour Codex et Copilot CLI, à la fin du tour pour OpenCode et Cursor ; jamais d'interruption. Dans la conversation, une ligne du travail du tour, pas une bulle. Un bloc est un hunk du diff du tour ; refuser un bloc laisse les autres ; un bloc changé après décision redevient à relire ; « Annuler » 10 s ; « Refuser le fichier… » rend le contenu du début du tour (un nouveau fichier est supprimé, rendu par Annuler pendant la session). Écartés : défaire à l'envoi d'une relecture groupée, seulement le dire, interrompre le tour.

## Conséquences

L'édition suivante de l'agent sur un passage défait échoue, et il relit le fichier, ce que la note lui demande ; à vérifier sur les quatre harness.
