---
title: "Le client de l'équipe"
subject: "serveur-equipe"
sources: ["docs/TEAM-SERVER.md","crates/escouade-team/README.md","crates/escouade-team-crypto/README.md","crates/escouade-team-server/README.md"]
tickets: ["ESC-908","ESC-871","ESC-458","ESC-461","ESC-466","ESC-471","ESC-632","ESC-635","ESC-862","ESC-867","ESC-918"]
decisions: [168,173,178,288,330]
compared: null
---

# Le client de l'équipe

Ce que fait Escouade, sur chaque appareil, pour être dans une équipe d'un serveur d'équipe : la crate `escouade-team`, sur MLS (RFC 9420). Elle est branchée dans l'app : le trousseau de l'app, son réseau (proxy et certificats), le dossier `teams` des données. Créer une équipe, y inviter et y entrer : voir « Entrer dans une équipe » et « Plusieurs équipes sur un serveur ». La synchronisation des projets (le journal d'opérations, la copie locale, la file d'envoi hors ligne) : voir « La synchronisation des projets ».

## Le compte et ses équipes

- Sur un serveur d'équipe (protocole 2), un appareil a un compte, et ce compte est dans une ou plusieurs équipes du serveur. La première entrée sur un serveur crée le compte et la clé de l'appareil pour ce serveur ; une entrée suivante dans une autre équipe du même serveur la réutilise : elle signe l'entrée avec la session déjà ouverte, et le serveur ajoute l'équipe au compte.
- Chaque équipe garde le sien : ses clés MLS (sa feuille, l'état chiffré de son groupe), sa tuile, sa fenêtre, ses projets, son dossier sous `teams`. Rien d'une équipe ne passe dans une autre : chaque requête nomme son équipe (`/v2/teams/{équipe}/…`), et un objet signé ou un commit d'une autre équipe ne s'ouvre pas sous ses clés.
- L'app lit le compte d'un serveur (ses appareils, ses équipes, celles présentes sur ce poste) par `/v2/me`.
- **Un appareil s'ajoute au compte une fois pour toutes ses équipes** : un code court, six mots comparés, puis un commit « ses propres appareils » dans chaque équipe ; les empreintes épinglées des serveurs passent par ce canal, sans TOFU. Voir « Plusieurs équipes sur un serveur ».
- **Retirer un serveur** efface d'ici ses clés et les équipes de ce serveur sur ce poste. Le compte, lui, reste dans ses équipes : les autres appareils du compte n'en sont pas touchés.

## L'équipe est un groupe MLS

- Chaque appareil d'un membre est une feuille du groupe. Le registre de l'équipe (genèse, rôles, clé de secours, clé de séquestre) est dans le groupe, et seul un commit le change.
- Avant de le fusionner, chaque appareil vérifie chaque commit : MLS d'abord, puis les règles de l'équipe. Un administrateur ajoute et retire ; un membre n'ajoute ou ne retire que ses propres appareils ; seule la clé de secours entre de l'extérieur. Le journal des membres est ce groupe vérifié.
- Le contenu de chaque objet est chiffré sous la clé de son projet et de son époque, et signé par son auteur.
- Un projet gardé à quelques membres a son propre groupe MLS, dont les feuilles sont les appareils de ces membres (voir « La synchronisation des projets »).

## Les clés au trousseau

- Les clés de l'appareil sont créées sur l'appareil et ne le quittent jamais : sa clé pour le serveur (une par serveur, rangée avec le compte), et pour chaque équipe sa clé de feuille MLS et la clé de son état sur le disque. Elles vont au trousseau du système, le même que celui des comptes de l'app, sous un préfixe propre au dossier de données.
- Sans trousseau (Linux sans Secret Service), elles vont dans un fichier lisible de son seul propriétaire, et l'interface le dit, comme pour les comptes. Le fichier passe au trousseau dès que celui-ci les accepte.

## L'état sur le disque

- Un dossier par équipe, sous `teams` des données, et dans ce dossier l'état d'openmls et celui de l'appareil, en SQLite. Chaque valeur y est chiffrée sous la clé du trousseau : le fichier seul ne donne rien.
- Les clés des époques passées sont effacées du disque, journal compris, dès qu'une nouvelle époque commence.
- La plus haute époque vue et sa tête (le point de contrôle) sont gardées au trousseau, hors de l'état restaurable. Un état plus ancien qu'elles (une sauvegarde remise, une image disque) est refusé.
- La copie locale de chaque projet est à côté, dans le dossier `projects` de l'équipe.

## Le serveur

- L'appareil entre en prenant le serveur, en créant une équipe, par une demande liée au code d'équipe, par le jeton d'une invitation (dérivé du secret du lien), ou par une récupération que l'opérateur a accordée. Il s'authentifie ensuite par le défi signé, et sa session se renouvelle seule.
- **Une session par serveur** : toutes les équipes d'un même serveur sur ce poste partagent la session de l'appareil, et une seule connexion en direct (`/v2/live`). Chaque trame nomme son équipe, et le client la remet à l'équipe qu'elle nomme seulement. Une trame qui dit que l'appareil a quitté une équipe arrête le direct de cette équipe, pas celui des autres.
- Il lit le flux d'équipe depuis le dernier numéro lu, écrit ses commits et ses messages, et garde dans une boîte d'envoi, sur le disque, ce que le serveur n'a pas encore pris.
- La connexion en direct revient seule après une coupure ou un redémarrage du serveur. À chaque retour, l'appareil relit les flux depuis leur dernier numéro. Elle s'arrête quand l'appareil est révoqué. Pour chaque équipe, l'app suit le direct du serveur : une trame du serveur déclenche la lecture de l'équipe et de ses projets suivis ; la relecture toutes les 15 s ne sert que si le direct ne passe pas.
- Les fichiers (documents, images) partent chiffrés et signés.
- Tout passe par le proxy et les certificats de l'app (Réglages › Avancé › Réseau).

## Un serveur ou une équipe d'avant

- Un serveur du protocole 1 (d'avant les comptes) est refusé, avec ces mots : « Ce serveur d'équipe est d'une version d'avant (protocole 1). Son administrateur doit le réinstaller. »
- Une équipe d'avant restée sur ce poste (ses clés sont du protocole 1) ne s'ouvre plus. Sa tuile et sa fenêtre disent : « Cette équipe vient d’un serveur d’équipe d’une version d’avant (protocole 1) : cette version d’Escouade ne l’ouvre plus. Retire-la de cet appareil. », avec le seul geste « Retirer de cet appareil », qui efface son dossier et ses clés d'ici.

## Les commits concurrents

- L'appareil n'applique son commit qu'une fois que le serveur l'a pris. Si un autre commit tient déjà l'époque (le premier gagne), il abandonne le sien, applique le gagnant, puis refait le sien si c'est encore à faire.
- **Un commit envoyé sans réponse** (une coupure, un proxy qui répond 504, l'app qui s'arrête) reste en attente sur le disque (SR7-01, ESC-916). L'appareil ne l'abandonne pas parce que le flux ne le montre pas encore : il renvoie les mêmes octets, et la réponse du serveur décide. Il le fait de lui-même à son prochain travail de fond, après un redémarrage aussi. Seul un refus du serveur lui-même le fait abandonner ; une réponse 5xx ou qu'il ne comprend pas, non.
- **Un commit abandonné que le serveur a pris quand même** est reconnu dans le flux à son empreinte : l'appareil le prend et se retrouve à la même époque que les autres. Il ne tient jamais pour nul, et n'annule jamais, un commit qu'il a fait lui-même. Il garde de quoi en reprendre 8 par époque ; au-delà, il dit « Cet appareil ne peut plus suivre l’équipe : elle a pris un changement qu’il avait envoyé puis abandonné. Demande à un administrateur de le retirer, puis reviens avec une nouvelle invitation. »
- Il en va de même des commits du groupe d'un projet, dans le flux du projet, de l'entrée par le code et du commit d'une récupération.

## Retirer, révoquer, faire tourner les clés

- **Retirer un membre** : le serveur sort d'abord **toute la personne** (`POST /v2/teams/{team}/members/remove`, ESC-914) : chaque appareil de son compte, ceux qui attendent et ceux que le groupe n'a jamais eus compris, ses invitations ouvertes, et les appareils que ces invitations ont fait venir sans que le groupe les prenne. Ses autres équipes du serveur ne changent pas. Puis un commit la retire du groupe et du registre. La nouvelle époque lui échappe, et l'ancien contenu n'est pas rechiffré. **Enfin la liste du serveur est relue** (ESC-917) : le retrait n'est fait qu'une fois qu'elle ne montre plus un appareil de trop. Un appareil d'un membre qui reste n'est jamais emporté, même sur un compte partagé. Le serveur la retire aussitôt des projets gardés à quelques membres ; leurs groupes le font à leur époque suivante. Revenue un jour dans l'équipe, elle n'y est pas tant qu'on ne l'y ajoute pas.
- **Un numéro d'appareil ne sert qu'une fois** : le groupe de l'équipe et ceux des projets refusent un appareil ajouté sous le numéro d'un autre, par tous les chemins (invitation, code, compte, récupération). Un poste qui revient sous son ancien numéro (l'équipe retirée de lui puis une nouvelle invitation, ou une récupération) prend la place de son ancienne feuille : qui le fait entrer la retire d'abord, une fois les six mots confirmés, et seulement si ce poste est revenu par son invitation ; sinon l'app dit de retirer d'abord l'appareil. Une demande d'entrée sous un autre numéro que celui de l'appareil qui l'envoie n'est montrée à personne.
- **Un appareil administrateur compare la liste du serveur au groupe**, après un retrait et à chaque nouvelle époque ; à époque égale, toutes les six heures, ou cinq minutes s'il reste quelque chose ou que le serveur a refusé. Il révoque sur le serveur ce qui n'a plus rien à y faire, les administrateurs d'abord : l'appareil qu'un membre a retiré lui-même, par exemple. La liste ne sert qu'à cela : elle ne change jamais le groupe.
- **Un appareil qui entre n'est pas touché**, par aucun chemin, ni celui qu'un autre administrateur vient de faire entrer : la liste est lue d'abord, puis le flux jusqu'au bout. Une entrée à laquelle personne ne répond finit par s'arrêter : quatre jours, huit pour une récupération, ou dès que qui l'a invité n'est plus là.
- **Un retrait coupé en route se finit.** Le poste note ce qui a été demandé avant d'envoyer quoi que ce soit : la personne, et si le code doit changer. Refaire le geste finit le travail ; sinon la lecture suivante de l'équipe le fait, le code compris, une seule fois. Une personne déjà sortie n'est pas une erreur. Sortie du groupe mais le serveur pas encore vu sans ses appareils, l'app le dit au lieu d'annoncer le retrait, et réessaie toute seule, une fois par minute au plus, après un redémarrage aussi. Un retrait que le serveur n'a jamais reçu n'est pas fait plus tard : il est oublié.
- **Deux administrateurs qui se retirent en même temps** : le serveur en garde un. L'autre lit « Un autre administrateur t'a retiré avant. Tu ne fais plus partie de l'équipe « Acme ». »
- **Révoquer un appareil volé** : de même, le serveur d'abord, puis le commit. Le serveur ne laisse que ses administrateurs couper un autre appareil. Un membre qui révoque son propre autre appareil s'en remet donc au commit ; l'appareil d'un administrateur le coupe ensuite sur le serveur, en comparant sa liste au groupe.
- **Retirer un appareil du compte** le retire de toutes ses équipes : le serveur le révoque d'abord, partout, puis un commit par équipe le retire du groupe (voir « Plusieurs équipes sur un serveur »).
- **Changer les clés de l'équipe** ouvre une nouvelle époque à la demande.
- **Les rôles du serveur suivent le registre** : un appareil administrateur du serveur corrige, à chaque nouvelle époque, le rôle sur le serveur des appareils dont le rôle au registre a changé.

## L'historique

- Un nouvel appareil lit tout le contenu d'avant son arrivée, par la chaîne des liens d'historique.
- Si le lien d'une époque manque (son auteur s'est arrêté avant de l'envoyer), tout membre qui tient cette époque et la précédente l'écrit.

## La récupération et le séquestre, ancrés sur l'équipe

- **L'ancre** : une clé de signature tirée des 24 mots de la clé de secours, que seuls les appareils administrateurs tiennent. L'appareil qui fait les mots la garde dans son état chiffré, jamais les mots ; un appareil administrateur en ligne la donne à chaque autre appareil administrateur, scellée à la clé de sa feuille, dans le flux d'équipe. Un membre ne la reçoit jamais, le serveur ne voit qu'un chiffré. Sa moitié publique est au registre. Le séquestre a la sienne, tirée de sa moitié secrète, qui vient avec la moitié pour l'équipe.
- **Les enveloppes** de secours et de séquestre de chaque époque portent l'empreinte de l'équipe et deux signatures : celle de la feuille de l'appareil administrateur qui les a faites, et celle de l'ancre. Le commit d'un membre n'en fait pas : un appareil administrateur en ligne écrit celles de l'époque. L'enveloppe de secours garde aussi l'ancre du séquestre, pour que l'équipe récupérée continue de lui sceller.
- **La récupération** vérifie l'ancre (refaite depuis les mots) et les six mots tapés depuis la feuille de secours ; puis, sur l'état du groupe de l'enveloppe (même groupe, même époque), son empreinte, sa clé de secours, son ancre, et que la feuille qui a signé y est celle d'un administrateur. Elle montre alors l'état retrouvé, sans rien écrire ; seulement après le choix d'une personne, elle entre, et retire aussitôt ceux qui ne restent pas, avant tout contenu. Elle essaie les enveloppes ancrées de la plus récente à la plus ancienne : une qui ne passe pas ne cache pas une bonne. Voir « Entrer dans une équipe », Récupérer une équipe.
- **Ce qui reste** : un ancien administrateur garde l'ancre des mots de son temps. Retiré, son appareil révoqué n'écrit plus dans le flux et il lui faudrait le serveur avec lui ; redevenu membre, il y écrit encore. Chaque appareil retient donc qui a été administrateur sous la clé de secours en vigueur, et l'onglet Membres le dit à ses administrateurs d'en faire une nouvelle dès que l'un d'eux a quitté son rôle. Et après le départ du dernier administrateur, le commit d'un membre (un appareil ajouté, « Changer les clés ») laisse l'équipe sans enveloppe de sa dernière époque : la récupération n'est alors plus possible.

## Le serveur qui ment

- **Retour en arrière** : l'appareil relit la dernière entrée lue avant de lire plus loin. Si elle a changé, il refuse ; si elle a disparu, il refuse aussi, sauf si le serveur la déclare retirée par son opérateur (voir « Le serveur d'équipe »). Cette déclaration n'est signée par personne de l'équipe : un serveur malveillant peut donc taire l'alerte.
- **Un changement récent caché** : un serveur malveillant peut ne pas montrer à un appareil les derniers changements, le retrait d'un membre compris. L'appareil n'en est pas averti et continue sous l'ancienne époque. Après un départ sensible, on compare Membres d'un poste à l'autre.
- **Le dernier état connu** reste dans le dossier de données de l'app quand l'équipe est retirée de l'appareil : l'époque et sa tête, la date de la dernière entrée lue, l'identifiant de cet appareil dans l'équipe, et ceux des membres et des appareils qu'il a vus partir. Ni clé, ni nom, ni contenu ; il part avec les données de l'app. Une récupération y compare l'état retrouvé.
- **Ce qu'un appareil ne peut pas voir seul** : un appareil qui n'a jamais lu l'équipe n'a rien à quoi comparer l'état qu'on lui montre. C'est pourquoi la récupération en montre la date et les membres à une personne.
- **Fourche** : le serveur montre deux versions de l'équipe à deux membres. Elle se voit :
  - au premier objet signé qui passe d'une branche à l'autre ;
  - à un autre commit pour une époque déjà vue ;
  - aux balises de tête que chaque appareil signe à chaque nouvelle époque, et toutes les 6 h.

  L'appareil le dit alors (« Le serveur montre deux versions de l'équipe : contacte un administrateur »), s'arrête de lire le flux et n'envoie plus rien à l'équipe (voir « Entrer dans une équipe », L'alerte de fourche).
