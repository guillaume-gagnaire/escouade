---
number: 409
id: "relecture-en-direct-lr1-lr5-lr6-un-inter"
title: "Relecture en direct, LR1, LR5, LR6 : un interrupteur par agent, un agent suivi par éditeur, dans sa source"
date: "2026-12-03"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-14"
pages: ["editeur/relecture-en-direct"]
tickets: ["ESC-14","ESC-53","ESC-54","ESC-55","ESC-56","ESC-57","ESC-58","ESC-59"]
documents: ["docs/LIVE-REVIEW.md"]
supersedes: []
superseded_by: null
changes: [{"page":"editeur/relecture-en-direct","added":38,"removed":0}]
accepted_at: "2026-12-03T21:17:33+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

L'utilisateur reprend le 2026-12-02 la suggestion d'un éditeur qui suit l'agent à droite de la conversation et ouvre chaque fichier modifié en diff. Il faut dire quand le suivi s'allume, combien d'agents un éditeur suit et dans quel dossier (docs/LIVE-REVIEW.md § 2.1, 2.5, 2.6).

## Décision

Choisi par l'utilisateur le 2026-12-03 (a-76 : la direction A et les recommandations LR1 à LR13, sans changement). Un interrupteur « Relire en direct » par agent (l'œil de l'en-tête de sa conversation et du menu de sa carte) ouvre l'éditeur dans un volet à droite (40 / 60) ou réutilise celui qui est ouvert ; rien ne s'ouvre sans ce geste. Un seul agent suivi par éditeur : celui dont l'œil est allumé, et s'il y en a plusieurs, celui du volet actif. L'éditeur suit l'agent dans sa source (son worktree, ajouté à l'espace de travail de la vue, ou le projet) ; ce qui lui est attribué vient de ses appels d'outils, jamais du seul observateur de fichiers. Écartés : suivre dès que l'éditeur est ouvert, un mode du projet, tous les agents mêlés dans un éditeur.

## Conséquences

La vue VS Code reste unique dans la page. Un agent sans worktree qui partage le dossier du projet voit les écritures des autres dites « modifié hors de son tour ».
