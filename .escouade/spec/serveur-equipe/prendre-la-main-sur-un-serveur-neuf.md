---
title: "Prendre la main sur un serveur neuf"
subject: "serveur-equipe"
sources: ["docs/TEAM-MULTI.md §4.3, §4.4, §4.5, §5, §10.2, §17 (usages 5 à 8)","crates/escouade-cert (le certificat propre, les preuves, la rotation, le vérificateur du client, la clé d’installation : setup.rs)","crates/escouade-team-server/README.md (https : le certificat propre du serveur)","deploy/README.md (https: the server's own certificate)","src-tauri/src/servers/install.rs, src-tauri/src/servers/coolify.rs, src/components/settings/InstallServer.svelte (« Installer un serveur »)"]
tickets: ["ESC-871","ESC-857","ESC-872","ESC-874","ESC-875","ESC-861","ESC-878","ESC-869","ESC-918","ESC-977"]
decisions: []
compared: null
---

# Prendre la main sur un serveur neuf

Devenir propriétaire d'un serveur qu'on vient de lancer, depuis Escouade seul, sans qu'un inconnu le prenne avant soi, et sans console. Vaut pour les deux sortes : le serveur d'équipe (`escouade-team-server`) et le serveur d'exécution (`escouade-server`). Le mécanisme retenu (la clé du propriétaire inscrite d'avance, `ESCOUADE_OWNER`, posée par Escouade quand il déploie ; la clé d'installation, un UUID v4 posé dans `ESCOUADE_SETUP_KEY` ; et le code de prise du journal en dernier recours) est décrit dans `docs/TEAM-MULTI.md` §5. **Tout est construit** (la clé d'installation par ESC-977) : https obligatoire et la confiance dans le certificat du serveur, que la prise lie (EX-0, ESC-872) ; la prise d'un serveur d'exécution (EX-2, ESC-874) et celle d'un serveur d'équipe (MT-2, ESC-861) ; « Installer un serveur » sur Coolify (EX-4, ESC-878), ci-dessous.

## https obligatoire

