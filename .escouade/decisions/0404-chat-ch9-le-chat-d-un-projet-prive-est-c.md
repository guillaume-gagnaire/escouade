---
number: 404
id: "chat-ch9-le-chat-d-un-projet-prive-est-c"
title: "Chat, CH9 : le chat d'un projet privé est coupé, chaque message demandé s'il est allumé"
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

Un projet privé n'est connu que de ses agents, et ses faits ne vont qu'aux plugins activés un par un (docs/PLUGINS.md § 7). Ce que ses agents publient sort de la machine.

## Décision

Proposé, non tranché. A : le chat d'un projet privé est coupé. L'allumer est un geste sur sa page (« Ce projet est privé : ce que ses agents publient sort de cette machine. »), le plugin activé pour ce projet ; alors chaque message est demandé, sans « Sans demander » ni règle automatique. Ses faits ne déclenchent aucune règle d'un autre projet ; un agent d'un autre projet ne voit pas ses salons. Écartées : interdit (un projet privé ne pourrait jamais annoncer sa PR) ; comme les autres projets.

## Conséquences

Le contenu d'un projet privé ne part que message par message, vu par l'utilisateur.
