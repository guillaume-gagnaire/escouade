# L'espace Docs : quatre directions

ESC-839, 2026-12-09. Elles partent du diagnostic de [RETOUR.md](RETOUR.md). Les voici de la plus légère à la plus radicale :
**A** retouche, **B** fondre dans le travail, **C** refondre en « Produit », **D** retirer. Chacune est montrée sur un aperçu
en sombre et en clair, à 1440 × 900, dans la langue visuelle de l'app. Les aperçus sont dans [`apercus/`](apercus/), leur
source dans [`maquette.html`](maquette.html), et `node design/docs-etude-2-3/render.mjs` les refait.

Les coûts sont comptés en tickets et en heures d'agent, au rythme d'Escouade : jusqu'à six agents en parallèle, un
ticket moyen d'Opus médium faisant 1 h à 2 h de travail (temps d'horloge entre parenthèses). Ce qui attend l'utilisateur
est compté à part.

**Ce que les quatre gardent** : les fichiers `.escouade/spec/` et `.escouade/decisions/` existants restent dans le dépôt,
lisibles en Markdown, et aucune direction ne les efface. Une version d'Escouade d'avant continue de les lire. Le
[serveur d'équipe](../../.escouade/spec/serveur-equipe/docs-equipe.md) est la seule pièce qui touche des données hors du
dépôt : les docs d'un projet d'équipe y sont chiffrées.

---

## A. Docs rangé (retouche)

![A, sombre](apercus/a-docs-range.png)
![A, clair](apercus/a-docs-range-clair.png)

**L'idée** : garder la partie telle qu'elle est conçue et retirer les frictions vues à l'essai. Le reproche « pas pratique,
fouillis » est traité ; le reproche « pas très utile » ne l'est pas.

- **Ce qui reste** : les trois espaces, les discussions, Planifier, l'import, la synchronisation, les docs d'équipe, tous les outils MCP.
- **Ce qui part** : le double vocabulaire (Discussion et Brainstorm, Verser, Partager et Synchroniser, « Comparer au code » et « écart » dans trois endroits), le badge de l'onglet en double de la tête de l'espace.
- **Ce qui change pour l'utilisateur** :
  - un **champ de recherche** sur la spec et les décisions, local et sans agent. Le cœur a déjà `search_spec` ; ce champ remplace les 9 écrans de défilement de l'essai B-T2 ;
  - le **registre des décisions** se cherche par mot et se filtre par sujet ou par ticket, plus seulement par état. Retrouver la n° 5 demande aujourd'hui 75 écrans de défilement (B-T3) ;
  - « **Discuter de la spec** » (un seul agent) et « **Faire les tickets** » (pour Planifier) ;
  - **l'import** reste dans le menu de la spec, même quand une page existe déjà (introuvable à l'essai A-T4b) ;
  - un **état vide** qui dit en deux phrases à quoi sert Docs, et pour qui.
- **Ce qui change pour les agents** : rien.
- **Coût** : 4 tickets, environ 5 h d'agent (1 h 30 d'horloge) : la recherche, le registre, le vocabulaire et l'état vide, le partage en un seul endroit (avec la page du site et la spec).
- **Risques** : faibles. Aucun format de fichier ne change. Les e2e de Docs (12 fichiers) sont à relire pour les textes. **Le risque principal** est de polir une partie que personne n'ouvre : Docs est coupé depuis le 2026-11-28, et l'utilisateur l'a confirmé le 2026-12-07.

---

## B. Fondu dans le travail (recommandée)

![B, sombre](apercus/b-fondu-dans-le-travail.png)
![B, clair](apercus/b-fondu-dans-le-travail-clair.png)

**L'idée** : il n'y a plus d'onglet Docs. Ce qui servait vraiment va là où l'on est déjà :

- **le pourquoi d'un changement** va dans son ticket : la réponse de « À toi » qui l'a tranché et ce que l'agent dit avoir fait ;
- **la spec** se relit dans le diff du ticket, comme du code ;
- **la recherche** passe par Ctrl K, avec le reste.

La spec reste un dossier de Markdown du dépôt, tenu par les agents.

- **Ce qui reste** :
  - `.escouade/spec/` : les agents la lisent et la tiennent à jour quand leur ticket change le comportement du produit ;
  - les outils MCP `search_spec`, `read_spec_page` et `write_spec_page`, ou la lecture directe des fichiers (à trancher au premier ticket) ;
  - la recherche, dans Ctrl K ;
  - les 474 décisions existantes, en archive lisible dans le dépôt.
