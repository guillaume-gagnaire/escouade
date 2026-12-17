---
title: "Plusieurs équipes sur un serveur"
subject: "serveur-equipe"
sources: ["docs/TEAM-MULTI.md §3, §6.2 à §6.7, §7, §9, §10.1, §17 (MT-1, MT-3, MT-4, MT-5, MT-6, MT-8)","crates/escouade-team-crypto/src/teamcode.rs, crates/escouade-team-crypto/vectors/team-code-v1.json","crates/escouade-team/src/teamcode.rs","crates/escouade-team-server/src/api.rs (les routes du code)","src-tauri/src/teams_code.rs, src/components/team/TeamCode.svelte","crates/escouade-team-crypto/src/codejoin.rs, crates/escouade-team/src/team/bycode.rs","crates/escouade-team-crypto/src/adminchain.rs, docs/TEAM-MULTI.md §7.6","crates/escouade-team-server/src/requests.rs, crates/escouade-team-server/tests/requests.rs","src-tauri/src/teams_requests.rs, src/components/settings/JoinWithCode.svelte, src/components/team/EntryWaiting.svelte, src/components/team/EntryRequest.svelte, tests/e2e/team-code.spec.ts","crates/escouade-team/src/account.rs","crates/escouade-team-server/src/pair.rs","crates/escouade-team-server/tests/accounts.rs","src-tauri/src/teams_account.rs, src/components/settings/TeamAccountDevices.svelte","crates/escouade-team-server/tests/teams.rs, crates/escouade-team/tests/departure.rs (créer, quitter, effacer)","src/components/settings/CreateTeam.svelte, src/components/team/TeamLeave.svelte"]
tickets: ["ESC-859","ESC-863","ESC-864","ESC-865","ESC-867","ESC-868","ESC-907","ESC-910"]
decisions: []
compared: null
---

# Plusieurs équipes sur un serveur

Un serveur d'équipe (protocole 2) porte plusieurs équipes. Un appareil y a un compte, dans une ou plusieurs de ses équipes ; chaque route d'une équipe (`/v2/teams/{team}/…`) répond 404 à qui n'en est pas, la même réponse qu'une équipe qui n'existe pas (voir « Le serveur d'équipe »). Une équipe se trouve sur son serveur par **son code** ; une invitation par lien reste possible (voir « Entrer dans une équipe »).

## Créer une équipe (MT-4)

