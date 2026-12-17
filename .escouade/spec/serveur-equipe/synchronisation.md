---
title: "La synchronisation des projets"
subject: "serveur-equipe"
sources: ["docs/TEAM-SERVER.md","crates/escouade-team/README.md","crates/escouade-team-crypto/README.md","crates/escouade-team-server/README.md"]
tickets: ["ESC-466","ESC-479","ESC-482","ESC-519","ESC-637","ESC-918"]
decisions: [168,173,178,199,371]
compared: null
---

# La synchronisation des projets

Chaque projet d'une équipe est un **journal d'opérations** : « créer le ticket X », « changer le titre de X », « déplacer X », « supprimer X », « écrire la page P, version 4 ». Chaque appareil le rejoue dans sa **copie locale**, que l'interface lit : jamais le serveur. Tout se lit hors ligne, et tout s'écrit hors ligne, sauf la prise d'un ticket (TS-6). Le Kanban d'équipe (TS-6) et les docs sur le serveur (TS-9, voir « Les docs d'un projet d'équipe ») s'appuient dessus ; ce ticket n'a pas d'écran.

## Un projet de toute l'équipe, ou de quelques membres

- **De toute l'équipe** : ses opérations sont chiffrées sous la clé du projet de l'époque de l'équipe. Sa première opération dit qu'il est de toute l'équipe : un appareil qui le suit le sait avant d'y écrire.
- **Gardé à quelques membres** (par un administrateur) : il a **son propre groupe MLS**, dont les feuilles sont les appareils de ces membres seuls. Un membre de l'équipe hors de ce groupe ne lit rien du projet.
  - Un appareil y entre par son KeyPackage, qu'il publie dans le flux de l'équipe ; il n'y entre que si c'est un appareil de l'équipe et que son membre a accès.
  - Tout appareil du projet tient son groupe au pas de l'équipe : il ajoute les nouveaux appareils de ses membres, il retire ceux qui ont quitté l'équipe.
  - Seul un administrateur de l'équipe change qui a accès. Une invitation peut donner l'accès à des projets : le membre invité y entre une fois dans l'équipe.
  - Un appareil ajouté plus tard lit ce qui a été écrit avant lui, par les liens d'historique du groupe du projet.

## Une opération

- Elle porte son auteur (le membre, l'appareil, la clé de sa feuille), sa place dans la chaîne de son appareil (son rang et l'empreinte de l'opération d'avant du même appareil), la tête du journal des membres que son auteur connaissait, et son horodatage.
- Elle est signée par la feuille de son auteur, puis chiffrée sous la clé de son époque.
- Le serveur lui donne un numéro d'ordre par projet, la garde et la diffuse en direct.
- **Ce que voit le serveur** : l'époque, la taille, l'heure et l'appareil qui l'envoie. Jamais le projet en clair, l'objet, le champ, la valeur, la feuille de l'auteur, sa chaîne ou son horodatage.

## La fusion, champ par champ

- **Le dernier qui écrit gagne**, champ par champ, sous une **horloge hybride** (HLC) : l'heure de l'appareil, un compteur, puis l'appareil. Une écriture faite après en avoir vu une autre gagne sur elle, quelles que soient les horloges. Une horloge trop en avance ne fait pas avancer celle des autres de plus d'une heure.
- **Le conflit gardé** : deux écritures d'un champ faites depuis la même valeur sont concurrentes. Celle qui perd est gardée, pour que TS-6 la montre (« Bob a changé le titre en même temps · Reprendre le mien »).
- **Une suppression est définitive**, quoi qu'on écrive ensuite dans l'objet.
- **Une page de spec va en versions entières**. Deux versions faites depuis la même base sont deux têtes, gardées ; chaque appareil retrouve la version dont elles viennent toutes deux et les fusionne à trois voies (TS-9).
- **Un compteur** (TS-9 : les numéros des décisions acceptées) : une opération demande un numéro pour un objet ; le numéro est la place de cette demande parmi celles du compteur, dans l'ordre du serveur, après le plus haut donné avant. Il n'est donné qu'une fois tout le journal lu jusqu'à elle : chaque copie donne le même, et jamais deux fois. Un numéro donné tel quel (un import) est gardé s'il est libre.
- Quel que soit l'ordre d'arrivée des opérations, toutes les copies finissent pareilles.

## La copie locale

- SQLite, dans le dossier `teams` des données, un fichier par projet de chaque équipe. Elle est en clair sur le disque, comme le Kanban local de `.escouade/` ; les clés et l'état MLS restent dans l'état chiffré de l'équipe.
- Elle garde le journal et se reconstruit depuis lui (et depuis le dernier instantané).
- **Reprise après coupure** : un appareil reprend la lecture au dernier numéro vu.

