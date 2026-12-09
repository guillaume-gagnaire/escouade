# ESC-838 — l'inventaire : l'app mobile écran par écran, comparée à l'app de bureau

La référence est l'app de bureau depuis la refonte 2.0 : `DESIGN.md`, `.impeccable/surfaces/src-app-svelte.md`,
`docs/TODO-2.0.md`, `design/app-redesign/`, les jetons de `src/app.css` et les captures du site
(`website/public/images/chat.jpg`, `board.jpg`, `inbox.jpg`). L'existant mobile est vu sur les captures de l'app
construite (`design/mobile-2-3/app/*-430.png`, prises par les e2e) et sur celles d'ESC-835
(`design/mobile-menu-2-3/construit/`, lues sur `ticket/esc-835`). La navigation d'ESC-835 (onglets À toi, Agents,
Kanban, Réglages ; « + » réduit aux créations) est acquise : elle n'est pas rediscutée ici, seul son habillage l'est.

## Ce que le mobile a déjà du bureau

- **Les jetons** : `main.ts` importe `src/app.css`, donc les mêmes surfaces (`--panel`, `--raise`, `--well`), encres
  (`--text`, `--soft`, `--muted`), filets (`--line*`) et états (`--run`, `--wait`, `--del`), clair et sombre.
- **Inter, les icônes** de `src/lib/icons.ts` (`Icon.svelte`), les plaques d'espace (`SpacePlate`).
- **Le teal d'Escouade** sur les vues de tous les espaces (`applyTheme(null)`), comme « Partout » au poste.
- **Ses propres jetons de doigt** (`apps/mobile/src/mobile.css`) : corps 15 px, cibles de 44 px (48 sous Android),
  rayons de 12 et 16 px, zones sûres.

## Ce qui s'écarte du bureau, partout

1. **Pas de cadre ni de panneau.** Le bureau pose le travail sur un panneau en relief (rayon 12 px) au-dessus d'un
   cadre teinté ; le mobile peint tout en `--panel`, à plat. La profondeur, signature du bureau, a disparu.
2. **Pas de teint du projet.** Au poste, toute la fenêtre prend la couleur du projet ouvert et la lumière tombe d'en
   haut à gauche (`--glow`). Sur le téléphone, une conversation ou un Kanban d'un projet garde le gris neutre ; la
   couleur du projet n'apparaît que dans un point de 8 px.
3. **Des grands titres d'iOS** (« À toi », « Agents », « Kanban », « Réglages » à 30 px, graisse 800). Le bureau n'a
   jamais de grand titre : un titre de 15 px, puis ses chiffres en métadonnées (« Kanban demo-api · 9 tickets · 2 en
   boucle »). C'est le premier signe « app générique ».
4. **Une tuile d'icône devant chaque ligne.** Chaque rangée d'À toi et d'Agents commence par la même icône dans un
   carré arrondi ; c'est le tic « icon tile » des interfaces générées. Le bureau dit l'état par un point de 6 à 8 px
   (un anneau pour celui qui attend) et le mot de l'état à droite, dans sa couleur.
