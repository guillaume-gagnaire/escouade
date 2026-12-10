---
title: "Données locales et coupures"
subject: "introduction"
sources: ["Ticket ESC-469 (perte de state.json le 2026-11-15)","Ticket ESC-487 (l'écran des copies, après la reconstruction à la main du Kanban le 2026-11-15)","crates/escouade-plugin-cli/src/paths.rs","crates/escouade-model/src/backups.rs","crates/escouade-model/src/backup_view.rs","src-tauri/src/copies.rs","src-tauri/src/mcp/read.rs","src-tauri/src/conv.rs","src-tauri/src/core.rs","src/components/RecoveryBanner.svelte","src/components/settings/BackupsSection.svelte","website/content/docs/fr/data.md","website/content/docs/fr/troubleshooting.md","Ticket ESC-535 (app.log du poste de l'utilisateur, « cannot save state … os error 2 » à la sortie pour une mise à jour, 2026-11-17 et 2026-11-18)","src-tauri/src/save_tests.rs","docs/security/audit-2026-11/rapport.md, fiche SEC-10 (ESC-595)","crates/escouade-forge/src/integrations/secrets.rs","Ticket ESC-81 (escouade.exe tombée le 2026-12-06 à 3 h 04, mémoire virtuelle épuisée par les compilations : rien n'a repris avant 10 h 17)","src-tauri/src/crash.rs","src-tauri/src/crash_core.rs","src/components/CrashBand.svelte"]
tickets: ["ESC-469","ESC-487","ESC-499","ESC-535","ESC-595","ESC-650","ESC-690","ESC-81"]
decisions: [180,191,243,302]
compared: null
---

## Ce que c'est

Escouade garde tout ce qu'elle ne peut pas refaire dans son dossier de données (`~/.escouade`, ou `ESCOUADE_DATA_DIR`). Une coupure du poste (courant, arrêt forcé, plantage du système) ne doit jamais lui faire perdre son état : ses fichiers sont écrits jusque sur le disque, elle en garde des copies, un fichier illisible au démarrage est remplacé par sa dernière bonne copie, en le disant, et l'utilisateur voit, compare et reprend une copie depuis les réglages.

Origine : le 2026-11-15, une coupure a laissé `state.json` (8,7 Mo) à sa taille, rempli de zéros. Escouade 2.2.0 l'avait écrit par un fichier temporaire renommé, sans forcer les données sur le disque (NTFS journalise le renommage avant les données), puis, ne pouvant le lire, était repartie d'un état vide sans rien dire et l'avait écrit par-dessus : 468 tickets, 490 agents et les projets perdus. Le Kanban (461 tickets) a dû être reconstruit à la main depuis les journaux, les historiques des projets fermés n'ayant aucune copie (ESC-487).

## Comportement

### L'écriture

- **Ce qui ne se refait pas** est écrit pour tenir à une coupure : un fichier temporaire à côté, propre à cette écriture (`<fichier>.<process>-<n>.tmp`, par exemple `state.json.4242-17.tmp`), ses données forcées sur le disque (`sync_all`), puis mis à sa place ; le dossier est forcé aussi (Unix : `sync_all` du dossier ; Windows : remplacement « write-through », `MoveFileExW` avec `MOVEFILE_WRITE_THROUGH`, et le renommage ordinaire si Windows le refuse, les données étant déjà sur le disque). Après une coupure, le fichier a son contenu d'avant ou le nouveau, entier. Le temporaire est effacé quand l'écriture échoue, et l'erreur est rendue à l'appelant.
- **Deux écritures d'un même fichier au même moment** (deux fils, ou l'app et `escouade-plugin`) ne partagent jamais de temporaire : aucune n'échoue, et le fichier a le contenu entier de l'une d'elles, celle mise en place la dernière (ESC-535). Avec un seul nom pour toutes (`<nom>.tmp` jusqu'en 2.2.3), la seconde trouvait le sien déjà renommé par la première (« os error 2 »), ou en renommait un que l'autre remplissait encore.
- **Un fichier dont le contenu doit suivre l'ordre de ses changements** prend son instantané et l'écrit sous un même verrou, pour que le dernier instantané pris soit le dernier écrit :
  - l'état (`state.json`) : toutes ses sauvegardes passent par un seul chemin sérialisé (l'arrêt, la sauvegarde périodique de 400 ms, la fermeture ou le retour d'un projet, la suppression d'un ticket qui a des images) ;
  - les réglages : la sauvegarde de la fenêtre, le port du serveur MCP, l'identifiant de l'utilisateur et les changements propres au cœur (refus du Remote Control, mode Bypass) ;
  - la liste des plugins installés, l'index de la mémoire partagée (réécrit d'après la liste de ses souvenirs), les vérifications des pages de la spec.