## La file d'envoi hors ligne

- Ce que l'appareil écrit s'applique à sa copie tout de suite et attend dans une file, dans son ordre. Les opérations partent au retour du réseau, une à une, chacune chiffrée à l'époque du moment : un membre parti entre-temps ne lit pas ce qui était en attente.
- Une opération dont la réponse s'est perdue est renvoyée, et comptée une fois.
- **L'état « Hors ligne · 3 changements en attente »** est donné par le cœur (`team_sync_status`) ; TS-4 et TS-6 l'affichent. Une lecture de l'équipe que le serveur ne reçoit pas met l'état « hors ligne » aussi.

## Le serveur qui ment

- **Rejouer** une opération déjà lue, **en réordonner** deux d'un même appareil, **en retirer** une : la chaîne de l'appareil le montre.
- **Taire** une opération que l'appareil a envoyée : l'appareil attend chacune des siennes à son numéro.
- **Forger** une opération, ou **changer sa signature** : elle ne s'ouvre pas, ou n'est signée par aucune feuille de son époque.
- **Revenir en arrière**, ou **changer une entrée déjà lue** : l'appareil relit la dernière entrée lue avant de lire plus loin. Une entrée que le serveur déclare retirée par son opérateur ne l'arrête pas, et cette déclaration n'est signée par personne de l'équipe : un serveur malveillant peut donc taire l'alerte.
- **Une opération qui cite une autre tête** du journal des membres : c'est la fourche (voir « Le client de l'équipe »).

Dans tous ces cas, l'appareil s'arrête et le dit, comme pour la fourche : « Le serveur a rejoué, réordonné, retiré ou forgé une opération d'un projet de l'équipe », et il n'envoie plus rien à l'équipe tant qu'une lecture n'a pas réussi. Un **instantané** qui ne s'ouvre pas n'arrête pas l'appareil : il est écarté (voir plus bas).

## Les instantanés

- Au-delà de 10 000 entrées depuis le dernier, un appareil de l'équipe écrit un **instantané** chiffré et signé de l'état du projet, avec la chaîne de chaque appareil et les numéros donnés.
- **Le serveur n'oublie rien à sa pose** (SR2-01). Il garde les opérations que couvre l'instantané pendant **30 jours**, puis les oublie ; il garde les commits du groupe du projet. Il ne les oublie jamais tant qu'un appareil a signalé l'instantané comme illisible. Il garde aussi les instantanés d'avant, tant que le dernier n'a pas pris la place du journal.
- **Pas d'instantané sur les flux de l'équipe** : la liste des projets, les réglages imposés, les propositions, les coûts, le store privé et le coupe-circuit. Leurs entrées sont signées par leurs auteurs, et le serveur refuse tout instantané sur ces flux, à un administrateur comme à un membre.
- Un nouvel appareil, ou un appareil resté absent au-delà, part du dernier instantané. Il en vérifie la signature, la tête et son numéro. Il vérifie aussi que chaque chaîne va au moins aussi loin que ce qu'il a lu, et que ses propres opérations reçues par le serveur y sont.
- **Un appareil déjà au-delà vérifie une fois** chaque nouvel instantané : il doit s'ouvrir, et n'avancer aucune chaîne plus loin que ce que l'appareil a lu. Un instantané douteux est ainsi signalé avant que le serveur n'oublie le journal.
- **Un instantané qui ne s'ouvre pas est écarté**, sans alarme qui arrête l'équipe. C'est un instantané fait d'octets de personne, scellé à une époque que l'équipe n'a jamais atteinte (une fois l'équipe relue), ou dont l'état oublie ce que l'appareil a lu. L'appareil :
  - le signale au serveur, qui garde alors le journal et prévient les administrateurs ;
  - ne le reprend plus, et lit l'instantané d'avant, ou le journal tant qu'il est là ;
  - note une alerte, montrée en tête de Membres, dans la fenêtre de l'équipe : le projet, le numéro, l'appareil qui l'a posé (et le rôle de son membre), et quand.
- **Les administrateurs** voient en tête de Membres chaque instantané qu'un appareil a signalé, avec l'appareil qui l'a posé. Ils le retirent du serveur par « Retirer l'instantané » : l'instantané d'avant et le journal reprennent sa place sur tous les appareils. Le serveur refuse de retirer celui sur lequel le flux a déjà été élagué, puisque ses opérations sont parties. Un membre masque l'alerte (« Masquer »).

## La rotation

Après le départ d'un membre de l'équipe, les nouvelles opérations sont à l'époque suivante : celle de l'équipe pour un projet de toute l'équipe, celle de son groupe pour un projet gardé à quelques membres. L'ancien membre ne lit plus rien de nouveau. L'historique n'est pas rechiffré (C8-A).

## Le direct

L'app tient pour chaque équipe sa connexion en direct au serveur. Une entrée nouvelle de l'équipe ou d'un projet, une connexion revenue ou des trames perdues déclenchent une lecture de l'équipe, puis de ses projets suivis, en moins d'une seconde. La relecture de l'app toutes les 15 s ne sert plus que si la connexion en direct ne passe pas.

**Une lecture sobre (ESC-615).** Une lecture de fond (la relecture, une trame du direct) lit le flux de l'équipe, puis seulement les flux que le direct a nommés depuis la précédente : un projet, les coupe-circuits, les réglages, les coûts, l'audit, le fil. Elle relit tout à la connexion du direct, après des trames perdues, après une lecture qui a échoué, sans direct, et au moins toutes les minutes. Une lecture demandée par un geste lit tout. Le fil de l'Overseer d'équipe n'est lu par la machine que quand le direct le nomme (ou au plus tard à cette minute), par un poste que quand son écran est ouvert. Mesuré avant, dans l'e2e de l'Overseer d'équipe : 23 à 26 requêtes par seconde par appareil, dont 16 relisaient des flux sans rien de neuf, au-delà des 20 par seconde que le serveur laisse à un appareil.

**Un 429 est respecté.** Le serveur refuse un appareil ou une adresse au-delà de son plafond (`429 rate_limited`, avec `Retry-After`). L'appareil attend alors ce délai, et plus longtemps à chaque refus de suite (1 s, 2 s, 4 s… jusqu'à 1 min), sans rien redemander : une lecture de fond pendant ce temps échoue sur place, et la suivante relit tout. Un geste (prendre un ticket, écrire au fil, l'activer, « Faire entrer » quelqu'un) et une écriture attendent le délai et renvoient, 30 s en tout, avant de dire l'échec.