5. **Des puces en pilule** pour les espaces, la choisie en blanc plein. Le bureau filtre avec des segments levés
   (`.segmented`, rail à 3,5 % d'encre, segment choisi en `--raise-2`) et garde le seul bouton plein pour l'action.
6. **Trop de boutons pleins.** « Partout », « Autoriser », « Répondre », le bouton d'envoi, « Créer et lancer » :
   deux ou trois blancs pleins par écran. Le bureau : un seul par vue.
7. **Les métadonnées en 13 px, chiffres proportionnels.** Le bureau écrit durées, compteurs et boucles en chiffres
   tabulaires (11,5–12 px, 500) ; le mobile les mêle au corps (« < 1 min », « boucle 1/5 »).
8. **Les graisses** : 620 à 800 partout (titres de ligne, segments, boutons). Le bureau tient 600 pour un titre, 550
   pour une étiquette, 400 pour le corps : la hiérarchie vient de la taille et de l'encre, pas du gras.
9. **Le clair** : l'ambre des cartes en attente vire au beige (fond `--wait-bg` sur `--panel` clair), les puces et le
   « + » ont l'air d'un autre produit. Au poste, le clair relit exactement les mêmes rôles.

## Écran par écran

### À toi et ses demandes (`InboxTab`, `Line`, `AskFold`, `StopFold`, `ViewFold`)

- **Aujourd'hui** : grand titre, puces, puis des groupes (« Tes agents se sont arrêtés 4 » en ambre, « Dans ta boîte »,
  « Aujourd'hui ») et des lignes à tuile d'icône ; un point teal « non lu » et « < 1 min » à droite. Une ligne touchée
  se déplie en carte ambre (rayon 16 px, filet ambre) avec ses réponses en grandes pilules radio, « Répondre » plein
  blanc, « Conversation › » en bas.
- **Au bureau** : la carte de l'agent qui attend est *la* signature (« Qui attend passe devant ») : fond ambre à 5 %,
  point en anneau, la question en clair, les réponses numérotées en petites touches (« 1 Oui », « 2 Seulement auth »),
  et la vue « À toi » (inbox.jpg) avec sa progression (« 0 traitée aujourd'hui · il en reste 1 »), le genre en petite
  capitale avec icône (« Choix »), le projet et l'agent en métadonnées, « Recommandé : B » en bandeau teal.
- **Générique** : la tuile d'icône répétée, les pilules radio pleine largeur, le bouton blanc pleine largeur, le gros
  titre. **Manque** : la progression du jour, le nom de l'agent qui demande (seul le projet est dit), le genre comme
  étiquette plutôt qu'icône.

### La liste des agents (`AgentsTab`, `Row`)

- **Aujourd'hui** : une tuile (bouclier ambre pour celui qui attend, sinon l'icône « agents »), le nom en 620, puis
  « Attend ta réponse · T Travail · ● facturation ». Ce que fait l'agent (`activity`) ne s'écrit qu'à la place du
  genre.
- **Au bureau** : la carte d'agent de la barre latérale : point d'état, nom, état à droite dans sa couleur (« En cours »
  vert, « Question » ambre, « Terminé » gris), puis ce qu'il fait (« Modifie src/au… », « Lance npm run… ») ; celle qui
  attend en tête, en ambre, avec sa question et ses réponses.
- **Générique** : la tuile, aucune couleur d'état hors de l'ambre, aucune hiérarchie entre « travaille » et « au
  repos ». **À reprendre** : le point d'état, le mot d'état coloré, l'activité en seconde ligne, le regroupement par
  projet (au bureau, par projet dans la barre des projets).

### La conversation d'un agent (`Talk`, `TurnFold`, `Mic`, `Word`)

- **Aujourd'hui** : un en-tête (‹, nom, « Travail · facturation · attend ta réponse »), le fil en bas d'un grand vide,
  les messages de l'utilisateur en bulle-pilule, les outils en rangées (`>_ Bash rm -rf build`), l'autorisation en carte
  ambre, le champ en pilule de 22 px de rayon avec photo, micro et un rond blanc d'envoi. Le tour replié (TurnFold) et
  la relecture du tour sont des listes de fichiers.
- **Au bureau** (chat.jpg) : en-tête avec nom, pastille d'état (« ● Terminé »), harness, projet / branche ; colonne de
  lecture ; les appels d'outils en rangées sans boîte, leur résultat à droite (« ✓ Tests: 7 passed, 7 total ») ; la
  fin d'un tour en encart « Tâche terminée » (durée, tokens, fichiers, +6 −3) ; la saisie flotte en relief (filet
  `--line-2`, ombre), « Envoyer » en bouton à droite, sa touche affichée. Le teint du projet couvre tout.
- **Générique** : la bulle-pilule et le rond d'envoi (le langage des messageries grand public, pas d'un outil) ;
  l'en-tête sans état visible ; rien ne dit « au travail » pendant que l'agent travaille (le bureau a « Claude
  travaille… » et son reflet). **À reprendre** : la pastille d'état, le résultat d'un outil à droite, l'encart de fin
  de tour, le champ en relief, le teint du projet.

### Le Kanban et une carte (`KanbanTab`, `KanbanHead`, `TicketLine`)

- **Aujourd'hui** : grand titre ; un sélecteur de projet en grand champ ; quatre segments (« À faire 1 · En cours 0 ·
  À tester 2 · Terminé 0 ») ; des lignes de texte (clé, titre en 650, « À tester · branche · boucle 1/5 »), un carré
  vert à droite ; une aide en bas (« Glisse un ticket vers la gauche… »). Les gestes (Valider, Renvoyer, Lancer) se
  révèlent au glissé ou au toucher.
- **Au bureau** (board.jpg) : des colonnes à point d'état (○ À faire, ● En cours vert, ● À tester ambre, ● Terminé
  gris), des **cartes** (`--raise`, rayon 10 px, filet) : clé, harness, « Boucle 2/5 » en ambre, titre, critères en
  liste cochée, ce que fait l'agent en pied (« ● Rédige ≈ 0,41 $ ») ; la carte « À tester » porte « Valider » (plein)
  et « Tester ».
