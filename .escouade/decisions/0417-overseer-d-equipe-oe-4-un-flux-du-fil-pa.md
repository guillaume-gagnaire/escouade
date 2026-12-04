---
number: 417
id: "overseer-d-equipe-oe-4-un-flux-du-fil-pa"
title: "Overseer d'équipe (OE-4) : un flux du fil par équipe, les rôles jugés à la lecture, l'activation et l'état du bail dits dans le fil"
date: "2026-12-03"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-615"
pages: ["serveur-equipe/overseer-equipe"]
tickets: ["ESC-615"]
documents: []
supersedes: []
superseded_by: null
changes: [{"page":"serveur-equipe/overseer-equipe","added":24,"removed":6}]
accepted_at: "2026-12-04T08:02:52+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

O4-A (`docs/TEAM-OVERSEER.md` §6) veut un fil commun où tout membre parle à l'Overseer d'équipe, chaque message signé par son appareil, ses réponses et ses actions avec « Annuler », et des consignes durables des seuls administrateurs. Le chef d'escouade y a ajouté le 2026-12-03 « Activer l'Overseer d'équipe » sur l'écran, pour un administrateur seul, sans geste dans un terminal. Restaient à fixer : où vit le fil, comment l'écran d'un membre sait où tourne l'Overseer (le bail n'est lisible que par une machine), ce que devient un message d'un appareil retiré, et d'où viennent les consignes.

## Décision

- Le fil est un flux de l'équipe à lui, `escouade/threads`, scellé par la clé de l'équipe de l'époque et signé par l'appareil qui l'écrit ; un message peut nommer un projet de l'équipe. Le serveur le garde comme les autres flux de l'équipe, ouvert à ses appareils.
- Chaque poste juge chaque entrée à la lecture : la signature (une entrée forgée est refusée), le rôle de son auteur à l'époque de l'entrée (une personne dit, annule, active ; une machine répond, agit, consigne, dit son état ; un administrateur seul active), sa forme. Un appareil qui n'est plus dans l'équipe garde ses messages au fil, marqués « appareil retiré de l'équipe », et personne n'y obéit.
- Les écritures de la machine (réponses, actions, consignes, état) portent le jeton du bail : le serveur refuse un jeton dépassé.
- « Activer l'Overseer d'équipe » est une entrée du fil signée par un administrateur, qui nomme une machine de l'équipe, ou l'éteint. Elle prime sur le réglage local de la machine (`team overseer on|off`). La machine qui tient le bail le dit dans le fil (à la prise, puis toutes les 10 min) et dit quand elle s'arrête : l'écran en tire « Tourne sur build-1 », « En attente », « Éteint ».
- Une consigne durable naît d'un message d'un administrateur du fil, avec la garde de l'Overseer d'une personne (les mots cités, les négations, 24 h, les 20 derniers messages) ; la machine l'écrit au fil sous le jeton. Elle ne vaut que si son auteur est administrateur au message et au moment de l'action. La retire son auteur, un administrateur, ou l'Overseer à leur demande.
- « Annuler » est une entrée de la personne ; la machine annule pour l'auteur de la demande ou un administrateur, et dit au fil ce qu'il en est.
- L'écran est servi au téléphone par l'API distante (lire, écrire, annuler, retirer) ; activer reste un geste d'un ordinateur.

## Conséquences

Un flux de plus dans la liste des flux de l'équipe du serveur. Une consigne du réglage de la machine reste lue, à côté de celles du fil. Le rôle de lecteur (TS-4) n'existe pas encore : quand il viendra, il lira le fil sans y écrire (le fil n'admet que les administrateurs et les membres comme personnes).
