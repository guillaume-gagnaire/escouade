# Rejoindre une équipe

Entrer dans une équipe avec son code, faire entrer tes collègues, partager un projet ou le proposer, retrouver l’équipe dans sa fenêtre, ajouter tes appareils et répondre aux réglages qu’elle te demande d’accepter.

> [!NOTE]
> Le serveur d’équipe est un aperçu de la 2.3. Aujourd’hui, une équipe partage ses membres, sa liste de projets, ses réglages et le Kanban de ses projets. La mémoire partagée y va aussi, par un geste ; la spec reste dans le dépôt, avec le code.

## Une équipe, en deux mots

Une équipe partage, sur un serveur qu’elle héberge, ce qu’Escouade garde aujourd’hui sur ton poste. Tout y est chiffré de bout en bout sur ton poste : le serveur ne lit rien. Tes comptes de harness, tes secrets, les conversations de tes agents et ton code n’y vont jamais (voir [Où vont mes données ?](team/data)).

Chaque membre a un rôle : **Administrateur** (il fait entrer les autres, tient la liste des projets et signe les réglages de l’équipe) ou **Membre**.

Un serveur porte plusieurs équipes, et tu peux être dans plusieurs d’entre elles avec le même **compte** : un identifiant, sans nom ni mot de passe, créé à ta première entrée. Tes équipes sont dans Réglages › Serveurs, sous leur serveur.

## Rejoindre avec un code

Un administrateur te donne l’adresse du serveur et le **code de l’équipe**, seize caractères : « Rejoins Acme dans Escouade : team.exemple.fr, code K7Q4-M2XZ-8PRT-W9HB », ou le lien `escouade://team/code/…`. Préfère le lien : il contient les deux, et dit aussi de quelle équipe il s’agit.

1. Clique le lien, ou ouvre Réglages › Serveurs › « Ajouter un serveur », tape l’adresse, puis le code sous « Rejoindre avec un code ».
2. Escouade montre l’équipe, son serveur et ses administrateurs. Avec le lien, il vérifie que c’est la bonne. Si tu as tapé le code, demande à un administrateur les six mots de son équipe, vérifie que ce sont les mêmes, puis coche « Ce sont les mêmes six mots ».
3. Donne ton nom et, si tu veux, un mot pour les administrateurs, puis « Demander à entrer ». Eux seuls les lisent, pas le serveur.
4. Un administrateur te fait entrer. Tu peux fermer la page : la demande attend 7 jours au plus, sous son serveur, et « Annuler la demande » la retire.

Si l’équipe vérifie chaque arrivée, la page te montre six mots : envoie-les à un administrateur par un canal où il te reconnaît, de vive voix ou sur votre messagerie. Ils ne sont pas secrets.

« Ce code ne correspond à aucune équipe de ce serveur » : il a été remplacé, a expiré, ou l’adresse n’est pas la bonne. Demandes-en un neuf.

« Ce serveur montre une autre équipe que celle de ton lien » : n’essaie pas avec le code seul, et préviens qui t’a donné le lien. Un lien fait par une version plus ancienne d’Escouade est refusé aussi : demandes-en un nouveau.

## Rejoindre par un lien d’invitation

Un administrateur peut aussi t’inviter, toi seul, par un lien de la forme `escouade://team/join/team.exemple.fr/…#s=…&t=…`. Il sert une seule fois, et expire (72 h par défaut). Ce qui suit le `#` est un secret : le lien s’ouvre dans Escouade, jamais sur une page web, et le secret ne passe pas par le serveur.

1. Clique le lien : Escouade s’ouvre sur « Rejoindre une équipe », le lien rempli, sans rien faire de plus. Si ta messagerie ne le rend pas cliquable, copie-le et colle-le dans Réglages › Serveurs › « Ajouter un serveur ».
2. Escouade montre le serveur et les six mots de l’empreinte de l’équipe. **Vérifie-les avec la personne qui t’invite** : ce sont ceux de son équipe. S’ils diffèrent, n’entre pas.
3. Donne à l’équipe un nom sur cet appareil, puis « Rejoindre ».
4. La demande part, et ta fenêtre montre six mots. Dis-les à la personne qui t’invite : elle les compare aux siens, puis te fait entrer.