- **Un temporaire laissé par un plantage** (celui d'un autre process, vieux d'une minute au moins) est effacé à la première écriture dans son dossier, une fois par dossier et par lancement ; un temporaire récent (une écriture en cours d'un autre process) et les fichiers de l'utilisateur restent.
- Cela vaut pour l'état (`state.json`), les réglages, `plugins.json`, les intégrations (écrites lisibles par l'utilisateur seul), les historiques des projets fermés, la file de synchronisation, les groupes de process des agents, les fichiers des workflows et leur suivi, la mémoire partagée, les tickets partagés, la planification des docs et les vérifications de ses pages, les choix gardés d'un plugin, la liste de révocation du store, une conversation récrite (compactée ou copiée) et les petits fichiers (identifiant des statistiques, note de mise à jour).
- **Les caches**, refaits quand ils manquent ou ne se lisent pas, gardent l'écriture légère (temporaire propre et renommage, rien de forcé) : modules des plugins compilés et précompilés, Javy et escouade-js du dossier des outils, catalogue du store, texte tiré des documents, lecture des workflows d'un projet (`workflows.json`), catalogue des voix en ligne.
- **Le coût**, mesuré sur le poste de l'utilisateur (Windows 11, NVMe) : 8,1 ms médian (10,3 ms au plus) pour un état de 9 Mo écrit forcé, contre 3,5 ms en écriture légère ; 2,8 ms pour 1 Mo, 2,2 ms pour 64 Ko. L'état est sauvé au plus toutes les 400 ms quand il a changé : la cadence n'est pas bornée davantage, le surcoût étant de quelques millisecondes par sauvegarde. La mesure se rejoue par le test ignoré `what_a_forced_write_costs` de `escouade-plugin-cli`.

### La sortie

