# ESC-12 — le travail de l'agent entre deux messages, deux directions

Suggestion de Metalzoid (Discord), reprise le 2026-12-02 : « regrouper les réflexions et modifications entre chaque message ». Aujourd'hui, un tour montre à la suite ses réflexions, ses outils, ses diffs et ses textes : un long tour noie la réponse, et ce qui a changé ne se lit pas d'un coup d'œil.

Maquettes statiques pour choisir, rien n'est branché. **Direction A choisie** par l'utilisateur le 2026-12-03 (demande a-74), construite dans `src/components/conv/WorkBlock.svelte` (voir `.escouade/spec/conversation/conversation.md`, *Le travail entre deux messages*).

- `maquette.html` : `?d=a|b`, `&theme=light`, puis `#replie` (tour fini, travail replié), `#deplie` (le même, déplié) ou `#encours` (un tour en cours, une autorisation qui attend). La page prend la taille de la fenêtre : 1440 × 900 ou 1024 × 728. Jetons de `src/app.css`, polices et icônes de l'app ; données fictives (projet « portail-adherents », agent « export-csv »).
- `captures/` : `node design/conv-work-2-3/render.mjs` (24 PNG : 2 directions × 3 écrans, sombre et `-clair`, 1440 et `-1024`). Le script signale les erreurs de page, une page vide, les textes qui débordent et ce qui sort de la fenêtre ; la dernière passe ne signale rien.

## Ce qui ne se replie jamais, dans les deux

Ce qui s'adresse à toi : une question, une autorisation, une erreur, le plan (et les fichiers ou pages que l'agent t'envoie). Ces cartes coupent le travail en deux : le travail d'avant et celui d'après.

## A — le travail au-dessus de la réponse (recommandée)

- **Replié** : une ligne `Travail · 9 étapes · 3 fichiers +108 −4 · 3 commandes`, la durée à droite, puis les fichiers modifiés en puces (`csv.ts +68 −1 nouveau`), qui s'ouvrent dans l'éditeur, en diff. Sans fichier modifié : `4 étapes · 1 réflexion · 3 lectures`.
- **Déplié** : le fil d'aujourd'hui, dans l'ordre (réflexions, outils, textes intermédiaires, diffs), sous les puces.
- **En cours** : le bloc est ouvert, titré « Au travail » ; il se replie seul à la fin du tour, sauf si tu l'as ouvert ou fermé toi-même.
- La réponse finale de l'agent reste dessous, en entier ; la carte « Tâche terminée » ne répète plus les fichiers.

## B — le récap sous ton message

- **Replié** : une étiquette sous ta bulle, `14 étapes · 3 fichiers +108 −4 · 3 commandes · 4m 12s`, pour tout le tour d'un coup. Les textes de l'agent restent dans le fil ; seuls les outils et les réflexions partent.
- **Déplié** : un relevé par sorte (fichiers modifiés, commandes, lectures et recherches), ou « Dans l'ordre » pour le fil.
- **En cours** : l'étiquette dit « Au travail · 5 étapes · 1m 08s · en ce moment : npm install exceljs », sans s'ouvrir.

## Pourquoi A

L'ordre de lecture reste celui du tour (ta demande, le travail, la réponse), la réponse est ce qu'on lit en premier sous le bloc, et ce qui a changé se voit sans rien ouvrir. B sépare le travail de ce qui l'explique (les textes de l'agent restent épars) et cache un tour en cours, qu'on veut souvent suivre.
