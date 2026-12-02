---
number: 400
id: "chat-ch11-deux-listes-par-projet-lire-et"
title: "Chat, CH11 : deux listes par projet, « Lire » et « Publier », vides et invisibles hors liste"
date: "2026-12-02"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-9"
pages: ["plugins/integrations-de-chat"]
tickets: ["ESC-9"]
documents: ["docs/CHAT-INTEGRATIONS.md"]
supersedes: []
superseded_by: null
changes: []
accepted_at: "2026-12-03T00:28:36+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

L'utilisateur veut restreindre les salons à une liste donnée, dans la configuration (docs/CHAT-INTEGRATIONS.md § 4).

## Décision

Proposé, non tranché. A : la connexion (Réglages › Services connectés › Chat) ne permet aucun salon ; chaque projet a deux listes, « Lire » et « Publier », vides par défaut (Réglages › Projets › Chat). Un salon hors des listes est invisible : il répond « salon inconnu », comme un salon qui n'existe pas. Le `.escouade.yml` du dépôt propose (`chat.channels`, `chat.rules`), accordé par l'empreinte de la clé, jamais appliqué seul ; l'équipe et les stratégies restreignent. Aucun outil MCP ne lit ni n'écrit ces listes. Écartée : une liste par connexion, la même pour tous les projets.

## Conséquences

Un dépôt hostile ne fait publier personne ; un agent ne s'élargit jamais ses salons. Environ 3 h d'agent (CHAT-2).
