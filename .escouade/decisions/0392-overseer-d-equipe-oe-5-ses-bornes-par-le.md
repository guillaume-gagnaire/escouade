---
number: 392
id: "overseer-d-equipe-oe-5-ses-bornes-par-le"
title: "Overseer d'équipe (OE-5) : ses bornes par le verrou, la portée « Overseer d'équipe » du coupe-circuit, la machine muette après 1 h"
date: "2026-11-28"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-616"
pages: ["serveur-equipe/overseer-equipe","serveur-equipe/coupe-circuit","serveur-equipe/fichier-equipe"]
tickets: ["ESC-616"]
documents: []
supersedes: []
superseded_by: null
changes: [{"page":"serveur-equipe/overseer-equipe","added":10,"removed":3},{"page":"serveur-equipe/coupe-circuit","added":3,"removed":3},{"page":"serveur-equipe/fichier-equipe","added":13,"removed":0}]
accepted_at: "2026-11-29T09:00:13+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

O7-A et O8-A (`docs/TEAM-OVERSEER.md` §8 et §9, choix de l'utilisateur du 2026-11-21) demandent que les lancements de l'Overseer d'équipe comptent comme le pilote auto, que l'équipe lui impose des clés `overseer.*`, et que le coupe-circuit d'ESC-546 gagne une portée « Overseer d'équipe ». Restaient à fixer : où vivent ces clés, comment se dit un budget franchi tant que le fil d'OE-4 n'existe pas, sous quel membre comptent ses coûts quand l'équipe compte « par projet », et ce que fait la machine de ses agents quand il est arrêté.

## Décision

- Les sept clés `overseer.*` (enabled, projects, maxAgents, budget, model, engines, mayApprove) entrent dans la liste unique des stratégies, sorte « restreindre » : le moteur des couches et le verrou les croisent avec le poste géré, qui peut les imposer aussi (ADMX, profil, `/etc`). Elles ne valent qu'imposées ; `mayApprove: false` refuse tout ce qui sort (valider, fusionner, pousser, tag, publier), même sous consigne.
- Le coupe-circuit gagne `What::Overseer` (« L'Overseer d'équipe » dans l'écran) : son agent est arrêté tout de suite, ses agents finissent leur tour puis s'arrêtent, et la machine n'en relance aucun tant qu'il tient ; posé pour un projet, il ne lance plus rien dans ce projet.
- Un budget franchi (TS-16 avec `stopAutopilot`, ou `overseer.budget`) : il ne lance plus rien là, ses agents s'arrêtent entre deux tours ; il le dit une fois par mois et par budget dans son réveil et `status`, et dépose aux administrateurs une proposition « changer un réglage » (le fil d'OE-4 la reprendra).
- Ses coûts : les totaux d'une machine de l'équipe portent toujours son membre, quelle que soit la maille (une machine n'est pas une personne) ; sa session compte sous « Overseer d'équipe ».
- Une machine de l'équipe ne lance plus aucun agent de l'équipe après 1 h sans contact, d'office ; `escouade-server team overseer stop` l'arrête en local jusqu'à `on`.

## Conséquences

Sept stratégies de plus dans l'ADMX et la page du site. Sur la machine, un arrêt de l'Overseer bloque aussi le démarrage de ses agents (`team_gate`) : un administrateur qui veut faire tourner un agent à la main sur la machine lève d'abord l'arrêt. Le fil d'OE-4 reprendra ce qu'il dit d'un budget.
