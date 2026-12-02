---
title: "Les intégrations de chat"
subject: "plugins"
sources: ["docs/CHAT-INTEGRATIONS.md (ESC-9, l'étude CHAT-0 : § 2 l'architecture, § 3 les fournisseurs, § 4 la configuration, § 5 la sécurité, § 6 les publications automatiques, § 7 les outils MCP, § 8 l'interface, § 10 les tickets CHAT-1 à CHAT-11, § 11 les choix CH1 à CH12)","Demande de l'utilisateur du 2026-12-01 : « des vraies intégrations de chat : slack / discord / etc ... publier automatiquement sur un Channel un message (ex message de PR ouverte, etc). Accessibles via le MCP, pour permettre à l'agent de lister les channels (dans la configuration on pourra restreindre à une liste donnée), lire dedans et publier dedans »","docs/PLUGINS.md (§ 1.4 les points d'extension, § 2 le contrat, § 7 les projets privés et les secrets, § 8 ce qui reste au cœur)","docs/TEAM-SERVER.md (§ 2.2, § 6.4, § 6.5)","docs/PRIVATE-NETWORK.md (la liste proposée par le dépôt, accordée par empreinte)","plugins/slack, plugins/discord","src-tauri/src/mcp/prs.rs, browsers.rs, tools.rs (le texte d'un tiers marqué, la session qui l'a lu)","src-tauri/src/memory.rs (secret_in), src-tauri/src/browserdrive.rs (holds_secret)"]
tickets: ["ESC-9","ESC-15","ESC-16","ESC-18","ESC-19","ESC-21","ESC-23","ESC-28","ESC-29","ESC-30","ESC-32","ESC-33"]
decisions: [398,401,402,403,404,399,400]
compared: null
draft: true
---

> **À trancher, pas construit.** Étude CHAT-0 d'ESC-9 (`docs/CHAT-INTEGRATIONS.md`) ; les choix CH1 à CH12 attendent l'utilisateur dans « À toi ». Cette page dit ce que l'étude recommande ; les tickets CHAT-1 à CHAT-11 (ESC-15 à ESC-33, sans les tickets de Grok Build) le construiront, et la mettront à jour. Rien de ce qui suit n'est encore dans le produit.

## Ce que c'est

Les agents d'Escouade **listent, lisent et publient** dans des salons de Slack, Discord, Mattermost (puis Teams et Google Chat), par trois outils MCP. Escouade publie aussi d'elle-même sur ses faits (« PR ouverte », « À tester », « CI rouge ») selon des règles. L'utilisateur choisit, projet par projet, les salons qu'un agent peut lire et ceux où il peut publier ; les autres sont invisibles.

## L'architecture (CH1)

- **Un point d'extension « chat » des plugins** : un fournisseur de salons, sur un compte de plugin (`contributes.chats`), qui sert `chat/check`, `chat/channels`, `chat/read`, `chat/post` et `chat/delete`.
- **Trois outils MCP servis par le cœur**, routés vers le plugin du compte : `chat_list_channels`, `chat_read`, `chat_post`. Le cœur tient les listes, le marquage, les filtres, la demande, les bornes et le journal ; le plugin ne fait que parler au fournisseur. Un plugin n'ajoute toujours pas d'outil MCP.
- **Le protocole n'est pas publié en 2.3** : les plugins de chat sont en TypeScript, leur bundle empaquette le SDK du dépôt ; le type Rust reste dans la crate de chemin, publiée à la sortie avec l'accord de l'utilisateur.

## Les fournisseurs (CH2 à CH4)

