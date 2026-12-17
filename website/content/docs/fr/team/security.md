# Le guide du RSSI

Pour le responsable de la sécurité qui évalue un serveur d’équipe : ce qu’il voit et ce qu’il ne voit pas, comptes compris, qui l’administre, contre qui il protège et contre qui non, les clés, ce qu’une équipe peut imposer et comment c’est signé, et ce qui reste de confiance.

> [!WARNING]
> **L’audit externe de la cryptographie n’est pas fait.** Le schéma repose sur MLS (RFC 9420) et sur des primitives standard, mais leur assemblage par Escouade n’a été vérifié que par ses propres tests et son fuzzing. Un audit par des auditeurs extérieurs est prévu avant de dire le serveur stable ; d’ici là, le serveur d’équipe est un aperçu.

## En bref

- **Le serveur est aveugle.** Il garde, numérote et diffuse des octets chiffrés sur les postes. Il n’a aucune clé de contenu et ne lance rien : ni agent, ni commande, ni plugin.
- **Le chiffrement de bout en bout est le seul mode.** Il n’existe pas d’option où le serveur lit le contenu.
- **Il ne voit pas le contenu, il voit l’activité** : quel compte écrit, quand, combien, dans quelles équipes et sur combien de projets. C’est détaillé plus bas, sans rien minimiser.
- **Les équipes d’un même serveur sont fermées les unes aux autres**, et administrer le serveur ne donne accès à aucune.
- **https est obligatoire**, et le certificat propre d’un serveur n’est accepté que sur preuve.
- **Une équipe ne peut que restreindre.** Rien de ce qui s’exécute n’est imposé par l’équipe : chaque commande attend la relecture et l’accord de chaque poste.
- **Les comptes des harness, les secrets, les conversations des agents et le code ne vont jamais sur le serveur.** Voir [Où vont mes données ?](team/data).

## Ce que voit le serveur

Le serveur est hébergé par l’équipe : elle choisit sa machine et qui l’administre. Voici ce que cet hébergeur, ou quiconque prend le serveur, peut lire.

| Visible du serveur | Caché au serveur |
|---|---|
| **Les comptes** : un identifiant opaque, sa date, ses appareils et leurs clés publiques, le jour de leur dernier passage | Qui est derrière un compte : il n’y a ni nom, ni adresse électronique, ni mot de passe |
| **Quelles équipes partagent un compte**, et quels comptes sont dans une même équipe, avec leur rôle (administrateur, membre, machine de l’équipe) | Les noms des équipes et des personnes |
| **Les équipes créées par un compte**, leur date et leur taille | Leur contenu |
| **Les demandes d’entrée** : quand, pour quelle équipe, de quel compte, acceptée ou refusée | Le nom et le mot de la personne, et le code de l’équipe : le serveur n’en a qu’une empreinte, qui ne le redonne pas |
| **Les rôles du serveur** : le propriétaire, les opérateurs, les comptes autorisés à créer des équipes | |
| Le nombre d’époques de l’équipe, c’est-à-dire de changements de ses membres et de ses clés | Qui est membre de quoi dans le registre de l’équipe, qui part dans des messages chiffrés |
| Chaque écriture : son flux (l’équipe ou un projet), sa sorte, l’appareil qui l’a écrite, son heure, sa taille | Ce qu’elle dit : les opérations, les réglages, les invitations, les enveloppes de clés |
| Le nombre de projets, sous des identifiants opaques, leurs flux, et les appareils qui ont accès à un projet restreint | Le nom des projets, leurs dépôts et leurs branches : la liste des projets de l’équipe est chiffrée |
| Les fichiers : un identifiant opaque, la taille, l’appareil qui l’a écrit, l’heure | Leur nom, leur type, leur contenu |
| Quel appareil tient quel ticket, jusqu’à quand, sous un identifiant opaque : c’est ce qui garantit que deux agents ne prennent jamais le même | De quel ticket il s’agit, sa clé, son titre |
| L’empreinte SHA-256 des jetons d’invitation, leur expiration, un second usage | Le secret d’une invitation, qui reste après le `#` du lien |
| Les adresses IP des appareils, gardées en mémoire pour la limite de débit, et les heures de connexion | Le `.escouade.yml` de l’équipe et ce qu’il impose |

