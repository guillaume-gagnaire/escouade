# escouade-team-server : le serveur d'équipe, aveugle (TS-1)

Ticket ESC-456, ligne TS-1 de `docs/TEAM-SERVER.md` §16. Choix tranchés par l'utilisateur le 2026-11-14 (§15.2) : un binaire à part (C1-A), MLS (C9-B, maquetté dans `crates/escouade-team-crypto`), le chiffrement de bout en bout comme seul mode (C10-A). Publié avec chaque version d'Escouade depuis la 2.3 (ESC-586, `.github/workflows/release.yml`) : les archives signées pour Linux x64 et arm64 et l'image `ghcr.io/guillaume-gagnaire/escouade/escouade-team-server` (`latest` pour une version stable seulement, `beta` pour une bêta).

**Protocole d'équipe 2** (ESC-859, MT-1 de `docs/TEAM-MULTI.md`) : plusieurs équipes par serveur. Un appareil appartient à un **compte**, et entre dans une ou plusieurs **équipes** par ses **appartenances** ; chaque route d'équipe porte l'équipe dans son chemin (`/v2/teams/{t}/…`). C'est une rupture : un serveur en protocole 2 refuse les clients d'avant (426, « Mets Escouade à jour ») et une base d'avant au démarrage.

**Il s'installe, se prend et se gère depuis Escouade, sans console** : voir « Installer », puis « Gérer le serveur ».

## En bref

