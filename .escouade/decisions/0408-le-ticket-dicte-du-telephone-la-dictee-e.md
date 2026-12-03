---
number: 408
id: "le-ticket-dicte-du-telephone-la-dictee-e"
title: "Le ticket dicté du téléphone : la dictée en direct du système, le découpage « critère : », le verrou avant de créer"
date: "2026-11-28"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-575"
pages: ["a-distance/app-mobile"]
tickets: ["ESC-575"]
documents: []
supersedes: []
superseded_by: null
changes: [{"page":"a-distance/app-mobile","added":9,"removed":0}]
accepted_at: "2026-12-03T14:31:00+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

MO-11 (ESC-575) construit « Nouveau ticket » sur le téléphone (M16 : un ticket dicté, son titre et ses critères tirés de la dictée et relus ; « Créer dans À faire » ou « Créer et lancer » sous verrou ; M9 : la dictée du système, sur l'appareil). Trois questions restaient : comment entendre en direct (la feuille de reconnaissance d'Android ne rend que le texte final), comment tirer le titre et les critères de ce qui est dit, et quand demander le verrou de « Créer et lancer ».

## Décision

1) Le plugin du téléphone gagne une dictée en direct : `listen({ lang })`, `stopListening()`, les événements `heard` (la phrase en cours, `final` une fois posée) et `listenEnded` (`stopped`, `silence`, `error`). Android : `SpeechRecognizer` dans l'app, résultats partiels, hors ligne préféré, relancé phrase après phrase, la permission du micro (RECORD_AUDIO) demandée la première fois ; iOS : `SFSpeechRecognizer` avec résultats partiels, sur l'appareil quand il le permet. L'audio ne part jamais au cœur. Le micro du clavier reste, dans le champ de ce qui a été dit.
2) Le découpage : « critère » (ou « criterion »), avec ou sans deux-points, commence un critère jusqu'au suivant ; le pluriel seulement avec ses deux-points ; « titre : » au début nomme le titre, sinon la première phrase (coupée à un mot au-delà de 80 caractères) ; la description est ce qui précède le premier critère. Ce que l'utilisateur corrige à la main ne suit plus la dictée.
3) « Créer et lancer » demande le verrou **avant** de créer : annulé, rien n'est créé. Puis `ticket_create` et `ticket_start` (déjà de la portée « téléphone » : la liste des commandes ne change pas) ; un ticket créé qui ne démarre pas reste dans « À faire » et le Kanban le dit.

## Conséquences

Le téléphone demande le micro (et sous iOS la reconnaissance de la parole) ; son manifeste Android porte RECORD_AUDIO et la requête du service de reconnaissance. MO-5 (ESC-571) apporte de son côté `dictate`, la feuille de reconnaissance sans résultats partiels, pour la conversation : deux voies de dictée coexistent dans le plugin, à réunir plus tard sur `listen` si l'on veut le direct partout. La dictée native n'est pas essayée sur un vrai téléphone dans ce ticket (rien n'y est installé) : l'essai réel reste un geste de l'utilisateur.