- Escouade ne joint un serveur qu'en `https://` (`wss://`). `http://` n'est permis que vers `localhost`, `127.0.0.1` et `::1`. Ailleurs, refusé avant toute requête : « Escouade ne se connecte qu’en https. Donne l’adresse en https:// du serveur. »
- **Chaque serveur choisit au démarrage**, et le dit au journal :
  - sur la boucle locale (et, pour le serveur d'exécution, sur sa socket Unix) : http, pour cette machine seule ;
  - **en mode proxy** (`--behind-proxy`, `ESCOUADE_TEAM_BEHIND_PROXY=1` / `ESCOUADE_SERVER_BEHIND_PROXY=1` ; impliqué par `--trust-proxy`, et par `--allow-host` pour le serveur d'exécution) : http pour le proxy qui tient TLS (Caddy, Traefik de Coolify) ; `/.well-known/escouade` dit `"tls": "public"` ;
  - avec un certificat donné (`--tls-cert`, `--tls-key`, PEM) : ce certificat ;
  - sinon, **son propre certificat**.
- Les exemples Docker et Coolify des deux serveurs sont en mode proxy.

## Le certificat propre du serveur

- Tiré au premier démarrage par rcgen dans le dossier des données, sous `tls/` (`/data/tls` pour le serveur d'équipe, `/data/.escouade/tls` pour celui d'exécution, dans leurs images) : **ECDSA P-256, auto-signé, valable 20 ans**, au nom de la marque et de l'id du serveur (`escouade-team-server <id>`, `escouade-server <id>`, l'id tiré avec lui).
- **Ses noms** : ceux de `ESCOUADE_TLS_NAMES` (noms et adresses, séparés par des virgules ou des espaces), sinon le nom de la machine, `localhost`, `127.0.0.1`, `::1` et ses adresses sortantes. Des noms changés refont le certificat avec la même clé : son empreinte ne change pas.
- **Son empreinte** : le SHA-256 de sa clé publique (SPKI), montrée en base32 par groupes de 4 ; sa forme courte (80 bits, 16 caractères) entre dans le code de prise. Le journal l'écrit à chaque démarrage.
- **Sa clé privée ne sort jamais** : `tls/key.pem` (0600), aucune route ni commande de l'API ne la rend, et la sauvegarde du serveur d'exécution la laisse de côté (celle du serveur d'équipe porte sur la base et les fichiers, pas sur `tls/`). Un serveur restauré sans elle en tire une neuve : voir *Un serveur réinstallé ou restauré*.
- **Un certificat donné le remplace** : au démarrage qui le prend, le serveur signe par sa propre clé le passage vers lui (la même déclaration qu'une rotation), puis l'efface ; les appareils qui l'avaient épinglé le suivent, sur la validation publique désormais.
- `/.well-known/escouade` dit `tls` (`own` ou `public`) et la chaîne des rotations signées (`rotations`) ; jamais une clé.

## La confiance du client

- **Ce qu'il valide** : d'abord la validation publique (les autorités du système et de Réglages › Avancé › Réseau, l'inspection du proxy comprise) : **certificat public**. Sinon, un certificat auto-signé à la marque d'Escouade, dont la signature tient : **certificat propre**, à épingler. Sinon : **refusé**, « Le certificat de {hôte} n’est pas valable : Escouade ne s’y connecte pas. »
- **Les épingles** : par `hôte:port`, le SHA-256 de la clé, l'id et la sorte du serveur, dans `server-pins.json` du dossier des données. Un serveur épinglé n'est plus validé que par son empreinte.
- **Un fichier d'épingles illisible** (ESC-909) ne vaut pas « aucune épingle » : plus rien ne dit quel serveur avait son propre certificat, donc Escouade ne se connecte plus à aucun serveur en https tant qu'il n'est pas prouvé de nouveau. Réglages › Serveurs et « Ajouter un serveur » le disent et le proposent : par l'empreinte du journal pour un certificat propre, par un clic pour un certificat public valable. Le fichier illisible est gardé à côté (`server-pins.json.unreadable`).
- **Aucune redirection n'est suivie** (ESC-909) par la sonde, la prise, le client d'équipe et l'espace d'un serveur : un serveur d'Escouade n'en fait jamais, et ce qu'on lui envoie n'est pas pour un autre. L'écran dit « {hôte} renvoie vers {adresse} », sans la suite de l'adresse après le `?`. Les autres requêtes de l'app (mises à jour, modèles de voix, store, extensions) suivent les leurs : leurs fichiers sont vérifiés par signature ou par empreinte, ou leurs adresses jugées une à une.
- **Les réponses lues avant de connaître le serveur sont bornées** (ESC-909) : 64 Ko pour la sonde et la prise, 16 Ko pour la reconnaissance ; le reste n'est pas lu.
- **Rien de secret avant une preuve** : la sonde ne lit que `/.well-known/escouade`. Un serveur au certificat propre non épinglé répond « {hôte} a son propre certificat. Pour s’y fier, Escouade a besoin du code de prise de son journal, ou de son empreinte. » Le client qui porte les jetons refuse sa poignée de main.
- **Les preuves**, vérifiées contre le certificat présenté à l'instant, avant d'épingler :
  - la ligne du code de prise du journal (`code · empreinte courte`) ; l’aide ne suppose pas d’hébergeur, que `/.well-known/escouade` ne dit pas : elle dit d’ouvrir le journal là où le serveur tourne, avec Coolify (la ressource › Logs), Docker (`docker logs`) et systemd (`journalctl -u`) en exemples ;
  - le MAC de `ESCOUADE_CLAIM_KEY` (HMAC-SHA-256 de l'id du serveur et de l'empreinte), quand Escouade a déployé le serveur et posé la clé ;
  - le MAC de la clé d'installation (HMAC-SHA-256 de l'id du serveur et de l'empreinte sous `ESCOUADE_SETUP_KEY`), quand elle est posée (ci-dessous, *La clé d'installation*) ;
  - l'empreinte collée, entière ou courte, telle que le journal l'écrit.

  Une preuve fausse : « Cette empreinte n’est pas celle du certificat que présente le serveur : rien n’a été envoyé. Vérifie que c’est bien ton serveur. »
- Les apps de bureau et mobile épinglent sans rien montrer de plus ; un navigateur avertit sur un certificat propre, et Escouade montre la même empreinte pour la comparer (Réglages › Serveurs › le serveur › Certificat, avec l'écran des serveurs).

## La rotation signée

- Le serveur tire une nouvelle paire, signe par l'ancienne clé `escouade/cert-rotation/v1 ‖ id ‖ ancienne empreinte ‖ nouvelle ‖ date`, efface l'ancienne et sert la nouvelle aussitôt. Demandée, sur le serveur d'équipe, par un propriétaire ou un opérateur du serveur (`POST /v2/server/certificate/rotate`, MT-2 : 403 à tout autre compte, car un administrateur d'une équipe ne tourne pas le certificat de tout le serveur) ou un poste appairé (`rotateCertificate` du serveur d'exécution, ou `prove` avec `rotate` par la clé du poste, jamais un téléphone). Le geste dans l'app : « Renouveler le certificat » de Réglages › Général de l'espace d'exécution (EX-3), et de « Gérer le serveur » pour le serveur d'équipe (MT-10).
- Le client suit la chaîne publiée **sans rien demander** et remplace son épingle. Une chaîne fausse, ou un certificat changé sans elle : refusé, « Le certificat de {hôte} a changé sans être signé par l’ancien. Ce n’est peut-être pas ton serveur. S'il a été réinstallé, retire-le et ajoute-le de nouveau. » Deux cas mènent aussi à ce refus : un serveur coupé au mauvais moment du renouvellement, et plus de 64 renouvellements. On ne renouvelle donc que par besoin, sans couper le serveur ; sinon, le certificat se prouve comme celui d'un serveur réinstallé (plus bas).

## Un serveur réinstallé ou restauré (MT-10, ESC-869)

Un serveur d'équipe réinstallé a un nouveau certificat, que l'ancien n'a pas signé. Ses membres le suivent sur la parole d'un administrateur de leur équipe :

- **Un administrateur prouve le certificat sur son poste** : il prend le serveur neuf (« Ajouter un serveur » à la même adresse : neuf et sans propriétaire, il est montré comme tel malgré l'ancienne épingle, qui reste jusqu'à la preuve), ou colle l'empreinte du journal dans Réglages › Serveurs (« Ce serveur présente un autre certificat », puis « Vérifier »).
- **Son appareil publie la nouvelle empreinte** dans le flux de chacune de ses équipes sur ce serveur, signée par sa clé du groupe de l'équipe. Aucun geste. La carte du code d'équipe la reprend.
- **Les autres appareils suivent sans rien demander** : devant un certificat inconnu, ils lisent cette déclaration sans rien envoyer de secret, vérifient qu'un administrateur de leur registre l'a signée et qu'elle nomme le certificat présenté, puis remplacent leur épingle. Une déclaration fausse, d'un simple membre ou d'un autre serveur ne change rien.
- Un serveur d'exécution réinstallé se retire et s'ajoute de nouveau.

## Installer un serveur sur Coolify (EX-4, ESC-878)

Escouade déploie lui-même un serveur, d'équipe ou d'exécution, sur le Coolify de l'utilisateur, puis le prend. Ni console, ni SSH.

- **L'entrée** : « Installer un serveur », à côté d'« Ajouter un serveur » en tête de Réglages › Serveurs, et dans l'état vide.
- **Le formulaire** : la sorte ; l'adresse de Coolify, en https ; le jeton de son API (droits `read`, `write`, `deploy` ; `read:sensitive` en plus pour voir le journal d'un échec) ; le projet, « Escouade » par défaut, créé s'il n'existe pas ; le domaine, facultatif ; sans domaine, le port (8443 pour l'équipe, 46480 pour l'exécution). Si Coolify a plusieurs machines, l'écran les liste et demande laquelle.
- **Ce que fait « Installer »** : créer la ressource avec le Compose d'Escouade, y poser `ESCOUADE_OWNER` (la clé publique de ce poste) et `ESCOUADE_CLAIM_KEY` (32 octets tirés ici, verrouillés dans Coolify ; **une clé par installation**, jamais celle d'un autre serveur ni celle des lignes copiées à la main, la même si on réessaie sur la même ressource), la démarrer, attendre le serveur, le prendre.
- **Les étapes**, suivies en direct : ressource créée, image téléchargée, serveur démarré, serveur joignable depuis ce poste, serveur pris par ce poste. Une installation à la fois ; elle continue si on ferme les réglages. « Ne plus suivre » l'abandonne : ce qui est sur Coolify y reste, Escouade n'y supprime rien.
- **Avec un domaine** : certificat public tenu par Coolify, validé, rien d'épinglé. **Sans domaine** : le serveur a son propre certificat, prouvé par `ESCOUADE_CLAIM_KEY` puis épinglé.
- **Le jeton** va au trousseau, lié à l'adresse de ce Coolify : il n'est jamais envoyé ailleurs, ni montré, ni écrit dans l'état ou le journal. « Oublier le jeton » le retire ; la case « Oublier le jeton de Coolify une fois le serveur installé » est cochée d'avance ; un jeton refusé est oublié.
- **Les erreurs**, chacune avec le geste suivant : adresse en http, jeton absent ou refusé, droits manquants, domaine illisible ou déjà pris (la ressource qui l'utilise est nommée), Coolify injoignable, aucune machine, serveur refusé par la stratégie du poste, déploiement raté (la fin du journal du serveur, bornée et sans secret), serveur qui tourne mais injoignable, un autre serveur à cette adresse, prise refusée. « Réessayer » reprend la ressource déjà créée.
- **Sans Coolify** : « Pas de Coolify ? » donne les deux lignes à poser soi-même (la clé de prise masquée, copiée entière), puis renvoie à « Ajouter un serveur » ; pour un serveur lancé sans elles, le code de prise de son journal.

## La prise d'un serveur d'exécution (EX-2, ESC-874)

Le premier appareil d'un `escouade-server` neuf n'a plus besoin de console : `escouade-server pair` reste, pour qui le veut.

- **« Ajouter un serveur »**, sur l'adresse d'un serveur d'exécution qui n'a encore aucun appareil, montre la prise :
  - **le serveur attend ce poste** (sa clé dans `ESCOUADE_OWNER`) : « Ce serveur t'attend », un nom pour ce poste et « Prendre le serveur » ; aucun code à taper ;
  - **il attend un autre poste** : « Ce serveur attend un autre poste », rien à faire d'ici ;
  - **il est en attente d'installation** (une clé d'installation posée) : le champ de la clé d'installation, puis le code du journal dessous (ci-dessous, *La clé d'installation*) ;
  - **personne** : deux voies côte à côte. *Le code de son journal* : la ligne `Code de prise : H4NQ-7X2K-PM · AB3D-EF5G-HJ6K-MN7P` collée entière (le code seul passe sur un certificat public ou la boucle locale). *Inscrire ce poste* : les deux lignes `ESCOUADE_OWNER=escouade-owner:ed25519:…` et `ESCOUADE_CLAIM_KEY=…` (masquée, copiable) à poser dans la configuration du déploiement, avec les exemples Coolify, Docker, Compose et systemd (`install.sh --owner`), puis « Prendre le serveur » une fois redéployé ; dessous, *Ou une clé d'installation* propose un UUID v4 tiré ici, sur la ligne `ESCOUADE_SETUP_KEY=…` masquée et copiée entière ;
  - **déjà pris** : « Ce serveur a déjà un propriétaire » ; un appareil s'y ajoute par un code d'appairage d'un poste appairé.
- **La clé du poste** : une paire Ed25519 tirée une fois, sa graine au trousseau du système (le fichier des jetons sans trousseau) ; `ESCOUADE_OWNER` en porte la moitié publique. **La clé de prise** (32 octets) est tirée avec les lignes et oubliée après la prise qu'elle a prouvée.
- **Ce que le serveur exige** : sans appareil appairé seulement (« déjà pris » sinon). Avec `ESCOUADE_OWNER`, un défi signé par cette clé, qui lie l'adresse (le `Host` de la requête), la sorte `run`, l'id du serveur, le défi et l'empreinte de son certificat : une autre clé, un rejeu ailleurs, un défi ancien sont refusés ; un code n'y vaut rien. Sans `ESCOUADE_OWNER`, le code de prise de 10 lettres (50 bits), tiré à chaque démarrage tant que personne n'a pris le serveur, écrit au journal avec l'empreinte courte : un essai par minute, une pause de 15 minutes après cinq faux. Deux prises à la fois n'en font qu'une.
- **Rien ne part avant la preuve** : sur un certificat propre, le client compare l'empreinte de la ligne collée au certificat présenté avant d'envoyer le code, et vérifie le MAC de `ESCOUADE_CLAIM_KEY` avant d'épingler et de signer. Une fausse empreinte : « Cette empreinte n’est pas celle du certificat que présente le serveur : rien n’a été envoyé. »
- **Ses refus**, dans la fenêtre : un autre poste attendu, une signature refusée, une autre adresse que celle que le serveur reçoit, un code faux, « un essai par minute », la pause, la mauvaise voie (un code sur un serveur qui attend une clé), le serveur déjà pris.
- **Après** : l'appareil du poste est celui de sa clé (EX-3 : la prise porte `desk`, la moitié publique de la clé du poste, et le serveur ne rend aucun jeton) ; le serveur est gardé dans ses serveurs (son adresse, l'empreinte épinglée) et « Ouvrir l'espace » y ouvre la fenêtre en wss, le poste prouvé par un défi signé (voir *Ajouter un serveur*, « Un serveur d'exécution par son adresse https »). Les appareils suivants s'appairent par un code ; **le code d'appairage** (Réglages › Appareils, `escouade-server pair`) **et le QR du téléphone portent l'empreinte courte** du certificat propre du serveur, que l'app mobile lit, montre (« Certificat AB3D-… ») et garde avec l'espace.

