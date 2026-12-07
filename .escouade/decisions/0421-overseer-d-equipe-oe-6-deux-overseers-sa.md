---
number: 421
id: "overseer-d-equipe-oe-6-deux-overseers-sa"
title: "Overseer d'équipe (OE-6) : l'Overseer d'un membre borné à ses tickets, la marque du dernier message traité dans le fil, une reprise qui ne relance ni ne repropose rien"
date: "2026-12-04"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-618"
pages: ["serveur-equipe/overseer-equipe","overseer/overseer"]
tickets: ["ESC-618"]
documents: []
supersedes: []
superseded_by: null
changes: [{"page":"serveur-equipe/overseer-equipe","added":30,"removed":4},{"page":"overseer/overseer","added":12,"removed":0}]
accepted_at: "2026-12-07T08:29:28+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

`docs/TEAM-OVERSEER.md` §7.3 veut que l'Overseer personnel d'un membre et l'Overseer d'équipe cohabitent sans se donner d'ordre, et que la machine qui prend le bail d'une autre reprenne sans doublon. Restaient à fixer : d'où l'Overseer d'un membre sait qu'un ticket est à la machine, où il s'arrête, où la machine qui reprend lit « le dernier message traité » (l'état de la machine d'avant est sur son disque), et comment elle évite de relancer ou de reproposer ce que l'autre a déjà fait.

## Décision

- Le preneur d'un ticket de l'équipe dit s'il est une machine (`machine`, lu du rôle de son membre). Le Kanban, `get_ticket` et `list_tickets` disent alors « Pris par l'Overseer d'équipe (machine build-1) ».
- L'Overseer personnel d'un membre n'agit sur un ticket de l'équipe que s'il est à son membre : tenu ici, assigné à lui, ou sans preneur ni assigné. Un ticket tenu par la machine ou par un autre membre, confié à la machine, assigné à un autre ou interrompu chez un autre lui est refusé, avec le nom de qui le tient. Il n'a aucun outil du fil (`team_propose` reste à l'Overseer d'équipe). Les agents ordinaires du membre ne sont pas concernés : la prise et les gardes de l'équipe les tiennent.
- Le texte écrit sur une autre machine, par l'Overseer d'équipe ou celui d'un membre, est marqué comme donnée : aucun Overseer n'obéit à un autre. Les deux instructions le disent.
- L'état que la machine écrit au fil porte la marque du dernier message qu'elle a traité (`seen`). Le fil en tient le plus haut, cru d'une machine seule et jamais au-delà de sa propre place. La machine qui prend le bail relit le fil à partir du plus haut entre cette marque et la sienne, et dit dans le fil qu'elle reprend après qui.
- Elle ne relance aucun ticket tenu par une autre machine et ne le propose à personne : l'agent d'avant ne vient que par un passage (TS-17). Un ticket interrompu chez un membre lui est proposé une seule fois : une proposition « Reprendre » déjà au journal depuis la prise n'est pas refaite.

## Conséquences

Un champ de plus au preneur et à l'état du fil, ignoré par un poste plus ancien. Un Overseer de membre qui voulait aider sur le ticket d'un autre passe par le fil, en son nom à lui. Un bail court (variable de test `ESCOUADE_TEAM_TEST_TEAM_LEASE_S`, en build de debug seulement) permet l'e2e de la reprise.
