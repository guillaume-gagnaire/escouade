# ESC-835 — le menu et la navigation de l'app mobile : trois directions

Aujourd'hui, le « + » de l'en-tête crée (projet, agent, ticket) **et** règle (« Tes espaces », l'écran d'un espace et son mode voiture, « Appairer un espace »). L'utilisateur, sur son Pixel le 2026-12-08 : « ranger dans "+" les réglages, c'est nul ». Ces maquettes servent à choisir où vivent les réglages du téléphone, et ce que devient le « + », dans la langue visuelle de l'app de bureau (fond presque noir ou clair, Inter, filets, teal du logo, plaques des espaces, points d'état).

- [`INVENTAIRE.md`](INVENTAIRE.md) : chaque écran et chaque feuille de l'app, le retour pas à pas, et les états qui changent la navigation.
- `maquette.html` : `?d=a|b|c`, `&theme=light`, puis `#1` (l'écran principal), `#2` (les réglages), `#3` (l'écran d'un espace et son mode voiture), `#4` (le « + »). La page prend la taille de la fenêtre ; les captures sont à 412 × 915, la largeur d'un Pixel. Jetons, polices et icônes de l'app ; données fictives (Ce poste, Travail, Perso injoignable).
- `render.mjs` : `node design/mobile-menu-2-3/render.mjs` écrit `captures/<d>-<n>.png` (sombre) et `<d>-<n>-clair.png`, au rapport de pixels 2, puis une planche par direction et par thème dans `captures/choix/` (`<d>-sombre.png`, `<d>-clair.png`). Il signale tout texte qui déborde.

## Les directions

- **A · Un onglet Réglages** : une quatrième place dans la barre du bas, « Réglages », avec un point ambre quand un espace est injoignable. L'onglet liste les espaces (état, machine, « Voiture » quand son mode est allumé), « Appairer un autre poste » et la version. Un espace ouvre son écran (ESC-80), dont le retour dit « ‹ Réglages ». Le « + » reste en haut à droite et ne fait que créer.
- **B · L'en-tête** : les trois onglets restent. En haut à droite, « Réglages » (l'icône des réglages du poste) puis « Créer », un bouton plein. Les réglages s'ouvrent en plein écran, retour vers l'onglet d'où on vient. Le « + » ouvre trois tuiles.
- **C · Le rail** : comme la barre des projets du poste, un tiroir à gauche, ouvert par le bouton en haut à gauche. Il remplace les puces : « Partout » et chaque espace (ce qui attend, son état), chacun avec ses réglages ; « Appairer un autre poste » et la version en bas. « Créer » devient un bouton flottant qui déplie ses trois créations.

**Recommandée : A.** Les réglages se trouvent sans chercher, avec un mot plutôt qu'une icône. Le retour d'Android y suit la règle des onglets (vers « À toi »). Le « + » reste où le pouce le connaît. Et la place est prête pour ce qui viendra (notifications, voix, thème). B garde trois onglets, mais une icône seule se devine moins bien. C est la plus proche du poste, mais un tiroir se découvre mal, et remplacer les puces touche au fil (MO-1).

Le choix a été déposé dans « À toi » (demande a-107) le 2026-12-08 ; **l'utilisateur a choisi A**, construite par ESC-835 (`docs/MOBILE.md` § 3.18). Les captures de l'app construite, à 412 px en clair et en sombre, sont dans `construit/` (`ESCOUADE_MOBILE_SHOTS=1` sur `apps/mobile/e2e/settings.spec.ts`).
