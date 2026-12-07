---
number: null
id: "blocs-travail-replies-par-defaut-meme-en-cours"
title: "Les blocs « Travail » repliés par défaut, même pendant que l'agent travaille ; replié en cours, l'en-tête dit l'étape du moment"
date: "2026-12-07"
state: "proposed"
origin: "ticket"
origin_ref: "ESC-88"
pages: ["conversation/conversation"]
tickets: ["ESC-88"]
documents: []
supersedes: []
superseded_by: null
changes: [{"page":"conversation/conversation","added":3,"removed":2}]
accepted_at: ""
accepted_by: ""
---

## Contexte

Depuis ESC-12 (décision 430), un bloc « Travail » que l'utilisateur n'avait pas touché restait ouvert tant que son travail continuait, puis se repliait à la fin du tour. Un tour long remplissait donc la conversation pendant qu'il tournait, puis se refermait d'un coup. Le 2026-12-07, l'utilisateur a demandé : « pour les regroupements de "Au travail" (étapes, commandes, réflexions, etc) : par défaut fermé ».

## Décision

Un bloc que l'utilisateur n'a pas touché est replié, en cours comme fini. Ce qu'il ouvre ou replie à la main reste comme il l'a laissé, et `Ctrl+Maj+E` ne change pas. Replié pendant le travail, l'en-tête garde « Au travail » en couleur et dit ce que l'agent fait en ce moment : sa dernière étape telle que sa ligne du fil la nomme (l'outil et ce sur quoi il agit, ou « Réflexion »). Un anneau tourne tant que cette étape s'exécute, puis viennent le nombre d'étapes et la durée. Tout tient sur une ligne qui garde sa hauteur, et à la fin du tour le résumé reprend la même place. Cette décision remplace « ouvert tant que son travail continue » de la décision 430.

Écartés : garder le résumé (fichiers, commandes) seul pendant le travail, parce qu'il ne dit pas ce que fait l'agent ; ajouter l'étape du moment sur une seconde ligne, parce que l'en-tête grandirait puis rapetisserait à la fin du tour et décalerait la réponse.

## Conséquences

On ne voit plus le fil d'un tour en cours sans le déplier. Un clic sur l'en-tête, ou `Ctrl+Maj+E`, l'ouvre, et il reste ouvert. Les puces des fichiers modifiés et « · N à relire » de la relecture en direct restent visibles une fois le bloc replié. Pas de nouveau réglage.