- **Aveugle.** Le serveur ne garde que des octets chiffrés et les métadonnées du §3.8. Il n'exécute rien : aucun agent, aucune commande, aucun plugin, aucun harness. Il n'a aucune clé de contenu.
- **Les comptes et leurs appareils** : un compte (un id opaque) tient ses appareils (un id, une clé publique Ed25519, révoqué ou non). **Une équipe** a ses **membres** : une appartenance lie un appareil à une équipe, avec son rôle dans cette équipe (`admin`, `member` ou `service`), et se révoque seule, l'appareil restant à son compte pour ses autres équipes. Un administrateur demande un jeton d'inscription pour chaque nouvel appareil (les invitations de TS-3) ; un nouvel appareil s'inscrit avec et a son compte, un appareil déjà inscrit le présente avec sa session et entre dans l'équipe avec son compte. Un appareil ajouté au compte par un code **attend, sans aucun droit**, que l'appareil qui l'ajoute ait comparé les six mots (ESC-909) ; refusé ou resté trente minutes sans réponse, il est révoqué.
- **L'authentification par défi signé** (§2.6) : le serveur donne un défi, l'appareil le signe, le serveur rend un jeton de session de 15 minutes. Le serveur ne garde pas le défi : il porte son échéance et un MAC, si bien que le demander ne prend la place de personne. **Une session par appareil**, pour toutes ses équipes : l'appartenance à l'équipe du chemin est vérifiée à chaque appel. Aucun mot de passe. Toutes les routes demandent une session, sauf `/healthz`, l'inscription par jeton, les deux temps du défi et les étapes de l'appairage du nouvel appareil.
- **Deux sortes de flux ordonnés** : un par équipe (les messages MLS) et un par projet (les opérations chiffrées de TS-5). Le serveur numérote, garde et diffuse. Pour les commits MLS, le premier d'une époque gagne, comme dans `relay.rs`. Un second pour la même époque est refusé (409 `epoch_taken`), avec les entrées depuis le commit gagnant. La reprise se fait par `?since=n`.
- **Les commits sont aux administrateurs** (SR2-02) : le commit d'un membre dit en clair (`own`) qu'il ne change que ses propres appareils, sinon `403` ; le commit le signe aussi, et seuls les appareils le vérifient. **Une annulation** (genre `void`, d'un appareil administrateur seul, `403` sinon) déclare nul le dernier commit du flux, une fois (`409 void_refused` sinon) : il reste servi tel quel, son époque redevient libre, réservée aux administrateurs jusqu'à leur prochain commit (`409 epoch_reserved` pour un membre). Colonnes `voided` des entrées et `reserved` des équipes et des projets, migrées en SQLite comme en PostgreSQL.
- **Les fichiers chiffrés** (documents, images) : sur le disque ou dans un stockage compatible S3 (MinIO, Garage, AWS), derrière le trait `files::Blobs`. Une taille maximale par fichier, et un quota par équipe qui compte les fichiers et les flux. **Une réserve au-delà du quota** reste aux commits et aux annulations des administrateurs, pour qu'une équipe pleine puisse encore retirer quelqu'un.
- **La diffusion en direct** par WebSocket (`/v2/live`) : **une connexion par appareil**, abonnée à toutes ses équipes ; chaque trame dit son équipe (`team`). Une équipe quittée lui envoie `left` et cesse aussitôt de lui parler.
- **La base** : SQLite en WAL par défaut, PostgreSQL en option, derrière le trait `db::Store`.

## Ce que le serveur voit et garde

C'est la table du §3.8, et rien de plus.

| Où | Ce qui y est | Ce qui n'y est jamais |
| --- | --- | --- |
| `accounts` (protocole 2) | un id opaque, l'heure de création | un nom, une adresse électronique, un mot de passe |
| `teams` | un id opaque (16 octets), l'heure de création, le compte qui l'a créée, le dernier numéro du flux d'équipe, le nombre de commits (l'époque), les octets gardés | un nom |
| `devices` | un id opaque, son compte, la clé publique Ed25519, les heures de création, de révocation et le jour du dernier passage ; pour un appareil ajouté au compte, la fin de son attente et l'empreinte SHA-256 de l'octroi qui l'a fait entrer (ESC-909) | un nom, une adresse, la personne derrière l'appareil |
| `memberships` (protocole 2) | l'équipe, l'appareil, son rôle dans l'équipe (`admin`, `member`, ou `service` pour une machine de l'équipe, OE-1 : sa sorte seule), les heures d'entrée et de révocation ; la vue `members` les joint aux appareils | |
| `tokens` | le **SHA-256** des jetons d'inscription, leur sorte, leur équipe, l'appareil qui les a faits (`created_by`, ajouté aux bases existantes), leur création, leur expiration, leur usage | le jeton lui-même |
| `team_entries`, `project_entries` | le numéro, la sorte (`commit` et son époque, ou `message`), l'appareil auteur, l'heure, **les octets chiffrés** | ce qu'ils disent : un commit MLS part en message privé, une opération est chiffrée par la clé du projet |
| `projects` | un id opaque choisi par le client, son dernier numéro, le nombre de commits de son groupe (son époque), le numéro jusqu'où ses messages sont oubliés (`pruned`) | le nom du projet, ses dépôts |
| `snapshots` | les instantanés de chaque projet (SR2-01 : plusieurs, tant que la rétention court) : leur numéro, l'appareil, l'heure, **les octets chiffrés**, et l'appareil qui l'a dit illisible et quand | l'état du projet |
| `files` | un id opaque choisi par le client, la taille, l'appareil auteur, l'heure, le projet de rattachement (SR2-03) | le nom du fichier, son type, son contenu |
| `project_access` (TS-6) | pour chaque projet : ouvert à toute l'équipe, ou la liste des ids d'appareils qui y ont accès | le membre derrière un appareil, le nom du projet |
| `claims` (TS-6) | la prise de chaque ticket : son **id opaque** (tiré par le client, distinct de l'objet du ticket dans le journal), l'appareil qui le tient, la fin du bail, le jeton, la version, les heures de prise et de dernier renouvellement, l'appareil d'avant | le titre, la clé, la colonne ou l'objet du ticket |
| `team_leases` (OE-2) | le **bail d'équipe** : son nom (`overseer`), l'appareil qui le tient (une machine de l'équipe), la fin du bail, le jeton, les heures de prise et de dernier renouvellement | le nom de la machine, ce que fait l'Overseer, un projet, un contenu |
| `server_roles`, `server_settings` (MT-2) | les rôles du serveur (propriétaire, opérateurs, comptes qui créent des équipes) par compte, avec leur heure ; la politique et les quotas ; la clé publique du propriétaire inscrite qui a servi à la prise ; pour chaque équipe, sa suspension et son quota propre (`teams.suspended_at`, `teams.quota`) | un nom, une adresse, la clé de prise, le code du journal |
| `project_keys` (TS-6) | le compteur des numéros de tickets de chaque projet | le préfixe (`DEM`), chiffré dans le journal |
| les fichiers (disque ou S3) | les octets chiffrés, sous `<équipe>/<fichier>` en hexadécimal | |
| la mémoire du processus | les défis en cours (60 s), le SHA-256 des jetons de session (15 min), les seaux des limites de débit (par adresse IP, par appareil), les comptes de ce qu'une adresse ou un compte a créé dans l'heure ou le jour (MT-9) | |
| le journal (`RUST_LOG`) | la méthode, **le modèle de la route** (`/v2/teams/{team}/projects/{project}/stream`), le statut, la durée | un id d'équipe, de projet, d'appareil ou de fichier, une adresse IP, un jeton, un contenu. Une erreur de la base n'y dit que sa sorte (le code SQLite, le SQLSTATE de PostgreSQL), jamais son texte qui peut citer une valeur ; une erreur de S3, que sa sorte (délai, connexion, envoi, corps) ou le statut rendu, jamais l'URL qui porte l'équipe et le fichier (SR2-10) |
| les métriques (`/metrics`) | des compteurs par méthode (les neuf de HTTP, toute autre sous `other`), modèle de route et statut ; les nombres de comptes, d'équipes, d'appareils, d'appareils révoqués, d'appartenances et d'appartenances révoquées ; les octets écrits ; les connexions en direct | aucun id d'équipe, de projet ni d'appareil |
| `<data>/audit-key` (AU-2) | la graine de la **clé d'audit** du serveur (Ed25519, 32 octets en hexadécimal, droits `0600`), tirée au premier `serve` ; elle ne signe que l'audit | ni la clé d'un appareil, ni une clé de contenu : elle ne déchiffre rien |
| l'audit, quand il est allumé (AU-2) | ses événements (plus bas) : des ids opaques, des heures, des sortes, des numéros d'entrées et l'empreinte SHA-256 de leurs octets chiffrés, l'adresse IP (réglable) ; dans la sortie choisie, et dans `<data>/audit/<sortie>/` le temps qu'elle les prenne | un nom, une clé de ticket, un contenu, un jeton, une clé, ni le hachage d'un jeton |

Les tests le vérifient : `ops::the_metrics_say_no_id` cherche chaque id dans les métriques, `ops::serve_then_a_recovery_token` dans le journal du vrai binaire, et `audit::a_whole_journey_goes_out_in_opaque_ids_without_content_nor_secret` le contenu et les secrets dans tout ce que sort l'audit.

Ce que ça révèle (§3.8) : l'activité (qui écrit quand, sur combien de projets, à quel rythme), la taille des objets, le nombre d'époques. Les adresses IP ne servent qu'aux limites de débit, en mémoire, et à l'audit quand l'équipe l'allume (`--audit-ip`).

## L'isolement entre équipes (protocole 2, MT-1)

- **Chaque route d'équipe porte l'équipe** : `/v2/teams/{t}/…`. L'extracteur `auth::Authed` y vérifie, à chaque appel, une appartenance non révoquée de l'appareil de la session à `{t}`. Hors de l'équipe : **404 `not_found`**, jamais 403, le même que pour une équipe qui n'existe pas (on ne dit pas qu'elle est là). Les routes sans équipe (`/v2/enroll`, `/v2/auth/…`, `/v2/me`, `/v2/live`, `/v2/pair/{slot}…` du nouvel appareil) passent par `auth::Signed` ou par le secret qu'elles portent.
- **Les clés de la base commencent par l'équipe** (`projects`, `project_entries`, `snapshots`, `files`, `project_access`, `claims`, `team_leases`, `project_keys`, `dropped_entries`) : un id de projet ou de fichier d'une équipe, demandé sous une autre, n'y trouve rien.
- **Les fichiers** sous `<équipe>/<fichier>`, et **le quota par équipe** : une équipe pleine n'empêche pas une autre d'écrire.
- **Le direct** : une trame ne part qu'aux appareils membres de son équipe, et celles d'un projet qu'à ceux qui y ont accès.
- **Les limites de débit** par adresse et par appareil, avant l'équipe ; les défis et sessions bornés par appareil et par compte.
- **Une base d'avant** (protocole 1 : des appareils dans une seule équipe) est refusée au démarrage, laissée telle quelle : « base d'une version d'avant : exporte tes équipes, puis repars d'un volume vide ».

`tests/isolation.rs` le prouve sur SQLite puis PostgreSQL : la table des routes y est lue dans `fn router` (une route sans sa ligne, ou une ligne sans sa route, fait échouer le test) ; deux équipes A et B, remplies (flux, projet, instantané, fichiers, prise, bail, créneau d'appairage) ; l'administrateur, un membre et une machine de B essaient chaque route d'équipe sur A, avec les ids de A et avec ceux de B sous A : 404, compté comme un refus d'appartenance, et rien de A ne bouge ; un fichier de A demandé sous B ; le direct de B n'entend rien de A ; `/v2/me` ne dit que les équipes du compte ; B plein, A écrit encore ; un appareil retiré de A et membre de B (A : 404, B : servi, `left` sur le direct) ; une base d'avant refusée.

**Le fuzzing le cherche là où la table ne regarde pas** (la cible `server-isolation`, `src/fuzzing/isolation.rs`, MT-11) : des suites de 64 requêtes au plus, de deux comptes qui ont chacun leur équipe remplie sur le même serveur (un administrateur, un membre, une machine, un nouveau venu de chaque côté, l’octroi d’un appareil en attente, et un expéditeur sans session), sur le vrai routeur en mémoire, SQLite et disque. L'invariant : **aucune réponse à l'un ne porte un octet de l'autre**.

- Dans l'en-tête et le corps de chaque réponse sont cherchés, en clair et en hexadécimal, par moitiés de 8 octets : la marque de 16 octets que porte chaque contenu de l'autre côté, son équipe, ses comptes, ses clés publiques, ses sessions et jetons, l'empreinte de son code, ses récupérations (le jeton du demandeur, son SHA-256), les empreintes des entrées qu'elle signale à l'opérateur, sa déclaration sur le certificat du serveur, et ses ids de projets, fichiers, tickets, appareils et demandes. Un id que l'expéditeur a lui-même envoyé (dans le chemin ou le corps) peut lui revenir ; les autres, jamais.
- Une route de l'équipe de l'autre répond, à l'octet près, comme celle d'une équipe qui n'existe pas.
- **Les routes ouvertes de MT-10**, avec ou sans session. `POST /v2/recovery` répond pour toute équipe comme pour une qui n'existe pas, et `/v2/recovery/state`, sous l'empreinte d'une demande en attente, comme sous une empreinte inconnue. **`GET /v2/passages/{team}` fait exception, par conception** : qui a l'id d'une équipe lit les huit dernières déclarations signées de ses administrateurs (l'id du serveur, l'empreinte de son certificat, la date, la clé publique du signataire, la signature), donc sait qu'elle est là. La cible vérifie que la réponse est ces déclarations et rien d'autre, et qu'une équipe qui n'en a signé aucune répond comme une équipe qui n'existe pas.
- **La gestion du serveur** (`/v2/server/…`), avec des corps que chaque route sait lire : 403 aux deux côtés, 401 sans session, et un refus ne change rien (comptes, équipes, rôles, politique, demandes en attente, dossier des archives). Aucun des deux ne commence donc une sauvegarde ni une restauration, et `restore/apply` ne touche pas la base.
- Aucun 5xx, sauf le 503 `busy` d'une borne atteinte.
- Les limites de débit sont levées par la configuration du banc (`Rates::unpaced`), jamais par une exception pour l'adresse locale.
- Toutes les routes y sont (`the_routes_are_the_router_s` compare sa liste à `fn router`), et les graines de `fuzz/seeds/server-isolation` mènent chacune à son succès (`the_seeds_pass_every_route_a_side_can`), sauf : la gestion du serveur et sa prise (aucun des deux côtés n'en est propriétaire), la signature d'un défi (fausse exprès), et le direct, que `tests/isolation.rs` joue.
- Elle n'a ni PostgreSQL ni S3 : `tests/isolation.rs` joue PostgreSQL.

**La rejouer** (Linux, macOS ou WSL ; `cargo install cargo-fuzz`) :

```sh
cd src-tauri && cargo nextest run -p escouade-team-server --lib fuzzing   # les graines, partout, sans cargo-fuzz
sh scripts/fuzz.sh 600 server-isolation                                    # dix minutes de fuzzing
ESCOUADE_FUZZ_COVER=1 sh scripts/fuzz.sh 600 server-isolation              # et, toutes les 1 000 entrées, ce que chaque route a vu
```

Pour s'assurer qu'elle voit une fuite, en ouvrir une : retirer `team_id = ?1` de la lecture de `project_entries` dans `db/sqlite.rs` la fait échouer dès ses graines. Essayé ainsi le 2026-12-17 avec cinq fuites (un flux de projet, les prises, les fichiers dans un dossier commun, un 403 qui dit que l'équipe existe, un essai d'appairage) : chacune est prise en moins de trois secondes. De même pour quatre fuites sur les routes de MT-10 (les entrées signalées de toutes les équipes, le flux d'équipe rendu par `/v2/passages`, une récupération qui dit l'équipe absente, la gestion du serveur ouverte à tout compte). Les longues passes du 2026-12-17, sans aucun écart : 40 minutes sur 8 processus avant MT-10 (244 000 suites, 6,7 millions de requêtes sur 81 routes), puis 20 minutes sur 8 processus avec ses routes : 112 000 suites, 3,4 millions de requêtes sur les 102 routes, dont 400 000 sur l'équipe de l'autre et 1,2 million avec ses ids, 460 Mo de réponses lues.

**Vu de l'app** : `tests/e2e/team-two-teams.spec.ts` joue trois clients et deux équipes sur un serveur : créer, entrer d'un clic puis par les six mots, rien d'une équipe chez qui n'en est pas (l'écran, ce que dit le serveur, les fichiers du poste), quitter.

## Le propriétaire, les opérateurs, la politique et les quotas (MT-2)

`src/claim.rs` (la prise) et `src/server.rs` (les routes du serveur), d'après `docs/TEAM-MULTI.md` §3.2, §5, §9 et §14.

**La prise d'un serveur neuf, sans console.** Tant qu'il n'a pas de propriétaire, `/.well-known/escouade` dit `claimable: true`, plus `owner` (la ligne publique de la clé attendue) s'il en attend une. Cette réponse ne demande pas de session et ne dit rien des équipes.

| Voie | Configuration | Ce que fait le client |
| --- | --- | --- |
| La clé inscrite | `--owner`, ou `ESCOUADE_OWNER=escouade-owner:ed25519:…` (la clé publique que donne Escouade) | Il demande un défi (`POST /v2/claim/challenge`, 2 min, une fois, 32 au plus en attente). Il signe le message de `escouade_cert::claim::message` : sorte `team`, adresse (le `Host` reçu), id du serveur, défi, empreinte du certificat, clé de l'appareil. Puis `POST /v2/claim` |
| Le code du journal | rien | Le journal écrit au démarrage `Code de prise : XXXX-XXXX-XX · <empreinte courte>`. Le client envoie le code par `POST /v2/claim` : un essai par minute, une pause de 15 min après cinq faux |

- **La clé de prise** (`ESCOUADE_CLAIM_KEY`, 32 octets en hexadécimal ou en base64) : le défi et la réponse de prise portent l'empreinte du certificat propre et son MAC sous cette clé (`escouade_cert::proof::claim_mac`). Le client (`escouade_team::claim`) le vérifie avant d'épingler ou de signer. Le serveur oublie cette clé dès qu'il est pris. Une valeur illisible est ignorée, avec un avertissement.
- **Les refus** :
  - `409 taken` : le serveur est déjà pris ;
  - `409 no_owner_key` : un défi demandé alors que le serveur attend un code ;
  - `400 way` : une voie qui n'est pas celle qu'attend le serveur ;
  - `400 address` : une autre adresse que le `Host` ;
  - `403 challenge` : un défi inconnu, ancien ou déjà servi ;
  - `403 signature` : une autre clé, un autre serveur, la sorte `run`, ou la clé d'un autre appareil ;
  - `403 code` : un code faux ;
  - `429 wait` et `429 paused` : les bornes du code.

  Deux prises à la fois n'en font qu'une (verrou de la table en PostgreSQL).
- **Après la prise**, le poste a un compte et un appareil, en aucune équipe, et il est **propriétaire**. Le code et la clé de prise sont oubliés. La base garde la clé inscrite qui a servi (`server_settings`).
- **La récupération** : un `ESCOUADE_OWNER` changé, puis un redémarrage, rouvrent la prise à la nouvelle clé seule. La prise remplace l'ancien propriétaire, et les opérateurs restent.

**Les routes du serveur** (`/v2/server/…`, avec une session) sont au propriétaire et aux opérateurs seuls. Tout autre compte, l'administrateur d'une équipe compris, reçoit **403 `not_operator`**.

| Route | Ce qu'elle fait |
| --- | --- |
| `GET`, `PUT /v2/server/policy` | La politique : `creators` (`allowed` par défaut, ou `anyone`, M1-C), `signup` (`gesture`, M2-A : un compte ne naît que d'un jeton ou de la prise), `team_bytes` (le quota d'une équipe, par défaut celui de `--team-quota`), `server_bytes` (le plafond de toutes les équipes, 0 = aucun), `max_teams` (0 = aucun), `teams_per_account` (3). En lecture, elle dit aussi les octets gardés et le nombre d'équipes |
| `GET /v2/server/roles` | Les rôles du serveur (propriétaire, opérateurs, comptes qui créent des équipes) et celui de l'appelant |
| `POST /v2/server/operators` | Nommer ou retirer un opérateur, au propriétaire seul (`403 not_owner`) |
| `POST /v2/server/creators` | Nommer ou retirer un compte qui crée des équipes |
| `GET /v2/server/teams` | Les équipes : id, création, compte créateur, comptes, appareils, octets, suspension, quota propre. **Jamais un nom ni un contenu** |
| `POST /v2/server/teams/{t}/suspend`, `…/resume` | Suspendre une équipe : ses appareils reçoivent `403 suspended` partout chez elle, et rien n'est perdu. Reprendre la rouvre |
| `PUT /v2/server/teams/{t}/quota` | Le quota propre d'une équipe (`null` : celui de la politique). Il reste toujours borné par le plafond du serveur (507) |
| `POST /v2/server/teams/{t}/erase` | Effacer une équipe, son id retapé dans `confirm` (`400 confirm` sinon) : ses flux, projets, fichiers (le stockage compris) et appartenances. Les comptes restent. Les appareils en direct reçoivent `revoked` |
| `POST /v2/server/certificate/rotate` | La rotation du certificat propre (`409 no_own_certificate` sans lui) |
| `GET /v2/server/asked` | Ce qui attend l'opérateur : les récupérations et les entrées bloquantes (MT-10) |
| `POST /v2/server/recovery` | Accorder ou refuser une récupération |
| `POST /v2/server/drop-entry` | Retirer l'entrée qu'un administrateur a signalée, son empreinte redonnée, ou la laisser |
| `GET /v2/server/audit-key` | L'émetteur et la clé publique d'audit du serveur |
| `GET /v2/server/config` | Ce qui est en vigueur du déploiement, en lecture seule : écoute, TLS, proxy, base, stockage, sorties de l'audit. Jamais un secret |
| `GET`, `POST /v2/server/update` | La version, la plus récente et la façon de la mettre en place ; l'installer |
| `/v2/server/backup…` | La sauvegarde, par morceaux de 4 Mio. **Au propriétaire seul** (`403 not_owner`) |
| `/v2/server/restore…` | La restauration, sur un serveur sans équipe. **Au propriétaire seul** |

- **Les tables** : `server_roles` (compte, rôle, heure) et `server_settings` (la politique, la clé inscrite). Les colonnes `teams.suspended_at` et `teams.quota` sont ajoutées à une base existante au démarrage, en SQLite comme en PostgreSQL.
- **Créer une équipe** (MT-4) : `POST /v2/teams`, par un appareil en session, ou sans session avec sa clé publique si la politique est `anyone` (son compte naît avec l'équipe). `403 not_allowed`, `teams_per_account` ou `max_teams` sinon ; la règle (`db::may_make_team`) est lue dans la transaction qui crée l'équipe. Le propriétaire et les opérateurs ne sont pas bornés en nombre par compte ; trois créations par jour et par compte valent pour tous (429 `teams_rate`, voir « Ouvert sur Internet »).
- **L'effacer** : `DELETE /v2/teams/{t}`, par un administrateur de l'équipe, le propriétaire ou un opérateur. **La quitter** : `DELETE /v2/teams/{t}/members/me`, tous les appareils du compte à la fois ; `409 last_admin` quand aucun administrateur d'un autre compte ne reste. **Retirer des personnes** : `POST /v2/teams/{t}/members/remove`, par un administrateur (ESC-914).
- **L'audit** : `team.created`, `team.deleted`, `server.claimed` (la voie : `owner_key` ou `claim_code`), `server.policy` (le changement, avec l'id de l'équipe ou du compte visé) et `server.certificate.rotated`. Ces événements ne portent que des ids.

## « Gérer le serveur » : sans la console (MT-10)

Tout ce qui se faisait à la console se fait dans Escouade, Réglages › Serveurs › le serveur › « Gérer le serveur », par le propriétaire et les opérateurs. Les commandes restent, pour qui a la main sur l'hôte.

- **La récupération d'une équipe** (`src/operate.rs`), à la place de `recovery-token` :
  - `POST /v2/recovery` (sans session, au débit de l'appairage) : l'appareil du demandeur tire lui-même le jeton et n'envoie que son SHA-256, avec l'id de l'équipe. La réponse ne dit jamais si le serveur a cette équipe ;
  - l'opérateur voit l'équipe, l'heure et un code de huit caractères, tiré de l'empreinte, que le demandeur voit aussi. Deux demandes en attente n'ont jamais le même code : la seconde n'est pas gardée, et la réponse n'en dit rien ;
  - « Accorder » fait de cette empreinte un jeton de récupération à usage unique. **Personne ne voit le jeton**, pas même le serveur ;
  - `POST /v2/recovery/state` rend la réponse au demandeur : `waiting`, `granted`, `refused`. Une demande vit 7 jours ;
  - l'accord ne donne aucune clé : les 24 mots les donnent.
- **L'entrée bloquante** (`src/operate.rs`), à la place de `drop-entry` : un administrateur de l'équipe la signale (`POST /v2/teams/{t}/blocked` : le flux, le numéro, l'empreinte lue par son appareil). L'opérateur la retire aux mêmes conditions que la commande, avec la même ligne d'audit. Une entrée que personne n'a signalée ne se retire pas par cette route.
- **La clé d'audit** : `GET /v2/teams/{t}/audit-key` la donne à un administrateur de l'équipe, qui l'inscrit au registre depuis Administration › Journal.
- **La mise à jour** (`src/update.rs`) : l'archive de la version est téléchargée avec sa signature, vérifiée par la clé des mises à jour d'Escouade avant que rien ne change. Jamais une version plus ancienne. Puis, selon l'installation :
  - le programme peut écrire dans son dossier : remplacé (l'ancien gardé en `.old`), et le serveur repart dessus ;
  - systemd (`ESCOUADE_TEAM_STAGED_UPDATE=1`, dans l'unité fournie) : l'archive attend dans `<data>/update`, et `escouade-team-server apply-update`, lancé en root avant le démarrage, vérifie de nouveau la signature et l'installe. Une unité d'avant est à remplacer par celle de `deploy/` ;
  - image Docker (`ESCOUADE_TEAM_IMAGE=1`, posé dans l'image) ou Coolify : le serveur ne change rien, Escouade dit où redéployer.
- **La sauvegarde et la restauration** : voir « Les sauvegardes ».
- **Le certificat d'un serveur réinstallé** : `POST /v2/teams/{t}/stream` vers le flux du certificat, écrit par un administrateur seul ; `GET /v2/passages/{team}` (sans session) rend les huit dernières, signées par leurs appareils. Une déclaration fait 4 Kio au plus (413 `too_large` ; une vraie en fait moins de 500 octets), et la route ne lit que ces huit-là, quelle que soit la longueur du flux. Le serveur ne peut pas en fabriquer une : voir « La rotation ».

## L'audit vers un SIEM (AU-2)

Le serveur émet seul son audit (la source S1 de `docs/TEAM-AUDIT.md`, §3.1), par la crate `escouade-audit` : le modèle `escouade.audit/v1`, signé et chaîné. **Éteint par défaut** ; une option de `serve` l'allume :

| Option | Variable | Ce qu'elle fait |
| --- | --- | --- |
| `--audit-file <chemin>` | `ESCOUADE_TEAM_AUDIT_FILE` | JSON lines dans `<dossier>/<nom>.jsonl` (`.jsonl` ajouté s'il manque), tourné à 100 Mio et chaque jour (UTC) en `<nom>-<jour>.<n>.jsonl` : un agent de SIEM suit `<nom>*.jsonl` |
| `--audit-stdout` | `ESCOUADE_TEAM_AUDIT_STDOUT=1` | JSON lines sur la sortie standard (Docker, journald) ; le journal du serveur passe alors sur la sortie d'erreur |
| `--audit-syslog tls://hôte:port` | `ESCOUADE_TEAM_AUDIT_SYSLOG` | syslog RFC 5424 sur TLS (RFC 5425), ou `tcp://` ; jamais UDP |
| `--audit-syslog-ca <pem>` | `ESCOUADE_TEAM_AUDIT_SYSLOG_CA` | les certificats auxquels se fie le TLS de syslog (ceux du système sans elle) |
| `--audit-cef` | `ESCOUADE_TEAM_AUDIT_CEF=1` | le message de syslog en CEF plutôt qu'en JSON (la signature n'y passe pas : on vérifie le fichier ou le JSON de syslog) |
| `--audit-ip=full\|truncated\|off` | `ESCOUADE_TEAM_AUDIT_IP` | l'adresse IP en entier (par défaut, A6-A), coupée à son /24 (IPv4) ou son /48 (IPv6), ou retirée |

Les sorties se cumulent. Chacune a son **tampon** sur le disque (`<data>/audit/file`, `stdout`, `syslog`) : un événement y est écrit avant de partir ; une sortie qui ne répond pas (syslog coupé) est réessayée (1 s, puis le double, une minute au plus), ses événements attendent 7 jours ou 1 Gio, puis les plus vieux tombent et `audit.dropped` le dit dans chaque sortie. À l'arrêt (`Ctrl-C`, `SIGTERM`), ce qui attend part ; au redémarrage, la chaîne reprend où elle s'était arrêtée, sans trou ni doublon. Une route ne l'attend jamais : un fil à part scelle et écrit.

**La clé d'audit** : tirée au premier `serve` (ou par `audit-key` sur un dossier qui n'en a pas), gardée dans `<data>/audit-key`, même avec PostgreSQL et S3 (gardez `--data`). `escouade-team-server audit-key` affiche l'id de l'émetteur (`server-` et 16 chiffres hexadécimaux), sa clé publique (`ed25519:…`) et le fichier que lit `escouade-audit verify --keys` ; un administrateur l'inscrit au journal des membres (« la clé d'audit du serveur », AU-5), depuis Administration › Journal, sans la recopier (MT-10). Elle ne sert qu'à signer l'audit : la perdre ne coupe rien, une nouvelle est tirée, et le SIEM voit un nouvel émetteur.

**Une chaîne pour tout le serveur** : chaque événement dit son équipe (son id en hexadécimal) ; `server` quand le serveur n'en connaît aucune (une adresse au-delà de sa limite, un client trop vieux, un appareil inconnu qui se connecte).

**Ce qu'il émet** (en ids opaques, en hexadécimal : appareils, équipes, projets, tickets) :

| Route | Événements |
| --- | --- |
| `POST /v2/enroll` | `device.enrolled` (la sorte du jeton : `invitation`, `recovery`) ; `recovery.used` pour le jeton de `recovery-token` ; `invitation.reused` pour un jeton servi une seconde fois, sous un id opaque (`t-` et 32 chiffres d'un SHA-256 de son hachage), jamais le jeton ni son hachage |
| `/v2/auth/challenge`, `/v2/auth/session` | `session.opened` **une fois par appareil et par adresse, puis une fois par jour** (jamais à chaque renouvellement de 15 min) ; `session.refused` (`unknown`, `revoked`, `bad_signature`), une fois par minute pour un appareil, une cause et une adresse |
| `POST /v2/teams/{t}/devices/{id}/revoke`, `…/role`, `POST /v2/teams/{t}/members/remove` | `device.revoked`, un par appareil sorti ; `role.changed` (le rôle sur le serveur, de l'appareil : l'ancien et le nouveau) |
| `POST /v2/teams/{t}/stream`, `/v2/teams/{t}/projects/{id}/stream` | `stream.written` avec son **ancre** : le flux (`team`, un flux propre de l'équipe par son nom, `escouade.setting`, ou l'id du projet), le numéro de l'entrée, son époque (celle d'un commit, ou celle où en est le flux pour un message) et `ct`, le SHA-256 de ses octets chiffrés. Pour chaque entrée du flux de l'équipe et de ses flux propres (sauf les totaux des coûts), et pour les commits d'un projet ; jamais ses opérations (le travail de chacun, §6.2) ; `claim.fenced` pour une écriture sous un jeton de prise dépassé |
| `PUT /v2/teams/{t}/projects/{id}/access` | `project.access.changed` (ouvert à l'équipe, ou ses appareils, par 32 au plus) |
| `/v2/teams/{t}/projects/{id}/claims/{ticket}…` | `claim.taken`, `claim.released`, `claim.expired` (le bail d'un autre fini, à la reprise), `handoff.offered`, `handoff.taken`, `handoff.withdrawn` ; **jamais les renouvellements** |
| avant toute route | `rate.limited` (une adresse ou un appareil, une fois par minute avec le nombre de refus depuis), `client.too_old` (une fois par heure pour une adresse et une version), `server.too_old` (un client qui ne parle plus le protocole du serveur, une fois par heure pour une adresse et son plus ancien protocole, ESC-856), `request.too_large` (un corps refusé pour sa taille, et la taille la plus grande de la route) |

Les fichiers et les instantanés n'émettent rien : leurs octets sont le contenu des projets. Le serveur ne sait ni qui, ni quel projet, ni ce que fait un commit : la machine d'audit (AU-5) le nommera, par la même ancre.

```sh
escouade-team-server serve --data /var/lib/escouade-team-server --audit-file /var/log/escouade/audit.jsonl
escouade-team-server audit-key --data /var/lib/escouade-team-server | tail -1 > keys.json
escouade-audit verify --keys keys.json /var/log/escouade/audit*.jsonl
```

## Le protocole (protocole 2)

- **CBOR** (RFC 8949) dans les deux sens, `Content-Type: application/cbor`. Les objets chiffrés y voyagent en chaînes d'octets, jamais en base64. Un fichier voyage en `application/octet-stream`, brut. Les corps sont dans `api::wire`.
- **La poignée de main des protocoles** (ESC-856, `docs/TEAM-SERVER.md` §14.1, `transport/handshake.rs`) : chaque requête de `/v2` dit `Escouade-Protocol: <n>`, le protocole dans lequel elle est parlée, et `Escouade-Protocol-Min: <m>`, le plus ancien serveur que son client parle (absent : `n` seul, comme les clients d'avant). Le serveur a `PROTOCOL` et `MIN_CLIENT_PROTOCOL` (`lib.rs`), et prend un client dès que leurs plages se rencontrent, quelles que soient leurs versions d'Escouade :
  - `n` plus ancien que `MIN_CLIENT_PROTOCOL`, ou pas d'en-tête : 426 `client_too_old`, « Mets Escouade à jour » (`client.too_old` dans l'audit) ;
  - `m` plus récent que `PROTOCOL` : 400 `server_too_old`, son administrateur le met à jour (`server.too_old` dans l'audit) ;
  - `n` plus récent que `PROTOCOL`, `m` pas : 400 `protocol_too_new`, avant toute route ; le client la renvoie dans le protocole du serveur ;
  - sinon, servie, et la route sait dans quel protocole (`handshake::Spoken`).
  Chaque réponse, un refus aussi, dit `Escouade-Protocol` (le protocole du serveur) et `Escouade-Protocol-Min` (son `MIN_CLIENT_PROTOCOL`). Le contrôle passe avant les routes ; l'authentification et les droits n'en changent pas.
- **Une route que le serveur n'a pas** sous `/v2` (celle d'un serveur plus récent) : 404 `unknown_route`, avec les en-têtes du protocole. **Une route de `/v1`** (un client du protocole 1) : 426 `client_too_old`, « Mets Escouade à jour ». Le client en fait « non servi ». Un serveur d'avant ESC-856 y répondait `not_found` sans `Escouade-Protocol` ; le client le lit aussi.
- **Quand le numéro monte** : un ajout (une route, un champ ou un argument optionnel, un événement du direct, un code) le laisse ; ce qui casse (retirer, renommer, changer de type, rendre obligatoire) le fait monter, et `MIN_CLIENT_PROTOCOL` quand le serveur ne sert plus le protocole d'avant. `crates/escouade-team/tests/protocol.rs` fige la forme (`protocol 2`, les routes de `/v2`) et vérifie que le client dit les mêmes numéros. Le protocole 2 est une rupture (ESC-859) : `PROTOCOL = 2` et `MIN_CLIENT_PROTOCOL = 2`.
- **Un refus** est un corps CBOR `{error, message, detail?}`, avec un `error` stable pour le client.
- **Le défi signé** : l'appareil signe `"escouade-team-server/auth/v1\0" ‖ id (16 octets) ‖ défi (32 octets)` avec sa clé Ed25519 (vérification stricte). Un défi sert une fois, pendant 60 s.

| Route | Session | Rôle |
| --- | --- | --- |
| `GET /healthz` | non | `ok`, si la base répond |
| `POST /v2/enroll` `{token, public_key}` | non, ou celle de l'appareil | inscrit un appareil dans l'équipe du jeton (à usage unique) : sans session, un nouvel appareil et son compte ; avec la session d'un appareil déjà inscrit (sa clé à lui, sinon 400 `bad_key`), cet appareil entre dans l'équipe, son compte gardé. La réponse dit l'équipe, l'appareil, son rôle et son compte. Un jeton déjà servi est refusé en 409 `token_used` (« invitation déjà utilisée »), et ce second usage est noté pour les administrateurs |
| `POST /v2/auth/challenge` `{device}` | non | un défi (60 s, une fois), pour un appareil connu et non révoqué ; il ne vaut que pour cet appareil |
| `POST /v2/auth/session` `{device, challenge, signature}` | non | un jeton de session (`Authorization: Bearer …`), pour l'appareil et toutes ses équipes |
| `GET /v2/me` | oui | le compte de l'appareil, ses appareils (id, clé publique, révoqué, dernier passage) et ses équipes avec son rôle dans chacune (les appartenances non révoquées de cet appareil), et ses demandes d'entrée (`requests` : équipe, id, heure, `waiting`, `accepted`, `refused` ou `gone`), celles répondues gardées sept jours (MT-6) |
| `POST /v2/accounts` `{public_key, lookup}` | non | **l'inscription** d'un nouveau venu (MT-6, M2-A) : un compte et son premier appareil, seulement avec l'empreinte de recherche d'un code en vigueur (404 sinon, la même réponse que `GET /v2/codes`) ; débit de l'appairage par adresse, et cinq comptes par heure et par adresse (429 `accounts_rate`, MT-9) ; journal `account.created` |
| `GET /v2/teams/{t}/devices` | oui | les appareils de l’équipe : id, clé publique, rôle, révoqué, en ligne, et le jour de leur dernier passage (`seen`, minuit UTC de leur dernière session ouverte, jamais l’heure ; TU-2). À un administrateur, pour un appareil encore dans l’équipe, son entrée (`entry`, ESC-917) : l’époque et l’heure, depuis combien de temps, l’appareil dont il a pris l’invitation ou le compte (`by`), s’il est venu récupérer l’équipe (`recovery`), s’il attend son admission (`waits`) |
| `POST /v2/teams/{t}/devices/enrollments` `{expires_in?, token_hash?, device?}` | administrateur | un jeton d'inscription pour un appareil de plus (24 h par défaut, 7 jours au plus). Avec `token_hash`, le serveur enregistre le SHA-256 d'un jeton que l'administrateur a fait lui-même (celui d'une invitation, dérivé du secret après le `#`, TS-3) et ne rend que sa durée ; `device` dit de quel membre est l'invitation : 409 `asker_gone` s'il n'est plus de l'équipe, et elle s'éteint avec sa place (ESC-914) |
| `GET /v2/teams/{t}/devices/enrollments` | administrateur | les jetons de l'équipe qui peuvent encore servir : leur SHA-256, l'appareil qui les a faits (absent pour un jeton d'avant cette version), leur création, leur expiration ; jamais un jeton de récupération |
| `DELETE /v2/teams/{t}/devices/enrollments/{sha256}` | administrateur | annule un de ces jetons, qui que soit l'administrateur qui l'a fait (204 ; 404 s'il n'y en a pas) |
| `GET /v2/teams/{t}/devices/enrollments/alerts` | administrateur | les jetons de l'équipe servis une seconde fois : leur SHA-256, quand ils ont servi, quand ils ont resservi |
| `POST /v2/teams/{t}/devices/{id}/role` `{role}` | administrateur | le rôle d'un appareil sur le serveur, tenu au pas du registre par les appareils des administrateurs ; le dernier administrateur ne devient jamais membre (409 `last_admin`) |
| `POST /v2/teams/{t}/devices/{id}/revoke` | administrateur, ou l'appareil lui-même | retire l'appareil de l'équipe (son appartenance) : l'équipe lui répond 404 dès l'appel suivant, son direct reçoit `left` pour elle ; sa session et ses autres équipes restent. L'appareil révoqué reste listé (l'histoire de l'équipe) mais ne compte plus dans ses 500 (SR2-12). Le dernier administrateur non révoqué ne l'est jamais, par lui-même ou un autre (409 `last_admin`, « a team keeps one administrator on the server at least », SR2-13) : on en nomme un autre d'abord. Avec `?epoch=…&since=…`, d'un administrateur : cette entrée-là de l'appareil seulement (ESC-917), 409 `entered_again` s'il est revenu depuis |
| `POST /v2/teams/{t}/members/remove` `{devices}` | administrateur | sort de l'équipe les comptes de ces appareils, en une transaction (ESC-914) : tous leurs appareils (en attente compris), leurs invitations ouvertes et leur place dans les projets gardés à quelques membres ; leurs autres équipes restent. Rend `{removed, invited}` : les appareils sortis, et ceux encore là qu'une de leurs invitations a fait venir. Refait, il répond de même et ne change rien ; un appareil inconnu est passé. 400 `self` pour son propre compte ; 403 à qui n'est plus administrateur : de deux qui se retirent en même temps, un reste |
| `POST /v2/teams/{t}/stream` `{kind, epoch?, payload}` | oui | ajoute au flux d'équipe ; un `commit` doit être pour l'époque suivante |
| `GET /v2/teams/{t}/stream?since=n&limit=m` | oui | les entrées après `n`, une page au plus (`more` dit s'il en reste) |
| `POST`, `GET /v2/teams/{t}/projects/{id}/stream` | accès au projet (TS-6) | de même pour un projet : ses opérations (`message`) et les commits du groupe MLS d'un projet gardé à quelques membres (`commit`, le premier d'une époque gagne, TS-5). La lecture dit `snapshot: n` quand le dernier instantané va au-delà de `since` |
| `PUT /v2/teams/{t}/projects/{id}/snapshot` `{upto, payload}` | accès au projet | garde l'instantané chiffré d'un projet (TS-5) à côté des précédents ; ses octets comptent dans le quota. **Rien n'est oublié à sa pose** (SR2-01) : les messages jusqu'à `upto` restent 30 jours (`snapshot_retention`), puis le balayage les oublie (les commits restent, et les instantanés d'avant), seulement si aucun appareil ne l'a dit illisible. Refusé en 409 `snapshot_refused` s'il n'est pas après le dernier ou va au-delà du flux, et en 403 sur les flux de l'équipe (`TEAM_STREAMS` : liste des projets, réglages, propositions, coûts, store privé, coupe-circuit, audit des postes, fil de l'Overseer d'équipe), pour tous |
| `GET /v2/teams/{t}/projects/{id}/snapshot?before=n` | accès au projet | le dernier instantané (`upto`, l'appareil, l'heure, les octets), ou le dernier avant `n` ; 404 s'il n'y en a pas. La lecture du flux dit aussi `latest: n`, le dernier instantané quel que soit `since` |
| `POST /v2/teams/{t}/projects/{id}/snapshot/unreadable` `{upto}` | accès au projet | un appareil dit l'instantané `upto` illisible (SR2-01) : ses messages ne sont plus oubliés tant qu'il est là, et les administrateurs le lisent ; 404 sans cet instantané |
| `DELETE /v2/teams/{t}/projects/{id}/snapshot?upto=n` | administrateur | retire un instantané : celui d'avant et le journal reprennent sa place, ses octets reviennent au quota ; 404 sans lui, 409 `snapshot_refused` pour celui où le flux est élagué (ses messages sont partis) |
| `GET /v2/teams/{t}/snapshots/unreadable` | administrateur | les instantanés de l'équipe dits illisibles : le projet, le numéro, l'appareil qui l'a posé et quand, le premier appareil qui l'a signalé et quand |
| `GET /v2/teams/{t}/dropped` | oui | les entrées que l'opérateur a retirées des flux de l'équipe (`drop-entry`) : le flux (celles d'un projet aux seuls appareils qui y ont accès), le numéro, le genre et l'époque, l'appareil qui l'avait écrite et quand, son empreinte, quand elle a été retirée ; jamais son contenu ni qui l'a retirée |
| `GET`, `PUT /v2/teams/{t}/projects/{id}/access` `{everyone, devices}` | oui ; changer l'accès d'un projet existant : administrateur | qui a accès au projet (TS-6). Un projet inconnu est ouvert à l'équipe, et sa première écriture le rend tel ; ensuite seul un administrateur le change (403 `not_admin`). Chaque appareil listé est de l'équipe, une fois (400 `duplicate_device`, SR2-04) ; les octets de la liste comptent dans le quota |
| `POST /v2/teams/{t}/projects/{id}/claims/{ticket}` `{expected?}` | accès au projet | prend un ticket en une transaction (§4.2) : bail de 10 min (`claim_lease`), nouveau jeton. Refusé en 409 `taken` (un autre appareil le tient, la prise en détail) ou `stale_version` (sa version a changé depuis `expected`). Un détenteur révoqué ou sorti du projet ne tient plus rien. Chaque nouvelle prise compte 128 octets dans le quota (SR2-04 ; 507 `quota` au-delà) |
| `POST /v2/teams/{t}/projects/{id}/claims/{ticket}/renew`, `…/release` `{token}` | accès au projet | renouvelle le bail (aussi une fois fini, tant que personne n'a repris), ou le rend ; 409 `claim_lost` si le jeton n'est plus le sien |
| `GET /v2/teams/{t}/projects/{id}/claims` | accès au projet | les prises du projet, l'heure du serveur et la durée du bail |
| `POST /v2/teams/{t}/leases/{nom}` | une machine de l'équipe (`service`) | prend le bail d'équipe `{nom}` (OE-2 : `overseer`, l'Overseer d'équipe) en une transaction : bail de 10 min (`team_lease`), un jeton plus grand à chaque prise (une seconde prise de la même machine retire l'ancien). Refusé en 409 `taken`, le bail en détail (qui le tient, depuis quand, jusqu'à quand), tant qu'une autre machine le tient ; un détenteur révoqué ne tient plus rien. 403 pour l'appareil d'une personne, administrateur compris ; 400 `bad_name` hors de `a-z0-9._-` (64 caractères au plus) |
| `POST /v2/teams/{t}/leases/{nom}/renew`, `…/release` `{token}` | une machine de l'équipe | renouvelle le bail (toutes les 3 min ; aussi une fois fini, tant qu'aucune autre ne l'a pris), ou le rend ; 409 `lease_lost` sous un jeton dépassé ou celui d'une autre |
| `GET /v2/teams/{t}/leases/{nom}` | une machine de l'équipe | le bail tel qu'il est (libre s'il n'a jamais été pris), l'heure du serveur et la durée du bail |
| `lease: {name, token}` sur `POST /v2/teams/{t}/stream` ou `/v2/teams/{t}/projects/{id}/stream` | l'appareil qui tient le bail | une écriture qui se dit de l'Overseer d'équipe (une entrée du fil, une proposition, un ticket créé : OE-4) porte le jeton du bail ; vérifié dans la transaction de l'ajout, elle est refusée en 409 `stale_token` (le bail en détail) quand le jeton n'est plus le courant, n'est pas celui de cet appareil ou que le bail est fini : une machine revenue d'une coupure ne parle plus au nom de l'Overseer |
| `POST /v2/teams/{t}/projects/{id}/keys` | accès au projet | le numéro suivant des tickets du projet (1, 2, 3…, jamais deux fois) |
| `PUT /v2/teams/{t}/projects/{id}/files/{file}` | accès au projet | un fichier chiffré rattaché au projet (SR2-03), écrit une fois (409 s'il existe). Un fichier de l'équipe se rattache à l'un de ses flux (`TEAM_STREAMS`, ouverts à tous ses appareils) |
| `GET /v2/teams/{t}/projects/{id}/files/{file}` | accès au projet | le fichier ; 404 s'il est rattaché à un autre projet. Un fichier rattaché à rien n'est servi qu'à son auteur et aux administrateurs, et cette lecture le rattache au projet nommé ; 404 pour les autres |
| `DELETE /v2/teams/{t}/projects/{id}/files/{file}` | l'appareil auteur ou un administrateur | efface le fichier ; 403 pour un autre membre qui le voit, 404 pour qui ne le voit pas |
| `PUT`, `GET`, `DELETE /v2/teams/{t}/files/{file}` | comme ci-dessus | la route sans projet : un fichier posé là n'est rattaché à rien (son auteur et les administrateurs seuls) ; un fichier rattaché se lit selon les droits de son projet |
| `GET /v2/teams/{t}/files/usage` | oui | les octets gardés (réserve comprise : ils peuvent dépasser le quota), le quota de l'équipe, les tailles maximales |
| `POST /v2/teams/{t}/pair` `{message}` | membre | ouvre un créneau d'appairage (TS-3) avec le premier message du PAKE : ses cinq caractères, la tête du code court de 10 ; 10 minutes |
| `GET /v2/pair/{slot}` | non | le premier message, pour le nouvel appareil ; débit à lui par adresse |
| `POST /v2/pair/{slot}/try` `{message, confirm}` | non | l'unique essai du nouvel appareil, qui rend `{token}` (128 bits) ; un second est refusé en 409 `pair_tried` ; débit à lui par adresse |
| `GET /v2/teams/{t}/pair/{slot}/try` | l'appareil du créneau | l'essai, 204 tant qu'il n'y en a pas |
| `POST /v2/teams/{t}/pair/{slot}/answer` `{sealed}`, `DELETE /v2/teams/{t}/pair/{slot}` | l'appareil du créneau | la réponse scellée sous la clé du PAKE, ou la fermeture sur un mauvais code |
| `POST /v2/pair/{slot}/take` `{token}` | non, le jeton de l'essai | la réponse, prise une fois (le créneau part avec) ; 204 tant qu'il n'y en a pas, 403 sous un autre jeton, 404 `pair_gone` quand il est fermé |
| `PUT /v2/teams/{t}/code` `{lookup, card, expires?, role}` | administrateur | pose ou remplace la carte du code d'équipe (MT-5) sous son empreinte de recherche (16 octets), seule chose que le serveur voit du code ; carte scellée de 8 Kio au plus (413), comptée dans le quota de l'équipe avec son empreinte (507 `quota`), rôle `admin` ou `member` (400 `bad_role`), expiration à venir (400 `expired`), empreinte déjà prise par une autre équipe (409 `exists`). Rend `{replaced}` ; journal `code.set` |
| `DELETE /v2/teams/{t}/code` | administrateur | « Désactiver » : la carte part (204, 404 sans elle) ; journal `code.removed` |
| `GET /v2/codes/{lookup}` | non (une session est acceptée) | la carte scellée sous cette empreinte, l'équipe et l'expiration ; un code inconnu, remplacé, désactivé, expiré ou malformé reçoit le même 404. Débit de l'appairage par adresse. Le flux `escouade/arrival` de l'équipe (le code gardé, la clé des demandes, « Vérifier chaque arrivée ») n'est écrit que par un administrateur (403 pour un autre) |
| `GET /join/{id}` | non | la page d'un lien d'invitation de l'ancienne forme (`https://<serveur>/join/<id>#…`) ouvert dans un navigateur : un texte fixe qui dit d'en demander un neuf. Aucun script (CSP `script-src 'none'`), aucune ressource d'ailleurs, rien du lien lu : le secret d'une invitation ne passe jamais par une page du serveur (SR2-08) ; les liens sont maintenant `escouade://team/join/<serveur>/<id>#…` |
| `POST /v2/teams/{t}/requests` `{id, lookup, gen, key_package, intro, mac}` | oui, hors de l'équipe | **la demande d'entrée** par le code (MT-6) : 404 si l'empreinte n'est pas celle du code en vigueur de `{t}`, 409 `in_team` pour un compte déjà dedans, 403 `blocked` pour un compte bloqué. Une demande par compte et par équipe (la nouvelle remplace celle qui attendait), sept jours au plus, 16 Kio au plus, comptée dans le quota de l'équipe. Bornées (MT-9) : 429 `requests_rate`, `requests_waiting` ou `team_requests_full`. Le serveur ne vérifie ni le MAC ni le KeyPackage et ne lit pas la présentation : il n'en a pas les clés |
| `DELETE /v2/teams/{t}/requests/{r}` | l'appareil qui a demandé | « Annuler la demande » |
| `GET /v2/teams/{t}/requests` | administrateur | les demandes qui attendent, telles que reçues, et `known` (le compte est déjà dans une équipe de ce serveur, sans dire laquelle) |
| `POST /v2/teams/{t}/requests/{r}/accept` `{epoch, commit, welcome, role}` | administrateur | **l'entrée, en une transaction** : le commit `Add`, le `Welcome` et l'appartenance, ou rien (une époque prise, 409 `epoch_taken` ; une demande qui n'attend plus, 409 `no_request` ; qui n'est plus administrateur, 403 `not_admin`, relu dans la même transaction, ESC-917) |
| `POST /v2/teams/{t}/requests/{r}/refuse` `{block?, mac_failed?}` | administrateur | refuse ; `block` : ce compte ne demande plus à cette équipe ; `mac_failed` : l'appareil de l'administrateur l'a écartée sans la montrer, elle ne prouve pas le code (journal `join.mac_failed`) |
| `GET /v2/live` (WebSocket) | oui | une connexion par appareil, pour toutes ses équipes : des trames CBOR `{stream: "team" \| "project" \| "claim" \| "request" \| "lagged" \| "left", team, project?, entry?, claim?}`, `team` l'équipe de la trame ; celles d'un projet (ses entrées, ses prises) ne vont qu'aux appareils qui y ont accès ; `left` quand l'appareil est retiré d'une équipe (qui ne lui parle plus) ; une équipe rejointe s'y ajoute ; fermée en 4001 à la fin de la session (4003 restera la révocation d'un appareil de son compte, MT-2) |

**Le jeton de prise** (TS-6) : une entrée d'un projet peut porter `fence: {ticket, token}` ; le serveur la refuse en 409 `stale_token` (la prise en détail) si ce jeton n'est plus celui de la prise ou si l'appareil n'est plus son détenteur, dans la même transaction que l'ajout. Le serveur ne sait pas ce que fait l'entrée : seulement qu'elle vient du preneur.

Les ids passent en hexadécimal dans les chemins (32 chiffres), en octets dans les corps.

`escouade-team-server recovery-token --team <id>` affiche un jeton à usage unique (7 jours au plus) qui inscrit un appareil dans une équipe existante comme administrateur du serveur : pour le détenteur de la clé de secours, le jour où tous les administrateurs ont perdu leurs appareils (§3.5). Il ne donne aucune clé : les 24 mots les donnent.

### Dégeler une équipe ou un projet : `drop-entry` (SR2-02)

Le serveur garde le premier commit d'une époque sans pouvoir le lire, puis refuse tout autre commit de cette époque. Un commit que les appareils ne peuvent pas lire (des octets quelconques d'un membre, ou un commit contraire aux règles de l'équipe) ne gèle plus l'équipe : les appareils le passent et un administrateur l'annule (ESC-635, ci-dessus). Quand aucun administrateur ne le peut (le groupe d'un projet qui n'en a plus), l'opérateur du serveur le retire, sans toucher à la base à la main ; il ne retire ni une annulation, ni le commit qu'elle a déclaré nul :

```sh
escouade-team-server drop-entry --team <id> --stream team --seq <n>          # le flux de l'équipe
escouade-team-server drop-entry --team <id> --project <id> --seq <n>         # le flux d'un projet
escouade-team-server drop-entry --team <id> --stream escouade/setting --seq <n>   # un flux propre à l'équipe
escouade-team-server drop-entry --team <id> --list                           # l'audit de ce qui a été retiré
```

- **Elle montre l'entrée** (genre, époque, appareil qui l'a écrite, date, taille, empreinte SHA-256) **et demande `yes`** ; `--yes` s'en passe. Sans l'id de l'équipe, elle ne fait rien : elle ne devine jamais l'équipe.
- **Un commit doit être le dernier de son flux** : son époque redevient libre, et le prochain commit (celui de l'administrateur) la prend. Un commit que d'autres suivent est refusé : retirer les plus récents d'abord.
- **L'audit** : une ligne dans la table `dropped_entries` de la base, dans la même transaction que le retrait : l'équipe, le flux, le numéro, le genre et l'époque, l'appareil qui l'avait écrite, sa taille, son empreinte, qui (`--by`, ou le nom du compte) et quand. Jamais ses octets. Le journal du serveur n'en dit qu'une ligne sans identifiant. `--list` relit l'audit d'une équipe.
- **Le flux garde sa numérotation** : le trou se voit. Les appareils lisent la liste `GET /v2/teams/{t}/dropped` : un trou que l'opérateur a fait n'est pas un retour en arrière, même quand l'entrée retirée était la dernière qu'un appareil avait lue (son empreinte doit être celle qu'il en a gardée). Les administrateurs le voient dans la carte de l'équipe (« Entrées retirées par l'opérateur du serveur », 30 jours).
- **Ce qu'elle ne permet pas** : lire une entrée ou la rendre (le serveur n'a que des octets chiffrés), ni retirer une entrée en silence (les appareils la voient, les administrateurs sont prévenus). Ne retire **que l'entrée qui bloque** : un commit valide que des appareils ont lu, retiré puis remplacé, est une fourche à leurs yeux ; une opération valide d'un projet retirée casse la chaîne de son appareil, et ses opérations suivantes sont refusées ; une entrée signée d'un administrateur (liste des projets, réglages imposés, store privé) retirée disparaît pour tous.
- Elle ouvre la base comme `serve` (mêmes options) et peut tourner pendant qu'il sert : SQLite attend son verrou, PostgreSQL verrouille la ligne de l'équipe.

Le relais d'appairage (`pair.rs`) est en mémoire, comme les sessions : un créneau prend un seul essai, et ne porte que les messages du PAKE et une réponse scellée, qui ne permettent pas d'essayer des codes hors ligne.

## Les défenses (§2.3)

- **Aucune route sans session**, hors `/healthz`, l'inscription, le défi, et pour le nouveau venu la carte d'un code (son empreinte de 80 bits en est la preuve) et la création de son compte.
- **Une machine de l'équipe** (rôle `service`, OE-1) n'a aucune route d'administrateur (jetons, rôles, révocation d'un autre, alertes des seconds usages et des entrées retirées) et n'écrit dans aucun flux propre de l'équipe (`api::SERVICE_DENIED_STREAMS` : liste des projets, réglages, propositions, clé des coûts, store privé, coupe-circuit ; elle garde les totaux des coûts) : 403. Son rôle ne passe à rien d'autre (409 `service_stays`). Les postes refusent de même ce qu'elle signerait hors de son rôle : le serveur ne fait que doubler la défense.
- **L'audit des postes** (AU-3, `escouade_team::audit`) : deux flux propres de l'équipe. `escouade/audit/k`, la clé d'audit des postes et ses enveloppes, n'est écrit que par un administrateur ou une machine de l'équipe (403 pour un membre). `escouade/audit/f` (le flux `escouade/audit` de la conception), où chaque appareil dépose les faits de son poste scellés pour la clé d'audit, n'est lu que par un administrateur ou une machine (`api::reads`) : un membre n'en lit rien, ses propres faits compris, ni par le flux (403), ni par le direct (ses trames ne lui sont pas envoyées), ni par un fichier ; aucun fichier ne se rattache à ces deux flux (403). Le serveur n'en voit qu'une taille, un appareil et une heure ; l'audit du serveur dit leurs entrées (`stream.written`, flux `escouade.audit.k` et `escouade.audit.f`), dont la machine d'audit répète l'ancre. Les tests : `tests/stations.rs`, sur SQLite puis PostgreSQL.
- **Une limite de débit par adresse et par appareil** (seaux à jetons ; 30 requêtes/s et 120 d'un coup par adresse, 20/s et 80 par appareil, et pour les étapes de l'appairage sans session une toutes les 5 s, 10 d'un coup, par adresse). Une adresse IPv6 compte par son /64. Au-delà : 429 et `Retry-After`.
- **Les gestes d'un nouveau venu bornés** (MT-9) : voir « Ouvert sur Internet », juste après.
- **Les défis et les sessions bornés par appareil et par équipe** (SR2-06) : un défi n'est pas gardé tant qu'il n'est pas signé. Il porte son échéance, un aléa et leur HMAC-SHA-256 avec l'id de l'appareil, sous une clé tirée au démarrage. Seuls ceux qui ont servi sont retenus, jusqu'à leur échéance, 128 au plus par appareil : passé cette borne, cet appareil seul attend (503 `busy`). Huit sessions ouvertes par appareil, 100 000 en tout. Un appareil se connecte donc quoi que d'autres demandent.
- **La réserve des administrateurs** (`config::commit_reserve`) : un vingtième du quota, 16 Mio au moins, au-delà du quota de l'équipe et du plafond du serveur. Elle ne sert qu'aux commits et aux annulations d'un administrateur, dans le flux de l'équipe et ceux des projets ; un message, un fichier, un instantané ou le commit d'un membre reste refusé (507 `quota`). Sans elle, une équipe pleine ne pourrait plus retirer quelqu'un du groupe.
- **Les jetons d'inscription suivent leur auteur** : un administrateur révoqué, redevenu membre, parti, ou dont l'appareil quitte le compte, n'a plus de jeton qui serve, dans la même transaction ; ceux d'avant cette version, dont l'auteur n'est pas connu, partent avec. Un appareil retiré ne revient que par un jeton fait après son retrait, ou par un jeton de récupération de l'opérateur.
- **Des délais et un plafond des connexions** (SR2-07, `transport/listen.rs`, `transport/body.rs`) : le corps d'une requête arrive en 30 s plus sa longueur à 64 Kio/s, sinon 408 `slow_body` et la connexion se ferme ; une connexion où rien ne passe 60 s se ferme ; 8 192 connexions ouvertes à la fois et 512 par adresse (une adresse IPv6 par son /64 ; derrière `--trust-proxy`, le plafond global seul), au-delà la nouvelle est fermée aussitôt et comptée (`escouade_team_connections_refused_total`). Un WebSocket compte jusqu'à sa fermeture. **Exposé sur Internet, garde-le derrière le proxy** (Caddy, Traefik), qui encaisse d'abord. Derrière un proxy inverse, `--trust-proxy` prend la dernière adresse de `X-Forwarded-For`, celle que le proxy a vue.
- **Des tailles bornées partout** : une entrée de flux (1 Mio), un fichier (25 Mio, `--max-file`), le quota d'une équipe (2 Gio, `--team-quota`), une page de lecture (500 entrées, 8 Mio ; une entrée plus grande part seule), une déclaration du certificat (4 Kio), les corps des autres routes (64 Kio), 500 appareils et 10 000 projets par équipe, 4 connexions en direct par appareil, les trames reçues sur le WebSocket (16 Kio), les en-têtes HTTP (64 Kio, lus en 15 s). **Chaque ligne qu'un appareil fait compte** (SR2-04) : un projet est connu du serveur dès sa première écriture de quelque sorte (une entrée, son accès, une prise, un numéro) et compte dès lors dans les 10 000 de l'équipe, si bien qu'un projet inconnu est refusé au-delà (403 `too_many`) quelle que soit l'écriture ; une prise compte 128 octets dans le quota, une liste d'accès les octets de ses appareils (chacun une fois) ; le compteur et l'accès d'un projet sont une ligne par projet. **Une longueur annoncée trop grande** (`Content-Length`) est refusée en 413 avant de lire un octet. Une chaîne CBOR qui annonce plus d'octets qu'elle n'en porte est refusée en 400, sans allouer.
- **Une lecture ne charge que ce qu'elle rend** : la base donne d'abord la taille des entrées, le serveur choisit celles de la page, puis ne lit que celles-là (les entrées rendues avec un conflit d'époque comprises). Sans quoi une seule lecture pèserait sur la mémoire et le temps de toutes les équipes du serveur. La copie d'une base PostgreSQL pour une sauvegarde avance de même, par 8 Mio.
- **La mémoire tenue pour les clients bornée**, en tout et par équipe, quoi qu'ils lisent : voir « Ce que le serveur tient en mémoire ».
- **TLS** : https toujours, sauf sur la boucle locale (voir « https : le certificat propre du serveur »).
- **Les métadonnées** du §3.8, et rien de plus (ci-dessus).
- `/healthz` et les métriques Prometheus sans id. Les métriques ont leur propre adresse (`--metrics-listen`), jamais l'adresse exposée.

## Ce que le serveur tient en mémoire

Les corps reçus, les réponses pas encore lues et la diffusion en direct se prennent dans **un budget d'octets commun** (`transport/budget.rs`), dont chaque équipe a **une part**. Ainsi une équipe dont les connexions sont lentes attend après elle-même, et les autres gardent leur place.

| Ce qui est borné | Valeur | Réglage (`config::Limits`) |
| --- | --- | --- |
| Le budget de toutes les équipes | 256 Mio | `--memory-budget` (`ESCOUADE_TEAM_MEMORY_BUDGET`) |
| La part d'une équipe | 96 Mio | calculée : ses corps, plus la moitié |
| dont ses corps reçus | 64 Mio | calculée : le quart du budget, et au moins deux fois `--max-file` |
| Un fichier en cours d'envoi | 1 Mio au plus | des morceaux de 64 Kio, lus du disque ou de S3 au rythme du lecteur |
| L'anneau du direct d'une équipe | 4 Mio | `live_ring` |
| Une trame du direct | 128 Kio | `live_frame` |
| Ce que le système garde d'une réponse pas lue | 256 Kio demandés (Linux en compte le double), 16 Kio pour un direct | `listen::SEND_BUFFER` |
| L'attente d'une place | 15 s, puis 429 `rate_limited` et `Retry-After` | `memory_wait` |
| Une écriture dont le client ne prend rien | 30 s, puis la connexion se ferme | `write_timeout` |

**Le calcul**, pour la limite de 512 Mio de `deploy/coolify.yml` : 256 Mio de budget, la moitié ; 64 Mio pour `/tmp`, un disque en mémoire que le conteneur compte aussi ; il reste 192 Mio pour le programme au repos (une vingtaine), la base, les connexions, leurs tampons dans le système et les petits corps (jusqu'à 64 Kio), qui ne prennent pas de place dans le budget. Mesuré sous cette limite, sous Linux, quatre équipes à leur part en même temps : 277 Mio à la pointe, tampons du système compris, et une vingtaine ensuite. **Avec plus de mémoire, donne au budget la moitié de la limite.** Un budget plus petit que la part d'une équipe est relevé jusqu'à elle : avec `--max-file` à 100 Mio, une part en prend 300, et la limite du conteneur doit suivre.

- **Une page ou un instantané** prend sa place avant d'être lu de la base, au plus haut (une page y est deux fois, lue puis encodée : 18 Mio), puis ne garde que sa vraie taille jusqu'à ce que le client l'ait lu.
- **Un corps** de plus de 64 Kio prend sa place avant son premier octet et la garde jusqu'à la fin de la requête : une fois pour un fichier, deux pour ce qui se décode. C'est là que sont bornés les dépôts de fichiers, en plus de leur taille et de leur délai. Sans place, le corps est lu et jeté, puis refusé en 429 : le client reçoit le refus, attend et recommence.
- **Le direct** garde chaque événement une fois pour toute l'équipe, jusqu'à ce que chacune de ses connexions l'ait pris ; une connexion n'a pas de file à elle. Celle qui prend plus de retard que l'anneau reçoit `lagged` et relit ses flux, où tout est : rien ne se perd. Elle reçoit aussi `lagged` pour une entrée trop grande pour une trame, ou quand la part de l'équipe est prise.
- **Un fichier** doit aussi être lu en 30 s plus sa longueur à 64 Kio/s, comme un corps doit arriver. S'il s'interrompt en route (le stockage qui casse), la connexion se ferme avant la longueur annoncée : le client le voit.
- **Les morceaux de la sauvegarde et de la restauration** (4 Mio) ne sont pas dans le budget : ils sont au propriétaire du serveur seul.
- Les métriques `escouade_team_held_bytes` (ce qui est tenu) et `escouade_team_live_lagged_total` (les appareils renvoyés à leurs flux) disent si le budget est trop juste.

## Ouvert sur Internet : ce qu'un inconnu peut faire (MT-9)

Un nouveau venu lit une carte, crée un compte et demande à entrer sans être connu de personne. Chaque geste a sa borne (`docs/TEAM-MULTI.md` §9) :

| Geste | Borne | Refus (429) | Réglage de `serve` |
| --- | --- | --- | --- |
| lire la carte d'un code, par son empreinte | 1 toutes les 5 s par adresse, 10 d'un coup | `rate_limited` | |
| créer un compte avec un code | 5 par heure et par adresse | `accounts_rate` | `--accounts-per-hour`, `ESCOUADE_TEAM_ACCOUNTS_PER_HOUR` |
| demander à entrer | 10 par heure et par adresse | `requests_rate` | `--requests-per-hour`, `ESCOUADE_TEAM_REQUESTS_PER_HOUR` |
| | 3 en attente par compte, sur tout le serveur | `requests_waiting` | |
| | 50 en attente par équipe | `team_requests_full` | |
| créer une équipe | 3 par jour et par compte, celles effacées depuis comprises | `teams_rate` | `--teams-per-day`, `ESCOUADE_TEAM_TEAMS_PER_DAY` |

- **Une équipe derrière une seule adresse** (un bureau, un VPN) : aux valeurs d'office, la sixième personne qui entre par le code dans la même heure attend. Avant une arrivée groupée, relève `--accounts-per-hour` et `--requests-per-hour` au nombre de personnes attendues (de 1 à 10 000), puis redémarre. Sous Docker ou Coolify, ajoute la variable à l'`environment` du service.
- **Ce qui ne compte pas** : un geste refusé (un mauvais code, un quota plein), la même demande renvoyée, et les entrées qu'un administrateur a déjà permises (un jeton d'invitation sur `/v2/enroll`, la prise du serveur, un autre appareil de son compte).
- **`Retry-After`** dit quand il y aura de la place, à la seconde. L'app le dit tout de suite (« réessaie dans 12 min ») : elle n'attend d'elle-même que les `rate_limited`, qui passent en quelques secondes.
- **L'adresse** est celle de la connexion ; celle d'un en-tête seulement derrière un proxy déclaré (`--trust-proxy`), et alors la dernière, que le proxy a écrite. Une adresse IPv6 compte par son /64. **Derrière un proxy sans `--trust-proxy`, tout le monde partage l'adresse du proxy**, et donc ces bornes.
- **En mémoire, et bornés** : les comptes par heure et par jour tiennent 100 000 clés par limite au plus ; au-delà, les plus anciennes sont oubliées. **Un redémarrage les remet à zéro.** Les demandes en attente se comptent dans la base : elles y survivent.
- **Les tailles** : une carte 8 Kio, une demande 16 Kio, comptées dans le quota de l'équipe et rendues quand elles partent. Un code posé avant MT-9 est compté une fois, au premier démarrage.
- **Le balayage** : les demandes dont les sept jours sont passés partent (toutes les 30 s). Un compte vide depuis 30 jours est effacé avec ses appareils (au démarrage, puis toutes les heures). Vide : dans aucune équipe, sans demande. Le propriétaire, un opérateur, un compte autorisé à créer et un compte bloqué par une équipe qui existe encore ne partent jamais. Les 30 jours courent du balayage qui a trouvé le compte vide (`accounts.idle_since`).

## La base : SQLite ou PostgreSQL, et pourquoi pas sqlx

Le §14 proposait sqlx pour les deux. Mais `libsqlite3-sys` déclare `links = "sqlite3"` : un workspace n'en tient qu'une version. Le verrou de l'app (`src-tauri/Cargo.lock`) tient la 0.39.1, par rusqlite 0.41. Or sqlx 0.8.6 demande la 0.30.1, et sqlx 0.9.0 une version `>=0.30.1, <0.38`. **Le serveur prend donc rusqlite 0.41 pour SQLite**, à la version du verrou, **et tokio-postgres pour PostgreSQL**, tous deux derrière le trait `db::Store`. Le verrou n'a changé aucune version existante : il a seulement gagné les crates nouvelles (axum, ciborium, tokio-postgres…).

- **SQLite** : en WAL, `synchronous = NORMAL`, une connexion, chaque écriture dans une transaction `BEGIN IMMEDIATE`.
- **PostgreSQL** : une connexion, chaque écriture dans une transaction qui verrouille la ligne de l'équipe (`SELECT … FOR UPDATE`). La numérotation et le premier commit d'une époque tiennent donc aussi sous la concurrence ; un index unique `(équipe, époque)` sur les commits le garantit en plus. La connexion est en clair (`NoTls`) : la base est à côté du serveur (le réseau du compose, une socket Unix, un VPN).

## https : le certificat propre du serveur (EX-0)

Escouade ne joint un serveur qu'en https (http seulement sur `127.0.0.1` ou `localhost`). Le serveur choisit au démarrage, et le journal dit lequel (`tls = …`) :

| Cas | Ce qu'il sert |
|---|---|
| `--listen` sur la boucle locale (`127.0.0.1`, `::1`) | http, pour cette machine seule (le développement, un proxy sur la même machine) |
| `--behind-proxy` (`ESCOUADE_TEAM_BEHIND_PROXY=1`), ou `--trust-proxy` | http pour le proxy qui tient TLS (Caddy, Traefik de Coolify) : le **mode proxy** ; `/.well-known/escouade` dit `"tls": "public"` |
| `--tls-cert` et `--tls-key` (PEM) | ce certificat (public, ou d'une autorité de l'entreprise) ; s'il avait le sien, il y passe par une déclaration que signe sa clé, puis l'efface |
| sinon | **son propre certificat** |

**Son propre certificat** est tiré au premier démarrage dans `<data>/tls/` (`/data/tls` dans l'image) : ECDSA P-256, auto-signé par rcgen, valable 20 ans, au nom de `escouade-team-server <id>` (l'id du serveur, tiré avec lui). Ses noms sont ceux de `ESCOUADE_TLS_NAMES` (des noms et des adresses séparés par des virgules ou des espaces), sinon le nom de la machine, `localhost`, `127.0.0.1`, `::1` et ses adresses sortantes ; des noms changés refont le certificat avec la même clé (son empreinte ne change pas). **Son empreinte** (le SHA-256 de sa clé publique, en base32 par groupes de 4, et sa forme courte de 16 caractères) est écrite au journal à chaque démarrage. `key.pem` (0600) **ne sort jamais** : aucune route ne la rend, et une sauvegarde de la base et des fichiers ne la contient pas (elle est dans `tls/`, à côté) ; un serveur restauré en tire une neuve, que les membres suivent sur la parole d'un administrateur (ci-dessous).

**Côté Escouade**, un certificat public est validé comme toute adresse (les autorités du système et de Réglages › Avancé › Réseau) ; un certificat propre d'Escouade (auto-signé, à sa marque) est **épinglé** (le SHA-256 de sa clé, par `hôte:port`) après une preuve de son empreinte, et rien de secret ne part avant : la ligne du code de prise du journal (`code · empreinte courte`), le MAC de `ESCOUADE_CLAIM_KEY`, ou l'empreinte collée. Tout autre certificat est refusé. Un navigateur, lui, avertit : Escouade montre la même empreinte pour la comparer.

**La rotation** (`OwnCert::rotate`), que demandent le propriétaire et les opérateurs du serveur par `POST /v2/server/certificate/rotate` (MT-2 ; 403 à un administrateur d'une équipe, qui ne tourne pas le certificat de tout le serveur), tire une nouvelle paire, signe `escouade/cert-rotation/v1 ‖ id ‖ ancienne empreinte ‖ nouvelle ‖ date` par l'ancienne clé, l'efface, et sert la nouvelle aussitôt. `/.well-known/escouade` publie la chaîne (`rotations`) : Escouade la suit sans rien demander. Un certificat changé sans signature est refusé : « Le certificat de … a changé sans être signé par l'ancien. Ce n'est peut-être pas ton serveur. S'il a été réinstallé, retire-le et ajoute-le de nouveau. »

**Après une réinstallation ou une restauration** (MT-10), aucune ancienne clé ne signe la nouvelle. Un administrateur de chaque équipe prouve d'abord le nouveau certificat sur son poste : en prenant le serveur neuf, ou en collant l'empreinte du journal. Son appareil publie alors la nouvelle empreinte dans le flux de l'équipe, signée par sa clé du groupe MLS. L'appareil d'un membre, devant un certificat inconnu, lit cette déclaration (`GET /v2/passages/{team}`, rien de secret envoyé), vérifie qu'un administrateur de son registre l'a signée, et suit sans rien demander. La carte du code d'équipe est refaite avec la nouvelle empreinte.

Le code est dans la crate `escouade-cert` (le certificat, les preuves, la rotation, le vérificateur du client), commune aux deux serveurs et au client.

## Installer

Deux étapes, et aucune commande à taper dans le serveur :

1. **Le lancer**, par l'une des voies ci-dessous. `serve` crée la base à son premier démarrage.
2. **Le prendre** depuis Escouade : Réglages › Serveurs › « Ajouter un serveur », son adresse `https://…`, puis « Prendre le serveur ». Le poste qui le prend en est le propriétaire. « Créer une équipe » et « Rejoindre avec un code » suivent.

| Voie | Pour qui | https |
| --- | --- | --- |
| « Installer un serveur », dans Escouade | un Coolify et un jeton d'API | le proxy de Coolify avec un domaine ; sinon le certificat propre, sur le port 8443 |
| `deploy/coolify.yml`, collé dans Coolify | Coolify, sans donner de jeton à Escouade | le proxy de Coolify |
| `deploy/docker-compose.yml` | Docker et un domaine | Caddy |
| l'image seule | Docker, sur un réseau interne sans domaine | le certificat propre |
| `deploy/escouade-team-server.service` | systemd | un proxy de la machine, un certificat donné ou le certificat propre |

### Les variables de la prise

« Ajouter un serveur » donne les deux premières lignes, à poser dans la configuration **avant** le premier démarrage. Elles sont facultatives.

| Variable | Option | Ce que c'est | Sans elle |
| --- | --- | --- | --- |
| `ESCOUADE_OWNER` | `--owner` | la clé publique du poste qui prendra le serveur : lui seul le peut. Pas un secret. Changée puis le serveur redémarré, elle rend le serveur à un propriétaire qui a perdu ses appareils | le serveur écrit un code de prise au journal (`Code de prise : …`), à coller dans Escouade |
| `ESCOUADE_CLAIM_KEY` | aucune | un **secret** d'une seule prise, qui prouve à Escouade le certificat propre du serveur. Oublié une fois le serveur pris : la ligne peut alors partir | Escouade demande l'empreinte écrite au journal, quand le certificat est celui du serveur |
| `ESCOUADE_TLS_NAMES` | aucune | les noms et les adresses du certificat propre, séparés par des virgules (`team.acme.internal,10.0.0.12`). Sans effet derrière un proxy | le nom de la machine, la boucle locale et ses adresses sortantes |

Une clé de propriétaire illisible empêche le démarrage (code 2) ; une clé de prise illisible est ignorée, avec un avertissement au journal. Les autres options et leurs variables : `escouade-team-server serve --help`.

### Le binaire

```sh
cd src-tauri && cargo build --release -p escouade-team-server   # target/release/escouade-team-server
escouade-team-server serve --data /var/lib/escouade-team-server --listen 127.0.0.1:8443 --trust-proxy   # derrière un proxy de la machine
escouade-team-server serve --data /var/lib/escouade-team-server --listen 0.0.0.0:8443                   # https par son propre certificat
escouade-team-server --help                                       # les commandes ; `<commande> --help` : ses options et leurs variables
```

`serve` tire aussi la clé d'audit du serveur (voir « L'audit vers un SIEM »). Une base d'une version d'avant est refusée au démarrage et laissée telle quelle : ramener ses projets en local depuis Escouade, puis repartir d'un volume vide.

`serve --help`, `recovery-token --help`, `drop-entry --help` et `audit-key --help` affichent l’aide de la commande, sans rien créer ni écouter ; `--version` la version. Une option inconnue, ou d’une autre commande, est refusée avec le code de sortie 2.

PostgreSQL : `--database postgres://user:pass@host/base` (ou `ESCOUADE_TEAM_DATABASE_URL`). S3 : `--s3-endpoint`, `--s3-bucket`, `--s3-region`, `--s3-prefix`, et les clés par `ESCOUADE_TEAM_S3_ACCESS_KEY` et `ESCOUADE_TEAM_S3_SECRET_KEY`, jamais en argument.

### Coolify

**Depuis Escouade** : Réglages › Serveurs › « Installer un serveur ». Escouade crée la ressource par l'API de Coolify, y pose `ESCOUADE_OWNER` et `ESCOUADE_CLAIM_KEY`, la déploie et prend le serveur. Le Compose est celui de `deploy/coolify.yml` (un test les compare).

**À la main** : une ressource « Docker Compose Empty » avec `deploy/coolify.yml`, dont l'en-tête dit les étapes ; `ESCOUADE_OWNER` va dans ses variables d'environnement.

### Docker et Caddy

`Dockerfile` : depuis les sources (contexte : la racine du dépôt), ou depuis l'archive d'une version (`--build-arg PROGRAM=archive`, ce que fait le Release). `deploy/docker-compose.yml` lance l'image publiée (`ESCOUADE_TEAM_TAG`, `latest` par défaut), avec `deploy/Caddyfile` :

```sh
cd crates/escouade-team-server/deploy
export ESCOUADE_TEAM_DOMAIN=team.example.org ESCOUADE_TEAM_TAG=beta
export ESCOUADE_OWNER=escouade-owner:ed25519:…   # la ligne que donne Escouade
docker compose up -d
```

Le serveur n'est pas publié hors du réseau du compose : seul Caddy l'atteint, et le WebSocket passe par lui.

**Sans domaine**, sur un réseau interne, l'image seule sert https par son propre certificat :

```sh
docker run -d --name escouade-team --restart unless-stopped \
  -p 8443:8443 -v team-data:/data --read-only --tmpfs /tmp --cap-drop ALL \
  -e ESCOUADE_TEAM_LISTEN=0.0.0.0:8443 -e ESCOUADE_TLS_NAMES=10.0.0.12 \
  -e ESCOUADE_OWNER=escouade-owner:ed25519:… -e ESCOUADE_CLAIM_KEY=… \
  ghcr.io/guillaume-gagnaire/escouade/escouade-team-server:beta
```

Dans Escouade, l'adresse est alors `https://10.0.0.12:8443`.

### systemd

`deploy/escouade-team-server.service` : son propre utilisateur, distinct du mode serveur qui lance des agents (`docs/REMOTE.md`), et un bac à sable systemd (`ProtectSystem=strict`, aucune capacité, `MemoryDenyWriteExecute`, filtre d'appels système). Les commandes d'installation sont en tête du fichier, et les lignes de la prise (`ESCOUADE_OWNER`, `ESCOUADE_CLAIM_KEY`, `ESCOUADE_TLS_NAMES`) y attendent, commentées.

### Les sauvegardes

**Depuis Escouade** (`src/backup.rs`, MT-10), par le propriétaire seul : « Gérer le serveur » › Sauvegarde › « Sauvegarder » garde un fichier `.escouade-team-backup` sur son poste.

- **Ce qu'il contient** : un tar avec la base, prise à un instant (`VACUUM INTO`, ou une transaction en PostgreSQL), et les fichiers des équipes, du disque ou de S3. **Jamais la clé privée du certificat** (`tls/`) ni la clé d'audit : rien d'autre du dossier des données n'est lu.
- **Ce qu'il révèle** : les contenus y sont chiffrés de bout en bout, comme sur le serveur. Les métadonnées que le serveur connaît (ids, clés publiques, tailles, heures) y sont en clair, et le fichier n'a pas de phrase de passe : à garder comme la base elle-même. Il ne sert à rien sans les clés des membres.
- **Restaurer** : lancer un serveur neuf, le prendre, puis « Restaurer une sauvegarde… » tant qu'il n'a aucune équipe. Les comptes, les équipes, les opérateurs et la politique reviennent, avec les demandes d'entrée en attente et les comptes bloqués ; le propriétaire reste celui qui a pris ce serveur. Tout est vérifié avant d'écrire, et la base est remplie en une seule transaction : une restauration qui échoue laisse un serveur vide, prêt pour une autre. L'archive a la même forme pour SQLite et PostgreSQL.
- **Restaurer la sauvegarde la plus récente** : ce qui a été écrit depuis est perdu, et les appareils qui l'avaient lu s'arrêtent sur l'alerte « Le serveur est revenu en arrière ». Pour en sortir, un administrateur retire l'équipe de son appareil, la récupère avec les 24 mots et les six mots de l'équipe (« Récupérer une équipe », accordée par le propriétaire), puis chaque membre arrêté retire l'équipe et revient par une invitation.
- Avant une sauvegarde, l'app du propriétaire écrit ce qu'elle doit à ses équipes (les réponses aux écritures des autres), pendant 20 s au plus ; une équipe qui ne répond pas ne retient pas la sauvegarde.
- Les membres suivent ensuite le nouveau certificat d'eux-mêmes (« Après une réinstallation ou une restauration », plus haut). Après une récupération de propriétaire sur un serveur restauré, l'ancien compte du propriétaire reste dans ses équipes et le nouveau tient le serveur : les deux ne sont pas fondus.

**À la main** : la base et les fichiers (le volume, ou le seau S3), jamais `tls/key.pem`.

## Les tests

```sh
cd src-tauri && cargo nextest run -p escouade-team-server
```

- **L'isolement** (`tests/isolation.rs`, SQLite puis PostgreSQL, MT-1) : voir « L'isolement entre équipes ». Les routes du serveur (MT-2) y ont leurs lignes : 403 `not_operator` à l'administrateur, au membre et à la machine de deux équipes, 401 sans session, et rien des contenus d'une équipe dans ce que lit un opérateur.
- **La prise et le serveur** (`tests/owner.rs`, SQLite puis PostgreSQL, MT-2) : la prise par la bonne clé, et les refus (une autre clé, la clé d'un autre appareil, une autre adresse, un rejeu sur un autre serveur ou sur la sorte `run`, un serveur déjà pris, y compris après un redémarrage) ; le code du journal et ses bornes ; la récupération par une clé changée ; M2-A ; la politique et les quotas (le quota d'équipe, un quota propre, le plafond du serveur, gardés après un redémarrage) ; qui crée une équipe ; les opérateurs, suspendre, reprendre, effacer. Le MAC de `ESCOUADE_CLAIM_KEY`, juste et faux, et la ligne du journal qui porte l'empreinte courte se jouent contre un serveur au certificat propre dans `crates/escouade-team/tests/claim.rs` : avec une preuve fausse, rien n'est épinglé ni signé, et le serveur reste ouvert.
- **« Gérer le serveur »** (MT-10, SQLite puis PostgreSQL) : `tests/operate.rs` (la récupération demandée, accordée, refusée ; l'entrée signalée puis retirée ; la clé d'audit ; chaque geste refusé aux autres rôles), `tests/backup.rs` (l'archive sans aucune clé privée, restaurée sur un serveur neuf pris, refusée à un opérateur et sur un serveur qui a une équipe), `tests/update.rs` (une archive mal signée, d'un autre nom ou plus ancienne refusée ; l'installation des deux façons). L'app entière se joue dans `tests/e2e/team-server-manage.spec.ts`, sur un serveur au certificat propre de la boucle locale (`ESCOUADE_TEAM_TEST_OWN_TLS=1`, des binaires de test seulement).
- `tests/server.rs` lance le vrai serveur sur localhost, sur une base SQLite temporaire : inscription par jeton (une seconde fois refusée), ajout et révocation d'un appareil, défi signé (une mauvaise signature, une signature d'une autre clé, un défi réutilisé ou inventé, un appareil révoqué et une session expirée refusés), flux et reprise depuis n, le premier commit d'une époque qui gagne (aussi à huit en même temps), fichiers et quotas, WebSocket (les entrées en ordre, rien pour une autre équipe, fermeture à la révocation et à la fin de la session), poignée de main des versions, limite de débit par adresse et par appareil, bornes de taille (dont une longueur annoncée de 10 Go et une chaîne CBOR de 2⁶² octets), équipes étanches.
- `tests/files.rs` : les fichiers rattachés à un projet (SR2-03) : un appareil hors du projet refusé en pose, lecture et effacement, ni lu ni effacé sous un autre projet ; l'auteur et un administrateur effacent, pas un autre membre ; un fichier rattaché à rien (la route sans projet) servi à son auteur et aux administrateurs seuls, rattaché par leur lecture sous un projet ; sur SQLite et PostgreSQL, sur le disque et dans S3 (`ESCOUADE_TEST_S3_ENDPOINT`).
- `tests/crypto_scenario.rs` rejoue un scénario d'`escouade-team-crypto` à travers le vrai serveur, au lieu de `relay.rs` : création, ajout de deux membres (Welcome et historique lus sur le serveur), retrait d'un membre (qui ne lit plus rien de nouveau, et dont l'appareil est révoqué), rotation, puis deux administrateurs qui committent à la même époque : le serveur garde le premier, refuse le second avec ce qui l'a précédé, et la branche perdante se voit (`Error::Fork`) au premier objet qui passe.
- `tests/onboarding.rs` (TS-3) : un jeton fait par l'administrateur sert une fois, son second usage est dit à l'invité et aux administrateurs, il expire ; les rôles suivent l'administrateur et le dernier reste ; le jeton de récupération inscrit un administrateur de l'équipe ; le relais d'appairage prend un seul essai ; la page d'un lien d'invitation ne charge rien d'ailleurs.
- **TS-5** (`tests/server.rs`) : les commits d'un projet (le premier d'une époque gagne), et `a_snapshot_takes_the_place_of_the_start_of_a_projects_stream` (l'instantané gardé, le quota compté, un instantané plus ancien ou au-delà du flux refusé, rien pour une autre équipe). La synchronisation entière se joue contre ce serveur dans `crates/escouade-team/tests/sync.rs`.
- **SR2-01** (`tests/snapshots.rs`, SQLite puis PostgreSQL) : aucun instantané sur les flux de l'équipe, pour un administrateur comme pour un membre ; les messages gardés 30 jours puis oubliés (les commits restent, le quota rendu) ; un instantané signalé gardé au-delà, les administrateurs prévenus (pas les membres) ; le retrait par un administrateur seul, celui d'avant qui reprend sa place, celui de la base refusé ; l'instantané d'avant un numéro.
- **TS-6** (`tests/claims.rs`, SQLite puis PostgreSQL) : dix appareils prennent un ticket en même temps, un seul passe et les neuf autres apprennent qui le tient ; le bail renouvelé, fini (le ticket listé avec son détenteur, puis repris sous un nouveau jeton), le renouvellement arrivé trop tard, le rendu, la version attendue ; l'écriture d'un jeton dépassé refusée sans rien garder ; un projet gardé à quelques appareils (les autres ne lisent, n'écrivent, ne prennent, ne numérotent rien, et un membre n'ouvre pas l'accès) ; un détenteur révoqué ne tient plus rien ; le compteur donne chaque numéro une fois ; la trame d'une prise arrive en moins d'une seconde aux seuls appareils du projet. Les tests purs de `db::decide` et `db::fenced` sont dans `db/mod.rs`.
- **OE-2** (`tests/leases.rs`, SQLite puis PostgreSQL) : deux machines de l'équipe ; une prend le bail, l'autre apprend qui le tient (deux prises en même temps : une passe) ; le renouvellement sous le jeton ; la première coupée, son bail fini, la seconde le prend sous un jeton plus grand et l'ancienne est refusée sous le sien (renouvellement `lease_lost`, écriture `stale_token`) ; une écriture sous le jeton d'un autre, un jeton inventé, un bail fini, rien d'écrit d'une écriture refusée, au flux de l'équipe comme à celui d'un projet ; rendre, et l'autre prend aussitôt ; un appareil de membre et un administrateur refusés en 403 ; un détenteur révoqué ne tient rien ; ce que le serveur garde d'un bail (un nom, un appareil, des heures, le jeton). La règle elle-même : `db::tests::a_lease_has_one_holder_and_its_token_grows_at_each_take`.
- **SR2-02** (`tests/drop.rs`, SQLite puis PostgreSQL) : le commit qui bloque retiré, son époque libre pour le commit de l'administrateur, la numérotation gardée, l'empreinte de l'entrée telle que servie, le quota rendu ; un commit que d'autres suivent refusé ; l'entrée d'un projet listée à ses seuls appareils ; rien sans l'équipe ou l'entrée. `tests/cli.rs` : la commande et ses refus (sans équipe, sans flux, deux flux, un flux inconnu, sans numéro, une entrée absente, une équipe absente, un commit suivi d'un autre, sans confirmation), le retrait confirmé ou par `--yes`, l'audit et `--list`, rien de l'entrée ni d'identifiant au journal. Côté appareils : `crates/escouade-team/tests/team.rs` (l'équipe gelée puis dégelée), `sync.rs` (un projet), `catalog.rs` (un flux de l'équipe).
- **SR2-02, l'annulation** (`tests/voids.rs`, SQLite puis PostgreSQL) : le commit d'un membre refusé sans `own`, pris avec ; l'annulation refusée à un membre, prise d'un administrateur pour le dernier commit seul et une fois ; l'époque réservée aux administrateurs puis reprise par leur commit, le perdant suivant renvoyé au nouveau gagnant ; rien de réécrit (le commit nul servi à l'identique, l'annulation après lui) ; `drop-entry` ne retire ni l'un ni l'autre. Le flux de l'équipe et celui d'un projet. Côté appareils : `crates/escouade-team/tests/nulls.rs`.
- **AU-2** (`tests/audit.rs`, SQLite puis PostgreSQL) : un parcours entier (une équipe, une invitation servie deux fois, le flux de l'équipe et un de ses flux propres, un projet, son accès, ses tickets pris, renouvelés, rendus, passés et repris, un bail fini, une écriture sous un jeton dépassé, un fichier et un instantané, les rôles, une révocation, les connexions refusées, un client trop vieux, un corps trop grand, le jeton de récupération) : chaque route son événement, les ancres égales aux empreintes des octets servis, aucun contenu, jeton, hachage de jeton, clé ni session dans tout ce qui sort (en clair, en hexadécimal, en base64), `escouade-audit verify` entier sur la sortie ; `--audit-ip` dans ses trois valeurs ; les débits une fois par minute ; la clé tirée une fois et gardée ; éteint par défaut ; syslog sur TLS contre un collecteur local (JSON et CEF) ; le tampon quand syslog est coupé, puis la reprise après l'arrêt du serveur, la chaîne sans trou. `tests/cli.rs` : `serve` tire la clé, `audit-key` l'affiche, la même à chaque fois ; une base d'avant refusée au démarrage avec son message.
- **Créer une équipe en test** (ESC-862) : `Server::new_team_token` et la commande cachée `test-team` (le jeton du premier administrateur d'une équipe neuve), et la commande cachée `test-open` (la politique ouverte à tous avant le premier `serve`, pour qu'un compte qui n'est pas propriétaire crée son équipe depuis l'app), n'existent qu'avec la feature `test-support`, que les tests des crates et les e2e (`cargo build -p escouade-team-server --features test-support`) allument. Le binaire publié et l'image ne l'ont jamais : `tests/cli.rs` vérifie que la Release, le Dockerfile et le build de la CI ne la demandent pas, et, lancé seul (`cargo test -p escouade-team-server --test cli`, la feature éteinte), qu'un binaire sans elle dit `test-team` commande inconnue.
- `tests/ops.rs` : `serve` puis `recovery-token` par le vrai binaire (la base faite par `serve`), le journal sans id, TLS avec un certificat donné, la base en WAL, les métriques sans id, et leur nombre de séries borné quelle que soit la méthode envoyée (`a_made_up_method_adds_no_series`).
- `tests/tls.rs` (EX-0) : http seulement sur la boucle locale, derrière un proxy ou avec un certificat donné ; le certificat propre sinon, son empreinte prouvée puis épinglée, la rotation refusée à un membre comme à un administrateur d'une équipe (403), demandée par le propriétaire pris par le code du journal sur la connexion épinglée, puis suivie par le client, ses clés (PEM, base64, DER, l'ancienne et la nouvelle) dans aucune réponse, l'ancienne effacée de `tls/`. La crate `escouade-cert` a les siens (`crates/escouade-cert/tests/cert.rs`) : chaque preuve vraie et fausse, rien de secret avant la preuve, la rotation suivie, fausse ou absente, http refusé hors de la boucle locale.
- **PostgreSQL** : chaque test de `server.rs`, de `bounds.rs` et le scénario ont une variante `postgres::`, qui tourne quand `ESCOUADE_TEST_POSTGRES_URL` est posée (un schéma par test, effacé à la fin). La CI la pose dans le job Linux (`linux-rust`, service `postgres:17`), avec `ESCOUADE_TEST_POSTGRES_REQUIRED=1` : une variante sans base y échoue au lieu de passer sans rien dire.
- **Les bornes** (`tests/bounds.rs`, TS-18) : les appareils et les projets d'une équipe, le temps d'un défi (un appareil inconnu refusé ; un appareil retiré d'une équipe signe encore, pour ses autres), une page en octets et en entrées, la durée d'un jeton d'inscription et la longueur d'un jeton, les trames du direct, ce que porte le relais d'appairage, tout ce qu'un appareil retiré de l'équipe n'obtient plus (404), la taille et le temps de l'en-tête HTTP, le temps d'un corps, le délai d'une connexion muette, le plafond des connexions par adresse et en tout, un appareil qui demande des défis sans fin sans gêner les autres, le débit du relais d'appairage et son jeton ; chaque ligne comptée dans les projets ou le quota, un appareil listé deux fois refusé (SR2-04), le jeton de récupération servi une fois et expiré après sa durée (SR2-11), les appareils révoqués hors du plafond (SR2-12), le dernier administrateur jamais révoqué (SR2-13) ; une erreur de la base ou de S3 sans id (SR2-10 : `db/sqlite.rs`, `files/s3.rs`) ; dans les modules, les défis (une fois, leur temps, leur appareil) et les sessions (`auth.rs`), le /64 d'une adresse IPv6 (`transport/rate.rs`), les prises d'un projet (`db/sqlite.rs`), les créneaux d'appairage (`pair.rs`).
- **Ce qu'une lecture prend à la base** (`tests/reads.rs`, SQLite puis PostgreSQL) : les octets chargés sont comptés (`Store::entry_bytes_read`), jamais un temps. Une page, les entrées d'un conflit d'époque et une entrée lue par son numéro ne chargent que ce qu'elles rendent ; les déclarations du certificat coûtent autant sur un flux court que sur un long, et sont toujours les plus neuves.
- **La réserve** (`tests/reserve.rs`, SQLite puis PostgreSQL) : au quota plein, le commit et l'annulation d'un administrateur passent, rien d'autre ni personne d'autre ; la réserve a une fin ; l'usage la compte ; le plafond du serveur a la sienne. Avec le vrai client : `crates/escouade-team/tests/quota.rs`.
- **Les jetons et leur auteur** (`tests/tokens.rs`, SQLite puis PostgreSQL) : la révocation, la rétrogradation, le départ, l'appareil retiré du compte, l'effacement du compte ; la liste et l'annulation, à un administrateur seul ; une base d'avant.
- **Les bornes d'un serveur ouvert** (MT-9, `tests/bounds.rs`, SQLite puis PostgreSQL) : chaque borne ci-dessus, à sa valeur d'office, tenue avec son `Retry-After`, puis relâchée après sa fenêtre (l'horloge de la limite est avancée) ; l'adresse qu'un client s'écrit lui-même, un bureau dont l'hébergeur a relevé les bornes ; les tailles et le quota, un code d'avant compté une fois ; les deux balayages et ceux qu'ils ne touchent pas ; chaque événement de §9 dans l'audit, et ni code, empreinte de recherche, carte, présentation, KeyPackage, MAC ni `Welcome`. La mémoire bornée : `transport/rate.rs`, `audit.rs`.
- **La mémoire tenue pour les clients** (`tests/readers.rs`, `transport/budget.rs`) : un fichier rendu octet pour octet et refusé comme avant, depuis le disque et depuis un S3 de la boucle locale, qui n'est pas lu plus vite que le client ; l'anneau du direct à côté d'une connexion qui ne lit pas, pendant qu'un collègue reçoit tout ; un appareil en retard qui relit et ne manque rien ; une réponse et un direct qui n'avancent plus, fermés ; la part d'une équipe prise sans que l'autre le voie. Avec le vrai client : `crates/escouade-team/tests/account.rs`.
- **S3** : `files_and_quotas` écrit dans S3 quand `ESCOUADE_TEST_S3_ENDPOINT` (et `_BUCKET`, `_REGION`, `_ACCESS_KEY`, `_SECRET_KEY`) est posée. Vérifié sur Garage 1.1.0 ; la signature SigV4 est aussi testée sur l'exemple d'AWS.

## Ce qui reste

- **TS-3** (fait, ESC-461) : le jeton fourni par l'administrateur (celui d'une invitation), le second usage dit et noté, les rôles tenus au pas du registre, le jeton de récupération, le relais d'appairage du code court, la page `/join/<id>`. Restent les rôles propriétaire et lecteur (le serveur refusera alors les écritures d'un lecteur, TS-4).
- **TS-5** (fait, ESC-466) : les commits du groupe d'un projet dans son flux, les instantanés et l'élagage des messages. La rétention de 30 jours, le signalement d'un instantané illisible et son retrait par un administrateur sont venus avec SR2-01 (ESC-637).
- **TS-6** (fait, ESC-479) : les droits par projet, la prise atomique des tickets (bail, version, jeton de prise vérifié à l'ajout), le compteur des numéros de tickets, les trames `claim`. Reste : la liste d'accès d'un projet gardé est tenue par les appareils des administrateurs (un nouvel appareil d'un membre n'y entre qu'à leur passage) ; le serveur ne voit pas qu'une entrée déplace un ticket, donc la règle « la colonne d'un ticket pris ne change que par son preneur » est tenue par les clients ; pas de route pour qu'un administrateur rende la prise d'un autre.
- **OE-2** (fait, ESC-611) : le bail d'équipe (`/v2/teams/{t}/leases/{nom}`, table `team_leases`), le jeton vérifié sur les écritures qui se disent de l'Overseer d'équipe. Reste : les entrées du fil qui le portent (OE-4) ; le bail n'est pas encore dans l'audit (AU-2 : ni `lease.taken` ni `lease.fenced`), à ajouter avec la suite de l'audit.
- **TS-2** (fait, ESC-458) : le client, `crates/escouade-team`, parle ce protocole. Il garde les mêmes formes que `api::wire`, testées contre ce serveur. Reste au serveur : laisser un membre couper son propre autre appareil (le serveur ne sait pas quels appareils sont à quel membre ; le commit seul le coupe du groupe).
- **TS-18** (fait, ESC-519) : un test par borne (`tests/bounds.rs` dit en tête où est chacun) ; le fuzzing de ce qu'un client envoie (`src/fuzzing.rs`, cibles `server-bodies`, `server-requests` et `server-isolation` de `fuzz/` : les corps CBOR, la poignée de main, `X-Forwarded-For`, et le vrai routeur en mémoire, de personne, d'un appareil révoqué, d'un membre, d'un administrateur) ; l'e2e avec deux clients dans la CI (la part « team server », `docs/TEAM-SERVER.md` §14). Reste, dit par la relecture : le nombre de jetons d'inscription qu'un administrateur fait n'est pas borné (un administrateur est de confiance, et le balayage retire les jetons servis et expirés). La mémoire des seaux est bornée depuis MT-9 (100 000 clés par limite).
- **MT-1** (fait, ESC-859) : le protocole 2, les comptes, les appareils du compte, les équipes et les appartenances, l'équipe dans chaque route, une session et un direct par appareil, l'isolement prouvé route par route.
- **MT-2** (fait, ESC-861) : la prise sans console (la clé inscrite, le code du journal, le certificat lié par le MAC de la clé de prise), le propriétaire et les opérateurs, la politique et les quotas, suspendre et effacer une équipe, la rotation par le propriétaire. Le geste dans l'app est fait aussi (« Ajouter un serveur », commande `servers_claim_team`).
- **MT-4** (fait, ESC-863) : créer une équipe sans jeton, la quitter, l'effacer.
- **MT-6** (fait, ESC-865) : l'inscription par un code en vigueur, la demande d'entrée, sa réponse, l'entrée en une transaction, la trame `request` du direct (aux administrateurs quand une demande change, au demandeur quand la sienne a sa réponse).
- **MT-9** (fait, ESC-868) : les plafonds d'un serveur ouvert et le balayage des comptes vides, voir « Ouvert sur Internet ».
- **MT-11** (fait, ESC-870) : le fuzzing de l'isolement, l'e2e à trois clients et deux équipes, la compatibilité depuis le protocole 2, les métriques bornées.
- **MT-10** (fait, ESC-869) : « Gérer le serveur » depuis l'app, voir plus haut. Reste : la mise à jour par l'API de Coolify, quand Escouade en garde le jeton (EX-4).
- **Les limites de cette version** : un seul processus (les sessions, les défis, les limites de débit et la diffusion sont en mémoire : plusieurs serveurs sur une même base PostgreSQL demanderaient `LISTEN/NOTIFY` et des sessions en base) ; une connexion à la base ; un fichier est tenu en mémoire le temps de l'écrire (25 Mio au plus, dans le budget) ; PostgreSQL sans TLS.
- **Le module `transport`** (CBOR, versions, bornes, débit, TLS) n'utilise rien du reste de la crate : il deviendra une crate commune avec le mode serveur (ESC-451) quand celui-ci aura son transport.
