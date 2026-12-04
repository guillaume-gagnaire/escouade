---
title: "Relecture en direct"
subject: "Éditeur"
sources: ["docs/LIVE-REVIEW.md","design/live-review-2-3/","docs/EDITOR-STUDY.md","docs/SPLIT.md","src/lib/vscode/changes.ts","src/lib/outbox.svelte.ts"]
tickets: ["ESC-14","ESC-53","ESC-54","ESC-55","ESC-56","ESC-57","ESC-58","ESC-59"]
decisions: [409,413,414,415,410,411,412]
compared: null
draft: true
order: 30
---

> **Tranché, pas encore construit.** Étude d'ESC-14 (`docs/LIVE-REVIEW.md`, maquette `design/live-review-2-3/`) : l'utilisateur a choisi le 2026-12-03 la direction A « Dans le texte » et les recommandations LR1 à LR13 (a-76). Les tickets ESC-53 à ESC-59 (LR-1 à LR-7) la construisent. Rien de ce qui suit n'est encore dans le produit.

## Ce que c'est

L'éditeur, ouvert à droite de la conversation d'un agent, **suit son travail** : chaque fichier que l'agent écrit, ou demande à écrire, s'y ouvre en diff sur ses lignes changées, un nouveau fichier dans un nouvel onglet. On relit en direct, et chaque changement **s'accepte ou se refuse dans l'éditeur** ; le refus et sa raison reviennent à l'agent, sans arrêter son tour. Pour que ce qu'écrivent les agents soit relu, pas seulement accepté.

## Suivre l'agent

- « Relire en direct » (l'œil de l'en-tête d'un agent) ouvre l'éditeur dans un volet à droite de sa conversation, ou réutilise celui qui est ouvert. Rien ne s'ouvre sans ce geste. Un seul agent suivi par éditeur : celui du volet actif.
- L'éditeur suit l'agent dans sa source : son worktree, ou le projet. Ce qui lui est attribué vient de ses appels d'outils.
- Le diff montré est celui **du tour** : le fichier au début du tour de l'agent contre le fichier maintenant, en ligne par défaut, côte à côte au choix. « Comparer à main » reste dans la barre.
- Un onglet par fichier du tour ; un nouveau fichier ouvre un nouvel onglet marqué « A ». Huit onglets ouverts par le suivi au plus ; le suivi ne ferme jamais un onglet ouvert par l'utilisateur.
- Défiler, cliquer ou taper dans le texte, changer d'onglet, ouvrir un fichier ou la recherche **met le suivi en pause** (« En pause », le nombre de changements depuis). « Reprendre » ou Ctrl+Alt+R le relance, au dernier changement. Il ne reprend jamais seul pendant le tour.

## Avant écriture

- En mode Demander, la demande d'éditer s'ouvre dans l'éditeur sur le contenu proposé (« Proposé · rien n'est écrit »), avec « Refuser… » et « Accepter ». C'est la même demande que la carte de la conversation : répondue d'un côté, elle l'est de l'autre.
- Chaque bloc peut être **écarté**. Claude Code reçoit l'édition sans ce bloc et une note qui dit pourquoi ; Codex, OpenCode, Copilot CLI et les harness ACP reçoivent un refus et un message qui dit quoi garder (« Lui demander de refaire sans ce bloc »).
- Dans la vue Claude Code (le terminal), les demandes se répondent dans le terminal : seule la relecture après écriture est dans l'éditeur.

## Après écriture

- Chaque bloc écrit porte « Garder » et « Refuser… ». Refuser **défait le bloc sur le disque tout de suite**, si le fichier n'a pas changé depuis ce que montre l'éditeur ; sinon le bloc redevient « à relire ».
- La raison part à l'agent comme un message, modifiable et annulable pendant le délai avant l'envoi pendant un tour : lue à sa prochaine étape (Claude Code), tout de suite (Codex, Copilot CLI) ou à la fin du tour (OpenCode, Cursor). Le tour n'est jamais interrompu. La conversation en garde une ligne dans le travail du tour.
- Les autres blocs ne bougent pas. Un bloc changé après une décision redevient « à relire ». « Annuler » (10 s) remet un bloc refusé. « Refuser le fichier… » rend le fichier du début du tour ; un nouveau fichier est supprimé.

## La fin du tour

- La liste du tour dit chaque fichier : à relire, relu, refusé en partie, généré, modifié hors du tour. « Relu » tient tant que le fichier ne change pas.
- « Tout garder » marque tout relu ; s'il reste des demandes d'écriture, il les accepte et le dit.
- La validation d'un ticket « À tester » dit combien de fichiers sont relus. « Relire avant de valider » (réglage du projet, éteint par défaut) demande une confirmation, sans jamais bloquer.

## Les limites

- Au-delà de 1 Mo ou de 20 000 lignes, le suivi n'ouvre pas le fichier. Les fichiers générés (verrous, `.gitattributes`, dossiers de sortie) et les binaires ne s'ouvrent pas en diff et se refusent en entier.
- En mode serveur, le cœur du serveur garde le tour, défait les blocs et envoie les notes ; la page reçoit les fichiers par l'API distante.
- Sur le téléphone : la liste du tour et les diffs en lecture, les demandes d'écriture acceptées ou refusées en entier ; pas de refus par bloc.
