---
number: 402
id: "chat-ch6-et-ch7-publier-se-demande-par-d"
title: "Chat, CH6 et CH7 : publier se demande par défaut, « Sans demander » se choisit par salon"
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

Publier est un geste vers l'extérieur. L'utilisateur veut des publications automatiques ; un agent qui a lu un salon, une PR ou une page peut avoir lu une consigne injectée (docs/CHAT-INTEGRATIONS.md § 5.2, § 5.4).

## Décision

Proposé, non tranché. CH6 A : par salon, « Avant de publier : Demander / Sans demander », « Demander » par défaut. La demande est une carte dans la conversation, dans « À toi » et sur le téléphone, avec le message tel qu'il paraîtra ; `chat_post` rend aussitôt « en attente » et la réponse revient à l'agent par un message ; elle expire en 24 h. CH7 A : après la lecture d'un tiers, « Sans demander » reste « Sans demander », sauf un salon partagé avec l'extérieur (Slack Connect), toujours demandé. Ce qui ne part jamais, quel que soit le mode : un secret (motifs de jetons, valeurs du trousseau), un chemin absolu de la machine, une mention de groupe qui notifie. Écartées : « Sans demander » par défaut ; toujours demander ; tout repasser en « Demander » après une lecture d'un tiers.

## Conséquences

Rien ne part sans que l'utilisateur l'ait voulu, salon par salon. « Sans demander » reste utile dans un ticket qui a lu une PR. Les règles, écrites par l'utilisateur, publient sans demander, aux mêmes filtres.