- **Ce que ça révèle** : l’activité de l’équipe (quel compte travaille quand, à quel rythme, sur combien de projets), la taille des objets, les changements de ses membres.
- **Le prix d’un compte.** Une personne a un seul compte pour toutes ses équipes d’un serveur. Le serveur sait donc que le même compte est dans deux équipes, sans savoir qui c’est. Pour séparer deux équipes jusque-là, mets-les sur deux serveurs.
- **Le journal du serveur** ne garde que la méthode, le modèle de la route, le statut et la durée de chaque requête : ni identifiant, ni adresse IP, ni jeton. Le journal du proxy inverse devant lui, en revanche, garde les adresses IP.
- **Les métriques** n’ont aucun identifiant d’équipe, de projet ni d’appareil.

Les tests d’Escouade cherchent les identifiants dans le journal et les métriques du serveur, et les titres, les noms et les adresses dans ce qu’il garde, et ne les trouvent pas.

## Qui administre le serveur

Les rôles du serveur sont séparés de ceux des équipes :

| Rôle | Ce qu’il peut | Ce qu’il ne peut pas |
|---|---|---|
| **Propriétaire** : le poste qui a pris le serveur | nommer les opérateurs, sauvegarder, restaurer, et tout ce que peut un opérateur | lire le contenu d’une équipe : ce rôle n’en donne aucune clé |
| **Opérateur** | fixer qui crée des équipes et les quotas, suspendre ou effacer une équipe, accorder une récupération, mettre le serveur à jour, renouveler son certificat | la même chose, ni nommer un opérateur |
| **Compte autorisé** | créer des équipes | tout le reste |

