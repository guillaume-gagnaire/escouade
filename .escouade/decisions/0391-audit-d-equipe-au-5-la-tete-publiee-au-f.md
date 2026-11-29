---
number: 391
id: "audit-d-equipe-au-5-la-tete-publiee-au-f"
title: "Audit d'équipe AU-5 : la tête publiée au flux de la clé d'audit, la machine dit chaque entrée lue, la clé du serveur par un administrateur ou la machine"
date: "2026-11-28"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-614"
pages: ["serveur-equipe/audit-siem"]
tickets: ["ESC-614"]
documents: []
supersedes: []
superseded_by: null
changes: [{"page":"serveur-equipe/audit-siem","added":40,"removed":12}]
accepted_at: "2026-11-29T08:32:28+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

AU-5 (ESC-614) construit la machine d'audit (S2) de l'étude docs/TEAM-AUDIT.md (§3.2, §5.2 à §5.5), sur les choix A1-C, A2-A, A3-B et A5-B. Trois points n'étaient pas tranchés par l'étude : où écrire le point de contrôle horaire « dans le flux de l'équipe » ; comment rendre exact le recoupement S1–S2 « dans les deux sens » alors que le serveur dit chaque entrée (balises, enveloppes, lots scellés) et que la machine n'a rien à nommer de beaucoup d'entre elles ; et qui inscrit la clé d'audit du serveur quand c'est la machine, et non un administrateur, qui émet.

## Décision

1. Le point de contrôle (`audit.checkpoint`, la ligne signée telle qu'elle part aux sorties) s'écrit dans le flux de la clé d'audit (`escouade/audit/k`), un flux propre de l'équipe que chaque membre lit, scellé sous la clé de l'équipe et signé par la feuille de la machine comme une balise de tête ; pas dans les messages MLS du flux `team`. Il part toutes les heures et à l'extinction. Le même flux porte la clé Ed25519 de la machine (inscrite au journal) et la clé du serveur.
2. La machine émet, pour chaque entrée qu'elle lit sans rien à en nommer, son propre `stream.written` (source `machine`, l'auteur nommé, la même ancre que le serveur). `verify` recoupe alors dans les deux sens par (flux, numéro) : une empreinte qui diffère ; un événement de la machine dont le serveur ne dit pas l'entrée, entre deux qu'il dit ; une entrée du serveur, d'un flux que suit la machine, sans son événement, entre deux qu'elle a nommées ou plus d'une heure avant son dernier. Les opérations des projets et les totaux des coûts ne sortent ni d'un côté ni de l'autre.
3. La clé d'audit du serveur s'inscrit au journal par un administrateur (Réglages › Équipe › Audit) ou par l'appareil qui émet l'audit (`escouade-server team audit --server-key`, donné par l'administrateur qui installe la machine).
4. Le réglage de la machine se fait par équipe sur un poste d'administrateur (Réglages › Équipe › Audit), et pour toutes les équipes dont elle émet l'audit sur une machine (`teams/audit-machine.json`, écrit par `team audit`) ; seul l'appareil qui émet le règle. La machine suit et lit, sans y écrire, les projets du catalogue que le serveur lui ouvre ; ceux qu'il lui refuse sont dits non suivis.

## Conséquences

Aucun type de message MLS nouveau (les clients d'avant ne voient rien de neuf dans le flux `team`) ; un membre lit les points de contrôle comme il lit l'état de l'audit. Le volume de la machine double à peu près celui des `stream.written` du serveur, qui reste petit (pas d'opérations de projet, pas de totaux de coûts). Une machine prise pourrait inscrire une fausse clé de serveur : un vérificateur compare la clé exportée à ce qu'affiche `escouade-team-server audit-key` sur le serveur. Le recoupement ne juge pas une entrée d'avant la première que la machine a nommée d'un flux (une fenêtre d'export) : il le dit par le nombre d'entrées recoupées.
