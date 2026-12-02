---
number: 398
id: "chat-ch1-un-point-d-extension-chat-des-p"
title: "Chat, CH1 : un point d'extension « chat » des plugins et trois outils MCP servis par le cœur"
date: "2026-12-02"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-9"
pages: ["plugins/integrations-de-chat"]
tickets: ["ESC-9"]
documents: ["docs/CHAT-INTEGRATIONS.md"]
supersedes: []
superseded_by: null
changes: [{"page":"plugins/integrations-de-chat","added":37,"removed":0}]
accepted_at: "2026-12-03T00:28:34+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

L'utilisateur veut, le 2026-12-01, que les agents listent, lisent et publient dans les salons de Slack, Discord et d'autres, par le MCP, les salons restreints par la configuration. Aujourd'hui un plugin n'offre aucun outil MCP (docs/PLUGINS.md § 1.4 et § 8) et les plugins Slack et Discord ne font que publier sur des faits. La direction depuis la 2.2 est « tout en plugins WASM ». Quatre voies (docs/CHAT-INTEGRATIONS.md § 2.1) : A un point d'extension « chat » et des outils du cœur, B un intégré au cœur, C le plugin sert ses outils MCP, D les serveurs MCP des fournisseurs, hors d'Escouade.

## Décision

Proposé, non tranché. A : un point d'extension « chat » des plugins (`contributes.chats` sur un compte ; `chat/check`, `chat/channels`, `chat/read`, `chat/post`, `chat/delete`) et trois outils MCP génériques servis par le cœur, `chat_list_channels`, `chat_read`, `chat_post`, routés vers le plugin du compte (`ProcessChat`, trait `ChatProvider`). Le cœur tient les listes, le marquage, les filtres, la demande, les bornes et le journal. Un plugin n'ajoute toujours pas d'outil MCP. Le protocole n'est pas publié en 2.3 : les plugins de chat sont en TypeScript, leur bundle empaquette le SDK du dépôt ; le type Rust reste dans la crate de chemin, publiée à la sortie avec l'accord de l'utilisateur. Écartées : B (contraire à la direction de la 2.2, chaque API dans les versions d'Escouade), C (les bornes dans chaque plugin, un tiers qui ne marquerait pas ce qu'il lit), D (aucune de nos bornes).

## Conséquences

Les bornes s'écrivent une fois pour tous les fournisseurs, tiers compris. Coût : le point et les trois outils, environ 8 h d'agent (CHAT-1, CHAT-3), puis 2,5 à 4 h par fournisseur. Les auteurs tiers en Rust attendent la publication de la crate.
