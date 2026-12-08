# App mobile, menu et navigation : inventaire

ESC-835. Lu dans le code de `release/2.3` (def68cf99, 2026-12-08) : `apps/mobile/src/App.svelte`, `src/lib/nav.svelte.ts`, chaque composant de `src/components/` et `src/components/pwa/`, et le catalogue `src/lib/i18n/fr/mobile.ts`. Les libellés sont ceux de l'app, en français.

La demande (2026-12-08, sur le Pixel) : « ranger dans "+" les réglages, c'est nul », puis « fais un design sexy comme Escouade ».

## La carte

```
App
├── (aucun espace appairé, app des stores)        → Escouade sur ce téléphone (Pairing)
├── (un espace a révoqué ce téléphone)             → Ce téléphone n'est plus appairé à {nom} (Revoked), au-dessus de tout
├── (PWA /m/, pas encore appairée)                 → Appairer ce téléphone (PwaPairing) ; versions différentes : une phrase
└── La coque
    ├── En-tête : titre de l'onglet + « + » (aria-label « Créer »)
    │   └── sous le titre : puces des espaces (À toi, Agents) ou tête du Kanban (projet ▾, colonnes)
    ├── Bandeaux : PWA hors ligne / sans verrou, espace injoignable ou refusé, arrêt brutal, clone fini
    ├── Onglet : À toi | Agents | Kanban
    └── Barre d'onglets : À toi (pastille ambre du nombre en attente), Agents, Kanban
Au-dessus de la coque
├── Conversation d'un agent (Talk), plein écran
└── Une feuille ou un écran à la fois (nav.sheet)
    ├── create      Le « + » : Créer (3 créations) + Tes espaces + Appairer un espace   ← le problème
    ├── space       L'écran d'un espace (ESC-80) : mode voiture, Retirer cet espace
    │   └── la feuille « Avant d'allumer » (car.asking)
    ├── project     Les projets du Kanban, par espace
    ├── newProject  Nouveau projet (MO-10)
    ├── newAgent    Nouvel agent (MO-10)
    ├── ticket      Nouveau ticket, dicté (MO-11)
    ├── viewer · pdf · file · command   Un rendu, un PDF, un fichier, une commande en plein écran (MO-5)
└── Appairage par-dessus la coque (pairing.open), ouvert par « Appairer un espace » ou « Appairer de nouveau »
```

## Les écrans et les feuilles

| Écran ou feuille | Composant | S'ouvre depuis | Se ferme par | Notes |
|---|---|---|---|---|
| Escouade sur ce téléphone | `Pairing.svelte` | premier lancement, dernier espace retiré | l'appairage réussi | deux étapes, QR ou code + adresse ; téléphone sans verrou : il ne peut pas appairer (M3) |
| Appairer ce téléphone (par-dessus la coque) | `Pairing.svelte` (`overShell`) | « + » › Appairer un espace ; Revoked › Appairer de nouveau | « Retour », Échap, retour du système | même écran, avec un retour |
| Révoqué | `Revoked.svelte` | un espace refuse ce téléphone (jeton révoqué) | « Appairer de nouveau » ou « Retirer {nom} de ce téléphone » | prend tout l'écran ; les autres espaces continuent |
| À toi | `InboxTab.svelte` | onglet par défaut, `#inbox` | — | fil groupé : arrêtés, aujourd'hui, plus tôt, le chef s'en occupe, plus tard, répondu ; une ligne se déplie sur place |
| Agents | `AgentsTab.svelte` | onglet, `#agents` | — | ceux qui attendent d'abord ; une ligne ouvre sa conversation |
| Kanban | `KanbanTab.svelte`, `KanbanHead.svelte` | onglet, `#kanban` | — | le projet montré (feuille `project`) et ses colonnes en segments |
| Conversation | `Talk.svelte` | une ligne, un agent, `#agent/<projet>/<agent>` (notification) | flèche, retour du système | au-dessus des onglets |
| Le « + » | `CreateSheet.svelte` | bouton « + » de l'en-tête, sur les trois onglets | « Fermer », voile, Échap, retour | **mélange** : Nouveau projet, Nouvel agent, Nouveau ticket, puis « Tes espaces » (chaque espace → son écran) et « Appairer un espace » ; dans la PWA, `PwaManage` à la place des espaces |
| L'écran d'un espace | `SpaceScreen.svelte` | « + » › Tes espaces › un espace | « ‹ Créer » (!), Échap, retour → revient au « + » | plaque, nom, état, machine ; « En voiture » › Mode voiture ; « Ce téléphone » › Retirer cet espace |
| Avant d'allumer | dans `SpaceScreen.svelte` | l'interrupteur du mode voiture | « Pas maintenant », voile, Échap, retour | ce que le mode voiture implique, puis « Allumer » |
| Projets du Kanban | `ProjectSheet.svelte` | tête du Kanban | « Fermer », voile, Échap, retour | |
| Nouveau projet · Nouvel agent · Nouveau ticket | `NewProject`, `NewAgent`, `NewTicket` | le « + » | leur retour | écrans de création (MO-10, MO-11) |
| Rendu · PDF · Fichier · Commande | `Viewer`, `PdfSheet`, `FileSheet`, `CommandSheet` | une ligne dépliée | leur fermeture, retour | |

