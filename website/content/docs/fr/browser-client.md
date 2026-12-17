# Le client navigateur

Ouvrir Escouade dans un navigateur, sans rien installer sur ce poste : ton serveur sert lui-même l’interface. Comment l’allumer, ouvrir la page derrière un proxy HTTPS ou par un tunnel, appairer un navigateur, l’oublier, et ce qui se fait autrement que dans l’app.

> [!WARNING]
> Le client navigateur est un aperçu de la 2.3, comme [le serveur d’exécution](server).

## Ce qu’il fait

`escouade-server` peut servir l’interface d’Escouade à un navigateur : la même que l’app, avec les projets, les agents, le Kanban, les terminaux, l’éditeur et la vue Plugins du serveur. Il sert à qui ne peut pas installer Escouade : un poste de travail verrouillé, une tablette, un Chromebook.

- **Éteint par défaut.** Un serveur sans lui ne sert aucune page et n’accepte aucune page web : la plupart des serveurs, pilotés par l’app ou le téléphone, n’en ont pas besoin.
- **La page est dans le programme.** Rien n’est lu sur le disque : la page et le serveur ont toujours la même version, et se mettent à jour ensemble.
- **Le cœur reste sur le serveur.** Fermer l’onglet, éteindre ce poste ou couper le réseau ne touche à aucun agent, comme avec l’app.

