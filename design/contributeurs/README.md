# Contributeurs (ESC-52)

Captures du site généré (`npm run generate` dans `website/`), servi en local, prises avec Chromium :

- `page-*` : la page `/contributors/` (et `page-en-dark-1440.png` pour `/en/contributors/`) ;
- `accueil-*` : le bas de l'accueil, la section finale et la rangée des photos ;
- `accueil-focus-dark-1440.png` : une photo de la rangée qui a le focus du clavier.

`light` et `dark` sont le thème que demande le navigateur (`prefers-color-scheme`). Le site n'a qu'un thème, sombre (`color-scheme: dark` dans `website/app/assets/main.css`) : il reste le même dans les deux, et la page et la rangée suivent ses couleurs. `1440` et `390` sont les largeurs de la fenêtre ; à 390 px, aucune des deux pages ne défile à l'horizontale.
