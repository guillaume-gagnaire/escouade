# Installer un serveur d’équipe

Pour qui héberge un serveur d’équipe : le lancer, le prendre et créer ses équipes depuis Escouade, sans console ; https, le certificat, les sauvegardes, les mises à jour et la surveillance.

> [!WARNING]
> Le serveur d’équipe arrive avec la 2.3, d’abord en bêta. Pendant la bêta, prends l’étiquette `beta` de l’image : `latest` ne désigne que la dernière version stable. Les membres ont besoin de la 2.3, bêta comprise : la 2.2 ne connaît pas les équipes.

## Ce que fait le serveur

`escouade-team-server` garde, numérote et diffuse ce que les appareils de l’équipe lui envoient, chiffré de bout en bout. Il n’a aucune clé de contenu et ne lance rien : ni agent, ni commande, ni plugin. Ce qu’il voit est détaillé dans [le guide du RSSI](team/security#ce-que-voit-le-serveur).

Un serveur porte autant d’équipes que tu veux, fermées les unes aux autres. Ce n’est pas [le serveur d’exécution](server), où tournent des agents : ce sont deux programmes, à deux adresses.

## En deux étapes

1. **Le lancer**, par l’une des voies du tableau. Sa base se crée au premier démarrage.
2. **Le prendre** depuis Escouade : Réglages › Serveurs › « Ajouter un serveur », son adresse `https://…`, puis « Prendre le serveur ». Le poste qui le prend en est le propriétaire. « Créer une équipe » suit.

Aucune commande à taper dans le serveur.

| Voie | Pour qui | Le certificat |
|---|---|---|
| [« Installer un serveur »](#avec-coolify) dans Escouade | tu as un Coolify et un jeton de son API | celui de Coolify avec un domaine, sinon [celui du serveur](#https-et-le-certificat) |
| [Le compose de Coolify](#coller-le-compose-soi-meme), collé à la main | tu as un Coolify, sans donner de jeton à Escouade | celui de Coolify |
| [Docker et Caddy](#avec-docker-et-caddy) | tu as Docker et un domaine | celui de Caddy |
| [L’image seule](#sans-domaine-sur-un-reseau-interne) | un réseau interne, sans domaine | celui du serveur |
| [systemd](#avec-systemd) | une machine Linux sans Docker | un proxy, le tien ou celui du serveur |

## Les prérequis

- Une machine Linux joignable de tous les membres. Un nom de domaine qui pointe vers elle (`team.exemple.fr`) est préférable ; sur un réseau interne, son adresse suffit.
- Pour le compose d’exemple : Docker avec Compose, et les ports 80 et 443 ouverts (Caddy obtient le certificat).
- Pour le binaire : Linux x64 ou arm64 (glibc 2.35 ou plus récent : Debian 12, Ubuntu 22.04…). Pour le construire toi-même : la chaîne Rust du dépôt (`src-tauri/rust-toolchain.toml`).
- En option, une base PostgreSQL et un stockage compatible S3 (MinIO, Garage, AWS).
- **https est obligatoire** : Escouade refuse une adresse `http://`, sauf sur la machine même (`127.0.0.1`, `localhost`), pour un essai.

## Ce qui est publié

Chaque version d’Escouade, sur [sa page de versions](https://github.com/guillaume-gagnaire/escouade/releases), publie le serveur d’équipe pour Linux x64 et arm64 :

| Fichier | Ce que c’est |
|---|---|
| `escouade-team-server-<version>-linux-x64.tar.gz`, `…-linux-arm64.tar.gz` | Le programme, sa licence et les exemples de déploiement (`deploy/` : le service systemd, le compose avec Caddy, le compose de Coolify). |
| `….tar.gz.sha256` | Son SHA-256. |
| `….tar.gz.sig` | Sa signature, par la clé des mises à jour d’Escouade (minisign). |
| `ghcr.io/guillaume-gagnaire/escouade/escouade-team-server` | L’image (x64 et arm64), étiquetée de la version, de `latest` pour une version stable seulement, de `beta` pour une bêta. |

Chaque archive et l’image portent une attestation de provenance (GitHub, Sigstore) : `gh attestation verify <fichier> --repo guillaume-gagnaire/escouade`, ou `gh attestation verify oci://ghcr.io/guillaume-gagnaire/escouade/escouade-team-server:<version> --repo guillaume-gagnaire/escouade` pour l’image.

Avant l’envoi, chaque binaire est essayé dans un conteneur Debian nu : sa version, son démarrage, `/healthz`, un client trop ancien refusé, un arrêt propre.

## Les lignes de la prise

« Installer un serveur » les pose pour toi sur Coolify. Ailleurs, la même page te donne les deux premières sous « Pas de Coolify ? », à poser dans la configuration **avant** le premier démarrage.

| Variable | Ce que c’est | Sans elle |
|---|---|---|
| `ESCOUADE_OWNER` | La clé publique de ton poste : lui seul peut prendre le serveur. Ce n’est pas un secret. Aussi `--owner`. | Le serveur écrit un code de prise dans son journal, à coller dans Escouade. |
| `ESCOUADE_CLAIM_KEY` | Un **secret** qui sert une fois : il prouve à Escouade le certificat propre du serveur. Retire la ligne une fois le serveur pris. | Escouade demande l’empreinte du certificat, écrite dans le journal. Inutile derrière un proxy. |
| `ESCOUADE_TLS_NAMES` | Les noms et adresses du certificat propre, séparés par des virgules (`team.interne,10.0.0.12`). | Le nom de la machine, la boucle locale et ses adresses sortantes. |

**Sans `ESCOUADE_OWNER`**, le journal donne une ligne à chaque démarrage, tant que personne n’a pris le serveur :

```text
Code de prise : H4NQ-7X2K-PM · AB3D-EF5G-HJ6K-MN7P
```

Colle-la entière dans « Prendre le serveur » : la première moitié est le code, la seconde l’empreinte du certificat, qu’Escouade compare avant d’envoyer le code. Un essai par minute, et une pause de 15 minutes après cinq codes faux.

**Le propriétaire a perdu tous ses appareils ?** Mets la clé d’un autre poste dans `ESCOUADE_OWNER` et redémarre : lui seul peut alors reprendre le serveur. Les équipes et les opérateurs restent.

## Le binaire

Avec l’archive de ta machine (ici x64) :

```sh
v=2.3.0-beta.24   # la version voulue
curl -fLO https://github.com/guillaume-gagnaire/escouade/releases/download/v$v/escouade-team-server-$v-linux-x64.tar.gz
curl -fLO https://github.com/guillaume-gagnaire/escouade/releases/download/v$v/escouade-team-server-$v-linux-x64.tar.gz.sha256
sha256sum -c escouade-team-server-$v-linux-x64.tar.gz.sha256
tar -xzf escouade-team-server-$v-linux-x64.tar.gz
# le programme : escouade-team-server/escouade-team-server, les exemples : escouade-team-server/deploy/
```

Pour le construire depuis le dépôt d’Escouade : `cd src-tauri && cargo build --release -p escouade-team-server` (le binaire : `src-tauri/target/release/escouade-team-server`).

`escouade-team-server --help` liste les commandes ; `escouade-team-server serve --help` donne les options de l’une d’elles, leurs variables d’environnement et leurs valeurs par défaut, sans rien créer ni écouter. `--version` donne la version. Une option inconnue, ou qui n’est pas celle de la commande, est refusée (code de sortie 2).

## Les commandes

`serve` suffit. Les autres font à la console ce que [« Gérer le serveur »](#gerer-le-serveur) fait dans Escouade, pour qui a la main sur la machine.

| Commande | Ce qu’elle fait |
|---|---|
| `escouade-team-server serve` | Crée la base si elle n’existe pas, puis sert, jusqu’à `Ctrl+C` ou l’arrêt du service. |
| `escouade-team-server recovery-token --team <identifiant>` | Affiche un jeton à usage unique, valable 7 jours au plus, pour [récupérer une équipe](#recuperer-une-equipe). |
| `escouade-team-server drop-entry --team <identifiant> --stream team --seq <n>` | Retire une entrée qui bloque l’équipe ou un projet (`--project <identifiant>`), après confirmation (voir [Dégeler une équipe ou un projet](#degeler-une-equipe-ou-un-projet)). |
| `escouade-team-server audit-key` | Affiche la clé publique qui signe [l’audit](team/audit). |
| `escouade-team-server apply-update` | Installe la mise à jour qu’Escouade a déposée, sa signature vérifiée. L’unité systemd fournie la lance avant chaque démarrage. |

Passe-leur les mêmes options de base et de fichiers qu’à `serve`.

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
| `--owner <ligne>` | `ESCOUADE_OWNER` | aucune | Le poste qui pourra prendre le serveur (voir [Les lignes de la prise](#les-lignes-de-la-prise)). |
| `--listen <adresse:port>` | `ESCOUADE_TEAM_LISTEN` | `127.0.0.1:8443` | Où `serve` écoute. Au-delà de la boucle locale, en https, sauf derrière un proxy. |
| `--tls-cert <pem>`, `--tls-key <pem>` | `ESCOUADE_TEAM_TLS_CERT`, `ESCOUADE_TEAM_TLS_KEY` | aucun | Ton certificat, servi par le serveur lui-même ; les deux vont ensemble. Sans eux ni proxy, il sert le sien. |
| `--behind-proxy` | `ESCOUADE_TEAM_BEHIND_PROXY=1` | éteint | Un proxy tient https : le serveur lui parle en http. |
| `--trust-proxy` | `ESCOUADE_TEAM_TRUST_PROXY=1` | éteint | Comme `--behind-proxy`, et l’adresse du client est la dernière de `X-Forwarded-For`, celle que le proxy a vue. |
| `--metrics-listen <adresse:port>` | `ESCOUADE_TEAM_METRICS_LISTEN` | éteint | Les métriques Prometheus sur `/metrics`, à leur propre adresse. |
| `--max-file <octets>` | `ESCOUADE_TEAM_MAX_FILE` | `26214400` (25 Mio) | La taille maximale d’un fichier chiffré. |
| `--team-quota <octets>` | `ESCOUADE_TEAM_QUOTA` | `2147483648` (2 Gio) | Ce qu’une équipe garde en tout : ses flux et ses fichiers. Une petite réserve au-delà laisse un administrateur retirer quelqu’un d’une équipe pleine. |
| `--accounts-per-hour <n>` | `ESCOUADE_TEAM_ACCOUNTS_PER_HOUR` | `5` | Les comptes créés par heure et par adresse, avec un code d’équipe. À relever pour un bureau derrière une seule adresse. |
| `--requests-per-hour <n>` | `ESCOUADE_TEAM_REQUESTS_PER_HOUR` | `10` | Les demandes d’entrée par heure et par adresse. |
| `--teams-per-day <n>` | `ESCOUADE_TEAM_TEAMS_PER_DAY` | `3` | Les équipes créées par jour et par compte. |
| `--memory-budget <octets>` | `ESCOUADE_TEAM_MEMORY_BUDGET` | `268435456` (256 Mio) | Ce que le serveur tient en mémoire pour ses clients, avec une part par équipe : la moitié de la mémoire que tu lui donnes. |
| aucune | `RUST_LOG` | `info` | Le niveau du journal. |

Un interrupteur vaut `1` ou `true`. `recovery-token` et `drop-entry` lisent aussi l’identifiant de l’équipe dans `ESCOUADE_TEAM_ID`. Les options de l’audit sont dans [Brancher un SIEM](team/audit).

## Avec Docker et Caddy

Le compose d’exemple (`deploy/docker-compose.yml` de l’archive, `crates/escouade-team-server/deploy/` dans le dépôt, avec son `Caddyfile`) lance l’image publiée et Caddy devant elle, qui obtient et renouvelle le certificat. Le serveur n’est publié que sur le réseau du compose : seul Caddy l’atteint, WebSocket compris.

```sh
cd escouade-team-server/deploy
export ESCOUADE_TEAM_DOMAIN=team.exemple.fr   # le nom que joignent les membres, pointé vers cette machine
export ESCOUADE_TEAM_TAG=beta                 # pendant la bêta ; latest (par défaut) une fois la 2.3.0 sortie
export ESCOUADE_OWNER=escouade-owner:ed25519:…   # la ligne que donne Escouade
docker compose up -d
```

Puis, dans Escouade : « Ajouter un serveur », `https://team.exemple.fr`, « Prendre le serveur ». Sans `ESCOUADE_OWNER`, le code de prise est dans `docker compose logs team-server`.

- `ESCOUADE_TEAM_TAG` choisit l’image : `latest` par défaut (la dernière version stable), `beta` (la dernière bêta) ou une version (`2.3.0-beta.24`).
- Pour construire l’image depuis les sources à la place, le compose a les lignes `build:` en commentaire.
- Les données sont dans le volume `team-data` (la base SQLite et les fichiers).
- Les métriques écoutent sur le port 9464 du réseau du compose, sans être publiées.
- Pour PostgreSQL ou S3, le compose a les lignes en commentaire : la variable `ESCOUADE_TEAM_DATABASE_URL` et le service `postgres`, les variables `ESCOUADE_TEAM_S3_*`.

### Sans domaine, sur un réseau interne

L’image seule sert https par son propre certificat :

```sh
docker run -d --name escouade-team --restart unless-stopped \
  -p 8443:8443 -v team-data:/data --read-only --tmpfs /tmp --cap-drop ALL \
  -e ESCOUADE_TEAM_LISTEN=0.0.0.0:8443 -e ESCOUADE_TLS_NAMES=10.0.0.12 \
  -e ESCOUADE_OWNER=escouade-owner:ed25519:… -e ESCOUADE_CLAIM_KEY=… \
  ghcr.io/guillaume-gagnaire/escouade/escouade-team-server:beta
```

Dans Escouade, l’adresse est alors `https://10.0.0.12:8443`. Voir [https et le certificat](#https-et-le-certificat).

## Avec Coolify

**Depuis Escouade**, le plus court : Réglages › Serveurs › « Installer un serveur ».

1. Choisis « Serveur d’équipe », puis donne l’adresse `https://` de ton Coolify et un jeton de son API (Keys & Tokens › API tokens, droits `read`, `write` et `deploy`).
2. Donne un domaine qui pointe déjà vers la machine, ou laisse-le vide : le serveur a alors son propre certificat, sur le port 8443, à ouvrir dans le pare-feu.
3. « Installer ». Escouade crée la ressource dans le projet « Escouade » de Coolify, y inscrit ton poste, la déploie, attend sa réponse et prend le serveur. Chaque étape s’affiche ; une erreur dit quoi faire, et « Réessayer » reprend la ressource déjà créée.

Le jeton reste dans le trousseau de ton poste, ne part qu’à ce Coolify, et s’oublie une fois le serveur installé si tu laisses la case cochée.

### Coller le compose soi-même

Le compose de Coolify (`deploy/coolify.yml` de l’archive, `crates/escouade-team-server/deploy/coolify.yml` dans le dépôt) se colle tel quel dans une ressource. Il ne publie aucun port : le proxy de Coolify (Traefik) tient le TLS et passe HTTPS et le WebSocket au serveur. Les exemples nomment le domaine `team.exemple.fr` : mets le tien, pointé vers la machine de Coolify.

1. **La ressource.** Dans Coolify, ton projet › « + New » › « Docker Compose Empty », puis colle le fichier (ou prends le dépôt d’Escouade comme source, avec ce chemin).
2. **Le domaine.** Dans la ressource, service `team` › « Domains » : `https://team.exemple.fr`. Coolify part de `SERVICE_FQDN_TEAM_8443`, qui dit le port du serveur : garde-le. Le `https://` fait demander le certificat à Let’s Encrypt, qui doit joindre la machine sur les ports 80 et 443.
3. **Les variables d’environnement.** `ESCOUADE_OWNER` : la ligne que donne Escouade. Pendant la bêta, `ESCOUADE_TEAM_TAG` à `beta` : sans elle, l’image est `latest`, qui n’existe pas avant la 2.3.0.
4. **Le déploiement.** « Deploy ». Le serveur crée sa base au démarrage. `https://team.exemple.fr/healthz` doit répondre `ok`.
5. **La prise.** Dans Escouade : « Ajouter un serveur », `https://team.exemple.fr`, « Prendre le serveur ». Sans `ESCOUADE_OWNER`, le code de prise est dans la ressource › Logs.

Le conteneur tourne en lecture seule, sans capacité, sous son propre utilisateur ; seul `/data` (le volume `team-data`) est écrit. `ESCOUADE_TEAM_TRUST_PROXY=1` y est mis : Traefik est le seul à joindre le serveur.

**Ce qui survit à un redémarrage.** Tout ce qui est dans le volume `team-data` : la base, les fichiers chiffrés, la clé de l’audit. Il tient à un redémarrage, à un « Redeploy » et à une nouvelle image. `/tmp` (les fichiers temporaires de SQLite) est en mémoire, et les sessions des membres aussi : leurs apps se reconnectent d’elles-mêmes. Deux gestes effacent tout : supprimer la ressource en cochant la suppression de ses volumes, ou `docker volume rm` du volume. Voir aussi [Sauvegarder et restaurer](#sauvegarder-et-restaurer).

**Quand ça ne marche pas.**

- **Le déploiement échoue sur l’image** (`manifest unknown`, `not found`) : `ESCOUADE_TEAM_TAG` manque ou nomme une version qui n’existe pas. Mets `beta`, ou la version exacte (`2.3.0-beta.24`).
- **Le navigateur dit que le certificat ne vaut pas, ou rien ne répond** : le domaine ne pointe pas encore vers la machine, les ports 80 et 443 sont fermés, ou « Domains » est en `http://`. Le journal du proxy de Coolify dit ce que répond Let’s Encrypt.
- **« Ce serveur attend la clé d’un autre poste »** : `ESCOUADE_OWNER` n’est pas la ligne de ce poste. Remplace-la par celle qu’affiche Escouade, puis redéploie.
- **« Ce serveur d’équipe est d’une version d’avant (protocole 1) »** : voir [Venir d’un serveur d’avant](#venir-d-un-serveur-d-avant).
- **« Mets Escouade à jour »** : le serveur ne parle plus la version du protocole de cette app (voir [Mettre à jour](#mettre-a-jour)).
- **« Cette fonction demande un serveur d’équipe plus récent »** : l’app est plus récente que le serveur et s’en sert, mais cette fonction n’existe pas encore sur lui. Mets le serveur à jour pour l’avoir ; le reste marche.

## Avec systemd

`crates/escouade-team-server/deploy/escouade-team-server.service` lance le serveur sous son propre utilisateur, distinct de celui d’un serveur d’exécution, dans un bac à sable systemd (`ProtectSystem=strict`, aucune capacité, `MemoryDenyWriteExecute`, filtre d’appels système). Il écoute sur `127.0.0.1:8443`, derrière un proxy inverse sur la même machine, et ses métriques sur `127.0.0.1:9464`.

```sh
sudo install -m 0755 escouade-team-server /usr/local/bin/
sudo useradd --system --home-dir /var/lib/escouade-team-server --shell /usr/sbin/nologin escouade-team
sudo install -m 0644 escouade-team-server.service /etc/systemd/system/
sudo install -d -o escouade-team -m 0700 /var/lib/escouade-team-server
sudo systemctl daemon-reload && sudo systemctl enable --now escouade-team-server
```

Avant le démarrage, mets dans le fichier du service la ligne `ESCOUADE_OWNER` que donne Escouade (elle y est en commentaire). Sinon, le code de prise est dans `journalctl -u escouade-team-server`. Sans proxy sur la machine : `ESCOUADE_TEAM_LISTEN=0.0.0.0:8443`, sans `ESCOUADE_TEAM_TRUST_PROXY`, et le serveur sert son propre certificat.

Les secrets (`ESCOUADE_CLAIM_KEY`, les clés de S3) vont dans un fichier que seul root lit, nommé par `EnvironmentFile=` (la ligne est en commentaire dans le fichier du service).

## Créer l’équipe

Dans Réglages › Serveurs, sous ton serveur : « Créer une équipe ». Aucun jeton : le serveur sait si ton compte en a le droit.

1. **Son nom.** Il est chiffré : le serveur ne le voit pas.
2. **Sa clé de secours** : 24 mots et les six mots de l’équipe, à noter sur la même feuille (voir [La clé de secours](team/join#la-cle-de-secours)).
3. **Son code** : « Donner le code d’équipe », à envoyer à tes collègues (voir [Donner le code d’équipe](team/join#donner-le-code-d-equipe)). La tuile de l’équipe arrive dans la barre des projets, et chaque projet se partage par son bouton « Partager » (voir [Partager un projet](team/join#partager-un-projet)).

**Qui peut en créer.** Au début, toi seul. Dans « Gérer le serveur », « Qui crée des équipes » vaut « Comptes autorisés » (toi, tes opérateurs et les comptes que tu ajoutes) ou « Tout le monde ». Un compte crée trois équipes au plus, sauf réglage contraire.

Être propriétaire du serveur ne te donne la clé d’aucune équipe : tu ne lis que celles dont tu es membre. Ce rôle et celui d’opérateur tiennent en revanche l’accès au serveur : voir [Qui administre le serveur](team/security#qui-administre-le-serveur).

## Gérer le serveur

Réglages › Serveurs › ton serveur › « Gérer le serveur », pour le propriétaire et les opérateurs qu’il nomme :

- **Qui et combien** : qui crée des équipes, le quota de chacune (2 Gio par défaut), le plafond du serveur, les équipes par compte.
- **À traiter** : une récupération demandée, une entrée qui bloque une équipe. Elles arrivent aussi dans [« À toi »](inbox).
- **Équipes du serveur** : leur identifiant, leur date, leurs nombres de comptes et d’appareils, leur taille. Jamais leur nom, sauf celles dont tu es membre. Tu peux en suspendre une, changer son quota, ou l’effacer en recopiant son identifiant.
- **Opérateurs et comptes autorisés** : le propriétaire seul nomme les opérateurs.
- **Version**, **Sauvegarde**, **Certificat** : voir plus bas.
- **Déploiement**, en lecture : l’écoute, https, la base, les fichiers, les sorties de l’audit. Ça se règle là où le serveur est déployé.

## La base de données

- **SQLite, par défaut** : `team.db` dans `--data`, en WAL (les fichiers `team.db-wal` et `team.db-shm` sont là tant que le serveur tourne).
- **PostgreSQL** : `--database postgres://utilisateur:motdepasse@hôte/base`. La connexion se fait sans TLS : mets la base à côté du serveur (le réseau du compose, une socket Unix, un VPN). Le fichier du service donne l’exemple d’une socket Unix : `postgres://team@/team?host=/run/postgresql`.

Au démarrage, le serveur crée ce qui manque à sa base.

## Les fichiers

Les documents et les images chiffrés vont, par défaut, sur le disque (`<data>/files`, ou `--files`). Avec `--s3-endpoint` et `--s3-bucket`, ils vont dans un seau S3 adressé par chemin : MinIO, Garage, AWS. Chaque fichier est rangé sous `<équipe>/<fichier>`, en hexadécimal, sans nom ni type.

Aujourd’hui, l’app n’y dépose aucun fichier : la spec, les décisions et les documents restent dans le dépôt de chaque projet.

## https et le certificat

https est obligatoire : Escouade ne joint un serveur en `http://` que sur la machine même. Trois façons de le servir :

- **Un proxy inverse** (Caddy, Traefik, nginx), **à garder pour un serveur ouvert sur Internet** : il encaisse d’abord les connexions lentes ou trop nombreuses. Il tient TLS et passe les requêtes au serveur, qui écoute sur `127.0.0.1` ou sur le réseau du compose. Mets `--trust-proxy` pour que la limite de débit compte par adresse de client, et non par adresse du proxy. Le proxy doit :
  - passer le WebSocket de `/v2/live` (la diffusion en direct) ;
  - ajouter l’adresse du client à `X-Forwarded-For` ;
  - laisser passer des corps jusqu’à la taille maximale d’un fichier (25 Mio par défaut).

  Le `Caddyfile` d’exemple, en quelques lignes, fait tout cela. Le dépôt ne donne pas de configuration pour nginx.
- **Ton certificat** : `--tls-cert` et `--tls-key`, des fichiers PEM lisibles par l’utilisateur du service. Il est lu au démarrage : après un renouvellement, redémarre le serveur.
- **Le certificat propre du serveur**, quand il n’y a ni proxy ni certificat donné. C’est la voie d’un réseau interne ou d’un VPN.

N’active `--trust-proxy` que derrière un proxy qui est le seul à joindre le serveur : sinon un client choisirait l’adresse que compte la limite de débit.

### Le certificat propre du serveur

- Il est tiré au premier démarrage, dans `<data>/tls/`, et vaut 20 ans. Sa clé privée ne quitte pas le serveur.
- **Escouade ne s’y fie pas à la première vue.** Il demande une preuve : `ESCOUADE_CLAIM_KEY`, la ligne du code de prise, ou l’empreinte écrite dans le journal. Il épingle alors ce certificat, et refuse tout autre à cette adresse. Rien de secret ne part avant la preuve.
- **Tes collègues n’ont rien à vérifier** : l’empreinte est dans la carte de l’équipe, que leur code ouvre.
- **Le renouveler** : « Gérer le serveur » › « Renouveler le certificat ». L’ancienne clé signe la nouvelle, et chaque appareil suit d’ordinaire sans rien demander. Ne coupe pas le serveur pendant ce temps, et ne renouvelle que par besoin : après une coupure au mauvais moment, ou plus de 64 renouvellements, les appareils ne reconnaissent plus le certificat et s’arrêtent. Un administrateur le prouve alors comme après une réinstallation.
- **Le serveur est réinstallé ?** Son certificat est neuf, et les appareils s’arrêtent. Un administrateur de l’équipe le prouve sur son poste : il prend le serveur neuf, ou colle l’empreinte du journal sous « Ce serveur présente un autre certificat ». Les autres membres suivent alors d’eux-mêmes.

## Les défenses en place

- Les routes d’une équipe demandent une session et l’appartenance à cette équipe, vérifiée à chaque appel. À qui n’en est pas, le serveur répond comme si l’équipe n’existait pas.
- Sans session, un inconnu n’atteint que l’état du serveur (`/healthz`, `/.well-known/escouade`), sa prise tant qu’il est neuf, la carte qu’ouvre un code d’équipe, l’inscription, la connexion et la demande de récupération. Aucune ne dit quelles équipes existent.
- **Les comptes et les demandes** : par adresse, 5 comptes et 10 demandes d’entrée par heure ; 3 demandes en attente par compte, 50 par équipe ; 3 équipes créées par jour et par compte. Une demande expire après 7 jours ; un compte sans équipe ni demande est effacé après 30.
- Une limite de débit par adresse (30 requêtes par seconde, 120 d’un coup) et par appareil (20 par seconde, 80 d’un coup). Une adresse IPv6 compte par son préfixe /64. Au-delà : `429` et `Retry-After`.
- Des tailles bornées partout : 1 Mio par entrée d’un flux, 25 Mio par fichier, 2 Gio par équipe, 500 appareils et 10 000 projets par équipe, 4 connexions en direct par appareil, 64 Kio d’en-têtes lus en 15 secondes.
- **Des délais** : un corps arrive en entier en 30 secondes, plus le temps de sa longueur à 64 Kio par seconde (environ 7 minutes pour un fichier de 25 Mio), sinon `408` et la connexion se ferme ; une connexion où rien ne passe pendant 60 secondes se ferme.
- **Un nombre de connexions plafonné** : 8 192 ouvertes à la fois, et 512 d’une même adresse (une adresse IPv6 par son /64). Au-delà, une nouvelle connexion est fermée aussitôt, et comptée dans les métriques. Derrière un proxy (`--trust-proxy`), seul le plafond global tient, puisque toutes les connexions viennent du proxy.
- **Les sessions** : huit ouvertes par appareil, une nouvelle ferme la plus ancienne. Un appareil se connecte quoi que d’autres demandent au serveur.
- **L’appairage par code court** : un créneau parmi 33 millions (les 5 premiers caractères du code de 10), une limite de débit par adresse pour lire un créneau et y faire son essai (10 d’un coup, puis un toutes les 5 secondes), et la réponse ne se prend qu’avec le jeton que rend l’essai.

## Sauvegarder et restaurer

**Depuis Escouade**, pour le propriétaire seul : « Gérer le serveur » › Sauvegarde › « Sauvegarder ». Ton poste garde un fichier `.escouade-team-backup`, avec les équipes, les comptes et les réglages du serveur.

Pour restaurer : lance un serveur neuf, prends-le, puis « Restaurer une sauvegarde… » tant qu’il n’a aucune équipe. Tu en restes le propriétaire. Les membres le retrouvent d’eux-mêmes, une fois qu’un administrateur de leur équipe y est revenu.

Escouade vérifie la forme du fichier, pas qui l’a écrit : une sauvegarde modifiée peut apporter un opérateur ou un administrateur que personne n’a nommé. Garde-la là où toi seul écris, ne restaure que la tienne, puis relis « Opérateurs et comptes autorisés » avant de rouvrir le serveur aux équipes.

**À la main**, sauvegarde ensemble la base et les fichiers :

- avec SQLite et le disque : le dossier `--data` entier (le volume `team-data` du compose, `/var/lib/escouade-team-server` avec systemd) ;
- avec PostgreSQL : la base, par ses outils ;
- avec S3 : le seau.

Pour une copie cohérente de SQLite, arrête le serveur, copie le dossier (avec `team.db-wal` s’il est là), puis relance-le. Pour restaurer, arrête le serveur, remets le dossier, relance-le.

Le contenu des équipes y est chiffré, et illisible sans les clés des membres. Les métadonnées listées dans [le guide du RSSI](team/security#ce-que-voit-le-serveur) y sont en clair : garde la sauvegarde comme la base elle-même. Une copie du dossier `--data` entier contient aussi la clé privée du certificat propre (`tls/`) et la clé de l’audit ; le fichier d’Escouade, jamais.

> [!WARNING]
> Chaque appareil retient ce qu’il a déjà lu de l’équipe. Une sauvegarde plus ancienne que ce qu’ont lu les membres leur montre un retour en arrière : leur app le dit (« Le serveur est revenu en arrière sur ce que cet appareil avait déjà lu. ») et cesse de lire l’équipe. Restaure donc la sauvegarde la plus récente ; le mieux est de la faire juste avant d’arrêter le serveur. Ce que les membres ont écrit depuis est perdu pour le serveur.
>
> Si l’alerte est là, un administrateur récupère l’équipe depuis celle-ci (« Récupérer l’équipe… »). Une sauvegarde ancienne ramène aussi les personnes parties depuis : Escouade montre la date de l’état retrouvé et ses membres, et ceux qu’on retire ne lisent rien de la suite.
>
> **Après une restauration, refais les retraits faits depuis la sauvegarde.** Les opérateurs écartés, les appareils révoqués et les invitations déjà servies retrouvent leur accès au serveur, sans qu’Escouade le signale. Écarte de nouveau les opérateurs dans « Gérer le serveur » ; chaque équipe retire de nouveau les siens dans Membres. Une invitation, elle, expire seule, 7 jours au plus après sa création.

## Récupérer une équipe

Si tous les administrateurs d’une équipe perdent leurs appareils, sa feuille de secours la ramène, avec ton accord :

1. La personne choisit « Récupérer une équipe » dans Réglages › Serveurs, et donne l’identifiant de l’équipe.
2. La demande arrive dans « À toi » et dans « Gérer le serveur » › À traiter, avec un code de huit caractères. **Compare-le de vive voix** avec celui que voit la personne, puis « Accorder ». Le serveur ne garde qu’un nombre limité de demandes en attente ; au-delà, une nouvelle n’arrive pas, et la personne n’en est pas avertie. Si tu ne vois pas la sienne, refuse celles que personne ne reconnaît, puis fais-la recommencer.
3. Elle tape les 24 mots et les six mots de l’équipe, lus sur sa feuille.
4. Elle vérifie la date de l’état retrouvé et ses membres, coche qui retirer, puis récupère l’équipe. Annuler n’écrit rien, et ton accord sert encore.

Ton accord ne donne aucune clé : sans les 24 mots, il n’ouvre rien. Une demande vit 7 jours.

À la console, un jeton fait la même chose :

```sh
escouade-team-server recovery-token --team <identifiant> --data /var/lib/escouade-team-server
```

L’identifiant de l’équipe (32 chiffres hexadécimaux) est montré dans Escouade à la création de l’équipe (« Identifiant de l’équipe »). C’est aussi l’`id` de la clé `team` du `.escouade.yml` d’un projet partagé. La personne le colle dans « Récupérer une équipe », par « J’ai déjà un jeton ».

## Dégeler une équipe ou un projet

Le serveur garde le premier commit d’une époque sans pouvoir le lire. Si ce commit ne s’ouvre pas sur les appareils (des octets quelconques, ou un commit contraire aux règles de l’équipe), l’équipe, ou le projet, est gelée : les apps des membres disent qu’elles ne lisent plus l’équipe, et l’administrateur ne peut ni retirer le membre en cause ni changer les clés. Son alerte lui propose de te demander de retirer l’entrée : la demande arrive dans « À toi » et dans « Gérer le serveur » › À traiter, avec « Retirer l’entrée » ou « Laisser ».

À la console, avec le numéro de l’entrée en cause :

```sh
escouade-team-server drop-entry --team <identifiant> --stream team --seq <n> --data /var/lib/escouade-team-server
```

Pour le flux d’un projet : `--project <identifiant du projet>` au lieu de `--stream team` ; pour un flux propre à l’équipe, son nom (`--stream escouade/setting`). La commande montre l’entrée (son genre, son époque, l’appareil qui l’a écrite, sa date, sa taille, son empreinte) et demande de taper `yes` ; `--yes` s’en passe, `--by <nom>` dit qui la retire (le nom du compte sinon). Sans `--team`, elle ne fait rien.

- **Un commit doit être le dernier de son flux** : son époque redevient libre, et l’administrateur peut retirer le membre ou changer les clés. Si plusieurs commits illisibles se suivent, retire-les du plus récent au plus ancien.
- **L’audit** reste dans la base (table `dropped_entries`) : qui, quand, quel flux, quel numéro, l’empreinte de l’entrée retirée, jamais son contenu. `drop-entry --team <identifiant> --list` le relit. Le journal du serveur n’en garde qu’une ligne, sans identifiant.
- **Les appareils voient le trou** et lisent la suite ; les administrateurs le voient en tête de Membres, dans la fenêtre de l’équipe (« Entrées retirées par l’opérateur du serveur »).

> [!WARNING]
> Ne retire que l’entrée qui bloque. Retirer un commit que des appareils ont lu leur montre une fourche ; retirer une opération valide d’un projet fait refuser les suivantes de son appareil ; retirer une entrée d’un administrateur (liste des projets, réglages imposés, store privé) l’efface pour tous. La commande ne lit ni ne rend une entrée : le serveur n’a que des octets chiffrés.

## Mettre à jour

« Gérer le serveur » › Version dit si une version est sortie. Sauvegarde d’abord. Puis :

- **Le binaire et systemd** : « Mettre à jour ». Le serveur télécharge l’archive, vérifie sa signature et redémarre dessus. Jamais une version plus ancienne.
- **Docker** : `docker compose pull` (l’étiquette de `ESCOUADE_TEAM_TAG`), puis `docker compose up -d`.
- **Coolify** : « Redeploy » sur la ressource.

Les sessions et les connexions en direct sont en mémoire : au redémarrage, les apps des membres se reconnectent et signent une nouvelle session d’elles-mêmes.

**La poignée de main des versions.** L’app et le serveur ne comparent pas leurs numéros de version, mais celui de leur protocole (`Escouade-Protocol`, aujourd’hui `2`) : tant qu’il ne change pas, une app et un serveur de versions différentes se parlent, dans un sens comme dans l’autre. Chacun dit aussi le plus ancien protocole qu’il parle encore (`Escouade-Protocol-Min`) :

- une app plus récente parle au serveur dans le protocole de celui-ci, tant qu’elle le parle encore ; une fonction que le serveur n’a pas encore se dit en attente de sa mise à jour ;
- une app plus ancienne que ce que le serveur sert est refusée, et dit « Mets Escouade à jour » ;
- une app qui ne parle plus le protocole du serveur dit que le serveur d’équipe est trop ancien et que son administrateur doit le mettre à jour.

Le serveur n’a donc pas à suivre chaque version de l’app : mets-le à jour quand une fonction nouvelle le demande.

### Venir d’un serveur d’avant

Le protocole 2 est une rupture. Un serveur installé avant la 2.3.0-beta.23 ne parle plus aux apps d’aujourd’hui, et sa base n’est pas reprise : le nouveau serveur refuse de démarrer dessus, sans y toucher.

1. **Avant toute mise à jour**, sur un poste qui lit encore l’équipe (Escouade 2.3.0-beta.19 à beta.22) : « Ramener en local », dans la bulle du bouton « Partager » de chaque projet. Ses tickets, sa spec, ses documents et sa mémoire reviennent dans son dossier.
2. Mets Escouade à jour, lance le nouveau serveur sur un volume vide, et prends-le.
3. Crée l’équipe, donne son code, et partage de nouveau les projets. Sur chaque poste, l’ancienne équipe se retire par « Retirer de cet appareil ».

## Surveiller

- **`/healthz`** répond `200` et `ok` quand la base répond, `503` et `base unavailable` sinon. Elle se passe de la poignée de main des versions : un sondeur la joint sans en-tête.
- **Les métriques** Prometheus, sur `/metrics` à l’adresse de `--metrics-listen` seulement, jamais à l’adresse exposée : les requêtes par méthode, modèle de route et statut, les connexions et les sessions refusées, les connexions fermées aussitôt faute de place, les refus de la limite de débit, les entrées et les fichiers écrits et leurs octets, les commits refusés parce que leur époque était prise, les trames envoyées en direct, les nombres de comptes, d’équipes, d’appareils et d’appareils révoqués, les connexions en direct. Aucun identifiant d’équipe, de projet ni d’appareil.
- **Le journal** va sur la sortie d’erreur (`journalctl -u escouade-team-server`, `docker compose logs team-server`), au niveau de `RUST_LOG`. Une ligne par requête : la méthode, le modèle de la route (`/v2/teams/{team}/projects/{project}/stream`), le statut et la durée. Jamais un identifiant, une adresse IP, un jeton ni un contenu. Le journal de ton proxy inverse, lui, garde les adresses des clients : règle sa durée de conservation.

## Ce qui n’est pas encore là

- Le rôle lecteur dans une équipe : on y est administrateur ou membre (à venir).
- Plusieurs serveurs sur une même base : les sessions, les défis, les limites de débit et la diffusion sont en mémoire, un seul processus sert.