- **Depuis Escouade, sans jeton** : « Créer une équipe » sous son serveur (l'écran est décrit dans « Entrer dans une équipe »). L'appareil envoie `POST /v2/teams` ; le serveur crée l'équipe pour son compte, et cet appareil en est **le premier administrateur**. Le serveur ne reçoit pas le nom : il ne connaît que l'identifiant.
- **Qui peut** (M1-C) : le propriétaire du serveur, ses opérateurs et les comptes qu'ils ont nommés ; tout compte si la politique l'ouvre, y compris un appareil sans compte, dont le compte naît alors avec l'équipe. Un autre reçoit `403 not_allowed`. Une machine d'une équipe n'en crée jamais.
- **Les plafonds** (M8) : trois équipes par compte (réglable ; le propriétaire et les opérateurs n'y sont pas soumis), et un nombre d'équipes pour tout le serveur s'il en a un, qui vaut pour tous. Au-delà : `403 teams_per_account` ou `403 max_teams`. Le compte est fait dans la transaction qui crée l'équipe : plusieurs créations à la fois ne passent pas le plafond.
- **Ce que dit l'app d'un refus** : « Ce serveur ne te laisse pas créer d'équipe : demande l'accès à son propriétaire, ou installe ton propre serveur. », « Tu as déjà créé autant d'équipes que ce serveur le permet par compte… » ou « Ce serveur a atteint son nombre maximal d'équipes… ». Rien ne reste sur l'appareil. Une création coupée en route efface l'équipe vide du serveur.

## Quitter une équipe (MT-4)

- **Membres › « Quitter Acme »**, après confirmation : **tous les appareils du compte** sortent de l'équipe. Sur cet appareil, l'équipe n'est plus lue, ses réglages signés et ses coupe-circuits n'y valent plus, et **les copies restent** jusqu'à « Retirer de cet appareil », que sa fenêtre propose. Sous son serveur, elle est marquée « Quittée ». Le compte garde ses autres équipes. On y revient par son code, comme un nouveau venu.
- **Le dernier administrateur ne part pas** : `409 last_admin`, « C'est le dernier administrateur de l'équipe : nomme d'abord quelqu'un d'autre administrateur. » Il peut aussi effacer l'équipe. Les autres appareils du même compte ne comptent pas : il faut un administrateur d'un autre compte.
- **L'ordre.** Un appareil ne peut pas retirer sa propre feuille d'un groupe MLS, et seul un administrateur change le registre. Le départ se fait donc en trois temps : l'appareil écrit son départ, signé, dans le flux de l'équipe ; le serveur retire aussitôt tous les appareils du compte (`DELETE /v2/teams/{team}/members/me`), qui ne lisent plus rien ; puis l'appareil d'un administrateur en ligne retire la personne du groupe **par un seul commit**, et les clés tournent. Cet appareil ne le fait que si le départ est signé par un appareil de la personne elle-même **et** que le serveur montre tous ses appareils sortis. Entre les deux, la personne est encore listée dans Membres, sans accès au serveur.
- Une machine de l'équipe ne part pas d'elle-même : un administrateur la retire.

## Ne plus faire partie d'une équipe (ESC-914)

- **Chez la personne retirée**, l'équipe s'arrête comme une équipe quittée : elle n'est plus lue, ses réglages signés et ses coupe-circuits n'y valent plus, et **les copies restent** jusqu'à « Retirer de cet appareil ». Sa fenêtre, que sa tuile ouvre toujours, dit « Tu ne fais plus partie de « Acme ». Ses copies restent sur cet appareil jusqu'à ce que tu les retires. Pour y revenir, demande un code ou un lien à un administrateur. » ; sous son serveur, elle est marquée « Plus membre ». C'est dit aussitôt, par le direct. Ce n'est ni une erreur ni une alerte : le serveur n'est accusé de rien.
- **Quand l'app le conclut** : le serveur répond que l'appareil n'est pas de l'équipe **et** son compte, qui répond, ne la liste plus. Un serveur qui ne répond pas, ou un appareil qui attend encore d'entrer, ne le donnent pas. Une équipe effacée par un autre administrateur se dit de même. « Quitter » ou « Effacer l'équipe » faits sur ce poste gardent leur mot : le serveur prévient aussi cet appareil, et la lecture qui suit ne dit pas « Plus membre ».
- **Revenir** : par un lien ou un code, après « Retirer de cet appareil » (l'app le rappelle, plutôt que d'effacer les copies sans le dire). Un administrateur décide.
- Ses tickets et ce qu'elle a écrit restent lisibles des autres membres.

## Effacer une équipe (MT-4)

- **Membres › « Effacer l'équipe… »**, aux administrateurs : il faut **taper le nom** de l'équipe. Le serveur ignorant ce nom, c'est l'app qui le compare, avant d'envoyer `DELETE /v2/teams/{team}`.
- **Tout ce que le serveur en garde part**, pour tous ses membres et sans retour : ses flux, ses projets, ses fichiers (dans le stockage aussi), son code, ses appartenances. Les comptes restent, avec leurs autres équipes. Les appareils en direct sont prévenus.
- Sur chaque poste, les copies restent jusqu'à « Retirer de cet appareil ». Chez qui l'a effacée, elle est marquée « Effacée » sous son serveur.
- La même route sert au propriétaire du serveur et à ses opérateurs. Un membre reçoit 403 ; un compte qui n'est pas de l'équipe, 404. Une équipe suspendue ne s'efface que par le propriétaire ou un opérateur.
- Quitter et effacer sont des gestes du bureau seul, refusés à distance. L'audit du serveur dit `team.created` et `team.deleted`, avec des identifiants seulement.

## Le code d'équipe (MT-5)

- **Seize caractères** en base32 de Crockford (`K7Q4-M2XZ-8PRT-W9HB`) : 80 bits tirés par l'appareil d'un administrateur. La casse, les tirets et les espaces ne comptent pas ; `O` se lit `0`, `I` et `L` se lisent `1`.
- **Trois clés** en sont tirées par HKDF-SHA-256, chacune sous son libellé : `escouade/team-code/lookup` (l'**empreinte de recherche**, 16 octets), `escouade/team-code/card` (la clé de la carte), `escouade/team-code/request-mac` (la clé qui lie une demande au code, MT-6). Les vecteurs figés sont dans `crates/escouade-team-crypto/vectors/team-code-v1.json` (un code fictif).
- **Le serveur ne voit que l'empreinte de recherche** : jamais le code, ni la clé de la carte, ni celle des demandes. Un test lit chaque requête de chaque appareil (l'administrateur, un membre, un nouveau venu) à travers chaque geste, et le disque du serveur.
- **Le code est gardé dans le flux chiffré de l'équipe** (`escouade/arrival`), avec sa **génération** (1, 2, 3… : « Nouveau code » la monte) et les codes remplacés ou désactivés des sept derniers jours (la vie d'une demande), pour vérifier les demandes faites avec eux. Ce « carnet » est scellé à la **clé des demandes** : un membre ne le lit pas, ni le serveur.
- **La clé des demandes** (une paire HPKE par époque, comme la clé des coûts) est enveloppée pour les seuls appareils des administrateurs. Quand quelqu'un cesse d'être administrateur, l'appareil d'un administrateur en tire une nouvelle et y scelle à nouveau le carnet : l'ancien administrateur ne lit pas le code posé après. Il connaît encore celui de son temps : « Nouveau code » le retire.
- Seul un administrateur écrit dans `escouade/arrival` : le serveur refuse tout autre (403), et chaque appareil refuse à la lecture une entrée qu'aucun administrateur de son époque n'a signée.

## La carte

- Ce qu'un nouveau venu lit avec le code, et rien d'autre : le nom de l'équipe, son identifiant de groupe et ses six mots, ses administrateurs (membre et nom : celui que leurs appareils ont écrit dans un projet de l'équipe, sinon celui sous lequel ils sont arrivés ou, pour soi, celui des réglages d'Escouade), la clé publique des demandes et son époque, la génération du code, le rôle d'arrivée, l'expiration, « Vérifier chaque arrivée », **l'empreinte du certificat du serveur** (la clé épinglée, absente pour un serveur à certificat public), sa date, et **ce qui prouve son auteur** (voir « La chaîne des administrateurs »).
- **Signée** par la feuille de l'appareil de l'administrateur qui l'a faite, puis **scellée** sous la clé de la carte (XChaCha20-Poly1305, l'identifiant de l'équipe en données associées), 8 Kio au plus.
- Posée sur le serveur sous l'empreinte de recherche seule (`PUT /v2/teams/{team}/code`, un administrateur), retirée par « Désactiver » (`DELETE`). L'appareil d'un administrateur la refait et la repose à chaque lecture de l'équipe où ce qu'elle dit a changé (le code, son rôle ou son expiration, le réglage, les administrateurs, la clé des demandes, le certificat), **et chaque jour** : une carte de plus de quatorze jours est refusée. Une équipe dont aucun administrateur n'ouvre Escouade pendant deux semaines n'a donc plus de code qui marche, jusqu'à ce que l'un d'eux l'ouvre.
- Lue par `GET /v2/codes/{lookup}` (sans session : un nouveau venu la lit avant d'avoir un compte ; au rythme de l'appairage : une toutes les 5 s par adresse, rafale de 10). Un code inconnu, remplacé, désactivé, expiré ou malformé reçoit la même réponse : 404.
- **Refusée** chez le nouveau venu si elle ne s'ouvre pas sous son code, si le serveur l'a changée, la sert pour une autre équipe, ou sert sous cette empreinte la carte d'une autre équipe : « Ce code ne correspond à aucune équipe de ce serveur ». Refusée aussi, avec sa raison, si elle n'est pas signée par un administrateur qui remonte au fondateur (« La carte de ce code n'est pas signée par un administrateur de l'équipe : rien n'a été envoyé. ») ou si elle est périmée (« La carte de ce code est périmée : aucun administrateur de l'équipe n'a ouvert Escouade depuis deux semaines, ou l'horloge de cet appareil est fausse. »).
- Le journal d'audit du serveur dit `code.set` (posé ou remplacé, avec le rôle et l'expiration) et `code.removed`, jamais le code ni son empreinte.

