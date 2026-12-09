# L'espace Docs vu par un utilisateur lambda

ESC-839, 2026-12-09, sur `release/2.3` (2.3.0-beta.14). L'étude part de la demande de l'utilisateur, le 2026-12-09 à 7 h :
« je le trouve pas pratique, fouillis, et pas très utile au final ». Elle s'appuie sur quatre sources :

- un essai réel, dans une instance isolée ;
- le code ;
- l'usage du dépôt d'Escouade lui-même ;
- les outils comparables.

Les directions qui en découlent sont dans [PROPOSITIONS.md](PROPOSITIONS.md).

## En bref

- **Docs mêle deux choses.**
  - La première est une **référence du produit tenue par les agents** : la spec, 138 pages et 436 855 mots. Elle sert aux agents (1 405 lectures, 1 372 recherches).
  - La seconde est un **espace pour l'humain** : discussions, Planifier, documents, synchronisation, comparaison au code. Il ne sert pas : 0 document, 0 `share_docs`, 0 décision née d'une discussion, 102 pages sur 138 jamais comparées.
- **Pas pratique.** Aucun champ de recherche dans l'écran, ni dans la spec ni dans le registre des 474 décisions.
  - Retrouver la décision n° 5 : **75 écrans** de défilement, 2 min 46 estimées.
  - Chercher les décisions sur la voiture : **impossible**, le seul filtre est l'état.
  - Une phrase de « L'API distante » : 9 écrans, dans une page de 7 316 mots.
  - « Demander à la spec », le seul moyen de chercher, lance un agent.
- **La première rencontre déroute.**
  - Aucune phrase ne dit à quoi sert Docs.
  - Avec les réglages par défaut, une discussion ne propose rien et ne dit pas pourquoi : les outils des agents sont coupés.
  - L'import d'une spec disparaît dès la première page écrite.
- **Fouillis.**
  - Trois verbes pour un geste : verser, partager, synchroniser.
  - « à partager » à quatre endroits.
  - Les discussions comptées parmi les agents.
  - Planifier dit « sans les lancer » et un ticket part en test.
  - Les décisions doublent « À toi », Planifier double le chef d'escouade, « Ce qui a bougé » double l'onglet des changements d'un ticket.
