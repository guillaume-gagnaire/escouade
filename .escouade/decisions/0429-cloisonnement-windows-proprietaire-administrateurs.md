---
number: 429
id: "cloisonnement-windows-proprietaire-administrateurs"
title: "Cloisonnement Windows : un projet du groupe Administrateurs est accepté quand ce groupe est actif et que la règle reste retirable ; sinon « Prendre la propriété »"
date: "2026-12-06"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-82"
pages: ["projets/cloisonnement-windows"]
tickets: ["ESC-82"]
documents: []
supersedes: []
superseded_by: null
changes: []
accepted_at: "2026-12-07T08:46:21+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

Un dossier créé depuis une fenêtre « en administrateur » a pour propriétaire `BUILTIN\Administrators` (S-1-5-32-544). W3 (décision 351) refusait alors la barrière : « il appartient à un autre compte (S-1-5-32-544) », un texte faux, et un geste dans Propriétés › Sécurité › Avancé. L'étude (docs/WINDOWS-ISOLATION.md § 5.10) montre que ce propriétaire ne donne rien à un agent : la liste restrictive de son jeton ne porte jamais ce groupe, et l'ACE `OWNER RIGHTS` vaut pour tout propriétaire. Ce qu'il ouvre (les autres administrateurs élevés peuvent réécrire le DACL) leur est déjà ouvert partout.

## Décision

Choisi par l'utilisateur le 2026-12-06 (demande a-98, option a, la recommandation). Un chemin dont le propriétaire est le groupe Administrateurs tient la barrière quand ce groupe est actif dans le jeton d'Escouade et que le jeton filtré du même utilisateur (une Escouade relancée sans élévation, le désinstalleur) garde `WRITE_DAC` et `WRITE_OWNER` sur lui, pour que le retrait reste possible. Sinon, le refus dit « son propriétaire est le groupe Administrateurs (il a été créé depuis une fenêtre en administrateur), pas ton compte », pourquoi, et offre « Prendre la propriété » sous « Ses fichiers » : après l'accord de l'utilisateur, Escouade fait de lui le propriétaire du haut du dossier, rien d'autre.

## Conséquences

Un projet créé en administrateur tient la barrière quand Escouade tourne en administrateur, sans geste. Lancée normalement, Escouade le refuse avec le texte juste et le bouton. L'e2e `windows-barrier` de la CI (runner élevé) n'a plus besoin d'`icacls /setowner`. Un dossier d'un autre compte reste refusé comme avant.
