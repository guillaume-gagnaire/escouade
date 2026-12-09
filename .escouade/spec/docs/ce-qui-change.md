---
title: "Ce qui change"
subject: "Docs"
sources: ["design/docs-etude-2-3/PROPOSITIONS.md","src/components/inbox/WhatChanges.svelte","src/lib/what-changes.ts","src-tauri/src/spectouch.rs","src/components/board/TicketCard.svelte","src/components/inbox/InboxViewPane.svelte"]
tickets: ["ESC-846","ESC-849"]
decisions: []
compared: null
---

## Ce que c'est

Là où l'utilisateur valide un ticket, pourquoi il a changé : les réponses de « À toi » qui l'ont tranché, ce que son agent dit avoir fait, et les pages de la spec que son travail change, relues dans son diff comme du code (ESC-846, direction B de l'étude Docs). C'est la place du pourquoi d'un changement depuis que les décisions ne se proposent plus à chaque ticket.

## Comportement

### Où

- Sur la carte d'un ticket « À tester » du Kanban, le bouton « Ce qui change », quand le serveur MCP est allumé.
- Dans la boîte « À toi », dans le détail d'une ligne « Ticket à valider ».
- Elle se relit quand l'agent finit une boucle (son travail a changé) ou qu'un autre ticket s'affiche.

### « Pourquoi », à gauche

- Les réponses de « À toi » marquées décision (`decision: true`) et répondues, attachées au ticket (son agent les a demandées, ou le ticket les attendait par `tickets`), de la plus ancienne à la plus récente : « Ton choix · « À toi » a-12 · <jour> », la question, ce qui a été choisi (les options, oui ou non, le texte), et le mot de l'utilisateur s'il en a laissé un.
- « Écrit par l'agent » : ce que l'agent dit avoir fait (l'avancement de son ticket, ligne par ligne).
- Sans l'un ni l'autre : « Pas encore de bilan de l'agent. »
- « Critères » : chaque critère d'acceptation, « atteint » ou « pas atteint », avec la note de l'agent.

### « La spec, mise à jour avec le code », à droite

- Les pages de `.escouade/spec/` que le diff du ticket change, chacune avec ses lignes ajoutées et retirées ; la première avec ses premières lignes changées (5 au plus, 160 caractères chacune). Un clic sur une page ouvre le diff de la spec du ticket (« La spec dans ESC-12 ») sur elle.
- Aucune page : « Ce ticket ne change aucune page de la spec. » Pendant la lecture : « Lecture du diff… » ; une erreur : « Diff de la spec non lu : … ».
- Une note dit ce qu'est la spec : « La spec, ce sont les fichiers Markdown de .escouade/spec, lus et écrits par les agents : elle se relit ici, dans le diff du ticket. »

## Tests

- `WhatChanges.test.ts`, `spectouch_tests.rs`.