## La clé d'installation (ESC-977)

Une voie de plus pour les deux sortes, entre la clé inscrite et le code du journal : l'utilisateur pose lui-même un UUID v4 au déploiement, et Escouade le lui demande à la prise.

- **La valeur** : `ESCOUADE_SETUP_KEY=<un UUID v4>`, dans la configuration du serveur (variable d'environnement seulement ; les Compose de Coolify des deux serveurs la déclarent, vide par défaut). **Un UUID v4 seulement** : 8-4-4-4-12 caractères hexadécimaux, la casse ne compte pas, un 4 en tête du troisième groupe, 8, 9, a ou b en tête du quatrième. Les guillemets et la ligne entière (`ESCOUADE_SETUP_KEY=…`) collée sont acceptés.
- **Une valeur ignorée** : une autre forme est laissée de côté au démarrage, avec une ligne de journal qui ne la répète pas (« ESCOUADE_SETUP_KEY ignorée : ce n’est pas un UUID v4. Le serveur se prend par le code de prise de son journal. »). Avec `ESCOUADE_OWNER` posé, elle est ignorée aussi (« … seule sa clé prend le serveur »). Le serveur reste alors sur ses autres voies.
- **En attente d'installation** : tant que personne n'a pris le serveur et qu'une clé valide est posée, il le dit dans son journal à chaque démarrage (« Ce serveur est en attente d’installation : une clé d’installation est posée (ESCOUADE_SETUP_KEY). Prends-le depuis Escouade, Réglages › Serveurs › Ajouter un serveur. »), et `/.well-known/escouade` ajoute `setup` à `features`, et rien d'autre : ni la clé, ni un MAC, ni l'hébergeur. Le code du journal reste tiré et écrit, en dernier recours.
- **La clé ne part jamais sur le réseau.** La prise :
  1. l'app demande un défi (serveur d'équipe : `POST /v2/claim/challenge` ; serveur d'exécution : `claim` avec `setup: true`, la clé de ce poste en `desk`) ;
  2. le défi porte `setupMac` : HMAC-SHA-256, sous les 16 octets de l'UUID, du libellé `escouade/setup-fingerprint/v1`, de l'id du serveur et de l'empreinte du certificat (absent derrière un certificat public ou sur la boucle locale) ;
  3. sur un certificat propre, l'app le recalcule avec la clé tapée contre le certificat que présente cette connexion même, **avant** de signer, d'épingler ou d'envoyer quoi que ce soit ; s'il manque ou ne tient pas : « La preuve du certificat ne tient pas : ce n’est pas la clé d’installation de ce serveur, ou pas le serveur attendu. Rien n’a été envoyé. » ;
  4. l'app répond par HMAC-SHA-256, sous la même clé, d'un message qui lie le libellé `escouade/setup/v1`, l'adresse tapée (le `Host` que voit le serveur), la sorte (`team` ou `run`), l'id du serveur, le défi, l'empreinte (ou `-`) et la clé publique de l'appareil qui devient celui du propriétaire ;
  5. le serveur recalcule le message de son côté et compare en temps constant. Une preuve ne se rejoue ni sur une autre adresse, ni sur l'autre sorte, ni sur un autre serveur, ni sur un autre défi (un défi sert une fois, deux minutes), ni pour un autre appareil.
- **Les essais** sont bornés comme le code du journal, par la même porte : un par minute et par source, une pause de 15 minutes après cinq faux, sous le plafond large de toutes les sources. Les faux essais d'un inconnu ne font pas refuser le bon essai du propriétaire. Une mauvaise clé : « Ce n’est pas la clé d’installation de ce serveur : vérifie ESCOUADE_SETUP_KEY dans sa configuration. »
- **Une fois pris**, par cette voie ou une autre, le serveur oublie la clé (effacée en mémoire), n'annonce plus `setup`, et ne se laisse jamais reprendre par elle, même si elle reste dans la configuration. L'audit du serveur d'équipe dit `server.claimed` avec la voie `setup_key`.
- **La clé n'est jamais écrite** : ni journal, ni erreur, ni trace, ni test (les tests tirent leurs UUID), ni état de l'app. L'app la vérifie dans sa forme avant d'envoyer quoi que ce soit (« Une clé d’installation a la forme d’un UUID v4… »), la garde dans un champ masqué, et le vide après la prise.
- **Dans l'app** : « Ajouter un serveur » marque le serveur reconnu « en attente d’installation ». L'écran de prise montre « Ce serveur est en attente d’installation », le champ « Clé d’installation » (et, pour un serveur d'exécution, le nom de l'espace), « Prendre le serveur », et l'indice « La clé ne part pas sur le réseau : Escouade prouve qu’il la connaît. » Dessous, « Pas la clé sous la main ? Le code de prise ». « Ajouter un serveur » et « Inscrire ce poste » proposent, sur un serveur sans clé, un UUID v4 tiré sur le poste (`crypto.randomUUID`), la ligne `ESCOUADE_SETUP_KEY=…` masquée et copiée entière.
- **Aucune primitive nouvelle** : HMAC-SHA-256 et SHA-256, le motif de `ESCOUADE_CLAIM_KEY` sous une autre clé (`docs/TEAM-MULTI.md` §17, usage 16).

## La prise d'un serveur d'équipe (MT-2, ESC-861)

Un `escouade-team-server` neuf n'a pas de propriétaire. Il se prend sans console, et une seule fois.

- **Il dit s'il attend son propriétaire.** `/.well-known/escouade` répond sans session et ne dit rien des équipes. Il donne `claimable` (le serveur attend son propriétaire) et `owner` (la ligne publique de la clé attendue, s'il en attend une). `features` vaut `claim` et `server`.
- **Par la clé inscrite** : la configuration du déploiement porte `ESCOUADE_OWNER=escouade-owner:ed25519:…` (ou `--owner`). Le serveur donne un défi (`POST /v2/claim/challenge`, 2 minutes, une fois). L'app le signe par la clé de ce poste. Le message signé lie :
  - la sorte `team` ;
  - l'adresse (le `Host` de la requête) ;
  - l'id du serveur ;
  - le défi ;
  - l'empreinte de son certificat ;
  - la clé publique de l'appareil qui devient celui du propriétaire.

  Une autre clé, un rejeu sur un autre serveur ou sur la sorte `run`, et une autre adresse sont refusés. Un code de prise n'y vaut rien.
