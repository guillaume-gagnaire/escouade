---
number: 423
id: "cloisonnement-windows-wb-6-l-interface"
title: "Cloisonnement Windows, WB-6 : « Barrière » dit d'après le cœur, la règle posée dès l'allumage de « Projet privé », les refus dits avec leur geste"
date: "2026-12-05"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-716"
pages: ["projets/cloisonnement-windows","projets/projets-prives","fenetre/reglages"]
tickets: ["ESC-716"]
documents: []
supersedes: []
superseded_by: null
changes: []
accepted_at: "2026-12-07T08:29:30+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

WB-4 (ESC-712) lance sous Windows natif chaque agent clôturé d'un projet privé derrière la barrière du système, ou ne le lance pas. L'interface disait encore « Garde-fou » pour tous les harness, et SEC-08 « une commande peut la contourner ». WB-6 doit dire la barrière sans jamais la dire à tort.

## Décision

- Le cœur dit l'état (`barrier_status`) : la barrière s'applique (Windows natif, lanceur présent), elle tient (le dossier du projet passe W3, aucune pose refusée pour ses agents), et le genre de chaque harness d'Escouade (Copilot CLI refusé). La fenêtre ne dit « Barrière » que sur ce qu'il rend ; elle ne déduit rien. Un refus qui vient de l'agent seul (un agent sur le Principal) n'empêche pas « Barrière » pour le projet : il est dit dans sa conversation.
- À l'allumage de « Projet privé » sous Windows, la ligne de W8 est dite une fois, sans accord à part, et la pose se fait aussitôt pour un agent de chaque ensemble, ses refus seuls (le reste au lancement de chaque agent) ; son avancée et sa fin sont dites (`UiEvent::Barrier`).
- Un lancement refusé (W3) se dit dans la conversation comme une note de la barrière, avec « Ouvrir « Projet privé » ». Un outil dont la sortie dit un refus de Windows (W4 : accès refusé, EPERM, EACCES…) sous la barrière est dit une fois par tour, avec les trois dossiers où l'agent écrit. Le texte reste du texte.
- SEC-08 dit la barrière sous Windows, et « une commande peut la contourner » de ce qui reste un garde-fou.

## Conséquences

- La pose à l'allumage peut prendre du temps sur un gros projet : elle tourne hors du fil de l'interface et dit son avancée au plus toutes les 150 ms.
- Le refus W4 se lit aux mots de la sortie de l'outil : un outil qui tait le refus n'est pas dit, et un « accès refusé » d'une autre cause sous la barrière l'est (la note dit où l'agent écrit, ce qui reste juste).
- Le retrait (WB-5) n'est pas fait ici : la doc du site en dit le geste.
