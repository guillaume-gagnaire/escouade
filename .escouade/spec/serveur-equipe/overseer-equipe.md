---
title: "L'Overseer d'équipe"
subject: "serveur-equipe"
sources: ["docs/TEAM-OVERSEER.md (ESC-580, TS-22 : l'étude, les choix O1 à O8, le découpage OE-1 à OE-6 ; §7.1 pour le bail ; §3 à §6 pour OE-3)","Réponse de l'utilisateur du 2026-11-21 (demande a-23) : toutes les recommandations, O1 à O8 en A","docs/OVERSEER.md","docs/TEAM-SERVER.md §4.2, §9, §10, §11, §12, §13, C11, C15","docs/REMOTE.md (« L'Overseer d'équipe sur la machine, OE-3 »)","spec : L'Overseer ; Le Kanban d'équipe ; Les coûts et les quotas de l'équipe ; Passer un agent à un collègue","crates/escouade-team-server/README.md (OE-2 : table team_leases, routes /v1/team/leases/{nom})","crates/escouade-team/README.md (OE-2 : LeaseKeeper ; OE-3 : les propositions sous le bail)"]
tickets: ["ESC-580","ESC-588","ESC-606","ESC-611","ESC-613","ESC-615","ESC-616","ESC-618","ESC-546"]
decisions: [269,275,270,271,272,273,342,376,387,392]
compared: null
---

# L'Overseer d'équipe

> **Décidé, en partie construit.** L'utilisateur a pris toutes les recommandations de l'étude d'ESC-580 (`docs/TEAM-OVERSEER.md`) le 2026-11-21 (O1 à O8 en A). Cette page dit ce qui est décidé ; chaque partie se construit par un ticket, de OE-1 (ESC-606) à OE-6 (ESC-618). **OE-1 est fait** (ESC-606) : le rôle de service au registre ; **OE-2 est fait** (ESC-611) : le bail d'équipe ; **OE-3 est fait** (ESC-613) : l'Overseer d'équipe sur la machine ; **OE-5 est fait** (ESC-616) : ses bornes et le coupe-circuit (sections ci-dessous). L'Overseer de chacun (page « L'Overseer ») ne change pas.

## Ce que c'est

Un Overseer qui suit les projets d'une équipe, jour et nuit : il lance et suit des agents, relit, rend compte, et propose aux membres ce qui les touche.

## Qui le fait tourner (O1-A, O2-A, O6-A)

- Une **machine de l'équipe en mode serveur** (`escouade-server team overseer`, OE-3, ESC-613, fait), sous un **rôle de service** (OE-1, ESC-606, fait) : un appareil de l'équipe, pas d'un membre, qui ne signe rien d'administratif (ni membre, ni rôle, ni réglage, ni coupe-circuit, ni plugin privé) et ne répond pas aux invitations.
- Sur les **comptes de harness de la machine** (un siège d'équipe, une clé d'API), jamais le compte d'un membre ; son modèle se règle sur la machine (Haiku par défaut).
- **Un seul actif par équipe** : il tient un **bail d'équipe** au serveur (OE-2, ESC-611, fait : section « Le bail d'équipe »), 10 min renouvelées toutes les 3 min, sous un jeton qui croît et que portent ses écritures ; une autre machine attend et le dit.

## Le rôle de service (OE-1, fait)