- **D'abord** : **Slack** (une app à soi, créée depuis un manifeste donné par Escouade ; jeton de bot `xoxb-` ; portées `channels:read`, `channels:history`, `chat:write`, et `groups:*` pour les salons privés où le bot est invité), **Discord** (un bot à soi, l'intent Message Content pour lire, `allowed_mentions` vide), **Mattermost** (compte de bot de l'instance).
- **En option** : **Teams** (le webhook de Workflows en écriture seule, puis Graph au nom de l'utilisateur : Graph ne laisse pas une application publier dans un canal hors migration), **Google Chat** (webhook, puis l'app ; lire demande l'approbation d'un administrateur Workspace).
- **Sur demande** : Telegram (ni liste ni historique pour un bot).
- **Un webhook est un salon en écriture seule** du même point : ni liste, ni lecture.
- Pourquoi une app Slack à soi : depuis le 2025-05-29, une app distribuée hors du Marketplace de Slack ne lit qu'un historique par minute, 15 messages ; une app interne garde les limites normales.

## La configuration

- **La connexion** (Réglages › Services connectés › Chat) : un espace, un serveur ou une instance, son jeton au trousseau. Elle ne permet aucun salon à elle seule.
- **Le projet** (Réglages › Projets › Chat) : pour chaque salon, **« Lire »** et **« Publier »**, séparés, et **« Avant de publier : Demander / Sans demander »**. Vides par défaut.
- **Hors liste, invisible** : un salon qui n'est pas dans les listes du projet répond « salon inconnu », comme un salon qui n'existe pas.
- **Le `.escouade.yml` du dépôt propose** (`chat.channels`, `chat.rules`) ; l'utilisateur accepte, accordé par l'empreinte de la clé ; rien ne s'applique seul. Aucun outil MCP ne lit ni n'écrit ces listes.
- **L'équipe et les stratégies restreignent** : `chat.enabled`, `chat.providers.allowed`, `chat.workspaces.allowed`, `chat.channels.allowed` (le plafond), `chat.post.ask: always`, `chat.shared.allowed`.

## La sécurité

- **Ce qu'un agent lit est la donnée d'un tiers** : entre `<third_party_data>` et `</third_party_data>`, avec l'avertissement ; sa session retient qu'elle a lu un tiers.
- **Publier se demande par défaut** (CH6) : une carte dans la conversation, dans « À toi » et sur le téléphone, avec le message tel qu'il paraîtra, « Publier » ou « Ne pas publier » ; la réponse revient à l'agent par un message. « Sans demander » se choisit par salon. Un salon partagé avec l'extérieur (Slack Connect) est toujours demandé (CH7).
- **Ce qui ne part jamais** : un secret (motifs de jetons connus, valeurs du trousseau), un chemin absolu de la machine, une mention de groupe qui notifie, le contenu d'un projet privé ; aucune pièce jointe dans la première version (CH5).
- **Le journal** : chaque message publié (l'origine, l'agent, son ticket, le projet, la connexion, le salon, le texte, le mode, l'issue) et chaque lecture (sans le contenu), 90 jours ; « Retirer » efface un message chez le fournisseur, geste de l'utilisateur seul ; le fait `chat.posted` va au bus et à l'audit d'équipe, sans le texte.
- **Les projets privés** (CH9) : chat coupé ; allumé projet par projet, chaque message demandé, sans règle automatique.
- **Le serveur d'équipe** (CH10) : il ne garde aucun jeton ; chaque membre connecte son bot, l'équipe borne et propose ; l'intégration de l'équipe, scellée par la clé d'équipe sous le quorum, viendra sur un « oui ».

## Les publications automatiques (CH8)

- **Des règles du cœur** : « Quand *fait*, publier *modèle* dans *salon* », sur `pr.opened`, `ticket.column` vers « À tester », `ticket.merged`, `agent.status` « attend », `tests.result` raté et un fait nouveau `pr.checks` (« CI rouge ») ; sans tour de modèle ; aux mêmes filtres ; 60 messages par heure et par projet.
- **L'agent** publie de lui-même le reste par `chat_post`. `chat_list_channels` lui dit ce que les règles annoncent déjà ; un même texte dans le même salon dans l'heure est refusé.
- **Avec les plugins d'événements** : les webhooks déclarés et les programmes des tiers restent servis tels quels ; Slack 3.0 et Discord 2.0 laissent leurs notifications codées en dur pour des règles proposées à la mise à jour.

## Les outils MCP

- `chat_list_channels` : les salons des listes du projet, avec `read`, `post`, `ask`, `shared`, `announces` ; ni sujet ni description.
- `chat_read` : 1 à 50 messages (un fil : 100), du plus ancien au plus récent, 2 000 caractères par message, 48 Kio par réponse, 30 lectures par heure et par agent.
- `chat_post` : 4 000 caractères, ou la limite du fournisseur (2 000 sous Discord), refusé au-delà, jamais coupé ; 6 messages par heure et par salon, 20 par heure par agent, un toutes les 10 s ; 3 demandes en attente par agent.
- Les erreurs disent quoi faire : salon inconnu, trop long, refusé (secret, chemin), doublon, débit, en attente, refusé par l'utilisateur, bot absent du salon, connexion perdue, non servi.

## Les tests

Un faux fournisseur dans le cœur (`fake-chat`, un plugin de test), le scénario « Salons » du banc, un faux serveur de chaque fournisseur pour son plugin ; jamais un vrai compte. Les essais réels sont des gestes de l'utilisateur.
