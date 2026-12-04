---
number: 413
id: "relecture-en-direct-lr2-a-lr4-le-diff-du"
title: "Relecture en direct, LR2 à LR4 : le diff du tour, un onglet par fichier, la pause quand tu prends la main"
date: "2026-12-03"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-14"
pages: ["editeur/relecture-en-direct"]
tickets: ["ESC-14","ESC-53","ESC-54","ESC-55","ESC-56","ESC-57","ESC-58","ESC-59"]
documents: ["docs/LIVE-REVIEW.md"]
supersedes: []
superseded_by: null
changes: []
accepted_at: "2026-12-03T21:17:35+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

Ce que l'éditeur montre quand il suit : quel diff, combien d'onglets, et comment il s'arrête quand l'utilisateur lit (docs/LIVE-REVIEW.md § 2.2 à 2.4).

## Décision

Choisi par l'utilisateur le 2026-12-03 (a-76 : la direction A et les recommandations LR1 à LR13, sans changement). Le diff est celui du tour : le fichier au début du tour de l'agent (gardé par le cœur au premier écrit, sinon reconstitué en défaisant le patch de l'outil) contre le fichier maintenant, en ligne par défaut, côte à côte au choix ; « Comparer à main » reste. Un onglet par fichier du tour, un nouveau fichier dans un nouvel onglet marqué « A » ; huit onglets ouverts par le suivi au plus, le plus ancien relu fermé d'abord, jamais un onglet ouvert par l'utilisateur. Défiler, cliquer ou taper dans le texte, changer d'onglet, ouvrir un fichier ou la recherche met le suivi en pause ; il reprend d'un geste (« Reprendre », Ctrl+Alt+R) au dernier changement, jamais seul. Écartés : la base de la branche, le dernier appel seul, un onglet d'aperçu remplacé, une reprise après 10 s sans geste.

## Conséquences

Le cœur garde le contenu du début du tour des fichiers touchés, dans ~/.escouade/, jusqu'à la fin de la relecture du tour.