## Les droits par projet sur le serveur (TS-6)

Jusqu'à TS-6, le serveur servait un projet à tout appareil de l'équipe, et seule la clé protégeait un projet gardé à quelques membres. Il sait désormais quels appareils ont accès à chaque projet, et ne sert, ne prend une écriture, une prise ou une clé, ni ne diffuse une trame qu'à ceux-là ; un appareil sans accès reçoit `403 no_access`, et le client le dit « Cet appareil n'a pas accès à ce projet de l'équipe ». Un projet de toute l'équipe est ouvert à tous ses appareils ; un administrateur dit au serveur les appareils d'un projet gardé avant d'y écrire, puis à chaque changement de son groupe. Ce qui reste de confiance est dit dans *Le Kanban d'équipe*.

## Ce que l'appareil lit du serveur, borné (TS-18)

Un serveur qui ment ne fait pas non plus allouer sans borne l'appareil qui le lit : une réponse annoncée plus longue que 32 Mio (une page d'un flux, un fichier ou un instantané, et leur enveloppe) est refusée avant d'en lire un octet, une réponse sans longueur dès qu'elle la dépasse, et un message de la connexion en direct de plus de 4 Mio la ferme ; l'appareil le prend comme un serveur qui ne répond pas. Une lecture essaie au plus 16 instantanés illisibles à la suite avant de lire le journal. Ce que vérifient les cibles de fuzzing de ces lectures (la convergence, les signatures fausses, les fourches et les retours en arrière, les instantanés) est dans `docs/TEAM-SERVER.md` §14 et le README d'`escouade-team`.

## Des instantanés signés (PR #71)

Un instantané porte les opérations qui font l'état du projet, chacune telle que son auteur l'a signée, plutôt qu'un état que l'appareil qui le pose pourrait écrire au nom d'un autre. Un appareil qui part d'un instantané vérifie chaque signature, la chaîne complète de chaque appareil jusqu'au numéro annoncé, et que chaque numéro répond à une demande. L'état est compressé (deflate, 512 Mio au plus une fois décompressé). Un instantané d'avant la 2.3 est écarté et le journal est lu à la place. Si le journal du projet a déjà été élagué, un nouvel appareil ne peut plus le lire. Un appareil qui n'a pas toutes les opérations signées laisse un autre poser l'instantané.

Un « Welcome » de projet n'est accepté que d'un administrateur de l'équipe, ou du membre qui ajoute son propre appareil. Une offre de passage n'est crue que si chacun de ses champs a été écrit par l'appareil qu'elle nomme et pour la prise de son ticket. Une clé de ticket reçue de l'équipe ne sert de nom de dossier qu'après nettoyage.