- **Par le code du journal** : sans `ESCOUADE_OWNER`, le serveur tire un code de 10 lettres à chaque démarrage, tant que personne ne l'a pris. Il l'écrit au journal avec l'empreinte courte de son certificat propre : `Code de prise : H4NQ-7X2K-PM · AB3D-EF5G-HJ6K-MN7P`. Les bornes : un essai par minute, et une pause de 15 minutes après cinq codes faux. Sur le serveur d'exécution (ESC-951) comme sur le serveur d'équipe (ESC-971), elles se comptent **par source** (son adresse, une adresse IPv6 par son /64 sur le serveur d'équipe, ou le client d'un proxy déclaré), sous un plafond large de toutes les sources (100 codes faux en 15 minutes) : les essais faux d'un inconnu ne font jamais refuser le bon code d'un autre. La prise par la clé inscrite n'est pas touchée par ce plafond ; sur le serveur d'équipe, ses défis qui attendent se comptent aussi par source (4 par source, 256 en tout), et ceux que demandent des inconnus ne prennent jamais la place du propriétaire.
- **Le certificat d'abord** : rien n'est signé, envoyé ni épinglé avant la preuve du certificat (client `escouade_team::claim`).
  - **Avec la clé inscrite**, le défi porte l'empreinte du certificat et son MAC sous `ESCOUADE_CLAIM_KEY`. L'app le vérifie contre le certificat que présente cette connexion même, puis elle épingle et elle signe. La réponse de prise nomme de nouveau l'empreinte sous ce MAC, et l'app la vérifie encore. L'empreinte collée vaut aussi preuve.
  - **Avec le code**, la ligne collée entière est comparée au certificat présenté avant que le code parte. Le code ne part que sur la connexion épinglée.
