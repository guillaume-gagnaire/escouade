---
title: "Les docs d'un projet d'équipe"
subject: "serveur-equipe"
sources: ["docs/TEAM-SERVER.md","docs/DOCS-B5.md","src-tauri/src/teamdocs.rs","src-tauri/src/docsmigrate.rs","src/lib/i18n/fr/teamDocs.ts","src/lib/i18n/fr/teamBoard.ts"]
tickets: ["ESC-482","ESC-493","ESC-518","ESC-644","ESC-848","ESC-849"]
decisions: [192,194]
compared: null
---

# Les docs d'un projet d'équipe

Depuis la 2.3 (Docs B5, ESC-848), la spec, les décisions et les documents d'un projet d'équipe ne vont plus sur le serveur d'équipe : ils restent dans le dépôt, avec le code (voir *Docs du projet*). Le seul fichier partagé d'un projet que le serveur porte encore, à côté de son Kanban, est sa **mémoire partagée** (voir *La mémoire d'équipe*).

## Le choix par projet

Réglages › Projets › Git et worktrees › « Mémoire partagée du projet d'équipe », pour un projet d'une équipe : « Sur le serveur d'équipe » (chiffrée sur le serveur, avec une copie sur ce poste pour travailler hors ligne) ou « Dans le dépôt » (`.escouade/memory`, partagée par git). « La spec reste dans .escouade/spec du dépôt. »

- C'est un choix de l'équipe, gardé dans le journal du projet : le même pour tous ses membres. Un collègue sur une Escouade d'avant la 2.3 le lit encore comme la place de toutes les docs.
- Passer sur le serveur copie la mémoire du dépôt sans la retirer du dépôt ; revenir au dépôt l'y écrit, à commiter.
- Un projet privé ne part jamais sur le serveur ; un projet hors équipe garde sa mémoire dans son dépôt.

**Rien ne part sans un geste (TS-7).** « Verser à l'équipe » du Kanban nomme la mémoire (« Mémoire partagée (.escouade/memory) », « Verser aussi la mémoire partagée », cochée), et dit quand elle ne part pas (déjà sur le serveur, gardée dans le dépôt, projet privé) ; sans mémoire : « Aucune mémoire partagée dans le dépôt. La spec reste dans le dépôt, avec le code. »

## Ce qu'il est advenu des docs d'avant

- **Sur ce poste**, au premier démarrage de la 2.3, la copie que le poste avait de la spec, des décisions et des documents de l'équipe est recopiée une fois dans `.escouade/` du dossier du projet, sans commit et sans rien écraser (voir *Docs du projet*, « La migration, une fois »).
- **La copie du poste** (`team-docs/.escouade/` des données d'Escouade) garde ses `spec/`, `decisions/` et `documents/` tels quels ; seule la mémoire y est encore écrite, pour les agents.
- **Le serveur** n'est pas changé : il garde ce que des postes d'avant y ont versé. Une équipe aux versions mélangées : un poste d'avant peut encore y verser la spec ; un poste à jour n'en lit plus et garde la spec dans le dépôt.
- Plus de brouillon de ticket, de numéros de décision tenus par l'équipe, de conflit de page ni de bandeau de l'onglet Docs : tout cela est parti avec la spec du serveur.

## Tests

- `teamdocs_tests.rs`, `docsmigrate_tests.rs` (la copie de l'équipe), `TeamPourModal.test.ts`.