## La chaîne des administrateurs (ESC-907)

Ce qui prouve qu'un administrateur en est un : la genèse de l'équipe nomme la clé du fondateur, et chaque administrateur est nommé par la signature d'un administrateur en place.

- **Un registre signé**, dans l'état du groupe que tous les membres partagent, et qui ne fait que s'allonger. Chaque appareil d'un administrateur y a sa signature, la clé de secours aussi, dès la création. Un administrateur retiré ou redevenu membre, un appareil révoqué, une clé de secours remplacée : une signature y met fin. Ceux qu'il avait nommés restent.
- **Chaque membre refuse** un changement qui nomme ou retire un administrateur sans la signature de celui qui le fait.
- **Le nouveau venu vérifie** la carte avant de demander (son auteur remonte au fondateur, elle est récente), puis le groupe où il entre : ses administrateurs, dont celui qui le fait entrer, remontent au même fondateur ; le registre prolonge celui de la carte ; l'auteur de la dernière carte lue est encore administrateur. Une carte relue pendant l'attente ne compte pas si elle recule.
- **Le fondateur peut partir** ou changer d'appareil, l'équipe se récupérer par ses 24 mots : la chaîne continue. Après une récupération, le code d'avant est à refaire (« Nouveau code »).
- **Une équipe créée avant** (2.3.0-beta.24 et plus tôt) continue, avec ses membres et ses liens d'invitation, mais **on n'y entre plus par un code** : sa carte est retirée, et « Créer un code » dit de créer une nouvelle équipe pour le retrouver. Tous ses appareils doivent être à jour.
- **Ce que cela ne dit pas** : que l'équipe montrée est celle à laquelle on pense (le lien le dit, ou ses six mots à comparer avec un administrateur), ni ce qu'un serveur cacherait de récent. D'où « Nouveau code » dès qu'un administrateur part ou perd son rôle.

