---
number: 419
id: "cloisonnement-windows-wb-4-codex-sans-so"
title: "Cloisonnement Windows, WB-4 : sous la barrière, Codex tourne sans son propre bac à sable, et Copilot CLI est refusé"
date: "2026-12-04"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-712"
pages: ["projets/cloisonnement-windows","projets/projets-prives","harness/harness"]
tickets: ["ESC-712"]
documents: []
supersedes: []
superseded_by: null
changes: []
accepted_at: "2026-12-07T08:29:26+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

WB-4 (ESC-712) fait passer chaque lancement d'un agent clôturé par `escouade-fence-run.exe` sous Windows natif. L'essai de WB-1 a montré deux harness qui ne tiennent pas sous le jeton de la barrière : le bac à sable de Codex fait un jeton restreint du sien, et Windows le refuse à un jeton déjà restreint (`CreateRestrictedToken failed: 87`) ; Copilot CLI n'a pas de réseau, puisque LSA refuse SChannel à tout jeton restreint (WB-2), et les variables de certificats ne le réparent pas.

## Décision

Sous la barrière, Codex se lance sans son propre bac à sable (`danger-full-access`) : ses arguments perdent les profils de permissions d'Escouade, et ses messages `thread/*` et `turn/start` disent `danger-full-access`. La barrière de Windows tient la clôture, et ses approbations restent celles de son mode. Le mode Plan n'a plus de bac à sable en lecture seule, mais sa consigne reste.

Copilot CLI est refusé sous la barrière, avec la raison et le geste, tant qu'il n'a pas de réseau derrière elle.

## Conséquences

Les commandes d'un agent Codex d'un projet clôturé ne sont plus tenues par son bac à sable mais par la barrière : la faible intégrité ne le laisse écrire que dans ses dossiers « bas » (le sien, son dossier temporaire, son compte), et les règles de refus lui ferment les projets privés et les données d'Escouade. Un agent Copilot CLI ne tourne pas sous Windows natif tant qu'un projet privé existe. Un relais réseau hors du jeton le rouvrirait (un ticket à part).
