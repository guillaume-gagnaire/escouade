---
title: "Relecture en direct"
subject: "Éditeur"
sources: ["docs/LIVE-REVIEW.md","design/live-review-2-3/","src-tauri/src/review.rs","src-tauri/src/proposal.rs","src-tauri/src/reviewnote.rs","src-tauri/src/review_all.rs","src/lib/follow.ts","src/lib/follow.svelte.ts","src/lib/vscode/turn.ts","src/lib/vscode/proposal.ts","src/lib/vscode/decisions.ts","src/lib/vscode/turnlist.ts","src/lib/outbox.svelte.ts","apps/mobile/src/components/TurnFold.svelte"]
tickets: ["ESC-14","ESC-53","ESC-54","ESC-55","ESC-56","ESC-57","ESC-58","ESC-59"]
decisions: [409,413,414,415,410,411,412]
compared: null
order: 30
---

## Ce que c'est

L'éditeur, ouvert à droite de la conversation d'un agent, **suit son travail** : chaque fichier que l'agent écrit, ou demande à écrire, s'y ouvre en diff sur ses lignes changées, un nouveau fichier dans un nouvel onglet. On relit en direct, et chaque changement **s'accepte ou se refuse dans l'éditeur** ; le refus et sa raison reviennent à l'agent, sans arrêter son tour. Pour que ce qu'écrivent les agents soit relu, pas seulement accepté.

## Suivre l'agent

- « Relire en direct » (l'œil de l'en-tête d'un agent) ouvre l'éditeur dans un volet à droite de sa conversation, ou réutilise celui qui est ouvert. Rien ne s'ouvre sans ce geste. Un seul agent suivi par éditeur : celui du volet actif.
- L'éditeur suit l'agent dans sa source : son worktree, ou le projet. Ce qui lui est attribué vient de ses appels d'outils.
- Le diff montré est celui **du tour** : le fichier au début du tour de l'agent contre le fichier maintenant, en ligne par défaut, côte à côte au choix. « Comparer » reste dans la barre de la vue, pour la comparaison avec la base.
- Un onglet par fichier du tour ; un nouveau fichier ouvre un nouvel onglet marqué « A ». Huit onglets ouverts par le suivi au plus ; le suivi ne ferme jamais un onglet ouvert par l'utilisateur.
- Défiler, cliquer ou taper dans le texte, changer d'onglet, ouvrir un fichier ou la recherche **met le suivi en pause** (« En pause », le nombre de changements depuis). « Reprendre » ou Ctrl+Alt+R le relance, au dernier changement. Il ne reprend jamais seul pendant le tour.

## Avant écriture

- Quand l'agent suivi demande à écrire, la demande s'ouvre dans l'éditeur sur le contenu proposé (« Proposé · rien n'est écrit »), en diff contre le fichier actuel, chaque fichier d'un patch ouvert ensemble ; une bande ambre au-dessus du texte dit « <agent> veut modifier ce fichier », avec « Refuser… » et « Accepter » (Ctrl+Entrée). C'est la même demande que la carte de la conversation, qui dit « Ouverte dans l'éditeur, à côté » : répondue d'un côté, elle l'est de l'autre.
- Qui demande : en mode Demander, **Claude Code** et **Copilot CLI** demandent chaque écriture. **Codex** et **OpenCode** écrivent dans leur dossier sans demander (ce que disent leurs modes) : leurs changements se relisent après écriture, et seul ce qu'ils demandent encore (une écriture hors de leur dossier ; pour OpenCode, un chemin gardé) passe par l'éditeur avant. Essayé sur les vrais harness le 2026-12-07 (`docs/LIVE-REVIEW.md` § 9).
- Chaque bloc a « Inclus » / « Écarter » ; un bloc écarté est barré, et un champ « Pourquoi ? » facultatif s'ouvre. **Claude Code** reçoit l'édition sans ce bloc (« Accepter 1 bloc ») et une note mise en file qui dit pourquoi : il l'applique telle quelle et lit la note à son étape suivante. **Codex**, **OpenCode**, **Copilot CLI** et les harness ACP reçoivent un refus et un message qui dit quoi garder (« Lui demander de refaire sans ce bloc ») : ils refont l'édition sans ce bloc, dans le même tour (essayé pour Codex, OpenCode et Copilot CLI) ; un harness ACP sans message de refus le reçoit à la fin du tour.
- Ce qui reste à la carte : une demande qui n'écrit pas (une commande), un fichier de plus de 1 Mo ou binaire. Sur le téléphone, une demande s'accepte ou se refuse en entier.
- Dans la vue Claude Code (le terminal), les demandes se répondent dans le terminal : seule la relecture après écriture est dans l'éditeur.