- **Pas de fausse alerte** : une balise ne compte que signée par un membre de l'époque courante (un membre retiré ne peut pas en lever une). Un objet doit être signé par un membre avant qu'on compare sa tête.
- Un serveur qui partitionne l'équipe pour toujours ne se voit qu'en comparant hors bande les six mots de la tête.
- Les mensonges sur le journal d'un projet (une opération rejouée, réordonnée, retirée, forgée) : voir « La synchronisation des projets ».

## Le .escouade.yml d'équipe

- Le client tient aussi le fichier de réglages de l'équipe (voir « Le .escouade.yml d'équipe ») : un flux du serveur à part, des versions scellées sous la clé d'équipe et signées par la feuille d'un administrateur, chaînées, au quorum pour le sensible. Il le relit après chaque lecture du flux d'équipe et des projets.
- Pour savoir qui était administrateur quand une version a été scellée, chaque appareil garde le rôle des membres à chaque époque qu'il a vécue ; pour une époque d'avant son arrivée, il s'en tient aux administrateurs d'aujourd'hui.

## Le commit nul (SR2-02)

Un commit qui a gagné son époque sur le serveur mais que MLS ou les règles de l'équipe refusent (des octets quelconques, un rejeu, ou le commit MLS valide d'un membre qui fait ce que seul un administrateur peut faire), qu'il vienne d'un membre ou d'un agent détourné sur son poste, ne gèle ni l'équipe ni un projet.

