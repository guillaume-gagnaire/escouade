# ESC-2 — l'équipe : partager un projet en un geste, une page Équipe visible, trois directions

Demande de l'utilisateur (2026-11-29, après avoir monté son serveur d'équipe en 2.3.0-beta.3) : « pour le serveur d'équipe, les réglages sont moches et trop cachés, je voudrais par exemple pouvoir simplement partager un projet existant dans une équipe, que ça soit assez transparent ». Le parcours, les écarts avec aujourd'hui, ce que chaque direction demande au cœur et le découpage en tickets sont dans [`docs/TEAM-UX.md`](../../docs/TEAM-UX.md).

Rien du produit ne change dans ce ticket : ce sont des maquettes statiques pour choisir une direction.

- `maquette.html` : `?d=a|b|c`, `&theme=light`, puis `#entree` (où commence « Partager »), `#apercu` (ce qui part, ce qui reste), `#fait` (partagé : le commit de `.escouade.yml`, les fichiers figés), `#equipe` (membres, appareils, rôles), `#projets` (les projets partagés), `#reglages` (les réglages de l'équipe, lisibles), `#admin` (coûts, journal, coupe-circuit) ou `#inviter`. `?d=x#propose` (un membre propose) et `?d=x#accepter` (un administrateur accepte, dans « À toi ») sont communs aux trois. La page prend la taille de la fenêtre : 1440 × 900 ou 1024 × 728. Jetons de `src/app.css`, polices de l'app (`node_modules`), icônes de `src/lib/icons.ts` (copiées dans `icons.js`).
- `captures/` : `node design/team-2-3/render.mjs` (104 PNG : 3 directions × 8 écrans et 2 communs, en sombre et en clair `-clair`, à 1440 et à 1024 `-1024`). Le script signale les erreurs de la page, une page vide, un texte qui déborde, ce qui sort de la fenêtre et ce qu'une boîte coupe ; la dernière passe ne signale rien. `--sheets` écrit des planches (`captures/planches/`, non versionnées) ; `--boards` écrit `captures/choix/`, une planche par direction (sombre à 1440, clair à 1024), jointe à la demande dans « À toi ».

Données fictives : l'équipe **Acme** sur `team.acme.fr`, cinq membres (Léa Moreau, toi, administratrice ; Claire Martin, propriétaire ; Hugo Lefèvre, administrateur ; Inès Roux, membre ; Paul Garnier, lecteur), Malik Benali qui veut entrer, le projet **facturation** à partager (`git@github.com:acme/facturation.git`, 23 tickets).

## Comment les directions ont été choisies

Avec le skill `impeccable`, en mode Operate, dans le monde établi (`DESIGN.md`, la coque de la 2.0, les réglages 2.2 en direction A). Seule la place de l'équipe dans la fenêtre est ouverte. Trois places vraiment différentes :

- **A — la place** : l'équipe a sa tuile dans le rail, sous « À toi » et la vue d'ensemble, et s'ouvre en vue pleine fenêtre. Le partage part du menu du projet.
- **B — les réglages** : l'équipe est le premier groupe des réglages, au-dessus d'« Escouade » ; « Avancé » ne la porte plus. Le partage part de Réglages › facturation › Équipe, en place dans la page.
- **C — le bouton** : un bouton « Partager » dans la barre de titre, pour le projet ouvert, comme dans un éditeur de documents. Une bulle fait tout : partager, voir qui a accès, inviter. L'équipe s'ouvre dans sa fenêtre, à onglets.

| Planche          | Sombre, 1440                     | Clair, 1024                     |
| ---------------- | -------------------------------- | ------------------------------- |
| A — la place     | ![](captures/choix/a-sombre.png) | ![](captures/choix/a-clair.png) |
| B — les réglages | ![](captures/choix/b-sombre.png) | ![](captures/choix/b-clair.png) |
| C — le bouton    | ![](captures/choix/c-sombre.png) | ![](captures/choix/c-clair.png) |

## Commun aux trois

- **Un geste, quatre étapes dites** : ajouter le dépôt à la liste de l'équipe (adresse lue de l'`origin`), rattacher (la clé `team` de `.escouade.yml`, que tu commites), inscrire le Kanban, verser tickets, spec, décisions, documents et mémoire. L'aperçu les nomme toutes, avec ce qui est coché ; rien ne part avant « Partager ».
- **Ce qui part et ce qui reste, en une ligne** : « Part chez Acme : les tickets, la spec, les décisions, les documents et la mémoire, chiffrés sur ce poste. Reste ici : le code (il reste dans Git), les conversations, les comptes, les pièces jointes. »
- **Après** : deux suites, jamais faites à ta place : commiter `.escouade.yml` (avec son diff) et retirer `.escouade/tickets/` du dépôt.
- **Un membre propose** (`x-propose`), **un administrateur accepte** dans « À toi » (`x-accepter`) ; le partage se fait alors seul.
- **Un projet partagé se voit** : la plaque de l'équipe au coin de sa tuile.
- **La page Équipe** a quatre parties : Membres (avec appareils, rôles, la demande d'entrée et les liens ouverts), Projets, Réglages (lisibles : imposé, recommandé, les accords à donner sur ce poste), Administration (coûts, journal, coupe-circuit).
- **L'invitation** : rôle, projets, expiration ; un lien qui sert une fois et les six mots à dire de vive voix.

| Écran                    | A                            | B                            | C                            |
| ------------------------ | ---------------------------- | ---------------------------- | ---------------------------- |
| Où commence « Partager » | ![](captures/a-entree.png)   | ![](captures/b-entree.png)   | ![](captures/c-entree.png)   |
| L'aperçu                 | ![](captures/a-apercu.png)   | ![](captures/b-apercu.png)   | ![](captures/c-apercu.png)   |
| Partagé                  | ![](captures/a-fait.png)     | ![](captures/b-fait.png)     | ![](captures/c-fait.png)     |
| Membres                  | ![](captures/a-equipe.png)   | ![](captures/b-equipe.png)   | ![](captures/c-equipe.png)   |
| Projets                  | ![](captures/a-projets.png)  | ![](captures/b-projets.png)  | ![](captures/c-projets.png)  |
| Réglages                 | ![](captures/a-reglages.png) | ![](captures/b-reglages.png) | ![](captures/c-reglages.png) |
| Administration           | ![](captures/a-admin.png)    | ![](captures/b-admin.png)    | ![](captures/c-admin.png)    |
| Inviter                  | ![](captures/a-inviter.png)  | ![](captures/b-inviter.png)  | ![](captures/c-inviter.png)  |

| Commun                   | Sombre 1440                  | Clair 1024                              |
| ------------------------ | ---------------------------- | --------------------------------------- |
| Un membre propose        | ![](captures/x-propose.png)  | ![](captures/x-propose-clair-1024.png)  |
| L'administrateur accepte | ![](captures/x-accepter.png) | ![](captures/x-accepter-clair-1024.png) |

## Recommandation

**C, le bouton**, avec la tuile de l'équipe dans le rail empruntée à A pour qui ouvre l'équipe sans projet en main. Les raisons sont dans [`docs/TEAM-UX.md`](../../docs/TEAM-UX.md) § 4.