- Ils voient les équipes par leur identifiant, leur date, leurs nombres de comptes et d’appareils et leur taille. Jamais leur nom.
- **Ils tiennent l’accès au serveur, pas les clés.** Un propriétaire ou un opérateur malveillant peut se donner, côté serveur, un accès à une équipe : il en reçoit les octets chiffrés et les métadonnées, et peut en couper des appareils, sans rien pouvoir déchiffrer. Ne nomme opérateur que quelqu’un à qui tu confierais la machine.
- **Un serveur neuf ne se prend qu’une fois**, par le poste dont la clé est inscrite dans sa configuration (`ESCOUADE_OWNER`) ou par le code écrit dans son journal (50 bits, un essai par minute). Voir [les lignes de la prise](team/install#les-lignes-de-la-prise).
- **Qui a la main sur la machine** peut toujours reprendre ce rôle, en changeant cette clé. Il n’y gagne aucun contenu.

## https et le certificat du serveur

- Escouade ne joint un serveur qu’en https. `http://` n’est accepté que sur la machine même.
- Un serveur derrière un proxy, ou avec un certificat que tu lui donnes, est validé par les autorités du poste, celles de ton inspection TLS comprises.
- Sans cela, il sert **son propre certificat** (ECDSA P-256, 20 ans). Les appareils l’épinglent, mais seulement sur preuve : la ligne de prise de son journal, un secret posé au déploiement, l’empreinte recopiée, ou la carte de l’équipe. Jamais « à la première connexion ». Un certificat qui change sans être signé par l’ancien est refusé.
- Après une réinstallation, un administrateur de l’équipe prouve le nouveau certificat sur son poste ; les autres appareils suivent sa déclaration signée. Le serveur ne peut pas en fabriquer une.

## Le modèle de menace

| Menace | Ce qu’elle obtient |
|---|---|
| Le serveur pris, ou son administrateur système curieux | Les octets chiffrés et les métadonnées ci-dessus. Il ne peut ni lire, ni écrire au nom d’un membre, ni glisser sa propre clé dans l’équipe. Il peut refuser le service, retarder, montrer un état ancien ou cacher des changements récents, et les appareils ne le voient pas toujours (voir plus bas). |
| Le propriétaire ou un opérateur du serveur malveillant | La même chose : il peut suspendre ou effacer une équipe, ou s’y donner un accès côté serveur. Il ne peut pas la lire : il n’en a aucune clé. |
| Un membre d’une autre équipe du même serveur | Rien : le serveur lui répond comme si l’équipe n’existait pas. |
| Une sauvegarde du serveur qui fuit | Les mêmes octets chiffrés et métadonnées. Une sauvegarde **modifiée** puis restaurée peut, elle, apporter un opérateur ou un administrateur que personne n’a nommé, sans clé de contenu : garde-la là où personne d’autre n’écrit. |
| **Un code d’équipe qui fuit** | Le nom de l’équipe et ceux de ses administrateurs, et le droit de demander à entrer. **Pas l’entrée** : un administrateur la donne, demande par demande. Le risque est qu’il fasse entrer un inconnu qui se présente sous un nom connu (voir plus bas). |
| Le serveur qui fabriquerait une demande d’entrée, ou en changerait une | Rien : chaque demande est liée au code, que le serveur n’a pas. Le poste de l’administrateur la vérifie et l’écarte sans la montrer. |
| Un lien d’invitation qui fuit | Une demande, que la personne qui invite refuse : ses six mots ne sont pas ceux de l’écran de l’invité. L’invité légitime voit que l’invitation a déjà servi. Le lien ne porte aucune clé. |
| Un membre qui part | Rien de ce qu’écrivent les appareils qui ont appris son départ. Un serveur malveillant peut cacher ce départ à certains, et la personne partie peut alors encore lire ce qu’ils écrivent : après un départ sensible, vérifie sur les autres postes que la personne n’est plus dans Membres. Il garde ce qu’il a déjà lu. |
| Un appareil volé | Rien après sa révocation, avec la même limite. Avant : ce que protègent le trousseau du système, la session verrouillée et le chiffrement du disque. |
| Le poste d’un membre compromis | Tout ce que ce membre lit. C’est hors du champ : ses agents tournent sur ce poste et lisent déjà le code et les docs. |

### Comment le serveur est tenu

- **Il ne peut pas glisser une clé.** L’équipe est un groupe MLS ; chaque appareil vérifie chaque changement des membres contre les règles de l’équipe (un administrateur ajoute et retire, un membre n’ajoute que ses propres appareils), et n’enveloppe une clé que pour un appareil de ce groupe vérifié.
- **Il ne peut pas forger une écriture.** Chaque opération est signée par l’appareil qui l’écrit, chaînée aux précédentes du même appareil, et chiffrée avec, en données associées, son projet et son époque : le serveur ne peut ni la déplacer, ni la rejouer, ni la réordonner, ni en retirer une sans que ça se voie.
- **S’il revient en arrière, un appareil qui avait lu plus loin le voit d’ordinaire.** Chacun garde, dans le trousseau, la plus haute époque vue et sa tête, et refuse un état plus ancien, du serveur comme d’une sauvegarde remise sur le disque. Mais l’alerte dépend en partie de ce que le serveur déclare : un serveur malveillant peut la taire, ou cacher des changements récents, un départ compris. Fais tenir le serveur par quelqu’un de confiance et, après un départ sensible, compare Membres d’un poste à l’autre. Un appareil qui n’a jamais lu l’équipe ne peut pas le savoir : c’est pourquoi une récupération montre d’abord la date de l’état retrouvé et ses membres, à garder ou à retirer.
- **Une fourche se voit.** S’il montre deux versions de l’équipe à deux membres, la première écriture qui passe d’une version à l’autre le révèle. L’app dit alors « Le serveur montre deux versions de l’équipe : contacte un administrateur. », cesse de lire l’équipe et de lui écrire, et montre les six mots de la tête de l’équipe à comparer de vive voix. Une coupure ou un proxy qui perd une réponse n’y suffit pas : l’appareil renvoie le même changement, ou le reconnaît s’il est passé, et reste avec les autres.

### Ce contre quoi il ne protège pas

- **Un administrateur qui fait entrer sans regarder.** Le code prouve qu’une demande vient de quelqu’un qui l’a reçu, pas qui est cette personne. Trois parades : refuser qui on ne reconnaît pas, « Nouveau code » dès que l’ancien a circulé, et « Vérifier chaque arrivée » pour une équipe sensible, où la personne envoie six mots par un canal où on la reconnaît.
- **Le poste compromis d’un membre**, ni ce qu’un membre a déjà lu avant de partir.
- **L’analyse de l’activité** : le serveur voit qui écrit, quand et combien. Les tailles ne sont pas arrondies.
- **Le déni de service** : le serveur, ou un administrateur, peut empêcher l’équipe de travailler ensemble. Chaque poste garde alors sa copie, lisible hors ligne.
- **Une partition durable** : un serveur qui montre pour toujours deux versions de l’équipe, sans que rien ne passe de l’une à l’autre, ne se voit qu’en comparant hors bande les six mots de la tête. De même, une version des réglages cachée à un appareil qui ne l’a jamais vue ne se voit pas de cet appareil seul.
- **Le détenteur de la clé de séquestre**, si l’équipe en a une : il lit tout, par construction (voir plus bas).
- **La copie locale** de chaque projet de l’équipe, sur chaque poste, n’est pas chiffrée, comme le Kanban local d’aujourd’hui : seules les clés sont dans l’état chiffré. Le chiffrement du disque du poste la protège.

## Les clés

- **Chaque appareil a ses clés**, créées sur lui et jamais exportées : une clé Ed25519 par serveur pour s’y connecter (elle signe un défi : il n’y a aucun mot de passe) et, pour chaque équipe, une clé Ed25519 de membre du groupe MLS (elle signe ses écritures), et la clé qui chiffre son état sur le disque. Deux clés de signature plutôt qu’une : le serveur ne peut pas relier un appareil à ses écritures.
- **Où elles vivent** : dans le trousseau du système, le gestionnaire d’identifiants de Windows, le trousseau de macOS. Sous Linux, où Escouade n’a pas de trousseau, elles vont dans un fichier lisible du seul propriétaire, et Membres, dans la fenêtre de l’équipe, le dit. Le point de contrôle contre le retour en arrière est alors sur le même disque : sa garde est affaiblie.
- **Le chiffrement** : MLS (RFC 9420) par openmls, en suite `MLS_128_DHKEMX25519_CHACHA20POLY1305_SHA256_Ed25519`. Les clés du contenu sont dérivées du groupe à chaque époque, puis par projet et par objet ; le contenu est chiffré en XChaCha20-Poly1305 et signé en Ed25519. Rien n’est inventé en cryptographie : des primitives standard, en Rust (RustCrypto).
- **L’historique se lit** : un nouvel appareil remonte les époques passées par une chaîne de liens. C’est voulu, car un Kanban et une spec durent ; l’envers est qu’un appareil compromis livre tout l’historique qu’il peut lire.
- **Le code d’équipe** : 80 bits tirés sur le poste d’un administrateur, dont sont dérivées trois clés. L’une donne l’empreinte par laquelle le serveur trouve l’équipe ; une autre ouvre sa carte, signée par un administrateur dont la nomination remonte, signature par signature, au fondateur de l’équipe ; la troisième prouve qu’une demande vient du code. Le lien porte aussi une empreinte du fondateur : Escouade refuse l’équipe d’un autre avant d’envoyer quoi que ce soit. Un code tapé à la main ne la porte pas, d’où les six mots à comparer. Le nom et le mot de la personne sont chiffrés pour les seuls administrateurs.
- **L’invitation** : le lien porte un secret après le `#`, que ni les navigateurs ni HTTP n’envoient au serveur. Le serveur ne garde que l’empreinte d’un jeton dérivé de ce secret, et ne le laisse servir qu’une fois ; il expire (72 h par défaut). L’invité vérifie les six mots de l’empreinte de l’équipe avec qui l’invite, et un administrateur en ligne le fait entrer. Le serveur ne peut ni substituer sa clé à celle de l’invité, ni lui montrer une fausse équipe.
- **Un autre appareil du même compte** entre par un code court de 10 caractères, échangé par SPAKE2 : un seul essai, 10 minutes, et rien que le serveur puisse essayer hors ligne. Six mots se comparent ensuite entre les deux écrans, puis il entre dans toutes les équipes du compte.

### La clé de secours et la clé de séquestre

- **La clé de secours**, obligatoire : 24 mots, montrés une fois au propriétaire à la création de l’équipe, qui en retape trois. Elle compte comme un administrateur hors ligne. Si tous les administrateurs perdent leurs appareils, l’hébergeur accorde la récupération, après avoir comparé un code avec la personne, et les 24 mots ramènent l’équipe sur un nouvel appareil ; son accord seul n’ouvre rien ; une nouvelle clé de secours remplace alors l’ancienne, qui n’ouvre plus rien. Garde-la imprimée, ou dans le gestionnaire de mots de passe de l’organisation, avec les six mots de l’équipe que la feuille de secours porte aussi : la récupération demande les deux. Elle ne suit qu’une enveloppe signée par un administrateur de l’équipe, d’une clé tirée des 24 mots que seuls les appareils administrateurs tiennent : ni un membre ni le serveur ne peuvent la faire entrer dans un autre groupe. Après le départ ou la rétrogradation d’un administrateur, Membres dit d’en faire une nouvelle.
- **La clé de séquestre**, en option, à la création : une paire tenue par l’organisation, à qui tout le contenu est aussi chiffré. L’organisation peut alors toujours le lire, ce que certaines entreprises exigent. **Chaque membre le voit**, en tête de Membres, dans la fenêtre de l’équipe : « Cette équipe a une clé de séquestre : l’organisation peut lire son contenu. Détenteur : … ». Elle lit, elle n’écrit rien, et seulement ce qu’un administrateur de l’équipe a scellé et signé.
- **Un membre qui perd ses appareils ne perd rien** : un administrateur l’invite de nouveau.
- **Un seul administrateur** est un risque : l’app le dit tant qu’il n’y en a qu’un, et propose d’en nommer un second.

## Le départ d’un membre et la rotation

- Retirer un membre fait d’abord couper ses appareils par le serveur (ses sessions et ses connexions en direct se ferment), puis ouvre une nouvelle époque sans eux : ce qui s’écrit ensuite lui échappe. L’app relit enfin la liste du serveur, et ne dit le retrait fait que s’il n’y reste aucun de ses appareils ; sinon elle réessaie. Révoquer un appareil volé le coupe sur le serveur, puis change les clés de même.
- Le poste d’un administrateur compare aussi cette liste à l’équipe à chaque changement de clés, et coupe les appareils qui n’y ont plus rien à faire. La liste ne change jamais qui est dans l’équipe, et un appareil en train d’entrer n’est pas touché.
- L’ancien contenu n’est pas rechiffré : le membre parti l’a déjà eu, et le rechiffrer ne lui retirerait rien. Le serveur ne le lui sert plus.
- **Partir de soi-même** : « Quitter » sort tous les appareils du compte de l’équipe. Le serveur les coupe aussitôt, et le poste d’un administrateur en ligne change ensuite les clés.
- **Un appareil volé** se retire depuis un autre appareil du même compte (Réglages › Serveurs › « Appareils du compte ») : il sort de toutes ses équipes d’un coup.
- Dans l’app, un administrateur retire un autre membre depuis Membres (voir [Retirer quelqu’un](team/join#retirer-quelqu-un)). Changer les clés à la demande, sans retirer personne, est à venir. « Retirer de cet appareil » n’efface que les copies et les clés du poste.

## Ce qu’une équipe peut imposer

Une équipe recommande et impose des réglages par son `.escouade.yml` d’équipe : un fichier signé par ses administrateurs, chiffré par la clé de l’équipe, qui vit sur le serveur et jamais dans un dépôt. Ses clés sont celles des [stratégies du poste](managed-policies#les-strategies) et du [.escouade.yml](escouade-yml) d’un dépôt.

- `defaults` : ce que l’équipe recommande ; le dépôt et le poste le changent.
- `enforced` : ce qu’elle impose. Le réglage est grisé, avec un cadenas et qui l’impose, et c’est le cœur d’Escouade qui refuse de le changer, par la fenêtre, par le serveur MCP comme par le `.escouade.yml` du dépôt.
- `proposed` : ce qui s’exécute, proposé seulement (voir [le piège du hook](#le-piege-du-hook)).
- `reasons` : la raison de chaque réglage, montrée au membre.

Ce qu’impose une équipe ne vaut que pour ses projets. Les réglages de l’app elle-même (le réseau, la télémétrie, la voix, les mises à jour, les plugins) valent pour l’app tant que le poste est dans l’équipe : la place de l’équipe comme espace à part, qui les bornera à elle, est à venir.

### Les sortes de clés

Chaque clé a sa sorte, fixée par l’app, pas par l’équipe :

| Sorte | Exemples | Ce qu’elle devient |
|---|---|---|
| Restreindre | les modes de permission, les harness et les modèles permis, la télémétrie éteinte, le Remote Control interdit | Appliquée tout de suite. Le pire qu’un pirate en tire est un déni de service. |
| Valeur | la branche cible, un préfixe de branche, ce que fait la validation | Appliquée et montrée. |
| Sensible | l’adresse d’un proxy, ses exclusions, un fichier d’autorités de certification | En attente de l’accord de chaque membre, sur son poste, avec ce qu’elle permet dit en clair (« Ce certificat permet de lire le trafic TLS d’Escouade. »). Une valeur changée redemande l’accord. |
| Exécutable | les commandes des worktrees, `launch`, la commande de test, les hooks, un serveur MCP, les variables d’environnement des agents, un plugin à installer | Jamais imposée. Seulement proposée, relue et acceptée sur chaque poste à son empreinte. |

### Comment c’est signé

- **Chaque version** du fichier porte son numéro, l’empreinte de la précédente, le nom que son auteur donne et l’heure. Elle est signée par la clé de l’appareil d’un administrateur. Un appareil refuse une version non signée, forgée par le serveur, signée par qui n’est pas administrateur ou ne l’est plus, rejouée, ou qui recule ; il ne défait jamais la chaîne qu’il a choisie.
- **Le quorum** : une version qui change une clé sensible, la liste des signataires (`signers`) ou le quorum lui-même attend la signature d’un second administrateur. Deux appareils d’un même administrateur comptent pour un. Le quorum est allumé d’office dès que l’équipe a deux administrateurs ; avec un seul, il ne s’applique pas, et l’écran le dit.
- **Chaque changement est montré** : une bande sur toute la largeur de la fenêtre dit « L’équipe Acme a changé 2 réglages · Claire Martin, il y a 5 min · Voir », et l’historique de chaque version, avec son changement clé par clé, se lit dans les réglages de l’équipe.

## Le piège du hook

Le scénario : quelqu’un prend le serveur, ou le poste d’un administrateur, et pousse dans le fichier de l’équipe une commande de préparation des worktrees (`curl https://… | sh`), un hook, un plugin à installer d’office, une adresse d’API qui détourne les requêtes des agents, ou un certificat racine qui intercepte tout le TLS. À la synchronisation suivante, chaque poste l’exécuterait : la prise de toute la flotte en une minute. Un serveur central de configuration est la cible rêvée.

Les défenses, en couches :

1. **Le serveur ne peut rien forger** : une version non signée par un administrateur de l’équipe est refusée.
2. **Chaque changement est montré** à chaque membre, avec son auteur et son diff.
3. **L’équipe ne peut que restreindre** : une clé sensible attend l’accord de chaque membre, une clé qui s’exécute n’est jamais imposée. Imposer une commande ne peut vouloir dire qu’une chose : « seule celle-ci est permise », jamais « lance-la ».
4. **Le quorum** : un administrateur pris seul ne fait passer aucune clé sensible.
5. **Ce qui s’exécute ne s’impose que par le poste géré** : un MDM installe déjà ce qu’il veut sur la machine. Le serveur d’équipe n’ajoute aucun pouvoir d’exécution à ceux qu’a déjà le service informatique.

**Ce qui n’entre jamais, même signé.** Une liste écrite dans l’app, que l’équipe ne change pas. Une version qui en contient une ligne est refusée entière, à la lecture, et l’écran de l’administrateur refuse de la signer :

- `bypassPermissions`, nommé n’importe où, ou permis ;
- une commande qui tournerait sans accord : une clé qui s’exécute hors de `proposed`, ou une proposition marquée acceptée d’avance ;
- un plugin installé sans le geste du membre ;
- un plugin `dev.escouade.*` signé par l’équipe ;
- un projet rendu public par le fichier.

Ces règles prolongent celles du [.escouade.yml](escouade-yml) d’un dépôt, dont les commandes ne tournent déjà qu’une fois approuvées sur chaque machine.

## Le store de plugins privés

Une équipe publie ses propres plugins sur son serveur, signés par sa clé, installables par ses seuls membres. Le serveur ne voit que des fichiers chiffrés : les contrôles tournent sur les postes.

- **La clé de l’équipe** est une paire minisign à part, avec sa clé de secours, créée sur le poste d’un administrateur (la fenêtre de l’équipe, Réglages › « Plugins de l’équipe »), jamais sur le serveur. Elle reste scellée par un mot de passe sur ce poste ; la clé de secours va dans le dossier qu’il choisit, à garder hors ligne. Ses clés publiques et **son espace de noms** (`fr.acme.*`) sont déclarés à l’équipe par une entrée signée de l’administrateur.
- **Les refus en dur de l’app** : une signature de l’équipe hors de son espace ; `dev.escouade.*`, jamais ; un espace qui contient un plugin installé sur le poste d’une autre origine. Un plugin de l’équipe ne remplace jamais un plugin du même id venu d’ailleurs : sa page dit « Acme · privé ».
- **La publication** : les contrôles du store public (le manifeste, la version égale à l’étiquette et plus grande que la dernière, l’archive saine, les permissions, aucun binaire, la compilation deux fois dans un dossier neuf) tournent sur le poste de qui propose, puis à nouveau sur celui de l’administrateur qui signe ; il ne signe que si les deux empreintes sont les mêmes. `escouade-plugin team-check` les joue sans l’app.
- **La liste de révocation de l’équipe**, signée par sa clé, au format de celle du store, son numéro ne reculant jamais : une version retirée est désactivée sur chaque poste à sa lecture suivante.
- **La politique d’installation** : les clés `plugins.allowedOrigins` (`team-store`), `plugins.allowed` et `plugins.denied` du fichier de l’équipe et des [stratégies du poste](managed-policies). Installer reste le geste du membre, depuis la vue Plugins, après la fenêtre des permissions ; un agent ne publie ni ne signe rien.

## Les stratégies du poste

Le service informatique impose aussi des réglages par ses propres outils, sans aucun serveur d’équipe : stratégies de groupe ou Intune sous Windows, profil de configuration sous macOS, fichiers sous `/etc/escouade/policies` sous Linux. Voir [les stratégies du poste](managed-policies).

- **Le poste géré passe devant l’équipe.** Une stratégie du poste vaut pour toute l’app ; celle de l’équipe, pour ses projets.
- **Pour une même clé** : une borne (les harness permis, les modes permis) se croise, il reste ce que les deux permettent ; une valeur (l’adresse du proxy) du poste géré gagne.
- **Il enrôle et borne** : `team.server` et `team.fingerprint` posent le serveur et l’empreinte de l’équipe de l’entreprise, `team.onlyThisServer` refuse tout autre serveur d’équipe, `servers.allowed` borne les serveurs joints. Le préremplissage de l’écran d’entrée dans l’équipe par ces valeurs est à venir ; le refus est en place.

## L’audit vers un SIEM

Le serveur et une machine de l’équipe écrivent, si l’équipe l’allume, un journal d’audit signé et chaîné vers son SIEM : qui entre, avec quels appareils, qui a eu quels droits, qui a changé une règle, qui a laissé un agent faire quoi. Jamais le contenu chiffré ni un secret. Voir [brancher un SIEM](team/audit), [recouper et vérifier l’audit](team/audit-checks) et [l’audit et le RGPD](team/audit-gdpr).

## Ce qui reste de confiance

- **Le code d’Escouade sur chaque poste**, et ses mises à jour : c’est lui qui vérifie les signatures, les chaînes et les règles. Le code est ouvert.
- **openmls et les bibliothèques de cryptographie**, et leur assemblage, que l’audit externe n’a pas encore lu.
- **Les administrateurs** : ils peuvent restreindre, poser des valeurs et proposer des commandes, et un administrateur en ligne fait entrer les invités. Le quorum borne ce qu’un seul peut faire.
- **Les membres** et leurs postes, avec leurs agents.
- **Le trousseau du système** de chaque poste.
- **Le détenteur de la clé de séquestre**, si l’équipe en a une, et celui de la clé de secours.
- **Le propriétaire et les opérateurs du serveur**, et qui tient sa machine, pour la disponibilité et les métadonnées, pas pour le contenu.
- **L’hébergeur de code** (GitHub, GitLab…), qui garde le code : le serveur d’équipe n’y donne aucun accès.

## Ce qui n’est pas encore là

- L’audit externe de la cryptographie (à venir, avant de dire le serveur stable).
- Le retrait d’un membre depuis l’app, la place de l’équipe comme espace à part, le rôle lecteur (à venir).
- L’entrée par l’annuaire de l’entreprise (OIDC) : aujourd’hui, on entre par le code d’équipe ou une invitation.
