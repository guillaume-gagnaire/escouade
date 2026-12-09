# ESC-836 : Escouade en voiture, à son image (Android Auto et CarPlay)

Les maquettes du mode voiture (`docs/CAR.md`) : la liste des agents et leur appel sous **Android Auto** (une app de la catégorie de l'appel, `androidx.car.app.category.CALLING`), et la liste et la conversation sous **CarPlay** (la catégorie « Voice-based conversation », iOS 26.4). Le niveau visé : celui de WhatsApp ou de Spotify dans la voiture, qui passent par les mêmes modèles et tirent leur allure de ce qu'elles y mettent. On ne copie rien de leurs écrans.

## Ce qui est à nous, et seulement ça

Les deux plateformes dessinent tout le reste. Elles nous laissent :

| | Android Auto (appel) | CarPlay (conversation à la voix) |
|---|---|---|
| **Les avatars** | des bitmaps à nous (`CarIcon`), dans les lignes (`Row.setImage`, de `IMAGE_TYPE_SMALL` à `IMAGE_TYPE_LARGE`) et dans les grilles (`GridItem.setImage`) ; l'hôte les réduit sans les déformer et, en grille, les découpe en rond (`ITEM_IMAGE_SHAPE_CIRCLE`, niveau 8) | des `UIImage` à nous : l'image de tête d'une ligne (`CPListItem.image`, taille au plus `maximumImageSize`), une image d'accessoire, les images d'une rangée d'images (`CPListImageRowItem`, iOS 14 ; éléments ronds `…ImageGridElement`, iOS 26), celles d'une grille (`CPGridButton`) ; en clair et en sombre par `CPImageSet` |
| **L'état d'un coup d'œil** | dessiné dans l'avatar ; sur une grille, la pastille `Badge` (`setHasDot`, sa couleur par `setBackgroundColor`, niveau 8) ; dans le texte d'une ligne, une couleur par `ForegroundCarColorSpan`, **des couleurs standard seulement** (`CarColor.YELLOW`, `GREEN`…) : une couleur à nous (`createCustom`) n'est pas permise dans un texte | **dans l'image seulement** : le texte d'une ligne (`text`, `detailText`) est en couleur système |
| **Les couleurs** | `carColorPrimary`, `carColorSecondary` et leurs variantes sombres (le thème du manifeste), et des couleurs à nous hors du texte ; l'hôte les remplace par les siennes si le contraste n'y est pas (4,5:1) | aucune hors des images (la teinte des boutons est celle du système) |
| **Les sections** | `SectionedItemList` dans un `ListTemplate` (niveau 1, en-tête de texte) ; `SectionedItemTemplate` avec `GridSection` et `RowSection` (niveau 8, bibliothèque 1.7) | `CPListSection` : en-tête, sous-titre, image d'en-tête et bouton (`init(items:header:headerSubtitle:headerImage:headerButton:sectionIndexTitle:)`) |
| **Les onglets** | `TabTemplate` (niveau 6) | `CPTabBarTemplate` (racine seulement ; `maximumTabCount` dépend de l'autorisation) |
| **Les libellés et les noms** | titre de ligne sans couleur ; texte de ligne (2 lignes au plus selon le modèle) ; plusieurs longueurs d'un même texte (`CarText` et ses variantes) : l'hôte prend la plus longue qui tient | `text`, `detailText` ; titres d'une grille en variantes (`titleVariants`) |
| **L'écran d'appel** | **le nom et l'avatar seulement** : le nom de l'appel (`CallAttributesCompat.displayName`, la personne du `CallStyle`) et son icône (l'extension `addCallIconExtension` de Core-Telecom, encore expérimentale, mise à jour pendant l'appel ; l'icône de la personne du `CallStyle`) | l'écran de la voix (`CPVoiceControlTemplate`) : les états (`CPVoiceControlState` : leurs titres en variantes, **leur image, animée ou non**), les boutons d'action (`actionButtons`, iOS 26.4, au plus `maximumActionButtonCount`), une image de fond (`backgroundImage`, **iOS 27**), le bouton de retour et les boutons de la barre |

**Imposé** : le fond, les cartes et les filets, la police, la taille des textes, la barre de la voiture (l'heure, les applis), l'en-tête (l'icône ronde de l'app et un titre sous Android Auto ; la barre de navigation sous CarPlay), le nombre d'éléments (variable selon la voiture), et **tout l'écran d'appel d'Android Auto** sauf le nom et l'avatar (ses boutons : couper le micro, la sortie du son, attente, clavier, raccrocher). Sous Android Auto, le fond reste **noir le jour comme la nuit** : seuls les gris des cartes et l'opacité du texte changent ; c'est pourquoi les rendus de jour et de nuit se ressemblent tant. CarPlay a un vrai clair et un vrai sombre (le sombre par défaut dans la plupart des voitures).

Ce qui en découle pour nous :

- **Pas de `ConversationItem`** : les rangées de conversation sont celles de la messagerie à modèles (catégorie `MESSAGING`), que `docs/CAR.md` exclut (tout en vocal ou rien) ; la catégorie de l'appel liste pour ses apps la liste, la liste à sections, la grille, les onglets et la connexion.
- **La couleur de l'état, deux fois** : dans l'avatar (l'anneau ou la pastille, nos couleurs) et, sous Android Auto, dans le mot (« t'attend » en jaune standard, « travaille » en vert standard). Sous CarPlay, l'avatar seul la porte.
- **CF-2** (qualité des apps d'appel) : pendant un appel, l'app donne **un nom et une icône**. Aujourd'hui, l'appel n'a pas d'icône (`CallStyleNotifier` ne pose que le nom) : la phase 2 la donne.
- **Les niveaux de l'hôte** : `minCarApiLevel` est à 1 aujourd'hui. Une direction qui demande le niveau 6 ou 8 garde un repli (la direction A) pour les voitures plus anciennes, choisi par `carContext.carAppApiLevel`.
- **Les limites** : 12 lignes au plus de notre côté (`docs/CAR.md` § 5.1) ; l'hôte dit la sienne (`ConstraintManager.getContentLimit`, `CPListTemplate.maximumItemCount` et `maximumSectionCount`). Une grille CarPlay montre **8 boutons au plus** (`CPGridTemplate`).
- **Trois écrans de modèle au plus sous CarPlay**, la racine comprise (`docs/CAR.md` § 3.1) : liste puis conversation, deux sur trois, dans toutes les directions.

## Le nom d'un agent

Le nom d'aujourd'hui est celui du worktree (« esc-835-app-mobile-revoir-le-menu-et-la ») : illisible en roulant. Toutes les directions montrent **le titre du ticket raccourci** (« Menu de l'app mobile ») en titre, et la clé et le projet dans le texte (« ESC-835 · Escouade · t'attend »). Le cœur a ces données (le ticket de l'agent) ; il donnera à `car_agents` un nom d'affichage, le titre du ticket et ses variantes plus courtes (le titre coupé au mot, puis la clé), que l'hôte choisit selon la place (`CarText` sous Android Auto, `titleVariants` des grilles CarPlay). Un agent sans ticket garde son nom. L'appel dit le même nom.

## Les avatars (les trois directions partagent la même famille)

- **L'Overseer** : l'orbe teal de son écran dans l'app (`design/overseer/`), l'étincelle du logo dedans.
- **Un chef d'escouade** : la tuile du projet, à sa couleur, avec le chevron d'Escouade et l'initiale du projet (« >E »).
- **Un agent** : un disque sombre (clair sous CarPlay clair) cerclé de la couleur de son projet, avec le numéro de son ticket en JetBrains Mono (835, 12).
- **L'état** : l'ambre (`wait`) avec un point d'exclamation pour « t'attend », le vert (`run`) pour « travaille », rien et l'avatar plus pâle pour « prêt ». Les couleurs sont celles de `DESIGN.md` (`--wait`, `--run`, leurs variantes claires sous CarPlay clair).

## Les directions

- **Aujourd'hui** (`planche-now.png`, pour comparer) : le `ListTemplate` brut, le nom du worktree, « Escouade · travaille », ni image ni couleur ; l'appel avec la silhouette grise d'Android Auto ; CarPlay tel que `docs/CAR.md` § 3.2 le décrit, sans image.
- **A · Le fil** (`planche-a.png`), une liste riche, comme une liste de conversations : un `ListTemplate` à sections (`SectionedItemList`, **niveau 1, toutes les voitures**) : « En tête » (l'Overseer, les chefs), « T'attendent », « Travaillent », « Prêts » ; de grands avatars ronds avec l'**anneau** de l'état ; le mot de l'état en couleur. Sous CarPlay, les mêmes sections (`CPListSection`) et les mêmes avatars. L'appel : l'avatar ; sous CarPlay, ses ondes concentriques en teal tant qu'il écoute.
- **B · Les favoris** (`planche-b.png`), une grille de favoris puis une liste : `SectionedItemTemplate` (**niveau 8**) : une `GridSection` de grands ronds (l'Overseer et les chefs, l'état en pastille `Badge`), puis des `RowSection` (« T'attendent · 2 », « Travaillent », « Prêts »). Sous CarPlay, la première ligne est une rangée d'images rondes (`CPListImageRowItem` avec `…ImageGridElement` ronds, **iOS 26**), puis les sections. Repli sur A pour une voiture sous le niveau 8. L'appel : l'avatar et, sous CarPlay, une barre de son en teal qui bouge avec la voix.
- **C · La mosaïque** (`planche-c.png`), des onglets de grilles : `TabTemplate` (**niveau 6**) de `GridTemplate` (ronds et grandes tailles au **niveau 8**) : « Pour toi » (l'Overseer, les chefs, ceux qui t'attendent) et « Tous ». Sous CarPlay, `CPTabBarTemplate` de deux `CPGridTemplate` (8 au plus chacun ; la pastille rouge de l'onglet par `showsTabBadge`). Des avatars pleins, en dégradé de la couleur du projet. L'appel : l'avatar dans un halo de son projet, et sous iOS 27 le fond de l'écran teinté (`backgroundImage`).

**Recommandée : B.** L'Overseer et les chefs sont ceux qu'on appelle le plus ; en grands ronds en tête, ils se touchent sans viser, et ceux qui t'attendent viennent juste dessous, en liste lisible. A est la plus sûre (toutes les voitures), mais tout y a le même poids. C est la plus spectaculaire, mais un onglet cache des agents, le nom long se coupe sous les ronds, et une grille CarPlay s'arrête à 8.

## Les fichiers

- `maquette.html` : `?d=now|a|b|c&s=aa-list|aa-call|cp-list|cp-call&t=night|day` (Android Auto) ou `t=dark|light` (CarPlay), 1280 × 600. Le gris de l'hôte est une évocation neutre de chaque plateforme (pas une copie). Les couleurs viennent des jetons de l'app, les polices d'Inter et de JetBrains Mono. Les données sont fictives.
- `render.mjs` : `node design/car-2-4/render.mjs` écrit dans `captures/` chaque écran (`<d>-<écran>-<thème>.png`, pixel ratio 1,5) et une planche par direction (`planche-<d>.png`, les huit écrans). Il signale tout texte qui déborde sans points de suspension.

## Les sources (lues le 2026-12-08, documentations officielles seulement)

**Android (developer.android.com, sauf mention)**

- _Build calling experiences for Android Auto_ : https://developer.android.com/training/cars/communication/calling (l'écran d'appel est celui d'Android Auto ; les modèles servent à une liste de contacts, un agenda, un journal)
- _Communication apps_ (design) : https://developer.android.com/design/ui/cars/guides/app-types/communications (pour l'appel : listes ou grilles de contacts ; « The in-call screen is provided by Android Auto with limited customization options » ; modèles : à sections, grille, liste, connexion, onglets)
- _Car app quality_ : https://developer.android.com/docs/quality-guidelines/car-app-quality (CF-1 à CF-3 : « A call name and icon » ; VD-1 : le contraste ; TH-1)
- Couleur et contraste d'Android Auto : https://developers.google.com/cars/design/android-auto/design-system/color (fond noir jour et nuit, 4,5:1, une couleur d'accent avec parcimonie, l'opacité du texte blanc)
- `Row.Builder` : https://developer.android.com/reference/androidx/car/app/model/Row.Builder (`setImage` et ses types, `addText` : `ForegroundCarColorSpan`, `DistanceSpan`, `DurationSpan` seulement ; titre sans couleur)
- `CarColor` : https://developer.android.com/reference/androidx/car/app/model/CarColor (`carColorPrimary`, `carColorSecondary` et leurs variantes sombres ; l'hôte remplace une couleur sans contraste) ; `ForegroundCarColorSpan` : https://developer.android.com/reference/androidx/car/app/model/ForegroundCarColorSpan (couleurs à nous non permises dans un texte, sauf mention) ; `CarIconSpan` : https://developer.android.com/reference/androidx/car/app/model/CarIconSpan
- `ListTemplate.Builder` : https://developer.android.com/reference/androidx/car/app/model/ListTemplate.Builder ; `SectionedItemList` : https://developer.android.com/reference/androidx/car/app/model/SectionedItemList
- `SectionedItemTemplate.Builder` (bibliothèque 1.7) : https://developer.android.com/reference/androidx/car/app/model/SectionedItemTemplate.Builder ; `GridSection` (niveau 8) : https://developer.android.com/reference/androidx/car/app/model/GridSection ; `RowSection` (niveau 8) : https://developer.android.com/reference/androidx/car/app/model/RowSection
- `GridTemplate` et son `Builder` : https://developer.android.com/reference/androidx/car/app/model/GridTemplate (`ITEM_IMAGE_SHAPE_CIRCLE`, `ITEM_SIZE_*`, niveau 8) ; `GridItem.Builder` : https://developer.android.com/reference/androidx/car/app/model/GridItem.Builder (`setImage(image, badge)`, niveau 8) ; `Badge.Builder` : https://developer.android.com/reference/androidx/car/app/model/Badge.Builder
- `TabTemplate` (niveau 6) : https://developer.android.com/reference/androidx/car/app/model/TabTemplate
- `ConversationItem` (messagerie) : https://developer.android.com/reference/androidx/car/app/messaging/model/ConversationItem
- `ConstraintManager` : https://developer.android.com/reference/androidx/car/app/constraints/ConstraintManager
- Core-Telecom : https://developer.android.com/develop/connectivity/telecom/voip-app/telecom (les surfaces distantes ; « Support Call Icons », `addCallIconExtension`, expérimental) ; `CallAttributesCompat` : https://developer.android.com/reference/androidx/core/telecom/CallAttributesCompat

**Apple (developer.apple.com/documentation/carplay, sauf mention)**

- L'autorisation `com.apple.developer.carplay-voice-based-conversation` (iOS 26.4) : https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.developer.carplay-voice-based-conversation ; le _CarPlay Developer Guide_ (modèles permis par catégorie, trois écrans au plus) : https://developer.apple.com/download/files/CarPlay-Developer-Guide.pdf, déjà résumé dans `docs/CAR.md` § 3.1
- `CPListTemplate` : https://developer.apple.com/documentation/carplay/cplisttemplate (`maximumItemCount`, `maximumSectionCount`) ; `CPListSection` : https://developer.apple.com/documentation/carplay/cplistsection ; `CPListItem` : https://developer.apple.com/documentation/carplay/cplistitem (`image`, `detailText`, `accessoryImage`, `maximumImageSize`)
- `CPListImageRowItem` : https://developer.apple.com/documentation/carplay/cplistimagerowitem ; `CPListImageRowItemImageGridElement` (iOS 26) : https://developer.apple.com/documentation/carplay/cplistimagerowitemimagegridelement ; `CPListImageRowItemCondensedElement`, `…CardElement` (iOS 26)
- `CPGridTemplate` (8 boutons au plus) : https://developer.apple.com/documentation/carplay/cpgridtemplate ; `CPGridButton` : https://developer.apple.com/documentation/carplay/cpgridbutton
- `CPTabBarTemplate` : https://developer.apple.com/documentation/carplay/cptabbartemplate (`maximumTabCount` selon l'autorisation)
- `CPVoiceControlTemplate` : https://developer.apple.com/documentation/carplay/cpvoicecontroltemplate ; `CPVoiceControlState` : https://developer.apple.com/documentation/carplay/cpvoicecontrolstate (`image`, `repeats`, `titleVariants` ; `actionButtons` et `maximumActionButtonCount`, iOS 26.4 ; `backgroundImage`, iOS 27)
- `CPImageSet` (clair et sombre) : https://developer.apple.com/documentation/carplay/cpimageset