- À la sortie (« Quitter », la fermeture du système, l'arrêt pour installer une mise à jour), l'arrêt (`Core::shutdown`) arrête les agents, les terminaux et les plugins, puis sauve l'état une dernière fois. Pendant ce temps, la sauvegarde périodique peut écrire aussi (ce que les agents qui s'arrêtent et les plugins ont changé) : les deux passent l'une après l'autre (voir l'écriture).
- **Une dernière sauvegarde ratée est réessayée une fois** avant que l'app se ferme. Le journal (`app.log`) le dit : l'échec et la nouvelle tentative (« the last save as the app stops failed, tried again »), puis la réussite (« state saved as the app stops, at the second try ») ou la perte (« the state is not saved as the app stops, its last changes are lost »).

### L'arrêt brutal (ESC-81)

Origine : le 2026-12-06 à 3 h 04, `escouade.exe` est tombée, la mémoire virtuelle du poste épuisée par des compilations. Les agents de deux tickets « À tester » travaillaient sur un message du chef, l'un attendait un build lancé en tâche de fond, l'Overseer avait son tour : rien n'a repris avant que l'utilisateur relance l'app à 10 h 17, et il a fallu tout relancer à la main.

- **Le marqueur** : au lancement, Escouade pose `running.json` dans son dossier de données (son process, son heure, écrit par le chemin atomique de l'écriture) ; l'arrêt propre le retire, en dernier, après la dernière sauvegarde : « Quitter », la fermeture pour une mise à jour, « Redémarrer maintenant », le service d'`escouade-server` arrêté (`SIGTERM`, `systemctl stop`). Trouvé au lancement suivant, il dit que l'app s'est arrêtée autrement : un plantage, `taskkill /F` ou `kill -9`, une coupure de courant, un système qui tombe. Un marqueur illisible (des zéros) compte aussi pour un arrêt brutal.
- **Le journal du travail**, dans le marqueur : pour chaque agent qui a du travail en cours, son tour (qui court, ou attend une réponse), la question ou la permission qui attend, ce qui tourne dans son plan (commandes et surveillances de fond, agents distants, coéquipiers, sous-agents, workflows, chacun avec son titre et sa commande). Il est réécrit **dès que ce travail change** (un tour qui commence ou finit, une tâche de fond lancée ou finie, une demande posée ou répondue), sans attendre la sauvegarde de l'état, et jamais pour une ligne de sortie : un tour long qui écrit des centaines de lignes l'écrit deux fois. Son signe de vie (`aliveAt`) est réécrit toutes les 30 secondes : c'est l'heure de l'arrêt que l'annonce dit. Ce que le journal n'a pas (un marqueur illisible), l'état sauvé le dit : un tour « en cours », une question qui attend, ce qui tournait dans son plan.
- **Au lancement après un arrêt brutal**, chaque agent coupé est jugé, dans cet ordre :
  - supprimé depuis, ou de projet fermé depuis : pas repris (« supprimé depuis », « projet fermé ») ;
  - archivé : pas repris (« archivé ») ;
  - jamais lancé (son premier message pas encore reçu) : rien à dire, son ticket repart de « À faire » comme après « Quitter » ;
  - ticket bloqué : pas repris (« ticket bloqué ») ;
  - l'Overseer éteint : pas repris (« Overseer éteint ») ;
  - son harness coupé, absent ou pas permis dans son projet : pas repris, avec la raison du harness ;
  - son compte attend une nouvelle connexion : pas repris ;
  - son compte à sa limite d'usage (sa reprise prévue, ou une fenêtre de son compte à 100 %) : la reprise automatique après la limite le reprend à la remise à zéro, avec le message de reprise à la place de « continue » ; l'annonce dit l'heure. Avec « Reprise automatique après la limite d'usage » éteinte, il est à reprendre à la main ;
  - en vue terminal : son interface est relancée en fond sur sa session, puis le message y est tapé une fois l'interface prête ; ce qui n'a pu lui être dit l'est dans l'annonce ;
  - sinon, son process est relancé sur sa session et il reçoit le message de reprise.
- **Qui est repris** : un agent de ticket quelle que soit sa colonne (« En cours », « À tester » renvoyé par message, « Fait »), un agent libre, l'Overseer ; un agent dont le tour était fini mais dont des tâches de fond ou des sous-agents tournaient encore. Un agent au repos sans rien en cours n'est pas réveillé. Un ticket « En cours » dont le tour avait fini sans être lu y entre aussi : après un arrêt brutal, il n'y a qu'un message par agent, celui-ci, et la reprise des tickets « En cours » du démarrage (voir *L'agent d'un ticket*) laisse ceux qu'elle prend.
- **Le message de reprise**, dans la langue des textes de l'agent : « Escouade s’est arrêtée brutalement à 03:04 pendant ton travail sur ESC-66. Ce qui tournait en fond est arrêté : la commande « Build » (`cargo build`), la surveillance « CI ». Ta question en attente est perdue : repose-la. Relis où en est ton travail (git status, ce que tu attendais), reprends là où tu en étais, puis termine par le bilan. » Sans ticket, il finit par « …puis reprends là où tu en étais. » ; une permission perdue : « Ta demande de permission en attente est perdue : refais l’action pour la redemander. » Le jour est dit quand ce n'est pas celui d'aujourd'hui (« le 05/12 à 23:40 »).
- **Une reprise à la fois** : les tickets d'abord, puis les agents libres, l'Overseer en dernier (il trouve ses agents repartis). Chacun est relancé et reçoit son message, puis **10 secondes** passent avant le suivant : pas tous ensemble, ce qui referait le manque de mémoire qui a fait tomber l'app.
- **La boucle de plantages** : un arrêt brutal survenu **moins de 10 minutes** après le début d'une reprise automatique (le marqueur garde son heure, `resumedAt`) ne relance rien tout seul : chaque agent est « à reprendre », et l'annonce le dit (« Elle s’était déjà arrêtée peu après la reprise précédente : rien n’est reparti seul. »). Une reprise faite à la main ne compte pas.
- **« Reprendre les agents coupés par un arrêt brutal »** (réglages des agents, allumé par défaut) : éteint, rien ne repart seul, l'annonce le dit et offre « Reprendre ».
- **L'annonce**, en haut de la fenêtre comme celle des fichiers repris, jusqu'à ce que l'utilisateur la ferme, redémarrages compris (`crash.json`) : « Escouade s'est arrêtée brutalement le 6 décembre 2026 à 03:04 », la cause quand le journal la connaît (« Le système manquait de mémoire. » pour une allocation refusée, « Erreur interne : … » pour une panique écrite dans `app.log` ou `server.log` après le marqueur posé de ce lancement-là), puis chaque agent coupé, son nom un lien vers lui (l'Overseer ouvre son écran), son projet, son ticket, et où il en est : « repris », « reprise en attente », « reprend à la fin de son quota, à 15:07 », « à reprendre », « reprise échouée » (avec l'erreur), « pas repris : archivé »… « Reprendre » sur chacun à reprendre ou en échec, « Tout reprendre » quand ils sont plusieurs, une reprise à la fois là aussi, et « Fermer ». Rien n'est annoncé après un arrêt brutal sans agent coupé ni cause connue. Le journal (`app.log`, `server.log`) dit l'arrêt trouvé, le verdict de chaque agent et chaque reprise.

### Les copies

- Ont des copies, dans `backups/<chemin du fichier sans .json>/` du dossier de données, une au démarrage puis toutes les 10 minutes pour un fichier qui a changé (une copie identique à la plus récente n'est pas refaite) :

  | Fichier | Pourquoi |
  |---|---|
  | `state.json` | Les projets, tickets et agents. |
  | `settings.json`, `plugins.json`, `integrations.json` | Les réglages, les plugins installés, les comptes de tickets et d'hébergeurs. |
  | `ticket-accounts.json` | Les comptes de tickets après le premier de chaque service. |
  | `sync-queue.json` | Les synchronisations de tickets qui attendent leur service. |
  | `closed-projects/<id>.json` | L'historique d'un projet fermé : ses tickets et ses agents n'existent nulle part ailleurs. |
  | `projects/<id>/workflow-tracks.json` | Où en est chaque agent dans ses workflows. |

- N'ont pas de copies, et pourquoi : les conversations (`conversations/<agent>.jsonl`, écrites ligne à ligne et forcées à chaque tour, trop grosses pour une copie toutes les 10 minutes) ; la mémoire partagée (dans le dossier du projet, `.escouade/memory/`, partagée par git) ; `stats.db` (les statistiques, une base SQLite à journal propre) ; les caches (voir plus haut), qui se refont.
- Une copie n'est faite que d'un contenu relu sur le disque et trouvé lisible (l'état et les réglages par leur type ; un historique de projet fermé comme un objet dont le projet a l'id que son nom dit ; la file de synchronisation comme une liste ; le suivi des workflows comme un objet ou une liste ; les autres comme un objet JSON) ; un fichier illisible n'est pas copié et ses copies restent. Elle est compressée en gzip (`state-20261115T093600Z.json.gz`, `<id>-20261116T100000Z.json.gz` pour un projet fermé, l'heure en UTC), écrite pour tenir comme le reste, lisible par l'utilisateur seul (une copie des intégrations ou des comptes de tickets peut porter un jeton que le trousseau a refusé). Un fichier mis de côté (`.unreadable-`, `.before-restore-`) n'est jamais copié.
- La rotation garde les 6 plus récentes, la première de chaque heure sur 48 heures et la première de chaque jour (UTC) sur 30 jours, soit 84 copies au plus par fichier ; puis, des plus récentes aux plus anciennes, tant que leur taille totale ne passe pas 256 Mo pour les quatre premiers fichiers, 32 Mo pour chacun des autres (la plus récente toujours). Un état de 9 Mo fait environ 1 Mo compressé : environ 85 Mo pour lui au plus.
- La première d'une heure ou d'un jour, pas la dernière : une fois qu'une période a sa copie, aucune copie suivante ne la remplace. Un état vidé ou abîmé par erreur, copié encore et encore, ne chasse que les 6 dernières copies ; celles des heures et des jours d'avant restent (la rotation va par l'âge, pas par le nombre).
- **Toutes les copies ensemble** tiennent en 512 Mo au plus : au-delà, les plus anciennes partent d'abord, jamais la plus récente d'un fichier. L'écran des copies dit le total et la borne.
- Les copies d'un fichier qui n'est plus là (un projet fermé rouvert, effacé ou perdu) restent 30 jours après la plus récente, puis partent avec leur dossier ; celles des quatre premiers fichiers restent toujours.

### Le démarrage

- En tout premier, un fichier qu'un démarrage des 14 derniers jours a mis de côté comme illisible (`state.unreadable-….json`), et qui se lit avec cette version, reprend sa place : il n'était pas abîmé, la version qui l'a mis de côté ne savait pas lire ce qu'écrivait celle d'avant (la 2.3.0-beta.16 et une fonctionnalité qu'elle n'avait plus) et avait repris une copie plus ancienne. Le fichier d'aujourd'hui est mis de côté avant (`state.before-restore-….json`) : ce qui a été fait depuis sur la copie plus ancienne n'est jamais perdu. Le plus récent d'entre eux seulement, et seulement s'il a été mis de côté après le dernier fichier qui a pris la place de celui-ci (une reprise comme celle-ci, ou une copie reprise à la main) : une fois, et jamais par-dessus une copie que l'utilisateur a choisie. Noté avec les copies reprises (`restored.json`).
- Puis la copie choisie dans l'écran des copies pour le prochain démarrage (`restore-pending.json`) est posée : relue et trouvée lisible, le fichier d'aujourd'hui mis de côté sous un nom daté à côté (`state.before-restore-20261116T100000Z.json`, puis `-2`… dans la même seconde), puis la copie écrite comme le reste. Le choix est oublié qu'elle ait été posée ou non ; une copie devenue illisible ou disparue entre-temps n'est pas posée et le fichier reste tel quel. Ce qui s'est passé est noté (`restored.json`).
- Puis, avant toute lecture, chacun des quatre fichiers est vérifié. Absent : une installation neuve, rien à dire. Lisible : rien à faire.
- Illisible (rien que des zéros ou vide, coupé avant la fin de son JSON, ou autre chose que ce qu'Escouade lit) :
  - il est gardé tel quel sous un nom daté à côté (`state.unreadable-20261115T103600Z.json`, puis `-2`, `-3`… dans la même seconde) : jamais un précédent écrasé ;
  - sa copie lisible la plus récente prend sa place ; une copie qui ne se lit pas est sautée et comptée ;
  - sans copie lisible, l'app démarre sans lui (les valeurs par défaut), le fichier gardé de même.
- Ce qui a été fait est noté (`recovered.json`) et dit dans la fenêtre par une annonce en haut, sous la barre de titre, qui reste jusqu'à ce que l'utilisateur la ferme, redémarrages compris : « Des données d'Escouade étaient illisibles au démarrage », puis pour chaque fichier ce qui lui est arrivé, la copie reprise et son heure (« Escouade a repris sa copie du … »), ce qui a pu se perdre (« Ce qui a changé entre le … et le … est perdu. », du moment de la copie à la dernière écriture du fichier abîmé), les copies sautées, où le fichier illisible est gardé, et où sont les copies, avec « Ouvrir le dossier des copies » et « Fermer ». Sans copie : « … et aucune copie lisible n'existe : Escouade est partie sans. ». Jamais en silence. `app.log` le dit aussi.
- La même annonce dit une copie reprise à la main : « Une copie de tes données a été reprise », « Escouade a repris la copie du … de state.json (projets, tickets et agents), comme tu l'as demandé. Le fichier d'avant est gardé sous … » (ou pourquoi elle n'a pas pu l'être, le fichier resté tel quel).
- Et un fichier mis de côté qui a repris sa place : « Tes données ont été retrouvées », « La version d'avant n'avait pas su lire state.json (projets, tickets et agents) et avait repris une copie plus ancienne. Escouade l'a retrouvé tel qu'il était le … et l'a remis en place. Ce qui a changé depuis sur la copie plus ancienne est gardé sous … ».
- Un champ dont la valeur nomme ce qu'une version a retiré (une fonctionnalité, comme `docs` dans les fonctionnalités connues ou écartées) se lit sans elle : jamais un état illisible pour une valeur qu'une version d'avant a écrite.
- Un état sauvé après une reprise ne chasse pas les copies d'avant (voir la rotation).
- Un état repris d'une copie où un projet fermé depuis était encore ouvert : au démarrage, l'historique du projet fermé (plus récent) donne au projet ouvert les agents et les tickets qui lui manquent, puis son fichier est oublié une fois l'état sauvé ; rien ne se perd.

### L'écran des copies

Dans Réglages › Avancé, sous « Données locales », le groupe « Copies des données ».

- **En tête** : le dossier des copies (son chemin), ce que prennent toutes les copies et leur borne (« 3 Mo de copies, 512 Mo au plus »), « Faire une copie maintenant » (une copie de chaque fichier qui a changé depuis sa plus récente) et « Ouvrir le dossier des copies ».
- **Chaque fichier** : ce qu'il est (« Projets, tickets et agents », « Réglages et comptes des harness », « Plugins installés », « Comptes de tickets et d'hébergeurs », « Autres comptes de tickets », « Synchronisations de tickets en attente », « Projet fermé « … » », « Suivi des workflows d'un projet »), son nom dans le dossier de données, ce qu'il contient aujourd'hui (ou « Absent aujourd'hui ») et son nombre de copies ; « Voir les copies » les déplie, de la plus récente à la plus ancienne : la date, la taille et **ce que la copie contient en clair** (« 2 projets, 5 agents, 12 tickets » pour l'état ; « 3 comptes » pour les réglages et les comptes ; « 4 plugins » ; « 7 éléments » pour une liste), ou « Illisible ». Un fichier absent et sans copie (une fonction jamais servie) n'est pas montré. Les historiques des projets fermés sont repliés sous une ligne à eux (« Historiques de N projets fermés »).
- **Comparer** une copie à aujourd'hui dit, par nom et par sorte (projets, tickets « CLÉ titre », agents non archivés, comptes, plugins), ce que la copie ramènerait (« Reviendraient : … ») et ce qui serait perdu (« Seraient perdus : … »), huit noms au plus par ligne puis « … et N autres ». Rien n'est écrit.
- **Reprendre** une copie (grisé pour une copie illisible) :
  - une confirmation d'abord, qui dit ce qui sera remplacé, ce que contiennent le fichier d'aujourd'hui et la copie, que le fichier d'aujourd'hui sera mis de côté sous un nom daté (rien de perdu), et ce qui serait perdu ou reviendrait ;
  - la copie est relue et doit se lire : sinon refusée, rien n'est touché ;
  - l'historique d'un projet fermé est repris aussitôt (rien ne le tient en mémoire), le fichier d'aujourd'hui mis de côté s'il était là, et l'historique remis dans la liste des projets fermés ; refusé quand ce projet est ouvert ;
  - tout autre fichier est tenu en mémoire par Escouade, qui l'écrirait par-dessus : la copie est choisie pour le prochain démarrage, qui la pose (voir le démarrage). Une bande le dit (« La copie du … de state.json sera reprise au prochain démarrage »), avec « Redémarrer maintenant » (Escouade s'arrête comme à « Quitter », son état sauvé, et redémarre, sans installer de mise à jour) et « Annuler la reprise ». Une seule copie choisie à la fois : un nouveau choix remplace le précédent ;
  - **tant qu'un agent travaille** (un tour en cours, une question ou une permission qui attend, un worktree qui se prépare, un ticket en validation, un travail en cours hors d'un tour, une tâche de fond dans son process), « Reprendre » est grisé pour ces fichiers et le cœur refuse (« N agent(s) au travail : une reprise redémarre Escouade et couperait leur tour… »), et « Redémarrer maintenant » de même : l'écran dit combien d'agents travaillent. Rien n'arrive donc aux agents ; un historique de projet fermé se reprend toujours.
- **Projets fermés à retrouver** : un historique dont le fichier n'est plus sur le disque, que l'index des projets fermés ne cite plus, dont le projet n'est pas ouvert et dont une copie lisible reste, est proposé avec son nom, ses agents, ses tickets et la date de sa copie. « Retrouver » le reprend (comme ci-dessus), puis « Rouvrir » ouvre la fenêtre « Nouveau projet » sur son dossier et cet historique, comme « Rouvrir » des projets fermés.
- **Fichiers mis de côté** : ceux du dossier de données et du dossier des projets fermés, par une reprise (« state.json, avant une reprise ») ou par un démarrage qui les a trouvés illisibles, avec leur chemin, leur taille et leur date. Escouade ne les efface jamais.
- « Ce qui n'a pas de copies » rappelle en une ligne les conversations, la mémoire partagée et les caches.
- **Rien de secret** : l'écran ne reçoit du cœur que des comptes et des noms (noms de projets, de tickets, d'agents, des comptes des réglages, des services des intégrations et des fournisseurs des hébergeurs, ids des plugins), jamais la valeur d'un champ : ni jeton, ni clé, ni adresse, ni e-mail, ni proxy. `app.log` nomme les fichiers et les copies par leur chemin dans le dossier de données, jamais par un chemin du disque.

### Le serveur MCP

- `list_backups`, en lecture seule (aucun argument) : pour `state.json`, `settings.json`, `plugins.json`, `integrations.json`, `ticket-accounts.json` et `sync-queue.json`, s'il est là et ses copies (heure, taille, lisible ou non, comptes de ce qu'elles contiennent) ; les historiques des projets fermés et le suivi des workflows résumés (fichiers, copies, taille), jamais nommés, un projet privé restant le sien ; le nombre d'historiques à retrouver ; la copie choisie pour le prochain démarrage ; le total et la borne. Ni valeur ni chemin.
- **Aucun outil ne reprend une copie** : reprendre reste un geste de l'utilisateur dans la fenêtre.

