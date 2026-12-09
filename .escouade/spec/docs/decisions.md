---
title: "Décisions"
subject: "Docs"
sources: ["design/docs-etude-2-3/PROPOSITIONS.md","docs/DOCS-B5.md","src-tauri/src/specsearch.rs","src/components/inbox/WhatChanges.svelte","src/lib/what-changes.ts"]
tickets: ["ESC-259","ESC-263","ESC-303","ESC-377","ESC-482","ESC-644","ESC-844","ESC-846","ESC-848","ESC-849"]
decisions: [115]
compared: null
---

## Ce que c'est

Le registre des décisions sur le produit, `.escouade/decisions/` du dépôt : une décision par fichier, qui dit son contexte, ce qui est décidé et ce qui en découle. Depuis la 2.3, c'est une **archive lisible** : Escouade n'en demande, n'en accepte ni n'en numérote plus. Un choix sur le produit se tranche dans la boîte « À toi », et son pourquoi se relit dans « Ce qui change » des tickets qu'il débloque (voir *Ce qui change*).

## Comportement

### Le registre

- Une décision acceptée : `.escouade/decisions/<NNNN>-<id>.md` (par exemple `0014-tarif-famille.md`). Une proposition restée ouverte : `.escouade/decisions/<id>.md`, sans numéro ; elle le reste, rien ne l'accepte plus.
- Son en-tête : son numéro, son id, sa date, son état (`proposed`, `accepted`, `superseded`), son origine et sa référence, ses liens (`pages`, `tickets`, `documents`), ce qu'elle remplace et ce qui l'a remplacée. Puis trois parties : Contexte, Décision et Conséquences.
- Les fichiers ne sont ni réécrits ni renumérotés : les numéros existants restent, et une page de spec qui cite une décision (`decisions: [3, "tarif-famille"]`) la cite toujours.

### La trouver

- Ctrl+K la trouve par son numéro (« 5 », « #5 »), son titre ou son texte, et l'ouvre dans l'éditeur (voir *Spécification*).
- Les agents la lisent dans le fichier ; les outils `list_decisions`, `read_decision`, `propose_decision` et `replace_decision` sont retirés (voir *Docs du projet*).

### Les décisions d'aujourd'hui : « À toi »

- Un agent qui attend un choix sur le produit le demande par `ask_user` avec `decision: true`. Une fois répondue, la demande reste attachée aux tickets qui l'attendaient (`tickets` de `ask_user`) et au ticket de l'agent.
- À la validation de ces tickets, « Ce qui change » la rappelle : la question, l'option choisie et le jour (« Ton choix · « À toi » a-12 · … »).
- Plus aucune décision n'est numérotée à la validation d'un ticket.

## Limites

- Les propositions laissées ouvertes avant la 2.3 le restent : aucun écran ne les accepte.
- La description de `decision` dans `ask_user` dit encore de proposer la décision par `propose_decision`, retiré (à corriger).

## Tests

- `specsearch_tests.rs` (une décision par son numéro), `WhatChanges.test.ts`.
