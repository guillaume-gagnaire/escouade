---
number: 383
id: "audit-d-equipe-au-4-les-faits-des-postes"
title: "Audit d'équipe AU-4 : les faits des postes, l'audit allumé par un émetteur, et à qui va un fait du poste"
date: "2026-11-28"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-612"
pages: ["serveur-equipe/audit-siem"]
tickets: ["ESC-612"]
documents: ["docs/TEAM-AUDIT.md"]
supersedes: []
superseded_by: null
changes: [{"page":"serveur-equipe/audit-siem","added":23,"removed":5}]
accepted_at: "2026-11-28T20:06:04+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

AU-3 (ESC-610) a fait la clé d'audit des postes et le flux où ils déposent leurs faits scellés, sans que rien n'y dépose. AU-4 branche les faits du poste (§3.3 de docs/TEAM-AUDIT.md) : refus du cœur, autorisations, commandes, plugins, clés sensibles, validations, consignes, coupe-circuit. Il fallait dire où vit « l'audit est allumé » (AU-5 en fera l'écran), à quelle équipe va un fait qui n'est pas d'un projet (un plugin, un réglage du poste, une consigne pour tous les projets), et comment un id local sort sans rien dire de son contenu.

## Décision

1. « L'audit est allumé » est une entrée du flux de la clé d'audit (`escouade/audit/k`), écrite par un émetteur (la machine d'audit, ou l'administrateur qui tient l'audit sans machine) ; chaque appareil la lit, un membre ne peut pas l'écrire. Éteint d'office ; tant qu'il l'est, un poste ne met rien dans sa file.
2. Un fait d'un projet de l'équipe va à cette seule équipe ; un projet personnel ou privé n'en dit rien. Ce qui est du poste va à l'équipe qu'il touche : un plugin du store privé à son équipe, un autre plugin à chaque équipe du poste ; un réglage du poste refusé aux équipes qui l'imposent ; une consigne de l'Overseer valable pour tous les projets à chaque équipe du poste.
3. Le poste émet aujourd'hui `lock.refused` (fenêtre, MCP, export), `permission.answered` (membre, Overseer ou règle d'un plugin ; une commande par son programme et son empreinte), `command.approved` et `command.revoked` (dépôt et équipe), `settings.sensitive.answered`, `plugin.installed`, `plugin.updated`, `plugin.removed`, `plugin.refused`, `ticket.approved`, `ticket.rejected`, `directive.added`, `directive.revoked`, `agent.mode.changed` et `killswitch.applied` (une fois par coupe-circuit, avec les agents arrêtés). `team.fork`, `team.rollback` et `policy.applied` restent à faire.
4. Un id local qui n'est pas un mot d'id d'AU-1 sort par `x-` et 16 chiffres de son SHA-256, jamais par un morceau de lui.
5. Pour une époque qu'il n'a pas vécue (il est arrivé après que la clé a été tirée), un appareil juge une entrée de la clé d'audit par les administrateurs d'aujourd'hui, comme la clé des coûts : sans cela, un membre arrivé après refusait la clé et ses faits n'auraient jamais pu partir.
6. Réglages › <projet de l'équipe> › Équipe montre « Ce que l'audit de l'équipe reçoit de ce poste » : rien d'autre qu'« éteint » quand l'audit l'est ; sinon les sortes d'événements émises, ce qui attend, et les 50 derniers faits partis tels qu'ils sont partis.

## Conséquences

AU-5 écrit l'entrée « allumé » depuis sa machine ou l'écran de l'administrateur (`escouade_team::audit::switch`), et ouvre les faits par `take`. Un membre voit ce qui part de lui. La commande `team_audit_switch` n'existe que dans une build de développement d'ici AU-5. Un poste modifié peut toujours taire ses faits (§3.3).