- **Générique** : pas de carte, des lignes de texte nues ; les segments sans le point de leur colonne ; la branche (un
  nom de 40 caractères) prend la place de ce qui compte ; l'aide permanente en bas. **À reprendre** : la carte, le point
  de colonne, les carrés des critères lisibles, l'agent qui y travaille, un seul geste plein.

### Les créations : projet, agent, ticket dicté (`CreateSheet`, `CreateScreen`, `NewProject`, `NewAgent`, `NewTicket`)

- **Aujourd'hui** (après ESC-835) : une feuille « Créer » de trois rangées à tuile ; des écrans à champs `mk-*` (rayon
  16 px, 52 px de haut, filet), un en-tête centré « Annuler · Nouveau ticket · Travail · facturation · À faire » ; la
  dictée en gros rond rouge, des critères en champs empilés ; deux boutons en pied, dont un plein.
- **Au bureau** : la fenêtre « Nouvel agent » et l'éditeur de ticket : champs en puits (`--well`, rayon 7 px), un
  seul bouton plein en bas à droite, ses options en segments (modèle, effort, mode).
- **Générique** : l'en-tête centré à la manière d'iOS, le rond rouge de la dictée (le bureau dit la dictée par l'onde,
  `wave`), le teal plein pour « + Ajouter un critère ». **Le reste tient** : champs et segments sont déjà proches.

### L'appairage, un poste coupé ou refusé (`Pairing`, `pwa/PwaPairing`, `Revoked`, `SpaceBands`, `ClonedBand`)

- **Aujourd'hui** : grand titre « Escouade sur ce téléphone », deux étapes numérotées dans des carrés (dont un blanc
  plein), « Scanner le QR code » en grande carte teal, code et adresse en champs, « Appairer » en pilule grise.
  Révoqué : une tuile d'icône orange, un titre de 34 px, deux boutons en bas. Coupé : un bandeau ambre beige
  (« Perso injoignable · nouvel essai dans 1 s · Réessayer »).
- **Au bureau** : le premier lancement (`first-launch-*.jpg`) : le logo, un titre de 22–26 px, des étapes en liste
  sobre, un seul bouton plein ; les erreurs en bandeau à fond et filet de leur couleur.
- **Générique** : le pas « 2 » en blanc plein, le gros carré teal, la tuile d'icône orange du révoqué. **Manque** : le
  logo d'Escouade, absent de l'app (le bureau le porte en haut à gauche).

### Les feuilles : fichiers, PDF, commandes (`FileSheet`, `PdfSheet`, `CommandSheet`, `Viewer`, `Screen`)

- **Aujourd'hui** : un écran plein (`Screen`) : ‹, titre 17 px 700, sous-titre ; le corps ; un pied à deux boutons.
  La commande se lit en puits mono, numérotée par le `$`. La visionneuse force un fond noir.
- **Au bureau** : la visionneuse d'« À toi » (sombre / clair, « 1 sur 3 », zoom) et l'éditeur en puits mono avec
  numéros de ligne en `--code-ln`.
- **Générique** : peu : c'est l'écran le plus proche du bureau. **À reprendre** : titre à 15–16 px 600, numéros de
  ligne, un seul bouton plein.

### Les états vides (`Empty`)

- **Aujourd'hui** : une tuile d'icône de 56 px au centre, un titre, une phrase centrée.
- **Au bureau** : un état vide est un titre de page (17–26 px) et une phrase, alignés comme le reste, parfois une
  action ; jamais de grosse icône encadrée.
- **Générique** : la tuile centrée est l'état vide par défaut de tous les kits.

### La PWA (`/m/`, `pwa/*`)

- **Aujourd'hui** : la même app dans le navigateur, plus l'offre d'installation (`InstallOffer`), la gestion
  (`PwaManage`), les notifications (`PwaNotifications`) et les limites du navigateur (`StoreLimits`) en bandeaux.
- **Au bureau** : sans équivalent ; les bandeaux suivent la règle « fond et filet de sa couleur ».
- **À reprendre** : la même chose que l'app (elle partage les composants), et ses bandeaux au même dessin que ceux d'un
  poste coupé.

## Ce que les trois directions gardent

Les jetons de `src/app.css` sans couleur en dur ; le teint par projet sur ce qui appartient à un projet (une
conversation, un Kanban) et le teal sur ce qui couvre tous les espaces (À toi, Agents) ; un seul bouton plein par vue ;
le point d'état et son mot ; les chiffres tabulaires ; des cibles de 44 px (48 sous Android) ; les vrais textes de
`src/lib/i18n/*/mobile.ts`. Les données montrées sont celles que le téléphone reçoit déjà (`Glance`, `BoardTicket`) :
ni coût, ni tokens, ni modèle, que l'API distante ne sert pas au téléphone (et ce ticket n'y touche pas).
