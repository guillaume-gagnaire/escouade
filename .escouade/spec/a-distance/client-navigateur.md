---
title: "Le client navigateur"
subject: "a-distance"
sources: ["docs/BROWSER-CLIENT-STUDY.md (ESC-655), §§ 1 à 11, et ses choix B1 à B4","docs/REMOTE.md, « Le client navigateur (BC-1 à BC-9) », « Le client navigateur, BC-1 (ESC-704) », « Le service systemd, BC-6 (ESC-707) », « Le client navigateur, BC-2 (ESC-711) », « Le client navigateur, BC-3 (ESC-714) », « Le client navigateur, BC-4 (ESC-715) », « Le client navigateur, BC-7 (ESC-717) », « La socket Unix, BC-5 (ESC-706) »","src-tauri/src/remoteapi (page.rs, proof.rs, server.rs : guard, page_origin, the_page_s), crates/escouade-web, src-tauri/src/server (mod.rs : browser_page, le journal ; socket.rs)","vite.web.config.ts, src/web/tauri-refused.ts","src/lib/browser-client.svelte.ts, src/lib/poste/ (identity.ts, browser.ts, received.ts, alerts.ts, tunnel.svelte.ts), src/components/browser/ (BrowserPairing, BrowserForget, BrowserMissing, BrowserTunnel), src/components/modals/SettingsModal.svelte","src/lib/i18n/fr/browser.ts, src/lib/i18n/en/browser.ts","deploy/install.sh (--browser, --no-browser, la fin), deploy/Dockerfile, deploy/docker-compose.yml, deploy/coolify/docker-compose.yml","playwright.browser.config.ts, tests/browser/","website/content/docs/fr/browser-client.md, website/content/docs/en/browser-client.md"]
tickets: ["ESC-655","ESC-704","ESC-711","ESC-714","ESC-715","ESC-706","ESC-707","ESC-717","ESC-719","ESC-720"]
decisions: [355,356,357,358,378,379,393,407,"dans-le-navigateur-un-fichier-d-un-agent","le-client-navigateur-a-sa-page-de-spec-e"]
compared: "2026-12-05T03:48:11+01:00"
---

# Le client navigateur

`escouade-server` peut servir l'interface d'Escouade à un navigateur, pour qui ne peut pas installer Escouade (un poste verrouillé, une tablette, un Chromebook). La page est un **troisième poste**, à côté de la fenêtre de bureau et du téléphone : le cœur, ses agents et leurs fichiers restent sur le serveur, la page n'en est qu'une vue, et ce que la fenêtre fait par les commandes du poste, le navigateur le fait par ses moyens ou dit qu'il ne le peut pas.

