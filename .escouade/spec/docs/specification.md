---
title: "Spécification"
subject: "Docs"
sources: ["design/docs-etude-2-3/PROPOSITIONS.md","docs/DOCS-B5.md","src-tauri/src/docs.rs","src-tauri/src/specsearch.rs","src-tauri/src/mcp/docs.rs","src/components/ConvSearch.svelte","website/content/docs/fr/docs-space.md"]
tickets: ["ESC-256","ESC-258","ESC-263","ESC-844","ESC-845","ESC-847","ESC-848","ESC-849"]
decisions: [308]
compared: null
---

## Ce que c'est

La spécification d'un projet : des pages Markdown rangées par sujet sous `.escouade/spec/` de son dépôt, que les agents lisent et tiennent à jour avec le code (voir *Spec tenue à jour*). Elle n'a pas d'écran à elle : elle se cherche par Ctrl+K, se lit dans l'éditeur, et se relit dans le diff du ticket qui la change (voir *Ce qui change*). C'est la direction B de l'étude Docs (« Fondu dans le travail », ESC-839), choisie le 2026-12-09.

## Comportement

### Les pages

- Une page est un fichier `.escouade/spec/<sujet>/<page>.md` : un en-tête, puis le texte en Markdown. Les pages sont rangées en dossiers par sujet, sur 4 niveaux au plus. Un chemin est un *slug* par segment (accents ôtés, minuscules, tirets).
- L'en-tête a une ligne `clé: valeur` par clé, la valeur en JSON : `title` ; `subject`, le nom affiché de son sujet ; `sources`, d'où elle vient (documents, fichiers, liens) ; `tickets` ; `decisions`, les décisions qu'elle suit ; `compared` (`null` si jamais). Trois champs ne sont écrits que quand ils servent : `gaps`, des écarts avec le code relevés avant la 2.3 ; `draft`, un brouillon ; `order`, sa place dans son sujet.
- Un fichier écrit à la main, sans en-tête, est une page quand même. Les fichiers sont lus et réécrits à l'octet près.
- La spec part avec le code, dans le commit du ticket qui la change. Il n'y a ni branche à part, ni partage par un bouton (voir *Docs du projet*).

### Les outils des agents

- `get_spec_tree`, `read_spec_page`, `write_spec_page` et `search_spec` du serveur MCP lisent et écrivent `.escouade/spec/` du dossier où travaille l'appelant (le worktree de son ticket). Ils sont servis quel que soit l'ancien réglage Docs, de l'app ou du projet.
- Un projet privé ne dit rien de sa spec aux agents des autres projets.
- Un agent peut aussi lire et écrire les fichiers directement.

### Chercher : Ctrl+K

- « Rechercher dans les conversations, la spec et les décisions » (Ctrl+K) cherche, en plus des conversations, les pages de `.escouade/spec/` par leur titre et leur texte, et les décisions de `.escouade/decisions/` par leur numéro (« 5 », « #5 »), leur titre et leur texte (ESC-845).
- C'est la spec du projet affiché, quelle que soit la portée « Ce projet » ou « Tous les projets », qui ne règle que les conversations. Ses résultats viennent en tête, groupés « Spec » et « Décisions », au plus 30 de chaque sorte. Un numéro seul suffit, dès un chiffre ; sinon deux caractères.
- Un résultat s'ouvre dans l'éditeur, à la phrase trouvée. Éditeur coupé : « Pour lire la spec et les décisions, active l'éditeur dans Réglages › Fonctionnalités. »
- La recherche lit les fichiers du dossier du projet, sans agent ni réseau. Les fichiers sont gardés en mémoire, pliés, et relus seulement quand leur taille ou leur date change : quelques millisecondes sur 138 pages et 474 décisions.

### Ce qui n'existe plus (2.3)

L'onglet Docs et ses trois espaces (Spécification, Décisions, Documents), la carte des sujets, l'arbre des pages, « Nouvelle page », l'import d'une spec existante, la comparaison au code, les discussions, Planifier et la branche des docs sont retirés de la fenêtre (B1, ESC-847) et du cœur (B5, ESC-848). Les fichiers restent : rien n'est effacé.

## Tests

- `specsearch_tests.rs` (la recherche de Ctrl+K), `mcp/docs_tests.rs` (les quatre outils), `ConvSearch.test.ts`.