### Les conversations

- Le journal d'une conversation (`conversations/<agent>.jsonl`) est écrit ligne à ligne. Il est forcé sur le disque à la fin de chaque tour (un `fsync` de ce que le tour a ajouté, quelques millisecondes) : une coupure en perd au plus la fin du tour en cours.
- Un journal qui finit par des zéros ou par une ligne coupée se lit jusqu'à sa dernière ligne entière (les lignes qui ne se lisent pas sont sautées) ; l'écriture suivante repart sur une ligne à elle.

## Réglages

L'écriture forcée, les copies et la reprise d'une copie ne se coupent pas. « Reprendre les agents coupés par un arrêt brutal » (réglages des agents, allumé par défaut) : éteint, l'annonce d'un arrêt brutal offre « Reprendre » au lieu de relancer seule.

## Limites

- Les conversations, la mémoire partagée et les statistiques n'ont pas de copies (voir plus haut pourquoi).
- Reprendre l'état, les réglages, les plugins ou les comptes demande un redémarrage, et attend qu'aucun agent ne travaille.
- Les fichiers mis de côté par une reprise ou un démarrage ne sont jamais effacés par Escouade : l'utilisateur les supprime à la main.
- Le coût n'est mesuré que sur un disque NVMe ; un disque dur lent coûterait davantage par sauvegarde de l'état.
- Le remplacement write-through refusé par Windows (fichier tenu ouvert par un autre programme sans le droit de le remplacer) retombe sur le renommage ordinaire : les données sont sur le disque, le renommage attend la prochaine écriture du système.
- Ce qui change après la dernière sauvegarde de la sortie (une ligne tardive d'un agent arrêté) n'est sauvé que si la sauvegarde périodique passe avant la fin du process : un agent tué à la sortie ne change plus son état (son tour coupé est gardé « en cours », pour être repris au démarrage suivant).
- Après « Quitter » (un arrêt propre), seuls les tickets « En cours » reprennent, comme avant ESC-81 ; un agent libre, l'Overseer ou un ticket d'une autre colonne coupé par « Quitter » attend un message.
- Ce qui tournait en fond (une commande, une surveillance, un sous-agent) ne se relance pas : l'agent apprend qu'il est arrêté et le relance s'il en a besoin. Une question ou une permission perdue doit être reposée par l'agent.
- Un arrêt de Windows qui ne laisse pas l'app finir sa sortie compte pour un arrêt brutal : ses agents reprennent au lancement suivant.
- L'heure dite est le dernier signe de vie (30 secondes au plus avant l'arrêt).
- Un `<nom>.tmp` laissé par une version d'avant la 2.2.4 (nom unique pour toutes les écritures) n'est pas effacé : seuls les temporaires au nom propre à une écriture le sont.