## Le retour (Échap, retour d'Android, retour du navigateur)

`back()` de `nav.svelte.ts`, un pas à la fois : la question du mode voiture → l'écran d'un espace (vers le « + ») → la feuille ouverte → la conversation → la ligne dépliée d'« À toi » → l'onglet « À toi » → l'app sort (Android la met en arrière-plan). Le navigateur passe par son historique (`followHistory`). Échap ferme chaque feuille par son propre `onkeydown`.

## Les états qui changent la navigation

| État | Ce qui change aujourd'hui |
|---|---|
| **Aucun espace** (téléphone appairé à rien) | Seul l'écran « Escouade sur ce téléphone » ; ni onglets ni « + ». |
| **Un seul espace** | Les puces montrent quand même « Partout » et l'espace (deux puces pour la même chose). Le « + » liste un espace. |
| **Plusieurs espaces** | Une puce par espace, défilantes ; « Tes espaces » du « + » en liste. |
| **Espace injoignable** (coupé) | Puce ambre avec l'icône « délié » ; bandeau « {nom} injoignable, nouvel essai dans N s » et « Réessayer » ; l'écran de l'espace dit « Injoignable », sa plaque grisée. Le fil garde ce qu'il a dit en dernier, daté. |
| **Espace qui refuse** (autre version, jeton révoqué) | Version : bandeau « refusé » avec la raison. Révoqué : l'écran `Revoked` prend tout. |
| **« À toi » avec attente** | Pastille ambre sur l'onglet (nombre total), nombre sur chaque puce ; lignes groupées. |
| **« À toi » sans attente** | « Rien ne t'attend » (ou « sur {nom} ») et sa phrase. |
| **Espace en « nombres seuls »** | « {n} en attente sur {nom}. Le détail ne s'affiche pas ici. » |
| **Mode voiture permis** | Sur l'écran de l'espace, l'interrupteur ; sa ligne dans le « + » dit « Mode voiture allumé ». |
| **Mode voiture interdit par la stratégie** (`servers.carMode`, `carDenied`) | Interrupteur grisé et « Interdit par la stratégie de l'espace » ; la note dit pourquoi et nomme `servers.carMode`. Déjà allumé : il peut encore s'éteindre. |
| **PWA `/m/`** (navigateur, un seul serveur) | Pas de voiture, pas d'appairage par QR. Le « + » montre le serveur (« Oublier ce serveur »), les notifications Web Push, « Installer l'app » et « Ce qui reste à l'app des stores ». Bandeaux « Hors ligne » et « pas de verrou d'appareil ». |
| **Thème** | Celui du système, suivi à chaud ; l'app n'a pas de choix à elle. |
| **Plateforme** | Cibles de 44 px sous iOS, 48 sous Android (`--target`), marges sûres. |

## Les réglages du téléphone : ce qui existe, où c'est

| Réglage | Où aujourd'hui | Qui |
|---|---|---|
| La liste des espaces, leur état et leur machine | « + » › Tes espaces | app des stores |
| L'écran d'un espace | « + » › Tes espaces › un espace | app des stores |
| Mode voiture d'un espace | « + » › Tes espaces › un espace › En voiture | app des stores (jamais un navigateur) |
| Retirer un espace (révoque le téléphone) | « + » › Tes espaces › un espace › Ce téléphone | app des stores |
| Appairer un autre poste ou serveur | « + » › Appairer un espace | app des stores |
| Le serveur de la PWA, l'oublier | « + » › Tes espaces | PWA |
| Notifications (Web Push) | « + » › Notifications | PWA |
| Installer l'app, ce qui reste à l'app des stores | « + » | PWA |
| Ce qui viendra : notifications de l'app des stores, voix, thème, langue | — | |

## Ce qui ne va pas

1. **Le « + » fait deux métiers.** Créer (geste fréquent) et régler (geste rare) partagent la même feuille. Les réglages sont invisibles : rien ne dit qu'ils sont derrière un « + ».
2. **Le retour d'un espace dit « ‹ Créer ».** On revient vers une feuille de création depuis un réglage.
3. **Rien ne signale un espace coupé hors des puces et des bandeaux** : l'endroit où on le répare (son écran) n'a pas d'entrée qui le montre.
4. **La PWA cache ses notifications et son installation dans le « + »**, sous les créations.
5. **La feuille du « + » est haute** : avec trois espaces, elle couvre presque tout l'écran.
6. **Un seul espace** : « Partout » et la puce de l'espace disent la même chose.

## Ce que la refonte garde

- Les trois onglets et leur ordre (direction B « le fil », MO-1), les puces, la tête du Kanban.
- L'écran d'un espace et la feuille « Avant d'allumer » (choix a-101, ESC-80), l'API de `car.svelte.ts`.
- Les écrans de création (MO-10, MO-11) et ceux de MO-5.
- Le retour pas à pas, l'Échap, l'historique du navigateur.
- `apps/mobile-plugin` (ESC-733) et la poignée de main de l'API distante (ESC-834) : non touchés.
