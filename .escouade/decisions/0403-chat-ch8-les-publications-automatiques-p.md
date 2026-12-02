---
number: 403
id: "chat-ch8-les-publications-automatiques-p"
title: "Chat, CH8 : les publications automatiques par des règles du cœur, et l'agent par son outil"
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
accepted_at: "2026-12-03T00:28:37+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

« PR ouverte » peut venir de l'agent, qui publie de lui-même, ou d'un fait d'Escouade qui publie selon une règle. Les plugins d'événements d'aujourd'hui (Slack 2, Discord 1, les webhooks déclarés des tiers) publient déjà sur des faits (docs/CHAT-INTEGRATIONS.md § 6).

## Décision

Proposé, non tranché. A : les deux. Des règles du cœur, « Quand fait, publier modèle dans salon », sur `pr.opened`, `ticket.column` vers « À tester », `ticket.merged`, `agent.status` « attend », `tests.result` raté et un fait nouveau `pr.checks` (« CI rouge ») ; déterministes, sans tour de modèle, aux mêmes filtres que l'agent, 60 messages par heure et par projet. L'agent publie le reste par `chat_post` ; `chat_list_channels` lui dit ce que les règles annoncent déjà et un même texte dans le même salon dans l'heure est refusé. Les webhooks déclarés et les programmes des tiers restent servis tels quels. Slack 3.0 et Discord 2.0 laissent leurs notifications codées en dur pour deux règles proposées à la mise à jour, acceptées d'un clic. Écartées : l'agent seul (il peut oublier, il coûte un tour), les règles seules (l'agent n'aurait rien à dire de lui-même).

## Conséquences

Pas de double message entre une règle et l'agent, ni entre l'ancien plugin et les règles. Environ 4,5 h d'agent (CHAT-5, CHAT-6).