## Dans l'app

- **Membres › « Code d'équipe »**, aux administrateurs : le code en quatre groupes et sa génération, son expiration et le rôle d'arrivée ; « Copier l'invitation » (« Rejoins Acme dans Escouade : team.acme.fr, code K7Q4-M2XZ-8PRT-W9HB » et le lien) et « Copier le lien » ; « Nouveau code » (l'ancien ne trouve plus l'équipe, gardé sept jours pour ses demandes), « Désactiver » (après confirmation), « Expire » (Jamais, 24 h, 7 jours, 30 jours ; un code expiré reste affiché, « Expiré »), « Arrivée comme » (Membre par défaut, ou Administrateur). **Un code qui donne le rôle d'administrateur expire toujours** : « Jamais » n'est plus proposé, une semaine d'office, trente jours au plus. Un code d'administrateur sans expiration, d'une version d'avant, s'arrête trente jours après sa création. Le panneau montre aussi **les six mots de l'équipe**, pour les donner à qui tape le code à la main. Sous le code : « Le code ne fait entrer personne. Chaque demande, liée à ce code, attend qu'un administrateur la fasse entrer. » Sans code : « Créer un code ». Sur l'appareil d'un administrateur qui n'a pas encore la clé des demandes, le panneau dit d'attendre un autre administrateur en ligne.
- **Réglages › « Vérifier chaque arrivée »**, coupé d'office : un interrupteur pour l'administrateur (« Le nouveau venu t'envoie six mots, que tu retrouves parmi trois suites avant de le faire entrer. Toujours le cas quand le code donne le rôle d'administrateur. »), lu par les membres. **Un code qui donne le rôle d'administrateur vérifie chaque arrivée**, l'interrupteur allumé ou non. Il vit dans le flux chiffré de l'équipe, signé, et sur la carte : le serveur ne peut ni le couper ni le forger.
- **« Retirer »**, sur la carte d'une personne dans Membres, aux administrateurs (pas sur soi : « Quitter » sert à cela). La confirmation dit que ses appareils ne liront plus rien de ce qui s'écrira, et propose **« Nouveau code d'équipe », coché d'office**, quand un code est en vigueur : la personne connaît peut-être l'ancien. Le nouveau garde le rôle d'arrivée et la durée de l'ancien. La personne sort d'abord, avec tous ses appareils et personne d'autre, le code est remplacé ensuite. « Inès n'est plus dans l'équipe » ne s'affiche qu'une fois le serveur relu sans un de ses appareils ; sinon l'app dit que ce n'est pas fini et réessaie toute seule, comme pour un code qui ne peut pas être remplacé tout de suite (voir « Le client d'équipe », *Retirer, révoquer, faire tourner les clés*). **Après le retrait d'un administrateur**, la même page dit qu'il a peut-être gardé la clé de secours et propose « Refaire la clé de secours » ; la confirmation, elle, n'en parle pas. Sans code en vigueur, rien n'est proposé ; si l'appareil ne lit pas encore le code, l'app le dit.
- **Le lien** `escouade://team/code/<serveur>/<code>/<empreinte du fondateur>` dit de quelle équipe il est : sa fin, seize caractères, est l'empreinte (80 bits) de la clé du fondateur. Il s'ouvre dans Réglages › Serveurs, sur « Rejoindre avec un code », le champ rempli. Rien n'est demandé au serveur du lien avant « Continuer ». Le journal de l'app n'en garde que le serveur ; un lien illisible est dit sans son code.
- Ces gestes sont ceux du bureau seul (`desk`), refusés à distance.

