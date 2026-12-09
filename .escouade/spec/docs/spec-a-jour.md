---
title: "Spec tenue à jour"
subject: "Docs"
sources: ["docs/SPEC-AGENTS.md","design/docs-etude-2-3/PROPOSITIONS.md","src-tauri/src/docsimport.rs","src-tauri/src/told.rs","src-tauri/src/board.rs","src-tauri/src/mcp/docs.rs"]
tickets: ["ESC-263","ESC-278","ESC-301","ESC-310","ESC-482","ESC-844","ESC-848","ESC-849"]
decisions: []
compared: null
---

## Ce que c'est

La spec suit le code parce que les agents la tiennent avec lui : chaque agent d'un projet qui a une spec sait où elle est, la lit, et la met à jour dans son ticket quand il change ce que fait le produit. Rien ne la compare plus au code de lui-même : c'est la relecture du ticket, dans « Ce qui change », qui voit si elle a suivi (voir *Ce qui change*).

## Comportement

### La ligne de la spec

- Dès que la spec d'un projet a une page, tout agent qu'Escouade lance sur ce projet, quel que soit son harness et quel que soit l'ancien réglage Docs, reçoit une ligne, une seule fois (ESC-844) : « La spec du produit est dans `.escouade/spec/` : lis la page du sujet, et mets-la à jour si ton ticket change ce que fait le produit. » Elle ne nomme aucun outil et ne demande aucune décision.
- Les fichiers d'une spec importée avant la 2.3 lui sont nommés après, avec leur date d'import : « Ancienne spec, importée dans Escouade : … ; ne la lis pas comme spec, ne la mets pas à jour. » Escouade les lit dans `.escouade/spec/.imports.json`, partagé avec la spec.
- Un agent créé avant ESC-844 garde ses consignes, mais à chaque démarrage l'ancienne phrase (« La spec et les décisions de ce projet sont dans Escouade… ») devient cette ligne, et l'ancienne règle du ticket, qui demandait une décision (`propose_decision`), en sort.

### Les agents des tickets la tiennent

- L'agent lit et écrit les fichiers directement, ou par `get_spec_tree`, `read_spec_page`, `write_spec_page` et `search_spec` (voir *Spécification*). Une page qu'écrit l'agent d'un ticket par `write_spec_page` reçoit la clé du ticket dans ses `tickets`.
- Ses changements sont dans la branche de son ticket et se fusionnent avec son code. Il n'y a plus de branche fixe des docs ni de copie tenue pour le ticket (ESC-848).
- **Aucune décision n'est demandée à un ticket**, ni acceptée ni numérotée à sa validation : le pourquoi d'un changement se lit dans « Ce qui change ».
- Rien ne bloque la validation : c'est à la revue de le voir, dans le diff du ticket.

## Limites

- Rien ne vérifie qu'un agent de ticket a tenu la spec, et plus rien ne la compare au code : une spec qui se périme ne se voit qu'à la relecture d'un ticket qui la touche.
- Les écarts relevés avant la 2.3 (`gaps` d'un en-tête) restent dans les pages tels quels, sans plus être tenus.

## Tests

- `docsfollow_tests.rs` (la ligne, les fichiers importés, quel que soit Docs), `told.rs` (la ligne d'avant qui devient celle-ci).
