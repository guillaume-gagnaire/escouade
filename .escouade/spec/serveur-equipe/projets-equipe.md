---
title: "Les projets de l'équipe"
subject: "serveur-equipe"
sources: ["docs/TEAM-SERVER.md §5, §2.2, §2.6, §2.7, §3.8, §14, §16 (TS-8, TS-7, TS-18)","docs/TEAM-UX.md §1, §5, §7 (TU-1, TU-3, TU-4, TU-5, TU-8)","docs/TEAM-MULTI.md §2, §11 (MT-0)","crates/escouade-team/src/catalog.rs, crates/escouade-team/src/proposals.rs, crates/escouade-team/src/fuzzing/catalog.rs","src-tauri/src/team_projects.rs, src-tauri/src/teams_catalog.rs, src-tauri/src/teams_views.rs, src-tauri/src/teamjoin.rs, src-tauri/src/teamshare.rs, src-tauri/src/teampropose.rs","src/components/inbox/TeamProjectAsk.svelte","src/components/team/ShareButton.svelte, src/components/team/ShareBubble.svelte, src/lib/team-share.svelte.ts","src-tauri/src/teamhome.rs","src/components/team/TeamProjects.svelte, src/components/team/TeamClone.svelte, src/lib/team-projects.ts"]
tickets: ["ESC-480","ESC-493","ESC-519","ESC-60","ESC-62","ESC-63","ESC-64","ESC-67","ESC-858","ESC-919"]
decisions: [186,194,199]
compared: null
---

# Les projets de l'équipe

La liste des projets d'une équipe, **chiffrée par la clé d'équipe** : le serveur d'équipe n'en lit ni les noms ni les adresses. Ses administrateurs la tiennent ; chaque membre la lit, voit les projets déjà sur son poste et clone les autres d'un clic. Le code reste chez son hébergeur : le serveur d'équipe ne donne aucun accès git et ne garde aucun identifiant git.

## Un projet de la liste

- **Son nom, sa couleur et son logo** : proposés, changeables sur le poste. Le logo est une image PNG, JPEG ou WebP (256 Kio au plus), jamais un SVG.
- **Ses dépôts** : une adresse chacun, et pour un projet à plusieurs dépôts (ESC-169) le dossier de chacun dans le projet (par défaut, la fin de son adresse). L'hébergeur se lit à l'adresse (GitHub, GitLab, Bitbucket, Azure DevOps, Codeberg, sinon son hôte).
- **Sa branche par défaut** : vide, celle du dépôt.
- **Qui y a accès** : toute l'équipe, ou certains membres. Un membre qui n'en est pas voit le projet « Réservé à d'autres membres de l'équipe », sans « Cloner ».
- **Son Kanban** (TS-7) : l'identifiant du journal de son Kanban d'équipe (32 chiffres hexadécimaux), chiffré avec le reste de l'entrée. Vide : pas de Kanban connu ; c'est le cas de toute entrée écrite avant TS-7, qui se lit comme avant. Le formulaire de l'administrateur le garde tel quel quand il change le reste de l'entrée.

## Qui l'écrit