Conçu par l'étude d'ESC-655 (`docs/BROWSER-CLIENT-STUDY.md`, d'après le fork d'OshOEz, dont rien du code n'est repris) et fait par BC-1 à BC-9 ; ses quatre choix ont été tranchés par l'utilisateur : le client fait, éteint par défaut (décision 357, B1) ; l'appareil tenu par une clé WebCrypto non extractible et un défi signé (décision 356, B2) ; la socket Unix par défaut pour le service d'`install.sh` (décision 355, B3) ; le navigateur permis derrière un proxy, en HTTPS seulement (décision 358, B4). Le guide de l'utilisateur est la page « Le client navigateur » de la documentation du site, liée depuis « Mode serveur ».

Voir aussi : *Le mode serveur* (le programme, l'installation, la socket), *L'API distante* (« La page du client navigateur », « La poignée de main d'un navigateur » : les origines et le protocole), *Ce qui change de machine* (« Le poste et le navigateur, ligne par ligne »), *Le store dans l'app* (« Dans le navigateur »), *L'app mobile* et *Le mode serveur*, « L'app du téléphone en PWA » (la page de `/m/`, servie par la même option).

## L'allumer (B1, BC-1, BC-6)

- **Éteint par défaut**, allumé par `--browser` ou `ESCOUADE_SERVER_BROWSER=1` (`1`, `true`, `on`, `yes`). **Éteint, rien ne change** : aucune page, aucune `Origin` web acceptée, aucune requête lue avant la WebSocket ; une requête de page n'a aucune réponse, une requête de WebSocket sur `/` reçoit 404, et sur `/remote` avec l'`Origin` d'une page, 403.
- **`install.sh --browser`** écrit `Environment=ESCOUADE_SERVER_BROWSER=1` dans l'unité, `--no-browser` l'en retire ; sans l'un ni l'autre, un service qui l'avait le garde et `install.sh` le dit. Allumé, la fin dit l'adresse à ouvrir (`http://127.0.0.1:46480/`) et le tunnel à la main (vers la socket, ou vers le port). Voir *Le mode serveur*, « Le service systemd ».
- **L'image Docker, Compose et Coolify** prennent la variable ; le `Dockerfile` et les deux exemples la laissent éteinte et le disent en commentaire.
- **Le journal** dit au démarrage où la page est servie (« the browser's page on http://…/ (…; --browser): through a tunnel, or behind a proxy in https:// alone »).

## Y accéder : le tunnel ou un proxy HTTPS (B3, B4)

- **Le tunnel SSH**, conseillé : vers la socket du service (`ssh -N -L 46480:<socket> <serveur>`) ou vers son port (`ssh -N -L 46480:127.0.0.1:46480 <serveur>`), puis `http://127.0.0.1:46480/` dans un navigateur du poste. L'`Origin` de la page est alors `http://<Host>` de la boucle locale, celle du port que l'utilisateur a choisi. La page ne s'ouvre pas d'elle-même : c'est l'utilisateur qui lance le tunnel et ouvre l'adresse.
- **Un proxy HTTPS** déclaré par `--allow-host <nom>` (et `--trust-proxy <son adresse>` pour que ses clients comptent leurs échecs à part) : la page de `https://<nom>` est acceptée, **jamais `http://<nom>`**, sans repli (un proxy sans TLS ferait passer l'interface et la preuve de l'appareil en clair). Le service d'`install.sh` passe alors sur un port (`--port`) : un proxy parle TCP, et la socket n'est qu'au compte du service. La documentation du site donne un exemple de Caddy (filtré par adresse) et les risques (l'API sur Internet, à réserver à un domaine filtré ou à un réseau privé).
- **Jamais** par le tunnel du téléphone ni Tailscale : la page n'y est pas servie, et aucune clé de navigateur n'y est prise.
- **Garder le port local à Escouade seul** : une page servie plus tard à la même adresse est de la même origine et peut se servir de la clé tant qu'elle est ouverte (voir plus bas). La page d'appairage et la documentation le disent.

## La page servie (BC-1, ESC-704 ; décision 378)

- **La page est dans le programme** : l'interface construite sans Tauri (`npm run build:web`, `dist-web/`), chaque fichier compressé, embarquée dans `escouade-server` seul (jamais dans l'app de bureau). Aucun chemin du disque n'est servi ; la page et le serveur ont toujours la même version, mise à jour d'un coup. Elle ajoute environ 12,7 Mo au programme (33 Mo de fichiers, 12,6 Mo compressés : les images de What's up ? et de la visite comptent le plus). Un `escouade-server` construit sans elle (un build de développement) refuse `--browser`, dit pourquoi et sort avec le code 2 (une configuration invalide : systemd ne le relance pas).
- **La build sans Tauri** : chaque module `@tauri-apps/*` y est remplacé par un bouchon qui **refuse**, d'une erreur nommée (`TauriUnavailableError`), jamais un `null` qui ferait croire qu'un appel a marché ; un module ou un nom sans bouchon fait échouer la build, comme un paquet qui garderait `__TAURI_INTERNALS__` ou `ipc.localhost`. Ce que la fenêtre fait par Tauri, le navigateur le fait par ses moyens (BC-3), ou dit qu'il ne le peut pas.
- **Comme la fenêtre** : la page a le même dossier public que la fenêtre, copié tel quel : What's up ? (la fenêtre des nouveautés d'une version, que charge `index.html`, et ses notes), les images de la visite des fonctionnalités, le logo. What's up ? y attend que l'interface soit prête, comme dans la fenêtre, et tourne sous la même politique de sécurité (son script vient de la page, son `<style>` prend le nonce).
- **Servie là où écoute l'API** (son port, ou sa socket Unix), par cette écoute seulement (jamais par le tunnel du téléphone ni Tailscale) : `GET /` (`index.html`) et `GET /<chemin>` de chaque autre fichier de la page (`assets/…`, `whats-up/…`, `features/…`, `logo.svg`), `HEAD` des mêmes ; tout autre chemin répond 404 (un chemin est cherché tel quel : ni `..`, ni encodage, ni segment caché, la casse comptée ; `/index.html` n'est pas une autre adresse de la page), une autre méthode 405. La connexion se ferme après chaque réponse. Une requête de WebSocket va à l'API comme avant.
- **Chaque réponse porte** la politique de sécurité de la fenêtre, sans les schémas de Tauri : `style-src 'self' 'nonce-…'` avec un nonce **tiré pour cette réponse** et posé sur les `<style>` de la page, `style-src-attr 'unsafe-inline'`, `script-src 'self' 'wasm-unsafe-eval'`, `connect-src 'self'` et la WebSocket de la page (`ws://<Host>` sur la boucle locale, `wss://<nom>` derrière un proxy), `object-src`, `base-uri`, `form-action` et `frame-ancestors` à `'none'` ; et `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `Cross-Origin-Opener-Policy: same-origin`, `Cross-Origin-Resource-Policy: same-origin`, `Permissions-Policy` qui ferme le micro, la caméra et la géolocalisation. `assets/` est gardé un an (`immutable` : leurs noms changent avec leur contenu) ; le reste n'est jamais gardé sans revalidation (`no-cache`), avec un `ETag` qui lui évite d'être renvoyé s'il n'a pas changé (`304`), sauf `index.html` dont le nonce change à chaque réponse ; un refus n'est jamais gardé (`no-store`). Aucune réponse n'ouvre le CORS, aucune ne pose de cookie.
- **La marque de la page servie** : `index.html` porte `<meta name="escouade-served" content="escouade-server">`, que la page lit pour se savoir servie (BC-2) ; jamais de l'absence de Tauri.

## L'appareil du navigateur : une clé, jamais un jeton (BC-2, ESC-711 ; décisions 356, 393)

La page servie est un client comme la fenêtre : elle s'appaire, se connecte, reprend après une coupure. **Son appareil est une clé du navigateur, jamais un jeton** (décision 356, B2) : la page ne voit de jeton nulle part, ni dans `localStorage`, ni dans `sessionStorage`, ni dans un cookie, un en-tête ou l'adresse.

- **La clé** : ECDSA P-256, faite par le navigateur (WebCrypto) **non extractible**, et gardée dans IndexedDB telle quelle (l'objet de la clé, jamais ses octets). La page peut signer avec elle tant qu'elle est ouverte ; ni elle, ni une autre page de la même origine, ni une extension ne peuvent la lire ni l'emporter : une fuite ne dure pas plus que la page. Un navigateur sans WebCrypto ni IndexedDB (une page qui n'est ni en `http://127.0.0.1` ni en https) ne s'appaire pas, et la page le dit.
- **La marque** de la page servie (`<meta name="escouade-served">`) met la page sur la WebSocket de son adresse (`ws://<hôte>/remote`, `wss://` en https) ; sans elle, rien ne change (la fenêtre reste sur l'IPC, ou le lien de son serveur). Jamais l'absence de Tauri.
- **L'écran d'appairage**, sur toute la page tant qu'elle n'est pas appairée : « Appairer ce navigateur », le code d'`escouade-server pair` et un nom pour cet appareil (le nom du navigateur proposé), « Appairer ». Les refus du code sont dits avec ses mots (aucun code n'attend, code expiré, code faux, trop d'essais faux depuis cette adresse, clé refusée) ; un serveur qui ne répond pas aussi. La clé n'est gardée qu'une fois l'appareil appairé : un appairage refusé ne laisse rien.
- **Appairée**, la page montre l'interface du serveur. Une coupure : la bande de la fenêtre (« Connexion au cœur perdue · nouvel essai… »), les essais, puis la reprise telle que la fenêtre la fait (voir *L'API distante*, « Après une coupure ») ; rechargée, la page se reconnecte par sa clé, sans appairage.
- **Une autre version** (le serveur mis à jour sous la page) : la page se **recharge une fois** pour cette version du serveur et prend la page nouvelle ; si le serveur dit encore une autre version, elle ne recharge plus et le dit (« Le serveur est passé en … : la page a été rechargée une fois… »). Une version suivante du serveur la recharge une fois de nouveau. Seule la version du serveur est gardée pour cela dans `sessionStorage`.
- **Révoquée** (`escouade-server devices revoke`, ou depuis un poste : Réglages de l'espace › Appareils), sa connexion se ferme ; la page efface sa clé et revient à l'appairage, en disant quand l'appareil a été révoqué et depuis quel appareil.
- **Un défi en retard** (la machine endormie, le réseau lent) n'est pas une révocation : la page garde sa clé et réessaie, sous la bande de reconnexion.
- **Liée à son adresse** : la page ne se connecte que depuis l'origine où elle a été appairée (`http://127.0.0.1:8765`, ou `https://<nom>`) ; ouverte à une autre adresse du même serveur (`http://localhost:8765`, le nom du proxy), elle s'appaire de nouveau (le navigateur y a d'ailleurs un autre stockage).
- **Garde ce port local à Escouade seul** : une page servie plus tard sur la même adresse (un autre `ssh -L` sur 8765, le serveur de développement d'un agent relayé sur ce port) est de la même origine, et peut se servir de la clé tant qu'elle est ouverte. Elle n'en garde rien : le serveur répond à tout script de Service Worker par un script qui se désinscrit, et la page désinscrit au démarrage tout Service Worker de son origine (elle n'en a aucun), hors celui de l'app du téléphone, `/m/sw.js` de portée `/m/` (ESC-5, plus bas). La page d'appairage et la documentation le disent.
- **« Oublier ce serveur »**, dans Réglages › Serveurs de la page (« Ce navigateur », à la place des serveurs d'un poste) : après confirmation, la page ferme sa connexion, demande au serveur de révoquer l'appareil par une preuve faite pour cela (comme un poste qui retire un serveur), puis efface sa clé et revient à l'appairage (« Ce serveur est oublié »). Si le serveur ne répond pas, la clé est effacée quand même, et la page dit de révoquer l'appareil avec `escouade-server devices revoke`.
- **`escouade-server devices`** dit l'appareil d'un navigateur comme tel : « Tablette  (Navigateur · Firefox · 127.0.0.1:8765) », pour savoir lequel révoquer.

## Ce qui change de machine (BC-3, ESC-714)

Décrit dans *Ce qui change de machine*, « Le poste et le navigateur, ligne par ligne » (décision `dans-le-navigateur-un-fichier-d-un-agent`) : la règle de la fenêtre sur un serveur, avec ce qu'un navigateur sait faire. En bref :

- **Les fichiers joints** par le sélecteur, le glisser-déposer et le collage du navigateur, copiés par les corps bruts de la WebSocket de la page, jamais par un chemin ni une route HTTP ; le presse-papiers lu au geste.
- **Un fichier d'un agent se télécharge, jamais ne s'ouvre** dans l'origine de la page : un `Blob` `application/octet-stream`, un `<a download>` hors du document, au nom assaini ; une image dans la visionneuse, un PDF ou un texte dans l'éditeur. Un programme, un script ou une page (HTML, SVG), d'après ses octets ou son nom, n'a que « Télécharger », avec la mise en garde.
- **Les notifications du navigateur**, demandées au premier geste ; rien quand l'onglet est regardé ; une par alerte ; le clic rendu au serveur ; ce qui attend compté dans le titre de l'onglet.
- **Les liens** `http`, `https`, `mailto`, `tel` dans un nouvel onglet, `noopener,noreferrer` ; une adresse de bouclage du serveur n'est pas réécrite : la page dit le tunnel à ouvrir.
- **« Nouveau projet »** par les dossiers du serveur et « Cloner un dépôt » ; le logo par ses octets.
- **Ce qui manque est dit** dans Réglages › Serveurs de la page, « Ce qui ne se fait pas dans le navigateur » (sous « Ce navigateur »), et là où un geste le demanderait : la voix (le micro grisé, Réglages › Voix), les ports relayés, le retour par `localhost` d'une connexion de compte, la mise à jour (la page est celle du serveur), « Afficher dans l'Explorateur ».

## Les plugins et le store (BC-4, ESC-715)

Décrit dans *Le store dans l'app*, « Dans le navigateur » (décision 407) : la vue Plugins sur le rail, le store et les dépôts git comme sur le bureau, « Depuis un dossier… » par un dossier du serveur, « Charger un dossier… » refusé et dit, `escouade://` absent (la page d'un plugin du store a « Copier l'identifiant »).

## Les essais (BC-7, ESC-717)

`npm run test:browser` (`playwright.browser.config.ts`, `tests/browser/`) : Chromium et Firefox, à 1440 × 900, 1024 × 728 et 1028 × 779, chaque test contre un `escouade-server --browser` à lui, la page ouverte par une redirection locale comme par `ssh -L`. Les parcours : l'appairage (un code faux, la clé non extractible, rien dans le stockage, la page rechargée, la révocation, « Oublier ce serveur ») ; un agent, un fichier joint, les fichiers reçus (la page HTML et le script jamais ouverts) ; la coupure et la reprise d'un terminal ; les notifications et un lien sans `Referer` ni `opener` ; un plugin installé depuis le store ; une page d'un autre port refusée, et le serveur éteint. La CI les joue sous Linux (« Browser client (Linux, Chromium and Firefox) »).

## La documentation (BC-8, ESC-719)

La page « Le client navigateur » du site (fr, en), liée depuis « Mode serveur », « Se connecter à un serveur » et « Installer un plugin » : l'allumer, le tunnel vers la socket ou le port, l'appairage et ce que garde le navigateur, « Oublier ce serveur » et la révocation, le proxy HTTPS (un exemple de Caddy et les risques), le tableau « Dans l'app, dans le navigateur », ce qui manque, le dépannage. Une page à part plutôt qu'une section de « Mode serveur » : celle-ci décrit l'installation et l'accès d'un serveur, déjà longue ; le client navigateur est un usage à lui, avec ses gestes (appairer un navigateur, l'oublier) et son tableau.

## La revue de sécurité (BC-9, ESC-720)

Une revue du client navigateur avant la bêta, comme celle de la 2.3 (ESC-624) : la page (CSP, nonce, en-têtes), les origines, l'identité de l'appareil, les fichiers, la socket, systemd et `install.sh`, ce que gagne un proxy. Son rapport est privé ; ses correctifs deviennent des tickets. En cours au moment où cette page est écrite.

## Pas encore

- Un relais des ports dans l'API, pour le navigateur et le téléphone (aujourd'hui, la ligne `ssh -L` à copier).
- La voix dans le navigateur (un autre chantier : la reconnaissance du navigateur enverrait le son ailleurs).
- « Mettre à jour le serveur » depuis la page (son écran demande un jeton) : le serveur se met à jour lui-même, ou par `escouade-server update`.
- Les constats de la revue de sécurité (BC-9), quand elle sera rendue.