## Après écriture

- Chaque bloc écrit porte, au-dessus de lui, « Bloc 2 sur 3 », son état, « Garder » et « Refuser… ». « Garder » le marque relu, rien ne change sur le disque. « Refuser… » ouvre la raison sous le bloc ; « Refuser et le lui dire » (Ctrl+Entrée) **défait le bloc sur le disque tout de suite**, si le fichier n'a pas changé depuis que « Refuser… » a été pressé ; sinon rien n'est touché et l'éditeur dit « Le bloc a changé depuis : relis-le ».
- La raison part à l'agent comme un message, modifiable et annulable pendant le délai avant l'envoi pendant un tour : lue à sa prochaine étape (Claude Code), tout de suite (Codex, Copilot CLI) ou à la fin du tour (OpenCode, Cursor). Le tour n'est jamais interrompu. La conversation en garde une ligne dans le travail du tour.
- L'agent qui revient sur un passage défait voit son édition échouer (le fichier a changé) et relit le fichier ; la note lui dit de ne pas y remettre le bloc. Essayé sur les quatre harness : sans la note, ils le remettaient ; c'est pourquoi refuser sans le dire n'existe pas.
- Les autres blocs ne bougent pas. Un bloc changé après une décision redevient « à relire ». « Annuler » (la notification de 10 s, ou Ctrl+Z tant que la note attend) remet un bloc refusé et retire la note ; une note déjà partie est suivie d'une autre qui le dit. « Refuser le fichier… » (menu de l'onglet) rend le fichier du début du tour ; un nouveau fichier est supprimé, son contenu gardé le temps de la session.

## La fin du tour

- La vue « Relecture du tour » (une icône de la barre d'activité de VS Code, son badge le nombre de fichiers à relire) dit chaque fichier : à relire, relu, refusé en partie, refusé, généré, modifié hors du tour, avec « +N −M ». « Relu » tient tant que le fichier ne change pas. À la fin d'un tour qui laisse des fichiers à relire, elle s'ouvre seule si la fenêtre est assez large.
- Une barre flottante en bas de l'éditeur : « ‹ 3 sur 6 › · 2 à relire · Tout garder ». ‹ › (Alt+↓, Alt+↑) passent au fichier à relire suivant. « Tout garder » marque relus les fichiers que la fenêtre montrait, pas ceux écrits depuis ; s'il reste des demandes d'écriture, il les accepte d'abord et le dit (« Tout accepter (1 demande) »).
- Le bloc « Travail » de la conversation dit l'état de chaque fichier du tour et « · 2 à relire » ; une puce ouvre le fichier dans la relecture.
- La validation d'un ticket « À tester » dit « 4 fichiers sur 6 relus », les fichiers non relus cliquables. « Relire avant de valider » (réglage du Kanban, éteint par défaut) demande une confirmation, sans jamais bloquer ; le pilote auto et `approve_ticket` n'y passent pas, `get_ticket` donne le compte.

## Les limites

- Au-delà de 1 Mo ou de 20 000 lignes, le suivi n'ouvre pas le fichier : une bande sous la barre de la vue le dit (« Trop gros pour le suivre en direct · Comparer »). Les fichiers générés (verrous, `.gitattributes`, dossiers de sortie) sont relus d'office ; une image s'ouvre « Avant / après », côte à côte ; un autre binaire dit sa taille. Chacun se refuse en entier. Un bloc de plus de 400 lignes est replié sous sa ligne.
- Quand l'agent écrit le fichier qu'on relit, la ligne en haut de l'écran reste en place ; un bloc gardé le reste tant que son contenu ne change pas.
- En mode serveur, le cœur du serveur garde le tour, défait les blocs et envoie les notes ; la page reçoit les fichiers par l'API distante.
- Sur le téléphone : la conversation d'un agent porte un pli « Relecture du tour », chaque fichier avec son état et son diff en lecture, « À relire sur le poste » ; les demandes d'écriture s'acceptent ou se refusent en entier ; pas de refus par bloc.
