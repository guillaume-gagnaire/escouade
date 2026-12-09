# ESC-838 — le style de toute l'app mobile, au niveau de l'app de bureau : trois directions

ESC-835 a refait le menu, la navigation, les réglages et le « + » (onglets À toi, Agents, Kanban, Réglages). Ce
ticket porte sur tout le reste de `apps/mobile` (Android, iOS, la PWA `/m/`) : qu'elle ait le soin et la langue
visuelle de l'app de bureau depuis la 2.0. L'utilisateur, le 2026-12-08 : « pour le style global de toute l'app, pour
se rapprocher de l'app escouade ? », et plus tôt : « fais un design sexy comme Escouade ».

- [`INVENTAIRE.md`](INVENTAIRE.md) : chaque écran, ce qui fait « générique » aujourd'hui, comparé à l'écran du poste.
- `maquette.html` : `?d=a|b|c`, `&theme=light`, puis `#1` (À toi, une question dépliée), `#2` (Agents), `#3` (une
  conversation au travail), `#4` (le Kanban, colonne À tester). Les vrais jetons (`src/app.css`), Inter, JetBrains
  Mono, les icônes de l'app ; données fictives, limitées à ce que le téléphone reçoit déjà (ni coût, ni tokens).
- `render.mjs` : `node design/mobile-style-2-3/render.mjs [a|b|c]` écrit `captures/<d>-<n>.png` (sombre) et
  `<d>-<n>-clair.png` à 412 × 915, au rapport de pixels 2, puis une planche par direction et par thème
  (`captures/choix/<d>-sombre.png`, `<d>-clair.png`). Il signale tout texte qui déborde et toute icône vide.

## Ce que les trois gardent

Les jetons de l'app sans couleur en dur ; le teal sur les vues de tous les espaces (À toi, Agents) et **la couleur du
projet sur ce qui appartient à un projet** (une conversation, un Kanban) : sa lumière tombe d'en haut à gauche, comme
dans la fenêtre du poste. Le point d'état et son mot coloré au lieu de la tuile d'icône ; des titres de 18–19 px et
leurs chiffres en métadonnées au lieu des grands titres ; un seul bouton plein par vue ; les chiffres tabulaires ; le
mono pour les chemins et les commandes seulement ; des cibles de 44 px au moins (48 sous Android).

## Les directions

- **A · La couleur du projet** : le travail rangé par projet. Chaque projet est un panneau en relief, sa tuile à deux
  lettres (celle de la barre des projets du poste) et son teint en haut ; dedans, les agents en cartes de la barre
  latérale (point, nom, état à droite, ce qu'il fait), celui qui attend en ambre avec ses réponses numérotées. Les
  espaces en segments levés. La conversation pose le fil sur un panneau sous un en-tête teinté, avec la pastille
  « ● En cours » et une saisie en relief ; le Kanban montre des cartes comme au poste.
  *Le risque* : À toi se lit par projet et non plus par urgence (les projets se rangent par leur plus vieille attente).
- **B · Qui attend passe devant** : un seul classement, celui qui attend en tête, comme la vue d'ensemble du poste.
  Un relevé sous le titre, à la manière de la barre d'état (« 3 en attente · 3 au travail · 4 réglées aujourd'hui »),
  les espaces en onglets soulignés, des rangées à colonnes fixes (point, quoi, depuis quand) sur une seule feuille.
  La conversation devient un journal à gouttière d'heures, la saisie posée sur le cadre ; le Kanban, un tableau des
  départs : quatre cases de colonne à gros chiffres, puis des rangées clé · titre · boucle.
  *Le risque* : la plus sobre des trois ; la couleur ne vient que du teint et des états.