## Demander à entrer (MT-6)

- **« Rejoindre avec un code »** (Réglages › Serveurs, sous un serveur ; le lien se colle aussi dans « Ajouter un serveur ») : le code ouvre la carte, et l'écran montre l'équipe, son serveur, ses administrateurs et ses six mots. Une carte qui ne s'ouvre pas : « Ce code ne correspond à aucune équipe de ce serveur. »
- **Avec le lien**, l'app vérifie que la carte est celle de l'équipe du lien : « C'est bien l'équipe de ton lien. » Une autre est refusée avant toute demande : « Ce serveur montre une autre équipe que celle de ton lien : rien n'a été envoyé. Préviens qui t'a donné le lien. » Un lien d'avant, sans empreinte, est refusé aussi : « Ce lien vient d'une version d'Escouade plus ancienne : il ne dit pas de quelle équipe il est. Demandes-en un nouveau à qui te l'a donné. »
- **Avec le code tapé à la main**, rien ne dit de quelle équipe il est : l'écran demande de comparer ses six mots (« Avant d'envoyer, demande à un administrateur les six mots de son équipe : ce doit être ceux-ci. Avec le lien, pas besoin. »), et « Demander à entrer » s'allume une fois « Ce sont les mêmes six mots » coché. Le cœur refuse une demande par code tapé sans ces mots, ou si le serveur montre entre-temps une autre équipe que la leur.
- Le nouveau venu donne **son nom** et, s'il veut, **un mot pour les administrateurs**, puis « Demander à entrer ». Son compte sur le serveur naît à ce moment, pas avant (M2-A), et seulement parce que son code est en vigueur.
- **Ce qui part** : le KeyPackage MLS de l'appareil (signé par sa feuille), le nom et le mot **scellés par HPKE** pour la clé des demandes (les seuls administrateurs les lisent, jamais le serveur), et un **HMAC-SHA-256** sous la clé de demande tirée du code. Il porte sur l'équipe, la génération du code, l'id de la demande, le KeyPackage et l'empreinte de la présentation scellée.
- **L'attente**, relue en direct, sept jours au plus : « En attente de validation », avec l'heure et l'expiration, et « Annuler la demande ». Rien d'autre à faire, pas de mots. L'équipe a allumé « Vérifier chaque arrivée », ou le code donne le rôle d'administrateur : l'écran montre en plus les **six mots de la demande** et « Copier les six mots », à envoyer à un administrateur par un canal où il reconnaît la personne. La page se ferme sans rien perdre : la demande reste sous le serveur, « En attente », puis « Refusée », « Expirée » (aussi quand l'administrateur qui avait signé la carte ne l'est plus : « Ce code n'est plus à jour. ») ou « Autre équipe ». Tant qu'elle attend, l'équipe n'a pas de tuile dans la barre des projets. La carte est relue toutes les dix minutes au plus, et toujours juste avant d'entrer.
- Une demande par compte et par équipe : une nouvelle remplace celle qui attendait.

