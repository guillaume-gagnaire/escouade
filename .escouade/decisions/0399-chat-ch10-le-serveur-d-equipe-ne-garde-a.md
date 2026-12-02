---
number: 399
id: "chat-ch10-le-serveur-d-equipe-ne-garde-a"
title: "Chat, CH10 : le serveur d'équipe ne garde aucun jeton, chaque membre connecte son bot"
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

Le serveur d'équipe ne garde aujourd'hui aucun jeton (docs/TEAM-SERVER.md § 2.2). Une équipe voudrait une seule intégration. Trois voies (docs/CHAT-INTEGRATIONS.md § 5.7) : A chaque membre son bot, l'équipe borne ; B un jeton de l'équipe scellé par la clé d'équipe ; C le serveur d'Escouade de l'équipe publie pour tous.

## Décision

Proposé, non tranché. A d'abord : chaque membre connecte son bot, son jeton dans son trousseau ; le `.escouade.yml` d'équipe et les stratégies restreignent (`chat.enabled`, `chat.providers.allowed`, `chat.workspaces.allowed`, `chat.channels.allowed`, `chat.post.ask`, `chat.shared.allowed`) et proposent les salons et les règles. B sur un « oui » de l'utilisateur (CHAT-12, environ 4 h) : un jeton scellé par la clé d'équipe, clé sensible sous le quorum, lu par les postes qui l'acceptent, et le rappel de le renouveler au départ d'un membre. C écartée pour l'instant (il faudrait publier par un autre cœur).

## Conséquences

Rien de secret ne quitte un poste en A. Le coût est un bot par membre qui publie ; un seul membre, ou le serveur d'Escouade de l'équipe, peut porter les règles.
