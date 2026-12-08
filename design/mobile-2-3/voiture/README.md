# ESC-80 — le « Mode voiture » d'un espace, dans l'app mobile : trois directions

Le mode voiture (`docs/CAR.md` § 7.4) est éteint par défaut et s'allume espace par espace. Avant de s'allumer, il dit en clair ce qu'il implique (§ 4.4). Une stratégie qui l'interdit (`servers.carMode` à `false`) grise l'interrupteur et dit pourquoi. Ces maquettes servent à choisir où vit l'interrupteur, dans la direction B « le fil » de l'app (`design/mobile-2-3/`).

- `maquette.html` : `?d=a|b|c`, `&theme=light`, puis `#1` (l'entrée), `#2` (l'interrupteur), `#3` (l'allumage et ce qu'il implique), `#4` (interdit par la stratégie). La page prend la taille de la fenêtre : 360 × 780 pour un Android, 430 × 932 pour un iPhone. Jetons, polices et icônes de l'app ; données fictives (Ce poste, Travail).
- `render.mjs` : `node design/mobile-2-3/voiture/render.mjs` écrit les captures de chaque étape dans `captures/` (non versionnées) et une planche par direction et par thème dans `captures/choix/` : `<d>-sombre.png` (iPhone 430) et `<d>-clair.png` (Android 360). Le script signale tout texte qui déborde.

## Les directions

- **A · Dans la liste des espaces** : dans la feuille du « + », chaque espace a son interrupteur sur sa ligne. À l'allumage, la ligne se déplie.
- **B · L'écran de l'espace** (recommandée) : la ligne d'un espace ouvre son écran, avec « Mode voiture » et « Retirer cet espace ». À l'allumage, une feuille dit ce que ça implique.
- **C · La feuille de la puce** : toucher la puce de l'espace déjà choisi ouvre sa feuille. À l'allumage, la feuille passe à « Avant d'allumer ».

Le choix a été déposé dans « À toi » (demande a-101) le 2026-12-06 ; **l'utilisateur a choisi B**, construite par ESC-80 (`docs/MOBILE.md` § 3.16).