Un lien de l’ancienne forme (`https://…/join/…`, d’avant la 2.3) est refusé : demande un nouveau lien à qui t’invite.

Si l’app dit « Cette invitation a déjà servi : demande un nouveau lien à son administrateur, qui est prévenu. », quelqu’un s’en est servi avant toi : le lien a peut-être fuité. Si le serveur ne connaît pas l’invitation, elle a expiré : demande un nouveau lien.

## Partager un projet

![La bulle « Partager facturation » sous le bouton « Partager » de la barre de titre : « Rien que toi · pour l’instant », l’équipe Acme, « Partager avec Acme » et la ligne de ce qui part et de ce qui reste](/images/team-share.jpg)

Le bouton **« Partager »**, dans la barre de titre, vaut pour le projet ouvert. Il ouvre une bulle :

- **« Rien que toi · pour l’instant »** et l’équipe (un choix si cet appareil est dans plusieurs) ;
- **ce qui part** chez l’équipe (les tickets et la mémoire partagée, chiffrés sur ce poste) et **ce qui reste ici** (le code et la spec, qui restent dans Git, les conversations, les comptes, les pièces jointes) ;
- **« Partager avec Acme »**, pour un administrateur. Un membre propose (voir [Proposer un projet](#proposer-un-projet)).

« Voir le détail » montre les quatre étapes :

1. **Ajouter à la liste de l’équipe Acme**, à l’adresse du dépôt lue de son `origin`. Avec plusieurs remotes, tu choisis.
2. **Rattacher le projet** : la clé `team` s’ajoute à `.escouade.yml`. Tu la commites.
3. **Inscrire le Kanban** : les autres membres le verront.
4. **Verser** ce qui est coché : les tickets (ceux de `.escouade/tickets/` et ceux de ce poste) et la mémoire partagée. Décoche ce qui doit rester.

Le détail dit aussi qui y a accès (toute l’équipe). Rien ne part avant « Partager ».

**« Partager »** coche les étapes une à une. S’il s’arrête (hors ligne, refus du serveur), la bulle dit où et pourquoi : « Reprendre le partage » repart de là, sans doublon, même après un redémarrage.

**Une fois partagé**, le bouton dit « Acme » avec les visages des membres, et la tuile du projet porte la plaque de l’équipe. La bulle dit qui a accès et ce qu’il te reste, qu’Escouade ne fait jamais à ta place :

- **`.escouade.yml` modifié** : « Voir le diff », puis « Commiter… » ouvre le commit de l’app ;
- **`.escouade/tickets/` figé** : Escouade n’y écrit plus ; « Copier git rm -r -- .escouade/tickets » donne la commande, à lancer quand tu veux.

Ce qui bloque est dit avec sa raison : un projet privé ne quitte pas ce poste ; un projet sans remote `https://` ou ssh, l’équipe ne saurait pas le cloner ; un projet d’une autre équipe. Si l’équipe garde sa mémoire dans le dépôt, elle ne part pas, le reste oui.

## Proposer un projet

![« À toi » d’un administrateur : « Bob Durand propose « paie » », avec l’adresse du dépôt, ce qui partira, qui y a accès, et « Accepter », « Restreindre l’accès… », « Refuser »](/images/team-proposal.jpg)

Pour un membre, la bulle dit **« Proposer à Acme »**. Rien ne part avant la réponse d’un administrateur : seulement le nom du projet, l’adresse de son dépôt et ce qui est coché, en nombres. La bulle dit ensuite « Proposé à Acme · en attente ».

Les administrateurs la trouvent dans [« À toi »](inbox) : « Bob Durand propose « paie » », avec l’adresse, ce qui partira et qui y a accès. Trois gestes :

- **« Accepter »** : le projet entre dans la liste de l’équipe avec son Kanban, ouvert à toute l’équipe ;
- **« Restreindre l’accès… »** : tu coches les membres, puis « Accepter pour eux » (celui qui propose et toi en êtes toujours) ;
- **« Refuser »**, avec une raison pour le membre (facultative).

Acceptée, le poste du membre fait le partage seul, dès qu’il est en ligne : la bulle dit « Accepté par Acme · le partage suit », puis le bouton dit « Acme ». Refusée, elle dit « Refusé par Acme » et la raison ; le membre peut proposer de nouveau.

## La fenêtre de l’équipe

![La fenêtre de l’équipe Acme à l’onglet Membres : une demande d’entrée à traiter, les liens d’invitation, Léa Moreau et un membre, avec leur rôle et leurs appareils](/images/team-members.jpg)

Chaque équipe de cet appareil a sa **tuile** dans la barre des projets, à son initiale. Elle ouvre la fenêtre de l’équipe sans quitter ton projet ; sa pastille compte les demandes d’entrée qui attendent. En tête, le nom de l’équipe et son empreinte en six mots. Quatre onglets :

- **Membres** : ce que l’équipe dit d’elle (sa clé de séquestre, les clés de cet appareil dans un fichier, la clé de secours à confirmer, des entrées retirées par l’opérateur du serveur). Puis « À traiter » (les demandes d’entrée), « Code d’équipe », « Liens d’invitation » (ouverts, utilisés, expirés), « Dans l’équipe » : chaque personne, son rôle et ses appareils, avec le jour de leur dernier passage. Un administrateur y invite (« Inviter… »), fait entrer, [retire quelqu’un](#retirer-quelqu-un) et change un rôle ; le dernier administrateur garde le sien. En bas, « Cet appareil » : « Ajouter un appareil… », « Actualiser », « Retirer de cet appareil » ; puis [« Quitter » et « Effacer l’équipe »](#quitter-ou-effacer-une-equipe).
- **Projets** : les projets de l’équipe, à ouvrir ou à cloner, et l’Overseer de l’équipe (voir [Projets de l’équipe](#projets-de-l-equipe)).
- **Réglages** : les réglages de l’équipe en mots (voir [Les réglages de l’équipe](#les-reglages-de-l-equipe)) ; « Sur ce poste », les plugins de l’équipe, tes coûts et le coupe-circuit.
- **Administration**, pour les administrateurs seuls : les coûts du mois, le journal, le coupe-circuit et « Nouvelle clé de secours… ».

« Toutes les équipes », en haut de la fenêtre, ouvre Réglages › Serveurs : chaque serveur d’équipe, avec tes équipes et tes demandes en attente. C’est là qu’on crée une équipe, qu’on en rejoint une, et qu’on en récupère une (menu « … » du serveur).

## Donner le code d’équipe

Le chemin ordinaire : un seul code pour toute l’équipe. Membres › « Code d’équipe », pour les administrateurs :

- **« Créer un code »**, puis « Copier l’invitation » (la phrase avec l’adresse et le code) ou « Copier le lien ».
- **« Arrivée comme »** : le rôle de qui entre par ce code, Membre par défaut. **« Expire »** : jamais, 24 h, 7 jours ou 30 jours. Un code qui donne le rôle d’administrateur expire toujours.
- **Les six mots de l’équipe** sont là aussi : donne-les à qui a tapé le code et te les demande.
- **« Nouveau code »** remplace l’ancien, qui ne trouve plus l’équipe ; **« Désactiver »** le retire. Fais-le dès qu’un code a circulé, ou qu’un administrateur quitte l’équipe ou son rôle.

Le code ne fait entrer personne, et le serveur ne le connaît pas. Qui l’a voit le nom de l’équipe et ceux de ses administrateurs, rien d’autre.

### Retirer quelqu’un

Dans Membres, un administrateur clique « Retirer » sur la carte de la personne. Tous ses appareils sortent de l’équipe et de ses projets, et ne lisent plus rien de ce qui s’écrit ensuite ; ses invitations ouvertes ne servent plus. Personne d’autre ne sort, et ses autres équipes du serveur ne changent pas.

- **« N’est plus dans l’équipe »** s’affiche une fois que le serveur a confirmé qu’il n’a plus aucun de ses appareils. S’il ne répond pas, Escouade le dit et réessaie tout seul.
- « Nouveau code d’équipe » est coché d’office, puisqu’elle connaît peut-être l’ancien : donne le nouveau à qui doit encore entrer.
- **Coupé en route** (réseau, app fermée) ? Escouade finit le retrait à la prochaine lecture de l’équipe. Tu peux aussi refaire le geste.
- **Un administrateur** a peut-être gardé la [clé de secours](team/join#la-cle-de-secours). Après son retrait, « Refaire la clé de secours » en donne une nouvelle, et l’ancienne ne sert plus.
- **Chez la personne**, Escouade dit qu’elle ne fait plus partie de l’équipe. Ses copies restent sur son poste jusqu’à « Retirer de cet appareil ». Pour revenir, elle demande un code ou un lien, et un administrateur décide.

### Faire entrer quelqu’un

Chaque demande arrive dans [« À toi »](inbox) et dans Membres › « À traiter », avec le nom de la personne et son mot. « Faire entrer Malik » suffit. Escouade a déjà vérifié que la demande vient de quelqu’un qui a le code, et que le serveur n’y a pas touché.

> [!WARNING]
> Le code ne prouve pas qui est la personne : il a pu circuler. Si tu ne la reconnais pas, « Refuser », ou « Refuser et bloquer ce compte ».

- **« Vérifier chaque arrivée »**, dans Réglages de la fenêtre de l’équipe, est éteint d’office. Allumé, ou quand le code donne le rôle d’administrateur, la personne t’envoie six mots, que tu retrouves parmi trois suites avant de la faire entrer ; une mauvaise suite refuse la demande.
- Les projets ouverts à toute l’équipe lui sont ouverts ; un projet gardé à quelques membres reste fermé jusqu’à ce que tu l’y ajoutes.
- Faire entrer se fait sur l’ordinateur seulement. Depuis le téléphone, on peut refuser.

## Inviter

![« Inviter dans Acme » : le lien créé, « Copier le lien », et les six mots de l’équipe en grand, à dire de vive voix](/images/team-invite.jpg)

Un lien d’invitation sert pour une personne précise : il fixe d’avance son rôle et ses projets, et ne vaut qu’une fois. Un administrateur le crée depuis la bulle d’un projet partagé (« Inviter dans Acme ») ou depuis Membres (« Inviter… ») :

1. **Le rôle** : Membre ou Administrateur.
2. **Les projets** : « Tous », ou « Choisir… ». Ceux ouverts à toute l’équipe en sont toujours ; un projet gardé à quelques membres s’ouvre à l’invité à son entrée.
3. **La durée** : 24 h, 72 h (par défaut) ou 7 jours.
4. **« Créer le lien »**, puis « Copier le lien » (ou le QR code). Envoie le lien par écrit, et **dis les six mots de l’équipe de vive voix**, jamais dans le même message : l’invité les retrouve à l’entrée.

La demande revient dans Membres, à « À traiter », et dans « À toi » ; la pastille de la tuile la compte. Compare les six mots de la demande avec l’écran de l’invité, puis « Faire entrer ». « Refuser » l’écarte.

## Ajouter un de tes appareils

Un seul code fait entrer ton nouvel appareil dans **toutes tes équipes** d’un serveur.

1. Sur un appareil déjà dans ton compte : Réglages › Serveurs, le menu « … » du serveur d’équipe, « Ajouter un appareil à mon compte ». Il affiche un code de 10 caractères (`K7Q4M-2XZ8P`), pour un essai et 10 minutes.
2. Sur le nouvel appareil, dans Réglages › Serveurs, « Rejoindre mon compte par un code » : l’adresse du serveur et ce code.
3. Les deux écrans montrent six mots. S’ils sont les mêmes, « Les mots sont les mêmes » sur l’ancien appareil.

Le nouvel appareil reçoit aussi l’empreinte de tes serveurs : il n’a aucun certificat à vérifier.

Pour une seule équipe, « Ajouter un appareil… » dans Membres donne un QR code ou un code court. Si tu n’es pas administrateur, ce nouvel appareil attend qu’un administrateur soit en ligne.

**Un appareil perdu ou volé ?** Réglages › Serveurs › « Appareils du compte » › « Retirer » : il sort de toutes tes équipes, et le serveur le refuse. Tu n’as rien perdu : le contenu est à l’équipe. Si c’était ton seul appareil, redemande à entrer avec le code.

## Quitter ou effacer une équipe

En bas de Membres :

- **« Quitter Acme »** sort tous tes appareils de l’équipe. Tes autres équipes ne changent pas. Le dernier administrateur doit d’abord en nommer un autre.
- **« Effacer l’équipe… »**, pour un administrateur : tape son nom. Le serveur efface tout ce qu’il en garde, pour tous ses membres et sans retour.

Les copies déjà sur ton poste y restent jusqu’à « Retirer de cet appareil ».

## Faire entrer un serveur comme machine de l’équipe

Un [serveur d’exécution](server) peut entrer dans l’équipe comme **machine de l’équipe**. Il prend les tickets qu’on lui confie et peut faire tourner l’Overseer d’équipe. Il a le rôle de service, sans droits d’administration. Tout se fait dans Escouade, sans terminal sur le serveur.

1. Un administrateur ouvre la fenêtre de l’équipe, onglet Membres › « Machines de l’équipe » › « Inscrire une machine de l’équipe ». Un code s’affiche (une heure, un essai).
2. Sur un poste appairé au serveur, dans l’espace du serveur : Réglages › Général › « L’équipe de … ». Saisis l’adresse du serveur d’équipe et le code. Le nom de l’équipe sur ce serveur est facultatif. Clique sur « Entrer dans l’équipe… », puis confirme.
3. Escouade affiche les six mots de la demande. L’administrateur les compare à ceux de son écran, puis clique sur « Mots identiques ».

L’Overseer d’équipe de ce serveur se règle dans le même espace : Réglages › Overseer › « Overseer d’équipe de … ». Choisis son harness et son modèle, puis clique sur « Allumer… ». « Éteindre… » laisse la main à une autre machine. « Arrêter… » l’arrête sur ce serveur jusqu’au prochain « Allumer… ». En dessous, ce qu’il fait : les projets qu’il suit, ce qu’il a lancé, ou pourquoi il ne tourne pas. Les [stratégies](managed-policies) de l’équipe s’appliquent.

Ces gestes sont réservés aux postes appairés, jamais à un téléphone. Chacun demande une confirmation et s’inscrit dans le journal du serveur, sans le code ni les six mots. En ligne de commande : `escouade-server team pair` et `escouade-server team overseer`.

## La clé de secours

Celui qui crée l’équipe en devient le propriétaire et reçoit sa **clé de secours** : 24 mots, montrés une seule fois, dont il retape trois. Si tous les administrateurs perdent leurs appareils, ces mots et l’accord de l’hébergeur du serveur ramènent l’équipe : Réglages › Serveurs › « Récupérer une équipe ». Il te demande de comparer un code de vive voix, et n’a aucune clé à te donner.

- Note-les à la création avec les six mots de l’équipe, montrés en dessous : imprime-les, ou garde-les dans le gestionnaire de mots de passe de l’organisation. Jamais dans un message. La récupération demande les 24 mots et les six mots.
- Tant qu’ils ne sont pas confirmés, Membres le dit. Si l’app a été fermée avant, les mots sont perdus : « Nouvelle clé de secours… », dans Administration, en fait une autre.
- Une récupération donne une nouvelle clé de secours ; l’ancienne n’ouvre plus rien.
- Un administrateur est parti ? Membres propose « Refaire la clé de secours ».

Un simple membre n’a pas de clé de secours à garder.

## Projets de l’équipe

L’onglet Projets de la fenêtre de l’équipe montre sa liste de projets, chiffrée : le serveur n’en lit ni les noms ni les adresses. Pour y mettre un de tes projets : [« Partager »](#partager-un-projet).

- **Sur ce poste** : les projets de la liste dont un dépôt est déjà cloné ici, reconnus à l’adresse de leur dépôt. « Rattacher à l’équipe » en fait un projet de l’équipe, sans nouveau clone : ce que l’équipe impose et recommande vaut alors pour lui. Ton nom et ton logo restent.
- **À cloner** : les autres, chacun avec ses adresses entières, sa branche et qui y a accès. « Cloner » ouvre l’assistant « Nouveau projet » sur le clone. **Vérifie les adresses avant de cloner.** Le clone passe par tes comptes sur l’hébergeur de code (tes identifiants git, tes clés ssh) ; sans accès, l’assistant le dit (« Demande l’accès à acme/api sur GitHub »).
- Un projet réservé à d’autres membres est marqué « Réservé à certains membres ».
- Un administrateur peut aussi ajouter un projet à la main, le modifier ou le retirer. Seules les adresses `https://` et ssh y entrent.

## Le Kanban de l’équipe et les tickets d’avant

- **Sans identifiant à copier.** L’entrée d’un projet dans la liste porte son Kanban d’équipe, chiffré comme le reste. Rattacher le projet, ou le cloner depuis la liste, rejoint ce Kanban : tu vois ses tickets aussitôt. Sous chaque projet, l’écran dit « Kanban de l’équipe rejoint », « Kanban de l’équipe inscrit » ou « Pas encore de Kanban de l’équipe ».
- **Qui l’inscrit.** « Partager » l’inscrit, avec le reste. Pour un projet ajouté à la liste à la main, un administrateur l’inscrit en partageant son Kanban ; un membre le propose, et l’administrateur voit dans Projets « Un membre propose son Kanban pour ce projet » et « Inscrire le Kanban ». Un projet hors de la liste se rejoint toujours par l’identifiant de son Kanban.
- **Rattacher écrit la clé `team`** du `.escouade.yml` du dépôt (l’adresse du serveur, l’id de l’équipe et du projet, le nom de l’équipe ; rien de secret). Commite-la : qui ouvrira le dépôt verra que le projet est de l’équipe. Escouade ne commite rien.
- **« Verser à l’équipe »**, sur le Kanban, fait seule la dernière étape de « Partager » : elle met dans le Kanban de l’équipe les tickets d’avant : ceux des fichiers `.escouade/tickets/` ([Partager le Kanban](shared-board)) et ceux de ce poste que tu coches (« Tout cocher » est là). Un aperçu dit d’abord quels tickets partent, ce qui part (clé, titre, description, critères, colonne…) et ce qui reste sur ton poste (images, fichiers joints, compte, modèle, harness) ; la mémoire partagée part avec, cochée. Rien ne part avant « Verser ».
  - Tant que l’équipe n’a pas encore la mémoire partagée sur le serveur, l’aperçu nomme aussi les souvenirs de `.escouade/memory/` : « Verser aussi la mémoire partagée » les envoie avec les tickets, sans les retirer du dépôt. Rattacher le projet ou rejoindre son Kanban ne les envoie jamais à ta place. S’ils ne partent pas (déjà sur le serveur, gardés dans le dépôt par l’équipe, projet privé), l’aperçu dit pourquoi. La spec et les décisions restent dans le dépôt.
  - Les tickets des fichiers gardent leur id : versés deux fois, ou par deux collègues en même temps, ils ne sont jamais en double.
  - Un ticket versé prend une clé de l’équipe (`ACM-4`) ; un ticket importé de Jira, GitHub… garde la sienne. Sa carte dit « Ancienne clé : DEM-12 », et il se trouve encore par elle.
  - Les fichiers sont alors figés : Escouade ne les écrit plus, et l’écran te propose de les retirer du dépôt (`git rm -r .escouade/tickets`), sans rien supprimer ni commiter.

## Un dépôt qui nomme une équipe

Quand tu ouvres un dépôt dont le `.escouade.yml` porte la clé `team`, une bande le dit en haut de la fenêtre :

- **Tu n’es pas dans cette équipe** : « Ce projet appartient à l’équipe Acme sur team.acme.fr. » « Demander une invitation » ouvre l’écran « Rejoindre une équipe », avec l’adresse du serveur : demande son code, ou un lien, à un administrateur de l’équipe.
- **Tu en es** : « Rattacher à l’équipe » rattache le projet, comme dans l’onglet Projets.
- « Ne plus proposer pour ce projet » cache la bande, jusqu’à ce que le fichier nomme une autre équipe.

Le nom et l’adresse viennent du dépôt, pas de l’équipe : la bande le dit. Escouade ne se connecte jamais seul à cette adresse, ni en montrant la bande ni en ouvrant l’écran d’entrée ; une adresse qui n’est pas celle d’un serveur d’équipe (`file://`, un mot de passe dans l’adresse…) ne montre aucune bande. Un dépôt ne peut donc pas brancher ton poste sur un serveur.

## Les réglages de l’équipe

L’équipe recommande et impose des réglages à ses projets par son `.escouade.yml` d’équipe, signé par ses administrateurs (voir [le guide du RSSI](team/security#ce-qu-une-equipe-peut-imposer)). L’onglet Réglages de la fenêtre de l’équipe le dit en mots, une ligne par réglage :

- la version en vigueur, qui l’a signée et quand, et la règle du quorum ;
- **ce que l’équipe impose**, avec la raison écrite par l’administrateur, et **ce qu’elle recommande** ;
- **ce qui est à accepter sur ce poste** (voir plus bas) ;
- « Historique » : chaque version et son changement, clé par clé. Un administrateur les change par « Modifier… ».

Dans les réglages d’un projet de l’équipe, ce qu’elle impose est grisé, avec un cadenas et « Imposé par l’équipe … » ; un choix interdit dit « non permis par l’équipe … ».

### Les accords qu’on te demande

Ce qui touche le réseau ou lance une commande ne s’applique jamais sans ton accord, sur ce poste :

- **Une clé sensible** (l’adresse d’un proxy, ses exclusions, un fichier d’autorités) arrive avec ce qu’elle permet, dit en clair : « Ce certificat permet de lire le trafic TLS d’Escouade. » « Accepter sur ce poste » l’applique.
- **Une commande proposée** (la préparation des worktrees, `launch`, la commande de test) arrive avec son texte et son empreinte. Relis-la : elle s’exécutera sur ce poste, avec tes droits, dans les projets de l’équipe. « J’ai relu, accepter » l’accepte.
- Un changement de la valeur ou de la commande redemande ton accord. « Retirer mon accord » le retire.

Une bande, en haut de la fenêtre, dit chaque nouvelle version (« L’équipe Acme a changé 2 réglages · Claire Martin, il y a 5 min · Voir ») et chaque accord en attente (« Acme demande ton accord pour 1 réglage »).

## Si l’app dit que le serveur ment

Si le serveur montre deux versions de l’équipe, revient en arrière ou change ce que ton appareil avait déjà lu, la fenêtre de l’équipe ne montre plus que l’alerte : « Le serveur montre deux versions de l’équipe : contacte un administrateur. », et pourquoi. Ton appareil cesse alors de lire l’équipe et de lui envoyer quoi que ce soit.

- Compare les six mots de la tête avec un administrateur. S’ils diffèrent, le serveur ment à l’un de vous.
- « Réessayer » relit : une lecture qui passe lève l’alerte.
- « Retirer l’équipe de cet appareil » efface son état et ses clés de ce poste.

## Ce qui n’est pas encore là

- Le rôle Lecteur : l’invitation propose Membre et Administrateur (à venir).
- L’éditeur des réglages clé par clé : « Modifier… » les fait écrire en YAML (à venir).
