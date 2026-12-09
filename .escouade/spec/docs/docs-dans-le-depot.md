---
title: "Docs du projet"
subject: "Docs"
sources: ["docs/DOCS-B5.md","design/docs-etude-2-3/PROPOSITIONS.md","src-tauri/src/docs.rs","src-tauri/src/docsmigrate.rs","src-tauri/src/mcp/retired.rs"]
tickets: ["ESC-256","ESC-257","ESC-258","ESC-482","ESC-534","ESC-563","ESC-643","ESC-848","ESC-849"]
decisions: [245]
compared: null
---

## Ce que c'est

Les docs d'un projet sont sa spécification et ses décisions : des fichiers sous `.escouade/` de son dépôt, avec le code. Escouade ne les commite ni ne les pousse jamais : ils partent dans le commit du ticket qui les change, comme le code, et l'équipe les partage par git. Il n'y a plus de branche des docs ni de « Synchroniser » (2.3, ESC-848).

## Comportement

### Les fichiers

- `.escouade/spec/<sujet>/<page>.md` : les pages de la spec (voir *Spécification*).
- `.escouade/decisions/<NNNN>-<titre>.md` : le registre des décisions, en archive (voir *Décisions*).
- `.escouade/documents/` : les fichiers déposés avant la 2.3, laissés tels quels. Escouade ne les lit, ne les cherche ni n'en ajoute plus.

Ce qu'Escouade tire de ces fichiers (l'index de la recherche) vit dans sa mémoire ou son dossier de données, jamais dans le dépôt.

### La migration, une fois (2.3)

Au démarrage du cœur, chaque projet qui n'a pas encore de journal (`docs-migration.json`, dans le dossier du projet des données d'Escouade) est migré :

1. **La source** : la copie du serveur d'équipe, quand l'équipe gardait ses docs sur le serveur ; sinon la branche fixe des docs : le dossier où git l'a extraite, sinon son dernier commit, local ou de suivi distant, lu par git sans `fetch`. Sinon rien.
2. **La cible** : `.escouade/spec/`, `decisions/` et `documents/` du dossier du projet, sur la branche extraite, sans commit : git les montre, l'utilisateur commite.
3. **Rien n'est effacé ni écrasé** : un fichier n'est écrit que si le projet n'en a pas. Un autre fichier au même chemin, un lien, un chemin qui sortirait de `.escouade/` ou qu'un système refuse, un fichier illisible reste où il était, nommé dans le journal avec sa raison. La source n'est jamais touchée.
4. **Une fois** : le journal est la marque ; un projet sans rien à migrer en reçoit un aussi.
5. **Sans réseau** : seul git local est lu.

### Les outils retirés

`list_decisions`, `read_decision`, `propose_decision`, `replace_decision`, `list_documents`, `read_document`, `search_documents`, `add_document`, `get_docs_to_share` et `share_docs` ne sont plus dans la liste du serveur MCP. Un client qui en appelle un quand même reçoit un résultat d'erreur de l'outil qui le nomme, dit pourquoi et quoi faire à la place (`.escouade/spec/`, `search_spec`, « À toi »), en français ou en anglais. L'appel est noté refusé dans l'activité.

### Rétrocompatibilité

- `parts.docs` du `.escouade.yml`, `features.docs`, `parts.docs` d'un projet et `docsBranch` des réglages se lisent sans erreur et ne font plus rien. La politique d'entreprise garde la clé `features.docs`, « retirée ».
- Une Escouade d'avant la 2.3 affiche encore Docs sur le même dépôt : les fichiers n'ont pas changé.
- Le serveur d'équipe garde les docs que des postes d'avant y ont versées ; un poste à jour n'en lit plus (voir *Les docs d'un projet d'équipe*).

### Sécurité

- Aucun chemin de la spec ne sort du projet : ni `.escouade` ni son dossier ne peuvent être des liens, aucun lien symbolique sur le chemin d'une page, ni `..`, ni lettre de lecteur, ni chemin absolu.
- Cette garde tient seule, quel que soit l'appelant, au plus près de l'accès aux fichiers. Avant de toucher au disque, elle refuse tout segment vide, `.` ou `..`, absolu, avec un lecteur (`C:`), un préfixe UNC ou de périphérique, un `\`, un `:` (lecteur ou flux NTFS), un caractère de contrôle, une fin en point ou en espace (que Windows retire), ou un nom réservé de Windows (`CON`, `NUL`, `COM1`…, quelle que soit l'extension). Le refus dit « chemin hors du dossier » et sa raison.
- Le chemin est ensuite vérifié sous le dossier, lexicalement en entier, et sur le disque pour la partie qui existe déjà. Après la création des dossiers, l'écriture vérifie de nouveau qu'aucun n'est un lien et que le fichier reste sous `.escouade`.
- Un projet privé ne dit rien de sa spec aux agents des autres projets (voir *Serveur MCP*).
- Le texte d'une page n'entre jamais dans le journal d'activité.

## Tests

- `docsmigrate_tests.rs` (une branche des docs extraite, une branche qui n'est qu'un commit, la copie de l'équipe, rien à migrer, un chemin refusé), `mcp/retired_tests.rs`, `docs_tests.rs`.