- **Un administrateur** ajoute un projet, le change (entier) et le retire ; ses clones restent sur les postes. Un membre la lit.
- Un membre ne peut pas l'écrire : son app refuse avant l'envoi, le serveur (qui connaît les rôles) refuse une entrée d'un membre dans la liste, et chaque appareil refuse à la lecture une entrée qui n'est pas d'un administrateur.
- Un projet ajouté par un administrateur parti depuis reste dans la liste : un administrateur encore là le réécrit pour qu'un membre arrivé après le lise.
- Un nouvel administrateur écrit la liste une fois que le serveur connaît son rôle (porté par l'appareil d'un administrateur à sa lecture suivante de l'équipe).
- **Le Kanban d'un projet de la liste** est écrit dans son entrée par l'administrateur qui partage ce Kanban (« Partager son Kanban avec l'équipe »). Un membre qui le partage le **propose** : sa proposition va dans un flux de l'équipe à part (scellé par la clé d'équipe, signé par sa feuille, ouvert à toute l'équipe) ; l'écran d'un administrateur la montre sous le projet (« Un membre propose son Kanban pour ce projet : <identifiant> ») avec **« Inscrire le Kanban »**, qui écrit l'entrée. Une proposition qu'aucune feuille de l'équipe n'a signée est refusée à la lecture ; une proposition n'est jamais appliquée sans ce geste.

## Ce qui vient de l'équipe n'est pas de confiance aveugle

- **Seules les adresses `https://` et ssh** (`ssh://…` ou `git@hôte:chemin`) entrent dans la liste. Refusées, à l'écriture comme à la lecture : `file://`, `http://`, `git://`, les autres transports de git (`ext::…`), une adresse ou une partie de chemin qui commence par un tiret (une option de git glissée), un chemin local (`C:\…`, `/…`, `./…`, `~`, un partage `\\serveur`), une adresse qui porte un mot de passe ou un jeton, un espace ou un caractère de contrôle. Un projet dont une adresse, un dossier, la branche, le logo ou le Kanban ne passe pas est refusé entier, et l'écran dit pourquoi (« La liste refuse ce projet : … »).
- **L'adresse est montrée entière avant le clone**, et le clone la relit dans la liste (jamais dans la fenêtre), la revérifie et la donne à git après `--`.
- **Le dossier proposé pour un clone n'est jamais caché** : quand il vient de la fin de l'adresse, les points et les tirets de tête en partent (une adresse `…/.ssh` propose `ssh`, jamais le `.ssh` du dossier parent). Le fuzzing de la liste l'a trouvé (TS-18).
- **Un nom ou un logo de la liste ne remplace jamais ceux d'un projet déjà sur le poste** : l'écran dit « Ici « site », dans la liste « Site ACME » : ton nom et ton logo restent. »
- **Un serveur qui ment** : comme pour le fichier d'équipe, l'appareil relit la dernière entrée lue avant de lire plus loin ; une entrée disparue ou changée arrête la lecture, l'écran le dit, « Réessayer » relit. Rien n'est écrit sous l'alarme. Un serveur qui cache une proposition empêche seulement un administrateur de la voir : il peut toujours inscrire le Kanban lui-même.

## « Projets de l'équipe »

L'onglet Projets de la fenêtre de l'équipe, qu'ouvre la tuile de l'équipe dans la barre des projets (TU-5). Il finit par « Pour partager un de tes projets : le bouton « Partager » de sa barre de titre. » et donne l'Overseer de l'équipe.

- **Sur ce poste** : les projets de la liste dont un dépôt est déjà cloné ici, avec « Rattacher à l'équipe » tant qu'il n'est pas un projet de l'équipe, puis « Projet de l'équipe » ; « Ouvrir ». Un projet d'une autre équipe le dit.
- **À cloner** : les autres, chacun avec ses adresses entières, sa branche, qui y a accès, et « Cloner ».
- Sous chaque projet, son Kanban : « Kanban de l'équipe rejoint » (ce poste le suit), « Kanban de l'équipe inscrit », ou « Pas encore de Kanban de l'équipe » ; « Ce poste suit un autre Kanban que celui de la liste » quand c'est le cas (il n'en change pas de lui-même).
- **L'administrateur** : « Ajouter un projet », « Modifier », « Retirer » (après confirmation), « Inscrire le Kanban » proposé par un membre. Le formulaire : nom, dépôts (adresse, et dossier quand il y en a plusieurs), branche par défaut, couleur, logo, accès (toute l'équipe ou certains membres).
- Le nombre d'entrées refusées à la lecture est dit.

## Un projet déjà cloné

- **Il se reconnaît à l'adresse d'un remote d'un de ses dépôts**, telle qu'elle est configurée : https et ssh, avec ou sans `.git`, avec ou sans port ni utilisateur, l'hôte en n'importe quelle casse, sont la même adresse. Sur un hôte connu (GitHub, GitLab, Bitbucket, Azure DevOps, Codeberg), la casse du chemin ne compte pas non plus ; ailleurs, elle compte.
- **« Rattacher à l'équipe »** en fait un projet de l'équipe (ce que l'équipe impose et recommande vaut pour lui, page « Le .escouade.yml d'équipe »), sans nouveau clone. Jamais de lui-même : par le geste du membre. Le rattachement (TS-7) :
  - **rejoint le Kanban de l'entrée**, quand elle en nomme un, sans identifiant à copier ; ses tickets d'avant restent sur ce poste jusqu'à « Verser à l'équipe » (page « Le Kanban d'équipe ») ;
  - **écrit la clé `team` du `.escouade.yml` du dépôt** (l'adresse du serveur, l'id de l'équipe, l'id du projet dans la liste, le nom de l'équipe : rien de secret), et le dit : « la clé « team » est écrite dans .escouade.yml. Commite-la : qui ouvrira le dépôt saura qu'il est de l'équipe. » Escouade ne commite rien. Décoché de l'équipe, le projet perd cette clé quand elle nomme cette équipe.
- Dans les réglages de l'équipe, la case « projet de l'équipe » reste pour les projets dont le dépôt n'est pas dans la liste ; ceux de la liste se rattachent dans « Projets de l'équipe », ce que l'écran dit. La case rattache de la même façon (clé `team` écrite, sans id de projet de la liste).

## « Cloner »

- « Cloner » ouvre l'assistant « Nouveau projet » sur le clone : le titre « Cloner « Acme API » de l'équipe ACME », chaque adresse entière, la branche, et « Le clone passe par tes comptes sur l'hébergeur de code (tes identifiants git, tes clés ssh) : le serveur d'équipe ne donne aucun accès et ne garde aucun identifiant ».
- Le dossier : « Dans le dossier » (par défaut, celui qui tient le plus de projets du poste) et « Nom du dossier » (le nom du projet fait nom de dossier ; un nom qui n'en donne aucun prend la fin de l'adresse, sans ses points ni ses tirets de tête, sinon « projet »). Le dossier et les worktrees restent sur le poste. Un dossier qui existe et n'est pas ce clone est refusé.
- **Le clone passe par git et les comptes du membre** (ses identifiants, son gestionnaire d'identifiants, ses clés ssh), à la branche de la liste quand elle en a une.
- **Sans accès**, l'assistant le dit sous le dépôt : « Demande l'accès à acme/api sur GitHub ».
- **Un projet à plusieurs dépôts** les clone tous, chacun dans son dossier, et dit lequel manque (« 1 dépôt manque : le projet attend qu'il soit cloné ») ; « Réessayer » ne clone que ce qui manque. Un clone arrêté en route ne laisse pas de dossier.
- Une fois tout cloné, l'assistant continue sur le dossier (« Cloné dans … Le projet sera un projet de l'équipe ACME. ») avec le nom, la couleur et le logo de la liste proposés ; le projet créé est rattaché à l'équipe comme ci-dessus : **son Kanban est celui de la liste, avec ses tickets, sans identifiant à copier**. Les tickets des fichiers `.escouade/tickets/` du clone, s'il en a, sont ceux du Kanban de l'équipe (même id) : jamais en double.

## Partager un projet en un geste

Le cœur fait d'un projet du poste un projet de l'équipe en un geste, après un seul aperçu (TU-1, `docs/TEAM-UX.md`). Dans la fenêtre, c'est le bouton « Partager » de la barre de titre, pour le projet ouvert (TU-4).

- **Le bouton** se lit du seul état du poste, sans appel au serveur : absent sur un poste d'aucune équipe ; « Partager » pour un projet du poste ; une fois partagé, le nom de l'équipe et les visages des membres (ceux que nomment ses tickets, toi d'abord, les autres comptés). La tuile du projet porte alors la plaque de l'équipe. À 1024, les boutons qui le suivent ne gardent que leur icône.
- **Sa bulle**, avant le partage : « Rien que toi · pour l'instant », l'équipe (un choix si le poste est dans plusieurs), « Partager avec Acme » pour un administrateur, et la ligne « Part chez Acme : les tickets, la spec, les décisions, les documents et la mémoire, chiffrés sur ce poste. Reste ici : le code (il reste dans Git), les conversations, les comptes, les pièces jointes. » Ce qui bloque est listé avec sa raison.
- **« Voir le détail »** : les quatre étapes, l'adresse lue (un choix entre les remotes s'il y en a plusieurs), ce qui est versé, coché (les tickets, les docs), qui y a accès, et « Rien ne part avant « Partager ». »
- **Pendant le geste**, les quatre étapes se cochent une à une ; un arrêt dit « Arrêté à « <étape> » : <erreur> » et offre « Reprendre le partage ». Un arrêt d'une autre session est dit par une bande dans la bulle, avec le même bouton.
- **Une fois partagé** : qui y a accès, ce qu'il reste (`.escouade.yml` avec « Voir le diff » et « Commiter… », qui ouvre le commit de l'app ; `.escouade/tickets/` figé, avec « Copier git rm -r -- .escouade/tickets »), « Inviter dans Acme » pour un administrateur et « Ouvrir Acme ». `Échap` ferme la bulle (le détail revient d'abord à la bulle), le focus revient au bouton.


- **L'aperçu** (`team_share_preview`) :
  - l'adresse du dépôt, **lue de l'`origin`** ; sans `origin` en https ou ssh, le premier remote qui l'est. Chaque remote est montré, avec ce qui le rend utilisable ou non (un chemin local, un `file://` ne l'est pas). On en choisit un autre dans l'aperçu ; jamais une adresse tapée : celle choisie doit être celle d'un remote du dépôt ;
  - ce que verserait « Verser à l'équipe » : les tickets de `.escouade/tickets/`, ceux du poste, les docs et la mémoire, comme dans l'aperçu du versement ;
  - le nombre de membres de l'équipe, et si le poste en est administrateur ;
  - l'entrée de la liste qui tient déjà le projet, s'il y en a une, et si le partage est fait ;
  - **ce qui bloque, avec sa raison** : un projet privé (« il ne quitte pas ce poste »), pas de remote https ou ssh (« l'équipe ne saurait pas où le cloner »), un membre (« Seul un administrateur d'Acme partage un projet »), un poste hors de l'équipe, un projet déjà d'une autre équipe. Une équipe qui garde ses docs dans le dépôt ne bloque que les docs : le reste part.
- **Le geste** (`team_share`) enchaîne quatre étapes : **ajouter à la liste** (l'entrée au nom du projet, à l'adresse choisie), **rattacher** (la clé `team` du `.escouade.yml` nomme l'entrée), **inscrire le Kanban** (celui que la liste nomme, sinon un nouveau journal écrit dans l'entrée), **verser** (les tickets cochés, et les docs quand l'équipe n'en a pas encore).
  - **Chaque étape se rejoue sans doublon** : elle regarde ce qui est fait avant d'agir. Un projet que la liste tient déjà (par un de ses remotes) n'y est pas écrit deux fois ; un Kanban déjà inscrit n'est pas recréé ; un ticket déjà versé ne l'est pas deux fois. Rejouée, une étape dit « déjà fait ».
  - **L'avancement est émis étape par étape** (l'événement `teamShare` : en cours, fait, déjà fait, arrêté avec son erreur).
  - **Un arrêt** (hors ligne, refus du serveur) garde l'état du geste sur le poste : les étapes faites, celle qui s'est arrêtée et pourquoi. « Reprendre le partage » (`team_share_resume`), ou le geste refait, reprend là, avec les mêmes choix. Fini, cet état s'efface.
- **Ce qui reste à l'utilisateur est rendu, jamais fait** : commiter `.escouade.yml` (son diff est donné), et retirer `.escouade/tickets/` du dépôt (les fichiers suivis par git sont nommés, avec `git rm -r -- .escouade/tickets`). Escouade ne commite ni ne retire rien.
- **Un membre ne partage pas** un projet que la liste ne tient pas : l'aperçu le dit et le geste est refusé, rien ne part. **Il le propose** (ci-dessous). Une fois sa proposition acceptée, la liste tient le projet avec son Kanban : le geste lui est permis, et sa première étape dit « déjà fait ».

## Ramener un projet en local

Le chemin inverse du partage (MT-0, `docs/TEAM-MULTI.md` §11) : un projet de l’équipe revient dans son dossier, et son Kanban redevient local. Il sert avant le passage à un serveur d’équipe de protocole 2, qui ne relit pas ceux d’avant ; il marche contre un serveur de protocole 1. Dans la fenêtre, c’est « Ramener en local » de la bulle « Partager », une fois le projet partagé, pour **tout membre**.

- **La confirmation** (`team_home_preview`) dit, avant d’agir, ce qui est écrit dans le dossier (le nombre de tickets et leur dossier, les pages de spec, décisions et documents, les souvenirs avec leur provenance, les tickets « Ne pas partager » qui restent sur le poste, la clé `team` de `.escouade.yml` qui part) et **ce qui se perd** : l’historique des opérations du journal (le Kanban garde son état, pas chaque changement), les prises en cours, les commits nuls et les invitations, les coûts envoyés, le fil de l’Overseer d’équipe, et les images et fichiers des tickets d’un collègue (ils n’ont jamais quitté son poste). `Échap` ou « Annuler » revient à la bulle sans rien faire.
- **Le geste** (`team_home`) lit **la seule copie du poste**, jamais le serveur : le Kanban de l’équipe tel que le poste le tient (à jour en direct), la mémoire que ce membre en lit avec sa provenance, et la spec, les décisions et les documents d’avant Docs B5 restés dans la copie de l’équipe. Il écrit :
  - chaque ticket de l’équipe en `.escouade/tickets/<id>.yml` (le format partagé par git), **son id gardé** : celui du fichier dont il avait été versé, sinon un id tiré de son objet dans le journal, le même à chaque passage. Sa clé, sa colonne, son texte, ses critères, et les images et fichiers que le poste en a vont avec ; un fichier figé par le partage est réécrit, dégelé ;
  - la spec, les décisions et les documents sous `.escouade/`, là où le projet n’en a pas : rien n’est écrasé, un fichier que le projet a autrement reste tel quel ;
  - chaque souvenir dans `.escouade/memory/`, avec en dernière ligne sa provenance : l’équipe, qui l’a écrit (à la main, versé du dépôt, ou par quel agent, son ticket, son harness et son modèle), quand, s’il était accepté ou seulement proposé, et si l’agent avait lu des données de tiers.
- **Puis le Kanban redevient local** : le projet n’est plus d’aucune équipe, ses tickets sont ceux de ses fichiers (créés par ce membre), ceux « Ne pas partager » redeviennent des tickets du poste, la clé `team` de `.escouade.yml` part quand elle nomme cette équipe. Rien n’est commité : git montre ce qui change.
- **Le serveur n’est pas touché** : ni lu, ni écrit, ni rien retiré ; aucune prise n’est rendue, la liste de l’équipe ne change pas. Un serveur injoignable n’arrête pas le geste.
- **Refaire le geste ne double rien** : les tickets sont rangés par leur id, les souvenirs par leur nom ; ce qui est déjà là pareil n’est pas réécrit. Une fois le projet local, le geste est refusé (« son Kanban est déjà local »).

## Un membre propose un projet entier

Un membre propose un projet du poste à l'équipe ; un administrateur l'accepte ou le refuse dans « À toi » ; acceptée, le poste du membre le partage seul (TU-3, `docs/TEAM-UX.md` §1).

- **Dans la fenêtre** (TU-8), la bulle « Partager » d'un membre dit « Proposer à Acme » à la place de « Partager avec Acme », dans la bulle comme dans le détail, quand seule la règle « un administrateur partage » arrête le geste et que la liste ne tient pas le projet. Cette règle n'est alors pas listée dans ce qui bloque ; le détail dit « Rien ne part avant la réponse d'un administrateur. » La proposition prend ce que le détail coche.
- La bulle dit ensuite où elle en est : « Proposé à Acme · en attente », « Accepté par Acme · le partage suit », « Refusé par Acme : <raison> » (ou « Refusé par Acme »). Refusée, « Proposer à Acme » revient. Une erreur du serveur est dite, et le bouton reste.


- **La proposition** (`team_share_propose`) est une entrée du flux des propositions de l'équipe, scellée sous la clé d'équipe et signée par l'appareil du membre, comme la proposition d'un Kanban. Elle porte :
  - le nom du projet et l'adresse de ses dépôts, lue de leurs remotes comme pour le partage (l'`origin`, ou un autre remote choisi ; jamais une adresse tapée) ;
  - le préfixe de ses tickets, pour son Kanban ;
  - ce que l'aperçu coche, **en nombres** : les tickets, les pages de la spec, les décisions, les documents, les souvenirs. **Jamais les tickets eux-mêmes**, ni leurs titres ;
  - le nom que le membre se donne (« Ton nom »), déclaré : l'appareil qui a signé dit qui c'est.
- **Rien ne part avant l'accord** : ni ticket, ni doc, ni entrée dans la liste, ni clé `team` dans `.escouade.yml`. Le poste garde la proposition et le choix de l'aperçu (les tickets cochés compris). Proposer de nouveau rend la proposition qui attend, sans la doubler.
- **Chez les administrateurs**, la proposition arrive dans « À toi » (« Bob Durand propose « api » »), avec son aperçu : le nom, l'adresse, ce qui partira. Elle compte dans la pastille de l'équipe (`projectProposals` de la vue de l'équipe). Trois gestes, d'un administrateur seul (aucun agent ne la prend en charge ni ne la coche) :
  - **« Accepter »** : un journal du Kanban est fait pour toute l'équipe, et le projet est écrit dans la liste avec lui ;
  - **« Restreindre l'accès… »** : la même chose, le Kanban et l'entrée gardés aux membres choisis. Le membre qui propose en est toujours, et l'administrateur qui répond aussi : qui fait un projet restreint y a accès ;
  - **« Refuser »**, avec une raison facultative.

  Un projet que la liste tient déjà (par un de ses dépôts) n'y est pas écrit deux fois : l'acceptation nomme cette entrée.

  **La ligne reste pendant une lecture de l'équipe** (ESC-919), longue avec un serveur lointain : « À toi » montre ce que le poste a lu en dernier, et un geste attend la fin de la lecture au lieu de dire la proposition réglée ailleurs. Elle part une fois la réponse lue, d'ici ou d'ailleurs, et dès que l'équipe est quittée, retirée du poste ou effacée.
- **Proposer et répondre attendent un serveur qui demande de patienter** (429), au lieu d'échouer.
- **La réponse** est une entrée du même flux. Elle ne compte que signée par un administrateur, jamais par l'auteur de la proposition : un membre qui accepte (sa proposition ou une autre) est refusé, et une réponse écrite à la main par un membre n'est pas lue. La première réponse lue est la seule.
- **Après la réponse**, à la lecture suivante de l'équipe :
  - **acceptée**, le poste du membre fait le partage seul, avec le choix qu'il avait gardé : rattacher, suivre le Kanban, verser. Il le dit (« Acme a accepté « api » : il est partagé. »). Hors ligne, il reprend à une lecture suivante, au plus une fois par minute ; un partage arrêté est dit, et sa raison écrite dans le journal de l'app ;
  - **refusée**, il le dit avec la raison (« Acme a refusé « api » : … »), et l'aperçu du partage la montre jusqu'à ce que le membre propose de nouveau.

## Ce que voit le serveur

Qu'une entrée de la liste est écrite, par quel appareil, sa taille et son heure ; de même pour une proposition. Jamais un nom, une adresse, une branche, un hôte, un Kanban, ni qui a accès ; il ne sait même pas quelles entrées parlent du même projet.
