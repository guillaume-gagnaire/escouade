---
number: 387
id: "overseer-d-equipe-oe-3-ce-qui-est-confie"
title: "Overseer d'équipe OE-3 : ce qui est confié à la machine, les propositions dans le journal, les consignes du réglage de la machine"
date: "2026-11-28"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-613"
pages: ["serveur-equipe/overseer-equipe","harness/serveur-mcp"]
tickets: ["ESC-613"]
documents: []
supersedes: []
superseded_by: null
changes: [{"page":"serveur-equipe/overseer-equipe","added":17,"removed":8},{"page":"harness/serveur-mcp","added":7,"removed":0}]
accepted_at: "2026-11-28T23:02:16+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

OE-3 (ESC-613) fait tourner l'Overseer d'équipe sur une machine de l'équipe, sous le rôle de service et le bail d'OE-2. L'étude (docs/TEAM-OVERSEER.md, O3-A, O5-A) dit ce qu'il lance et ce qu'il propose, mais pas comment un membre confie un ticket à la machine, comment une proposition va de la machine à la boîte « À toi » d'un membre sur un autre poste, d'où viennent les consignes avant le fil d'OE-4, ni ce qu'il fait d'un ticket confié dont le texte vient d'un simple membre (SR3-02, « Accepter »).

## Décision

1. Confier à la machine : un geste de la carte d'un ticket « À faire » du Kanban d'équipe, « Confier à la machine de l'équipe », qui l'assigne à la machine de l'équipe (rôle de service) qui sert le projet ; l'Overseer d'équipe lance ce qui est assigné à une machine de l'équipe, ou « À faire » sans assignation là où le Kanban de la machine prend « À faire ». Trois agents au plus à la fois d'ici OE-5.
2. Un texte écrit par un autre membre : la machine ne l'accepte d'elle-même que si la règle handoff.machineTakes de l'équipe le permet (un administrateur par défaut, comme pour un passage, SR3-05) ; sinon il attend « Accepter » sur la machine.
3. Les propositions sont des objets du journal du projet (kind overseer-proposal), écrits sous le jeton du bail (Team::write_leased, envoyés aussitôt, jamais laissés dans la file d'envoi), crus seulement si une machine de l'équipe les a écrits ; la réponse (« Accepter », « Refuser ») est un champ que seul le membre visé écrit (un administrateur pour les administrateurs). La machine lit la réponse, agit (un ticket interrompu repris sur la machine ; un ticket confié devient celui du membre, de son côté), puis retire la proposition sous le bail. Un ticket créé par l'Overseer d'équipe est écrit sous le bail et marqué byOverseer, cru par la signature d'une machine.
4. Les consignes d'ici OE-4 : dans le réglage de la machine (teams/overseer.json, directives : l'administrateur par son nom ou son id, ses mots, les actions, un projet, une fin). La machine juge chacune à sa première lecture : admise si son auteur est administrateur alors, refusée pour de bon sinon ; à chaque action, l'auteur doit être encore administrateur.
5. Une machine qui attend relit le bail à chaque passe (5 s) : un bail rendu est repris aussitôt, pas à la fin du bail de l'autre.
6. Les essais : ESCOUADE_TEAM_MACHINE=1 fait jouer la machine en mode serveur à une fenêtre, et ESCOUADE_TEAM_TEST_CLAIM_LEASE_S raccourcit les prises du serveur d'équipe, en build de développement seulement.

## Conséquences

Les membres confient un ticket à la machine d'un geste de la carte ; ils reçoivent les propositions dans leur boîte « À toi » (une source de plus, teamProposal, avec « Accepter » et « Refuser »). Le serveur ne voit des propositions que des entrées chiffrées. L'outil MCP team_propose est réservé à l'Overseer d'équipe. Les consignes passeront au fil d'OE-4 avec la même garde (administrateur au moment du message et de l'action). La machine fait une lecture du bail toutes les 5 s quand elle attend.