- **Après la prise** : le serveur est fermé, et `well-known` dit `claimable: false`. Le code et la clé de prise sont oubliés. Une nouvelle tentative reçoit 409 « déjà pris ». Le poste a un compte et un appareil, et il est propriétaire. Il n'entre dans aucune équipe par ce rôle. L'audit dit `server.claimed` avec la voie de la prise.
- **Par la clé d'installation** : voir *La clé d'installation*, la même pour les deux sortes. `features` y ajoute alors `setup`.
- **Le propriétaire a perdu tous ses appareils** : il change `ESCOUADE_OWNER` pour une nouvelle clé et redémarre le serveur. Le serveur se rouvre à cette clé seule. La prise suivante remplace l'ancien propriétaire, et les opérateurs restent.
- **Dans l'app** : « Ajouter un serveur » mène un serveur d'équipe reconnu `claimable` au même écran de prise qu'un serveur d'exécution neuf (ESC-861) : « Ce serveur t'attend » quand `ESCOUADE_OWNER` est la clé de ce poste (la même clé de poste pour les deux sortes), la ligne du journal collée (l'empreinte courte comparée avant que le code parte), ou les deux lignes à poser, la clé de prise masquée et copiée entière. Le MAC de `ESCOUADE_CLAIM_KEY` est vérifié avant d'épingler ; le poste devient le propriétaire, la clé de son appareil gardée dans le trousseau des équipes. Un serveur d'équipe déjà pris garde ses parcours (rejoindre, créer). Une fois le serveur pris, l'écran propose « Créer une équipe » et « Rejoindre avec un code ». « Gérer le serveur », dans Réglages › Serveurs, fait le reste sans la console (MT-10). Ce que fait ensuite le propriétaire est décrit dans « Le serveur d'équipe », *Le propriétaire, les opérateurs, la politique et les quotas*.