## Faire entrer (MT-6)

- **Vérifiée avant d'être montrée.** L'appareil de l'administrateur refait le MAC avec le code qu'il garde (celui en vigueur, ou un code remplacé depuis moins de sept jours), puis vérifie la signature du KeyPackage, que c'est bien l'appareil connu du serveur, et que la présentation a été scellée pour cette demande et ce KeyPackage. Une demande faite sans le code, ou dont le KeyPackage, la présentation, la génération ou l'id ont été changés en route, est écartée sans être montrée ; le serveur le note `join.mac_failed` dans l'audit. Un appareil d'administrateur qui n'a pas encore la clé des demandes ne juge rien.
- **Où elle arrive** : « À toi » (« Malik Benali veut entrer dans Acme »), Membres › « À traiter », et la pastille de la tuile de l'équipe. L'ordinateur et les téléphones abonnés sont prévenus (« Une demande d'entrée attend », le nom de l'équipe, jamais celui de la personne ni son mot), une fois toutes les dix minutes au plus par équipe. La tuile « À toi » se montre dès qu'on a une équipe, même sans projet ouvert.
- **Ce qu'elle dit** : le nom et le mot, déchiffrés sur le poste ; le rôle d'arrivée ; « Par le code d'équipe », ou « Faite avec l'ancien code » ; « Nouveau sur team.acme.fr » ou « Déjà dans une équipe de team.acme.fr » ; « Liée au code d'équipe : vérifié sur ce poste. »
- **« Faire entrer Malik », en un clic.** Une ligne le rappelle : « Le code peut avoir circulé : si tu ne reconnais pas Malik, refuse. »
- **Avec « Vérifier chaque arrivée »**, et toujours pour le rôle d'administrateur (« Malik deviendra administrateur : vérifie d'abord que c'est la bonne personne. ») : « Quels sont les six mots que Malik t'a envoyés ? », trois suites de six mots (la vraie, calculée sur ce que le poste a reçu, et deux tirées au hasard ici, dans un ordre au hasard), puis « Aucune de ces suites ». Le bouton reste éteint tant que rien n'est choisi, et l'app ne dit pas laquelle est la vraie. La bonne suite fait entrer ; une autre, ou aucune, refuse et le dit : « Les mots ne sont pas les siens : la demande est refusée. Ce n'est peut-être pas la bonne personne. » Tous les administrateurs le lisent dans Membres. L'option est lue dans le flux chiffré et signé de l'équipe, jamais dans une réponse du serveur ; les trois suites ne quittent pas le poste.
- **« Refuser »**, ou **« Refuser et bloquer ce compte »** (ce compte ne demande plus à cette équipe). Après « Nouveau code », **« Refuser toutes celles de l'ancien code »** en un geste.
- **Un geste de l'ordinateur.** Ni le MCP, ni un téléphone, ni l'Overseer d'équipe ne font entrer. Le téléphone lit la demande et la refuse ; sa notification n'offre que « Refuser », qui ouvre l'app et refuse cette demande.
- **L'entrée est d'un bloc** : le commit `Add`, le `Welcome` et l'appartenance vont au serveur dans une transaction, tout ou rien. Le serveur y relit que qui fait entrer est encore administrateur : retiré entre-temps, il ne fait entrer personne (ESC-917). Le rôle est celui du code avec lequel la demande a été faite. Si la réponse se perd, l'appareil renvoie la même entrée : le serveur dit qu'il l'a déjà prise et n'écrit rien de plus (SR7-01).
- **Le nouveau venu vérifie le `Welcome`** : l'empreinte du groupe doit être celle de la carte, et ses administrateurs remonter au fondateur (« La chaîne des administrateurs »). Sinon il n'entre pas : « Le serveur montre une autre équipe que celle du code. »
- Les projets ouverts à toute l'équipe lui sont ouverts ; ceux gardés à quelques membres restent fermés jusqu'à ce qu'on l'y ajoute.

