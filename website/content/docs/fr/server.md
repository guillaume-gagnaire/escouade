# Mode serveur

Faire tourner Escouade H24 sur un serveur sans bureau, un VPS ou un conteneur, et le piloter depuis ton poste : l’image Docker, Compose, Coolify, le service systemd, l’appairage, l’accès, la sauvegarde, les mises à jour et ce que garde le serveur.

> [!WARNING]
> Le mode serveur est un aperçu de la 2.3. Le programme `escouade-server`, son image et son script d’installation sont publiés avec la release de la 2.3 ; l’écran « Se connecter à un serveur » du client arrive avec elle.

## Ce que fait le serveur

`escouade-server` est le cœur d’Escouade sans fenêtre : les projets, les agents et leurs harness, les worktrees, le Kanban et le pilote auto, les terminaux, le serveur MCP. Il tourne sur le serveur, et Escouade sur ton poste n’en est qu’une vue : fermer le client, éteindre le poste ou couper le réseau ne touche à aucun agent.

Il sert l’API distante d’Escouade sur une socket Unix qui n’est qu’à son utilisateur (le service d’`install.sh`), ou sur `127.0.0.1`, port `46480` (l’image Docker, un proxy), et rien d’autre : il ne s’expose jamais lui-même. On l’atteint par un tunnel SSH (voir [Se connecter depuis ton poste](#se-connecter-depuis-ton-poste)). Il existe pour Linux x64 et arm64.

## Avec Docker

L’image `ghcr.io/guillaume-gagnaire/escouade/escouade-server` (linux/amd64 et linux/arm64) est prête à l’emploi. En trois commandes, sur le serveur :

```sh
docker volume create escouade-data
docker run -d --name escouade --restart unless-stopped --stop-timeout 60 \
  -e ESCOUADE_SERVER_LISTEN=0.0.0.0 -p 127.0.0.1:46480:46480 \
  -v escouade-data:/data --read-only --tmpfs /tmp --cap-drop ALL --security-opt no-new-privileges \
  ghcr.io/guillaume-gagnaire/escouade/escouade-server:2.3
docker exec escouade escouade-server pair
```

La dernière affiche le code d’appairage (voir [L’appairage](#l-appairage)).

- **Ce qu’elle contient.** Debian 13 mince, `escouade-server` et l’amorce de ses plugins, `git`, `openssh-client`, `curl`, `tini` (qui recueille les processus orphelins des harness), Node.js et npm (pour les harness qui s’installent par `npm install -g`). Elle pèse 427 Mo décompressée, environ 150 Mo à télécharger. Aucun harness ni aucun compte : tu installes les harness et connectes leurs comptes depuis Escouade (voir [Les harness sur le serveur](#les-harness-sur-le-serveur)).
- **Un utilisateur sans privilège.** Elle tourne en `escouade` (uid 10001), sans root ni sudo, avec un système de fichiers en lecture seule (`--read-only`) et sans aucune capacité (`--cap-drop ALL`).
- **Tout dans `/data`.** `HOME` est `/data` : les données d’Escouade (`/data/.escouade`), tes projets et leurs worktrees (clone-les dans `/data/projects`), les harness et leurs connexions (`/data/.local`, `/data/.npm-global`, `/data/.claude`…). Rien n’est écrit ailleurs, hormis `/tmp`, en mémoire.
- **Rien d’exposé par défaut.** Sans `ESCOUADE_SERVER_LISTEN`, l’API n’écoute que sur `127.0.0.1` du conteneur : même un port publié n’y mène pas. `ESCOUADE_SERVER_LISTEN=0.0.0.0` l’ouvre au réseau du conteneur, pour le port publié sur `127.0.0.1` de l’hôte seulement. L’API y est alors **en clair** (HTTP et WebSocket sans TLS) : tout autre conteneur de ce réseau (sur Coolify, les autres ressources du même réseau) l’atteint et peut tenter des codes d’appairage. Le TLS est celui du proxy : mets-en un devant (le Traefik de Coolify, Caddy) ou passe par un tunnel SSH, jamais un port publié sur une adresse publique.
- **Sa santé.** Son `HEALTHCHECK` lance `escouade-server health`, qui vérifie que le serveur tourne et écrit son état. `docker ps` dit « healthy ».
- **Son arrêt.** `docker stop` envoie SIGTERM : les tours en cours sont coupés proprement, l’état est écrit, et chaque agent reprend sa session au démarrage suivant. Donne-lui le temps (`--stop-timeout 60`).
- **Au premier démarrage**, sur un volume vide, le journal (`docker logs escouade`) dit quoi faire : lancer `docker exec <conteneur> escouade-server pair`. Il ne dit jamais le code lui-même.

Un volume monté depuis un dossier de l’hôte (`-v /srv/escouade:/data`) doit appartenir à l’uid 10001 : `sudo chown 10001:10001 /srv/escouade`.

### L’accès SSH à l’hôte

Avec l’image, `escouade-server` est dans le conteneur, pas sur l’hôte, et son port n’est publié que sur `127.0.0.1` de l’hôte. Ton poste y arrive par un tunnel SSH vers l’hôte : il lui faut un compte SSH sur l’hôte. Plutôt que ton compte ou celui de root, donne-lui un compte qui ne sert qu’au tunnel. Sur l’hôte, en root, la clé publique de ton poste à la place de `<clé publique>` :

```sh
useradd -m -s /usr/sbin/nologin escouade-tunnel
install -d -m 700 -o escouade-tunnel -g escouade-tunnel /home/escouade-tunnel/.ssh
echo 'restrict,port-forwarding,permitopen="127.0.0.1:46480",command="/usr/sbin/nologin" <clé publique>' > /home/escouade-tunnel/.ssh/authorized_keys
chown escouade-tunnel: /home/escouade-tunnel/.ssh/authorized_keys && chmod 600 /home/escouade-tunnel/.ssh/authorized_keys
```

Ce que permet cette clé, et rien d’autre :

- **`restrict`** ferme tout ce qu’une clé ouvre d’ordinaire : le terminal, la redirection de l’agent et de X11, les redirections de port, `~/.ssh/rc`.
- **`port-forwarding`** rouvre les redirections, et **`permitopen="127.0.0.1:46480"`** les borne au port de l’API : un tunnel vers un autre port de l’hôte, ou vers une autre machine, est refusé (`administratively prohibited`). Volée, la clé n’atteint que l’API, qui demande encore un jeton d’appareil ou un code d’appairage.
- **`command="/usr/sbin/nologin"`** et le shell `/usr/sbin/nologin` : aucune commande ne tourne sur l’hôte par cette clé. Le tunnel (`ssh -N`) n’en lance aucune et passe quand même.
- **`permitopen` ne borne que les redirections TCP.** Une redirection vers une socket Unix n’ouvre que celles que ce compte peut ouvrir : il n’est d’aucun groupe. Ne le mets jamais dans le groupe `docker`, dont la socket vaut root.

Escouade s’en accommode : il cherche d’abord `escouade-server status --json` sur l’hôte, n’y trouve rien (le programme est dans le conteneur, et le compte ne lance aucune commande), et prend alors le port `46480`. Dans « Se connecter à un serveur », l’hôte est `escouade-tunnel@serveur.exemple.fr`, et le code d’appairage se demande dans le conteneur (`docker exec escouade escouade-server pair`) : « le lancer d’ici par SSH » ne le trouve pas sur l’hôte. Le même tunnel à la main :

```sh
ssh -N -L 46480:127.0.0.1:46480 escouade-tunnel@serveur.exemple.fr
```

## Avec Docker Compose

Le dépôt donne un exemple, `deploy/docker-compose.yml` : le port publié sur `127.0.0.1` de l’hôte seulement, le système de fichiers en lecture seule, aucune capacité, les limites conseillées.

```sh
curl -fsSLO https://raw.githubusercontent.com/guillaume-gagnaire/escouade/main/deploy/docker-compose.yml
docker compose up -d
docker compose exec escouade escouade-server pair
```

## Sur Coolify

`deploy/coolify/docker-compose.yml` est le Compose tel que Coolify le prend. Tel quel, rien ne va sur Internet : l’API est publiée sur `127.0.0.1` de la machine de Coolify, et ton poste l’atteint par un tunnel SSH vers elle. Il ne te faut aucun accès SSH à cette machine au départ : les terminaux de Coolify suffisent. De bout en bout :

1. [Créer la ressource](#creer-la-ressource) avec le Compose du dépôt.
2. [Créer le compte du tunnel](#creer-le-compte-du-tunnel) sur l’hôte, depuis le terminal du serveur dans Coolify.
3. [Vérifier le tunnel](#verifier-le-tunnel) depuis ton poste.
4. [Appairer ton poste](#appairer-ton-poste) avec un code demandé dans le terminal du conteneur.
5. [Installer les harness](#installer-les-harness) depuis Escouade, puis connecter leurs comptes.
6. Savoir [ce qui survit à un redémarrage](#ce-qui-survit-a-un-redemarrage), et [mettre à jour](#mettre-a-jour-sur-coolify).

Les exemples nomment la machine de Coolify `serveur.exemple.fr` : mets la tienne.

### Créer la ressource

1. Dans Coolify, ton projet › « + New » › « Docker Compose Empty », sur le serveur qui portera Escouade (`localhost` quand c’est la machine de Coolify elle-même).
2. Colle `deploy/coolify/docker-compose.yml`. Pendant la bêta, remplace l’étiquette de l’image, `:2.3`, par `:beta` (ou la version exacte, `:2.3.0-beta.3`) : `2.3` ne désigne que les versions stables de la 2.3, et n’existe pas avant la 2.3.0. Prends la même version que ton poste.
3. Ne donne aucun domaine au service `escouade` : l’API reste sur `127.0.0.1:46480` de l’hôte. Le domaine en commentaire dans le fichier (`SERVICE_FQDN_ESCOUADE_46480`, `ESCOUADE_SERVER_ALLOW_HOSTS`, le `ports` à retirer) met l’API sur Internet : lis d’abord [ses risques](#un-proxy-tls-devant).
4. « Deploy ». Le conteneur passe « Healthy », et son journal (« Logs ») dit de lancer `escouade-server pair` : ce sera l’étape 4.

### Créer le compte du tunnel

Le tunnel passe par un compte SSH sur l’hôte de Coolify. Donne-lui un compte qui ne sert qu’à lui, borné au port de l’API ([ce qu’il permet, et pourquoi](#l-acces-ssh-a-l-hote)).

1. Sur ton poste, une clé à part : `ssh-keygen -t ed25519 -f ~/.ssh/escouade-tunnel -C escouade-tunnel`. Escouade ne tape jamais de phrase de passe : si tu en mets une, charge la clé dans ton agent (`ssh-add ~/.ssh/escouade-tunnel`).
2. Dans Coolify › Servers › `localhost` › Terminal (un shell root sur l’hôte), colle ces lignes, le contenu de `~/.ssh/escouade-tunnel.pub` à la place de `<clé publique>` :

   ```sh
   useradd -m -s /usr/sbin/nologin escouade-tunnel
   install -d -m 700 -o escouade-tunnel -g escouade-tunnel /home/escouade-tunnel/.ssh
   echo 'restrict,port-forwarding,permitopen="127.0.0.1:46480",command="/usr/sbin/nologin" <clé publique>' > /home/escouade-tunnel/.ssh/authorized_keys
   chown escouade-tunnel: /home/escouade-tunnel/.ssh/authorized_keys && chmod 600 /home/escouade-tunnel/.ssh/authorized_keys
   ```

3. Sur ton poste, un hôte dans `~/.ssh/config` : Escouade le propose alors dans « Se connecter à un serveur ».

   ```
   Host escouade-coolify
     HostName serveur.exemple.fr
     User escouade-tunnel
     IdentityFile ~/.ssh/escouade-tunnel
     IdentitiesOnly yes
   ```

### Vérifier le tunnel

Avant Escouade, ouvre le tunnel à la main, depuis ton poste :

```sh
ssh -N -L 46480:127.0.0.1:46480 escouade-coolify
```

La première fois, `ssh` demande d’accepter la clé de l’hôte. Compare son empreinte avec celle que donne le terminal du serveur (`ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub`), puis réponds `yes` : Escouade n’accepte jamais une clé à ta place, et cette connexion la met dans `known_hosts`. Ensuite la commande ne dit plus rien : le tunnel est ouvert.

Dans un autre terminal, lance `curl -s --max-time 5 http://127.0.0.1:46480/`. Ce que répond `curl` importe peu (l’API ne sert pas de page) : regarde le terminal du tunnel. S’il ne dit rien, le tunnel mène à `escouade-server`. S’il écrit `open failed: connect failed`, rien n’écoute sur `46480` de l’hôte ; s’il écrit `administratively prohibited`, la clé n’ouvre pas ce port (voir [Quand ça ne marche pas](#quand-ca-ne-marche-pas)). Ferme ensuite le tunnel (`Ctrl+C`) : Escouade ouvre le sien.

### Appairer ton poste

1. Dans Coolify › la ressource › Terminal, choisis le conteneur `escouade` et lance `escouade-server pair`. Il affiche un code, comme `8NUC-W6HS`, valable une fois et 10 minutes.
2. Dans Escouade, sur ton poste : « Se connecter à un serveur », l’hôte `escouade-coolify` (ou `escouade-tunnel@serveur.exemple.fr`), puis « Se connecter ». Escouade cherche `escouade-server` sur l’hôte, ne l’y trouve pas (il est dans le conteneur) et passe par le port `46480` : c’est attendu.
3. Colle le code, nomme l’espace et ce poste, puis « Appairer ». La fenêtre passe sur l’espace du serveur.

C’est le dernier geste dans le terminal : les autres appareils, l’état et le journal du serveur se font ensuite dans Escouade (voir [Sans terminal après l’installation](#sans-terminal-apres-l-installation)).

N’utilise pas « le lancer d’ici par SSH » : il lance `escouade-server pair` sur l’hôte, où il n’est pas : un compte au shell `nologin` n’y lance rien, et Escouade dit « … ne répond pas » (`This account is currently not available.`) ; avec un shell `bash`, « Pas d’Escouade sur le serveur ».

### Installer les harness

1. Dans Escouade, sur l’espace du serveur : Réglages › Comptes et harness. Pour un harness introuvable, la page montre la commande d’installation pour le système du serveur ; « Installer » la lance dans le conteneur, après ta confirmation, sous l’utilisateur `escouade` (voir [Les harness sur le serveur](#les-harness-sur-le-serveur)). Claude Code se pose dans `/data/.local/bin`, les harness de npm dans `/data/.npm-global` : dans le volume.
2. Puis « Ajouter un compte… » sur ce harness. La connexion s’ouvre dans le navigateur de ton poste, et le compte reste sur le serveur, dans `/data`.

Le repli, si le bouton échoue : Coolify › la ressource › Terminal, conteneur `escouade`, puis la commande que montre la page (pour Claude Code, `curl -fsSL https://claude.ai/install.sh | bash` ; pour les autres, `npm install -g` et leur paquet : `@openai/codex`, `@github/copilot`, `@google/gemini-cli`, `opencode-ai`). Escouade trouve le harness sans autre réglage.

### Ce qui survit à un redémarrage

- **Ce qui survit : tout le volume `escouade-data`**, monté sur `/data`. L’état d’Escouade, les appareils appairés, les projets et leurs worktrees, les harness et leurs comptes connectés. Il tient à un redémarrage (« Restart »), à un « Redeploy » et à une nouvelle image.
- **Ce qui se perd : `/tmp`**, en mémoire. Les agents en plein tour sont coupés ; leurs conversations sont gardées, et chacun reprend sa session au démarrage suivant.
- **Ce qui efface tout** : supprimer la ressource dans Coolify en cochant la suppression de ses volumes, ou `docker volume rm` du volume. Rien d’autre ne le vide.
- **Le sauvegarder** : Coolify ne sauvegarde pas ce volume de lui-même. Depuis ton poste, sans arrêter la ressource : Réglages › Général de l’espace du serveur › « Sauvegarder… » (voir [Sauvegarder](#sauvegarder)). L’archive arrive chiffrée sur ton poste ; rien n’en reste sur le serveur.

### Mettre à jour sur Coolify

L’image ne se remplace pas elle-même : quand une nouvelle sort, Escouade le dit dans Réglages › Général de l’espace, et sur l’écran du serveur si ton poste est déjà passé à la nouvelle version. Pour la prendre : dans Coolify, la ressource › **Advanced › Pull Latest Images & Restart**. Coolify tire l’image de l’étiquette du Compose et recrée le conteneur sur le même volume ; les agents reprennent leurs sessions. Un simple « Restart » ou « Redeploy » ne tire pas l’image. L’étiquette `2.3` suit les correctifs stables de la 2.3, `beta` la dernière bêta ; une version exacte ne bouge pas : change-la dans le Compose pour en prendre une autre. Ton poste et le serveur doivent avoir la même version (voir [Mettre à jour](#mettre-a-jour)).

### Quand ça ne marche pas

- **« … refuse la connexion SSH »** (`Permission denied (publickey)`). La clé proposée n’est pas celle d’`authorized_keys` : vérifie `IdentityFile`, ou charge la clé (`ssh-add`). Sur l’hôte, `.ssh` doit être en `700` et `authorized_keys` en `600`, tous deux à `escouade-tunnel`. Si le journal de sshd (`journalctl -u ssh`) dit `account is locked`, `usermod --password '*' escouade-tunnel` déverrouille le compte sans lui donner de mot de passe.
- **« Clé d’hôte inconnue »**. Connecte-toi une fois à la main, comme dans [Vérifier le tunnel](#verifier-le-tunnel).
- **« Pas d’Escouade sur le serveur »**, et `open failed: connect failed` dans ce que dit `ssh`. Rien n’écoute sur `46480` de l’hôte : le conteneur est arrêté ou pas encore « Healthy », ou le `ports` du Compose a changé. Dans le terminal du serveur, `ss -ltn | grep 46480` doit montrer `127.0.0.1:46480`.
- **« … ne répond pas » ou « Pas d’Escouade sur le serveur » après « le lancer d’ici par SSH »**. C’est attendu : le code se demande dans le terminal du conteneur.
- **« … refuse la redirection »** (`administratively prohibited`). Le port demandé n’est pas celui que permet `permitopen` : un autre port tapé dans « Port d’Escouade sur le serveur », ou un `permitopen` mal recopié. Escouade le dit aujourd’hui comme un serveur SSH qui interdit toute redirection : vérifie d’abord la ligne d’`authorized_keys`.
- **« Ce code a expiré »**, **« Ce code n’est pas le bon »**, **« Trop d’essais faux »**. Demande un nouveau code et colle-le dans les 10 minutes : depuis un poste déjà appairé, Réglages › Appareils › « Créer un code » ; pour le premier poste, `escouade-server pair` dans le terminal du conteneur.
- **« … a une autre version d’Escouade »**. Le poste et l’image doivent avoir la même : mets à jour le côté que dit l’écran (pour le serveur, [une nouvelle image](#mettre-a-jour-sur-coolify)).

## Sans Docker, avec systemd

`install.sh` pose le programme et un service systemd, sur Linux x64 ou arm64 avec systemd (Debian 12, Ubuntu 22.04 et plus récents).

```sh
curl -fsSLO https://github.com/guillaume-gagnaire/escouade/releases/latest/download/install.sh
less install.sh
sh install.sh
```

- **Ce qu’il vérifie.** Il télécharge l’archive de la release pour ta machine, vérifie sa somme SHA-256 et sa signature, faite par la même clé que les mises à jour de l’app (avec `minisign` s’il est là, sinon `openssl`). Une archive dont la signature ne tient pas est refusée, et rien n’est changé.
- **Un service de ton utilisateur** par défaut (`systemctl --user`) : le programme dans `~/.local/share/escouade-server`, un lien dans `~/.local/bin`, le service dans `~/.config/systemd/user`. Il active `loginctl enable-linger`, pour que le service tourne aussi sans session ouverte.
- **Un service du système** avec `sudo sh install.sh --system` : il crée l’utilisateur `escouade` (dossier `/var/lib/escouade`) s’il n’existe pas, et le service le lance. `--user <nom>` choisit un autre utilisateur.
- **Sur une socket Unix**, par défaut : `$XDG_RUNTIME_DIR/escouade/server.sock` pour le service de ton utilisateur (`%t/escouade/server.sock` dans l’unité), `/run/escouade-server/server.sock` pour celui du système. La socket est en `0600`, dans un dossier `0700` qui n’est qu’à l’utilisateur du service : les autres comptes de la machine n’atteignent pas l’API, et ne peuvent pas prendre sa place pendant qu’elle redémarre. Escouade sur ton poste lit où elle est par SSH et y ouvre son tunnel lui-même.
- **Sur un port**, avec `--port 46480` (ou un autre) : l’API écoute sur `127.0.0.1` de ce port. C’est pour un proxy devant le serveur, ou le repli quand le serveur SSH refuse les redirections vers une socket (voir [Dépanner le tunnel](#depanner-le-tunnel)). `--socket` la remet sur la socket.
- **Relancé**, il ne change que ce qui diffère (une autre version, un autre service) ; à la même version, le serveur n’est pas redémarré. Il garde l’écoute du service déjà là (la socket ou le port), le dit, et n’en change qu’avec `--socket` ou `--port`. `--version X.Y.Z` vise une version précise.
- **Le client navigateur** : `sh install.sh --browser` écrit `ESCOUADE_SERVER_BROWSER=1` dans le service, qui sert alors l’interface là où écoute l’API (sa socket ou son port). Relancé sans lui, il le garde et le dit ; `--no-browser` l’éteint. À la fin, il dit l’adresse à ouvrir dans un navigateur de ton poste, sur un port local peu commun, `http://127.0.0.1:47823/`, et le tunnel à ouvrir à la main pour elle (`ssh -N -L 47823:<la socket> <ton serveur>`, ou le port du service avec `--port`). Garde ce port à Escouade seul : voir [le client navigateur](browser-client#ouvrir-la-page-par-le-tunnel).
- **Une archive locale** : `sh install.sh --archive escouade-server-2.3.0-linux-x64.tar.gz` pose une archive construite depuis les sources (`scripts/server-package.sh`) ou téléchargée à part, au lieu de la télécharger. Sa SHA-256 (`<archive>.sha256`) et sa signature (`<archive>.sig`), à côté d’elle, sont vérifiées de la même façon ; sans elles, elle est refusée. `--insecure-unsigned` passe la signature, le dit en grand, et ne vaut que pour un essai : rien ne prouve alors d’où vient le programme, qui tourne avec les comptes connectés sur le serveur.
- **Ce que systemd relance** : une panne (code 1, un plantage) et l’arrêt d’une mise à jour, toujours. Un serveur qui ne peut pas démarrer, jamais : des arguments ou une configuration invalides (code 2), un dossier de données ou une socket déjà tenus par un autre serveur (code 3). Le service s’arrête alors (`RestartPreventExitStatus=2 3`), et `install.sh` dit lequel.
- **Le désinstaller** : `sh install.sh --uninstall` retire le service et le programme, et garde les données. `--uninstall --purge` retire aussi `~/.escouade` ; avec `--system`, l’utilisateur `escouade` et tout son dossier (les harness et leurs connexions compris).

À la fin, il dit comment appairer ton poste. Avec `--system`, les commandes se lancent en tant que l’utilisateur du service : `sudo -u escouade -H escouade-server pair`. `escouade-server` refuse de tourner en root ou sous un autre compte, et rappelle cette commande : son programme appartient au compte du service, que ses agents peuvent changer.

## L’appairage

1. Sur le serveur : `escouade-server pair` (en Docker : `docker exec escouade escouade-server pair`). Il affiche un code, comme `8NUC-W6HS`, valable une fois et 10 minutes ; un code faux ne l’annule pas.
2. Dans Escouade, sur ton poste : « Se connecter à un serveur », l’hôte SSH, puis ce code et un nom pour l’appareil.
3. Le poste reçoit son propre jeton, qu’il garde.

Un navigateur s’appaire de même, dans sa page, avec ce code ; il garde une clé à lui au lieu d’un jeton (voir [Appairer un navigateur](browser-client#appairer-un-navigateur)).

Les appareils suivants n’ont plus besoin du terminal : depuis un poste appairé, Réglages › Appareils de l’espace › « Créer un code », puis « Créer » pour confirmer. La même page liste les appareils et en retire un, après confirmation : ses connexions se ferment en quelques secondes.

## Sans terminal après l’installation

Une fois le premier poste appairé, tout se fait dans Escouade, sur l’espace du serveur. Seul un poste appairé y a accès : jamais un téléphone. Chaque geste qui change quelque chose demande une confirmation et va dans le journal du serveur.

| Au terminal | Dans Escouade |
|---|---|
| `escouade-server pair` (un autre appareil) | Réglages › Appareils › « Créer un code » |
| `escouade-server pair --qr` | Réglages › Appareils › « Appairer un téléphone » |
| `escouade-server devices`, `devices revoke` | Réglages › Appareils, « Retirer » |
| `escouade-server status`, `docker logs`, `journalctl` | Réglages › Général › « État de … » et « Journal de … » |
| `curl … | bash` pour un harness | Réglages › Comptes et harness › « Installer » |
| `escouade-server update`, `config` | Réglages › Général › les mises à jour du serveur |
| `escouade-server phone` | Réglages › Téléphone |
| `escouade-server connector pair`, `connectors` | Réglages › Réseau privé |
| `escouade-server team audit` | Réglages du projet › Équipe |
| `docker stop`, puis `tar -czf` du volume | Réglages › Général › « Sauvegarder… » |
| `tar -xzf` dans un volume neuf | Réglages › Général › « Restaurer une sauvegarde… », sur un serveur neuf |
| `escouade-server team pair` | Réglages › Général › « L’équipe de … » › « Entrer dans l’équipe… » (voir [Rejoindre une équipe](team/join#faire-entrer-un-serveur-comme-machine-de-l-equipe)) |
| `escouade-server team overseer` | Réglages › Overseer › « Overseer d’équipe de … » |

Restent au terminal : l’installation et le premier code ; la nouvelle image, qui se tire sur l’hôte (Escouade te le dit quand elle sort, avec le bouton de Coolify ou la commande) ; les lignes `extra_hosts` de `gate-hosts`.

Ni le code ni le jeton ne sont jamais écrits dans le journal.

## Se connecter depuis ton poste

### Le tunnel SSH

C’est l’accès conseillé. Un serveur s’administre déjà par SSH, avec tes clés. Escouade ouvre lui-même le tunnel, par le `ssh` de ton poste : « Se connecter à un serveur », puis l’hôte SSH. Il lit d’abord par SSH où écoute le serveur (`escouade-server status --json`), sans jamais le deviner, puis :

- **sur une socket** (le service d’`install.sh`) : `ssh -N -L 127.0.0.1:<port libre>:/run/user/1000/escouade/server.sock <ton serveur>` ;
- **sur un port** (l’image Docker, `install.sh --port`) : `ssh -N -L 127.0.0.1:<port libre>:127.0.0.1:46480 <ton serveur>`.

Ton poste garde le chemin de la socket à côté du port, et le relit si le serveur a changé d’écoute. Le même tunnel à la main, pour un autre client :

```sh
ssh -N -L 46480:/run/user/1000/escouade/server.sock <ton serveur>   # sur une socket
ssh -N -L 46480:127.0.0.1:46480 <ton serveur>                       # sur un port
```

Rien de nouveau n’est ouvert sur le serveur : en Docker, le port n’est publié que sur `127.0.0.1` de l’hôte (`-p 127.0.0.1:46480:46480`), jamais sur son adresse publique.

Ses risques : sur un port, qui a un compte sur le serveur, ou un processus de l’hôte, atteint le port local et peut tenter de s’appairer (sans code valide, c’est refusé), ou prendre le port pendant que le serveur redémarre. Sur la socket, ni l’un ni l’autre : elle n’est qu’à l’utilisateur du service. La sécurité de l’accès est celle de ton SSH : des clés, pas de mot de passe.

### Dépanner le tunnel

- **Le serveur SSH refuse la redirection vers la socket.** Avec `AllowStreamLocalForwarding no` dans `sshd_config` (ou `DisableForwarding yes`), Escouade dit « refuse la redirection vers la socket » et propose le repli : sur le serveur, `sh install.sh --port 46480` met le service sur le port, puis « Réessayer » passe par lui. Si tu administres le serveur SSH, `AllowStreamLocalForwarding local` permet la socket sans rien ouvrir d’autre. `AllowTcpForwarding no` refuse aussi le port : il n’y a alors pas de tunnel possible.
- **VS Code Remote-SSH a pris le port.** Connecté au même serveur, VS Code transfère de lui-même les ports qu’il voit s’ouvrir, `46480` compris, et un autre tunnel ne peut plus l’écouter sur ton poste. Escouade prend un port libre de lui-même ; pour un tunnel à la main, choisis-en un autre (`-L 46490:…`), ou retire le transfert dans l’onglet « Ports » de VS Code (`remote.autoForwardPorts` à `false`).
- **Windows réserve une plage de ports.** Hyper-V, WSL ou Docker Desktop réservent des plages entières : un tunnel à la main y échoue par « bind: Permission denied » ou « Address already in use », sans programme qui les tienne. `netsh interface ipv4 show excludedportrange protocol=tcp` les liste ; prends un port hors de ces plages. Escouade, lui, demande au système un port libre.
- **« Pas d’Escouade sur le serveur ».** Rien n’écoute là où le serveur dit : il est arrêté, ou l’utilisateur SSH n’est pas celui du service (la socket n’est qu’à lui). Avec `--system`, connecte-toi en tant que l’utilisateur du service, ou lance `sudo -u escouade -H escouade-server status`.

### Un proxy TLS devant

Le serveur peut aussi être joint par un domaine, derrière un proxy qui tient le TLS (Traefik de Coolify, Caddy, nginx). Le serveur écoute sur le réseau du conteneur (`ESCOUADE_SERVER_LISTEN=0.0.0.0`) et accepte le nom du domaine dans l’en-tête `Host` (`ESCOUADE_SERVER_ALLOW_HOSTS=escouade.example.org`, ou `--allow-host`) ; tout autre nom reste refusé. Une requête qui donne deux fois `Host` ou `Origin`, ou dont l’adresse complète nomme un autre hôte que son `Host`, est refusée : le proxy et le serveur lisent toujours le même nom.

Ses risques : l’API est alors sur Internet. Qui atteint le domaine peut tenter de s’appairer (un code de 40 bits, valable 10 minutes, une fois, 120 essais lus par minute au plus) ou de deviner un jeton (256 bits) ; chaque essai est dans le journal. Un code faux n’annule jamais le tien, et les essais venus d’Internet ne bloquent jamais celui que tu tapes sur le serveur ou par SSH. Déclare le proxy (`--trust-proxy <son adresse>`, ou `ESCOUADE_SERVER_TRUST_PROXIES`) : chaque client derrière lui compte alors ses essais ratés à part, d’après l’en-tête `X-Forwarded-For` que le proxy écrit ; sinon, tous comptent comme une seule source. Une faille du serveur serait exposée à tous : réserve ce mode à un domaine filtré par adresse IP sur le proxy, ou à un réseau privé (Tailscale, WireGuard). Jamais sans TLS : l’API ne chiffre rien elle-même. Le client d’Escouade se connecte aujourd’hui par le tunnel SSH ; l’adresse d’un domaine (`wss://`) vient avec son écran. Le client navigateur, lui, s’ouvre déjà en `https://` derrière ce proxy : voir [Derrière un proxy HTTPS](browser-client#derriere-un-proxy-https), avec un exemple de Caddy.

## Les harness sur le serveur

Les agents utilisent les harness installés sur le serveur. Dans l’espace du serveur, Réglages › Comptes et harness montre, pour un harness introuvable, la commande d’installation de son plugin pour le **système du serveur**, même si ton poste est sous Windows : pour Claude Code sous Linux, `curl -fsSL https://claude.ai/install.sh | bash`, qui le pose dans `~/.local/bin` (en Docker : `/data/.local/bin`, dans le volume) ; Codex, Copilot CLI, Gemini CLI et OpenCode s’installent par `npm install -g` (en Docker, dans `/data/.npm-global`). Ils survivent à une nouvelle image.

Le bouton « Installer », à côté de la commande, la lance sur le serveur. Il demande d’abord confirmation : la fenêtre montre la commande exacte, le serveur où elle tourne et le plugin qui la donne (pour un plugin tiers, l’avertissement que la commande vient de lui et pas d’Escouade). La commande vient toujours du manifeste du plugin, jamais d’un texte saisi. Elle tourne dans le dossier personnel du compte du serveur (`/data` en Docker, sous l’utilisateur `escouade`), jamais en root. Sa sortie défile pendant l’installation. À la fin, Escouade relit le harness et affiche sa version et son chemin ; en cas d’échec, il affiche le code et la sortie. Chaque installation est écrite dans `harness-installs.jsonl`, dans les données du serveur : quand, quel appareil, quelle commande, quel plugin, et comment elle a fini. Seul un poste peut l’utiliser : un téléphone n’a pas ce bouton, et le serveur le refuse à un appareil appairé comme téléphone.

Sans le bouton, tu peux aussi lancer la commande toi-même dans un terminal du serveur : en Docker, `docker exec -it -u escouade escouade bash`, puis la commande. Un harness posé dans `~/.local/bin` ou `~/.npm-global/bin` du serveur est trouvé sans aucun réglage.

La connexion d’un compte s’ouvre depuis ton poste, sur l’espace du serveur : Réglages › Comptes et harness › « Ajouter un compte… ». L’adresse de connexion du harness s’ouvre dans ton navigateur, et le compte reste sur le serveur.

## Clés SSH

Pour cloner et pousser en SSH, le serveur a besoin de ses propres clés. Dans l’espace du serveur, Réglages › Clés SSH les gère sans terminal. Elles vivent dans `~/.ssh` du compte du serveur (`/data/.ssh` en Docker, dans le volume).

- **Générer une clé** : ed25519, sans phrase de passe, puisque le serveur s’en sert seul. La page montre la clé publique, avec un bouton pour la copier et où la coller : « Deploy keys » d’un dépôt GitHub (coche « Allow write access » pour pousser), « Deploy keys » d’un projet GitLab, ou les clés SSH de ton compte. La clé privée ne quitte jamais le serveur : ni la page ni l’API ne la rendent.
- **Importer une clé** : colle une clé privée existante. Elle est écrite en 0600 et ne se relit jamais. Une clé protégée par une phrase de passe est refusée, puisque personne ne la taperait.
- **Supprimer** une clé, après confirmation. Une clé qu’un hôte de la config utilise doit d’abord en être retirée.
- **Les hôtes connus** : « Lire sa clé » montre l’empreinte de l’hôte avant de rien écrire. Pour github.com et gitlab.com, la page la compare aux empreintes qu’ils publient. Rien n’est accepté sans ton clic sur « Accepter ». Un hôte se retire de la liste.
- **La config par hôte** : un formulaire (alias, nom d’hôte, port, utilisateur, clé, bastion `ProxyJump`). Escouade écrit ces hôtes dans un bloc à lui en tête de `~/.ssh/config`, entre deux marqueurs, et ne touche jamais tes propres lignes. Le dépôt s’écrit alors `git@<alias>:org/depot.git`.
- **Le nom d’une clé compte.** ssh ne propose à un hôte que ses noms par défaut (`id_ed25519`, `id_rsa`…) ou la clé que la config désigne pour lui. La première clé générée prend donc `id_ed25519`. Une clé d’un autre nom n’est proposée à aucun hôte : « Utiliser pour… » (github.com, gitlab.com, un hôte connu) écrit d’un geste son bloc dans la config, et `git@github.com:org/depot.git` la prend sans changer d’adresse.
- **Tester** lance `ssh -v -T` depuis le serveur et dit le résultat : « Connecté en tant que … », « Hôte inconnu »… Un refus dit pourquoi : **aucune clé proposée** (la page montre la clé à lier et son bouton « Utiliser pour {hôte} »), ou **clé proposée, refusée par l’hôte**, avec son empreinte : compare-la à celle de la clé collée chez l’hébergeur.
- **Un clone refusé** (« Nouveau projet › Cloner un dépôt ») en `Permission denied (publickey)` donne le même diagnostic, et « Ouvrir les Clés SSH » lance ce test sur l’hôte du dépôt.

**Git derrière un VPN.** Pour un hôte de la liste d’un projet du [réseau privé](private-network/introduction), le formulaire propose « Par le réseau privé » : il ajoute à l’hôte la ligne `ProxyCommand <escouade-server> via %h %p`, qui le fait passer par la porte du connecteur. « Lire sa clé » et « Tester » passent alors aussi par elle. La case ne s’offre que si la porte tourne.

Seul un poste appairé gère les clés : un téléphone ne les voit pas, et le serveur lui refuse ces commandes. Aucun outil MCP ne lit, ne crée ni ne supprime une clé. Chaque geste est écrit dans `ssh-keys.jsonl`, dans les données du serveur : quand, quel appareil, quel nom, quel hôte, quelle empreinte, jamais une clé.

**La limite** : les agents tournent sous le même compte que le serveur, et git a besoin de ces clés. Ils peuvent donc les lire : aucune barrière ne leur ferme `~/.ssh`. Donne à chaque clé le moins de droits possible, une clé de déploiement par dépôt plutôt que la clé de ton compte.

## Envoyer un projet et son Kanban sur ton serveur

Un projet de ton poste passe sur le serveur en un geste : clic droit sur son nom dans le rail (ou clic sur son nom dans la barre de titre), puis « Envoyer sur un serveur… ». L’entrée n’apparaît que si un serveur est appairé.

- **Le dépôt.** Le serveur clone `origin` sur ta branche courante, avec ses propres clés. S’il n’a pas accès au dépôt, l’écran le dit et t’aide sans terminal : génère une clé, copie sa clé publique, ouvre la page des clés de GitHub, GitLab, Bitbucket ou Codeberg, accepte l’hôte d’après son empreinte, puis « Réessayer ». Un dépôt sans `origin` part tel quel, en bundle git, jusqu’à 60 Mo.
- **Ce qui n’est pas poussé.** Les commits pas encore poussés et les fichiers modifiés sont signalés avant l’envoi, avec « Pousser d’abord ». Les fichiers modifiés restent sur ton poste.
- **Le Kanban.** Il passe par la connexion au serveur, jamais par des fichiers du dépôt. Coche les colonnes qui partent : À faire, En cours, À tester, et Fait si tu veux. Chaque ticket garde sa clé, ses critères, ses dépendances, ses images et ses fichiers joints (au-delà de 20 Mo, un fichier reste sur le poste, et l’écran le dit). Sur le serveur, les tickets sont les tiens : le pilote auto et les agents les lancent comme les autres. Un ticket « En cours » arrive arrêté, « Reprendre » le lance sur le serveur ; son agent reste sur ton poste.
- **Déplacer ou copier.** « Déplacer » marque chaque ticket envoyé « Sur {serveur} » sur ton poste : il ne s’y lance plus, et son menu offre « Reprendre ici ». « Copier » laisse ton Kanban tel quel.
- **Les réglages du projet.** Ils suivent : nom, couleur, Kanban, worktrees, commandes de lancement, harness… L’écran dit en une ligne ce qui reste : les comptes, les secrets comme `.env`, les agents en cours et leurs conversations. Les tickets partagés par le dépôt ou par l’équipe restent aussi là où ils sont.
- **Déjà sur le serveur.** Si le serveur a déjà ce projet, l’écran affiche « Déjà sur {serveur} » et propose « L’ouvrir » ou « Envoyer seulement le Kanban ». Un ticket déjà envoyé n’est jamais doublé.

Seul un poste appairé peut envoyer un projet : le serveur refuse un téléphone. Chaque réception est écrite dans `received-projects.jsonl`, dans les données du serveur. Aucun outil MCP ne le fait.

## Atteindre un réseau privé

Si tes agents doivent joindre un git, un registre de paquets ou une API qu’on ne voit que dans le réseau d’une entreprise, derrière son VPN, deux voies : poser le serveur dans ce réseau (voir [Escouade dans le réseau de ton entreprise](private-network/company-server)), ou garder le serveur ici et faire installer chez l’entreprise un connecteur, qui ouvre une connexion sortante vers lui et ne laisse passer que les hôtes de sa liste (voir [le connecteur](private-network/connector)). Comment choisir : [Atteindre un réseau privé](private-network/introduction).

## Ce que garde le serveur

Tout ce qu’Escouade garde sur un poste, il le garde sur le serveur : les projets, les conversations, le Kanban, les statistiques (voir [Données locales](data)). Deux différences :

- **Les identifiants des comptes vivent sur le serveur.** Les harness s’y connectent (Claude Code, Codex…) et y gardent leurs jetons. La sécurité du serveur devient celle de tes comptes : son disque, son accès SSH, ses sauvegardes.
- **Les secrets sont dans un fichier.** Un serveur n’a pas de trousseau : les jetons des appareils, les clés des intégrations, de Cursor, des voix en ligne et des plugins sont dans `~/.escouade/secrets.json`, lisible de son seul propriétaire (droits 0600, remis à 0600 au démarrage s’ils ne le sont plus).

## Sauvegarder

Depuis ton poste, sans arrêter le serveur ni ouvrir de terminal : sur l’espace du serveur, **Réglages › Général › « Sauvegarder… »**. Tape deux fois une phrase de passe (12 caractères au moins), choisis si les projets en font partie, puis « Choisir le fichier et sauvegarder » et l’endroit où l’enregistrer sur ton poste.

- **Ce qu’elle garde** : les données d’Escouade (l’état et ses copies, les conversations, les appareils appairés, `secrets.json`, les plugins), les dossiers des harness et leurs comptes connectés (`.claude`, `.codex`, `.copilot`…), `.ssh` et les réglages de git du serveur. Si la case est cochée, elle garde aussi les projets et leurs worktrees, avec le travail pas encore poussé.
- **Ce qu’elle laisse** : ce qui se refait. `node_modules`, les dossiers marqués d’un `CACHEDIR.TAG` (le `target` de cargo…), les caches et dossiers temporaires d’Escouade, les harness installés (« Installer » les remet).
- **Cohérente, serveur en marche** : le serveur enregistre d’abord son état. Il lit ensuite chaque fichier en entier, le relit s’il change pendant la lecture, et fait copier ses bases SQLite par SQLite. Ce qu’un agent en plein tour écrit pendant ce temps peut être pris à moitié, comme après une coupure de courant. L’écran prévient avant de commencer, et dit à la fin quels fichiers changeaient encore.
- **Où elle va** : l’archive passe par la connexion de l’espace, dans le tunnel SSH, jusqu’à ton poste. C’est lui qui la chiffre et l’écrit dans le fichier choisi (`.escouade-backup`) ; rien n’en est écrit sur le serveur.
- **Son chiffrement** : PBKDF2-HMAC-SHA256 (600 000 tours) pour tirer la clé de ta phrase de passe, puis ChaCha20-Poly1305 par blocs. Un fichier coupé, changé ou dont les blocs sont déplacés ne s’ouvre pas. La phrase ne quitte pas ton poste et Escouade ne la garde nulle part : sans elle, la sauvegarde ne s’ouvre pas.
- **Qui peut la lancer** : un poste appairé, jamais un téléphone. Le journal du serveur (`server-admin.jsonl` des données) dit qui l’a lancée, quand et combien d’octets sont partis.

Sans Escouade sous la main, la même sauvegarde se fait à l’arrêt, sur l’hôte. Cette archive-là n’est pas chiffrée : chiffre-la avant de la sortir de la machine.

```sh
docker stop escouade
docker run --rm -v escouade-data:/data -v "$PWD":/backup debian:trixie-slim tar -czf /backup/escouade-data.tar.gz -C /data .
docker start escouade
```

### Restaurer

Depuis ton poste, sans terminal, sur un **serveur neuf** : installe-le (Docker, Coolify ou systemd), appaire ton poste, puis, sur son espace, **Réglages › Général › « Restaurer une sauvegarde… »**. Tape la phrase de passe, puis « Choisir la sauvegarde et restaurer » et choisis le fichier `.escouade-backup`.

- **Un serveur neuf seulement** : sans projet ni agent. Un serveur en usage est refusé, et l’écran dit pourquoi : son état ne se mélange jamais à la sauvegarde.
- **Ta phrase reste sur ton poste** : la sauvegarde s’y déchiffre, puis monte par blocs dans la connexion de l’espace. Une phrase fausse est dite avant tout envoi.
- **Le serveur vérifie tout avant d’écrire** : les noms (rien qui remonte avec `..`, aucun chemin absolu), les liens (aucun ne sort du dossier du serveur), les types de fichiers, et la place libre. Une archive refusée ne laisse rien, et l’écran dit la raison.
- **Il écrit à part, puis bascule en redémarrant** : Docker, Coolify ou systemd le relancent seuls. Son état d’avant est gardé jusqu’à ce qu’il redémarre bien ; s’il ne démarre pas, le démarrage suivant le remet tel qu’il était.
- **Après** : ton poste se reconnecte seul, avec son jeton. L’écran dit ce qui a été remis : les fichiers, les projets, les dossiers et comptes des harness. Les programmes des harness se remettent par « Installer », dans Réglages › Comptes et harness.
- **Qui peut le faire** : un poste appairé, jamais un téléphone. Le journal du serveur garde qui l’a fait, quand, et chaque refus.

**Sur l’hôte, en secours.** Sans Escouade sous la main, ou sur un volume que tu veux remplir toi-même :

1. **Ouvre la sauvegarde sur ton poste.** Dans Escouade, Réglages › Serveurs › « Ouvrir une sauvegarde… », ou la même ligne dans Réglages › Général d’un espace de serveur. Il faut la phrase de passe, la sauvegarde, puis l’endroit où écrire l’archive `.tar.gz`. Une phrase fausse ou un fichier abîmé n’écrivent rien.
2. **Verse l’archive dans un volume neuf, conteneur arrêté.** Sur l’hôte (pour Coolify : crée la ressource, « Stop », puis le nom du volume avec `docker volume ls`) :

   ```sh
   docker run --rm -v escouade-data:/data -v "$PWD":/backup debian:trixie-slim \
     tar -xzf /backup/escouade-travail-2026-12-05.tar.gz -C /data --strip-components=1 --numeric-owner home
   ```

   Avec systemd, service arrêté, sous l’utilisateur du service : `tar -xzf <archive> -C ~ --strip-components=1 home`.
3. **Relance le serveur.** Il retrouve son état, ses appareils (ton poste se reconnecte avec son jeton), ses secrets, ses comptes et ses projets. Les harness installés se remettent par « Installer », dans Réglages › Comptes et harness.

L’archive range sous `home/` ce qui était dans le dossier de l’utilisateur du serveur (`/data` dans l’image). Un projet posé ailleurs est rangé sous `outside/`, avec son chemin complet.

## Mettre à jour

Le serveur se met à jour **tout seul**. Peu après son démarrage, puis toutes les 15 minutes, il cherche une version de son canal : stable, ou bêta s’il a été installé en bêta (`install.sh --version X.Y.Z-beta.N`) ou mis en bêta. Il la télécharge, vérifie sa signature comme `escouade-server update`, la pose, puis ne redémarre qu’**au repos** : aucun tour en cours, aucune question en attente, aucune tâche de fond, aucun lancement, aucun terminal utilisé dans les 5 dernières minutes. systemd le relance sur la nouvelle version. Il ne prend jamais une version plus ancienne que la sienne, et une archive dont la signature ne tient pas ne change rien. Son journal dit chaque version trouvée, vérifiée, posée et redémarrée, et chaque refus avec sa raison.

Pour l’éteindre ou changer de canal, sur le serveur :

```sh
escouade-server config                      # ce qui est réglé
escouade-server config automatic off        # il dit la version trouvée, sans rien poser
escouade-server config channel beta         # ou stable
```

Depuis ton poste, sur l’espace du serveur, **Réglages › Général** montre sa version, celle qu’il a trouvée et ces deux réglages ; « Mettre à jour le serveur » la lui demande. Une stratégie de ton entreprise ou de ton équipe peut imposer l’un ou l’autre (`updates.automatic`, `updates.channel`), comme pour l’app. Le serveur ne pose rien lui-même sans systemd : il dit la version et la commande à lancer.

- **En Docker**, la mise à jour est une nouvelle image : `docker compose pull && docker compose up -d` dans le dossier du Compose (ou `docker pull`, puis le conteneur recréé sur le même volume). Sur Coolify : Advanced › Pull Latest Images & Restart. Les agents reprennent leurs sessions. `escouade-server update` refuse de tourner dans l’image, et le serveur n’y remplace jamais rien : il dit qu’une nouvelle image existe, dans son journal et dans tes Réglages, avec ce geste.
- **Avec systemd, à la main** : `escouade-server update`. Il lit la dernière version (`--to X.Y.Z` pour une version précise, `--beta` pour la plus haute du canal bêta et du canal stable, `--check` pour seulement la dire), télécharge l’archive, vérifie sa signature avec la clé des mises à jour de l’app et que cette signature nomme bien cette archive, puis pose chaque fichier à la place de l’ancien, gardé en `.old`. Il attend ensuite que le serveur soit au repos (aucun tour en cours, aucune question en attente, aucune tâche de fond, aucun terminal utilisé dans les 5 dernières minutes) ; dans un terminal, il propose de redémarrer tout de suite en coupant les tours, et `--now` le fait sans attendre. systemd relance le serveur sur la nouvelle version. Il ne revient jamais à une version plus ancienne que la sienne, sauf nommée : `--to X.Y.Z --downgrade`.

Quand la version de ton poste et celle du serveur diffèrent, le serveur refuse la connexion et dit lequel mettre à jour. Quand c’est le serveur, l’espace dit les deux versions et propose **« Mettre à jour le serveur »** : après ta confirmation, ton poste le lui demande avec son jeton (un téléphone ne le peut pas), et le serveur se met à ta version puis redémarre au repos ; ton poste s’y reconnecte. En Docker, l’écran donne la commande à lancer sur l’hôte ; sur Coolify, son bouton.

## Les limites conseillées

Mesuré sur l’image, sur un poste x64 : le serveur au repos, ses plugins chargés, prend environ 235 Mo et 106 tâches (processus et threads) ; un agent du faux `claude` des tests en plein tour en ajoute environ 18 Mo et 7. Un vrai harness pèse plus : compte plusieurs centaines de Mo par agent qui travaille, et ce que lancent ses commandes (builds, tests). L’exemple Compose fixe `mem_limit: 4g` et `pids_limit: 2048` : de quoi faire travailler quelques agents à la fois ; monte-les avec le nombre d’agents en parallèle. Sur un serveur, le Kanban prend jusqu’à 64 tickets à la fois (16 sur un poste) ; au-delà de 6, Réglages › Kanban dit ce que tient la machine du serveur.

## Les commandes

| Commande | Ce qu’elle fait |
|---|---|
| `escouade-server` ou `escouade-server run` | Le serveur, jusqu’à SIGTERM |
| `escouade-server pair` | Un code d’appairage pour un nouvel appareil |
| `escouade-server devices` | Les appareils appairés |
| `escouade-server devices revoke <id>` | Révoque un appareil |
| `escouade-server health` | Code 0 si le serveur tourne et répond, 1 sinon (le `HEALTHCHECK` de l’image) |
| `escouade-server status` | Ce que dit le serveur de lui-même et où écoute son API, sa socket ou son port (`--json` : ce que lit ton poste par SSH) |
| `escouade-server update` | Met le serveur à la dernière version signée (`--to`, `--beta`, `--now`, `--check`) |
| `escouade-server config` | La mise à jour automatique et son canal (`automatic on` ou `off`, `channel stable` ou `beta`) |
| `escouade-server connector pair <nom>` | Un code d’appairage pour un connecteur du réseau privé (voir [le connecteur](private-network/connector)) |
| `escouade-server connectors` | Les connecteurs appairés, leur état, et ceux retirés (`remove <nom>` en retire un) |
| `escouade-server via <hôte> <port>` | Le `ProxyCommand` de `ssh` par la porte des agents |

Chaque option a sa variable d’environnement ; l’option passe devant la variable.

| Option | Variable | Par défaut |
|---|---|---|
| `--data-dir <dossier>` | `ESCOUADE_SERVER_DATA` | `~/.escouade` |
| `--port <n>` | `ESCOUADE_SERVER_PORT` | `46480` |
| `--listen <adresse>` | `ESCOUADE_SERVER_LISTEN` | `127.0.0.1` |
| `--socket <chemin>` | `ESCOUADE_SERVER_SOCKET` | aucune (le service d’`install.sh` la donne) |
| `--allow-host <nom>` | `ESCOUADE_SERVER_ALLOW_HOSTS` (noms séparés par des virgules) | aucun |
| `--trust-proxy <adresse>` | `ESCOUADE_SERVER_TRUST_PROXIES` (adresses séparées par des virgules) | aucun |
| `--browser` | `ESCOUADE_SERVER_BROWSER` (`1`) | éteint |
| `--gate` | `ESCOUADE_SERVER_GATE` | éteint |
| `--connector-listen <adresse:port>` | `ESCOUADE_SERVER_CONNECTOR_LISTEN` | éteint |
| `--connector-cert <fichier>`, `--connector-key <fichier>` | `ESCOUADE_SERVER_CONNECTOR_CERT`, `ESCOUADE_SERVER_CONNECTOR_KEY` | aucun |
| `--connector-url <wss://…>` | `ESCOUADE_SERVER_CONNECTOR_URL` | faite de l’adresse d’écoute |
| `--debug` | aucune | éteint |

`--listen` sur une autre adresse que `127.0.0.1` avertit dans le journal : ce port ne doit jamais être ouvert sur Internet.

Ses codes de sortie sont stables, et `escouade-server --help` les dit : `0` fait ; `1` une panne, que systemd relance ; `2` des arguments ou une configuration invalides (une option inconnue, `--browser` sur un programme sans sa page) , ou une socket refusée (son dossier ouvert à d’autres, un lien) ; `3` le dossier de données ou la socket est tenu par un autre serveur. systemd ne relance ni `2` ni `3`.

`--socket` remplace le port : `--socket` et `--port` (ou `--listen`) s’excluent, et `--socket` est refusé sous Windows. Le dossier de la socket est créé en `0700`, refusé s’il n’est pas à toi ou s’il est ouvert à d’autres ; chaque dossier au-dessus doit être à toi ou à root, et personne d’autre ne doit pouvoir le modifier, sauf un dossier collant de root (`/tmp`). Un verrou tient la socket : une socket laissée par un serveur tué est remplacée, une socket vivante jamais (« un autre serveur écoute sur … »). La socket est en `0600`, et retirée à l’arrêt propre.