- **Ce qui part** :
  - l'onglet et ses trois espaces ;
  - les discussions : un agent ordinaire fait la même chose, sans rôle à part ;
  - Planifier : le chef d'escouade et `create_ticket` font les tickets ;
  - les Documents : les pièces jointes des tickets, des agents et de « À toi » existent déjà ;
  - la branche des docs et « Synchroniser » : la spec part avec le code, dans le commit du ticket ;
  - la comparaison au code en un clic ;
  - **la décision obligatoire à chaque ticket** (`spec_rule`).
- **Ce qui change pour l'utilisateur** :
  - un endroit de moins à visiter ;
  - le pourquoi d'un ticket se lit à la validation, sur l'onglet « Ce qui change » ;
  - une réponse de « À toi » qui tranche (`decision: true`) reste attachée aux tickets qu'elle débloque.
- **Ce qui change pour les agents** :
  - une consigne d'une ligne (« La spec du produit est dans `.escouade/spec/` : lis la page du sujet, et mets-la à jour si ton ticket change ce que fait le produit ») ;
  - plus de `propose_decision` à chaque ticket : environ 11 décisions par jour de moins à écrire, et 390 mots de moins par ticket.
- **Coût** : 6 tickets, environ 11 h d'agent (2 h 30 d'horloge) :
  - B1 retirer l'onglet et les espaces de la fenêtre ;
  - B2 « Ce qui change » dans le ticket (pourquoi, réponse de « À toi », pages de spec touchées) ;
  - B3 la spec et les décisions dans Ctrl K ;
  - B4 la consigne et les outils des agents (`spec_rule`, `follow_head`, `told.rs`), sans décision par ticket ;
  - B5 retirer le cœur des discussions, de Planifier, des Documents et de la branche des docs (environ 15 000 lignes de Rust et 6 000 de Svelte, avec leurs tests), les fichiers gardés ;
  - B6 la page du site « L'espace Docs », la spec d'Escouade (sujet Docs) et le CHANGELOG.
- **Risques** :
  - **les docs d'équipe** : un projet d'équipe qui a mis sa spec sur le serveur doit la retrouver dans son dépôt. B5 l'écrit une fois dans `.escouade/` avant de couper la file de l'équipe. C'est la seule migration de données ;
  - **la rétrocompatibilité** : les fichiers ne changent pas, et une Escouade d'avant affiche encore Docs sur le même dépôt ;
  - **la spec qui se périme** : sans écran, plus personne ne la voit vieillir. La consigne et le diff du ticket sont les seuls garde-fous, et c'est déjà le cas depuis la coupure ;
  - **la numérotation des décisions** à la validation s'arrête ; le registre existant garde ses numéros.

---

## C. Produit (refonte)

![C, sombre](apercus/c-produit.png)
![C, clair](apercus/c-produit-clair.png)

**L'idée** : garder un espace, mais pour l'humain. La spec devient une page courte par fonctionnalité, environ 250 mots
dans des sections fixes : en une phrase, ce que ça fait, où, ses limites, ses vrais choix. Le détail technique reste dans
le code et les tickets, comme Kiro sépare `requirements.md` de `design.md`. Les décisions sont réservées aux vrais choix :
ceux que l'utilisateur a tranchés dans « À toi », ou ceux qui avaient une alternative. Chaque page dit ce que les agents
en reçoivent.

- **Ce qui reste** : un onglet (« Produit »), une page par fonctionnalité, la recherche, la mise à jour par un agent d'après le code.
- **Ce qui part** : la décision à chaque ticket, les discussions, Planifier, les Documents et la branche des docs (comme en B). Le registre de 474 décisions passe en archive.
- **Ce qui change pour l'utilisateur** : il peut enfin lire la spec. Aujourd'hui elle fait 436 855 mots, soit environ 30 heures de lecture ; ici, une soixantaine de pages de 250 mots.
- **Ce qui change pour les agents** : au lancement d'un ticket, la page du sujet en brief court. Le détail se lit dans le code.
- **Coût** : 8 tickets, environ 18 h d'agent (4 h d'horloge), **plus la relecture par l'utilisateur** de 15 sujets réécrits, environ 1 h. Les tickets :
  - C1 le format de la page et sa validation ;
  - C2 et C3 la réécriture des 138 pages en pages produit, par sujet : environ 600 k tokens à lire, une passe d'agent par sujet ;
  - C4 l'espace « Produit » ;
  - C5 les décisions réservées aux vrais choix, avec l'archive ;
  - C6 le brief des agents ;
  - C7 retirer le reste (comme B5) ;
  - C8 le site et la spec.