- **Il est nul sur chaque appareil** : gardé avec son numéro, son empreinte et l'appareil qui l'a posté ; le groupe reste à son époque ; la lecture continue, et les messages, les objets et les projets passent comme avant. Seul le refus du commit lui-même le rend nul, et seulement si le groupe n'a pas bougé : une erreur de l'appareil arrête la lecture comme avant.
- **Un administrateur l'annule** : son appareil signe de sa feuille une annulation (l'époque, le numéro, l'empreinte) et l'envoie ; le serveur rend l'époque libre, réservée aux administrateurs jusqu'à leur prochain commit. Ce commit est le changement qui attendait (retirer le membre, changer les clés), sinon une rotation que l'appareil de l'administrateur fait seul. Un membre qui tente de commiter pendant ce temps attend (« occupé ») ; son changement passe après.
- **Chaque appareil vérifie l'annulation** : signée par la feuille d'un administrateur de cette époque, pour ce groupe. Elle marque le commit nul comme dépassé ; une annulation qui ne tient pas ne change rien. Un appareil pas encore dans le groupe à cette époque oublie le commit qu'elle nomme, pour que celui qui reprend l'époque ne soit pas une fourche.
- **C'est une fourche, dite** : qu'un appareil ait pris le commit qu'un administrateur annule ensuite, ou qu'il voie l'époque d'après un commit qu'il a trouvé nul (le commit était valide pour les uns, pas pour les autres). L'appareil le dit comme toute fourche et ne la suit pas.
- **Les administrateurs sont prévenus** : l'onglet Membres de la fenêtre de l'équipe montre « Commits nuls » pendant 30 jours, avec l'équipe ou le projet, l'époque, l'appareil qui l'a posté et son rôle, et s'il a été déclaré nul. Les membres ne le voient pas. À l'administrateur ensuite de faire « Retirer » sur son auteur, dans Membres : les clés changent avec lui.
- **Ce qu'un commit dit de lui-même** : sa portée est dans ses données authentifiées, signées avec lui : celle d'un administrateur, ou « ses propres appareils » pour un membre. Un commit « administrateur » venant d'un membre est nul ; un commit « ses propres appareils » est vérifié comme celui d'un membre, même venant d'un administrateur. Le client le dit aussi en clair au serveur, qui refuse le commit d'un membre qui ne le dit pas ; seul compte, pour les appareils, ce que le commit signe. Un administrateur fraîchement nommé commite comme administrateur une fois que les rôles du serveur ont suivi le registre (au passage suivant d'un administrateur).
- **Dans le groupe d'un projet**, la même chose, dans le flux du projet : nul sur chaque appareil du groupe, annulé par un administrateur de l'équipe qui en est. Un membre n'y ajoute que ses propres appareils (et retire encore ceux qui ont quitté l'équipe ou perdu l'accès) ; un administrateur y ajoute ceux des autres. Un groupe de projet sans aucun administrateur ne s'annule pas : la commande `drop-entry` de l'hébergeur reste le recours (voir « Le serveur d'équipe », Dégeler une équipe ou un projet).
