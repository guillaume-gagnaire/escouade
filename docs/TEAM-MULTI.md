# Plusieurs équipes par serveur, et ajouter un serveur sans console (étude ESC-857)

Étude du 2026-12-11. Aucun code de l'app ni du serveur n'a été changé. Le fond technique est dans [`TEAM-SERVER.md`](TEAM-SERVER.md) ; le mode serveur dans [`REMOTE.md`](REMOTE.md) et [`SERVER-UX.md`](SERVER-UX.md). Maquettes et captures : [`design/team-multi/`](../design/team-multi/README.md).

Les coûts sont en **heures d'agent** (h) : le temps d'un agent qui fait le ticket, tests compris, au rythme de Claude Code. Ce qui attend l'utilisateur, ou un essai réel, est dit à part.

## 0. En bref

- **Un serveur d'équipe porte autant d'équipes qu'on veut.** On l'ajoute dans Escouade, Réglages › Serveurs, par sa seule adresse. On y crée des équipes, on donne un **code d'équipe**, le nouveau venu demande à entrer, **un administrateur de l'équipe valide**.
- **Un compte par personne et par serveur.** Ce compte a des appareils, et ces appareils sont des feuilles MLS dans chaque équipe du compte. Les rôles restent **par équipe** : administrateur, membre, machine. Au-dessus des équipes, un rôle du serveur : **le propriétaire**, avec les **opérateurs** qu'il nomme. Ce rôle gère le serveur (qui crée des équipes, les quotas, les mises à jour) et **ne lit aucune équipe** dont il n'est pas membre.
- **Le code d'équipe trouve l'équipe, prouve son identité et prouve la demande ; il ne fait entrer personne.** Le serveur ne le voit jamais. Trois clés en sont tirées : l'empreinte de recherche, la clé de la « carte » de l'équipe, et la clé qui lie chaque demande au code par un MAC. L'appareil de l'administrateur vérifie ce MAC avant de montrer la demande : le serveur ne peut ni forger une demande, ni y glisser sa clé. **L'administrateur fait entrer en un clic** (« Faire entrer Malik » ou « Refuser »), sur le nom et le message déchiffrés (décision du 2026-12-11).
- **« Vérifier chaque arrivée »**, une option par équipe, coupée d'office : le nouveau venu envoie six mots, que l'administrateur retrouve parmi trois suites. Elle sert aux équipes sensibles : un code qui fuit ne suffit plus pour entrer sous un faux nom (§7.4).
- **L'app reconnaît seule la sorte de serveur** (décision de l'utilisateur). Une réponse publique et sans secret (`/.well-known/escouade`) dit « équipe » ou « exécution » et le protocole. Chaque parcours s'authentifie ensuite par ses propres moyens. Un secret ne part jamais sur le mauvais parcours.
- **Plus aucune console** (décision de l'utilisateur), pour les deux sortes de serveurs. On devient propriétaire d'un serveur neuf **par la clé de son appareil, inscrite d'avance** dans la configuration du serveur. Escouade l'y pose lui-même quand il déploie le serveur par l'API de Coolify, sinon l'utilisateur la met dans sa commande de déploiement (une variable de Coolify, `--owner`). Ce n'est pas un secret. En repli : un code tiré par le serveur et écrit dans son journal, que Coolify montre dans son interface.
- **https obligatoire** (décision de l'utilisateur), pour les deux sortes : Escouade ne parle jamais http, sauf à `localhost` pour le développement. Derrière un proxy avec un domaine, c'est le certificat public. Sur un réseau interne sans domaine, le serveur a **son propre certificat**, tiré à son premier démarrage, qu'Escouade **épingle** : jamais à l'aveugle, toujours sur une preuve (le code du journal, la prise, la carte de l'équipe), et qui ne change ensuite que signé par l'ancien (§4.5).
- **Plus de SSH pour joindre ni pour installer un serveur** (décision de l'utilisateur, « On supprime ssh »). On joint les deux sortes de serveurs par leur adresse https (wss) ; le tunnel `ssh -L` vers un serveur d'exécution part (EX-6), après que son remplaçant https est entré (EX-3). Escouade n'installe un serveur que par l'API de Coolify ; ailleurs, on lance l'image ou le binaire soi-même, puis on le prend depuis Escouade. Les clés SSH de Git restent (§12.4).
- **On casse, proprement** (précision de l'utilisateur) :
  - un **protocole d'équipe 2**, où l'équipe est dans le chemin de chaque route ;
  - plus de jeton d'`init`, plus de mode « une équipe » ;
  - une base neuve.

  Le serveur de l'utilisateur passe par un export en local, puis un nouveau partage (§11). Le serveur d'exécution n'a pas besoin de rupture : tout y est un ajout.

- **Le découpage** : **MT-0 à MT-12** pour l'équipe, environ **67 h**, après ESC-856. **EX-1 à EX-6** pour l'ajout sans console et le retrait de SSH, environ **35 h** avec le certificat propre au serveur (EX-0), lançables sans le multi-équipes. Avec six agents en parallèle, l'ensemble tient en une journée et demie de calendrier, plus les essais réels de l'utilisateur.

## 1. Décidé par l'utilisateur le 2026-12-11

| Date       | Décision de l'utilisateur                                                                                                                                                                                                                       | Où dans l'étude      |
| ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------- |
| 2026-12-11 | « Tout le serveur gère nativement plusieurs équipes […] un code d'équipe : le nouveau venu s'inscrit, et ça demande à un admin de l'équipe de valider »                                                                                         | tout                 |
| 2026-12-11 | On se connecte à un serveur d'équipe dans l'onglet **Serveurs**, qui distingue **serveurs d'équipe** et **serveurs d'exécution** (ces mots, tels quels)                                                                                         | §12                  |
| 2026-12-11 | « L'app reconnaît le serveur automatiquement » : « Ajouter un serveur » n'a qu'un champ, l'adresse ; on ne demande jamais de choisir                                                                                                            | §4                   |
| 2026-12-11 | « Simplifie au maximum […] je ne veux pas devoir passer par la console de l'image Docker, je veux tout gérer depuis l'UI d'Escouade », pour les deux sortes et toutes les installations                                                         | §5, §13              |
| 2026-12-11 | « Si besoin de péter des choses, tu peux » : pas de migration en douceur, un protocole d'équipe neuf ; team.gagnaire.dev repassé à la main par l'overseer                                                                                       | §2, §10, §11         |
| 2026-12-11 | « https est obligatoire, pour les deux sortes de serveurs. Pas de http, sauf sur localhost pour le développement » : certificat propre au serveur (rcgen) épinglé sur preuve, rotation signée par l'ancien, certificat public derrière un proxy | §4.5, §5.2, §10, §15 |
| 2026-12-11 | « On supprime ssh » : SSH disparaît pour joindre et pour installer un serveur ; https (wss) seul pour les deux sortes, l'API de Coolify seule pour installer ; les clés SSH de Git restent                                                      | §4, §5, §12, §15     |

**Les choix M1 à M12** (§14), retenus le 2026-12-11 (réponse à la demande a-112 : « Yes go parfait ») : toutes les recommandations, sauf M5.

- **M1-C** : qui crée une équipe, au choix de l'opérateur, fermé d'office (le propriétaire, les opérateurs et les comptes qu'ils autorisent).
- **M2-A** : un compte ne naît que d'un geste qui en a besoin (une demande avec un code valide, la prise, une équipe créée par un compte autorisé).
- **M3-C** : un code de 16 caractères, dont le serveur ne voit qu'une empreinte, plus le lien `escouade://team/code/…`.
- **M4-C** : un code permanent d'office, régénérable, désactivable, avec une expiration en option.
- **M5, tranché autrement que les options** : la demande est **prouvée par le code** (un MAC sous une clé tirée du code, vérifié par l'appareil de l'administrateur, §7.3). L'administrateur valide **en un clic**. Les six mots deviennent une **option par équipe, « Vérifier chaque arrivée »**, coupée d'office ; allumée, elle remet le choix parmi trois suites (l'ancien M5-B).
- **M6-A** : le lien d'invitation reste, pour une personne précise (« Inviter une personne », sous le code).
- **M7-C** : les demandes arrivent dans « À toi », dans Membres › À traiter et sur la pastille de la tuile, plus une notification du téléphone qui n'offre que « Refuser ».
- **M8-C** : un quota par équipe, un plafond du serveur et un nombre d'équipes par compte.
- **M9** : la prise par la clé du propriétaire inscrite d'avance (P4), posée par Escouade quand il déploie par l'API de Coolify (P3, sans SSH depuis « On supprime ssh »), avec le code au journal en repli (P5). La fenêtre de première prise (P1) est écartée. Ajouté le 2026-12-20 (ESC-977) : la **clé d'installation**, une variante de P2 où l'utilisateur pose un UUID v4 dans `ESCOUADE_SETUP_KEY`, pour les deux sortes (§5.2).
- **M10-B** : un compte par personne ; un appareil s'ajoute au compte une fois (MT-8).
- **M11-B, rendu obligatoire** par « On supprime ssh » : le serveur d'exécution se joint en https (EX-3), et le tunnel SSH part (EX-6).
- **M12-A** : pas de protocole 1 à côté du 2 ; export, puis nouveau partage (MT-0, §11).

Les décisions de `TEAM-SERVER.md` §15 restent :

- MLS (C9-B) ;
- le bout en bout comme seul mode (C10-A) ;
- l'invitation par un secret d'authentification après le `#` (C6-A) ;
- la clé de secours et le séquestre (C7-B) ;
- les commits aux administrateurs et le commit nul (SR2-02) ;
- un binaire à part (C1-A).

Rien ici ne les rouvre. Le modèle des rôles de §2.6 gagne un niveau au-dessus des équipes (§3).

## 2. Ce qui casse, et pour qui

| Ce qui casse                                                                                                                                                                                                                            | Pour qui                                                                                                                              | Ce qu'il faut faire                                                                                                                                                                                                                                                              |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Le protocole d'équipe passe de 1 à 2 : l'équipe entre dans le chemin (`/v2/teams/{t}/…`), et l'appareil appartient à un compte et non plus à une équipe. Le serveur fixe `MIN_CLIENT_PROTOCOL = 2`, le client `MIN_SERVER_PROTOCOL = 2` | toute équipe sur un serveur 2.3 publié (bêtas 1 à 18) ; aujourd'hui, la seule en usage est celle de l'utilisateur (team.gagnaire.dev) | un Escouade à jour dit d'un serveur en protocole 1 : « Ce serveur d'équipe est d'une version d'avant. Son administrateur doit le réinstaller. » Un vieil Escouade face à un serveur neuf dit « Mets Escouade à jour » (le refus 426 existe déjà)                                 |
| La base du serveur d'équipe : `devices.team_id` disparaît au profit de `accounts`, `devices` (du compte), `memberships`                                                                                                                 | qui héberge un serveur d'équipe                                                                                                       | on réinstalle sur un volume vide. Le serveur neuf refuse de démarrer sur une base v1 et le dit (« base d'une version d'avant : exporte tes équipes, puis repars d'un volume vide », §11)                                                                                         |
| `escouade-team-server init` et son jeton de création d'équipe disparaissent                                                                                                                                                             | les guides d'installation (site, `deploy/coolify.yml`, `docker-compose.yml`, le service systemd)                                      | le serveur se prend par la clé du propriétaire (§5) ; les guides sont réécrits (MT-12)                                                                                                                                                                                           |
| L'état des équipes sur le poste (`teams/`, `teams.json`) : une équipe d'un serveur v1 ne se rouvre pas                                                                                                                                  | les postes qui ont rejoint une équipe                                                                                                 | « Ramener en local » d'abord (MT-0), puis « Retirer de cet appareil »                                                                                                                                                                                                            |
| `escouade-server pair` comme seul premier appairage                                                                                                                                                                                     | personne : il reste, en plus de la prise par clé                                                                                      | rien                                                                                                                                                                                                                                                                             |
| Le tunnel SSH vers un serveur d'exécution, l'appairage par SSH (« Le lancer d'ici »), la liste des hôtes de `~/.ssh/config` dans « Ajouter un serveur », l'installation par SSH                                                         | qui joint aujourd'hui un serveur d'exécution par SSH ; aujourd'hui, l'utilisateur, pour le sien sur Coolify                           | l'ordre de §12.5 : EX-3 entre, l'utilisateur rajoute son serveur par son adresse https, puis EX-6 retire SSH. Un serveur connu seulement par SSH le dit (« Ce serveur était joint par SSH, qui n'existe plus : ajoute-le par son adresse https ») et n'est pas effacé en silence |

Le protocole du serveur d'exécution ne casse rien : la reconnaissance, la prise par clé et l'accès en https sont des ajouts à l'API distante. Suivant la règle d'ESC-834, ils ne montent pas son numéro (§10.2).

## 3. Le modèle

### 3.1 Les objets du serveur d'équipe

| Objet                | Ce que le serveur en garde                                                                                                                                                 | Ce qu'il n'en sait pas                                                  |
| -------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------- |
| **Compte**           | un id opaque, l'heure de création, ses droits sur le serveur (propriétaire, opérateur, peut créer des équipes), ses limites                                                | un nom, une adresse e-mail. Le compte n'a **ni mot de passe ni e-mail** |
| **Appareil**         | un id opaque, le compte, la clé publique Ed25519 de l'appareil pour le serveur, la sorte (`person` ou `service` pour une machine), les heures de création et de révocation | le nom du poste                                                         |
| **Équipe**           | un id opaque, l'heure de création, le compte qui l'a créée, son quota, son état (ouverte, suspendue par l'opérateur)                                                       | son nom (dans le registre MLS, chiffré), ses projets                    |
| **Appartenance**     | (équipe, appareil) : le rôle sur le serveur (`admin`, `member`, `service`), au pas du registre MLS comme aujourd'hui                                                       | le rôle réel, que seul le registre signé fait foi                       |
| **Code d'équipe**    | l'empreinte de recherche du code, la carte scellée, l'expiration, actif ou non                                                                                             | le code lui-même, le nom de l'équipe (dans la carte)                    |
| **Demande d'entrée** | l'équipe, l'appareil du compte qui demande, le KeyPackage MLS, la présentation scellée, l'heure, l'état                                                                    | le nom et le message du nouveau venu (scellés pour les administrateurs) |

**Une session par appareil pour tout le serveur.** L'appareil signe le défi une fois. Chaque route nomme son équipe, et le serveur vérifie l'appartenance à chaque appel. La connexion en direct est unique : ses trames portent l'équipe.

### 3.2 Les rôles

- **Le propriétaire du serveur** : le compte qui a pris le serveur neuf (§5). Il nomme des **opérateurs**, qui ont les mêmes droits que lui, sauf celui d'en nommer d'autres. Ensemble, ils :
  - règlent qui crée des équipes et qui s'inscrit (M1, M2), et les quotas (M8) ;
  - voient la liste des équipes : un id, l'heure de création, le nombre de comptes et d'appareils, les octets gardés. Ce sont les métadonnées que le serveur a déjà. Ils n'en voient jamais le nom, sauf celles dont ils sont membres ;
  - suspendent ou effacent une équipe (effacer demande de taper son id) ;
  - répondent aux demandes de récupération et aux entrées bloquantes (§13) ;
  - mettent à jour et sauvegardent le serveur.

  Le propriétaire **ne lit aucune équipe** par ce rôle : il n'en reçoit aucune clé. Côté serveur, lui ou un opérateur peut pourtant se donner un accès à une équipe : il en reçoit les octets chiffrés et peut en couper des appareils. On ne nomme donc opérateur que quelqu'un à qui on confierait la machine. C'est la frontière de §3.1 de `TEAM-SERVER.md` (« le serveur piraté, ou son administrateur système »).

- **Les rôles par équipe** ne changent pas : administrateur, membre, machine de l'équipe (`service`), secours. Le « propriétaire » d'une équipe de §2.6 reste le premier administrateur, celui qui tient la clé de secours.
- **Celui qui crée une équipe** en devient le premier administrateur.

### 3.3 Les appareils d'un compte

- Le premier appareil crée le compte (§6.1). Il crée sa clé pour le serveur, au trousseau, comme aujourd'hui.
- **Un appareil ajouté n'a aucun droit avant la comparaison** (ESC-909) : il entre au compte **en attente** ; le serveur ne lui laisse que `GET /v2/me` et le dépôt de sa demande, et ne lui donne les rôles du compte qu'à l'admission. Refusé, abandonné ou hors délai, il est révoqué ; le poste garde la révocation à faire et la rejoue, et le serveur sort de lui-même un appareil en attente depuis trente minutes.
- **Ajouter un appareil à son compte** (MT-8) : le code court de §3.4 (SPAKE2, un essai, dix minutes), mais au niveau du compte. Une fois les six mots comparés, l'ancien appareil ajoute le nouveau **dans chaque équipe du compte** par un commit « ses propres appareils », que les règles permettent déjà à un membre. **Une seule comparaison** vaut pour toutes les équipes. Aujourd'hui, il en faut une par équipe.
- **Retirer un appareil** du compte le retire de chaque équipe (commit, rotation), et le serveur le coupe.

### 3.4 Ce que le serveur voit de plus

La table §3.8 de `TEAM-SERVER.md` gagne trois lignes :

| Visible du serveur                                                                                             | Caché au serveur                                                 |
| -------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------- |
| **quelles équipes partagent un même compte** : une personne dans trois équipes du serveur est la même pour lui | les noms des équipes et des personnes                            |
| les demandes d'entrée : quand, pour quelle équipe, de quel compte, acceptées ou refusées                       | la présentation du nouveau venu (nom, message), le code d'équipe |
| les équipes créées par un compte, leur taille                                                                  | ce qu'elles contiennent                                          |

Le lien entre les équipes d'une même personne est le prix d'un compte. Des appareils distincts par équipe le cacheraient, mais ils perdraient l'ajout d'un appareil en une fois et la liste « mes équipes » sur un nouveau poste. Le serveur voit déjà les adresses IP, qui font ce lien à peu de chose près. Le guide du RSSI le dira (MT-12).

## 4. « Ajouter un serveur » : un champ, la sorte reconnue

### 4.1 Ce que tape l'utilisateur

Un seul champ, « Adresse du serveur ». Il prend :

- `team.acme.fr` ou `https://team.acme.fr` ;
- `escouade.acme.fr` ;
- un lien `escouade://team/…` (code ou invitation), collé.

Rien d'autre n'est demandé avant de savoir ce qu'il y a au bout. Plus aucune forme SSH (« On supprime ssh ») : une saisie `utilisateur@machine` reçoit « Escouade se connecte aux serveurs par leur adresse https. Donne l'adresse web du serveur. »

### 4.2 La reconnaissance, dans l'ordre

1. **Un lien `escouade://team/…`** : c'est un serveur d'équipe, et le parcours « Rejoindre » s'ouvre, prérempli. Aucune requête ne part avant le geste de l'utilisateur, comme aujourd'hui.
2. **Une adresse web** : `GET https://<hôte>/.well-known/escouade`, par le proxy de l'app, avec la validation du certificat de §4.5 ; en `http` seulement vers `127.0.0.1` et `localhost`, pour le développement. Une adresse `http://` ailleurs est refusée (§4.4). Les deux serveurs répondent, sans session :

   ```json
   { "escouade": "team", "protocol": 2, "minProtocol": 2, "claimable": false, "tls": "public" }
   { "escouade": "run",  "protocol": 3, "minProtocol": 1, "claimable": true,  "tls": "own", "rotations": [] }
   ```

   `escouade` dit la sorte, `team` ou `run`. `protocol` et `minProtocol` sont la plage de la sorte, selon les règles d'ESC-834 et d'ESC-856. `claimable` dit que le serveur n'a pas encore de propriétaire (§5). `tls` dit si le serveur se croit derrière un proxy (`public`) ou tient son propre certificat (`own`), et `rotations` porte la chaîne de ses rotations signées (§4.5). Ces deux champs ne sont qu'une indication : le client décide sur ce qu'il valide, pas sur ce que dit le serveur.

3. **Les serveurs déjà publiés**, qui n'ont pas cette réponse :
   - **un serveur d'équipe en protocole 1** : `/healthz` rend `ok`, et une route `/v1/…` répond avec l'en-tête `escouade-protocol` et un refus CBOR (`{error, message}`). L'app le reconnaît et dit qu'il est d'avant (§2) ;
   - **un serveur d'exécution servi avec `--browser`** (comme escouade.gagnaire.dev) : `GET /` porte `<meta name="escouade-served" content="escouade-server">` (BC-1) ;
   - **un serveur d'exécution sans `--browser`** derrière un domaine : la poignée de main sans jeton de l'API distante (`hello`, `/remote`) répond `welcome` ou `refused` avec ses protocoles (ESC-834).
4. **Rien de tout cela** : ce n'est pas un serveur Escouade (§4.4).

Une machine qui porte les deux sortes a deux adresses (§12.1) : on ajoute chacune à son tour.

### 4.3 La sécurité de la reconnaissance

- **La sonde ne porte rien** : ni jeton, ni code, ni cookie, ni nom. Elle révèle seulement à un inconnu qu'un serveur Escouade est là, sa sorte, sa plage de protocoles, et s'il est à prendre. Elle ne dit ni le nombre d'équipes, ni leurs ids, ni une version d'Escouade (celle-ci n'est dite qu'après la session, pour l'affichage).
- **La sorte choisit seulement le parcours.** Chaque parcours s'authentifie ensuite par ses moyens :
  - le serveur d'exécution par TLS, puis par le défi signé de l'appareil (EX-3) ;
  - le serveur d'équipe par TLS, puis par ce que garantit le bout en bout : l'empreinte de l'équipe, les six mots, le registre signé.

  Un serveur qui ment sur sa sorte ne gagne rien qu'il n'aurait eu par le bon parcours.

- **Un secret ne part jamais sur le mauvais parcours** :

  | Secret                                                      | Où il va, seulement                                                                                                |
  | ----------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
  | le code d'appairage à 8 caractères d'un serveur d'exécution | en wss, vers un serveur reconnu `run`                                                                              |
  | le code de prise tiré par un serveur (§5)                   | au serveur reconnu de cette sorte, par TLS                                                                         |
  | le code d'équipe                                            | seulement son empreinte de recherche ; le code ne quitte pas l'appareil (§7)                                       |
  | le secret d'une invitation                                  | jamais : seulement son MAC, comme aujourd'hui                                                                      |
  | la clé du propriétaire                                      | jamais : une signature sur un défi qui nomme l'adresse et la sorte (§5.2), qu'on ne peut donc pas rejouer ailleurs |
  | la clé de prise `ESCOUADE_CLAIM_KEY` (§4.5)                 | jamais sur le réseau : le serveur en tire un MAC de son empreinte, que le client vérifie                           |
  | tout secret, vers un serveur au certificat propre           | seulement sur une connexion dont l'empreinte est épinglée ou prouvée (§4.5) ; la sonde, elle, ne porte rien        |

- **La sorte est retenue.** Le serveur ajouté garde sa sorte dans la liste. Un serveur qui en change plus tard est refusé (« Ce serveur répond maintenant comme un serveur d'exécution : retire-le et ajoute-le de nouveau si c'est voulu »). On ne bascule jamais en silence.

### 4.4 Les erreurs

Chaque message dit ce qui s'est passé et le geste suivant, sans jargon :

| Cas                                                           | Ce qu'on lit                                                                                                                                                                |
| ------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| le nom ne se résout pas                                       | « Aucune machine ne porte ce nom. Vérifie l'adresse. »                                                                                                                      |
| la connexion est refusée ou n'aboutit pas                     | « team.acme.fr ne répond pas. Le serveur est peut-être arrêté, ou derrière un VPN. » « Réessayer »                                                                          |
| le certificat est faux                                        | ni public valable, ni propre à un serveur Escouade : « Le certificat de team.acme.fr n'est pas valable : Escouade ne s'y connecte pas. » Jamais de « continuer quand même » |
| ça répond, mais ce n'est pas Escouade                         | « team.acme.fr répond, mais ce n'est pas un serveur Escouade. »                                                                                                             |
| un serveur d'équipe d'avant                                   | « Ce serveur d'équipe est d'une version d'avant (protocole 1). Son administrateur doit le réinstaller. »                                                                    |
| un serveur trop récent ou trop ancien                         | les mots d'ESC-834 et d'ESC-856 : « Mets Escouade à jour », ou « son administrateur doit le mettre à jour »                                                                 |
| le proxy refuse                                               | la raison du proxy, et « Réglages › Avancé › Réseau »                                                                                                                       |
| un certificat épinglé qui change sans être signé par l'ancien | « Le certificat de team.acme.fr a changé sans être signé par l'ancien. Ce n'est peut-être pas ton serveur. S'il a été réinstallé, retire-le et ajoute-le de nouveau. »      |
| un certificat propre au serveur, sans preuve encore           | « team.acme.fr a son propre certificat. Pour s'y fier, Escouade a besoin du code de prise de son journal, ou de son empreinte. »                                            |
| une adresse qui redirige (ESC-909)                            | « team.acme.fr renvoie vers une autre adresse. Escouade ne suit pas les redirections d'un serveur. Donne l'adresse du serveur lui-même. », et où elle renvoie                |
| le fichier des empreintes illisible (ESC-909)                 | « Prouve de nouveau team.acme.fr. », par l'empreinte du journal, ou en confirmant un certificat public valable                                                              |
| une adresse `http://` hors `localhost`                        | « Escouade ne se connecte qu'en https. Donne l'adresse en https:// du serveur. »                                                                                            |
| une forme SSH (`moi@machine`)                                 | « Escouade se connecte aux serveurs par leur adresse https. Donne l'adresse web du serveur. »                                                                               |

### 4.5 https obligatoire : le certificat propre au serveur et son épinglage

Décision du 2026-12-11 : **https (wss) est obligatoire pour les deux sortes de serveurs.** Escouade ne parle jamais http, sauf à `localhost` et `127.0.0.1`, pour le développement. Le cas à couvrir : une machine d'un réseau interne, d'un tailnet ou d'un VPN, sans domaine ni autorité de certification.

**Deux cas, que le client distingue lui-même** (jamais sur la foi du serveur) :

1. **Le certificat public**, derrière un proxy avec un domaine (Coolify et Traefik, Caddy, Let's Encrypt). Le client valide la chaîne pour le nom tapé, avec les autorités du système et celles de Réglages › Avancé › Réseau. **Rien n'est épinglé** : le certificat se renouvelle comme celui de n'importe quel site. Derrière ce proxy, le serveur écoute en http sur le réseau interne du déploiement, pour le proxy seul ; Escouade, lui, ne parle qu'au proxy, en https.
2. **Le certificat propre au serveur.** La chaîne ne se valide pas, et le certificat présenté est auto-signé avec la marque d'Escouade (le nom `escouade-team-server <id>` ou `escouade-server <id>`). Le client passe alors à l'épinglage. Il ne s'y fie qu'avec **une preuve de l'empreinte** (ci-dessous), jamais à l'aveugle.
3. **Ni l'un ni l'autre** : « Le certificat n'est pas valable » (§4.4), sans « continuer quand même ».

La marque ne prouve rien : elle choisit seulement le parcours et le message. La preuve, c'est l'empreinte.

**Le certificat.**

- Au premier démarrage, chaque serveur (escouade-server comme escouade-team-server) génère sa paire de clés (ECDSA P-256, que les navigateurs acceptent) et un certificat X.509 auto-signé, avec `rcgen`. Aujourd'hui, `rcgen` ne sert qu'aux tests du serveur d'équipe, du connecteur et de la porte : EX-0 reprend leur façon de faire et en fait une dépendance des deux serveurs.
- Il vaut **20 ans**, pour les noms et adresses de `ESCOUADE_TLS_NAMES`, ou à défaut le nom de la machine et ses adresses.
- Il est rangé dans le dossier de données du serveur (`/data` dans l'image). **La clé privée n'en sort jamais** : ni l'API, ni la sauvegarde ne la rendent.
- Un certificat donné (`--tls-cert`, `--tls-key`) ou le mode « derrière un proxy » le remplacent.

**L'empreinte** est le SHA-256 de la clé publique du certificat (SPKI). L'écran la montre en base32, par groupes de quatre. Une forme courte de 80 bits (16 caractères) entre dans les codes.

**Les preuves de la première connexion** (pas de TOFU aveugle) :

| Cas                                                                         | La preuve                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| --------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **La prise par le code du journal** (P5)                                    | La ligne du journal porte le code et l'empreinte courte : « Code de prise : `H4NQ-7X2K-PM · AB3D-EF5G-HJ6K-MN7P` ». On la colle entière. Le client compare l'empreinte au certificat présenté **avant** d'envoyer le code, qui ne part que sur cette connexion.                                                                                                                                                                                                               |
| **La prise par `ESCOUADE_OWNER`, posé par Escouade** (P3, l'API de Coolify) | Escouade pose aussi `ESCOUADE_CLAIM_KEY` : 32 octets tirés sur le poste, gardés au trousseau jusqu'à la prise, une clé par ressource créée (ESC-909). La réponse de prise nomme l'empreinte du certificat, sous un HMAC-SHA-256 par cette clé. Le client le vérifie avant d'épingler, puis les deux côtés oublient la clé. Une signature par la clé du serveur ne suffirait pas : le client ne la connaît pas encore. Il faut un secret posé par un canal déjà authentifié, ici l'API de Coolify (TLS et son jeton). |
| **La clé d'installation** (`ESCOUADE_SETUP_KEY`, ESC-977)                   | Le défi du serveur porte, sous un HMAC-SHA-256 par l'UUID posé (ses 16 octets), un libellé à lui (`escouade/setup-fingerprint/v1`), l'id du serveur et l'empreinte du certificat. L'app le recalcule avec la clé tapée et le compare **avant** de signer, d'épingler ou d'envoyer quoi que ce soit ; un relais qui ne connaît pas la clé ne peut pas le produire pour son propre certificat.                                                                                         |
| **`ESCOUADE_OWNER` posé à la main** (une autre machine)                     | Escouade donne deux lignes : `ESCOUADE_OWNER`, publique, et `ESCOUADE_CLAIM_KEY`, un secret à usage unique qui ne lie que ce premier contact et ne vaut plus rien après la prise. Sans la seconde ligne, le serveur écrit son empreinte dans son journal à chaque démarrage, et Escouade demande de la coller.                                                                                                                                                                |
| **Un membre qui rejoint par code**                                          | La carte de l'équipe porte l'empreinte du serveur (§7.1). Elle est scellée sous le code : le serveur ne peut pas la changer.                                                                                                                                                                                                                                                                                                                                                  |
| **Une invitation** (`escouade://team/join/…`)                               | Le lien porte l'empreinte après le `#`.                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| **Un autre appareil du même compte** (MT-8)                                 | Les empreintes des serveurs du compte passent dans l'ajout d'appareil (SPAKE2).                                                                                                                                                                                                                                                                                                                                                                                               |
| **Un autre appareil d'un serveur d'exécution** (Réglages › Appareils)       | Le code d'appairage et son QR portent l'empreinte courte. L'app mobile la lit dans le QR.                                                                                                                                                                                                                                                                                                                                                                                     |

**Le renouvellement.**

- Le certificat vit 20 ans. Sa rotation se fait depuis « Gérer le serveur » › Certificat pour le serveur d'équipe, et depuis Réglages › Général de l'espace pour le serveur d'exécution, par le propriétaire ou un opérateur.
- Le serveur tire une nouvelle paire et un nouveau certificat. Il signe, avec l'**ancienne** clé, une déclaration :
  - `escouade/cert-rotation/v1` ;
  - l'id du serveur ;
  - l'ancienne et la nouvelle empreinte ;
  - la date.

  Puis il efface l'ancienne clé. `/.well-known/escouade` porte la chaîne des déclarations.

- Un client qui voit un certificat inconnu sur un serveur épinglé lit cette chaîne, sans rien envoyer de secret. Il la vérifie depuis l'empreinte qu'il connaît. Si la dernière empreinte est celle du certificat présenté, il **suit sans rien demander**. Sinon il refuse, avec le message de §4.4. C'est aussi ce qui arrive si le serveur est coupé au mauvais moment d'une rotation, ou après la 64e : la chaîne ne mène plus au certificat présenté, et un administrateur le prouve comme après une réinstallation (plus bas). On ne renouvelle donc que par besoin, sans couper le serveur.
- La même déclaration permet de passer d'un certificat propre à un certificat public (« passe au certificat public de team.acme.fr ») : le client cesse alors d'épingler.
- **Un serveur d'équipe réinstallé ou restauré** a un nouveau certificat, puisque la sauvegarde n'en garde pas la clé. Un administrateur de chaque équipe publie la nouvelle empreinte dans le flux de l'équipe, authentifié par MLS, et la carte du code la reprend. Les membres suivent. Pour un serveur d'exécution réinstallé, on le retire puis on l'ajoute de nouveau.
- **Fait (MT-10, ESC-869)** : un membre ne peut pas lire le flux de l'équipe tant qu'il ne se fie pas au certificat. La déclaration est donc un objet à part, `(équipe, id du serveur, empreinte, date)`, signé par la clé de la feuille MLS d'un appareil administrateur, gardé dans un flux propre que seul un administrateur écrit. `GET /v2/passages/{team}` rend les huit dernières sans session (4 Kio au plus chacune, ESC-904), sur une connexion qui n'envoie rien de secret. Le client vérifie la signature contre son propre registre, puis que l'empreinte est celle du certificat présenté.

**La page web et les apps.**

- Le client dans un navigateur, sur un serveur au certificat propre, affiche l'avertissement habituel du navigateur. L'utilisateur compare l'empreinte que montre le navigateur à celle qu'affiche Escouade (Réglages › Serveurs › le serveur › Certificat) avant d'accepter.
- L'app de bureau et l'app mobile épinglent sans rien demander, une fois la preuve faite.

## 5. Prendre la main sur un serveur neuf, sans console

La question : comment devenir propriétaire d'un serveur qu'on vient de lancer, depuis Escouade seul, sans qu'un inconnu sur Internet le prenne avant soi. Aujourd'hui, il faut `escouade-team-server init` côté équipe et `escouade-server pair` côté exécution, dans la console du conteneur.

### 5.1 Les pistes

| Piste                                                                                                                                                                                                                            | Ce qu'elle protège                                                                                                                           | Ce qu'elle laisse ouvert                                                                                                                                                                                                                                                              | Ce que voit l'utilisateur                                                                                                      | Coût                                                                                   |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------- |
| **P1. La première prise dans une fenêtre courte**, verrouillée ensuite (comme Portainer)                                                                                                                                         | rien contre qui arrive avant soi                                                                                                             | **la course**. Un certificat neuf est publié dans les journaux de transparence (CT) dès son émission, et les robots qui les lisent visitent un domaine neuf en quelques minutes. Un serveur d'équipe pris par un inconnu est à lui : il en crée les équipes, il en règle la politique | rien à copier, mais un serveur à réinstaller s'il a perdu la course, ce qu'il ne sait pas forcément                            | 2 h                                                                                    |
| **P2. Un code dans une variable de Coolify**, tiré par Coolify (`SERVICE_PASSWORD_CLAIM`, une variable « magique » du Compose) ou tapé                                                                                           | un inconnu : il ne connaît pas le code                                                                                                       | qui lit les variables de la ressource (les administrateurs de Coolify : ils tiennent déjà la machine) ; le code reste dans la configuration après la prise (il ne sert plus)                                                                                                          | Coolify › la ressource › Variables : copier le code, le coller dans Escouade                                                   | 3 h, et chaque installation (binaire, Docker) a son propre chemin pour montrer le code |
| **P3. Escouade déploie lui-même**, par l'API de Coolify (seule voie depuis « On supprime ssh »), et lit le secret sans le montrer                                                                                                | un inconnu, et l'œil de l'utilisateur : le secret passe de Coolify à Escouade par un canal authentifié (TLS et le jeton de l'API de Coolify) | la garde du jeton de Coolify (une clé de son API, gardée au trousseau, à oublier après le déploiement si l'utilisateur le veut) ; ne couvre pas un serveur déployé à la main                                                                                                          | « Installer un serveur » : Coolify (adresse et jeton), la sorte, le domaine ; puis le serveur apparaît, pris                   | 6 h (plus un essai réel)                                                               |
| **P4. La clé du propriétaire, inscrite d'avance** (`ESCOUADE_OWNER`) : l'empreinte publique de la clé d'un appareil d'Escouade, posée dans la configuration du serveur. Seule cette clé prend le serveur, en signant un défi     | tout : la valeur **n'est pas un secret**, la lire ne donne rien. Pas de course, pas de code qui traîne                                       | qu'il faut poser la valeur : Escouade le fait lui-même avec P3, sinon l'utilisateur colle une ligne dans les variables de Coolify ou ajoute `--owner …` à sa commande de déploiement                                                                                                  | « Ajouter un serveur » : l'adresse, puis « Ce serveur t'attend : prends-le »                                                   | 4 h (les deux sortes)                                                                  |
| **P5. Un code au journal** : un serveur sans propriétaire ni `ESCOUADE_OWNER` tire un code de prise (10 caractères, un essai par minute, 5 faux puis une pause) et l'écrit dans son journal à chaque démarrage, jusqu'à la prise | un inconnu : il ne lit pas le journal                                                                                                        | qui lit le journal (Coolify, l'agrégateur de journaux s'il y en a un) jusqu'à la prise ; après, le code ne vaut plus                                                                                                                                                                  | Coolify › la ressource › Logs (ou le journal de son hébergeur) : copier le code ; ou Escouade le lit par l'API de Coolify (P3) | 2 h                                                                                    |

### 5.2 Le retenu : P4, posée par P3, la clé d'installation, avec P5 en dernier recours

- **Le mécanisme est P4**, le même pour les deux sortes. Le serveur ne se laisse prendre que par la clé inscrite. Le défi signé porte :
  - un libellé à lui (`escouade/claim/v1`) ;
  - l'adresse que l'app a tapée ;
  - la sorte ;
  - l'id du serveur, tiré à son premier démarrage ;
  - le défi du serveur.

  Une signature ne se rejoue donc ni sur un autre serveur, ni sur l'autre sorte.

- **Escouade pose la clé lui-même** quand il déploie, par l'API de Coolify (P3), seule voie d'installation depuis « On supprime ssh ». L'utilisateur ne voit aucun secret.
- **Sur une autre machine**, l'utilisateur lance lui-même l'image ou le binaire, hors Escouade, puis prend le serveur depuis Escouade, sans console, de trois façons :
  - par `ESCOUADE_OWNER`, posé dans sa commande de déploiement : « Ajouter un serveur » et « Installer un serveur » donnent la ligne, « `ESCOUADE_OWNER=escouade-owner:ed25519:…` » (ou `--owner …`), avec les exemples Docker, Compose et systemd ;
  - par la **clé d'installation** (ESC-977, une variante de P2 où l'utilisateur pose lui-même la valeur) : il met `ESCOUADE_SETUP_KEY=<un UUID v4>` dans la configuration du serveur ; « Ajouter un serveur » et « Inscrire ce poste » lui en proposent un, tiré sur le poste, à copier. Voir plus bas ;
  - par le code de prise que montre le journal de son hébergeur (P5) : le champ « Code de prise » dit d’ouvrir le journal du serveur là où il tourne, sans supposer d’hébergeur, et donne des exemples (sous Coolify : la ressource › Logs ; avec Docker : `docker logs` du conteneur ; sous systemd : `journalctl -u` du service).
- **La prise lie aussi le certificat** quand il est propre au serveur : le code du journal porte l'empreinte, et la prise posée par Escouade la renvoie sous le MAC de `ESCOUADE_CLAIM_KEY` (§4.5). Le premier contact n'est jamais un TOFU aveugle.
- **La clé d'installation** (ESC-977), pour les deux sortes :
  - **Un UUID v4 seulement** (8-4-4-4-12 en hexadécimal, chiffre de version 4, variante RFC 4122 ; la casse ne compte pas). Une autre valeur est ignorée au démarrage, avec une ligne de journal qui ne la répète pas, et le serveur reste sur le code du journal. Elle est ignorée aussi quand `ESCOUADE_OWNER` est posé : seule la clé inscrite prend alors le serveur.
  - **Le serveur se dit « en attente d'installation »** : une ligne de son journal, et `setup` dans les `features` de `/.well-known/escouade`, seulement tant qu'il n'est pas pris et qu'une clé valide est posée. Rien d'autre n'est annoncé : ni la clé, ni un MAC, ni l'hébergeur.
  - **La clé ne voyage jamais.** Le défi du serveur porte le MAC de l'empreinte de son certificat sous la clé (§4.5) ; l'app le vérifie avant tout envoi. Elle répond par un HMAC-SHA-256, sous les 16 octets de l'UUID, d'un message qui porte un libellé à lui (`escouade/setup/v1`), l'adresse tapée, la sorte, l'id du serveur, le défi, l'empreinte (ou `-` derrière un certificat public) et la clé publique de l'appareil. Le serveur le recalcule et le compare en temps constant. Une preuve ne se rejoue donc ni sur une autre adresse, ni sur l'autre sorte, ni sur un autre serveur, ni sur un autre défi (un défi sert une fois), ni pour un autre appareil.
  - **Les essais sont bornés comme ceux du code du journal** : un par minute et par source, une pause après cinq faux, sous un plafond large de toutes les sources ; les faux essais d'un inconnu ne font pas refuser le bon essai du propriétaire.
  - **Une fois le serveur pris, la clé ne sert plus** : le serveur l'oublie en mémoire (et l'efface), n'annonce plus `setup`, et ne se laisse jamais reprendre par elle, même si elle reste dans la configuration. L'app ne la garde pas : le champ se vide après la prise, et elle n'entre dans aucun état.
  - **Elle n'est jamais écrite** : ni journal, ni erreur, ni trace, ni test (les tests tirent leurs UUID).
- **P1 est écartée** : la course est réelle sur Internet.
- **Un serveur déjà pris** ne se reprend plus par ces voies. Le propriétaire qui a perdu tous ses appareils passe par la récupération du propriétaire : `ESCOUADE_OWNER` changé dans la configuration et un redémarrage. La configuration n'est pas la console : Coolify la montre dans son interface.

**Pour le serveur d'exécution**, P4 et P5 prennent la place de `escouade-server pair` pour le premier appareil. L'appareil reçoit son jeton comme après un appairage, et Réglages › Appareils reste le chemin des suivants. `pair` reste dans la ligne de commande. « Le lancer d'ici » par SSH (ESC-537) part avec SSH (EX-6) : la prise le remplace. Sur Coolify, le tunnel demandait un compte SSH sur l'hôte ; EX-3 le rend inutile, le poste se connecte en https.

Coût : P4 4 h (EX-2, et MT-2 pour l'équipe), P5 2 h (dans EX-2), P3 6 h (EX-4, Coolify seul). La clé d'installation : ESC-977.

## 6. Les parcours

### 6.1 Ajouter un serveur d'équipe

1. Réglages › Serveurs › « Ajouter un serveur », puis l'adresse. La sorte est reconnue : « Serveur d'équipe · team.acme.fr ».
2. **Le serveur est à prendre** (`claimable`) et la clé de cet appareil est celle qu'il attend : « Ce serveur t'attend. » Puis « Le prendre » : le compte est créé, propriétaire. Sinon, le champ du code de prise (P5).
3. **Le serveur est déjà pris** : l'app crée le compte seulement au premier geste qui en demande un, selon M2 : « Créer une équipe » (si permis) ou « Rejoindre avec un code ». Le serveur apparaît dans la liste ; ses équipes s'y ajoutent au fil des entrées.

### 6.2 Créer une équipe

- Sous le serveur, « Créer une équipe » : un nom. C'est tout ce qu'on tape. Le reste est le parcours d'aujourd'hui :
  - la genèse et l'empreinte en six mots ;
  - la clé de secours de 24 mots, retapée par trois mots ;
  - le séquestre en option.

  **Plus de jeton** : le serveur demande seulement que le compte en ait le droit (M1) et qu'il reste sous ses limites (§9).

- La fin propose « Donner le code d'équipe » et « Inviter une personne ».

### 6.3 Donner le code d'équipe

- Membres › « Code d'équipe », pour les administrateurs : le code (`K7Q4-M2XZ-8PRT-W9HB`) et trois gestes :
  - « Copier l'invitation » : « Rejoins Acme dans Escouade : team.acme.fr, code K7Q4-M2XZ-8PRT-W9HB » et le lien `escouade://team/code/team.acme.fr/K7Q4M2XZ8PRTW9HB/<empreinte du fondateur>` (§7.1) ;
  - « Nouveau code », qui retire l'ancien ;
  - « Désactiver ».

  Plus son expiration (M4) et le rôle d'arrivée (Membre par défaut). **Un code qui donne le rôle d'administrateur expire toujours**, trente jours au plus, une semaine d'office (ESC-910). Le panneau montre aussi les six mots de l'équipe, pour qui tape le code à la main.

- **« Retirer »**, sur une personne de Membres, pour les administrateurs : la confirmation propose « Nouveau code d'équipe », **coché d'office**, quand un code est en vigueur. Le nouveau garde le rôle et la durée de l'ancien (ESC-910).

- Une ligne dit ce que fait le code : « Le code ne fait entrer personne. Chaque demande, liée à ce code, attend qu'un administrateur la fasse entrer. »
- Réglages de l'équipe › **« Vérifier chaque arrivée »**, coupé d'office, pour les administrateurs : « Le nouveau venu t'envoie six mots, que tu retrouves parmi trois suites avant de le faire entrer. » Le réglage vit dans le flux chiffré de l'équipe, et la carte le porte aussi (§7.1).
- Le lien d'invitation de §3.3 reste, à côté, pour une personne précise (M6).

### 6.4 S'inscrire et demander à rejoindre

1. « Rejoindre avec un code » (sous le serveur), ou le lien ouvert, ou l'invitation collée dans « Ajouter un serveur ». Le serveur est ajouté au passage s'il ne l'était pas.
2. L'app tire du code son empreinte de recherche et sa clé de carte (§7.1), demande la carte au serveur et l'ouvre. Elle montre :
   - « Acme, sur team.acme.fr » ;
   - les six mots de l'équipe ;
   - les administrateurs, par leur nom.

   Avec **le lien**, l'app sait de quelle équipe il s'agit (§7.1) : la carte d'une autre est refusée (« Ce serveur montre une autre équipe que celle de ton lien : rien n'a été envoyé. »). Avec **le code tapé à la main**, elle demande de comparer : « Avant d'envoyer, demande à un administrateur les six mots de son équipe : ce doit être ceux-ci. Avec le lien, pas besoin. » « Demander à entrer » reste éteint tant que « Ce sont les mêmes six mots » n'est pas coché. Un lien d'avant, sans empreinte, est refusé : il faut en demander un nouveau.

   Une carte qui ne s'ouvre pas : « Ce code ne correspond à aucune équipe de ce serveur. » Le serveur ne sait pas distinguer un code faux d'un code retiré. Une carte qui ne remonte pas au fondateur, ou trop ancienne, est refusée elle aussi, avec sa raison, et rien ne part (§7.6).

3. Le nouveau venu donne son nom (prérempli s'il en a un dans une autre équipe) et un mot pour l'administrateur, facultatif. Puis « Demander à entrer ». Le compte est créé à ce moment s'il n'existait pas : c'est **l'inscription**.
4. **L'attente.** L'écran dit : « Demande envoyée à Acme. Un administrateur doit la valider. » Puis : « Ta demande est liée au code : ils savent qu'elle vient de quelqu'un qui l'a reçu. Ils liront ton nom et ton mot, puis te feront entrer. Rien d'autre à faire. » **Pas de six mots d'office.** Si l'équipe a allumé « Vérifier chaque arrivée », ou si le code donne le rôle d'administrateur (la carte le dit), l'écran montre en plus **les six mots de la demande** : « Envoie ces six mots à un administrateur d'Acme, par un canal où il te reconnaît (de vive voix, ta messagerie d'équipe). Il les retrouvera dans ta demande. » La demande reste en attente sept jours au plus. Elle se voit sous le serveur (« En attente de validation ») et dans la tuile de l'équipe, grisée. L'app la relit en direct.

### 6.5 La demande, vue par l'administrateur

- Elle arrive dans **« À toi »** et dans Membres › « À traiter », comptée sur la tuile de l'équipe. C'est le chemin des demandes d'invitation d'aujourd'hui (M7). Elle montre :
  - le nom et le mot du nouveau venu, déchiffrés sur le poste (§7.3) ;
  - « Liée au code d'équipe : vérifié sur ce poste ». Une demande dont le MAC ne se vérifie pas n'est jamais montrée : elle est refusée par l'appareil, et le journal d'audit de l'équipe le note (« une demande au lien faux, écartée ») ;
  - l'heure ;
  - le rôle d'arrivée ;
  - « Inconnu de l'équipe », ou « Déjà dans 2 autres équipes de ce serveur sous le nom Malik B. ».
- **La validation, en un clic** (M5, décidé le 2026-12-11) : « Faire entrer Malik », ou « Refuser ». Une ligne le rappelle : « Le code peut avoir circulé : si tu ne reconnais pas Malik, refuse. »
- **Avec « Vérifier chaque arrivée »**, et toujours quand le code donne le rôle d'administrateur : avant le bouton, « Quels sont les six mots que Malik t'a envoyés ? » Trois suites de six mots : la vraie, calculée sur le poste, et deux tirées au hasard, dans un ordre au hasard. Puis « Aucune de ces suites ». L'administrateur choisit celle que le nouveau venu lui a envoyée. La bonne fait entrer. Une autre suite, ou « aucune », refuse la demande et le dit (« Les mots ne sont pas les siens : la demande est refusée. Ce n'est peut-être pas la bonne personne. »). Les administrateurs sont prévenus, comme pour une invitation annulée. L'appareil de l'administrateur lit l'option dans le flux chiffré de l'équipe, pas dans ce que dit le serveur : le serveur ne peut pas la couper.
- « Refuser », et « Refuser et bloquer ce compte » : ce compte ne demande plus à entrer dans cette équipe.
- La validation reste un geste sur l'ordinateur. Ni le MCP, ni le téléphone, ni l'Overseer d'équipe n'admettent : c'est la règle d'aujourd'hui. Le téléphone garde « Refuser ».

### 6.6 L'arrivée des clés (MLS)

- La demande acceptée, l'appareil de l'administrateur :
  - vérifie la signature du KeyPackage par sa feuille ;
  - fait le commit `Add` et le `Welcome`, qu'il remet au serveur ;
  - déclare l'appartenance au serveur (route d'administrateur, dans la même transaction que le commit) ;
  - sans réponse, renvoie la même entrée : le serveur, qui n'a plus la demande s'il l'a prise, dit que c'est elle et redonne les mêmes numéros (SR7-01).
- L'appareil du nouveau venu prend le Welcome et vérifie que **l'empreinte du groupe est celle de la carte** et que **ses administrateurs, dont celui qui fait entrer, remontent au fondateur** (§7.6). Sinon, il n'entre pas : « Le serveur montre une autre équipe que celle du code. » Si seul l'auteur de la carte n'est plus administrateur, il n'entre pas non plus, et l'écran le dit ainsi : « Ce code n'est plus à jour. » Il lit ensuite l'historique par la chaîne des liens, comme un appareil invité.
- Les projets : ceux ouverts à toute l'équipe lui sont ouverts, et ceux gardés à quelques membres restent fermés jusqu'à ce qu'un administrateur l'y ajoute. C'est ce qu'on choisit avec un lien d'invitation, en plus sobre.
- Les autres appareils de son compte entrent ensuite par le commit « ses propres appareils » (§3.3), sans nouvelle demande.

### 6.7 Plusieurs équipes, et quitter une équipe

- **Plusieurs équipes du même serveur** dans le même Escouade :
  - chacune garde sa tuile dans la barre des projets, sa fenêtre (Membres, Projets, Réglages, Administration) et ses projets ;
  - une seule session et une seule connexion en direct par serveur ;
  - leurs clés MLS sont distinctes. Une feuille par équipe : rien ne passe d'un groupe à l'autre.
- **Quitter une équipe** (Membres › « Quitter Acme ») : le départ, signé, est écrit dans le flux de l'équipe ; le serveur retire aussitôt l'appartenance de tous les appareils du compte ; puis l'appareil d'un administrateur en ligne les retire du groupe par un seul commit, et les clés tournent (un appareil ne peut pas retirer sa propre feuille d'un groupe MLS, ESC-863). Le dernier administrateur ne part pas (`409 last_admin`, avec sa raison) : il en nomme un autre ou efface l'équipe.
- **Effacer une équipe**, par un administrateur : l'équipe et tout ce que le serveur en garde sont effacés. Il faut taper son nom. Sur chaque poste, ses copies locales restent jusqu'au « Retirer de cet appareil ».
- **Retirer un serveur** de ce poste quitte toutes ses équipes sur ce poste (ses clés y sont effacées) sans les quitter pour le compte. Sur un autre appareil, le compte garde ses équipes.

## 7. La sécurité de bout en bout avec un code d'équipe

### 7.1 Le code

- **Seize caractères en base32 de Crockford** (80 bits, tirés par l'appareil de l'administrateur), en quatre groupes : `K7Q4-M2XZ-8PRT-W9HB`. Les O se lisent 0, les I et L se lisent 1, et la casse et les tirets ne comptent pas.
- **Trois valeurs en sont tirées** par HKDF-SHA-256, chacune sous son libellé (`escouade/team-code/lookup`, `…/card`, `…/request-mac`), indépendantes l'une de l'autre :
  - **l'empreinte de recherche** (16 octets), la seule que voit le serveur. Il ne peut pas en retrouver le code : 80 bits ne se devinent pas ;
  - **la clé de la carte** (32 octets), jamais envoyée ;
  - **la clé de la demande** (32 octets), jamais envoyée : elle lie chaque demande au code par un MAC (§7.3).
- **Le lien du code** porte en plus **80 bits de l'empreinte de la clé du fondateur** (SHA-256, sous `escouade/team-founder/v1`), seize caractères du même alphabet : `escouade://team/code/<serveur>/<code>/<empreinte>` (ESC-910). Elle n'est pas secrète. Elle dit de quelle équipe est le code par le canal où le lien est donné, donc sans passer par le serveur, et elle ne change jamais, même quand le fondateur part. Un lien coupé en route n'est ni un lien d'avant, ni un code tapé : il est refusé.
- **Les administrateurs gardent le code** dans le flux chiffré de l'équipe (MLS), avec son numéro de génération : chacun de leurs appareils peut vérifier une demande. Un code remplacé reste gardé jusqu'à l'expiration des demandes faites sous lui (sept jours), pour les vérifier ; elles sont montrées avec « faite avec l'ancien code ».
- **La carte** est scellée par XChaCha20-Poly1305 sous la clé de la carte, avec l'id de l'équipe en données associées. Elle porte :
  - le nom de l'équipe ;
  - l'id du groupe, sa genèse (qui nomme la clé du fondateur) et leur empreinte (les six mots) ;
  - **la chaîne des administrateurs**, de la clé du fondateur à la feuille qui signe la carte, et la longueur et la tête du registre de ces signatures (§7.6) ;
  - les noms des administrateurs ;
  - la moitié publique de la **clé des demandes** (§7.3) ;
  - le rôle d'arrivée ;
  - l'expiration ;
  - si l'équipe vérifie chaque arrivée (pour que le nouveau venu voie ses six mots) ;
  - l'empreinte du certificat du serveur quand il est propre au serveur (§4.5) : le nouveau venu n'a pas de TOFU à faire ;
  - la génération du code, et **l'heure où elle a été faite** : un appareil administrateur la refait chaque jour où il est ouvert, et l'app refuse une carte de plus de quatorze jours (§7.6).

  Elle est signée par la feuille de l'administrateur qui l'a faite. Le serveur garde l'empreinte de recherche et la carte scellée.

### 7.2 Ce qui garantit au nouveau venu qu'il rejoint la bonne équipe

- **Sans le code**, le serveur ne peut pas fabriquer une carte qui s'ouvre, ni changer la vraie.
- **La carte remonte au fondateur.** La genèse nomme la clé du fondateur ; chaque administrateur est nommé par la signature d'un administrateur en place, et la carte porte cette chaîne jusqu'à la feuille qui la signe (§7.6). L'app la vérifie **avant de demander** : qui n'a que le code, ou le code et le serveur, ne signe pas à la place d'un administrateur.
- **Le groupe du Welcome aussi.** L'empreinte doit être celle de la carte, et ce n'est pas assez : l'empreinte dit de quelle équipe on parle, une signature dit qui fait entrer. L'app vérifie donc que le Welcome est signé par un administrateur en place, que tous les administrateurs du groupe remontent au fondateur, que le registre du groupe prolonge celui de la carte, et que l'auteur de la carte y est encore administrateur. Sinon, elle n'entre pas.
- **La carte est récente** : au-delà de quatorze jours, elle est refusée avant la demande. Relue pendant l'attente, elle ne recule ni en date ni en génération.
- **L'équipe est celle qu'on a voulu rejoindre**, ce que la chaîne seule ne dit pas. Avec le lien, l'app compare l'empreinte du fondateur qu'il porte à celle de la carte, avant de demander (`OpenedCard::check_founder`). Avec un code tapé, elle demande de comparer **les six mots** de l'équipe, et la demande ne part que pour l'équipe de ces mots : la carte est relue à ce moment-là, et une autre est refusée (ESC-910). Le certificat propre du serveur n'est épinglé d'après la carte qu'une fois l'équipe reconnue ainsi.

**Ce que cela ne garantit pas :**

- **Que le lien ou les six mots viennent bien de l'équipe.** Ils valent ce que vaut le canal par lequel ils arrivent : la personne qui les donne, pas le serveur.
- **Que les six mots d'un code tapé ont été comparés.** L'app le demande, elle ne peut pas le vérifier : d'où le lien, à préférer.
- **Ce que le serveur cache.** Un nouveau venu n'a aucune source à lui : si un ancien administrateur a encore le code et tient le serveur, l'équipe telle qu'elle était de son temps reste montrable. Aucune signature ne dit une absence. Le geste qui ferme est **« Nouveau code »**, quand un administrateur part ou perd son rôle : sans le nouveau code, il n'ouvre ni ne fait plus aucune carte. « Retirer » le propose, coché d'office, et un code qui donne le rôle d'administrateur expire toujours (ESC-910).

### 7.3 Ce qui garantit à l'administrateur que la demande vient de quelqu'un qui a le code, et que le serveur n'a pas glissé sa clé

- **La présentation** (nom, message) est scellée par HPKE pour **la clé des demandes**. Elle **nomme la demande et le KeyPackage qu'elle accompagne** (l'id de l'une, le SHA-256 de l'autre), à l'intérieur du scellé : jointe à une autre demande ou à une autre clé, elle est refusée à la lecture, et la demande est écartée sans être montrée (ESC-907). C'est une paire X25519 de l'équipe dont la moitié privée est enveloppée pour les appareils administrateurs seuls, dans le flux d'équipe : le modèle de la clé des coûts (`costkey.rs`, TS-16). Le serveur ne lit ni le nom, ni le message.
- **La demande est prouvée par le code.** L'appareil du nouveau venu calcule un HMAC-SHA-256, sous la clé de la demande tirée du code (§7.1), sur :
  - l'id de l'équipe et la génération du code ;
  - l'id de la demande ;
  - le KeyPackage MLS du nouveau venu (signé par sa feuille) ;
  - l'empreinte de sa présentation scellée.

  L'appareil de l'administrateur refait le MAC avec le code qu'il garde, **avant d'afficher la demande**, puis vérifie la signature du KeyPackage par sa feuille. Le serveur ne voit jamais le code (M3-C) : seul, il ne peut ni fabriquer une demande qui passe, ni substituer un KeyPackage ou une présentation dans une vraie demande. Une substitution casse le MAC, et la demande est écartée. Le MAC se refait avec le code : c'est le scellé de la présentation qui tient encore quand le serveur a aussi le code.

- **Ce que garantit « Faire entrer », sans les mots** : que la clé qui entre est celle de quelqu'un qui a le code, et que le nom et le message ont été écrits par celui qui a fait cette clé. **Ce qu'il ne garantit pas** : qui est cette personne. Le nom est celui qu'elle donne, et un faux nom plausible passe ; l'administrateur le lit et décide, en un clic (§6.5).
- **« Vérifier chaque arrivée »**, pour prouver aussi la personne. **D'office quand le code donne le rôle d'administrateur** (ESC-907), que l'équipe ait allumé l'option ou non : la carte le dit au nouveau venu, et l'appareil de l'administrateur l'exige d'après le rôle qu'il lit dans le flux chiffré. **Les six mots de la demande** sont tirés de l'id de la demande, du KeyPackage et de l'empreinte de la présentation scellée. L'appareil du nouveau venu les calcule sur ce qu'il a envoyé ; celui de l'administrateur, sur ce qu'il a reçu et vérifié. Le choix parmi trois oblige à comparer : on ne peut pas cliquer « les mêmes » sans regarder. Les deux leurres sont tirés au hasard sur le poste, et le serveur ne les connaît pas. L'identité tient alors au canal par lequel les six mots arrivent : la voix, une messagerie où l'administrateur connaît la personne. Les mots ne sont pas secrets, seulement **authentiques** : on peut les envoyer par écrit, et la validation peut se faire des heures plus tard.

### 7.4 Ce qu'un code qui fuit permet

**Le risque qui reste** (décision du 2026-12-11) : si le code fuit, un inconnu peut demander à entrer sous un faux nom, et l'admin doit refuser. Remplacer ou désactiver le code (M4-C) coupe la fuite, et l'option « Vérifier chaque arrivée » s'adresse aux équipes sensibles.

- **Un code qui fuit permet** de voir le nom de l'équipe et de ses administrateurs, et de demander à entrer, sous le nom qu'on veut. Les demandes sont plafonnées (§9), et l'administrateur les refuse ou bloque leur compte.
- **Il ne permet pas** d'entrer sans qu'un administrateur clique, de lire le contenu, ni de changer la demande d'un autre. Même avec le serveur, il ne permet pas de mettre une autre clé sous la présentation de quelqu'un (§7.3), ni de faire entrer un nouveau venu dans un groupe que personne de la chaîne du fondateur n'a signé (§7.2).
- **Avec le serveur, il permet encore** d'écarter une vraie demande et d'en faire une sous un nom inventé : c'est à l'administrateur de reconnaître la personne. « Vérifier chaque arrivée » ferme ce cas, puisque les six mots ne seraient pas ceux de la personne ; elle est d'office quand le code donne le rôle d'administrateur. Une autre équipe montrée à sa place est refusée par le lien, et se voit aux six mots d'un code tapé (§7.2).
- **Le geste qui répare** : « Nouveau code » ou « Désactiver ». À faire aussi quand quelqu'un part ou qu'un administrateur perd son rôle : il connaît le code. « Retirer » une personne le fait dans le même geste, sauf si on le décoche. Les demandes en attente faites sous l'ancien code restent montrées, marquées « faite avec l'ancien code », pour être refusées d'un geste (« Refuser toutes celles de l'ancien code »).

Le code n'est donc pas le secret de §3.3. Le secret d'une invitation reste le seul qui fasse entrer une personne précise avec une preuve en plus du code (M6).

### 7.5 Ce que peut encore un serveur malveillant

- Refuser le service, retarder ou cacher une demande, ce qui se voit chez le nouveau venu.
- Voir qui demande à entrer où, et quand (§3.4).
- Créer des comptes à lui. Sans le code, aucune de ses demandes ne passe le MAC : l'appareil de l'administrateur les écarte sans les montrer.
- Ce qu'il pouvait déjà (§3.1 de `TEAM-SERVER.md`), et rien de plus.
- S'il a aussi le code : ce que disent les limites de §7.2 et §7.4.

### 7.6 La chaîne des administrateurs (ESC-907)

**Le principe.** La genèse de l'équipe nomme pour toujours la clé de feuille du fondateur. Être administrateur, c'est avoir été nommé par une signature qui remonte à cette clé. Ces signatures forment un registre qui ne fait que s'allonger, dans l'extension de contexte du groupe MLS : tous les membres ont le même, et le Welcome l'apporte (`adminchain.rs`).

**Ce qui est signé, par qui, quand.** Un maillon dit une seule chose, d'une seule clé :

| Maillon | Quand | Ce qu'il nomme |
| --- | --- | --- |
| Un appareil est administrateur | un membre devient administrateur (chacun de ses appareils) ; un administrateur arrive, par un lien ou par le code ; un administrateur ajoute un appareil | le membre, la clé de feuille, l'époque |
| La clé de secours est administrateur | à la création de l'équipe, et à chaque nouvelle clé de secours | sa clé de signature, l'époque |
| Une clé ne l'est plus | un administrateur est retiré ou redevient membre, un de ses appareils est révoqué, la clé de secours est remplacée | la même clé, l'époque |

Chaque maillon est signé en Ed25519 par la feuille de l'administrateur qui fait le commit, sous une étiquette propre (`escouade/admin-link/v1`), avec l'empreinte de l'équipe et l'empreinte de tout le registre avant lui : il ne se détache ni de son équipe, ni de sa place. Il part dans le commit même qui change l'équipe.

**Ce que vérifie chaque membre**, à chaque commit (`policy.rs`) : le registre prolonge celui d'avant ; ses nouveaux maillons sont signés par l'auteur du commit, à cette époque ; et les clés en place à la fin sont **exactement** celles des appareils administrateurs du groupe et de la clé de secours. Nommer sans signer, ou retirer sans le dire, est un commit refusé.

**Ce que porte la carte** : la genèse, la lignée de la feuille qui la signe (les seuls maillons qui mènent du fondateur à elle), la longueur et la tête du registre, l'heure, la génération du code.

**Ce que vérifie le nouveau venu :**

1. **Avant de demander**, sur la carte : elle s'ouvre sous le code ; son fondateur est celui du lien, s'il y en a un ; l'empreinte est celle de l'id du groupe et de la genèse ; chaque maillon de la lignée est signé par le précédent, le premier par le fondateur ; la carte est signée par le dernier ; elle a moins de quatorze jours, et n'est pas datée de plus d'un jour dans le futur.
2. **Contre le groupe du Welcome** : l'empreinte est celle de la carte ; le registre entier se rejoue depuis la clé du fondateur ; les clés en place sont celles des administrateurs du groupe ; **le Welcome est signé par l'une d'elles** ; le registre passe par la tête de chaque carte lue ; l'auteur de la dernière carte lue est encore en place. Un seul manque, et rien du groupe ne reste sur l'appareil.

**Les cas :**

| Cas | Ce qui arrive |
| --- | --- |
| Le fondateur est là | Sa clé est la racine : sa carte n'a aucun maillon à montrer. |
| Le fondateur est parti, ou a changé d'appareil | Un maillon met fin à sa clé. Elle reste la racine : ce qu'elle avait signé avant tient, elle ne nomme plus personne, et une carte qu'elle signe est refusée contre le groupe. |
| Un administrateur nommé par un administrateur | La lignée a deux maillons. Le retrait de celui qui a nommé ne retire pas celui qu'il a nommé. |
| Un administrateur rétrogradé ou retiré | Sa clé n'est plus en place : sa carte est refusée contre le groupe, un maillon qu'il signe ensuite aussi. Les appareils administrateurs refont la carte, puisque le registre a changé. Nommé de nouveau, il reçoit un nouveau maillon. |
| Un administrateur à plusieurs appareils | Chaque appareil a sa clé, donc son maillon. En révoquer un ne touche pas les autres. |
| Une feuille tournée | La rotation change les clés de chiffrement de la feuille, jamais sa clé de signature (`policy.rs`) : la chaîne ne bouge pas. |
| L'équipe récupérée par les 24 mots | La clé de secours est dans la chaîne depuis la création : elle nomme le nouvel appareil, qui met fin à l'ancienne clé de secours et nomme la neuve. C'est la clé de signature tirée des mots qui compte, et non l'ancre de secours, que chaque appareil administrateur garde, ceux qui sont partis compris. Le code d'avant, que seuls les appareils perdus lisaient, est à refaire : « Nouveau code ». |
| Une équipe d'avant (bêtas 23 et 24) | Elle continue, avec ses liens d'invitation. Elle n'a pas de chaîne, et l'entrée par code ne lui est plus ouverte : sa carte est retirée du serveur, et l'app le dit à l'administrateur qui veut un code, et au nouveau venu qui ouvre une ancienne carte. Pour l'avoir, recréer l'équipe. Une demande partie avant la mise à jour est à refaire. |
| Une vieille carte resservie | Plus de quatorze jours : refusée. Moins : son auteur doit encore être en place dans le groupe. Pendant l'attente, une carte qui recule ne compte pas : une génération d'avant, un registre plus court, ou le même registre à une date plus ancienne. |

**Tous les appareils d'une équipe doivent être à jour** : un administrateur resté sur une bêta d'avant ne signe pas la chaîne, et ses changements de membres sont refusés par les autres (un commit nul, dit aux administrateurs).

**Ce que cela coûte.** Le registre tient dans l'état du groupe, à raison de 205 caractères par changement d'administrateur. La carte n'en porte que la lignée de son auteur (environ 250 caractères par délégation) : ses 8 Kio en laissent une vingtaine à la suite.

**Quand l'auteur de la carte est parti pendant l'attente**, une carte refaite par un autre la remplace à la relecture. Si le code a été remplacé entre-temps, il n'y en a plus à relire : l'entrée est refusée (« Ce code n'est plus à jour. »), et la demande est à refaire avec le code actuel, une fois le membre resté sans appareil retiré par un administrateur.

**Ce que la chaîne ne dit pas** est écrit en §7.2 : elle prouve une filiation, pas que rien n'a été caché.

## 8. L'isolement entre équipes

### 8.1 Les règles

- **Chaque route d'équipe porte l'équipe dans son chemin** (`/v2/teams/{t}/…`). Le serveur vérifie, à chaque appel, une appartenance non révoquée de l'appareil de la session à `{t}`. Une équipe dont l'appareil n'est pas membre répond **404**, jamais 403 : on ne révèle pas qu'elle existe.
- **Une exception, voulue : `GET /v2/passages/{t}`** (§4.5, MT-10), sans session. Un appareil que l'ancien certificat tient à l'écart n'a rien d'autre que l'id de son équipe. Qui a cet id (128 bits au hasard, que donne aussi la carte d'un code en vigueur) y lit donc les huit dernières déclarations signées des administrateurs : l'id du serveur, l'empreinte de son certificat, la date, la clé publique de signature de l'administrateur. Il apprend ainsi que l'équipe est sur ce serveur, et quand son certificat a changé ; rien d'autre d'elle. Une équipe qui n'en a signé aucune répond comme une équipe qui n'existe pas. Les deux autres routes ouvertes (`POST /v2/recovery`, `…/state`) tiennent la règle : la même réponse, que l'équipe existe ou non.
- **Les clés de la base** commencent toutes par l'équipe, comme aujourd'hui : `projects`, `project_entries`, `snapshots`, `files`, `project_access`, `claims`, `team_leases`, `project_keys`, `dropped_entries`. Les ids de projet et de fichier, tirés par le client, ne se rencontrent jamais d'une équipe à l'autre.
- **Les fichiers** : sous `<équipe>/<fichier>` sur le disque ou dans S3. Le quota compte par équipe.
- **Le direct** : une trame ne part qu'aux appareils membres de son équipe, et celles d'un projet qu'aux appareils qui y ont accès. La connexion unique de l'appareil s'abonne à ses équipes. Une équipe quittée cesse aussitôt de lui parler.
- **Les quotas** sont par équipe (M8) ; les limites de débit, par adresse, par appareil et par compte. Au-delà du quota, et du plafond du serveur, une réserve (un vingtième, 16 Mio au moins) reste aux commits et aux annulations des administrateurs : une équipe pleine retire encore quelqu'un (ESC-906).
- **Les jetons d'inscription suivent leur auteur** : ceux d'un administrateur révoqué, redevenu membre ou parti cessent de servir dans la même transaction (ESC-906).
- **L'audit du serveur** : chaque événement dit son équipe. Les événements du serveur lui-même (compte créé, équipe créée, politique changée) disent `server`. L'opérateur ne lit pas l'audit d'une équipe : il va à la sortie choisie, pour le SIEM, comme aujourd'hui.
- **Les métadonnées** : la liste des équipes de l'opérateur ne montre que ce que le serveur garde déjà (§3.2).
- **Les machines de l'équipe** (`service`) sont membres d'une seule équipe. Une machine qui sert deux équipes a deux appareils.

### 8.2 Les tests d'isolement, route par route

Un fichier à lui, `crates/escouade-team-server/tests/isolation.rs`, sur SQLite puis PostgreSQL (la macro `both!`). Deux équipes, A et B. Un appareil de B (administrateur, membre, machine) essaie chaque route sur les ids de A. **La table des routes est lue dans le routeur** : une route ajoutée sans sa ligne fait échouer le test.

| Route (protocole 2)                                                          | Ce qu'essaie l'appareil de B                                                 | Attendu                                              |
| ---------------------------------------------------------------------------- | ---------------------------------------------------------------------------- | ---------------------------------------------------- |
| `GET`, `POST /v2/teams/{A}/stream`                                           | lire, écrire le flux d'équipe de A                                           | 404                                                  |
| `GET`, `POST /v2/teams/{A}/projects/{p}/stream`                              | avec un id de projet de A, et avec un id de B sous A                         | 404                                                  |
| `PUT`, `GET`, `DELETE /v2/teams/{A}/projects/{p}/snapshot` (et `unreadable`) |                                                                              | 404                                                  |
| `PUT`, `GET`, `DELETE /v2/teams/{A}/projects/{p}/files/{f}`                  | et un fichier de A demandé sous B (`/v2/teams/{B}/projects/{p}/files/{f_A}`) | 404                                                  |
| `GET`, `PUT /v2/teams/{A}/projects/{p}/access`                               |                                                                              | 404                                                  |
| `POST /v2/teams/{A}/projects/{p}/claims/{t}` (et `renew`, `release`, `hand`) |                                                                              | 404                                                  |
| `POST /v2/teams/{A}/projects/{p}/keys`                                       |                                                                              | 404                                                  |
| `/v2/teams/{A}/leases/{nom}`                                                 | une machine de B                                                             | 404                                                  |
| `/v2/teams/{A}/devices`, `…/role`, `…/revoke`                                | un administrateur de B                                                       | 404                                                  |
| `/v2/teams/{A}/code` (poser, retirer, régler)                                | un administrateur de B                                                       | 404                                                  |
| `GET /v2/teams/{A}/requests`, `…/accept`, `…/refuse`                         | un administrateur de B                                                       | 404                                                  |
| `POST /v2/teams/{A}/requests`                                                | avec un code de B (empreinte de recherche de B)                              | la demande va à B, jamais à A                        |
| `GET /v2/codes/{L}`                                                          | une empreinte qui n'existe pas, une empreinte d'un code retiré               | 404, sans distinction                                |
| `GET /v2/teams/{A}/dropped`, `/v2/teams/{A}/snapshots/unreadable`            |                                                                              | 404                                                  |
| `/v2/live`                                                                   | abonné à B : une écriture dans A                                             | aucune trame                                         |
| `GET /v2/me`                                                                 |                                                                              | les équipes de son compte seulement                  |
| `/v2/server/…`                                                               | un compte sans rôle sur le serveur                                           | 403 (le serveur, lui, est connu)                     |
| `/v2/server/teams`                                                           | un opérateur                                                                 | les ids, tailles et dates ; aucun octet d'une équipe |
| quotas                                                                       | B remplit son quota                                                          | A écrit encore                                       |
| révocation                                                                   | un appareil retiré de A, membre de B                                         | A : 404 ; B : servi                                  |

Le fuzzing a sa cible, `server-isolation` (MT-11, ESC-870) : une suite de requêtes de deux comptes, avec l'invariant « aucune réponse à B ne porte un octet de A ». Ce qu'elle couvre et comment la rejouer : `crates/escouade-team-server/README.md`, « L'isolement entre équipes ».

## 9. Les abus d'un serveur ouvert sur Internet

- **Ce qui répond sans session** :
  - `/healthz` ;
  - `/.well-known/escouade` ;
  - le défi et la session ;
  - la carte d'un code, par son empreinte de recherche (MT-6 : le nouveau venu la lit avant d'avoir un compte, et l'empreinte, 80 bits tirés au sort, en est la preuve) ;
  - la création d'un compte, et seulement avec une preuve : une empreinte de code valide, la clé du propriétaire (§5), ou un code de prise ;
  - les étapes de l'appairage (déjà bornées).
- **Qui s'inscrit** : par défaut (M2-A), un compte ne se crée que par un geste qui en a besoin (une demande avec un code valide, la prise du serveur, ou une équipe créée par un compte autorisé). Pas d'inscription « à vide ». Un compte sans équipe ni demande depuis 30 jours est effacé.
- **Qui crée une équipe** : le propriétaire et les opérateurs, et les comptes qu'ils autorisent (M1). Plafonds : 3 équipes par compte, et un nombre d'équipes par serveur que l'opérateur règle.
- **Les limites de débit**, en plus de celles d'aujourd'hui (30/s par adresse, 20/s par appareil, 429 et `Retry-After`) :

  | Geste                                 | Limite                                                                                                                                           |
  | ------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ |
  | lecture d'une carte par son empreinte | 1 toutes les 5 s par adresse, 10 d'un coup, comme l'appairage                                                                                    |
  | création d'un compte                  | 5 par heure par adresse (une adresse IPv6 compte par son /64)                                                                                    |
  | demande d'entrée                      | 3 en attente par compte, 10 par heure par adresse, **50 en attente par équipe** (au-delà, 429 « Trop de demandes en attente pour cette équipe ») |
  | création d'une équipe                 | 3 par jour par compte                                                                                                                            |

  Fait par MT-9 (`tests/bounds.rs`). L'hébergeur règle les bornes par heure et par jour (`--accounts-per-hour`, `--requests-per-hour`, `--teams-per-day`) : un bureau partage une adresse. Les comptes par heure et par jour sont en mémoire (bornée, remise à zéro au redémarrage), les demandes en attente dans la base. Ne comptent pas comme « création d'un compte » : une invitation à usage unique, la prise du serveur, un autre appareil du compte.

- **Le spam de demandes** : chaque demande attend sept jours au plus. « Refuser et bloquer » écarte un compte de l'équipe. « Nouveau code » coupe une vague. La pastille compte les demandes, pas une notification par demande.
- **Les tailles** : une demande (KeyPackage, présentation et MAC) 16 Kio, une carte 8 Kio. Une carte, un code et une demande comptent dans le quota de l'équipe.
- **L'audit** : `account.created`, `team.created`, `team.deleted`, `code.set`, `code.removed`, `join.requested`, `join.accepted`, `join.refused`, `join.mac_failed` (signalé par l'appareil de l'administrateur), `account.blocked`, `server.claimed`, `server.policy`. Seulement des ids opaques ; jamais un code, une empreinte de recherche ni une présentation.

## 10. Le protocole

### 10.1 Le protocole d'équipe 2 : une rupture voulue

Selon les règles d'ESC-856, l'équipe dans le chemin et l'appareil d'un compte sont **un changement qui casse**. Le numéro monte, et les minimums aussi : le serveur fixe `PROTOCOL = 2` et `MIN_CLIENT_PROTOCOL = 2`, le client `MIN_SERVER_PROTOCOL = 2`. Le garde-fou de forme d'ESC-856 se fait sur la forme neuve (`ESCOUADE_PROTOCOL_SHAPE=bump`).

**Un ancien client ne marche pas** avec un serveur multi-équipes : c'est la précision de l'utilisateur. Le refus est propre (426, « Mets Escouade à jour »). Garder le protocole 1 à côté du 2, tel qu'il est, coûterait environ 6 h et un second chemin de sécurité à tenir pour toujours, pour la seule équipe de l'utilisateur, qui passe par §11. Écarté.

Le reste suit ESC-856 :

- tout ajout futur (une route, un champ optionnel, une trame du direct) ne monte pas le numéro ;
- `/.well-known/escouade` liste ce que le serveur sert (`features`), et le client cache ce qu'il ne sert pas, au lieu de tolérer un 404 ;
- le job de compatibilité d'ESC-856 repart de la première version publiée en protocole 2, la 2.3.0-beta.23 (ESC-870).

Les routes du protocole 2, en plus de celles d'aujourd'hui passées sous `/v2/teams/{t}/` :

| Route                                                                                                                                                                 | Session                               | Rôle                                                                                                                                                                                                      |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `GET /.well-known/escouade`                                                                                                                                           | non                                   | la sorte, la plage, `claimable`, `features`, `tls`, la chaîne des `rotations` (§4.5)                                                                                                                      |
| `POST /v2/claim/challenge`, `POST /v2/claim`                                                                                                                          | non                                   | la prise (la réponse nomme l'empreinte du certificat, sous le MAC de `ESCOUADE_CLAIM_KEY` s'il est posé) : clé inscrite (`ESCOUADE_OWNER`) ou code de prise ; crée le compte propriétaire et son appareil |
| `POST /v2/accounts` `{public_key, lookup}`                                                                                                                            | non                                   | un compte et son premier appareil, avec une preuve (§9)                                                                                                                                                   |
| `GET /v2/me`                                                                                                                                                          | oui                                   | le compte, ses appareils, ses équipes et son rôle dans chacune, ses demandes en attente                                                                                                                   |
| `POST /v2/accounts/devices/pair…`                                                                                                                                     | oui                                   | ajouter un appareil au compte (le relais SPAKE2 d'aujourd'hui, au niveau du compte)                                                                                                                       |
| `POST /v2/accounts/devices/entries/{octroi}/admit`, `…/revoke`                                                                                                        | oui                                   | l'appareil ajouté reçoit les rôles du compte, ou en sort (ESC-909) ; par l'empreinte de son octroi, d'un appareil du même compte                                                                          |
| `POST /v2/teams`                                                                                                                                                      | oui, si permis                        | crée l'équipe ; le compte en est le premier administrateur sur le serveur                                                                                                                                 |
| `DELETE /v2/teams/{t}`                                                                                                                                                | administrateur de `{t}`, ou opérateur | efface l'équipe                                                                                                                                                                                           |
| `PUT`, `DELETE /v2/teams/{t}/code` `{lookup, card, expires?, role}`                                                                                                   | administrateur                        | pose, remplace, retire le code                                                                                                                                                                            |
| `GET /v2/codes/{lookup}`                                                                                                                                              | non                                   | la carte scellée                                                                                                                                                                                          |
| `POST /v2/teams/{t}/requests` `{id, lookup, gen, key_package, intro, mac}`, `DELETE …/{r}`                                                                                                | oui                                   | une demande, si le code est actif et l'empreinte celle de `{t}`                                                                                                                                           |
| `GET /v2/teams/{t}/requests`, `POST …/{r}/accept` `{epoch, commit, welcome, role}`, `…/refuse` `{block?, mac_failed?}`                                                                                   | administrateur                        | les demandes ; l'entrée avec son commit, dans une transaction ; la même renvoyée, la même réponse (SR7-01)                                                                                                                                             |
| `DELETE /v2/teams/{t}/members/me`                                                                                                                                     | oui                                   | quitter (avant le commit)                                                                                                                                                                                 |
| `POST /v2/teams/{t}/members/remove` `{devices}` | administrateur de `{t}` | sortir des personnes, tous les appareils de leurs comptes (avant le commit, ESC-914) |
| `POST /v2/teams/{t}/devices/{id}/revoke?epoch=…&since=…` | administrateur de `{t}` | révoquer cette entrée-là d'un appareil, pas une plus récente (409 `entered_again`, ESC-917) |
| `GET /v2/server/asked`, `…/config`, `POST …/recovery`, `…/drop-entry` (la réponse), `…/backup`, `…/restore` par morceaux, `…/update` | propriétaire, opérateur (sauvegarde et restauration : propriétaire) | ce que « Gérer le serveur » ajoute (MT-10) |
| `GET /v2/teams/{t}/devices/enrollments`, `DELETE …/{sha256}` | administrateur de `{t}` | les jetons d'inscription qui peuvent encore servir, et en annuler un (ESC-906) |
| `POST /v2/recovery` `{team, token_hash}`, `POST /v2/recovery/state` | non | demander une récupération, en lire la réponse ; jamais le jeton, seulement son SHA-256 (MT-10) |
| `GET`, `POST /v2/teams/{t}/blocked`, `GET /v2/teams/{t}/audit-key` | administrateur de `{t}` | signaler l'entrée qui bloque, lire la clé d'audit du serveur à inscrire (MT-10) |
| `GET /v2/passages/{t}` | non | les certificats que les administrateurs de l'équipe ont signés (§4.5, MT-10) |
| `GET`, `PUT /v2/server/policy`, `GET /v2/server/teams`, `POST /v2/server/operators`, `…/recovery`, `…/drop-entry`, `GET /v2/server/audit-key`, `…/backup`, `…/update` | propriétaire, opérateur               | gérer le serveur (§13)                                                                                                                                                                                    |

### 10.2 Le serveur d'exécution : des ajouts

- La sonde `/.well-known/escouade` (EX-1).
- La prise par clé : une variante de `hello`, `claim`, avec la signature de §5.2 (EX-2).
- L'appareil du poste en https, par un défi signé comme le navigateur de BC-2 (EX-3).
- Le certificat propre au serveur, sa rotation signée et leurs champs de `/.well-known/escouade` (EX-0). L'API distante n'est plus servie en http que derrière un proxy, ou à `localhost`.

Ce sont des ajouts au sens d'ESC-834 : une commande, un message, un champ optionnel. Le numéro de l'API distante ne monte pas. Une rupture n'apporterait rien ici.

## 11. Le passage de team.gagnaire.dev

L'overseer le fait lui-même. Ce passage demande un export et un import, et rien d'autre :

1. **Avant de mettre à jour le serveur**, sur un poste membre de l'équipe : « **Ramener en local** » pour chaque projet de l'équipe (MT-0, le seul geste neuf). Il écrit dans le dossier du projet :
   - les tickets en `.escouade/tickets/<id>.yml`, ids gardés ;
   - la spec, les décisions et les documents sous `.escouade/` ;
   - la mémoire de l'équipe dans la mémoire du projet, avec la provenance de chaque souvenir en note.

   Le Kanban redevient local. Le serveur n'est pas touché.

2. Effacer le volume du serveur et déployer l'image neuve, avec la clé du propriétaire (§5) : le serveur est pris depuis Escouade, sans console.
3. Créer l'équipe (§6.2), puis « **Partager avec l'équipe** » chaque projet (TU-4, ESC-63) : le partage importe déjà les tickets (ids gardés), la spec, les décisions, les documents et la mémoire (TS-7, TS-9, TS-10). Les autres membres demandent à entrer par le code.
4. Sur chaque poste : « Retirer de cet appareil » l'ancienne équipe, illisible pour le nouveau client.

**Ce qui se perd** :

- l'historique des opérations du journal (le Kanban garde son état, pas chaque changement) ;
- les prises en cours ;
- les commits nuls et les invitations ;
- les coûts envoyés ;
- le fil de l'Overseer d'équipe.

Rien de cela n'est un contenu à garder.

## 12. L'onglet Serveurs

### 12.1 La liste

Réglages › Serveurs (aujourd'hui « Serveurs de ce poste », qui ne liste que les escouade-server) devient :

- **En tête** : « Ajouter un serveur ».
- **Serveurs d'équipe**, un bloc par serveur :
  - son adresse et son état (Connecté, Injoignable, D'une version d'avant…) ;
  - le rôle du compte sur le serveur (Propriétaire, Opérateur), s'il en a un ;
  - **ses équipes**, une ligne chacune : la plaque, le nom, le rôle, le nombre de membres, la pastille de ce qui attend, et « Ouvrir » (la fenêtre de l'équipe) ;
  - les demandes de ce compte en attente (« Atlas · en attente de validation ») ;
  - **« Créer une équipe »** (si permis) et **« Rejoindre avec un code »** ;
  - un menu « … » : « Ajouter un appareil à mon compte », « Récupérer une équipe », et pour le propriétaire et les opérateurs, « Gérer le serveur » (§13) ; puis « Retirer de ce poste ».
- **Serveurs d'exécution**, les lignes d'aujourd'hui : l'espace, l'adresse https, l'état, « Ouvrir », « Retirer ». Ils gardent leurs réglages dans leur espace (Général, Appareils, Téléphone, Réseau privé).
- **Une même machine des deux sortes** : ce sont deux adresses (escouade-server derrière un domaine, escouade-team-server derrière un autre). Elles font deux lignes, chacune sous sa sorte. Une ligne d'exécution qui est **machine d'une équipe** le dit (« Machine de l'équipe Acme »), et l'équipe la montre dans Membres › Machines. Rien ne les fusionne : leurs droits, leurs clés et leurs mises à jour sont distincts.

### 12.2 Ce que deviennent les entrées d'équipe d'aujourd'hui

| Aujourd'hui                                                                                                                                          | Demain                                                                                                                                                                                                                                                                                                   |
| ---------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Fenêtre « Équipes » (`TeamHome`) : Créer une équipe (adresse + jeton), Rejoindre par un lien, Ajouter cet appareil par un code, Récupérer une équipe | **fondue dans Réglages › Serveurs** : « Ajouter un serveur », puis sous le serveur « Créer une équipe », « Rejoindre avec un code » ; le lien collé dans « Ajouter un serveur » ou « Rejoindre avec un code » ; « Ajouter un appareil à mon compte » et « Récupérer une équipe » dans le menu du serveur |
| « Toutes les équipes » de la fenêtre de l'équipe                                                                                                     | ouvre Réglages › Serveurs                                                                                                                                                                                                                                                                                |
| « Équipes… » du menu « + » de la barre des projets                                                                                                   | « Ajouter un serveur… » et « Rejoindre une équipe… », qui ouvrent Réglages › Serveurs sur ce geste                                                                                                                                                                                                       |
| « Rejoindre ou créer une équipe… » de l'accueil sans projet                                                                                          | « Ajouter un serveur »                                                                                                                                                                                                                                                                                   |
| Aide › « À découvrir »                                                                                                                               | inchangé, pointe vers Réglages › Serveurs                                                                                                                                                                                                                                                                |
| Lien `escouade://team/join/…`                                                                                                                        | inchangé (invitation) ; plus `escouade://team/code/…` (code d'équipe)                                                                                                                                                                                                                                    |
| La tuile de chaque équipe dans la barre des projets, sa fenêtre à onglets                                                                            | **restent** : c'est là qu'on vit dans l'équipe ; la liste des équipes, elle, est dans Serveurs                                                                                                                                                                                                           |
| Réglages › Général d'un espace serveur › « L'équipe de … » (`ServerTeam`, ESC-34)                                                                    | inchangé : c'est la machine d'exécution qui entre dans une équipe                                                                                                                                                                                                                                        |

Rien ne se perd : chaque geste a sa place, et les liens gardent leur forme.

### 12.3 Le vocabulaire

« Serveur d'équipe » et « serveur d'exécution » sont les mots de l'interface. Ce qui appelle « serveur » le seul escouade-server se renomme :

- **Les textes de l'app** :
  - `settings.pages.servers.desc` : « Les serveurs Escouade que ce poste connaît. Chacun est un espace… » devient « Les serveurs d'équipe et d'exécution que ce poste connaît. » ;
  - `servers.settings.listTitle` : « Serveurs de ce poste » devient « Serveurs » ;
  - `servers.settings.emptyText` : « Un serveur fait tourner tes agents… » devient « Un serveur d'exécution fait tourner tes agents quand ce poste est éteint. Un serveur d'équipe partage Kanban, docs et mémoire. » ;
  - `servers.connect` et `spaces.connect` : « Se connecter à un serveur » devient « Ajouter un serveur » ;
  - `privateNetwork.unavailable` : « Connecte-toi à un serveur » devient « Ajoute un serveur d'exécution » ;
  - `spaces.devices.pairText` : « tape-le dans « Se connecter à un serveur » » devient « … « Ajouter un serveur » » ;
  - les textes de `team.ts` qui demandent un jeton de création partent.
- **Le glossaire** (`src/lib/i18n/GLOSSARY.md`) gagne « serveur d'équipe » → _team server_ et « serveur d'exécution » → _execution server_, avec la règle : jamais « serveur » seul quand la sorte compte.
- **La spec** :
  - « Se connecter à un serveur » devient « Ajouter un serveur » (les deux sortes) ;
  - « Le mode serveur » garde son titre (c'est la fonction), mais la machine s'y appelle « serveur d'exécution » ;
  - « Les espaces » : un espace est un serveur d'exécution ;
  - « Le serveur d'équipe » ne change pas de nom.
- **Les docs** : `REMOTE.md` et `SERVER-UX.md` le disent en tête. Le site (`/docs/server/`) devient « Le serveur d'exécution » (MT-12).

### 12.4 Ce qui reste de SSH : les clés de Git

Les **clés SSH du cœur pour Git** restent : Réglages de l'espace › Clés SSH, ESC-4 et ESC-10, et les hôtes Git joints par la porte du réseau privé. Elles servent aux agents pour cloner et pousser, jamais à joindre ni à installer un serveur.

### 12.5 La transition, sans perdre l'accès

Le serveur d'exécution de l'utilisateur, sur son Coolify, est joint aujourd'hui par SSH. L'ordre :

1. **EX-3 entre** : le serveur d'exécution se joint en https (wss), et le tunnel SSH marche encore.
2. **L'utilisateur rajoute son serveur par son adresse https**, dans « Ajouter un serveur », et le prend ou l'appaire ; il vérifie qu'il s'ouvre.
3. **EX-6 retire SSH.**

Rien ne le laisse sans accès entre deux étapes. EX-6 ne part qu'une fois l'étape 2 faite et dite par l'utilisateur (dans « À toi »). Un serveur encore connu par SSH seul n'est pas effacé : il dit comment le rajouter (§2).

## 13. Tout ce qui passe encore par la console

| Commande                                                        | Sorte     | Depuis l'onglet Serveurs                                                                                                                                                                                                                                                                           | Rôle                                                         |
| --------------------------------------------------------------- | --------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------ |
| `escouade-team-server init`                                     | équipe    | **disparaît** : la prise (§5), puis « Créer une équipe »                                                                                                                                                                                                                                           | propriétaire                                                 |
| `recovery-token --team <id>`                                    | équipe    | « Récupérer une équipe » demande la récupération ; elle arrive dans « À toi » chez le propriétaire et les opérateurs, avec l'id de l'équipe et quand elle a été demandée ; « Accorder » rend le jeton au demandeur, sans que personne le voie. Les 24 mots restent la seule clé                    | opérateur, à la demande du détenteur de la clé de secours    |
| `drop-entry`                                                    | équipe    | un appareil administrateur qui voit une entrée bloquante (un groupe de projet sans administrateur) propose « Demander à l'opérateur de la retirer » ; l'opérateur voit dans « À toi » l'équipe, le flux, le numéro, l'empreinte, l'appareil et la date, et « Retirer l'entrée » après confirmation | opérateur, à la demande d'un administrateur d'équipe         |
| `audit-key`                                                     | équipe    | la clé publique d'audit du serveur s'affiche dans « Gérer le serveur » et se lit par `GET /v2/server/audit-key` ; l'administrateur d'une équipe l'inscrit au registre depuis Administration › Journal (AU-5)                                                                                       | opérateur (l'afficher), administrateur d'équipe (l'inscrire) |
| options de `serve` : quotas, taille d'un fichier, politique     | équipe    | « Gérer le serveur » › Politique et quotas (M8), gardés dans la base ; l'environnement donne les valeurs par défaut                                                                                                                                                                                | opérateur                                                    |
| options de `serve` : écoute, TLS, proxy, sorties de l'audit, S3 | équipe    | restent dans la configuration du déploiement (les variables de Coolify, le Compose, le service) : ce n'est pas la console. « Gérer le serveur » montre ce qui est en vigueur                                                                                                                       | opérateur                                                    |
| mise à jour                                                     | équipe    | « Gérer le serveur » › Version : Escouade dit la version neuve ; sur Coolify, le bouton de Coolify ou l'API si le jeton est gardé (EX-4) ; pour le binaire, une mise à jour signée par le serveur lui-même, comme `escouade-server update`                                                         | opérateur                                                    |
| certificat propre (§4.5) : génération, rotation                 | les deux  | tiré au premier démarrage, sans geste ; « Renouveler le certificat » dans « Gérer le serveur » (équipe) et Réglages › Général de l'espace (exécution)                                                                                                                                              | propriétaire, opérateur                                      |
| sauvegarde, restauration                                        | équipe    | « Gérer le serveur » › Sauvegarde : une archive cohérente (la base par `VACUUM INTO`, les fichiers), déjà chiffrée de bout en bout, téléchargée ; la restauration sur un serveur neuf pris, par la même page                                                                                       | propriétaire                                                 |
| `team pair`                                                     | exécution | déjà dans l'app (ESC-34)                                                                                                                                                                                                                                                                           | administrateur d'équipe (code), poste appairé à la machine   |
| `team overseer`, `team audit`                                   | exécution | déjà dans l'app (ESC-34, AU-5)                                                                                                                                                                                                                                                                     | poste appairé                                                |
| `pair` (premier appareil)                                       | exécution | **la prise** (§5) ; « le lancer d'ici » par SSH part (EX-6)                                                                                                                                                                                                                                        | propriétaire                                                 |
| `pair`, `pair --qr`, `devices`, `devices revoke`                | exécution | Réglages › Appareils de l'espace (ESC-539, ESC-1)                                                                                                                                                                                                                                                  | poste appairé (portée `computer`)                            |
| `update`, `config`                                              | exécution | Réglages › Général de l'espace (ESC-702, ESC-1)                                                                                                                                                                                                                                                    | poste appairé                                                |
| sauvegarde, restauration                                        | exécution | Réglages › Général (ESC-35, ESC-78)                                                                                                                                                                                                                                                                | poste appairé                                                |
| `phone …`                                                       | exécution | Réglages › Téléphone                                                                                                                                                                                                                                                                               | poste appairé                                                |
| `connector pair`, `connectors`, `connectors remove`             | exécution | Réglages › Réseau privé                                                                                                                                                                                                                                                                            | poste appairé                                                |
| `gate-hosts`                                                    | exécution | Réglages › Réseau privé montre les lignes `extra_hosts` à coller dans le Compose (Coolify les prend dans son interface)                                                                                                                                                                            | poste appairé                                                |
| le compte SSH du tunnel sur l'hôte Coolify (`useradd…`)         | exécution | **disparaît** avec l'accès en https (EX-3) et le retrait de SSH (EX-6)                                                                                                                                                                                                                             | —                                                            |
| `health`, `status`, `via`                                       | exécution | ne sont pas des gestes ; la reconnaissance par SSH part avec SSH (EX-6)                                                                                                                                                                                                                            | —                                                            |

**Les lignes « équipe » sont faites** (MT-10, ESC-869), dans « Gérer le serveur », testées par rôle (`crates/escouade-team-server/tests/operate.rs`, `backup.rs`, `update.rs`, `isolation.rs`) et dans l'app entière (`tests/e2e/team-server-manage.spec.ts`). Deux précisions :

- pour la récupération, le jeton est tiré par l'appareil du demandeur, et le serveur n'en garde que le SHA-256 : « Accorder » ne rend donc aucun jeton ;
- sur Coolify, Escouade dit d'ouvrir le service et de le redéployer (son bouton).

Un ticket vérifie que chaque ligne « déjà dans l'app » l'est bien, dans un vrai conteneur de Coolify, et corrige ce qui manque (EX-5).

## 14. Les choix à trancher

Le lieu de « Ajouter un serveur » (l'onglet Serveurs), la reconnaissance automatique et l'absence de console sont tranchés par l'utilisateur. **Tous les choix ci-dessous sont tranchés depuis le 2026-12-11** (§1) : les recommandations, sauf M5 (option D).

**M1. Qui peut créer une équipe sur un serveur.**

- **A. Le propriétaire et les opérateurs**, plus les comptes qu'ils autorisent un par un. Coût : 2 h.
- **B. Tout compte**, sous des plafonds (3 équipes par compte, un plafond par serveur). Coût : A plus 1 h, et un serveur qui grossit sans qu'on le voie.
- **C. Au choix de l'opérateur**, A par défaut, B en un réglage. Coût : 3 h.

**Recommandation : C.** Un serveur d'entreprise reste fermé par défaut ; un serveur ouvert pour plusieurs groupes, ou hébergé par nous plus tard, s'ouvre d'un geste.

**M2. Qui peut s'inscrire.**

- **A. Seulement par un geste qui en a besoin** : une demande avec un code valide, la prise, une équipe créée par un compte autorisé. Coût : compris.
- **B. Tout le monde**, un compte vide d'abord. Coût : 1 h, et des comptes vides à balayer.
- **C. Sur invitation de l'opérateur seul**, les codes ne servant qu'à des comptes existants. Coût : 2 h, et un geste de plus pour chaque nouveau venu.

**Recommandation : A.** Un compte n'a pas de raison d'exister sans équipe.

**M3. La forme du code d'équipe.**

- **A. Un code court de 10 caractères**, que le serveur voit. Il ne prouve pas l'équipe : on compare ses six mots de vive voix. Coût : 3 h.
- **B. Un code de 16 caractères**, dont le serveur ne voit qu'une empreinte et qui ouvre la carte : l'app vérifie l'équipe seule (§7.1). Coût : 4 h.
- **C. B, plus le lien `escouade://team/code/…`** et l'invitation à coller. Coût : B plus 1 h.

**Recommandation : C.** Six caractères de plus achètent la preuve de l'équipe sans geste, et le lien évite de recopier.

**M4. La durée de vie du code.**

- **A. Permanent**, régénérable. Coût : compris.
- **B. Expirant**, 7 jours par défaut. Coût : compris, mais un code à refaire chaque semaine pour une équipe qui recrute.
- **C. Permanent, régénérable et désactivable, avec une expiration en option** (jamais, 24 h, 7 jours, 30 jours). Coût : 1 h.

**Recommandation : C**, permanent par défaut. La sécurité ne tient pas au code (§7.4).

**M5. La vérification à la validation.** Tranché le 2026-12-11 par une option D.

- **A. Comparer les six mots**, puis « Les mots sont les mêmes » : le geste d'aujourd'hui pour les invitations. Coût : compris.
- **B. Choisir les six mots parmi trois suites** (§7.3), et « Aucune de ces suites ». Coût : 2 h.
- **C. Taper deux des six mots** que le nouveau venu a envoyés. Coût : 2 h, et plus lent.
- **D. La demande prouvée par le code** (un MAC sous une clé tirée du code, vérifié par l'appareil de l'administrateur avant d'afficher la demande), **la validation en un clic**, et B en option par équipe (« Vérifier chaque arrivée », coupée d'office). Coût : 3 h.

**Retenu : D.** Le serveur ne peut ni forger ni changer une demande, l'arrivée courante se fait en un clic, et les équipes sensibles allument la vérification des six mots. Le risque qui reste est écrit en §7.4.

**M6. Le sort du lien d'invitation (§3.3).**

- **A. Le garder**, pour une personne précise : rôle et projets choisis, usage unique, le secret après le `#` en preuve de plus. Le code d'équipe sert à tous. Coût : rien, il existe.
- **B. Le retirer** : le code seul. Coût : −1 h de tenue, mais on perd le rôle et les projets choisis d'avance.
- **C. Le fondre dans le code** : un code à usage unique, avec rôle et projets. Coût : 3 h.

**Recommandation : A**, avec « Inviter une personne » en geste secondaire, sous le code.

**M7. Où les demandes arrivent chez l'admin.**

- **A. « À toi », Membres › À traiter et la pastille de la tuile**, comme les demandes d'invitation. Coût : compris dans MT-6.
- **B. Membres seulement.** Coût : −1 h, mais une demande qui attend sans qu'on le sache.
- **C. A, plus une notification du téléphone**, qui n'offre que « Refuser ». Coût : A plus 1 h.

**Recommandation : C.**

**M8. Les quotas par équipe.**

- **A. Un même quota pour toutes** (`--team-quota`, aujourd'hui). Coût : rien.
- **B. Un quota par équipe**, réglé par l'opérateur dans l'app, l'environnement donnant la valeur par défaut. Coût : 2 h.
- **C. B, plus un plafond du serveur** (disque total, nombre d'équipes) **et des équipes par compte.** Coût : 3 h.

**Recommandation : C.** Sans plafond total, une équipe ne gêne pas les autres, mais elles toutes remplissent le disque.

**M9. Prendre un serveur neuf sans console (§5).**

- **P1. Une fenêtre de première prise.** Coût : 2 h. Ouvert à la course.
- **P2. Un code dans les variables de Coolify.** Coût : 3 h.
- **P3. Escouade déploie** (API de Coolify ; plus de SSH depuis « On supprime ssh »). Coût : 6 h.
- **P4. La clé du propriétaire inscrite d'avance.** Coût : 4 h.
- **P5. Un code au journal.** Coût : 2 h.

**Retenu : P4, posée par P3 ; la clé d'installation (ESC-977, une variante de P2 où l'utilisateur pose un UUID v4 dans `ESCOUADE_SETUP_KEY`) ; P5 en dernier recours** ; P1 écartée. Hors Coolify, on lance le serveur soi-même et on le prend par `ESCOUADE_OWNER`, par la clé d'installation ou par le code du journal.

**M10. Le compte et ses appareils.**

- **A. Un compte par appareil** : chaque poste est un compte à part, et on ajoute un appareil équipe par équipe, comme aujourd'hui. Coût : −4 h.
- **B. Un compte par personne** : l'appareil s'ajoute au compte une fois, puis entre dans toutes les équipes du compte (§3.3). Coût : 4 h (MT-8).

**Recommandation : B**, en MT-8, qui peut venir après le reste.

**M11. Le serveur d'exécution joignable en https, sans compte SSH.**

- **A. SSH seul**, comme aujourd'hui. Le compte du tunnel reste à créer sur l'hôte de Coolify, dans son terminal. Coût : rien.
- **B. https (wss) en plus**, l'appareil du poste par un défi signé, la prise par clé. Coût : 6 h (EX-3).

**Retenu : B, et obligatoire** depuis « On supprime ssh » : https (wss) est le seul chemin. Le tunnel SSH part avec EX-6, dans l'ordre de §12.5.

**M12. Garder le protocole 1 à côté du 2 sur le serveur d'équipe.**

- **A. Non** : rupture, export puis nouveau partage (§11). Coût : 3 h (MT-0).
- **B. Oui, une version** : l'équipe d'un serveur v1 devient la première du serveur, ses appareils gardés. Coût : 6 h de plus, et deux chemins de sécurité.

**Recommandation : A**, que permet la précision de l'utilisateur.

| N°  | Question                     | Options                                                                        | Retenu (2026-12-11)                  |
| --- | ---------------------------- | ------------------------------------------------------------------------------ | ------------------------------------ |
| M1  | Qui crée une équipe          | A opérateurs et autorisés · B tout compte · C au choix, A d'office             | C                                    |
| M2  | Qui s'inscrit                | A par un geste qui en a besoin · B tous · C sur invitation de l'opérateur      | A                                    |
| M3  | Forme du code                | A court · B 16 caractères à clé · C B et lien                                  | C                                    |
| M4  | Durée de vie du code         | A permanent · B expirant · C permanent, désactivable, expiration en option     | C                                    |
| M5  | Vérification à la validation | A comparer · B choisir parmi trois · C taper deux mots · D prouvée par le code | D : un clic ; B en option par équipe |
| M6  | Lien d'invitation            | A gardé · B retiré · C fondu                                                   | A                                    |
| M7  | Où arrivent les demandes     | A « À toi », Membres, pastille · B Membres · C A et téléphone                  | C                                    |
| M8  | Quotas par équipe            | A un pour tous · B par équipe · C B et plafond du serveur                      | C                                    |
| M9  | Prise sans console           | P1 fenêtre · P2 variable · P3 déploiement · P4 clé · P5 journal                | P4 par P3, clé d'installation, P5   |
| M10 | Compte et appareils          | A par appareil · B par personne                                                | B (MT-8)                             |
| M11 | Exécution en https           | A SSH seul · B https en plus                                                   | B, seul chemin (EX-6)                |
| M12 | Garder le protocole 1        | A non · B une version                                                          | A                                    |

## 15. Le découpage en tickets

Tout part après **ESC-856** (le protocole d'équipe par versions, son garde-fou et son job de compatibilité), dont MT-1 reprend les règles. Chaque ticket porte ses tests, ses tests d'isolement quand il touche une route, et sa doc : son README de crate, la page de spec, une ligne au CHANGELOG fr et en.

### 15.1 Le multi-équipes (MT)

| Ticket | Contenu                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | Après       | Coût |
| ------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------- | ---- |
| MT-0   | « Ramener en local » un projet d'équipe : tickets (ids gardés), spec, décisions, documents, mémoire avec sa provenance ; le Kanban redevient local, rien n'est touché au serveur. Sert au passage de team.gagnaire.dev (§11)                                                                                                                                                                                                                                                                                                         | —           | 3 h  |
| MT-1   | Le serveur, protocole 2 : comptes, appareils du compte, équipes, appartenances ; l'équipe dans le chemin de chaque route ; une session et une connexion en direct par appareil ; une base neuve qui refuse une base v1 en le disant ; **`tests/isolation.rs`** (§8.2, la table lue dans le routeur) ; garde-fou de forme passé à `bump`                                                                                                                                                                                              | ESC-856     | 8 h  |
| MT-2   | Le propriétaire et les opérateurs : la prise par clé inscrite (`ESCOUADE_OWNER`) et par code au journal (P4, P5), qui lie le certificat propre (§4.5 : empreinte dans le code, MAC de `ESCOUADE_CLAIM_KEY`), `/.well-known/escouade` (si EX-1 n'est pas passé), la politique (M1, M2), les quotas par équipe et le plafond du serveur (M8), la liste des équipes de l'opérateur, suspendre et effacer une équipe                                                                                                                     | MT-1, EX-0  | 6 h  |
| MT-3   | Le client (`escouade-team`) en protocole 2 : le compte et ses appareils au trousseau, la session unique, plusieurs équipes par compte sur un serveur, le direct multiplexé, `MIN_SERVER_PROTOCOL = 2` et le refus clair d'un serveur v1 ; le cœur (`teams.rs`) et ses commandes                                                                                                                                                                                                                                                      | MT-1        | 6 h  |
| MT-4   | Créer une équipe depuis Escouade, sans jeton : la création sous le serveur, la fin (« Donner le code d'équipe », « Inviter une personne ») ; effacer une équipe ; quitter une équipe (dernier administrateur gardé)                                                                                                                                                                                                                                                                                                                  | MT-2, MT-3  | 3 h  |
| MT-5   | Le code d'équipe : le tirage, l'empreinte de recherche et la clé de carte (HKDF), la carte scellée et signée, la clé de la demande (MAC), la clé des demandes (paire HPKE enveloppée pour les administrateurs, sur le modèle de `costkey.rs`), le code gardé par les administrateurs avec sa génération, poser, remplacer, désactiver, expirer (M3, M4) ; le réglage « Vérifier chaque arrivée » dans le flux et sur la carte ; l'empreinte du certificat du serveur sur la carte (§4.5) ; le lien `escouade://team/code/…`          | MT-3        | 6 h  |
| MT-6   | La demande et la validation : la carte ouverte et vérifiée, la présentation scellée, le MAC de la demande, l'attente (en direct, sept jours) ; chez l'admin : le MAC vérifié avant d'afficher, « À toi », Membres, pastille, notification du téléphone (M7), « Faire entrer » en un clic ; avec « Vérifier chaque arrivée », les six mots et le choix parmi trois (M5-D) ; l'entrée (`Add`, `Welcome`, appartenance dans une transaction), refuser, bloquer ; l'empreinte du Welcome vérifiée contre la carte ; l'e2e à deux clients | MT-5        | 7 h  |
| MT-7   | L'onglet Serveurs : les deux sortes, les équipes sous un serveur d'équipe, « Créer une équipe », « Rejoindre avec un code », les demandes en attente, le menu du serveur ; les entrées d'aujourd'hui déplacées (§12.2) ; le vocabulaire (§12.3, fr et en, glossaire) ; la machine des deux sortes                                                                                                                                                                                                                                    | MT-3, EX-1  | 6 h  |
| MT-8   | Ajouter un appareil à son compte : le relais SPAKE2 au niveau du compte, une comparaison, l'entrée dans chaque équipe du compte par un commit « ses propres appareils » ; retirer un appareil de toutes les équipes (M10-B) ; les empreintes épinglées des serveurs du compte passées au nouvel appareil (§4.5)                                                                                                                                                                                                                      | MT-3        | 4 h  |
| MT-9   | Les abus : les limites de §9 route par route, les plafonds des demandes, le blocage, le balayage des comptes vides et des demandes expirées, les événements d'audit ; un test par borne (`tests/bounds.rs`)                                                                                                                                                                                                                                                                                                                          | MT-6        | 3 h  |
| MT-10  | Opérer le serveur d'équipe depuis l'app (« Gérer le serveur ») : la récupération demandée puis accordée, l'entrée bloquante signalée puis retirée, la clé d'audit, la version et sa mise à jour (signée pour le binaire, Coolify sinon), la sauvegarde et la restauration (§13) ; « Renouveler le certificat » (rotation signée) et, après une réinstallation, la nouvelle empreinte publiée par un administrateur dans le flux de l'équipe (§4.5)                                                                                   | MT-2        | 8 h  |
| MT-11  | (Fait, ESC-870) La qualité : l'e2e à trois clients et deux équipes (créer, code, demande, validation, isolement vu de l'app, quitter), le fuzzing des nouvelles routes (l'invariant d'isolement), le job de compatibilité d'ESC-856 repris en protocole 2                                                                                                                                                                                                                                                                                            | MT-6, MT-9  | 4 h  |
| MT-12  | La doc : `TEAM-SERVER.md` (§2.6, §3.3, §3.8, §14) mis au protocole 2, le README du serveur, les pages de spec (§16), le site (installer sans console, le guide du RSSI : ce que voit le serveur, avec les comptes), le CHANGELOG                                                                                                                                                                                                                                                                                                     | MT-7, MT-10 | 3 h  |

En tout, environ **67 h**. Le chemin critique est ESC-856 → MT-1 → MT-3 → MT-5 → MT-6 → MT-9 → MT-11, soit environ 37 h, et le reste en parallèle. Avec six agents, une journée et demie de calendrier.

### 15.2 L'ajout sans console et le retrait de SSH (EX), lançables sans le multi-équipes

| Ticket | Contenu                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                | Après                        | Coût |
| ------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------- | ---- |
| EX-0   | https obligatoire, des deux sortes (§4.5) : le certificat propre au serveur tiré au premier démarrage par `rcgen` (ECDSA P-256, 20 ans, `ESCOUADE_TLS_NAMES`, dans `/data`, la clé jamais rendue) dans escouade-server et escouade-team-server ; le mode « derrière un proxy » ; côté client, la distinction public / propre, l'épinglage par serveur, les preuves (code du journal avec l'empreinte, MAC de `ESCOUADE_CLAIM_KEY`), la rotation signée par l'ancienne clé suivie sans rien demander, le refus d'un certificat changé sans signature, le refus de http hors `localhost` | —                            | 8 h  |
| EX-1   | « Ajouter un serveur » à un champ : la reconnaissance (§4.2 : lien, `/.well-known/escouade` sur les deux serveurs, les empreintes des serveurs publiés), les erreurs (§4.4, dont la forme SSH refusée), sans liste d'hôtes SSH, la sorte retenue, la suite vers le bon parcours ; pour l'équipe tant que MT n'est pas là : le parcours d'aujourd'hui                                                                                                                                                                                                                                   | EX-0                         | 4 h  |
| EX-2   | La prise d'un serveur d'exécution neuf sans console : `ESCOUADE_OWNER` et le code au journal, le `hello` de prise signé (§5.2), le premier appareil sans `pair` ; le code d'appairage et son QR qui portent l'empreinte ; les exemples de Coolify, Docker, Compose et systemd (la ligne `ESCOUADE_OWNER` dans la commande de déploiement)                                                                                                                                                                                                                                              | EX-1                         | 4 h  |
| EX-3   | Le serveur d'exécution joignable en https (wss) depuis le poste : l'appareil par défi signé (comme le navigateur de BC-2), la clé au trousseau, sans compte SSH sur l'hôte ; plus de http hors d'un proxy ou de `localhost` ; « Renouveler le certificat » dans Réglages › Général de l'espace ; l'app mobile qui épingle par le QR ; l'exemple de Coolify avec domaine                                                                                                                                                                                                                | EX-2                         | 6 h  |
| EX-4   | Escouade déploie le serveur, des deux sortes, par l'API de Coolify seule (adresse et jeton au trousseau, oublié après si on le veut) ; la clé du propriétaire et `ESCOUADE_CLAIM_KEY` posées sans que l'utilisateur voie un secret ; **essai réel sur un Coolify, par l'utilisateur**                                                                                                                                                                                                                                                                                                  | EX-2 (et MT-2 pour l'équipe) | 6 h  |
| EX-5   | Le reste de la console du serveur d'exécution (§13) vérifié dans un vrai conteneur de Coolify : chaque geste depuis l'app, les lignes `gate-hosts` montrées, ce qui manque corrigé                                                                                                                                                                                                                                                                                                                                                                                                     | EX-3                         | 2 h  |
| EX-6   | Le retrait de SSH pour joindre un serveur : le tunnel `ssh -L` (`servers/tunnel.rs`), l'appairage et le lancement par SSH (`server_code_over_ssh`, `PAIR_COMMAND`, `STATUS_COMMAND`), `servers_ssh_hosts` et la lecture de `~/.ssh/config` (`servers/sshconfig.rs`), leurs tests et leurs textes ; les e2e qui utilisent `tests/fixtures/fake-ssh.mjs` réécrits en https ; un serveur connu par SSH seul dit comment le rajouter. Les clés SSH de Git et la porte du réseau privé restent (§12.4). Ne part qu'après l'étape 2 de §12.5                                                 | EX-3                         | 5 h  |

En tout, environ **35 h**. Le protocole de l'API distante ne casse pas ; ce qui part avec SSH est dit en §2, dans l'ordre de §12.5.

## 16. Les pages de spec à changer ou à créer

| Page                                                                                                                                                      | Ce qui change                                                                                                                                                                                       |
| --------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `serveur-equipe/plusieurs-equipes.md` (**nouvelle**) : « Plusieurs équipes sur un serveur »                                                               | le compte, les appareils du compte, les rôles du serveur, créer, le code, la demande, la validation, quitter, effacer                                                                               |
| `serveur-equipe/entree.md`                                                                                                                                | « Créer une équipe » sans jeton ; le code d'équipe et la demande à côté de l'invitation ; « Faire entrer » en un clic et l'option « Vérifier chaque arrivée » ; les entrées déplacées dans Serveurs |
| `serveur-equipe/serveur.md`                                                                                                                               | le protocole 2, les comptes, la prise, la politique et les quotas, les nouvelles routes, les limites, `/.well-known/escouade`, plus d'`init`                                                        |
| `serveur-equipe/client.md`                                                                                                                                | le compte, une session par serveur, plusieurs équipes, le refus d'un serveur v1                                                                                                                     |
| `a-distance/se-connecter-a-un-serveur.md`, qui devient « **Ajouter un serveur** »                                                                         | un champ, la reconnaissance, les erreurs, les deux suites ; plus de SSH ni d'hôtes de `~/.ssh/config`                                                                                               |
| `a-distance/mode-serveur.md`                                                                                                                              | « serveur d'exécution » ; la prise sans console ; https seul, plus de tunnel SSH ; ce qui reste à la console (rien)                                                                                 |
| `a-distance/les-espaces.md`                                                                                                                               | un espace est un serveur d'exécution ; Réglages › Serveurs liste les deux sortes                                                                                                                    |
| **nouvelle** : « Prendre la main sur un serveur neuf » (sujet `a-distance` ou `serveur-equipe`, liée depuis les deux)                                     | P4, P5, P3, la récupération du propriétaire                                                                                                                                                         |
| les pages qui citent « Se connecter à un serveur » ou « Réglages › Serveurs » (`atteindre-un-reseau-prive.md`, `client-navigateur.md`, `api-distante.md`) | les mots                                                                                                                                                                                            |

## 17. Nouveau chiffrement (à signaler à part)

**Aucune nouvelle primitive.** Tout repose sur celles déjà employées et déclarées pour la 2.3 :

- Ed25519, X25519 ;
- HKDF-SHA-256 ;
- XChaCha20-Poly1305 ;
- HPKE (RFC 9180) ;
- MLS (openmls) ;
- SPAKE2 ;
- SHA-256, et HMAC-SHA-256.

S'y ajoute ECDSA P-256, déjà employé par TLS (rustls), pour le certificat propre au serveur (5 et 7).

**Des usages nouveaux** de ces primitives, à signaler pour la déclaration ANSSI (`anssi-crypto-declaration`) :

1. **Le code d'équipe** : HKDF tire du code une empreinte de recherche et une clé, et la « carte » de l'équipe est scellée par XChaCha20-Poly1305 sous cette clé (§7.1).
2. **Le MAC de la demande** (décidé le 2026-12-11) : HKDF tire du code une troisième clé, distincte des deux autres. La demande d'entrée (l'équipe, la génération du code, l'id de la demande, le KeyPackage MLS, l'empreinte de la présentation scellée) est liée au code par un HMAC-SHA-256 sous cette clé, vérifié par l'appareil de l'administrateur avant d'afficher la demande (§7.3).
3. **La clé des demandes** : la présentation d'un nouveau venu est scellée par HPKE pour une paire de l'équipe, que seuls les administrateurs ouvrent (§7.3). C'est le motif de la clé des coûts (TS-16). La moitié privée de cette paire est enveloppée par HPKE pour chaque appareil administrateur, sous son étiquette (`escouade/requests-key-wrap/v1`), et le code lui-même, que gardent les administrateurs, est scellé à la même paire sous la sienne (`escouade/team-code-book/v1`). La présentation scellée nomme l'id de la demande et le SHA-256 du KeyPackage (ESC-907).
4. **La prise d'un serveur par signature** : Ed25519 sur un défi qui nomme l'adresse et la sorte, pour les deux serveurs (§5.2). Côté exécution, c'est le motif du défi signé du navigateur (BC-2), étendu au poste.

   Côté serveur d'équipe, **le défi de connexion n'est pas gardé** (ESC-906) : il porte son échéance, un aléa et leur HMAC-SHA-256 (128 bits) avec l'id de l'appareil, sous une clé tirée à chaque démarrage et jamais écrite. Ce n'est pas une primitive nouvelle, et ce que l'appareil signe ne change pas.

5. **Le certificat propre au serveur** (décidé le 2026-12-11) : une paire ECDSA P-256 et un certificat X.509 auto-signé, tirés par chaque serveur avec `rcgen` ; ECDSA P-256 est déjà employé par TLS (rustls), mais sa génération côté serveur est un usage nouveau (§4.5).
6. **L'épinglage** : le client retient le SHA-256 de la clé publique du certificat, et en met une forme courte de 80 bits dans le code de prise, le code d'appairage, la carte de l'équipe et les liens d'invitation (§4.5).
7. **La rotation signée** : l'ancienne clé du certificat (ECDSA P-256) signe la nouvelle empreinte, et le client vérifie la chaîne (§4.5).
8. **La preuve de l'empreinte à la prise** : un HMAC-SHA-256 de l'empreinte sous `ESCOUADE_CLAIM_KEY`, un secret tiré par Escouade et posé par l'API de Coolify (§4.5).

9. **La parole d'un administrateur sur le certificat** (MT-10) : après une réinstallation, l'appareil d'un administrateur signe en Ed25519, par la clé de sa feuille MLS, l'équipe, l'id du serveur, sa nouvelle empreinte et la date ; les membres vérifient contre leur registre (§4.5).
10. **La récupération demandée** (MT-10) : le jeton est tiré sur l'appareil du demandeur, et le serveur n'en reçoit que le SHA-256, comme de tout jeton d'inscription. Le code montré des deux côtés en est le début (4 octets) ; le serveur ne garde pas une demande qui montrerait le même code qu'une autre en attente, puisque 32 bits se retrouvent en quelques secondes.
11. **L'ajout d'un appareil à son compte** (MT-8) : un échange SPAKE2 avec ses propres identités (`escouade/account-pair/v1/…`), puis ce que reçoit le nouvel appareil (son jeton d'inscription, ses liens d'entrée dans les équipes du compte, les épingles des serveurs) scellé par XChaCha20-Poly1305 sous la clé de l'échange (§3.3). C'est le mécanisme de l'appairage d'équipe, pour un contenu nouveau.
12. **Les six mots du compte** (MT-8) : le SHA-256 des empreintes des demandes d'entrée de toutes ses équipes, montré en six mots sur les deux appareils (§3.3).
13. **La chaîne des administrateurs** (ESC-907) : chaque administrateur, et la clé de secours, est nommé par une signature Ed25519 de la feuille d'un administrateur en place, sous son étiquette (`escouade/admin-link/v1`), et sa fin de même ; un SHA-256 enchaîne ces signatures (`escouade/admin-chain/v1`). La carte du code en porte la lignée, la tête et l'heure, et le nouveau venu les vérifie (§7.6). C'est un usage d'authentification : il ne chiffre rien.
14. **L'empreinte du fondateur dans le lien du code** (ESC-910) : 80 bits du SHA-256 de sa clé publique, sous son étiquette (`escouade/team-founder/v1`), comparés à ceux de la carte (§7.1). Un usage d'authentification, lui aussi.
15. **Les six mots d'une arrivée par le code** (« Vérifier chaque arrivée », §7.3) : un SHA-256 de l'id de la demande, du KeyPackage et de l'empreinte de la présentation scellée, sous son étiquette (`escouade/arrival-code/v1`), montré en six mots. Le poste du nouveau venu et celui de l'administrateur le calculent chacun de leur côté. Un usage d'authentification, comme le point 12 : il ne chiffre rien.
16. **La clé d'installation** (ESC-977) : un HMAC-SHA-256 sous les 16 octets d'un UUID v4 que l'utilisateur pose dans `ESCOUADE_SETUP_KEY`, pour prouver qu'on la connaît (`escouade/setup/v1` : l'adresse, la sorte, l'id du serveur, le défi, l'empreinte et la clé de l'appareil) et pour lier le certificat propre (`escouade/setup-fingerprint/v1` : l'id du serveur et l'empreinte). Le motif du point 8, sous une autre clé ; aucune primitive nouvelle.

La mise à jour signée du serveur d'équipe reprend la vérification minisign (Ed25519) de `escouade-server update`. La sauvegarde n'ajoute aucun chiffrement.

L'authentification du poste en https sur le serveur d'exécution (EX-3) est le même défi signé. Ni la reconnaissance (§4), ni le code au journal (P5, comparé par le serveur sous TLS) n'ajoutent de chiffrement.

## 18. Les maquettes

Dans [`design/team-multi/`](../design/team-multi/README.md), en clair et en sombre, à 1440 × 900 et à 1024 × 728, avec la coque de la 2.0 et les réglages de la 2.2. Le parcours complet, sans un terminal :

- « Ajouter un serveur » : un champ, la reconnaissance en cours, les deux sortes reconnues, les erreurs ;
- la prise d'un serveur neuf, et celui qui est en attente d'installation (`#installation`, ESC-977) ;
- la liste des deux sortes, avec les équipes, « Créer une équipe » et « Rejoindre avec un code » ;
- la création d'une équipe ;
- le code d'équipe ;
- « Rejoindre avec un code » et l'attente ;
- la demande chez l'administrateur, prouvée par le code : « Faire entrer » en un clic (M5, décidé le 2026-12-11) ;
- les réglages de l'équipe, avec « Vérifier chaque arrivée » ; allumée, l'attente montre les six mots et l'administrateur les retrouve parmi trois suites ;
- « Gérer le serveur ».