- **Au registre** : un rôle de plus à côté d'administrateur et de membre, `Service`. La machine a **son propre id** au registre, rattaché à l'équipe et à aucune personne ; elle n'est ni membre ni administrateur, et ne compte pas parmi les administrateurs.
- **Son inscription**, par un administrateur seul : Réglages › Avancé › « Ouvrir les équipes… », carte de l'équipe, « Machines de l'équipe » › **« Inscrire une machine de l'équipe »** affiche un code court (une heure, un essai). Sur la machine en mode serveur, `escouade-server team pair <serveur> <CODE> [--name <nom>]` le tape (ou « Ajouter cet appareil par un code » dans la fenêtre connectée à la machine) ; la commande affiche les six mots de sa demande, que l'administrateur compare avant « Admettre », comme pour toute entrée. Le code va de l'administrateur à la machine, comme pour « Ajouter un appareil » : le relais ne laisse ouvrir un créneau qu'à un appareil de l'équipe.
- **Ce qu'elle signe** : ses propres appareils, le contenu des projets qu'on lui ouvre (Kanban, docs, mémoire, en proposition comme tout agent), ses prises de tickets.
- **Ce qu'elle ne signe jamais** : un membre, un rôle, un réglage de l'équipe, la liste des projets, la clé des coûts, un coupe-circuit, un plugin privé (ni proposition ni retrait), une proposition de rattachement ; elle ne répond à aucune invitation. Chaque poste le vérifie à la lecture, quoi qu'ait laissé passer son client et quoi que dise le serveur (`escouade-team-crypto`, `policy.rs` : `may_sign`).
- **Le rôle ne change jamais** : ni une personne faite machine, ni une machine faite personne ; on retire la machine et on en inscrit une autre. Le propriétaire de l'équipe est une personne.
- **Le serveur** ne voit du rôle que l'id opaque de l'appareil et sa sorte, « service » : il la refuse sur ses routes d'administrateur (jetons, rôles, révocation d'un autre, alertes) et sur les flux propres de l'équipe (réglages, liste des projets, propositions, clé des coûts, store privé, coupe-circuit) ; il lui laisse celui des totaux des coûts. Un administrateur ne lui donne pas d'autre sorte.
- **Réglages › Équipe** la range à part, sous **« Machines de l'équipe »** : son nom court, ses appareils, ce qu'elle peut et ne peut pas, et pour un administrateur **« Retirer »**, qui la coupe comme un appareil (coupée au serveur, sortie du groupe, les clés de l'équipe tournent). Le compte des membres ne compte que les personnes. « Passer à un collègue » la propose parmi « Machines de l'équipe ».
- **Le MCP** : aucun outil ne donne ni ne retire le rôle ; « Retirer » est un geste de la fenêtre du poste, jamais à distance.
- **La machine en mode serveur** tient ses équipes : `escouade-server` ouvre les équipes comme le poste, et les sert aux fenêtres distantes.

## Le bail d'équipe (OE-2, fait)

- **Au serveur**, `/v1/team/leases/{nom}` : prendre (`POST`), renouveler (`…/renew`), rendre (`…/release`), lire (`GET` : qui le tient, depuis quand, jusqu'à quand). Le nom est libre (`overseer` aujourd'hui pour l'Overseer d'équipe ; un nom par projet plus tard, O6-B, par les mêmes routes) : 1 à 64 caractères parmi `a-z`, `0-9`, `.`, `_`, `-`.
- **Réservé aux machines de l'équipe** (rôle de service, OE-1) : l'appareil d'une personne, administrateur compris, est refusé (403) sur chaque route, la lecture comprise.
- **Un seul détenteur** : la prise se fait en une transaction ; une autre machine reçoit « pris » (`taken`) et le bail en détail (l'appareil qui le tient, depuis quand, jusqu'à quand). **Bail de 10 min**, renouvelé toutes les 3 min par la machine qui le tient ; un détenteur révoqué ne tient plus rien. **Le jeton croît à chaque prise**, même quand la même machine le reprend (un redémarrage retire l'ancien jeton).
- **Le jeton sur les écritures** : une écriture qui se dit de l'Overseer d'équipe (une proposition, un ticket qu'il crée, une entrée du fil avec OE-4) porte le nom et le jeton du bail, au flux de l'équipe comme à celui d'un projet. Le serveur la refuse (`stale_token`, comme les prises de tickets) quand le jeton n'est plus le courant, n'est pas celui de l'appareil qui écrit, **ou que le bail est fini** : une machine revenue d'une coupure ne parle plus au nom de l'Overseer, et même restée seule, elle renouvelle avant de reparler. Rien n'est écrit d'une écriture refusée.
- **La machine** (`escouade-team`, `LeaseKeeper`) prend le bail au départ, le renouvelle en tâche de fond, le rend à l'arrêt (l'autre le prend aussitôt). Elle le **perd proprement** : un renouvellement refusé, un `stale_token`, ou le bail fini à sa propre horloge sans renouvellement entendu du serveur ; dès lors elle n'a plus de jeton à donner et n'écrit plus rien au nom de l'Overseer.
- **La machine qui attend le dit** : « En attente : l'Overseer d'équipe tourne sur la machine build-2 » (le nom que la machine a écrit dans les projets de l'équipe, chiffré ; « sur une autre machine de l'équipe » s'il n'est pas connu). Elle relit le bail à chaque passe de son Overseer (OE-3) et **le prend dès qu'il est rendu ou fini**, sous un jeton plus grand.
- **Ce que voit le serveur** : un nom, un appareil, des heures (prise, dernier renouvellement, fin) et le jeton ; jamais le nom de la machine, ce que fait l'Overseer, ni un projet. Le bail n'est pas encore dans l'audit du serveur (AU-2).

## L'Overseer d'équipe sur la machine (OE-3, fait)

- **La commande** : `escouade-server team overseer [on|off|status] [--model MODÈLE] [--engine HARNESS]`. `team overseer` (ou `on`) l'allume dans le **réglage de la machine** (`teams/overseer.json` du dossier : allumé, son harness, son modèle, son effort, et les consignes des administrateurs d'ici le fil d'OE-4) ; `off` l'éteint (il rend le bail à la passe suivante, ses agents finissent leur tour) ; `status` dit, équipe par équipe, ce que le serveur a écrit à sa dernière passe (`teams/overseer.status.json`, toutes les 5 s) : il tourne ici (ses projets, ses derniers lancements, ses propositions en attente, ses consignes admises ou non et pourquoi), il attend (« En attente : l'Overseer d'équipe tourne sur la machine build-2 »), ou pourquoi il ne tourne pas.
- **Où il tourne** : dans le cœur sans fenêtre (il se construit sans la feature `desktop`), sur une machine en mode serveur seulement, pour chaque équipe où l'appareil est sous le **rôle de service** (sinon : « cette machine n'est pas une machine de l'équipe »), et seulement sous le **bail** : sans lui, son agent s'arrête entre deux tours, il ne lance ni ne propose rien. Une passe toutes les 5 s : le bail, puis ce qu'il fait tant qu'il le tient.
- **Son agent** : un par équipe, hors de tout projet (comme l'Overseer d'une personne), sur les **comptes de harness de la machine** qui le servent, avec les règles d'aujourd'hui (le premier utilisable, la bascule à la limite), jamais le compte d'un membre ; son **modèle** est celui du réglage (Haiku sur Claude Code par défaut) ; le mode `default`, **jamais `bypassPermissions`** ; il n'écrit aucun fichier, ne lance aucune commande, ne lit que les dossiers des projets de sa portée et de leur spec.
- **Sa portée** : les projets de l'équipe dont la machine suit le Kanban d'équipe, jamais un projet personnel de la machine, ni un projet privé, ni un projet d'une autre équipe, ni ce que fait un agent sur un poste. **Ses outils MCP** ne voient que ces projets : ni la liste, ni un ticket, ni un agent d'ailleurs.
- **Ses réveils** : ceux d'un Overseer pour **ses** agents (un tour fini, une question, une autorisation, un ticket « À tester » ou « Terminé », des tests en échec), plus les événements d'équipe : un ticket confié à la machine, un ticket interrompu chez un membre (son bail expiré), la réponse d'un membre à une proposition ; le budget franchi, le coupe-circuit et le message du fil ont leur réveil prêt (OE-4, OE-5 les branchent). Regroupés en un message, envoyé quand son agent est au repos. **Ce qu'il lit est donné comme données** ; un texte écrit par un autre membre est marqué « écrit par Alice Martin, sur un autre poste ».
- **Ce qu'il lance seul** (O3-A) : les tickets **confiés à la machine** : « Confier à la machine de l'équipe » sur la carte d'un ticket « À faire » (il est assigné à la machine de l'équipe qui sert le projet ; la carte dit « Confié à la machine build-1 : l'Overseer d'équipe le lance »), ou « À faire » sans assignation là où le Kanban de la machine prend « À faire » ; jamais un ticket tenu, ni un ticket interrompu ailleurs, ni un ticket « Ne pas partager ». Trois agents au plus à la fois, ou `overseer.maxAgents` (OE-5). Un texte écrit par un autre membre ne part que si la règle `handoff.machineTakes` de l'équipe le permet (un administrateur par défaut, comme pour un passage) ; sinon il attend « Accepter » sur la machine. Il prend les agents qu'on lui passe (TS-17), répond à ses agents, relit leur travail, crée et découpe des tickets : un ticket qu'il crée est écrit sous le jeton du bail et marqué « Créé par l'Overseer d'équipe » (la marque n'est crue que si une machine de l'équipe l'a écrite).
- **Ce qu'il propose** (jamais un ordre) : dans la boîte « À toi » du membre, ou des administrateurs pour un réglage : lui confier un ticket, relire son travail, reprendre sur la machine un ticket interrompu (de lui-même, une fois, à qui le tenait), changer un réglage. L'outil MCP `team_propose` est à lui seul. La ligne dit « Overseer d'équipe · build-1 te propose DEM-52 », avec **« Accepter »** et **« Refuser »** et ce qu'accepter fait ; accepté, un ticket confié devient celui du membre (son pilote auto le prend s'il tourne), un ticket interrompu est repris sur la machine. La proposition est un objet du journal du projet, écrit **sous le jeton du bail** ; elle n'est crue que si une machine de l'équipe l'a écrite, et sa réponse que si le membre à qui elle va l'a écrite (un administrateur pour les administrateurs). Répondre reste le geste du membre : aucun agent ne la coche.
- **La garde** (O5-A) : valider, fusionner, pousser, poser un tag ou publier ne passe que sous une **consigne d'un administrateur**, administrateur **quand la machine lit la consigne** (sinon elle est refusée pour de bon) **et au moment de l'action** (un administrateur devenu membre n'en couvre plus aucune), et seulement pour un **ticket que la machine tient**. **Jamais** il ne valide, ne renvoie, ne déplace, ne reprend ni n'arrête ce qu'un membre tient : Escouade le refuse et le dit. Il ne signe jamais un réglage, un membre, un coupe-circuit ni un plugin privé (le rôle de service). `board.on_approve: pr` imposé fait d'une validation une PR. Il n'accorde à ses agents qu'une lecture, comme l'Overseer d'une personne. D'ici le fil d'OE-4, les consignes viennent du réglage de la machine (`directives` : l'administrateur par son nom ou son id, ses mots, les actions, un projet, une fin).

## Ce qu'il voit

Les projets de l'équipe dont la machine a la clé, leur Kanban (prises, assignations, passages), leurs docs et la mémoire d'équipe, ses propres agents, le fil de l'équipe, le résumé des coûts et les budgets. Jamais les projets personnels ni privés, les autres équipes, ni ce que fait un agent sur un poste.

## Ce qu'il décide seul, ce qu'il propose (O3-A, O5-A)

- **Seul** : lancer ce qui est confié à la machine (assigné à elle, ou « À faire » là où l'équipe le permet), prendre un agent qu'on lui passe, répondre à ses agents, relire leur travail, créer et découper des tickets, arrêter ses agents.
- **En proposant**, dans la boîte « À toi » du membre : lui confier un ticket, relire son travail, reprendre un ticket interrompu sur la machine ; dans celle des administrateurs : changer un réglage.
- **Sous une consigne d'un administrateur** : valider, fusionner, pousser ou publier, seulement pour les tickets que la machine tient. Jamais un ticket qu'un membre tient. `board.on_approve: pr`, imposé, en fait toujours une PR.

## Qui lui parle (O4-A)

Tout membre, dans un **fil commun** de l'équipe (OE-4, ESC-615), chiffré, chaque message signé par l'appareil de qui l'écrit ; ses réponses et ses actions y sont aussi, avec « Annuler ». Un écran « Overseer d'équipe » dans l'espace de l'équipe, et le téléphone par l'API distante. Seul un administrateur donne une consigne durable, avec la garde d'aujourd'hui (les mots cités, les négations) ; administrateur au moment du message et de l'action. Un texte lu (ticket, document, souvenir) ne commande jamais.

## Deux Overseers sans conflit (OE-6, ESC-618)

- Le bail d'équipe : un seul Overseer d'équipe ; la machine qui reprend le bail relit le fil et ne relance rien qui tourne ailleurs.
- La prise atomique : un ticket, un seul preneur, quel que soit qui le lance.
- L'Overseer personnel d'un membre agit au nom de son membre, voit l'Overseer d'équipe dans le fil, et ne lui parle pas ; aucun Overseer ne reçoit d'ordres d'un autre.

## Les bornes (O7-A, O8-A ; OE-5, ESC-616, fait)

- **Ses lancements comptent comme le pilote auto.** Un budget de TS-16 franchi avec `costs.stopAutopilot` les arrête : celui d'un projet dans ce projet, celui de l'équipe partout ; `overseer.budget` franchi aussi, partout. Ce qu'il a lancé finit son tour, puis s'arrête entre deux tours, et la machine n'en relance aucun (`team_gate`, avant chaque démarrage). Il le dit, une fois par mois et par budget (« Je ne lance plus rien dans api : le projet api a dépensé 104 % de son budget du mois (imposé par l'équipe Acme) ») : dans son réveil et dans `escouade-server team overseer status`, et, d'ici le fil d'OE-4, dans la boîte « À toi » des administrateurs, qui tiennent les budgets (une proposition « changer un réglage » sous le jeton du bail : relever le budget, ou laisser l'arrêt).
- **Ses coûts** : comptés par TS-16 sous le membre de la machine, « Machine de l'équipe », quelle que soit la maille (une machine n'est pas une personne), par projet et par ticket ; sa propre session (ses réveils) sous « Overseer d'équipe », jamais sous un projet ni un membre réel. Un compte à forfait compte en équivalent API, comme le tableau.
- **Les clés `overseer.*`** du fichier de l'équipe (page « Le .escouade.yml d'équipe ») : `enabled`, `projects`, `maxAgents` (3 par défaut), `budget`, `model`, `engines` (croisés avec ceux de l'équipe : un ticket sur un harness ou un modèle qu'il ne peut prendre n'est pas lancé, et lui-même s'arrête si le sien ne passe pas), `mayApprove` (`false` : rien ne sort, même sous consigne). Le poste géré les impose aussi.
- **Le coupe-circuit** (ESC-546) : « Tous les agents » l'arrête tout de suite avec ses agents ; un harness ou un modèle retiré l'arrête s'il en dépend ; la portée **« Overseer d'équipe »** l'arrête lui seul, tout de suite, ses agents finissant leur tour puis s'arrêtant (posée pour un projet : il ne lance plus rien dans ce projet). Le rôle de service ne peut ni la poser ni la lever : c'est le cœur de la machine qui ne lui ouvre plus de tour.
- **Hors ligne** : sans contact avec le serveur d'équipe depuis 1 h, la machine ne lance plus aucun agent de l'équipe et son Overseer s'arrête (d'office, sans stratégie).
- **`escouade-server team overseer stop`** l'arrête en local, sans le serveur : son agent tout de suite, ses agents à la fin de leur tour, rien de relancé jusqu'à `team overseer on`.
- **Le retour** : levé, il repart à sa passe suivante ; son réveil lui dit pourquoi il était arrêté et ce que l'arrêt a interrompu (« L'arrêt a interrompu : API-7. Ne les relance pas seul : dis ce qui était en cours et propose de le reprendre »). Il ne relance rien seul. `status` dit, pendant l'arrêt, pourquoi (`breaker`, `overseerBreaker`, `forbidden`, `engine`, `local`, `offline`).

## Les tickets

| Ticket | Ce qu'il construit | Après |
| --- | --- | --- |
| OE-1 (ESC-606), **fait** | le rôle de service au registre (partagé avec l'audit) | ESC-588 |
| OE-2 (ESC-611), **fait** | le bail d'équipe | OE-1 |
| OE-3 (ESC-613), **fait** | l'Overseer d'équipe sur la machine : la commande, sa portée, ses réveils, ses lancements, ses propositions, la garde liée à l'administrateur | OE-2 |
| OE-4 (ESC-615) | le fil de l'équipe et son écran | OE-3 |
| OE-5 (ESC-616), **fait** | les bornes et le coupe-circuit | OE-3, ESC-546 |
| OE-6 (ESC-618) | la cohabitation, la reprise du bail, l'e2e | OE-4, OE-5 |

## Ce qui attend l'utilisateur

L'essai sur une vraie machine de l'équipe (le VPS d'essai), avec un compte de harness qu'il connecte lui-même à la machine, et deux membres qui lui parlent ; `escouade-server team pair` puis `escouade-server team overseer` sur ce VPS.
