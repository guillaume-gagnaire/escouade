# Installer le serveur d’équipe

Pour qui héberge le serveur d’une équipe : l’installer (image, Coolify, binaire signé ou systemd), créer l’équipe, choisir la base et le stockage, le mettre derrière TLS, le sauvegarder, le mettre à jour et le surveiller.

> [!WARNING]
> Le serveur d’équipe arrive avec la 2.3, d’abord en bêta. Chaque version d’Escouade publie ses binaires signés et son image, à son numéro : pendant la bêta, prends l’étiquette `beta` (ou `2.3.0-beta.1`), car `latest` ne désigne que la dernière version stable. Les membres de l’équipe ont besoin de la 2.3 (bêta comprise) : la 2.2 ne connaît pas les équipes.

## Ce que fait le serveur

`escouade-team-server` garde, numérote et diffuse ce que les appareils de l’équipe lui envoient, chiffré de bout en bout. Il n’a aucune clé de contenu et ne lance rien : ni agent, ni commande, ni plugin. Ce qu’il voit est détaillé dans [le guide du RSSI](team/security#ce-que-voit-le-serveur).

C’est un programme à part du mode serveur d’Escouade, qui lance des agents et ne s’expose jamais. Le serveur d’équipe, lui, doit être joignable de tous les membres, en HTTPS.

## Les prérequis

- Une machine Linux joignable de tous les membres, et un nom de domaine qui pointe vers elle (`team.exemple.fr`).
- Pour le compose d’exemple : Docker avec Compose, et les ports 80 et 443 ouverts (Caddy obtient le certificat).
- Pour le binaire : Linux x64 ou arm64 (glibc 2.35 ou plus récent : Debian 12, Ubuntu 22.04…). Pour le construire toi-même : la chaîne Rust du dépôt (`src-tauri/rust-toolchain.toml`).
- En option, une base PostgreSQL et un stockage compatible S3 (MinIO, Garage, AWS).
- Côté membres : Escouade joint un serveur en `https://` ; en `http://` seulement sur la machine même (`127.0.0.1`, `localhost`), pour un essai.

## Ce qui est publié

Chaque version d’Escouade, sur [sa page de versions](https://github.com/guillaume-gagnaire/escouade/releases), publie le serveur d’équipe pour Linux x64 et arm64 :

| Fichier | Ce que c’est |
|---|---|
| `escouade-team-server-<version>-linux-x64.tar.gz`, `…-linux-arm64.tar.gz` | Le programme, sa licence et les exemples de déploiement (`deploy/` : le service systemd, le compose avec Caddy, le compose de Coolify). |
| `….tar.gz.sha256` | Son SHA-256. |
| `….tar.gz.sig` | Sa signature, par la clé des mises à jour d’Escouade (minisign). |
| `ghcr.io/guillaume-gagnaire/escouade/escouade-team-server` | L’image (x64 et arm64), étiquetée de la version, de `latest` pour une version stable seulement, de `beta` pour une bêta. |

Chaque archive et l’image portent une attestation de provenance (GitHub, Sigstore) : `gh attestation verify <fichier> --repo guillaume-gagnaire/escouade`, ou `gh attestation verify oci://ghcr.io/guillaume-gagnaire/escouade/escouade-team-server:<version> --repo guillaume-gagnaire/escouade` pour l’image.

Avant l’envoi, le Release essaie chaque binaire dans un conteneur Debian nu : sa version, `init`, `/healthz` sur `127.0.0.1`, un client trop ancien refusé, un arrêt propre.

## Le binaire

Avec l’archive de ta machine (ici x64) :

```sh
v=2.3.0-beta.1
curl -fLO https://github.com/guillaume-gagnaire/escouade/releases/download/v$v/escouade-team-server-$v-linux-x64.tar.gz
curl -fLO https://github.com/guillaume-gagnaire/escouade/releases/download/v$v/escouade-team-server-$v-linux-x64.tar.gz.sha256
sha256sum -c escouade-team-server-$v-linux-x64.tar.gz.sha256
tar -xzf escouade-team-server-$v-linux-x64.tar.gz
# le programme : escouade-team-server/escouade-team-server, les exemples : escouade-team-server/deploy/
```

Pour le construire depuis le dépôt d’Escouade : `cd src-tauri && cargo build --release -p escouade-team-server` (le binaire : `src-tauri/target/release/escouade-team-server`).

`escouade-team-server --help`, ou le programme lancé sans argument, liste les commandes ; `escouade-team-server init --help` (de même `serve --help`, `recovery-token --help`, `drop-entry --help`, ou `help serve`) donne les options d’une commande, leurs variables d’environnement et leurs valeurs par défaut, sans rien créer ni écouter. `--version` donne la version. Une option inconnue, ou qui n’est pas celle de la commande, est refusée (code de sortie 2).

## Les commandes

| Commande | Ce qu’elle fait |
|---|---|
| `escouade-team-server init` | Crée la base si elle n’existe pas, puis affiche un jeton à usage unique qui crée une équipe. Relancée, elle donne un autre jeton, pour une autre équipe sur le même serveur. |
| `escouade-team-server serve` | Sert, jusqu’à `Ctrl+C` ou l’arrêt du service. |
| `escouade-team-server recovery-token --team <identifiant>` | Affiche un jeton à usage unique, valable 7 jours au plus, pour le détenteur de la clé de secours d’une équipe dont tous les administrateurs ont perdu leurs appareils (voir [Récupérer une équipe](#recuperer-une-equipe)). |
| `escouade-team-server drop-entry --team <identifiant> --stream team --seq <n>` | Retire une entrée qui bloque l’équipe ou un projet (`--project <identifiant>`), après confirmation, et la note dans l’audit de la base (voir [Dégeler une équipe ou un projet](#degeler-une-equipe-ou-un-projet)). |

Toutes prennent les mêmes options de base et de fichiers : passe à `init`, `recovery-token` et `drop-entry` les mêmes que celles de `serve`.

## Les options

Chaque option a sa variable d’environnement ; l’option passe devant la variable. Une option s’écrit `--listen 0.0.0.0:8443` ou `--listen=0.0.0.0:8443`. Une variable vide compte comme absente.

| Option | Variable | Par défaut | Ce qu’elle règle |
|---|---|---|---|
| `--data <dossier>` | `ESCOUADE_TEAM_DATA` | `./data` | Le dossier de la base SQLite (`team.db`) et des fichiers (`files/`). |
| `--database <adresse>` | `ESCOUADE_TEAM_DATABASE_URL` | SQLite dans `--data` | Une base PostgreSQL : `postgres://…` ou `postgresql://…`. |
| `--files <dossier>` | `ESCOUADE_TEAM_FILES` | `<data>/files` | Le dossier des fichiers chiffrés. |
| `--s3-endpoint <adresse>` | `ESCOUADE_TEAM_S3_ENDPOINT` | aucun | Les fichiers dans un seau S3, adressé par chemin (`<adresse>/<seau>/<préfixe><clé>`). |
| `--s3-bucket <nom>` | `ESCOUADE_TEAM_S3_BUCKET` | aucun | Le seau, obligatoire avec S3. |
| `--s3-region <nom>` | `ESCOUADE_TEAM_S3_REGION` | `us-east-1` | La région. |
| `--s3-prefix <texte>` | `ESCOUADE_TEAM_S3_PREFIX` | vide | Mis devant chaque clé. |
| aucune | `ESCOUADE_TEAM_S3_ACCESS_KEY`, `ESCOUADE_TEAM_S3_SECRET_KEY` | aucune | Les clés de S3, seulement par l’environnement, jamais en argument. |
| `--listen <adresse:port>` | `ESCOUADE_TEAM_LISTEN` | `127.0.0.1:8443` | Où `serve` écoute. |
| `--tls-cert <pem>`, `--tls-key <pem>` | `ESCOUADE_TEAM_TLS_CERT`, `ESCOUADE_TEAM_TLS_KEY` | aucun | TLS par le serveur lui-même ; les deux vont ensemble. Sans eux, mets un proxy inverse devant. |
| `--trust-proxy` | `ESCOUADE_TEAM_TRUST_PROXY=1` | éteint | L’adresse du client est la dernière de `X-Forwarded-For`, celle que le proxy a vue. |
| `--metrics-listen <adresse:port>` | `ESCOUADE_TEAM_METRICS_LISTEN` | éteint | Les métriques Prometheus sur `/metrics`, à leur propre adresse. |
| `--max-file <octets>` | `ESCOUADE_TEAM_MAX_FILE` | `26214400` (25 Mio) | La taille maximale d’un fichier chiffré. |
| `--team-quota <octets>` | `ESCOUADE_TEAM_QUOTA` | `2147483648` (2 Gio) | Ce qu’une équipe garde en tout : ses flux et ses fichiers. |
| aucune | `RUST_LOG` | `info` | Le niveau du journal. |

`ESCOUADE_TEAM_TRUST_PROXY` vaut `1` ou `true`. `recovery-token` et `drop-entry` lisent aussi l’identifiant de l’équipe dans `ESCOUADE_TEAM_ID`.

## Avec Docker et Caddy

Le compose d’exemple (`deploy/docker-compose.yml` de l’archive, `crates/escouade-team-server/deploy/` dans le dépôt, avec son `Caddyfile`) lance l’image publiée et Caddy devant elle, qui obtient et renouvelle le certificat. Le serveur n’est publié que sur le réseau du compose : seul Caddy l’atteint, WebSocket compris.

```sh
cd escouade-team-server/deploy
export ESCOUADE_TEAM_DOMAIN=team.exemple.fr   # le nom que joignent les membres, pointé vers cette machine
export ESCOUADE_TEAM_TAG=beta                 # pendant la bêta ; latest (par défaut) une fois la 2.3.0 sortie
docker compose run --rm team-server init      # affiche le jeton qui crée l’équipe, une fois
docker compose up -d
```

- `ESCOUADE_TEAM_TAG` choisit l’image : `latest` par défaut (la dernière version stable), `beta` (la dernière bêta) ou une version (`2.3.0-beta.1`).
- Pour construire l’image depuis les sources à la place, le compose a les lignes `build:` en commentaire.

- Les données sont dans le volume `team-data` (la base SQLite et les fichiers).
- Les métriques écoutent sur le port 9464 du réseau du compose, sans être publiées.
- Pour PostgreSQL ou S3, le compose a les lignes en commentaire : la variable `ESCOUADE_TEAM_DATABASE_URL` et le service `postgres`, les variables `ESCOUADE_TEAM_S3_*`.

## Avec Coolify

Le compose de Coolify (`deploy/coolify.yml` de l’archive, `crates/escouade-team-server/deploy/coolify.yml` dans le dépôt) se colle tel quel dans une ressource. Il ne publie aucun port : le proxy de Coolify (Traefik) tient le TLS et passe HTTPS et le WebSocket au serveur. Les exemples nomment le domaine `team.exemple.fr` : mets le tien, pointé vers la machine de Coolify.

1. **La ressource.** Dans Coolify, ton projet › « + New » › « Docker Compose Empty », puis colle le fichier (ou prends le dépôt d’Escouade comme source, avec ce chemin).
2. **Le domaine.** Dans la ressource, service `team` › « Domains » : `https://team.exemple.fr`. Coolify part de `SERVICE_FQDN_TEAM_8443`, qui dit le port du serveur : garde-le, Traefik mène le domaine au port `8443` du conteneur. Le `https://` fait demander le certificat à Let’s Encrypt, qui doit joindre la machine sur les ports 80 et 443.
3. **L’étiquette de l’image.** Pendant la bêta, dans l’onglet des variables d’environnement, `ESCOUADE_TEAM_TAG` à `beta`. Sans elle, l’image est `latest`, qui ne désigne qu’une version stable : avant la 2.3.0, il n’y en a pas, et le déploiement échoue.
4. **Le déploiement.** « Deploy ». Le serveur crée sa base au démarrage. `https://team.exemple.fr/healthz` doit répondre `ok`.
5. **Le jeton de création.** Dans la ressource › Terminal, conteneur `team` : `escouade-team-server init`. Il affiche, une fois, le jeton qui crée l’équipe, valable 24 heures et pour un seul usage (avec la clé publique de l’audit du serveur). Le conteneur a déjà `ESCOUADE_TEAM_DATA=/data` : pas d’option à ajouter.
6. **L’équipe.** Dans Escouade, « Créer une équipe » (voir [Créer l’équipe](#creer-l-equipe)) : l’adresse `https://team.exemple.fr`, le jeton dans « Jeton de création », un nom. Les membres joignent ensuite la même adresse.

Le conteneur tourne en lecture seule, sans capacité, sous son propre utilisateur ; seul `/data` (le volume `team-data`) est écrit. `ESCOUADE_TEAM_TRUST_PROXY=1` y est mis : Traefik est le seul à joindre le serveur.

**Ce qui survit à un redémarrage.** Tout ce qui est dans le volume `team-data` : la base, les fichiers chiffrés, la clé de l’audit. Il tient à un redémarrage, à un « Redeploy » et à une nouvelle image. `/tmp` (les fichiers temporaires de SQLite) est en mémoire, et les sessions des membres aussi : leurs apps se reconnectent d’elles-mêmes. Deux gestes effacent tout : supprimer la ressource en cochant la suppression de ses volumes, ou `docker volume rm` du volume. Pour le sauvegarder, arrête la ressource (« Stop »), puis copie le volume depuis le terminal du serveur (`docker volume ls --format '{{.Name}}' | grep team-data` donne son nom, préfixé par Coolify), comme dans [Sauvegarder et restaurer](#sauvegarder-et-restaurer).

**Quand ça ne marche pas.**

- **Le déploiement échoue sur l’image** (`manifest unknown`, `not found`) : `ESCOUADE_TEAM_TAG` manque ou nomme une version qui n’existe pas. Mets `beta`, ou la version exacte (`2.3.0-beta.3`).
- **Le navigateur dit que le certificat ne vaut pas, ou rien ne répond** : le domaine ne pointe pas encore vers la machine, les ports 80 et 443 sont fermés, ou « Domains » est en `http://`. Le journal du proxy de Coolify dit ce que répond Let’s Encrypt.
- **« Ce jeton n’est pas (ou plus) valable » dans « Créer une équipe »** : le jeton a déjà servi, ou a plus de 24 heures. Relance `escouade-team-server init` pour un nouveau jeton.
- **« Mets Escouade à jour » ou « le serveur d’équipe est trop ancien »** : l’app et le serveur n’ont plus de version du protocole en commun (voir [Mettre à jour](#mettre-a-jour)).
- **« Cette fonction demande un serveur d’équipe plus récent »** : l’app est plus récente que le serveur et s’en sert, mais cette fonction n’existe pas encore sur lui. Mets le serveur à jour pour l’avoir ; le reste marche.

## Avec systemd

`crates/escouade-team-server/deploy/escouade-team-server.service` lance le serveur sous son propre utilisateur, distinct de tout mode serveur d’Escouade, dans un bac à sable systemd (`ProtectSystem=strict`, aucune capacité, `MemoryDenyWriteExecute`, filtre d’appels système). Il écoute sur `127.0.0.1:8443`, derrière un proxy inverse sur la même machine, et ses métriques sur `127.0.0.1:9464`.

```sh
sudo install -m 0755 escouade-team-server /usr/local/bin/
sudo useradd --system --home-dir /var/lib/escouade-team-server --shell /usr/sbin/nologin escouade-team
sudo install -m 0644 escouade-team-server.service /etc/systemd/system/
sudo install -d -o escouade-team -m 0700 /var/lib/escouade-team-server
sudo -u escouade-team ESCOUADE_TEAM_DATA=/var/lib/escouade-team-server escouade-team-server init
sudo systemctl daemon-reload && sudo systemctl enable --now escouade-team-server
```

Les clés de S3 vont dans un fichier que seul root lit, nommé par `EnvironmentFile=` (la ligne est en commentaire dans le fichier du service).

## Créer l’équipe

1. Lance `init` : il affiche un jeton, une seule fois. Garde-le secret jusqu’à son usage.
2. Le premier administrateur ouvre Escouade, « Rejoindre ou créer une équipe… » de l’accueil (avec des projets : « Équipes… » du bouton « + » de la barre des projets, ou Aide › « À découvrir »), puis « Créer une équipe ».
3. Il y met l’adresse du serveur, le jeton (« Jeton de création ») et un nom. Escouade crée l’équipe, puis lui montre sa clé de secours de 24 mots et l’empreinte de l’équipe en six mots (voir [Rejoindre une équipe](team/join)). La tuile de l’équipe arrive dans la barre des projets.
4. Il partage ses projets, chacun par le bouton « Partager » de sa barre de titre, puis invite les membres : « Inviter dans Acme » de la bulle d’un projet partagé avec Acme, ou « Inviter… » dans Membres (voir [Partager un projet](team/join#partager-un-projet) et [Inviter](team/join#inviter)).

Le jeton ne sert qu’une fois. Pour une autre équipe sur le même serveur, relance `init`.

## La base de données

- **SQLite, par défaut** : `team.db` dans `--data`, en WAL (les fichiers `team.db-wal` et `team.db-shm` sont là tant que le serveur tourne).
- **PostgreSQL** : `--database postgres://utilisateur:motdepasse@hôte/base`. La connexion se fait sans TLS : mets la base à côté du serveur (le réseau du compose, une socket Unix, un VPN). Le fichier du service donne l’exemple d’une socket Unix : `postgres://team@/team?host=/run/postgresql`.

Au démarrage, le serveur crée ce qui manque à sa base.

## Les fichiers

Les documents et les images chiffrés vont, par défaut, sur le disque (`<data>/files`, ou `--files`). Avec `--s3-endpoint` et `--s3-bucket`, ils vont dans un seau S3 adressé par chemin : MinIO, Garage, AWS. Chaque fichier est rangé sous `<équipe>/<fichier>`, en hexadécimal, sans nom ni type.

Aujourd’hui, l’app n’y dépose aucun fichier : la spec, les décisions et les documents restent dans le dépôt de chaque projet.

## TLS et le proxy inverse

Les membres joignent le serveur en HTTPS. Deux façons, et **la première est celle à garder** pour un serveur joignable depuis Internet : un proxy (Caddy, Traefik) encaisse d’abord les connexions lentes ou trop nombreuses, avec ses propres délais, avant que le serveur ait à les borner lui-même (voir *Les défenses en place*).

- **Un proxy inverse** (Caddy, Traefik, nginx) tient TLS et passe les requêtes au serveur, qui écoute sur `127.0.0.1` ou sur le réseau du compose. Mets `--trust-proxy` pour que la limite de débit compte par adresse de client, et non par adresse du proxy. Le proxy doit :
  - passer le WebSocket de `/v1/live` (la diffusion en direct) ;
  - ajouter l’adresse du client à `X-Forwarded-For` ;
  - laisser passer des corps jusqu’à la taille maximale d’un fichier (25 Mio par défaut).

  Le `Caddyfile` d’exemple, en quelques lignes, fait tout cela. Le dépôt ne donne pas de configuration pour nginx.
- **Le serveur lui-même**, par rustls : `--tls-cert` et `--tls-key`, des fichiers PEM lisibles par l’utilisateur du service. Le certificat est lu au démarrage : après un renouvellement, redémarre le serveur. À réserver à un réseau privé (un VPN, Tailscale) : exposé seul sur Internet, le serveur n’a que ses propres bornes devant les connexions d’un inconnu.

N’active `--trust-proxy` que derrière un proxy qui est le seul à joindre le serveur : sinon un client choisirait l’adresse que compte la limite de débit.

## Les défenses en place

- Toutes les routes demandent une session, sauf `/healthz`, l’inscription par un jeton, les deux temps du défi signé, la page d’un lien d’invitation et le côté du nouvel appareil dans l’appairage par code court.
- Une limite de débit par adresse (30 requêtes par seconde, 120 d’un coup) et par appareil (20 par seconde, 80 d’un coup). Une adresse IPv6 compte par son préfixe /64. Au-delà : `429` et `Retry-After`.
- Des tailles bornées partout : 1 Mio par entrée d’un flux, 25 Mio par fichier, 2 Gio par équipe, 500 appareils et 10 000 projets par équipe, 4 connexions en direct par appareil, 64 Kio d’en-têtes lus en 15 secondes.
- **Des délais** : un corps arrive en entier en 30 secondes, plus le temps de sa longueur à 64 Kio par seconde (environ 7 minutes pour un fichier de 25 Mio), sinon `408` et la connexion se ferme ; une connexion où rien ne passe pendant 60 secondes se ferme.
- **Un nombre de connexions plafonné** : 8 192 ouvertes à la fois, et 512 d’une même adresse (une adresse IPv6 par son /64). Au-delà, une nouvelle connexion est fermée aussitôt, et comptée dans les métriques. Derrière un proxy (`--trust-proxy`), seul le plafond global tient, puisque toutes les connexions viennent du proxy.
- **Les défis et les sessions** : deux défis en attente au plus par appareil (un nouveau prend la place du plus ancien), 1 024 par équipe, huit sessions ouvertes par appareil. Un appareil, ou une équipe, qui en demande sans fin n’empêche pas les autres équipes de se connecter.
- **L’appairage par code court** : un créneau parmi 33 millions (les 5 premiers caractères du code de 10), une limite de débit par adresse pour lire un créneau et y faire son essai (10 d’un coup, puis un toutes les 5 secondes), et la réponse ne se prend qu’avec le jeton que rend l’essai.

## Sauvegarder et restaurer

Sauvegarde ensemble la base et les fichiers :

- avec SQLite et le disque : le dossier `--data` entier (le volume `team-data` du compose, `/var/lib/escouade-team-server` avec systemd) ;
- avec PostgreSQL : la base, par ses outils ;
- avec S3 : le seau.

Pour une copie cohérente de SQLite, arrête le serveur, copie le dossier (avec `team.db-wal` s’il est là), puis relance-le. Pour restaurer, arrête le serveur, remets le dossier, relance-le.

Une sauvegarde ne contient que des octets chiffrés et les métadonnées listées dans [le guide du RSSI](team/security#ce-que-voit-le-serveur) : elle est peu sensible, et elle ne sert à rien sans les clés des membres, qui ne quittent jamais leurs appareils.

> [!WARNING]
> Chaque appareil retient ce qu’il a déjà lu de l’équipe. Une sauvegarde plus ancienne que ce qu’ont lu les membres leur montre un retour en arrière : leur app le dit (« Le serveur est revenu en arrière sur ce que cet appareil avait déjà lu. ») et cesse de lire l’équipe. Restaure donc la sauvegarde la plus récente, et ce que les membres ont écrit depuis est perdu pour le serveur.

## Récupérer une équipe

Si tous les administrateurs d’une équipe perdent leurs appareils, son propriétaire garde la clé de secours de 24 mots. Toi, l’hébergeur, tu lui donnes un jeton :

```sh
escouade-team-server recovery-token --team <identifiant> --data /var/lib/escouade-team-server
```

L’identifiant de l’équipe (32 chiffres hexadécimaux) est montré dans Escouade à la création de l’équipe (« Identifiant de l’équipe »). C’est aussi l’`id` de la clé `team` du `.escouade.yml` d’un projet partagé. Le jeton inscrit un appareil comme administrateur du serveur ; il ne donne aucune clé : les 24 mots les donnent. Le détenteur les tape dans « Récupérer une équipe », avec les six mots de l’équipe de la même feuille, l’adresse du serveur et le jeton.

Avec Docker : `docker compose run --rm team-server recovery-token --team <identifiant>`.

## Dégeler une équipe ou un projet

Le serveur garde le premier commit d’une époque sans pouvoir le lire. Si ce commit ne s’ouvre pas sur les appareils (des octets quelconques, ou un commit contraire aux règles de l’équipe), l’équipe, ou le projet, est gelée : les apps des membres disent qu’elles ne lisent plus l’équipe, et l’administrateur ne peut ni retirer le membre en cause ni changer les clés. Quand un administrateur te le signale, avec le numéro de l’entrée en cause, retire-la :

```sh
escouade-team-server drop-entry --team <identifiant> --stream team --seq <n> --data /var/lib/escouade-team-server
```

Pour le flux d’un projet : `--project <identifiant du projet>` au lieu de `--stream team` ; pour un flux propre à l’équipe, son nom (`--stream escouade/setting`). La commande montre l’entrée (son genre, son époque, l’appareil qui l’a écrite, sa date, sa taille, son empreinte) et demande de taper `yes` ; `--yes` s’en passe, `--by <nom>` dit qui la retire (le nom du compte sinon). Sans `--team`, elle ne fait rien. Avec Docker : `docker compose run --rm team-server drop-entry --team <identifiant> --stream team --seq <n>`.

- **Un commit doit être le dernier de son flux** : son époque redevient libre, et l’administrateur peut retirer le membre ou changer les clés. Si plusieurs commits illisibles se suivent, retire-les du plus récent au plus ancien.
- **L’audit** reste dans la base (table `dropped_entries`) : qui, quand, quel flux, quel numéro, l’empreinte de l’entrée retirée, jamais son contenu. `drop-entry --team <identifiant> --list` le relit. Le journal du serveur n’en garde qu’une ligne, sans identifiant.
- **Les appareils voient le trou** et lisent la suite ; les administrateurs le voient en tête de Membres, dans la fenêtre de l’équipe (« Entrées retirées par l’opérateur du serveur »).

> [!WARNING]
> Ne retire que l’entrée qui bloque. Retirer un commit que des appareils ont lu leur montre une fourche ; retirer une opération valide d’un projet fait refuser les suivantes de son appareil ; retirer une entrée d’un administrateur (liste des projets, réglages imposés, store privé) l’efface pour tous. La commande ne lit ni ne rend une entrée : le serveur n’a que des octets chiffrés.

## Mettre à jour

1. Sauvegarde la base et les fichiers.
2. Prends la nouvelle version : `docker compose pull` (l’étiquette de `ESCOUADE_TEAM_TAG`), « Redeploy » dans Coolify, ou l’archive de la nouvelle version (vérifie son SHA-256).
3. Redémarre : `docker compose up -d`, ou remplace le binaire et `sudo systemctl restart escouade-team-server`.

Les sessions et les connexions en direct sont en mémoire : au redémarrage, les apps des membres se reconnectent et signent une nouvelle session d’elles-mêmes.

**La poignée de main des versions.** L’app et le serveur ne comparent pas leurs numéros de version, mais celui de leur protocole (`Escouade-Protocol`, aujourd’hui `1`) : tant qu’il ne change pas, une app et un serveur de versions différentes se parlent, dans un sens comme dans l’autre. Chacun dit aussi le plus ancien protocole qu’il parle encore (`Escouade-Protocol-Min`) :

- une app plus récente parle au serveur dans le protocole de celui-ci, tant qu’elle le parle encore ; une fonction que le serveur n’a pas encore se dit en attente de sa mise à jour ;
- une app plus ancienne que ce que le serveur sert est refusée, et dit « Mets Escouade à jour » ;
- une app qui ne parle plus le protocole du serveur dit que le serveur d’équipe est trop ancien et que son administrateur doit le mettre à jour.

Le serveur n’a donc pas à suivre chaque version de l’app : mets-le à jour quand une fonction nouvelle le demande.

## Surveiller

- **`/healthz`** répond `200` et `ok` quand la base répond, `503` et `base unavailable` sinon. Elle se passe de la poignée de main des versions : un sondeur la joint sans en-tête.
- **Les métriques** Prometheus, sur `/metrics` à l’adresse de `--metrics-listen` seulement, jamais à l’adresse exposée : les requêtes par méthode, modèle de route et statut, les connexions et les sessions refusées, les connexions fermées aussitôt faute de place, les refus de la limite de débit, les entrées et les fichiers écrits et leurs octets, les commits refusés parce que leur époque était prise, les trames envoyées en direct, les nombres d’équipes, d’appareils et d’appareils révoqués, les connexions en direct. Aucun identifiant d’équipe, de projet ni d’appareil.
- **Le journal** va sur la sortie d’erreur (`journalctl -u escouade-team-server`, `docker compose logs team-server`), au niveau de `RUST_LOG`. Une ligne par requête : la méthode, le modèle de la route (`/v1/projects/{project}/stream`), le statut et la durée. Jamais un identifiant, une adresse IP, un jeton ni un contenu. Le journal de ton proxy inverse, lui, garde les adresses des clients : règle sa durée de conservation.

## Ce qui n’est pas encore là

- Le lien de création de l’équipe affiché par `init` : aujourd’hui, le jeton se colle dans Escouade (à venir).
- Les rôles propriétaire et lecteur sur le serveur, qui ne connaît que administrateur et membre (à venir).
- Les droits par projet sur le serveur : il sert un projet à tout appareil de l’équipe, et seul le chiffrement protège un projet gardé à quelques membres (à venir).
- Plusieurs serveurs sur une même base : les sessions, les défis, les limites de débit et la diffusion sont en mémoire, un seul processus sert.