- **`plugin-secrets.json`** (ESC-499) : les secrets des plugins que l'utilisateur a choisi de garder dans un fichier, sur un poste sans trousseau. Il est écrit par le même chemin atomique, lisible de son seul propriétaire dès sa création, et n'est jamais dans les copies (`backups::FILES` ne le liste pas). S'il est illisible au démarrage, il est mis de côté (`plugin-secrets.unreadable.json`, droits gardés), et le choix est à refaire.

## Les données au repos (ESC-595, audit SEC-10)

- **Le dossier de données est privé sous Unix** (Linux, macOS) : créé en mode `0700`, ses conversations aussi, et remis en `0700` à chaque démarrage (un dossier qu'une version d'avant a fait selon le masque du système, `umask`, est réparé). Un autre compte de la machine n'y lit ni les conversations, ni le reste. Les fichiers qui tiennent un secret restent écrits en `0600`. Sous Windows, le dossier du profil garde ses propres droits.
- **Sous Linux, le service de secrets du bureau** (Secret Service : GNOME Keyring, KWallet) garde les secrets de l'app quand il répond au démarrage (sondé 3 secondes au plus, par D-Bus, sans bibliothèque du système) : jetons des comptes, secrets des plugins, clés de voix, jeton du serveur MCP, mot de passe du proxy, sous le service de l'app (`….escouade`, `….escouade.sandbox` pour une exécution isolée). Sans lui (pas de bus de session, pas de service, WSL, un serveur), le repli d'avant, que la fenêtre dit déjà : les jetons des comptes dans leur fichier lisible du seul propriétaire, les secrets d'un plugin dans un fichier choisi par l'utilisateur (voir *Les plugins : vue d'ensemble*). Un service apparu depuis : la ligne d'un secret de plugin propose « Déplacer vers le trousseau », rien n'est déplacé sans l'utilisateur.
- **Le mot de passe du proxy** n'est plus dans `settings.json` : au trousseau, avec sa migration au démarrage (voir *Réseau : proxy et certificats*).
- Escouade ne chiffre pas ses données au repos : elle s'en remet au chiffrement du disque du poste et aux droits du profil.

## Depuis ESC-650 (porté en 2.2 par ESC-690) : deux remplacements d'un même fichier, un à la fois

- **Les remplacements d'un même fichier par l'app passent un à la fois** : deux écritures au même moment (deux fils) écrivent chacune leur fichier temporaire en même temps, puis le mettent en place l'une après l'autre. Celles des autres fichiers ne les attendent pas. Seul le renommage attend, jamais l'écriture des données. Sous Windows, un renommage sur un fichier qu'un autre renommage était en train de mettre en place était refusé (« Accès refusé », os error 5), par `MoveFileExW` comme par le renommage ordinaire : sur une machine chargée, une écriture de l'état ou des réglages échouait de temps en temps.
- Un autre process qui écrit le même fichier au même instant (`escouade-plugin`) n'est pas tenu par ce tour.
