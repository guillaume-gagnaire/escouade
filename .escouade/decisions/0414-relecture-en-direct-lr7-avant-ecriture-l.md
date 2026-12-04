---
number: 414
id: "relecture-en-direct-lr7-avant-ecriture-l"
title: "Relecture en direct, LR7 : avant écriture, la demande d'éditer se relit dans l'éditeur, bloc par bloc"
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
accepted_at: "2026-12-03T21:17:36+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

En mode Demander, l'agent demande l'autorisation d'éditer. Chaque harness répond autrement : Claude Code accepte une entrée modifiée (updatedInput) et un message au refus ; Codex accepte ou décline tout un patch, parfois sur plusieurs fichiers, sans raison ; OpenCode et Copilot CLI acceptent ou refusent avec un message (docs/LIVE-REVIEW.md § 1 et 3.1).

## Décision

Choisi par l'utilisateur le 2026-12-03 (a-76 : la direction A et les recommandations LR1 à LR13, sans changement). La demande s'ouvre dans l'éditeur sur le contenu proposé, en diff ; c'est la même que la carte de la conversation (un seul request, répondu d'un côté ou de l'autre). Chaque bloc peut être écarté. Claude Code reçoit l'édition sans les blocs écartés (updatedInput recalculé pour Write, Edit, MultiEdit) et une note mise en file qui dit lesquels et pourquoi ; Codex reçoit decline et un turn/steer « refais sans ce bloc » ; OpenCode et Copilot CLI un refus avec un message qui dit quoi garder ; Cursor et les harness ACP un refus puis un message à la fin du tour. L'écran dit la vérité de chaque harness (« Accepter 2 blocs » ou « Lui demander de refaire sans ce bloc »). La vue Claude Code (le terminal) n'a pas d'avant écriture dans l'éditeur. Écarté : par fichier seulement.

## Conséquences

Reste à vérifier par un essai réel que Claude Code applique un Edit à l'entrée modifiée, et que Codex refait un patch dans le même tour (docs/LIVE-REVIEW.md § 9).
