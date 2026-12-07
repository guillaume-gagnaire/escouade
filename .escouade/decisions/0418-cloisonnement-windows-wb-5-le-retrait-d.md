---
number: 418
id: "cloisonnement-windows-wb-5-le-retrait-d"
title: "Cloisonnement Windows, WB-5 : la barrière se retire d'après son registre, par ce que les barrières d'aujourd'hui ne veulent plus"
date: "2026-12-05"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-713"
pages: ["projets/cloisonnement-windows","projets/projets-prives"]
tickets: ["ESC-713"]
documents: []
supersedes: []
superseded_by: null
changes: []
accepted_at: "2026-12-07T08:29:24+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

WB-3 (ESC-709) pose des règles de refus et des étiquettes « bas » sur les dossiers de l'utilisateur, et les note dans `<données>/barrier/posed.json`. Il faut les retirer quand un projet n'est plus privé, quand il est retiré, quand plus aucun projet privé n'existe, et à la désinstallation, sans jamais toucher à ce qu'Escouade n'a pas posé, et sans administrateur.

## Décision

Ce qui reste posé est l'union des barrières des agents d'aujourd'hui, dérivées sans refus (un agent sur le compte de l'utilisateur garde les règles de son ensemble) ; tout ce que le registre tient d'autre est retiré, ligne par ligne, chaque ligne ôtée une fois retirée. Le même rattrapage court au changement de « Projet privé », au retrait d'un projet et au démarrage d'Escouade. Le retrait n'ôte que ce qui correspond à une ligne du registre et à un SID d'ensemble d'Escouade ; l'ACE `OWNER RIGHTS` part avec la dernière règle d'Escouade sur le chemin. Le désinstalleur (hook NSIS, jamais en mise à jour) ferme l'app puis lance `escouade.exe --remove-barrier`, qui retire tout ce que le registre tient. Au démarrage d'un agent, le haut de chaque chemin refusé reprend l'héritage ; « Réparer la barrière » le fait sur tout le dossier.

## Conséquences

Un registre perdu ou effacé à la main laisse les règles en place (elles ne visent que des SID qu'aucun compte ne porte, et ne ferment rien à l'utilisateur)  : l'onglet Sécurité d'un dossier les montre (« Compte inconnu (S-1-9-…) »), et l'utilisateur peut les ôter lui-même. Un fichier créé par un agent dans un dossier « bas » garde son étiquette basse. Un fichier déplacé plus bas que le haut d'un dossier refusé n'est repris qu'à « Réparer la barrière ».