Le navigateur ouvre l’adresse https du serveur, derrière [un proxy](#derriere-un-proxy-https), comme l’app. Sans domaine, il passe par [un tunnel SSH ouvert à la main](#ouvrir-la-page-par-le-tunnel) ; l’app, elle, n’en a plus. L’app du téléphone sans store, à `/m/` de la même adresse, est décrite dans [l’app mobile](mobile-app#l-app-sans-store-pwa).

## L’allumer

Avec `install.sh` (voir [le service systemd](server#sans-docker-avec-systemd)) :

```sh
sh install.sh --browser
```

Le service garde `ESCOUADE_SERVER_BROWSER=1` et sert la page là où écoute l’API, sa socket ou son port. Relancé sans l’option, il le garde et le dit ; `sh install.sh --no-browser` l’éteint. À la fin, il dit l’adresse à ouvrir et le tunnel à lancer pour elle.

Ailleurs :

- **À la main** : `escouade-server --browser` (ou `ESCOUADE_SERVER_BROWSER=1`).
- **En Docker, Compose ou Coolify** : la variable `ESCOUADE_SERVER_BROWSER=1` dans l’environnement du conteneur. Les exemples du dépôt la laissent éteinte, en commentaire.

Un `escouade-server` construit sans la page (un build de développement) refuse `--browser`, dit pourquoi et sort avec le code `2`, que systemd ne relance pas.

## Ouvrir la page par le tunnel

Pour un serveur sans domaine : rien de nouveau n’est ouvert sur lui. Sur le poste où tourne le navigateur, ouvre le tunnel, laisse-le ouvert, puis ouvre `http://127.0.0.1:47823/`. `47823` est le port de ton poste que propose `install.sh` : un port peu commun, que rien d’autre n’utilise.

```sh
ssh -N -L 47823:/run/user/1000/escouade/server.sock <ton serveur>   # sur une socket (le service d’install.sh)
ssh -N -L 47823:127.0.0.1:46480 <ton serveur>                       # sur un port (Docker, install.sh --port)
```

Le chemin de la socket est celui que dit `install.sh` à la fin, ou `escouade-server status` sur le serveur (`/run/escouade-server/server.sock` pour le service du système). `47823` est le port de ton poste : s’il est pris, prends-en un autre aussi peu commun, l’adresse à ouvrir change avec lui.

> [!WARNING]
> Garde ce port à Escouade seul. Un autre programme servi sur ce port, avant ou après (un autre tunnel, le serveur de développement d’un agent), agit comme ce navigateur tant qu’une de ses pages reste ouverte ou en cache. Le serveur ne peut pas l’empêcher : une page gardée ouverte ou en cache ne le contacte pas. Si tu l’as prêté, fais « Oublier ce serveur » (Réglages › Serveurs), puis appaire de nouveau.

## Appairer un navigateur

La première fois, la page montre « Appairer ce navigateur » :

1. Depuis un poste déjà appairé, Réglages › Appareils de l’espace › « Créer un code » en donne un, valable une fois et 10 minutes. Sans poste appairé, `escouade-server pair` sur le serveur en affiche un aussi.
2. Dans la page, tape ce code et un nom pour cet appareil (celui du navigateur est proposé), puis « Appairer ».
3. L’interface du serveur s’affiche.

Un code refusé est dit avec sa raison : aucun code n’attend, le code a expiré, ce n’est pas le bon, ou trop d’essais faux depuis cette adresse (attends une minute). Un appairage refusé ne laisse rien dans le navigateur.

Ensuite, la page se reconnecte d’elle-même : rechargée, rouverte ou après une coupure du tunnel (la bande « Connexion au cœur perdue · nouvel essai… », puis la reprise, sans ligne perdue dans les terminaux). Quand le serveur passe à une autre version, la page se recharge une fois pour prendre la nouvelle.

### Ce que garde le navigateur

- **Une clé, aucun jeton.** Le navigateur fait une clé de signature (ECDSA P-256, par WebCrypto) qu’il garde dans IndexedDB sans jamais l’exposer : la page s’en sert pour répondre au défi du serveur à chaque connexion, mais ni elle, ni une autre page, ni une extension ne peuvent la lire ou l’emporter ailleurs. Une fuite ne dure donc pas plus que la page ouverte.
- **Rien d’autre** : aucun jeton dans le `localStorage`, le `sessionStorage`, un cookie ou l’adresse. Le seul souvenir de la session est la version du serveur pour laquelle la page s’est rechargée.
- **Une clé par adresse.** La clé est liée à l’adresse où le navigateur a été appairé : `http://127.0.0.1:47823` et `http://localhost:47823`, ou le nom de ton proxy, sont trois appareils à appairer à part.
- **Un navigateur récent.** Sans WebCrypto ni IndexedDB (une page qui n’est ni en `http://127.0.0.1`, ni en `http://localhost`, ni en https), la page ne s’appaire pas et le dit.

Sur le serveur, `escouade-server devices` dit chaque navigateur comme tel, pour savoir lequel retirer : `Tablette  (Navigateur · Firefox · 127.0.0.1:47823)`.

## Oublier ce serveur, révoquer

- **Depuis le navigateur** : Réglages › Serveurs › « Ce navigateur » › « Oublier ce serveur », puis confirme. La page ferme sa connexion, fait révoquer l’appareil par le serveur, efface sa clé et revient à l’appairage (« Ce serveur est oublié »). Si le serveur ne répond pas, la clé est effacée quand même, et la page dit de révoquer l’appareil sur le serveur.
- **Depuis le serveur** : `escouade-server devices revoke <id>`, ou Réglages › Appareils de l’espace › « Retirer » depuis un poste appairé. La connexion du navigateur se ferme en quelques secondes ; la page efface sa clé et revient à l’appairage en disant quand l’appareil a été révoqué, et depuis quel appareil.

Un navigateur perdu ou un poste prêté se révoque depuis le serveur : sans la page ouverte, sa clé ne sert plus à rien.

## Derrière un proxy HTTPS

C’est l’accès conseillé, et le seul pour un appareil sans `ssh` (une tablette, un poste verrouillé). Le serveur est joint par un domaine, derrière un proxy qui tient le TLS (le Traefik de Coolify, Caddy, nginx). La page de `https://<ton domaine>/` est acceptée quand le nom est déclaré :

- **`--allow-host <ton domaine>`** (`ESCOUADE_SERVER_ALLOW_HOSTS`) : le serveur accepte ce nom dans `Host`, et la page de `https://<ton domaine>` ;
- **`--trust-proxy <l’adresse du proxy>`** (`ESCOUADE_SERVER_TRUST_PROXIES`) : chaque client derrière le proxy compte ses essais ratés à part, d’après le `X-Forwarded-For` que le proxy écrit ;
- **un port**, pas la socket : `install.sh --port 46480`, ou `ESCOUADE_SERVER_LISTEN=0.0.0.0` dans un conteneur (voir [Avec Docker](server#avec-docker)).

**Jamais `http://`** : la page d’un nom déclaré en `http://` est refusée, sans repli, car le proxy ferait passer l’interface et la preuve de l’appareil en clair. Le proxy doit garder le nom d’origine dans `Host` et laisser passer la WebSocket (`/remote`).

### Un exemple avec Caddy

Caddy sur la machine du serveur, qui obtient seul le certificat, ne laisse entrer que tes adresses, et passe le reste au port de l’API :

```caddyfile
escouade.example.org {
	@moi remote_ip 203.0.113.0/24
	handle @moi {
		reverse_proxy 127.0.0.1:46480
	}
	respond 403
}
```

Puis le service, sur le port, avec le nom et le proxy déclarés :

```sh
sh install.sh --browser --port 46480
systemctl --user edit escouade-server
```

```ini
[Service]
Environment=ESCOUADE_SERVER_ALLOW_HOSTS=escouade.example.org
Environment=ESCOUADE_SERVER_TRUST_PROXIES=127.0.0.1
```

Pour le service du système, `sudo systemctl edit escouade-server`. Le fichier de `systemctl edit` survit à une nouvelle installation. Relance le service (`systemctl --user restart escouade-server`), puis ouvre `https://escouade.example.org/` et appaire le navigateur comme plus haut. Sur Coolify, les mêmes variables vont dans l’environnement de la ressource, avec son domaine (voir [Sur Coolify](server#sur-coolify)).

### Ses risques

- **L’API est sur Internet.** Qui atteint le domaine peut tenter de s’appairer : un code de 40 bits, valable 10 minutes, une fois, 120 essais lus par minute au plus, chaque essai dans le journal. Un code faux n’annule jamais le tien.
- **Une faille du serveur serait exposée à tous.** Filtre par adresse IP sur le proxy (comme l’exemple), ou passe par un réseau privé (Tailscale, WireGuard).
- **Le proxy voit tout en clair** : il tient le TLS. Il ne voit jamais la clé de l’appareil, seulement ses signatures, qui ne valent que pour une connexion, depuis cette adresse.
- **Ce qu’un appareil appairé peut faire** : tout ce que fait un poste, terminaux compris. Révoque un navigateur dont tu n’as plus l’usage.

## Dans l’app, dans le navigateur

Le cœur, les agents et leurs fichiers sont sur le serveur ; toi et ton navigateur, ici. La règle est celle de l’app sur un serveur (voir [Ajouter un serveur](connect-server)) : rien de ce que le serveur envoie ne s’ouvre ni ne s’exécute ici sans ton geste.

| Quoi | Dans l’app, sur un serveur | Dans le navigateur |
|---|---|---|
| « Nouveau projet » | « Cloner un dépôt », « Un dossier du serveur » | Les mêmes ; aucun dossier de ce poste |
| Joindre un fichier | Une copie envoyée au serveur | Le sélecteur du navigateur, le glisser-déposer ou le collage, puis la même copie |
| Coller une image | Le presse-papiers du poste | Le collage, sinon le presse-papiers du navigateur, lu à ton geste |
| Un fichier d’un agent | Copié dans `Téléchargements/Escouade`, une image ou un PDF ouvert | Téléchargé par le navigateur, jamais ouvert ; une image dans la visionneuse, un PDF ou un texte dans l’éditeur |
| Un programme, un script ou une page HTML | Jamais ouvert | « Télécharger » seul, avec la mise en garde |
| Un lien | Le navigateur du poste | Un nouvel onglet, sans `Referer` (`http`, `https`, `mailto`, `tel` seuls) |
| Le serveur de test d’un agent | Pas encore relayé | Pas relayé : la ligne `ssh -L` de son port à copier, puis « Ouvrir localhost:5173 » |
| Les notifications | Celles du système | Celles du navigateur, demandées à ton premier clic ; rien quand l’onglet est regardé ; ce qui attend compté dans le titre de l’onglet |
| Connecter un compte d’un harness | La page sur le poste ; un retour par `localhost` n’est pas encore relayé | La page dans un onglet ; un retour par `localhost` (Codex, Gemini) demande la ligne `ssh -L` de son port, sinon le code se colle dans le terminal |
| Les plugins et le store | La vue Plugins | La même ; « Depuis un dossier… » prend un dossier du serveur (voir [installer un plugin](plugins/installer#dans-le-navigateur-sur-un-serveur)) |
| La voix | Celle du poste | Absente, le micro grisé |
| Les mises à jour | Celles de l’app et du serveur | Celle du serveur seulement : la page se recharge avec lui |
| La fenêtre | Sa barre de titre, son zoom | Ceux du navigateur |

## Ce qui manque

Réglages › Serveurs › « Ce qui ne se fait pas dans le navigateur » le redit dans la page :

- **La voix** : le micro, la transcription et les voix lues sont ceux de l’app sur un poste de bureau.
- **Les ports du serveur** ne sont pas relayés : pour la page de test d’un agent, ouvre un tunnel vers son port (`ssh -N -L 5173:127.0.0.1:5173 <ton serveur>`), puis ouvre-la.
- **Les connexions de compte qui reviennent par `localhost`** demandent le même tunnel, sur leur port.
- **La mise à jour depuis la page** : elle se fait sur le serveur (automatique, ou `escouade-server update`), et la page suit.
- **« Afficher dans l’Explorateur »** : les dossiers sont ceux du serveur, ils s’ouvrent dans le panneau Fichiers.
- **Le mode développeur des plugins** (« Charger un dossier… ») et les liens `escouade://` du store restent à l’app : sur le store, « Copier l’identifiant », puis cherche-le dans la vue Plugins.

## Dépanner

- **La page ne répond pas du tout** (« Connexion réinitialisée », `ERR_EMPTY_RESPONSE`) : le tunnel est ouvert, mais le serveur ne sert pas la page. Allume-la (`sh install.sh --browser`) ; le journal du serveur dit au démarrage quand elle est servie.
- **« Impossible de se connecter »** : le tunnel n’est pas ouvert, ou il écoute sur un autre port. Relance la ligne `ssh -N -L`, et ouvre l’adresse du même port.
- **« Le serveur ne répond pas : vérifie le tunnel, puis réessaie. »** : le tunnel est tombé pendant l’appairage. Relance-le.
- **Le tunnel vers la socket refuse** (« open failed: administratively prohibited ») : le serveur SSH interdit la redirection vers une socket. Passe le service sur un port (`sh install.sh --port 46480 --browser`) et ouvre le tunnel vers le port.
- **Le port local est déjà pris** (« Address already in use », « Permission denied ») : VS Code Remote-SSH transfère de lui-même les ports qu’il voit, et Windows réserve des plages entières (`netsh interface ipv4 show excludedportrange protocol=tcp`). Prends un autre port peu commun.
- **La page redemande un code** : elle est ouverte à une autre adresse que celle de l’appairage (`localhost` au lieu de `127.0.0.1`, un autre port), ou l’appareil a été révoqué, ce qu’elle dit alors.
- **Derrière le proxy, la page reste blanche ou la connexion est refusée** : le nom n’est pas dans `ESCOUADE_SERVER_ALLOW_HOSTS`, le proxy change le `Host`, ne passe pas la WebSocket, ou la page est ouverte en `http://`. Le journal du serveur dit chaque refus et sa raison.
- **« Trop d’essais faux depuis cette adresse »** derrière un proxy pour tout le monde à la fois : le proxy n’est pas déclaré (`--trust-proxy`), et tous ses clients comptent comme un seul.
