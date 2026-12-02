---
number: 397
id: "grok-build-un-plugin-dev-escouade-grok-a"
title: "Grok Build : un plugin dev.escouade.grok à part, le plugin Cursor CLI gardé un temps pour l'ancien agent"
date: "2026-12-03"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-11"
pages: []
tickets: ["ESC-11","ESC-17","ESC-20","ESC-22","ESC-24","ESC-25","ESC-26","ESC-27","ESC-31"]
documents: ["docs/GROK-BUILD.md"]
supersedes: []
superseded_by: null
changes: []
accepted_at: "2026-12-03T00:27:03+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

Le 30 novembre 2026, SpaceXAI a annoncé « Cursor is now Grok Build » : l'app de bureau de Cursor devient celle de Grok Build, et le terminal passe au CLI `grok` (Grok Build 2.0, « Cursor's agent harness » dessous). L'ancien Cursor CLI (`agent`, `cursor-agent`) est encore publié par cursor.com/install, dit « legacy », sans date de fin. `cursor-agent update --channel grok` fait lancer le CLI de Grok par `agent` : Escouade verrait une version 2.x, refusée comme « trop ancienne », et, prise, ses comptes (`CURSOR_CONFIG_DIR`) ne seraient plus séparés. `grok` se pilote par ACP (`grok agent stdio`), ses comptes se séparent par `GROK_HOME`, sa clé est `XAI_API_KEY`. Étude : docs/GROK-BUILD.md (ESC-11).

## Décision

1. Grok Build devient un harness d'Escouade par un plugin à part, `dev.escouade.grok` (harness `grok`), servi par le client ACP d'escouade-acp, qui apprend `authenticate`.
2. Le plugin `dev.escouade.cursor-cli` reste tant que l'ancien `agent` est publié, affiché « Cursor CLI (ancien) » ; un `agent` passé au canal `grok` est dit et jamais lancé, avec les deux voies (le plugin Grok Build, ou `cursor-agent update --channel cursor`) ; son lien d'usage va à grok.com/dashboard/usage.
3. Le passage est sans perte : les agents Cursor restent Cursor jusqu'à ce que l'utilisateur les déplace (la passation) ; chaque compte Cursor se reconnecte dans Grok Build, rien n'est recopié ni effacé.
4. Pas de jauge lue pour Grok tant qu'aucune n'est lisible par une machine : le lien du tableau de bord.
5. Escouade n'allume jamais Remote Control, ne donne jamais la confiance d'un dossier (`--trust`), coupe la mise à jour automatique de ses lancements.

## Conséquences

Huit tickets, GB-1 à GB-8 (ESC-17, 20, 22, 24, 25, 26, 27, 31 ; environ 18 h d'agent), GB-1 (le plugin Cursor qui suit le changement de nom) en tête d'« À faire ». Les essais réels (GB-7) attendent un compte que l'utilisateur fournit lui-même. Le retrait du plugin Cursor sera un ticket quand SpaceXAI annoncera la fin de l'ancien CLI.
