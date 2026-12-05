# ESC-71 — une seule échelle de boutons

Captures de la vraie app (fixture des e2e, 1440 × 900), avant (`avant/`) et après (`apres/`), en sombre et en clair :

| Écran | Fichier |
| --- | --- |
| En-tête de conversation (« Ouvrir une PR », « Escouade \| terminal », « … », mise en page) | `en-tete-conversation-*.png` |
| Barre latérale | `barre-laterale-*.png` |
| Kanban (en-tête et carte) | `kanban-*.png` |
| Réglages | `reglages-*.png` |
| Modale « Ouvrir une PR sur GitHub » | `modale-pr-*.png` |
| Panneau Git | `panneau-git-*.png` |
| Barre d'un navigateur | `navigateur-*.png` |
| Terminal | `terminal-*.png` |

`mesures-*.json` : les contrôles de l'en-tête de conversation mesurés dans la page. Avant : « Ouvrir une PR » et « … »
30 px en 13 px, la bascule 30 px en 12,5 px, la mise en page 28 px en 13 px (400), rayon 8 px. Après : tous 26 px,
550 12,5 px, rayon 7 px, sur la même ligne.

« Tester » et « Préparer » prennent la place de « Ouvrir une PR » (un seul à la fois) : même classe `.btn` dans la même
barre, donc même hauteur et même police.

## L'échelle (`src/app.css`)

| Jeton | Valeur | Usage |
| --- | --- | --- |
| `--control-h-md` | 30 px | formulaires, fenêtres, réglages (défaut) |
| `--control-h-sm` | 26 px | barres d'en-tête et de panneau, cartes, bandeaux |
| `--control-h-xs` | 22 px | actions dans une ligne de liste |
| `--control-pad-*` | 11 / 9 / 7 px | marge horizontale d'un bouton texte |
| `--control-fs`, `--control-fw` | 12,5 px, 550 | une seule police de libellé |
| `--control-r` | 7 px | un seul rayon (5 px dans un segment) |
| `--control-seg-pad` | 2 px | coque d'un segment : aussi haute qu'un bouton voisin |

Une barre demande sa taille une fois (`--control-h: var(--control-h-sm)` ou la classe `controls-sm`) ; `.btn`,
`.icon-btn`, `.segmented` et `.field` la suivent. Un bouton seul : `.btn.sm`, `.btn.xs`.

## Le garde-fou

`src/control-scale.test.ts` lit les `<style>` des `.svelte` et refuse une `height` ou une `font-size` en px sur un
bouton ou un segment (`button`, classes `*btn*`, `*seg*`, `[role=tab]`, et les classes qu'un composant pose sur ses
`.btn`/`.icon-btn`). Une exception s'écrit juste au-dessus de sa règle : `/* off-scale: <raison> */` (9 aujourd’hui :
lignes de menu, pastilles de couleur, barre de progression du plan, onglets soulignés, gros boutons de la conversation
vocale, bouton « Joindre » à la hauteur des pièces jointes…).

## Relancer les captures

```sh
npx tauri build --debug --no-bundle   # et sh scripts/plugins-wasm.sh une fois
ESCOUADE_ESC71_OUT=apres npx playwright test -c design/esc-71/shots.config.ts
```