- **Utile à qui.** Aux agents, la spec comme référence. À l'utilisateur, **ses vrais choix** : une poignée, ceux qu'il a tranchés dans « À toi », noyés parmi 474 notes de tickets acceptées d'office.
- **La coupure du 28 novembre** n'a été pesée que trois secondes, et rien de visible n'a manqué depuis.
- **Recommandation : direction B**, « fondu dans le travail » (6 tickets, environ 11 h d'agent, détail dans [PROPOSITIONS.md](PROPOSITIONS.md)).
  - La spec reste aux agents, courte et cherchable.
  - Ce qu'un ticket change se lit dans le ticket.
  - Les vrais choix vivent dans « À toi ».
  - L'espace à part disparaît.

## Comment

- **L'instance isolée.** C'est la vraie app de debug (`npx tauri build --debug --no-bundle` de ce worktree), lancée par la
  fixture des e2e (`tests/e2e/fixture.ts`) :
  - son dossier de données est jetable, sous `D:\escouade-tmp\esc839-essai` (`ESCOUADE_DATA_DIR`) ;
  - sa fenêtre est cachée (`ESCOUADE_HIDDEN_WINDOW=1`) ;
  - Docs n'est allumé que dans les réglages de ce dossier (`features.docs = true`) ;
  - le harness est le faux `claude` des tests, donc aucun appel d'API : l'agent rédacteur et le planificateur répondent ce que la fixture leur fait dire.

  L'app de l'utilisateur et son `~/.escouade` n'ont pas été touchés. Le script et sa config sont dans [`essai/`](essai/).
  Pour le rejouer :

  ```
  ESCOUADE_E2E_ROOT=D:\escouade-tmp\esc839-essai npx playwright test -c design/docs-etude-2-3/essai/playwright.config.ts
  ```

- **Deux projets.**
  - **A** est un dépôt neuf avec un fichier de code et un remote nu : la première rencontre. Un second dépôt, `portail`, apporte un `docs/SPEC.md` à importer.
  - **B** est un clone jetable d'Escouade (`release/2.3`, 400 commits) : 138 pages de spec, 474 décisions, l'usage au quotidien.
- **Ce qui est mesuré.** Pour chaque tâche, on compte les gestes qu'un humain ferait : clics, caractères tapés, raccourcis,
  écrans à faire défiler jusqu'à ce qu'il cherche, mots à lire. On en tire un temps estimé par le modèle KLM de
  Card, Moran et Newell [1] :
  - préparation 1,35 s, pointage 1,1 s, clic 0,2 s, frappe 0,28 s ;
  - un écran défilé et parcouru des yeux : 1,5 s (notre hypothèse) ;
  - lecture à 230 mots par minute ;
  - plus le temps où l'app fait attendre, mesuré.

  Les mesures brutes sont dans [`essai/mesures.json`](essai/mesures.json) et les captures dans [`captures/`](captures/),
  en sombre, et en clair pour les écrans clés.
- **L'usage réel** a trois sources, lues sans rien modifier :
  - les fichiers du dépôt (`.escouade/spec`, `.escouade/decisions`) et leur historique git ;
  - les appels d'outils des agents dans les 497 transcripts de Claude Code de ce projet, du 2026-10-15 au 2026-12-09, comptés par nom d'outil. Seul le compte principal est compté : c'est un minimum ;
  - le journal de l'utilisateur sur la coupure, déjà noté dans la mémoire du chef.

## L'essai, tâche par tâche

Temps estimé par le KLM. Le temps « mur » est celui du script, qui ne lit pas : il dit seulement ce que l'app fait
attendre. Captures en sombre ; celles marquées ◐ existent aussi en clair (`-clair.png`).

### A — un projet neuf et vide

| Tâche | Gestes | Estimé | Mur | Abouti | Captures |
|---|---|---:|---:|---|---|
| T1. Comprendre à quoi sert Docs | 4 clics, 142 mots | 48 s | 3 s | oui, sans réponse | [A1-docs-premier-regard](captures/A1-docs-premier-regard.png) ◐, [A1-documents-vides](captures/A1-documents-vides.png) ◐, [A1-infobulle-nouvelle-discussion](captures/A1-infobulle-nouvelle-discussion.png) |
| T4a. Écrire une première page à la main | 7 clics, 171 caractères | 67 s | 2 s | oui | [A4-nouvelle-page](captures/A4-nouvelle-page.png), [A4-page-en-edition](captures/A4-page-en-edition.png), [A4-page-ecrite](captures/A4-page-ecrite.png) ◐ |
| T4b. Importer un cahier des charges après cette page | 1 clic | 3 s | 1 s | **non** | [A4b-import-introuvable](captures/A4b-import-introuvable.png) |
| T5a. Ouvrir une discussion, réglages par défaut | 3 clics, 41 caractères, 30 s d'attente | 82 s | 31 s | **non** | [A5-nouvelle-discussion](captures/A5-nouvelle-discussion.png) ◐, [A5-discussion-sans-outils](captures/A5-discussion-sans-outils.png) ◐ |
| T5b. Allumer les outils des agents, rouvrir une discussion, verser | 9 clics, 49 caractères | 52 s | 3 s | oui | [A5-reglage-piloter-escouade](captures/A5-reglage-piloter-escouade.png), [A5-discussion-propositions](captures/A5-discussion-propositions.png) ◐, [A5-verse](captures/A5-verse.png) |
| T6. Planifier les tickets des changements | 4 clics | 22 s | 3 s | oui | [A6-a-planifier](captures/A6-a-planifier.png) ◐, [A6-planifie](captures/A6-planifie.png) ◐, [A6-kanban](captures/A6-kanban.png) |
| T3a. Lire et accepter la décision proposée | 2 clics, 49 mots | 18 s | 1 s | oui | [A3-decision-proposee](captures/A3-decision-proposee.png) ◐, [A3-decision-acceptee](captures/A3-decision-acceptee.png) |
| T8a. Voir ce qui a changé dans la spec | 1 clic | 6 s | 0,4 s | oui | [A8-ce-qui-a-bouge](captures/A8-ce-qui-a-bouge.png) |
| T7. Partager avec l'équipe (remote nu) | 1 clic | 5 s | 2 s | oui | [A7-a-partager](captures/A7-a-partager.png) ◐, [A7-partage](captures/A7-partage.png) |
| T4c. Importer la spec d'un autre dépôt (`portail`, `docs/SPEC.md`) | 3 clics, 119 mots | 40 s | 2 s | oui | [A4c-spec-trouvee](captures/A4c-spec-trouvee.png), [A4c-decoupage](captures/A4c-decoupage.png) ◐, [A4c-importee](captures/A4c-importee.png) ◐ |
| **Total** | **35 clics, 261 caractères** | **5 min 43** | | **8 sur 10** | |

Le message « Échec : ENOENT … `--output-format` » de la capture A5-discussion-sans-outils vient du faux `claude` des
tests, pas du produit. Le constat tient sans lui : il n'y a aucune proposition, et rien à l'écran ne dit que l'agent n'a
pas d'outils.

### B — un clone d'Escouade

| Tâche | Gestes | Estimé | Mur | Abouti | Captures |
|---|---|---:|---:|---|---|
| T1. Comprendre ce que contient Docs | 1 clic, 2 écrans, 771 mots | 3 min 28 | 4 s | oui | [B1-carte-des-sujets](captures/B1-carte-des-sujets.png) ◐, [B1-carte-bas](captures/B1-carte-bas.png) |
| T2. Trouver la durée d'une session de l'API distante | 2 clics, **9 écrans** | 26 s | 3 s | oui | [B2-sujet-ouvert](captures/B2-sujet-ouvert.png), [B2-page-api-distante](captures/B2-page-api-distante.png) ◐, [B2-phrase-trouvee](captures/B2-phrase-trouvee.png) |
| T2b. Chercher par « Demander à la spec » | 1 clic, 126 mots | 36 s | 0,4 s | oui, par un agent | [B2b-demander-a-la-spec](captures/B2b-demander-a-la-spec.png) |
| T3. Retrouver la décision n° 5 (les vecteurs retirés de l'index du code) | 2 clics, **75 écrans**, 185 mots | **2 min 46** | 2 s | oui | [B3-registre](captures/B3-registre.png) ◐, [B3-decision-5](captures/B3-decision-5.png) ◐ |
| T3b. Chercher les décisions qui parlent de la voiture | 1 clic | 3 s | 0,4 s | **non** | [B3b-filtre-par-etat](captures/B3b-filtre-par-etat.png) |
| T8. Voir ce que le ticket ESC-733 a changé | 2 clics, 2 écrans, 337 mots | 1 min 36 | 1 s | oui, par sa décision | [B8-decision-esc-733](captures/B8-decision-esc-733.png) ◐, [B8-ce-qui-a-bouge](captures/B8-ce-qui-a-bouge.png) |
| T9. Chercher dans les documents | 1 clic, 40 mots | 13 s | 1 s | oui, vide | [B9-documents](captures/B9-documents.png) ◐ |
| T10. Lire l'état du partage | 1 clic, 4 mots | 4 s | 0,4 s | oui | [B10-synchronisation](captures/B10-synchronisation.png) |
| **Total** | **11 clics, 88 écrans** | **9 min 12** | | **7 sur 8** | |

Ce que l'essai a relevé en plus des chiffres :

- **B-T1.** La carte montre 15 sujets aux titres de deux sortes. Les uns sont de vrais titres (« Harness », « Fenêtre »),
  les autres des noms de dossier (« a-distance », « plugins », « serveur-equipe », « store »). Elle fait 2,3 écrans,
  l'arbre 3,9 écrans pour 67 pages visibles. En tête : « 123 pages à jour · 22 écarts avec le code · 2 brouillons ».
- **B-T2.** Le registre s'affiche en 161 ms, et la page de spec aussi vite. Ce n'est pas la vitesse qui manque, c'est la
  recherche.
- **B-T8.** La décision du ticket ESC-733 dans le registre (n° 389, « Installer un harness sur la machine de l'espace… »)
  dit ce qui a changé dans la spec. On ne la trouve qu'en lisant « Ticket ESC-733 » sous les titres. Le panneau
  « Ce qui a bougé » ne donne que trois lignes, « l'utilisateur a modifié a-distance · il y a 25 min », sans ticket ni contenu.
- Le nom de l'utilisateur (« acceptée le 30/10 par … ») est remplacé par « l'utilisateur » dans les captures. Le script le
  lit par `git config` au moment de la capture : il n'est écrit nulle part dans le dépôt.

## L'usage réel dans ce dépôt

### Ce qu'il y a

| | Nombre | Taille | D'où ça vient |
|---|---|---|---|
| Pages de spec (`.escouade/spec`) | 138, en 15 sujets | **436 855 mots**, 3 166 mots par page en moyenne, 7 377 pour « L'API distante » | écrites par les agents de tickets (`write_spec_page`) |
| Décisions (`.escouade/decisions`) | 474 en 6 semaines, environ 11 par jour | 390 mots en moyenne | **100 % d'origine « ticket »**, 0 de brainstorm ni de discussion |
| États des décisions | 429 acceptées, 42 proposées, 3 remplacées | | 432 acceptées par l'utilisateur, **d'office à la validation du ticket** |
| Documents (`.escouade/documents`) | **0** | | |

Pour comparer, la spec fait trente heures de lecture à 230 mots par minute : c'est plus que le CHANGELOG (1 592
lignes), les 64 pages de la doc du site et les 52 documents de conception de `docs/` réunis.

### Qui lit, qui écrit

Les appels d'outils de Docs par les agents, dans les transcripts du compte principal :

| Outil | Appels | | Outil | Appels |
|---|---:|---|---|---:|
| `write_spec_page` | **1 860** | | `read_spec_page` | 1 405 |
| `search_spec` | 1 372 | | `get_spec_tree` | 328 |
| `propose_decision` | **1 327** | | `read_decision` | **382** |
| `list_decisions` | 432 | | `replace_decision` | 9 |
| `search_documents` | 214 | | `read_document` | 12 |
| `add_document`, `list_documents`, `share_docs` | **0** | | `get_docs_to_share` | 1 |
| *pour comparer :* `read_memory` | 2 707 | | `search_memory` | 2 806 |

Quatre choses ressortent de ces chiffres.

- **La spec s'écrit plus qu'elle ne se lit** : 1 860 écritures pour 1 405 lectures de pages. Les recherches (1 372)
  montrent pourtant que les agents s'en servent comme d'une référence.
- **Les décisions s'écrivent et ne se relisent presque pas** : 1 327 propositions pour 382 lectures. Chaque ticket en
  laisse une parce que la consigne l'exige (`board::spec_rule` : « laisse une décision qui dit ce qui a changé et
  pourquoi »). Ce sont des notes de version, pas des décisions au sens des ADR : 3 seulement ont été remplacées.
- **Les Documents, la synchronisation, les discussions et Planifier ne servent pas** dans le projet le plus actif
  d'Escouade :
  - aucun document déposé ;
  - aucun `share_docs` : la spec part avec le code, dans le commit du ticket ;
  - aucune décision venue d'une discussion ;
  - les tickets sont faits par le chef d'escouade (`create_ticket`, 1 034 appels), pas par Planifier.
- **La mémoire partagée est l'outil de connaissance qui marche** : 2 707 lectures et 2 806 recherches, plus que toute la
  spec. Elle a pourtant le format le plus pauvre, une note courte par fait.

### Pourquoi il a été coupé, et ce que ça dit

D'après le journal de l'app (relevé le 2026-12-07 dans la mémoire du chef d'escouade), l'utilisateur a éteint Docs le 2026-11-28 à 23 h 39, dans l'assistant des parties, **trois
secondes** après avoir allumé l'éditeur. Il l'a confirmé le 2026-12-07 : « on laisse docs coupé ». Le geste n'a pas été
pesé, et c'est le signal : **la partie ne lui servait à rien de visible**. Les agents se sont passés des outils de spec
à partir de la bêta 10 (2026-12-07). Depuis :

- aucune décision n'est née : ESC-733, ESC-834 et ESC-835 n'en ont pas ;
- les tickets ont continué à sortir au même rythme : 211 commits du 1er au 9 décembre.

Rien ne mesure si leur qualité a baissé. Rien ne montre non plus qu'elle ait baissé.

## Ce qui est pratique

- **Importer une spec qui existe** (A-T4c) : 3 clics, 40 s. Escouade trouve `docs/SPEC.md` et montre la découpe en
  sujets et en pages avant d'écrire. C'est le meilleur moment de l'essai.
- **Écrire une page** (A-T4a) : la nouvelle page s'ouvre en édition, elle est rangée dans son sujet et marquée « à partager ».
- **Lire et accepter une décision** (A-T3a) : 2 clics, 18 s. La fiche est nette :
  - contexte, décision et conséquences ;
  - ce qui a changé dans la spec (« Relances +2 −0 ») ;
  - un lien vers la discussion dont elle vient.
- **La carte des sujets** (B-T1) dit pour chacun son état face au code (« À jour », « 6 écarts »), ses pages, ses
  tickets et ses décisions. On voit d'un coup où en est la spec.
- **Le lien entre décision, ticket et spec.** Une décision nomme son ticket et les pages qu'elle a changées. Et
  `Ticket ESC-733` sous un titre permet de remonter du ticket à ce qu'il a changé (B-T8).
- **Partager** (A-T7) : 1 clic. Le remote reçoit un commit au message clair, « Docs : 2 pages de la spec, 1 décision ».
- **La vitesse** : 474 décisions en 161 ms, et une page de 7 316 mots aussitôt.
- **Planifier** (A-T6) : 4 clics, 22 s, pour des tickets écrits d'après les pages changées. Le geste est bon, mais il
  n'a pas de public (voir plus bas).

## Ce qui ne l'est pas

1. **On ne peut pas chercher.** C'est le défaut qui coûte le plus.
   - Il n'y a de champ de recherche ni dans la spec, ni dans le registre des décisions. Les documents n'en ont pas tant qu'ils sont vides.
   - Une phrase de la spec, c'est 9 écrans (B-T2). La décision n° 5, c'est 75 écrans et 2 min 46 (B-T3), dans un registre haut de 68 écrans.
   - Les décisions sur la voiture, c'est impossible (B-T3b) : 3 titres en parlent, à trouver à l'œil parmi 474.
   - Le seul recours, « Demander à la spec » (B-T2b), lance un agent : un harness, un modèle, des tokens, pour ce qu'un `Ctrl+F` ferait.

   La recherche existe pourtant, mais pour les agents : `search_spec` a servi 1 372 fois.
2. **Les pages sont trop longues pour un humain.** 3 166 mots en moyenne, soit 14 minutes de lecture. « L'API
   distante » en fait 7 316, soit 32 minutes. Ce sont des pages écrites par des agents pour des agents, avec le
   détail de chaque cas limite. Personne ne les lit d'un bout à l'autre ; l'utilisateur, lui, ne les ouvre plus.
3. **Rien ne dit à quoi sert Docs** (A-T1). L'écran vide parle de « .escouade/spec de la branche des docs » et offre
   deux boutons. Ni le pourquoi, ni le pour qui, ni ce que les agents en font ne sont dits
   ([A1-docs-premier-regard](captures/A1-docs-premier-regard.png)).
4. **La discussion par défaut ne fait rien, en silence** (A-T5a). Le réglage « Les agents peuvent piloter Escouade »
   est éteint par défaut (`mcp_enabled`, `crates/escouade-model/src/model.rs:130`).
   - L'agent rédacteur est alors lancé avec `--disallowedTools mcp__escouade` (`src-tauri/src/engine/claude/mcp.rs`). Il ne peut rien proposer.
   - Le panneau reste sur « Rien pour l'instant » : 82 s perdues.
   - Il faut savoir aller dans Réglages › Agents (9 clics de plus, A-T5b) ; rien ne l'indique.
5. **L'import disparaît dès qu'il y a une page** (A-T4b). Il n'est offert que dans l'état vide
   (`SpecSpace.svelte`, l. 191). Qui a écrit une page d'essai avant d'importer son cahier des charges ne le retrouve
   plus nulle part ([A4b-import-introuvable](captures/A4b-import-introuvable.png)).
6. **Une décision proposée a un nom de dossier pour numéro** : « RELANCES-PAR-E-MAIL-SEULEMENT · PROPOSÉE ·
   NUMÉROTÉE À SON ACCEPTATION » ([A3-decision-proposee](captures/A3-decision-proposee.png)).
7. **Les titres des sujets mêlent noms de dossier et vrais titres** : « a-distance » à côté de « Fenêtre » (B-T1).
8. **Des textes sont restés en arrière du produit.**
   - L'infobulle de Planifier dit que l'agent lit « le code par l'index » : l'index du code a été retiré (ESC-296).
   - Celle de « Verser » renvoie à un bouton « Partager », qui s'appelle « Synchroniser » à l'écran (`src/lib/i18n/fr/docs.ts`, l. 48 et 79).

## Ce qui fait fouillis

**Trop de mots pour un même geste.**
- *Verser* écrit sur le disque, *Synchroniser* envoie, et l'infobulle dit *Partager*. Après A-T5b, le toast dit
  « Versé dans la spec : 1 page. Pas encore partagé ». Il faut deux gestes pour que l'équipe voie un changement, et
  trois mots pour les nommer.
- « à partager » s'affiche à quatre endroits pour la même chose ([A6-planifie](captures/A6-planifie.png)) :
  - le badge de l'onglet Docs ;
  - la tête « 3 à partager » ;
  - les marques de l'arbre ;
  - le toast.
- *Discussion* et *Brainstorm*, « branche des docs », « écart », « Comparer au code » : c'est le vocabulaire du code
  montré tel quel.

**Des morceaux qui en doublent d'autres.**

| Dans Docs | Ce qui le fait déjà | Constat |
|---|---|---|
| Décisions | « À toi » (les vrais choix : a-56 sur la voiture, a-78 sur CarPlay…) et le CHANGELOG | 432 décisions acceptées d'office à la validation d'un ticket. Les choix de l'utilisateur passent par « À toi » et n'y figurent pas comme tels. |
| Discussions | la conversation avec le chef d'escouade | 0 décision née d'une discussion |
| Planifier | le chef d'escouade, qui écrit les tickets (1 034 `create_ticket`) | Planifier écrit les tickets d'après la spec, le chef d'après la conversation : deux chemins pour un même résultat |
| Documents | les pièces jointes des tickets et de « À toi », la mémoire partagée | 0 document |
| « Ce qui a bougé » | l'historique git, l'onglet des changements d'un ticket | trois lignes sans ticket ni contenu (B-T8) |

**Des surprises dans le parcours.**
- Les discussions comptent parmi les agents : l'onglet « Agents » passe à 3. Une ancienne discussion reste
  « En pause » sans fin dans la barre latérale.
- La vue d'une discussion empile deux têtes : celle de la discussion, puis celle de l'agent, avec son contexte et son
  coût ([A5-discussion-propositions](captures/A5-discussion-propositions.png)).
- **Planifier ne fait pas ce qu'il dit.** Il dit « crée les tickets… sans les lancer ». Pourtant DEM-1 est passé
  « À tester » (« 1 lancé sur 2 ») : le pilote auto l'a pris aussitôt ([A6-planifie](captures/A6-planifie.png)). Le
  compteur de « À toi » est monté à 3.
- Planifier est offert dès une seule page écrite à la main.
- Sur un projet vide, l'état vide affiche déjà « main à jour · Synchroniser ».
- L'import propose deux fois la même spec : `docs/SPEC.md` et le dossier `docs` qui le contient
  ([A4c-spec-trouvee](captures/A4c-spec-trouvee.png)).
- Un toast du projet précédent (« 3 changements des docs partagés ») s'affiche sur le projet qu'on vient d'ouvrir.
- `Ctrl+B` ouvre une nouvelle discussion, alors que c'est le gras dans l'éditeur de page.

## Ce qui est utile, et à qui

| Morceau | Pour l'utilisateur | Pour les agents | Preuve |
|---|---|---|---|
| La spec en pages (`.escouade/spec`) | **peu** : trop longue pour être lue (30 h), aucune recherche dans l'écran | **oui**, comme référence du produit | 1 405 lectures, 1 372 recherches |
| Sa mise à jour par les agents | indirectement : la spec suit le code | oui : c'est elle qui la tient | 1 860 écritures, 600 commits de spec |
| Les décisions | **oui pour ses vrais choix** (ceux de « À toi »), noyés dans 474 notes de tickets | peu | 382 lectures pour 1 327 écritures |
| Les documents | non | non | 0 document, 12 lectures |
| Les discussions (Discussion et Brainstorm) | possible en théorie, jamais en pratique | non | 0 décision née d'une discussion |
| Planifier | non : le chef d'escouade fait les tickets | non | 1 034 `create_ticket` du chef |
| La comparaison au code (« écarts ») | lisible, mais coûteuse (un agent par page) et vite périmée | non | 36 pages sur 138 comparées (32 fin octobre, 4 en décembre), 102 jamais ; 13 pages portent encore des écarts |
| La branche des docs et « Synchroniser » | non : la spec part avec le code | non | 0 `share_docs` |
| L'index du code | **n'existe plus** (retiré par ESC-296) ; sa page de spec le dit | — | `index_search` 29 appels, avant le retrait |
| La recherche par le sens | pour les documents, qui sont vides | `search_documents` ne trouve rien | 214 recherches sans document |
| Les docs d'équipe | pour une équipe qui partage sa spec sur le serveur ; aucune n'en a encore | — | serveur d'équipe en bêta |
| L'import de spec | **oui, à la première rencontre** | — | essai A-T4c |

## Ce qui ne sert pas

- **Les documents.** Aucun n'a été déposé, et `add_document` n'a jamais été appelé. Les agents ont pourtant lancé 214
  `search_documents`, une recherche par le sens sur un espace vide.
- **La branche des docs et « Synchroniser ».** `share_docs` n'a jamais été appelé : la spec part avec le code, dans le
  commit du ticket. La branche à part sert l'équipe qui partagerait sa spec sans son code, et cette équipe n'existe pas
  encore.
- **La comparaison au code.** 102 pages sur 138 n'ont jamais été comparées ; la dernière comparaison de masse date de
  fin octobre. Les 22 « écarts » de la carte datent pour la plupart de cinq semaines, et chaque comparaison coûte un agent par page.
- **Les discussions et Planifier**, tels qu'ils sont : 0 décision issue d'une discussion, et les tickets de ce dépôt
  viennent du chef d'escouade (1 034 `create_ticket`).
- **La page de l'index du code**, qui décrit un outil retiré, et l'infobulle de Planifier qui s'y réfère encore.
- **Les 474 décisions au sens de « décision ».** Une par ticket, acceptées d'office, ce sont des notes de version. Elles
  doublent le message du commit et le CHANGELOG. Les rares vrais choix (le remplacement, 3 fois) s'y perdent.

## Ce que font les autres

- **Les ADR** (Michael Nygard, 2011 [2], et la variante MADR [3]) : un fichier court par décision *qui compte* (contexte,
  décision, conséquences), dans le dépôt, à côté du code. Escouade a pris le format mais pas la règle de sélection : chez
  Nygard, on n'écrit un ADR que pour un choix d'architecture significatif. Une décision par ticket, c'est un journal de
  changements.
- **Kiro** [4] (AWS) range une spec par fonctionnalité en trois fichiers : `requirements.md`, `design.md` et `tasks.md`.
  Les deux premiers se valident par un humain avant le code. Ses *steering files* (`.kiro/steering/`) sont le contexte
  durable du projet, courts et écrits pour l'agent. La spec y est un point de passage avant le travail ; ce n'est pas un
  wiki qu'on tient en parallèle.
- **GitHub Spec Kit** [5] (`/speckit.specify`, `plan`, `tasks`, et une `constitution`) suit la même idée : la spec mène
  au plan, puis aux tâches, et elle vit dans le dépôt.
- **Les fichiers d'instructions des harness** :
  - **AGENTS.md** [6] est un Markdown libre à la racine, lu par Codex, Cursor, Copilot, Jules et d'autres ;
  - **CLAUDE.md** [7] fait de même pour Claude Code ;
  - Cursor ajoute ses **règles** et ses **mémoires** [8].

  Tous trois sont **courts**, **lus à chaque session** et **écrits pour l'agent**. La mémoire partagée d'Escouade est de cette famille, et c'est elle que les agents lisent le plus.
- **Linear** [9] met ses documents *dans* les projets et les tickets, pas dans un espace à part. Le 2026-12-03, il les a
  ouverts aux agents par MCP [10]. Le document y est un attribut du travail, pas une destination.
- **Notion** et **Confluence** sont l'exemple du wiki à part, tenu à côté du travail. Docs en a pris la forme (une carte des sujets, un arbre de pages, l'esprit « Confluence » écrit dans le code) sans en
  avoir le lecteur.

Ce que ces outils ont en commun, et que Docs n'a pas :

- **ce qu'on montre à l'humain est court** : une spec par fonctionnalité, un ADR par choix qui compte ;
- **le détail vit près du travail**, dans le ticket ou la tâche ;
- **ce qu'on donne à l'agent est court lui aussi**, lu à chaque session.

Docs donne aux agents une référence longue qu'ils cherchent, et à l'humain un espace à part qu'il n'ouvre pas.

## Sources

1. Card, Moran et Newell, *The Keystroke-Level Model for User Performance Time with Interactive Systems*, CACM 23(7),
   1980. Résumé et valeurs : https://en.wikipedia.org/wiki/Keystroke-level_model
2. Michael Nygard, *Documenting Architecture Decisions*, 2011, présenté par Martin Fowler :
   https://www.martinfowler.com/bliki/ArchitectureDecisionRecord.html
3. MADR, *Markdown Any Decision Records* : https://adr.github.io/madr/
4. Kiro, *Specs* : https://kiro.dev/docs/specs/
5. GitHub Spec Kit : https://github.github.com/spec-kit/
6. AGENTS.md : https://agents.md/
7. Claude Code, *Manage Claude's memory* : https://code.claude.com/docs/en/memory
8. Cursor, *Rules* et *Memories* : https://cursor.com/docs/context/rules, https://cursor.com/docs/context/memories
9. Linear, *Project documents* : https://linear.app/docs/project-documents
10. Linear, changelog du 2026-12-03, *Linear documents* : https://linear.app/changelog/2026-12-03-linear-documents

Dans le dépôt :

- **la consigne des agents** : `board::spec_rule` (`src-tauri/src/board.rs:1501`) ;
- **le réglage des outils des agents** : `crates/escouade-model/src/model.rs:130` ; son effet, `src-tauri/src/engine/claude/mcp.rs` ;
- **l'espace de la spec** : `src/components/docs/SpecSpace.svelte` ; ses textes, `src/lib/i18n/fr/docs.ts` ;
- **le contenu** : `.escouade/spec`, `.escouade/decisions`, et leur historique `git log -- .escouade/`.
