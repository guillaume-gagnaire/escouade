---
number: 392
id: "les-espaces-le-poste-ou-le-serveur-se-ch"
title: "Les espaces : le poste ou le serveur se choisit dans la barre de titre (l'aiguillage de la direction A), « Partout » et ses garde-fous gardés"
date: "2026-11-29"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-732"
pages: ["a-distance/les-espaces","a-distance/se-connecter-a-un-serveur","fenetre/barre-des-projets","fenetre/raccourcis","fenetre/reglages-imposes"]
tickets: ["ESC-732"]
documents: []
supersedes: [218]
superseded_by: null
changes: [{"page":"a-distance/les-espaces","added":12,"removed":12},{"page":"a-distance/se-connecter-a-un-serveur","added":5,"removed":5},{"page":"fenetre/barre-des-projets","added":5,"removed":6},{"page":"fenetre/raccourcis","added":2,"removed":2},{"page":"fenetre/reglages-imposes","added":1,"removed":1}]
accepted_at: "2026-11-29T09:38:21+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

La décision 218 (ESC-539) avait retenu la direction B de `docs/SERVER-UX.md`, « les piles » : l'espace ouvert en tête de ses projets dans la barre des projets, chaque autre espace en pile sous le « + ». En 2.3.0-beta.3, l'utilisateur, capture à l'appui : « c'est moche, les logos sont décalés, et j'avais demandé à ce que la sélection du serveur ou du poste soit dans l'entête tout en haut ». Les plaques des espaces (26 px, et décalées de 10 px dans une pile) n'étaient pas sur l'axe des tuiles des projets (36 px), et la pastille d'une pile n'était pas à la place de celle d'un projet. Le choix de la machine revient donc à la barre de titre : l'aiguillage de la direction A, déjà rendu dans `design/server-2-3/captures/a-*`. Ce qui fondait le choix de B (répondre partout sans changer d'espace) n'est pas remis en cause.

## Décision

1. **Seul le placement change.** La machine, premier mot de la barre de titre, est dès deux espaces le bouton de l'aiguillage (`aria-haspopup="dialog"`) : sa plaque, son nom, l'hôte SSH (pas à 1024 px), « reconnexion » si elle est coupée, le nombre de ce qui attend dans les autres espaces ; sa bulle le détaille espace par espace, son clic droit ouvre le menu de l'espace (les deux emprunts à C de § 6). L'aiguillage est un `dialog` qui contient une `listbox` : une voie par espace (son chemin, sa latence, ses projets, son raccourci, « Fenêtre »), avec ses deux premières demandes, sans geste qui y réponde (S8) ; `↑` `↓` le parcourent, `Entrée` y va, `Ctrl+Entrée` ouvre l'espace dans sa fenêtre, `Échap` ferme et rend le focus à la machine.
2. **Les raccourcis du § 5** : `Alt+1`…`Alt+9` (`⌃` sous macOS) pour un espace ; `Ctrl+²` ouvre l'aiguillage (il passait à l'espace suivant dans B). Une question à l'écran garde `Alt+n` pour ses options.
3. **La barre des projets ne montre que les projets de l'espace ouvert** : ni en-tête d'espace ni pile. Chacune de ses tuiles fait 36 px sur le même axe, l'anneau du projet ouvert ne déplace rien, et la pastille de ce qui attend est à la même place sur un projet et sur « À toi ».
4. **Un seul espace** : la barre de titre reste sobre. Le logo ouvre un menu court (« Ce poste », « Se connecter à un serveur… », « Réglages », « À propos d'Escouade ») ; l'entrée reste aussi dans Réglages › Serveurs et le menu du « + ».
5. **Ce que B avait apporté reste, inchangé** : la vue « Partout », qui répond sans changer d'espace, et ses trois garde-fous. (a) La machine est écrite sur chaque demande et sur le geste qui y répond, et un espace coupé grise ses demandes, sans geste. (b) `servers.aggregateView` à `false` ne laisse d'un serveur de travail que ses nombres, dans « Partout » comme dans l'aiguillage, et les textes ne viennent pas à la fenêtre. (c) Rien des espaces ne prend de place dans le rail, qui ne défile jamais pour eux : à 1024 px, la machine de la barre de titre se tasse sur sa plaque et son nom, et l'aiguillage tient en 820 px au plus. Ce garde-fou était, dans B, celui des piles tassées en plaques. Le reste de la décision 218 tient : les connexions et `space_glance`, `servers.personalSpace`, une fenêtre par espace au plus, Réglages de l'espace › Appareils, les notifications nommées par leur espace.

## Conséquences

Changer d'espace prend deux gestes à la souris (ouvrir, choisir) ou un au clavier (`Alt+n`), au lieu d'un clic sur une pile. Ce qui attend dans les autres espaces se lit sur la machine (un nombre), dans l'aiguillage (les deux premières demandes de chacun) et dans « Partout » (tout, avec ses gestes). La vue VS Code et un terminal perdent `Ctrl+²` comme avant. Les captures avant et après sont dans `design/server-2-3/espaces/` ; l'e2e `spaces` mesure l'axe du rail à 1440, à 1024 et à 1028 × 779.