- **Risques** :
  - **la perte d'information** : la réécriture jette du détail que des agents lisaient (1 405 lectures). Il faut une revue humaine, et le détail doit vivre ailleurs (le code, ses tests) ;
  - **le format** des en-têtes de `.escouade/spec` change : une Escouade d'avant lit encore les pages, mais pas leurs sections fixes ;
  - le coût en tokens de la réécriture ;
  - les mêmes risques que B pour l'équipe.

---

## D. Retiré

![D, sombre](apercus/d-retire.png)
![D, clair](apercus/d-retire-clair.png)

**L'idée** : prendre acte de la coupure. Docs sort de l'app : la fenêtre, le cœur, les outils MCP, les consignes, la
découverte des fonctionnalités, les parties du projet et les docs d'équipe. Les fichiers restent dans le dépôt, à
ouvrir dans l'éditeur et à chercher avec Ctrl Maj F. Les agents gardent la mémoire partagée et les fichiers
d'instructions des harness (AGENTS.md, CLAUDE.md), qu'ils lisent déjà. Une notice le dit une fois, et seulement à qui
avait une spec.

- **Ce qui reste** : les fichiers, la mémoire partagée, « À toi ».
- **Ce qui part** : tout le reste, environ 24 000 lignes de code et 12 fichiers d'e2e à ne plus maintenir.
- **Ce qui change pour l'utilisateur** : rien de visible, puisque c'est déjà coupé chez lui. Un nouvel utilisateur ne rencontre plus une partie qui ne lui dit pas à quoi elle sert.
- **Ce qui change pour les agents** : la référence produit disparaît, et ils relisent le code. Les pages restent lisibles à qui les cherche, mais personne ne les tient à jour.
- **Coût** : 3 tickets, environ 5 h d'agent (1 h 30 d'horloge) : D1 le retrait de la fenêtre et du cœur, D2 le serveur d'équipe et sa migration, D3 la notice, le site et la spec.
- **Risques** :
  - **perdre la seule chose que les agents lisaient vraiment** de Docs : 1 405 `read_spec_page` et 1 372 `search_spec`. Rien ne dit que leurs tickets étaient meilleurs avec, mais rien ne dit le contraire ;
  - la spec du dépôt (138 pages) se périme sans rien qui le montre ;
  - les mêmes risques que B pour l'équipe ;
  - le positionnement « ADE complet » (PRODUCT.md) perd « Planifier » depuis une spec. Le Kanban et le chef d'escouade le portent déjà.

---

## Comparaison

| | A Docs rangé | B Fondu dans le travail | C Produit | D Retiré |
|---|---|---|---|---|
| Onglet Docs | gardé | **retiré** | remplacé par « Produit » | retiré |
| Spec lue par les agents | oui (MCP) | oui (fichiers ou MCP) | oui, en brief court | non |
| Spec lisible par toi | non (437 k mots) | dans le diff du ticket et Ctrl K | **oui, environ 60 pages courtes** | dans l'éditeur |
| Décision à chaque ticket | oui | **non** : le pourquoi est dans le ticket | non : seulement les vrais choix | non |
| Discussions, Planifier, Documents | gardés, renommés | retirés | retirés | retirés |
| Code à maintenir | inchangé | environ −20 000 lignes | environ −16 000 lignes | environ −24 000 lignes |
| Coût | 4 tickets, environ 5 h | 6 tickets, environ 11 h | 8 tickets, environ 18 h, plus ta relecture | 3 tickets, environ 5 h |
| Ce qui t'attend | rien | rien | relire 15 sujets | rien |
| Risque principal | polir ce que personne n'ouvre | spec sans écran qui vieillit | perte de détail à la réécriture | agents sans référence produit |

## Recommandation : B

B garde les deux choses que les faits montrent utiles :

- une référence du produit que les agents lisent : 1 405 lectures de pages et 1 372 recherches ;
- le pourquoi de tes choix, dans « À toi » et leurs tickets.

B retire ce que personne n'utilise : les discussions, Planifier, les Documents, la synchronisation, et un onglet que tu as
coupé. Elle arrête aussi la paperasse des agents, une décision de 390 mots par ticket et environ 11 par jour, que
personne ne relit : 382 lectures pour 1 327 propositions.

Elle coûte deux fois moins que C, sans rien te demander. Elle laisse aussi C possible plus tard, si tu veux un jour une
spec à lire.

Si tu préfères couper net, D coûte moitié moins que B. Elle prive pourtant les agents d'une référence qu'ils
consultaient vraiment : B vaut les 6 h de plus.