## Le risque qui reste

Le code prouve que la demande vient de quelqu'un qui l'a reçu, et que le serveur n'y a pas touché ; la présentation scellée, que le nom et le mot sont de la personne dont la clé entre. **Il ne prouve pas qui est cette personne** : si le code fuit, un inconnu peut demander à entrer sous un nom connu, et il entre si un administrateur clique sans y regarder. Trois parades :

- refuser qui on ne reconnaît pas ;
- « Nouveau code » ou « Désactiver » dès qu'un code a circulé, et dès qu'un administrateur part ou perd son rôle (« Retirer » une personne le propose, coché d'office) ;
- « Vérifier chaque arrivée » pour une équipe sensible : l'identité tient alors au canal par lequel la personne envoie ses six mots.

Qui a le code sans être entré voit le nom de l'équipe et ceux de ses administrateurs, rien de son contenu.

### Les bornes d'un serveur ouvert sur Internet (MT-9)

| Geste | Borne | Ce que dit l'app |
| --- | --- | --- |
| créer un compte avec un code | 5 par heure et par adresse | « Trop de nouveaux comptes depuis ton réseau sur ce serveur : réessaie dans 12 min. » |
| demander à entrer | 10 par heure et par adresse | « Trop de demandes d'entrée depuis ton réseau sur ce serveur : réessaie dans 12 min. » |
| | 3 en attente par compte | « Trop de tes demandes attendent déjà une réponse sur ce serveur : annules-en une pour faire celle-ci. » |
| | 50 en attente par équipe | « Trop de demandes en attente pour cette équipe : préviens un de ses administrateurs, puis réessaie. » |
| créer une équipe | 3 par jour et par compte, propriétaire du serveur compris | « Tu as créé trop d'équipes aujourd'hui sur ce serveur : réessaie dans 5 h. » |

- **Le refus est dit tout de suite**, avec le temps qu'il reste : l'app n'attend pas d'elle-même, et ses autres équipes du même serveur continuent.
- **L'hébergeur règle** les bornes par heure et par jour. Aux valeurs d'office, la sixième personne d'un même bureau qui entre dans la même heure attend.
- Un geste refusé ne compte pas, ni une invitation à usage unique, ni un autre appareil d'un compte, ni la prise du serveur.
- **Une carte (8 Kio) et une demande (16 Kio)** comptent dans le quota de l'équipe tant qu'elles sont là.
- **Le balayage** : une demande part après sept jours. Un compte dans aucune équipe et sans demande est effacé après 30 jours ; s'il revient, l'app en refait un. Le propriétaire du serveur, un opérateur, un compte autorisé à créer des équipes et un compte bloqué par une équipe qui existe encore restent.
- **L'audit** dit ces gestes par des ids opaques : jamais un code, son empreinte de recherche ni une présentation.

## Les appareils du compte

- **Réglages › Serveurs › Serveurs d'équipe** liste les serveurs d'équipe de ce poste, chacun avec ses équipes ici. Deux gestes par serveur : « Ajouter un appareil à mon compte » et « Appareils du compte ».
- **Appareils du compte** lit `GET /v2/me` : les appareils non révoqués du compte. Celui de ce poste est marqué « cet appareil » et ne se retire pas d'ici ; les autres ont « Retirer ».

## Ajouter un appareil à son compte

- **Un seul code pour toutes les équipes.** L'appareil dans le compte ouvre un créneau du compte (`POST /v2/accounts/devices/pair`) et montre un code court de 10 caractères, comme pour une équipe : un créneau de 5 caractères, un secret de 5, **un seul essai**, **dix minutes**. Le relais ne porte que les messages de SPAKE2 et une réponse scellée.
- Le nouvel appareil tape, dans « Rejoindre mon compte par un code » (Réglages › Serveurs, même quand ce poste n'a encore aucun serveur), l'adresse du serveur et le code. L'essai lui rend un jeton ; un mauvais code le dépense, et rien n'entre : il faut un nouveau code.
- **La réponse scellée** (clé de SPAKE2, XChaCha20-Poly1305) porte, pour chaque équipe du compte où l'appareil est administrateur ou membre, une invitation « ses propres appareils », le jeton d'entrée au compte, et **les empreintes épinglées des serveurs** de ce poste (voir plus bas). Le serveur n'en garde que l'empreinte SHA-256 du jeton, et les équipes qu'il ouvre.
- **Un octroi, à usage unique.** Avec le jeton, le nouvel appareil s'inscrit au compte (`POST /v2/accounts/devices`, sans session, sous la limite de débit de l'appairage) : il entre dans chaque équipe nommée, **en attente** (voir plus bas). Le jeton ne sert qu'une fois, et pas après dix minutes ; un appareil qui est une machine d'une équipe n'ouvre pas de créneau du compte.
- **Les six mots.** Le nouvel appareil envoie, dans chaque équipe, sa demande d'entrée MLS. L'appareil dans le compte les lit, puis montre six mots tirés de toutes ces demandes à la fois, et le nouvel appareil montre les siens. « Les mots sont les mêmes » le fait entrer dans chaque équipe par un commit « ses propres appareils » (SR2-08, une équipe après l'autre) ; puis le serveur lui donne ses droits (`POST /v2/accounts/devices/entries/{octroi}/admit`) : les rôles de l'appareil qui l'a fait entrer. « Les mots diffèrent » annule les invitations, et l'appareil sort du compte. Tout cet appairage (le code, ses étapes, l'admission, rejoindre) se fait sur le bureau seulement, jamais depuis un téléphone ni un navigateur.
- **En attente, aucun droit** (ESC-909). Tant que les six mots ne sont pas comparés, le serveur refuse tout au nouvel appareil (`403 pending`), rôle du compte sur le serveur compris : il ne peut que lire son propre état (`GET /v2/me`, sans les autres appareils du compte) et déposer sa demande d'entrée dans chaque équipe. « Appareils du compte » le montre « en attente des six mots, sans aucun droit ».
- **Un appareil qui n'est pas admis ne reste pas** (ESC-909) : les mots diffèrent, la fenêtre se ferme, le temps est passé (dix minutes pour le code, vingt pour comparer les mots) ou Escouade s'arrête. Il est révoqué sur le serveur et ses invitations sont effacées. L'écran le dit. Si le serveur ne répond pas, il dit que c'est encore à faire, et le poste réessaie toutes les quinze secondes, même après un redémarrage (`teams/account-pairings.json`, sans secret) ; Réglages › Serveurs le rappelle sous le serveur. Le serveur sort aussi de lui-même un appareil en attente depuis trente minutes.

## Les empreintes des serveurs, sans TOFU

- Le nouvel appareil joint le serveur avant d'y avoir une épingle : il ne parle d'abord qu'au certificat qu'il voit, et n'y envoie aucun secret (le code ne quitte pas le PAKE).
- La réponse scellée, authentifiée par le code, porte l'empreinte épinglée de ce serveur. Le nouvel appareil la compare au certificat vu **avant** d'envoyer le jeton : une autre empreinte, et il s'arrête. Le serveur est alors épinglé comme connu, jamais « vu une première fois ».
- Les empreintes des autres serveurs du poste qui donne arrivent aussi ; elles s'ajoutent à celles du nouvel appareil sans jamais en remplacer une.

## Retirer un appareil du compte

- « Retirer » un appareil du compte le **retire de toutes les équipes** : le serveur d'abord (`POST /v2/accounts/devices/{appareil}/revoke`) coupe ses appartenances, ses sessions et son direct, puis révoque l'appareil ; il est refusé partout, dans chaque équipe comme sur `/v2/me`. Ensuite, dans chaque équipe, un commit le retire du groupe et ouvre une nouvelle époque.
- On ne retire pas l'appareil de ce poste par ce geste (« Retirer le serveur » sert à cela). Un appareil qui est le dernier administrateur d'une équipe n'est pas retiré (`409 last_admin`) : on nomme d'abord un autre administrateur.
- Les routes du compte n'ouvrent rien d'un autre compte : un appareil d'un autre compte reçoit 404 sur le créneau ou l'appareil d'un autre. `tests/isolation.rs` en a une ligne par route.
