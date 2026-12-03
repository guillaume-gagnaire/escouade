---
number: null
id: "equipe-le-bouton-partager-dans-la-barre"
title: "Équipe : « Partager » est un bouton de la barre de titre, pour le projet ouvert ; l'équipe s'ouvre dans sa fenêtre à onglets, aussi par une tuile du rail"
date: "2026-12-03"
state: "proposed"
origin: "ticket"
origin_ref: "ESC-2"
pages: []
tickets: ["ESC-2"]
documents: ["docs/TEAM-UX.md", "design/team-2-3/README.md"]
supersedes: []
superseded_by: null
changes: []
accepted_at: ""
accepted_by: ""
---

## Contexte

Le 2026-11-29, l'utilisateur a trouvé les réglages de l'équipe « moches et trop cachés ». Il voulait partager un projet existant avec une équipe simplement, « que ça soit assez transparent ». Aujourd'hui, l'équipe s'ouvre par Réglages › Avancé, et partager demande quatre gestes à quatre endroits.

L'étude ESC-2 (docs/TEAM-UX.md, 104 captures dans design/team-2-3/) a proposé trois places pour le geste et pour la page Équipe :
- A, une tuile du rail et une vue pleine fenêtre, le partage dans le menu du projet ;
- B, un groupe en tête des réglages ;
- C, un bouton « Partager » dans la barre de titre.

Le 2026-12-03, l'utilisateur a choisi C (demande a-77).

## Décision

1. **« Partager » est un bouton de la barre de titre**, pour le projet ouvert. Sa bulle sert à partager, à voir qui a accès et à inviter :
   - avant le partage : « Partager avec <équipe> » et la ligne de ce qui part ;
   - « Voir le détail » montre les quatre étapes (ajouter à la liste, rattacher, inscrire le Kanban, verser) ;
   - une fois le projet partagé, le bouton montre le nom de l'équipe et les visages des membres. L'état du projet, personnel ou partagé, se lit donc en permanence.
2. **Un membre** voit « Proposer à <équipe> » au même endroit. Rien ne part avant qu'un administrateur accepte dans « À toi ».
3. **L'équipe s'ouvre dans sa fenêtre, à onglets** : Membres, Projets, Réglages lisibles, Administration. Une tuile du rail l'ouvre aussi sans projet en main, avec en pastille ce qui y attend. Cette tuile est empruntée à A, comme le recommandait l'étude.
4. **« Avancé » ne parle plus de l'équipe.**
5. **Le cœur** sert le même socle quelle que soit la place : `team_share_preview` et `team_share`, la proposition d'un projet entier par un membre, la liste des membres et `team_set_role`.

## Pourquoi

- Seul C rend « Partager » visible sans le chercher. C'est le « transparent » demandé.
- On invite là où l'on partage, souvent juste après.
- B coûtait moins, mais il gardait l'équipe dans les réglages, ce que l'utilisateur trouvait caché.
- A cachait le geste dans un menu.

## Conséquences

Les tickets TU-1 à TU-8 (docs/TEAM-UX.md § 6) s'écrivent pour C. TU-4 fait le bouton et sa bulle, TU-5 la fenêtre de l'équipe à onglets et la tuile du rail.

À 1024 px, l'éditeur perd son libellé dans la barre de titre pour faire place au bouton.

Le rôle Lecteur (TEAM-SERVER § 2.6), montré par les maquettes, n'est pas tranché ici. Sans réponse de l'utilisateur, il reste hors de ce lot.