- **C · Une à la fois** : une demande par écran, la suivante à un geste, la progression du jour en haut (comme « 1 sur
  1 · suivante » d'À toi au poste) ; les réponses et « Répondre » sous le pouce. Les agents en mur de tuiles liserées
  de la couleur de leur projet ; la conversation replie un tour en une carte à barres d'étapes et met la voix au premier
  plan ; le Kanban devient un paquet de cartes qu'on fait glisser.
  *Le risque* : la plus éloignée du poste et la plus longue à construire (paquets, pagination) ; une demande courte
  laisse un grand vide au milieu de sa carte.

**Recommandée : B.** C'est la règle du poste (« qui attend passe devant ») appliquée au téléphone, dont le travail est
de trier ce qui attend ; c'est la densité et la sobriété du poste (le standard Linear/Raycast choisi pour le site) ;
elle garde l'ordre actuel du fil, donc le moins de logique à changer ; et la conversation et le Kanban y prennent la
couleur de leur projet comme A. A est le bon choix si tu veux plus de couleur à l'écran ; C change le plus de gestes.

## Le choix : B (le 2026-12-09)

« Tout est joli, implémente » : la recommandation, B, « Qui attend passe devant ». Elle est construite à partir des
jetons sur les écrans les plus vus, en clair et en sombre, en français et en anglais (ESC-838 ; `docs/MOBILE.md`
§ 3.19) :

- **les jetons et la coque** : `--title`, `--meta`, `--r-b`, `--wait-ink` et les classes `.m-lit`, `.m-dot`, `.m-key`
  dans `apps/mobile/src/mobile.css` ; l'en-tête sur le cadre, avec la lumière du projet, le logo et la ligne de compteurs
  (`Tally.svelte`) ; les espaces en onglets soulignés ; la feuille ; la ligne de l'onglet choisi ;
- **« À toi »** : les rangées point | titre | depuis, ce qui attend sur l'ambre, les en-têtes de groupe et leur compte,
  les réponses au geste plein et aux touches numérotées ;
- **« Agents »** : Attendent, Au travail, Au repos ;
- **la conversation** : l'état coloré à côté du nom, le journal à gouttière d'heures, les outils en rangées, la saisie
  en puits et « Envoyer » ; la teinte du projet (`lib/tint.ts`) ;
- **le Kanban** : la tuile du projet, le tableau des colonnes, les rangées clé | titre | boucle.

Les captures de l'app construite, à 412 × 915, sont dans `construit/` : `a-toi`, `a-toi-replie`, `agents`,
`conversation` et `kanban`, puis (ESC-841) `reglages`, `espace`, `nouveau-projet`, `nouvel-agent` et `nouveau-ticket`,
puis (ESC-842) les feuilles, l'appairage, les bandes et la relecture du tour, avec leur `-clair`. Elles sont écrites par `apps/mobile/e2e/style.spec.ts` quand
`ESCOUADE_MOBILE_SHOTS=1`.

### La suite, en tickets

Ce qui n'a pas encore pris la direction B, par ordre de vue (coché : fait) :

1. [x] **Les écrans du « + »** (ESC-841) : Nouveau projet, Nouvel agent, Nouveau ticket (`CreateScreen`, `NewProject`, `NewAgent`,
   `NewTicket`) : l'en-tête sur le cadre, les choix en rangées à colonnes fixes (`.mk-rows`, `.mk-choice`), les libellés en
   petites capitales, les deux façons en onglets soulignés, un seul bouton plein ; le focus rendu au « + ».
2. [x] **« Réglages » et l'écran d'un espace** (ESC-841 ; `SettingsTab`, `SpaceScreen`, `PwaManage`) : leurs groupes en
   petites capitales et leurs rangées à point d'état, comme « Agents » ; l'identité de l'espace sur le cadre.
3. [x] **Les feuilles** (ESC-842) : celle des projets du Kanban, la visionneuse, le PDF, le fichier et la commande
   (`ProjectSheet`, `Viewer`, `PdfSheet`, `FileSheet`, `CommandSheet`) : leur ligne de méta (pages, poids, lignes, lue ou
   non en couleur), la visionneuse au thème de l'app avec « Sombre · Clair » en onglets soulignés sous le pouce, les
   projets en rangées par espace.
4. [x] **L'appairage et la bienvenue** (ESC-842 ; `Pairing`, `pwa/PwaPairing`, `Revoked`) : le logo et le titre sur le
   cadre éclairé, les étapes en rangées numérotées, un seul bouton plein ; l'état sous le titre, en couleur (prêt, refusé,
   sans verrou, révoqué). La poignée de main et le QR ne changent pas.
5. [x] **La relecture du tour** (`TurnFold`) et les bandes d'un espace (`SpaceBands`, `ClonedBand`, `pwa/PwaBands`)
   (ESC-842) : des rangées à colonnes fixes, l'état en couleur, `--wait-ink` pour ce qui reste à relire et l'espace coupé.

La suite est close : toute l'app mobile a pris la direction B. Les captures d'ESC-842 sont `visionneuse`, `pdf`,
`fichier`, `commande`, `projets`, `appairage`, `appairage-trouve`, `appairage-refuse`, `revoque`, `bande-coupee` et
`relecture`, avec leur `-clair`.
