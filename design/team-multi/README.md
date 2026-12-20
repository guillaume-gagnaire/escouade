# ESC-857 — un serveur d'équipe qui porte plusieurs équipes, sans console

La conception est dans [`docs/TEAM-MULTI.md`](../../docs/TEAM-MULTI.md) : le modèle, la reconnaissance d'un serveur, la prise d'un serveur neuf sans terminal, le code d'équipe, l'isolement, les abus, le protocole d'équipe 2, le passage de team.gagnaire.dev, les choix M1 à M12 (tranchés le 2026-12-11) et le découpage MT-0 à MT-12 et EX-0 à EX-6, et le certificat propre au serveur (https obligatoire).

Rien du produit ne change dans ce ticket : ce sont des maquettes statiques des parcours.

- `maquette.html` : `#serveurs` (l'onglet Serveurs : serveurs d'équipe avec leurs équipes, serveurs d'exécution), `#ajouter` (un seul champ, la reconnaissance en cours), `#reconnu` (un serveur d'équipe reconnu, déjà pris : « Rejoindre avec un code » ou « Créer une équipe »), `#erreur` (les messages clairs), `#installer` (Escouade installe le serveur par l'API de Coolify ; ailleurs, on lance le serveur soi-même), `#prendre` (un serveur neuf reconnu, pris avec la clé de ce poste), `#code-prise` (le repli : le code du journal, ou la variable), `#installation` (un serveur en attente d’installation : la clé d’installation, ESCOUADE_SETUP_KEY, et le code du journal dessous, ESC-977), `#execution` (un serveur d'exécution reconnu par son adresse https), `#creer`, `#code` (le code d'équipe et ses mots), `#rejoindre`, `#attente` (la demande envoyée ; `?d=b` : avec « Vérifier chaque arrivée », les six mots), `#demande` (chez l'administrateur : prouvée par le code, « Faire entrer » en un clic ; `?d=b` : l'option allumée, choisir parmi trois), `#reglages` (les réglages de l'équipe, avec « Vérifier chaque arrivée »), `#gerer` (gérer le serveur : qui crée des équipes, quotas, opérateurs, récupération, sauvegarde, mise à jour). `&theme=light` pour le clair. La page prend la taille de la fenêtre : 1440 × 900 ou 1024 × 728.
- `base.css` : les styles des maquettes de `design/team-2-3/` (jetons de `src/app.css`, coque de la 2.0, réglages 2.2 en direction A) ; `icons.js` : les icônes de `src/lib/icons.ts`.
- `captures/` : `node design/team-multi/render.mjs` (68 PNG : 17 écrans en sombre et en clair `-clair`, à 1440 et à 1024 `-1024`). Le script signale les erreurs de la page, une page vide, un texte qui déborde, ce qui sort de la fenêtre et ce qu'une boîte coupe ; la dernière passe ne signale rien. `--sheets` écrit des planches (`captures/planches/`, non versionnées) ; `--boards` écrit `captures/choix/`, quatre planches par parcours, en sombre et en clair, jointes à la demande dans « À toi ».

Données fictives : le serveur d'équipe `team.acme.fr` ; les équipes **Acme**, **Bureau d'études** et **Lab** (en attente) ; les serveurs d'exécution **Travail** et **Perso** ; Malik Benali qui demande à entrer ; Hugo Lefèvre, opérateur. Le code, les mots et les clés montrés sont inventés.

## Les planches

| Parcours                                     | Sombre                                        | Clair                                        |
| -------------------------------------------- | --------------------------------------------- | -------------------------------------------- |
| 1 — Ajouter un serveur, un seul champ        | ![](captures/choix/1-ajouter-sombre.png)      | ![](captures/choix/1-ajouter-clair.png)      |
| 2 — Sans console : installer, prendre, gérer | ![](captures/choix/2-sans-console-sombre.png) | ![](captures/choix/2-sans-console-clair.png) |
| 3 — Les équipes : créer, code, rejoindre     | ![](captures/choix/3-equipes-sombre.png)      | ![](captures/choix/3-equipes-clair.png)      |
| 4 — La validation par un administrateur      | ![](captures/choix/4-validation-sombre.png)   | ![](captures/choix/4-validation-clair.png)   |

## La validation (M5, décidée le 2026-12-11)

- **La demande est prouvée par le code** : le nouveau venu la lie au code par un MAC, sous une clé tirée du code que le serveur ne voit jamais ; l'appareil de l'administrateur le vérifie avant de l'afficher. L'administrateur fait entrer **en un clic** (« Faire entrer Malik »), sur le nom et le message déchiffrés.
- **« Vérifier chaque arrivée »**, une option par équipe, coupée d'office : allumée, le nouveau venu voit six mots, et l'administrateur les retrouve parmi trois suites.

| Écran       | En un clic                           | Avec « Vérifier chaque arrivée »       | Le réglage                            |
| ----------- | ------------------------------------ | -------------------------------------- | ------------------------------------- |
| Sombre      | ![](captures/demande.png)            | ![](captures/b-demande.png)            | ![](captures/reglages.png)            |
| Clair, 1024 | ![](captures/demande-clair-1024.png) | ![](captures/b-demande-clair-1024.png) | ![](captures/reglages-clair-1024.png) |

Plus de SSH pour joindre ni installer un serveur (« On supprime ssh », 2026-12-11) : « Ajouter un serveur » ne prend qu'une adresse web ou un lien `escouade://`.
