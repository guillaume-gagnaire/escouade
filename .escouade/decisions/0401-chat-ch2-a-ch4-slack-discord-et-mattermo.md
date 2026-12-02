---
number: 401
id: "chat-ch2-a-ch4-slack-discord-et-mattermo"
title: "Chat, CH2 à CH4 : Slack, Discord et Mattermost d'abord, une app à soi, les webhooks en salons d'écriture seule"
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

Les fournisseurs n'offrent pas la même chose (docs/CHAT-INTEGRATIONS.md § 3). Slack : depuis le 2025-05-29, une app distribuée hors du Marketplace ne lit qu'un historique par minute, 15 messages ; une app interne garde le palier 3. Discord : lire le contenu demande l'intent privilégié Message Content, libre sous 100 serveurs. Teams : Graph ne laisse une application publier dans un canal que pour la migration ; les connecteurs Office 365 sont retirés depuis mai 2026, remplacés par les webhooks de Workflows. Google Chat : il faut Google Workspace ; lire en tant qu'app demande l'approbation d'un administrateur. Telegram : ni liste ni historique pour un bot. Mattermost : une API simple, souvent auto-hébergée.

## Décision

Proposé, non tranché. CH2 A : Slack, Discord et Mattermost d'abord ; Teams (webhook de Workflows, puis Graph délégué) et Google Chat (webhook, puis l'app) en option ; Telegram sur demande. CH3 A : Slack par une app à soi, créée depuis un manifeste qu'Escouade donne, son jeton de bot `xoxb-` au trousseau. CH4 A : un webhook est un compte à un seul salon, en écriture seule, du même point. Écartées : Slack seul d'abord, tous à la fois ; une app publique d'Escouade (OAuth, Marketplace) ; les webhooks laissés aux seuls plugins d'événements.

## Conséquences

Trois fournisseurs pour environ 9,5 h d'agent (CHAT-7 à CHAT-9) ; Teams et Google Chat, 7 h en option. Chaque espace crée son app Slack ou son bot Discord : un geste de plus pour l'utilisateur, guidé par l'écran de connexion, contre les limites normales de lecture et aucun serveur OAuth à tenir.
